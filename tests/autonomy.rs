use next_portal::{Context, engine::Engine};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

fn install(root: &Path, id: &str, key: &str) {
    let folder = root.join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("module.json"),
        json!({"sources":[key],"refreshSeconds":1,"private":"hidden-example","name":"Demo"})
            .to_string(),
    )
    .unwrap();
    fs::write(folder.join("widget.js"), "export const value=1;").unwrap();
    fs::write(folder.join("connector.py"), "hidden-example").unwrap();
}
#[test]
fn projection_recovers_then_removes_only_the_missing_module() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut engine = Engine::open(Context::mock(1, |_, _| Err("http")), out.path()).unwrap();
    for name in ["custom", "other"] {
        install(root.path(), name, "demo");
    }
    engine.scan(root.path()).unwrap();
    let file = out.path().join("modules/custom/widget.js");
    fs::remove_file(&file).unwrap();
    engine.scan(root.path()).unwrap();
    assert!(file.is_file());
    fs::rename(root.path().join("custom"), root.path().join("_removed")).unwrap();
    engine.scan(root.path()).unwrap();
    assert!(!file.exists());
    assert!(out.path().join("modules/other/widget.js").is_file());
}

#[test]
fn links_require_an_exact_icon_name_servable_by_caddy() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (id, icon, filename) in [
        ("valid", Some("app-1.svg"), Some("app-1.svg")),
        ("bitmap", Some("app_2.png"), Some("app_2.png")),
        ("no-reference", None, Some("app.svg")),
        ("missing", Some("app.svg"), None),
        ("extension", Some("app.svg"), Some("app.png")),
        ("case", Some("app.svg"), Some("App.svg")),
        ("uppercase", Some("App.svg"), Some("App.svg")),
        ("suffix", Some("app.svg"), Some("app.SVG")),
    ] {
        let dir = root.path().join(id);
        fs::create_dir(&dir).unwrap();
        let mut spec =
            json!({"name":"Application","access":"web","url":"https://example.invalid/"});
        if let Some(icon) = icon {
            spec["icon"] = json!(icon);
        }
        fs::write(dir.join("module.json"), spec.to_string()).unwrap();
        if let Some(name) = filename {
            fs::write(dir.join(name), b"icon").unwrap();
        }
    }
    let mut engine = Engine::open(Context::offline(), out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let catalog = fs::read_to_string(out.path().join("portal/modules.txt")).unwrap();
    let ids = catalog
        .lines()
        .skip(1)
        .map(|row| row.split_once(' ').unwrap().0)
        .collect::<Vec<_>>();
    assert_eq!(ids, ["bitmap", "valid"]);
    for name in ["valid/app-1.svg", "bitmap/app_2.png"] {
        assert_eq!(
            fs::read(out.path().join("modules").join(name)).unwrap(),
            b"icon"
        );
    }
    assert_eq!(fs::read_dir(out.path().join("modules")).unwrap().count(), 2);

    // L'ancienne sortie peut aussi avoir la mauvaise casse, avec des octets identiques.
    drop(engine);
    let target = out.path().join("modules/valid");
    fs::rename(target.join("app-1.svg"), target.join("App-1.svg")).unwrap();
    let mut restarted = Engine::open(Context::offline(), out.path()).unwrap();
    restarted.scan(root.path()).unwrap();
    assert!(
        fs::read_dir(&target)
            .unwrap()
            .any(|entry| entry.unwrap().file_name() == "app-1.svg")
    );
    assert_eq!(fs::read(target.join("app-1.svg")).unwrap(), b"icon");
}

#[test]
fn incomplete_revision_keeps_previous_assets() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut engine = Engine::open(Context::mock(1, |_, _| Err("http")), out.path()).unwrap();
    install(root.path(), "custom", "demo");
    engine.scan(root.path()).unwrap();
    let catalog = out.path().join("portal/modules.txt");
    let original = fs::read(&catalog).unwrap();
    let dir = root.path().join("custom");
    fs::write(dir.join("widget.js"), "export const value=2;").unwrap();
    fs::write(dir.join("style.css"), vec![0; 2_097_153]).unwrap();
    engine.scan(root.path()).unwrap();
    assert_eq!(fs::read(&catalog).unwrap(), original);
    let published = out.path().join("modules/custom/widget.js");
    assert_eq!(
        fs::read_to_string(&published).unwrap(),
        "export const value=1;"
    );
    fs::write(dir.join("style.css"), "body{}").unwrap();
    engine.scan(root.path()).unwrap();
    assert_ne!(fs::read(&catalog).unwrap(), original);
    assert_eq!(
        fs::read_to_string(&published).unwrap(),
        "export const value=2;"
    );
}

#[test]
fn shared_owners_and_runtime_catalog() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let ctx = Context::mock(100, move |s, _| {
        assert_eq!(s, "docker");
        counter.fetch_add(1, Ordering::Relaxed);
        Ok(br#"[{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    for id in ["dockhand", "airvpn"] {
        install(dir, id, "services")
    }
    let d = engine.once(dir).unwrap();
    assert_eq!(d["vpn"], "healthy");
    assert_eq!(d["maintenance"]["total"], 1);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let public = out.path().join("modules/dockhand");
    assert!(!public.join("connector.py").exists());
    let spec = fs::read_to_string(public.join("module.json")).unwrap();
    assert!(!spec.contains("hidden-example") && !spec.contains("sources"));
    fs::write(dir.join("dockhand/module.json"), "{").unwrap();
    assert_eq!(engine.once(dir).unwrap()["maintenance"]["total"], 1);
    fs::rename(dir.join("dockhand"), dir.join("_off")).unwrap();
    let d = engine.once(dir).unwrap();
    assert!(d.get("maintenance").is_none());
    assert_eq!(d["vpn"], "healthy");
    assert!(!public.exists());
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    fs::rename(dir.join("airvpn"), dir.join("_vpn")).unwrap();
    let d = engine.once(dir).unwrap();
    assert!(d.get("vpn").is_none());
    assert!(d["stale"].as_object().unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(out.path().join("portal/modules.txt")).unwrap(),
        "catalog-v1\n"
    );
    install(dir, "airvpn", "services");
    assert_eq!(engine.once(dir).unwrap()["vpn"], "healthy");
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}
#[test]
fn panicking_reader_cannot_block_publication() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    install(root.path(), "c411", "downloads");
    install(root.path(), "dockhand", "services");
    install(root.path(), "airvpn", "services");
    let ctx = Context::mock(1, |service, _| {
        if service == "seedbox" {
            panic!("échec simulé");
        }
        Ok(br#"[{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    let data = engine.once(root.path()).unwrap();
    assert_eq!(data["failures"]["downloads"]["reason"], "invalid");
    assert_eq!(data["vpn"], "healthy");
    assert_eq!(data["maintenance"]["running"], 1);
}

#[test]
fn ignore_late_response_after_removal() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path();
    install(dir, "c411", "downloads");
    let (tx, rx) = mpsc::channel();
    let rx = Mutex::new(rx);
    let (notify, started) = mpsc::channel();
    let ctx = Context::mock(1, move |_, _| {
        notify.send(()).unwrap();
        rx.lock().unwrap().recv().unwrap();
        Ok(br#"{"full_update":true,"torrents":{}}"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(dir).unwrap();
    engine.poll().unwrap();
    started
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    fs::rename(dir.join("c411"), dir.join("_off")).unwrap();
    engine.scan(dir).unwrap();
    tx.send(()).unwrap();
    let d = engine.once(dir).unwrap();
    assert!(d.get("downloads").is_none());
    assert!(!out.path().join("details-downloads.json").exists());
    assert_eq!(d["failures"], json!({}));
}
#[test]
fn shared_posters_survive_until_the_last_consumer_retires() {
    for (first, last) in [("releases", "seerr"), ("seerr", "releases")] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let dir = root.path();
        install(dir, "releases", "releases");
        install(dir, "seerr", "requests");
        install(dir, "radarr", "unused");
        let ctx = Context::offline();
        let mut engine = Engine::open(ctx.clone(), out.path()).unwrap();
        engine.scan(dir).unwrap();
        let cover = "media_poster:radarr:1";
        ctx.cache_put(cover, json!("cover"), 3600);
        for id in [first, last] {
            fs::rename(dir.join(id), dir.join(format!("_{id}"))).unwrap();
            engine.scan(dir).unwrap();
            assert_eq!(ctx.cache_get(cover).is_some(), id == first);
        }
    }
}

#[test]
fn calendar_ignores_retired_provider_and_reloads_after_reinsertion() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path();
    install(dir, "releases", "releases");
    install(dir, "radarr", "unused");
    let (release, gate) = mpsc::channel();
    let gate = Mutex::new(gate);
    let (notify, started) = mpsc::channel();
    let now = next_portal::config::timezone()
        .to_timestamp(jiff::civil::date(2026, 1, 15).at(12, 0, 0, 0))
        .unwrap()
        .as_second();
    let covers = AtomicUsize::new(0);
    let ctx = Context::mock(now, move |service, path| match service {
        "radarr" if path.starts_with("/api/v3/calendar?") => {
            notify.send(()).unwrap();
            gate.lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            Ok(br#"[{"title":"Ancien","digitalRelease":"2026-01-15"}]"#.to_vec())
        }
        "sonarr" if path.starts_with("/api/v3/calendar?") => {
            Ok(br#"[{"seriesId":8,"series":{"title":"Actuel"},"airDate":"2026-01-16"}]"#.to_vec())
        }
        "sonarr" if path == "/api/v3/MediaCover/8/poster-250.jpg" => Ok(vec![
            0xff,
            0xd8,
            0xff,
            covers.fetch_add(1, Ordering::SeqCst) as u8,
        ]),
        _ => panic!("appel inattendu"),
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(dir).unwrap();
    engine.poll().unwrap();
    started
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    fs::rename(dir.join("radarr"), dir.join("_radarr")).unwrap();
    install(dir, "sonarr", "unused");
    engine.scan(dir).unwrap();
    release.send(()).unwrap();
    let data = engine.once(dir).unwrap();
    assert_eq!(data["releases"]["count"], 1);
    assert_eq!(data["observed"]["releases"], now);
    let revision = data["versions"]["releases"].clone();
    let path = out.path().join("details-releases.json");
    let sheet = || serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(sheet()[0][2], "Actuel");
    assert!(sheet()[0][3].is_string());

    fs::rename(dir.join("releases"), dir.join("_releases")).unwrap();
    let data = engine.once(dir).unwrap();
    assert!(data["releases"].is_null() && data["versions"]["releases"].is_null());
    assert!(!path.exists());
    assert!(!out.path().join("modules/releases").exists());
    let catalog = out.path().join("portal/modules.txt");
    assert!(
        !fs::read_to_string(&catalog)
            .unwrap()
            .contains("\nreleases ")
    );
    fs::remove_file(&catalog).unwrap();
    fs::rename(dir.join("_releases"), dir.join("releases")).unwrap();
    let data = engine.once(dir).unwrap();
    assert_eq!(data["releases"]["count"], 1);
    assert!(
        fs::read_to_string(&catalog)
            .unwrap()
            .contains("\nreleases ")
    );
    assert_eq!(sheet()[0][2], "Actuel");
    assert_ne!(
        data["versions"]["releases"], revision,
        "l'affiche doit être relue"
    );
}

#[test]
fn reinsertion_before_completion_ignores_the_previous_worker() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path();
    install(dir, "c411", "downloads");
    let (release, gate) = mpsc::channel();
    let gate = Mutex::new(gate);
    let (notify, started) = mpsc::channel();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let ctx = Context::mock(30, move |_, _| {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            notify.send(()).unwrap();
            gate.lock().unwrap().recv().unwrap();
            return Err("http");
        }
        Ok(br#"{"full_update":true,"torrents":{}}"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(dir).unwrap();
    engine.poll().unwrap();
    started
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    fs::rename(dir.join("c411"), dir.join("_off")).unwrap();
    engine.scan(dir).unwrap();
    fs::rename(dir.join("_off"), dir.join("c411")).unwrap();
    engine.scan(dir).unwrap();
    release.send(()).unwrap();
    let data = engine.once(dir).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        data["downloads"],
        json!({"count":0,"speed":0,"stalled":false,"eta":null,"sharing":0,"freeBytes":null})
    );
    assert_eq!(data["uploads"], json!({"count":0,"speed":0}));
    assert!(!out.path().join("details-downloads.json").exists());
    assert_eq!(data["failures"], json!({}));
}

#[test]
fn symlink_is_never_projected() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path();
    install(dir, "custom", "untrusted");
    std::os::unix::fs::symlink(
        dir.join("custom/connector.py"),
        dir.join("custom/style.css"),
    )
    .unwrap();
    let mut engine = Engine::open(Context::offline(), out.path()).unwrap();
    engine.once(dir).unwrap();
    assert!(!out.path().join("modules/custom/style.css").exists());
    let d: Value =
        serde_json::from_slice(&fs::read(out.path().join("cadrans.json")).unwrap()).unwrap();
    assert_eq!(d["observed"], json!({}));
}
