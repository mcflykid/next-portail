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
        Ok(b"[]".to_vec())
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
        Ok(b"[]".to_vec())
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
    assert_eq!(data["downloads"], json!([]));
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
