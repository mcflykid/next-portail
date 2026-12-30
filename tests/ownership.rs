//! Le relevé Beszel est partagé. Chaque colonne dépend du cadran qui l’a demandée.
use next_portal::{Context, engine::Engine, settings::EXAMPLE, state::State};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

const T: i64 = 90_000;
const BOTH: &[&str] = &["cpu", "ram"];

fn select(root: &Path, ids: &[&str]) {
    let rows = ids
        .iter()
        .map(|id| format!("  - {{id: {id}, categorie: accueil}}\n"))
        .collect::<String>();
    let yaml = EXAMPLE.replace("raccourcis: []", &format!("{rows}raccourcis: []"));
    fs::create_dir_all(root.join("appdata")).unwrap();
    fs::write(root.join("appdata/config.yaml"), yaml).unwrap();
}

fn public(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(root.join("out/current/cadrans.json")).unwrap()).unwrap()
}

#[derive(Default)]
struct Station {
    offline: AtomicBool,
    history: AtomicUsize,
    only: Option<&'static str>,
}

fn open(root: &Path, now: i64, station: &Arc<Station>) -> Engine {
    let station = Arc::clone(station);
    let ctx = Context::mock(now, move |service, path| {
        if service != "beszel" || station.offline.load(Ordering::SeqCst) {
            return Err("unavailable");
        }
        let iso = |at| jiff::Timestamp::from_second(at).unwrap().to_string();
        let reply = if path.contains("auth-with-password") {
            json!({"token":"test"})
        } else if path.contains("/systems/") {
            let info = match station.only {
                Some("ram") => json!({"mp":63}),
                Some("cpu") => json!({"cpu":27}),
                _ => json!({"cpu":27,"mp":63}),
            };
            json!({"page":1,"perPage":100,"totalPages":1,"totalItems":1,
                "items":[{"id":"test","status":"up","info":info}]})
        } else if path.contains("perPage=240") {
            station.history.fetch_add(1, Ordering::SeqCst);
            // Le serveur peut proposer un point du temps où le cadran était absent.
            json!({"items":[{"created":iso(T),"stats":{"t":{"coretemp_package_id_0":36}}}]})
        } else {
            let stats = match station.only {
                Some("cpu") => json!({"t":{"coretemp_package_id_0":41}}),
                Some("ram") => json!({"m":16,"mu":10}),
                _ => json!({"m":16,"mu":10,"t":{"coretemp_package_id_0":41}}),
            };
            json!({"items":[{"created":iso(now),"stats":stats}]})
        };
        Ok(reply.to_string().into_bytes())
    });
    let mut engine = Engine::managed(ctx, &root.join("out"), &root.join("appdata")).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine
}

fn only(frame: &Value, id: &str) {
    let system = &frame["system"];
    let (missing, expected): (&[&str], _) = match id {
        "cpu" => (&["ram", "total", "used", "free"], json!([T, 27, null])),
        "ram" => (
            &["cpu", "temp", "temperatures", "hours"],
            json!([T, null, 63]),
        ),
        _ => unreachable!(),
    };
    assert!(system[id].is_number(), "{id} doit conserver sa mesure");
    for field in missing {
        assert!(system.get(*field).is_none(), "{field} sans propriétaire");
    }
    assert_eq!(system["history"], json!([expected]));
}

#[test]
fn ram_alone_never_requests_thermal_history() {
    let dir = tempfile::tempdir().unwrap();
    let station = Arc::new(Station::default());
    select(dir.path(), &["ram"]);
    let mut engine = open(dir.path(), T, &station);
    engine.once(Path::new("site/modules")).unwrap();
    only(&public(dir.path()), "ram");
    assert_eq!(station.history.load(Ordering::SeqCst), 0);
}

#[test]
fn each_single_owner_filters_the_private_checkpoint_too() {
    for id in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let station = Arc::new(Station::default());
        select(dir.path(), &[*id]);
        open(dir.path(), T, &station)
            .once(Path::new("site/modules"))
            .unwrap();
        let state = State::open(&dir.path().join("appdata"), true).unwrap();
        let restored = tempfile::tempdir().unwrap();
        only(&state.restore(restored.path()).unwrap().unwrap(), id);
    }
}

#[test]
fn each_owner_can_read_without_the_other_owners_fields() {
    for id in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let station = Arc::new(Station {
            only: Some(id),
            ..Station::default()
        });
        select(dir.path(), &[*id]);
        open(dir.path(), T, &station)
            .once(Path::new("site/modules"))
            .unwrap();
        only(&public(dir.path()), id);
    }
}

#[test]
fn hot_removal_keeps_the_other_sample_and_reentry_waits_for_a_new_reading() {
    let modules = Path::new("site/modules");
    for id in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let station = Arc::new(Station::default());
        select(dir.path(), BOTH);
        let mut engine = open(dir.path(), T, &station);
        let first = engine.once(modules).unwrap();
        assert_eq!(first["system"]["history"], json!([[T, 27, 63]]));
        assert_eq!(station.history.load(Ordering::SeqCst), 1);
        select(dir.path(), &[*id]);
        engine.scan(modules).unwrap();
        only(engine.publish().unwrap(), id);
        only(&public(dir.path()), id);
        station.offline.store(true, Ordering::SeqCst);
        select(dir.path(), BOTH);
        only(engine.once(modules).unwrap(), id);
        only(&public(dir.path()), id);
    }
}

#[test]
fn restored_history_never_fills_an_unowned_column_retroactively() {
    for id in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let station = Arc::new(Station::default());
        select(dir.path(), &[*id]);
        open(dir.path(), T, &station)
            .once(Path::new("site/modules"))
            .unwrap();
        let first = public(dir.path())["system"]["history"][0].clone();
        select(dir.path(), BOTH);
        open(dir.path(), T + 120, &station)
            .once(Path::new("site/modules"))
            .unwrap();
        let current = public(dir.path());
        assert_eq!(
            current["system"]["history"],
            json!([first, [T + 120, 27, 63]])
        );
        if *id == "ram" {
            assert_eq!(current["system"]["temperatures"], json!([[T + 120, 41.0]]));
        }
    }
}

#[test]
fn restart_with_a_single_owner_and_no_service_keeps_its_stale_measurement() {
    for id in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let station = Arc::new(Station::default());
        select(dir.path(), BOTH);
        open(dir.path(), T, &station)
            .once(Path::new("site/modules"))
            .unwrap();
        station.offline.store(true, Ordering::SeqCst);
        select(dir.path(), &[*id]);
        let mut engine = open(dir.path(), T + 120, &station);
        only(engine.once(Path::new("site/modules")).unwrap(), id);
        let current = public(dir.path());
        only(&current, id);
        assert_eq!(current["status"][*id]["state"], "stale");
    }
}

#[test]
fn thermal_backfill_respects_the_last_removal_across_subsequent_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let station = Arc::new(Station::default());
    let run = |ids: &[&str], at| {
        select(dir.path(), ids);
        open(dir.path(), at, &station)
            .once(Path::new("site/modules"))
            .unwrap();
        public(dir.path())
    };
    let first = run(BOTH, T + 120);
    assert_eq!(
        first["system"]["temperatures"],
        json!([[T, 36.0], [T + 120, 41.0]])
    );
    let removed = run(&[], T + 240);
    assert!(removed.get("system").is_none());
    let restored = run(BOTH, T + 360);
    assert_eq!(restored["system"]["temperatures"], json!([[T + 360, 41.0]]));
    let next = run(BOTH, T + 480);
    assert_eq!(
        next["system"]["temperatures"],
        json!([[T + 360, 41.0], [T + 480, 41.0]])
    );
    assert_eq!(
        next["system"]["history"],
        json!([[T + 360, 27, 63], [T + 480, 27, 63]])
    );
}

#[test]
fn legacy_unscoped_sample_is_never_assigned_to_a_new_owner() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let station = Arc::new(Station::default());
    select(root, &["ram"]);
    let appdata = root.join("appdata");
    let old = json!({"timestamp":T,"observed":{"system":T},"system":{
        "cpu":79,"ram":68,"temp":54,"temperatures":[[T,54]],"history":[[T,79,68]]
    }});
    State::open(&appdata, true)
        .unwrap()
        .checkpoint(
            &fs::read(appdata.join("config.yaml")).unwrap(),
            &old,
            root,
            &[],
            &[],
        )
        .unwrap();
    select(root, BOTH);
    station.offline.store(true, Ordering::SeqCst);
    open(root, T + 120, &station)
        .once(Path::new("site/modules"))
        .unwrap();
    assert!(public(root).get("system").is_none());
    station.offline.store(false, Ordering::SeqCst);
    open(root, T + 240, &station)
        .once(Path::new("site/modules"))
        .unwrap();
    let result = public(root);
    assert_eq!(result["system"]["history"], json!([[T + 240, 27, 63]]));
    assert_eq!(result["system"]["temperatures"], json!([[T + 240, 41.0]]));
    assert!(result.get("_cpuHistoryFrom").is_none());
}
