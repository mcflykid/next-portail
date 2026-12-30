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
    delay: i64,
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
            json!({"items":[{"created":iso(now-station.delay),"stats":stats}]})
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

#[test]
fn a_delayed_temperature_waits_for_an_authorized_sample() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let modules = Path::new("site/modules");
    let station = Arc::new(Station {
        delay: 30,
        ..Station::default()
    });
    select(root, BOTH);
    open(root, T + 120, &station).once(modules).unwrap();
    select(root, &["ram"]);
    open(root, T + 240, &station).once(modules).unwrap();
    select(root, BOTH);
    for (at, offline) in [(360, false), (370, true), (390, false), (400, true)] {
        station.offline.store(offline, Ordering::SeqCst);
        let mut engine = open(root, T + at, &station);
        let frame = engine.once(modules).unwrap();
        let current = public(root);
        assert!(current["system"].get("_tempAt").is_none());
        for system in [&current["system"], &frame["system"]] {
            assert_eq!(system["cpu"], 27);
            if at < 390 {
                assert_eq!(system["temperatures"], json!([]));
                assert!(
                    system.get("temp").is_none(),
                    "température antérieure au retour CPU"
                );
            } else {
                assert_eq!(system["temperatures"], json!([[T + 360, 41.0]]));
                assert_eq!(system["temp"], 41);
            }
        }
    }
}

#[test]
fn a_checkpoint_without_an_authorized_thermal_point_cannot_restore_the_scalar() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    select(root, BOTH);
    let appdata = root.join("appdata");
    let old = json!({"timestamp":T+360,"observed":{"system":T+360},"_cpuHistoryFrom":T+360,
        "_origins":station_origins(root),
        "system":{"cpu":27,"ram":63,"temp":41,"temperatures":[],"history":[[T+360,27,63]]}});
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
    let station = Arc::new(Station::default());
    station.offline.store(true, Ordering::SeqCst);
    open(root, T + 380, &station)
        .once(Path::new("site/modules"))
        .unwrap();
    let current = public(root);
    assert_eq!(current["system"]["cpu"], 27);
    assert!(current["system"].get("temp").is_none());
}

// Les témoins manuels qui *doivent* restaurer la charge CPU réutilisent
// l’origine de cette installation, sans inventer d’accès ni de clé de test.
fn station_origins(root: &Path) -> Value {
    let station = Arc::new(Station::default());
    let mut engine = open(root, T, &station);
    let result = engine.once(Path::new("site/modules")).unwrap();
    assert!(result["_origins"]["system"].is_array());
    result["_origins"].clone()
}

fn two_scans_without_publication(restart: bool) {
    let modules = Path::new("site/modules");
    for id in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let station = Arc::new(Station::default());
        select(root, BOTH);
        let mut engine = open(root, T, &station);
        engine.once(modules).unwrap();
        select(root, &[*id]);
        if restart {
            drop(engine);
            engine = open(root, T + 120, &station);
        }
        engine.scan(modules).unwrap();
        select(root, BOTH);
        station.offline.store(true, Ordering::SeqCst);
        only(engine.once(modules).unwrap(), id);
        only(&public(root), id);
        drop(engine);
        station.offline.store(false, Ordering::SeqCst);
        open(root, T + 240, &station).once(modules).unwrap();
        let current = public(root);
        let first = &current["system"]["history"][0];
        if *id == "ram" {
            assert_eq!(first, &json!([T, null, 63]));
            assert_eq!(current["system"]["temperatures"], json!([[T + 240, 41.0]]));
        } else {
            assert_eq!(first, &json!([T, 27, null]));
            assert_eq!(
                current["system"]["temperatures"],
                json!([[T, 36.0], [T + 240, 41.0]])
            );
        }
    }
}

#[test]
fn hot_withdrawal_survives_two_scans_without_publication() {
    two_scans_without_publication(false);
}

#[test]
fn withdrawal_at_restart_survives_two_scans_without_publication() {
    two_scans_without_publication(true);
}

#[test]
fn an_old_mixed_history_is_restricted_even_when_the_unowned_scalar_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    select(root, BOTH);
    let appdata = root.join("appdata");
    // Ancien état issu de deux scans, avec la RAM uniquement dans l'historique.
    let old = json!({"timestamp":T,"observed":{"system":T},"_cpuHistoryFrom":0,
        "_origins":station_origins(root),
        "system":{"cpu":27,"history":[[T,27,63]]}});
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
    let station = Arc::new(Station::default());
    station.offline.store(true, Ordering::SeqCst);
    select(root, &["cpu"]);
    let mut engine = open(root, T + 120, &station);
    let modules = Path::new("site/modules");
    engine.scan(modules).unwrap();
    select(root, BOTH);
    only(engine.once(modules).unwrap(), "cpu");
    only(&public(root), "cpu");
}

#[test]
fn a_new_owner_waits_for_its_first_real_attempt() {
    for (first, new) in [("cpu", "ram"), ("ram", "cpu")] {
        for restart in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let station = Arc::new(Station::default());
            let modules = Path::new("site/modules");
            select(root, &[first, "alerts"]);
            let mut engine = open(root, T, &station);
            engine.once(modules).unwrap();
            assert_eq!(public(root)["status"][first]["lastSuccess"], T);
            select(root, &[first, new, "alerts"]);
            let path = root.join("appdata/config.yaml");
            let yaml = fs::read_to_string(&path).unwrap();
            fs::write(
                path,
                yaml.replace("confirmation_s: 120", "confirmation_s: 30"),
            )
            .unwrap();
            if restart {
                drop(engine);
                engine = open(root, T + 30, &station);
            }
            engine.scan(modules).unwrap();
            engine.publish().unwrap();
            let waiting = public(root);
            assert_eq!(waiting["status"][first]["lastSuccess"], T);
            assert_eq!(
                waiting["status"][new],
                json!({"state":"waiting","attempt":null,"lastSuccess":null}),
                "{first} puis {new}, redémarrage {restart}"
            );
            station.offline.store(true, Ordering::SeqCst);
            let private = engine.once(modules).unwrap();
            let event = &private["_report"]["memory"][format!("collect_{new}")];
            assert_eq!(event["started"], if restart { T + 30 } else { T });
            assert!(event["since"].is_null(), "une seule tentative réelle");
            let after = public(root);
            assert_eq!(after["status"][new]["state"], "unavailable");
            assert!(after["status"][new]["lastSuccess"].is_null());
            assert_eq!(
                after["status"][new]["attempt"],
                if restart { T + 30 } else { T }
            );
            assert_eq!(after["status"][first]["lastSuccess"], T);
        }
    }
}

#[test]
fn missing_owner_origin_cannot_restore_an_old_column_from_a_shared_snapshot() {
    for (kept, removed) in [("cpu", "ram"), ("ram", "cpu")] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let station = Arc::new(Station::default());
        let modules = Path::new("site/modules");
        select(root, BOTH);
        let mut old = open(root, T, &station).once(modules).unwrap().clone();
        let key = format!("system.{removed}");
        assert!(
            old["_origins"]
                .as_object_mut()
                .unwrap()
                .remove(&key)
                .is_some()
        );
        // L’intégrité du document est valide mais un titulaire n’est pas attesté.
        let appdata = root.join("appdata");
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
        station.offline.store(true, Ordering::SeqCst);
        let mut engine = open(root, T + 120, &station);
        only(engine.once(modules).unwrap(), kept);
        only(&public(root), kept);
    }
}

// Conserver la preuve de la source et celle du voisin. Seul l’instantané
// perd une attribution, sans altérer la base ni les dates indépendantes.
fn resume_without_origin(root: &Path, mut old: Value, label: &str) -> [Value; 2] {
    let (source, _) = label.split_once('.').unwrap();
    assert_eq!(old["observed"][source], T);
    assert!(old["_origins"][source].is_array());
    assert!(
        old["_origins"]
            .as_object_mut()
            .unwrap()
            .remove(label)
            .is_some()
    );
    let appdata = root.join("appdata");
    State::open(&appdata, true)
        .unwrap()
        .checkpoint(
            &fs::read(appdata.join("config.yaml")).unwrap(),
            &old,
            &root.join("out"),
            &[],
            &[],
        )
        .unwrap();
    // Recréer la sortie pour que SQLite soit la seule reprise possible.
    fs::rename(root.join("out"), root.join("before")).unwrap();
    let offline = Arc::new(Station::default());
    offline.offline.store(true, Ordering::SeqCst);
    open(root, T + 120, &offline)
        .once(Path::new("site/modules"))
        .unwrap();
    let restored = tempfile::tempdir().unwrap();
    let private = State::open(&appdata, true)
        .unwrap()
        .restore(restored.path())
        .unwrap()
        .unwrap();
    assert_eq!(private["failures"][source]["at"], T + 120);
    [public(root), private]
}

#[test]
fn missing_ram_origin_retires_totals_without_a_scalar_or_a_history_point() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    select(root, BOTH);
    let mut old = open(root, T, &Arc::new(Station::default()))
        .once(Path::new("site/modules"))
        .unwrap()
        .clone();
    let system = &mut old["system"];
    system.as_object_mut().unwrap().remove("ram");
    system["history"][0][2] = Value::Null;
    for (field, value) in [("total", 16.), ("used", 10.), ("free", 6.)] {
        assert_eq!(system[field].as_f64(), Some(value));
    }
    for frame in resume_without_origin(root, old, "system.ram") {
        only(&frame, "cpu");
        assert_eq!(frame["system"]["cpu"], 27);
        assert_eq!(frame["system"]["temp"], 41);
        assert_eq!(frame["stale"]["system"], T);
    }
}

#[test]
fn missing_owner_origin_retires_a_column_found_only_in_history() {
    for (kept, removed, column) in [("cpu", "ram", 2), ("ram", "cpu", 1)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        select(root, BOTH);
        let mut old = open(root, T, &Arc::new(Station::default()))
            .once(Path::new("site/modules"))
            .unwrap()
            .clone();
        assert!(old["system"]["history"][0][column].is_number());
        old["system"]
            .as_object_mut()
            .unwrap()
            .retain(|field, _| field == kept || field == "history");
        if removed == "cpu" {
            old["_cpuHistoryFrom"] = Value::Null;
        }
        for frame in resume_without_origin(root, old, &format!("system.{removed}")) {
            only(&frame, kept);
            assert_eq!(frame["stale"]["system"], T);
        }
    }
}

fn shared_inventory(root: &Path) -> Value {
    let rows = "  - {id: raid, categorie: accueil}
  - {id: storage, categorie: accueil}
  - {id: airvpn, categorie: accueil, lien: 'https://vpn.example.invalid/'}
  - {id: dockhand, categorie: accueil, lien: 'https://dockhand.example.invalid/'}
raccourcis: []";
    let appdata = root.join("appdata");
    fs::create_dir(&appdata).unwrap();
    fs::write(
        appdata.join("config.yaml"),
        EXAMPLE.replace("raccourcis: []", rows),
    )
    .unwrap();
    let ctx = Context::mock(T, |service, path| {
        let response = match service {
            "docker" => json!([{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]),
            "beszel" if path.contains("auth-with-password") => json!({"token":"test"}),
            "beszel" if path.contains("/systems/") => json!({
                "page":1,"perPage":100,"totalPages":1,"totalItems":1,
                "items":[{"id":"test","status":"up"}]
            }),
            "beszel" if path.contains("/smart_devices/") => json!({
                "page":1,"perPage":100,"totalPages":1,"totalItems":2,
                "items":[{"id":"array","type":"mdraid","state":"PASSED",
                    "attributes":[{"n":"ArrayState","rs":"clean"}]},
                    {"id":"disk","name":"sda","type":"sat","state":"PASSED","temp":32}]
            }),
            "beszel" if path.contains("/system_stats/") => json!({"items":[{
                "created":jiff::Timestamp::from_second(T).unwrap().to_string(),
                "stats":{"efs":{"data":{"d":32,"du":10}}}
            }]}),
            _ => return Err("unavailable"),
        };
        Ok(response.to_string().into_bytes())
    });
    let mut engine = Engine::managed(ctx, &root.join("out"), &appdata).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(Path::new("site/modules")).unwrap().clone()
}

#[test]
fn missing_storage_origin_keeps_raid_and_smart_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = shared_inventory(root);
    assert_eq!(old["storage"]["data"]["free"].as_f64(), Some(22.));
    for frame in resume_without_origin(root, old, "volumes.storage") {
        assert!(frame.get("storage").is_none());
        assert!(frame["stale"].get("storage").is_none());
        assert_eq!(frame["raid"], "healthy");
        assert_eq!(frame["disks"][0]["ok"], true);
        assert_eq!(frame["disks"][0]["temp"], 32.);
        assert_eq!(frame["stale"]["raid"], T);
    }
}

#[test]
fn missing_dockhand_origin_keeps_the_tunnel_without_maintenance() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = shared_inventory(root);
    assert_eq!(old["maintenance"]["total"], 1);
    for frame in resume_without_origin(root, old, "services.dockhand") {
        assert!(frame.get("maintenance").is_none());
        assert!(frame["stale"].get("maintenance").is_none());
        assert_eq!(frame["vpn"], "healthy");
        assert_eq!(frame["stale"]["vpn"], T);
    }
}
