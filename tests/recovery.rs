use next_portal::{Context, engine::Engine};
use serde_json::{Value, json};
use std::fs;

fn calendar_modules() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for id in ["releases", "radarr", "sonarr"] {
        let dir = root.path().join(id);
        fs::create_dir(&dir).unwrap();
        let spec = if id == "releases" {
            json!({"sources":["releases"], "refreshSeconds":1800})
        } else {
            json!({})
        };
        fs::write(dir.join("module.json"), spec.to_string()).unwrap();
    }
    root
}

#[test]
fn restart_never_restores_yesterdays_calendar() {
    let boundary = next_portal::config::timezone()
        .to_timestamp(jiff::civil::date(2026, 1, 16).at(0, 0, 0, 0))
        .unwrap()
        .as_second();
    let root = calendar_modules();
    let out = tempfile::tempdir().unwrap();
    let sheet = out.path().join("details-releases.json");
    let ctx = Context::mock(boundary - 20, |service, path| {
        assert_eq!(
            path,
            "/api/v3/calendar?start=2026-01-15&end=2026-01-22&includeSeries=true"
        );
        let data = match service {
            "radarr" => json!([
                {"title":"Film","digitalRelease":"2026-01-15T12:00:00Z"},
                {"title":"Hors période","digitalRelease":"2026-01-22"}
            ]),
            "sonarr" => json!([{"series":{"title":"Série"},"airDate":"2026-01-21"}]),
            _ => panic!("source inattendue"),
        };
        Ok(data.to_string().into_bytes())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    assert_eq!(engine.once(root.path()).unwrap()["releases"]["count"], 2);
    let entries: serde_json::Value = serde_json::from_slice(&fs::read(&sheet).unwrap()).unwrap();
    assert_eq!(
        entries,
        json!([
            ["2026-01-15", "Film", "Film", null],
            ["2026-01-21", "Épisode", "Série", null],
        ])
    );
    drop(engine);

    for now in [boundary - 2, boundary] {
        let ctx = Context::mock(now, |_, _| Err("http"));
        let mut engine = Engine::open(ctx, out.path()).unwrap();
        let data = engine.once(root.path()).unwrap();
        assert_eq!(data["failures"]["releases"]["reason"], "http");
        if now < boundary {
            assert_eq!(data["stale"]["releases"], boundary - 20);
            assert_eq!(data["releases"]["count"], 2);
            assert!(sheet.is_file());
        } else {
            assert!(data["releases"].is_null());
            assert!(data["stale"]["releases"].is_null());
            assert!(data["versions"]["releases"].is_null());
            assert!(!sheet.exists());
        }
    }
}

#[test]
fn keep_only_matching_sheets_with_original_timestamp() {
    for (age, corrupt, expected) in [(12, false, true), (12, true, false), (3601, false, false)] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let dir = root.path().join("plex");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("module.json"), r#"{"sources":["plex"]}"#).unwrap();
        let ctx = Context::mock(1000, |_, _| {
            Ok(br#"<MediaContainer><Video type="movie" title="Test" viewOffset="32000" duration="60000"/></MediaContainer>"#.to_vec())
        });
        let mut engine = Engine::open(ctx, out.path()).unwrap();
        let d = engine.once(root.path()).unwrap();
        let revision = d["versions"]["plex"].as_str().unwrap().to_string();
        drop(engine);
        let sheet = out.path().join("details-plex.json");
        if corrupt {
            fs::write(&sheet, b"[{}]").unwrap()
        }
        let ctx = Context::mock(1000 + age, |_, _| Err("hidden-example"));
        let mut restart = Engine::open(ctx, out.path()).unwrap();
        let d = restart.once(root.path()).unwrap();
        assert_eq!(d["failures"]["plex"]["reason"], "invalid");
        assert!(!d.to_string().contains("hidden-example"));
        assert_eq!(d["plex"].is_array(), expected);
        assert_eq!(sheet.exists(), expected);
        if expected {
            assert_eq!(d["stale"]["plex"], 1000);
            assert_eq!(d["versions"]["plex"], revision);
            // L’absence d’état du lecteur ne prouve aucune lecture.
            assert_eq!(
                d["plex"],
                json!([{"playing":false,"paused":false,"buffering":false}])
            );
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(&sheet).unwrap()).unwrap(),
                json!([{"title":"Session Plex"}])
            );
            assert_eq!(restart.publish().unwrap()["incidents"][0]["attempts"], 1);
        } else {
            assert_eq!(d["versions"], json!({}));
        }
    }
}
#[test]
fn restart_discards_sheets_if_catalog_owners_changed() {
    for (app, key) in [("releases", "releases"), ("seerr", "requests")] {
        let out = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        for id in [app, "radarr", "sonarr"] {
            fs::create_dir(p.join(id)).unwrap();
            fs::write(
                p.join(id).join("module.json"),
                json!({"sources":[key]}).to_string(),
            )
            .unwrap();
        }
        let ctx = || Context::mock(20000, |_, _| Err("http"));
        let mut engine = Engine::open(ctx(), out.path()).unwrap();
        let mut previous = engine.once(p).unwrap().clone();
        drop(engine);
        let sheet = out.path().join(format!("details-{key}.json"));
        use sha2::{Digest, Sha256};
        let bytes = b"[[1]]";
        fs::write(&sheet, bytes).unwrap();
        previous["versions"][key] = json!(&format!("{:x}", Sha256::digest(bytes))[..20]);
        previous["observed"][key] = json!(19990);
        previous[key] = json!({"count":1});
        fs::write(out.path().join("cadrans.json"), previous.to_string()).unwrap();
        let mut engine = Engine::open(ctx(), out.path()).unwrap();
        assert_eq!(engine.once(p).unwrap()[key]["count"], 1);
        drop(engine);
        fs::rename(p.join("radarr"), p.join("_removed")).unwrap();
        let mut engine = Engine::open(ctx(), out.path()).unwrap();
        assert!(engine.once(p).unwrap()[key].is_null());
        assert!(!sheet.exists());
    }
}

#[test]
fn catalog_change_cannot_restore_a_removed_gallery() {
    let out = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    for id in ["additions", "radarr", "sonarr"] {
        fs::create_dir(p.join(id)).unwrap();
        fs::write(
            p.join(id).join("module.json"),
            if id == "additions" {
                r#"{"sources":["additions"]}"#
            } else {
                "{}"
            },
        )
        .unwrap();
    }
    let ctx = Context::mock(20000, |_, path| {
        match path{
   "/library/sections"=>Ok(br#"<MediaContainer><Directory type="movie" key="1"/><Directory type="show" key="2"/></MediaContainer>"#.to_vec()),
   p if p.contains("/2/")=>Ok(br#"<MediaContainer><Video title="Test" type="episode" addedAt="19900" ratingKey="2" grandparentRatingKey="3" grandparentTitle="Cycle"/></MediaContainer>"#.to_vec()),
   _=>Ok(br#"<MediaContainer><Video title="Test" type="movie" addedAt="19900" ratingKey="1"/></MediaContainer>"#.to_vec())
 }
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    let d = engine.once(p).unwrap();
    assert_eq!(d["additions"]["counts"]["Films"], 1);
    assert_eq!(d["additions"]["counts"]["Séries"], 1);
    drop(engine);
    fs::rename(p.join("radarr"), p.join("_removed")).unwrap();
    let mut restart = Engine::open(Context::mock(20100, |_, _| Err("http")), out.path()).unwrap();
    let d = restart.once(p).unwrap();
    assert_eq!(d["stale"]["additions"], 20000);
    let sheet = fs::read_to_string(out.path().join("nouveautes.json")).unwrap();
    assert!(sheet.contains("Séries"));
    assert!(!sheet.contains("Films"));
    assert!(!d.to_string().contains("Films"));
}
