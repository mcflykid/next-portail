use super::super::tests::{catalog, legacy, values};
use super::*;
use serde_json::json;
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::{TempDir, tempdir};

fn env() -> (TempDir, Catalog, Vec<u8>) {
    let dir = tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let src = legacy();
    let live = dir.path().join("config.yaml");
    fs::write(&live, &src).unwrap();
    fs::set_permissions(live, fs::Permissions::from_mode(0o600)).unwrap();
    (dir, catalog(), src)
}
fn patch(source: &[u8], cat: &Catalog) -> Vec<u8> {
    let rev = View::read(source, cat, &[9; 32]).unwrap().private()["revision"].clone();
    serde_json::to_vec(&json!({"revision":rev,"valeurs":values()})).unwrap()
}

#[test]
fn previous_file_is_exact_first_snapshot_survives_and_old_revision_is_refused() {
    let (dir, cat, src) = env();
    let root = dir.path();
    let request = patch(&src, &cat);
    let live = root.join("config.yaml");
    let ack = save(root, &cat, &[9; 32], &request, || Ok(42)).unwrap();
    assert_eq!(ack.0, 42);
    let next = fs::read(&live).unwrap();
    assert_ne!(src, next);
    assert_eq!(
        ack.1.private(),
        View::read(&next, &cat, &[9; 32]).unwrap().private()
    );
    assert_eq!(fs::read(root.join(PREVIOUS)).unwrap(), src);
    assert_eq!(fs::read(root.join(ORIGINAL)).unwrap(), src);
    assert!(matches!(
        save(root, &cat, &[9; 32], &request, || Ok(())),
        Err(Refusal::Conflict)
    ));
    let mut second: serde_json::Value = serde_json::from_slice(&patch(&next, &cat)).unwrap();
    second["valeurs"]["animations"] = json!(false);
    save(
        root,
        &cat,
        &[9; 32],
        &serde_json::to_vec(&second).unwrap(),
        || Ok(()),
    )
    .unwrap();
    assert_eq!(fs::read(root.join(PREVIOUS)).unwrap(), next);
    assert_eq!(fs::read(root.join(ORIGINAL)).unwrap(), src);
    let latest = fs::read(&live).unwrap();
    let reread = View::read(&latest, &cat, &[9; 32]).unwrap();
    assert_eq!(reread.appearance()["animations"], false);
    for path in [live, root.join(PREVIOUS), root.join(ORIGINAL)] {
        let meta = path.symlink_metadata().unwrap();
        assert_eq!(meta.mode() & 0o777, 0o600);
        assert_eq!(meta.nlink(), 1);
    }
}

#[test]
fn revocation_and_concurrent_external_replacement_cannot_commit_the_staged_body() {
    let (dir, cat, src) = env();
    let root = dir.path();
    let path = root.join("config.yaml");
    let request = patch(&src, &cat);
    let result = save::<()>(root, &cat, &[9; 32], &request, || Err(Refusal::Unavailable));
    assert!(matches!(result, Err(Refusal::Unavailable)));
    assert_eq!(fs::read(&path).unwrap(), src);
    let edited = [b"# edition\n".as_slice(), src.as_slice()].concat();
    let result = save(root, &cat, &[9; 32], &request, || {
        let tmp = root.join("edition");
        fs::write(&tmp, &edited).unwrap();
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).unwrap();
        fs::rename(tmp, &path).unwrap();
        Ok(())
    });
    assert!(matches!(result, Err(Refusal::Conflict)));
    assert_eq!(fs::read(&path).unwrap(), edited);
    assert!(!root.join(PREVIOUS).exists());
    assert!(fs::read_dir(root).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".edition.")
    }));
}

#[test]
fn a_concurrent_writer_or_unsafe_path_is_rejected_without_overwriting_the_source() {
    let (dir, cat, source) = env();
    let root = dir.path();
    let request = patch(&source, &cat);
    let path = root.join("config.yaml");
    let old = root.join("conserve");
    fs::hard_link(&path, &old).unwrap();
    let run = || save(root, &cat, &[9; 32], &request, || Ok(()));
    assert!(run().is_err());
    fs::remove_file(&path).unwrap();
    symlink(&old, &path).unwrap();
    assert!(run().is_err());
    fs::remove_file(&path).unwrap();
    fs::rename(&old, &path).unwrap();
    symlink(&path, root.join(PREVIOUS)).unwrap();
    assert!(run().is_err());
    fs::remove_file(root.join(PREVIOUS)).unwrap();
    let first = save(root, &cat, &[9; 32], &request, || {
        assert!(matches!(run(), Err(Refusal::Conflict)));
        Ok(())
    });
    first.unwrap();
    assert_eq!(fs::read(root.join(PREVIOUS)).unwrap(), source);
}

#[test]
fn an_interrupted_first_exchange_freezes_writes_and_preserves_both_documents() {
    for swapped in [false, true] {
        let (dir, cat, source) = env();
        let root = dir.path();
        let live = root.join("config.yaml");
        let next = View::read(&source, &cat, &[9; 32])
            .unwrap()
            .change(&patch(&source, &cat), &cat)
            .unwrap();
        let stage = files::temporary(root, "edition").unwrap();
        fs::write(&stage, &next).unwrap();
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o600)).unwrap();
        if swapped {
            files::exchange(&stage, &live).unwrap()
        }
        let original_live = fs::read(&live).unwrap();
        let original_stage = fs::read(&stage).unwrap();
        let mut req: serde_json::Value =
            serde_json::from_slice(&patch(&original_live, &cat)).unwrap();
        req["valeurs"]["animations"] = json!(false);
        assert!(matches!(
            save(
                root,
                &cat,
                &[9; 32],
                &serde_json::to_vec(&req).unwrap(),
                || Ok(())
            ),
            Err(Refusal::Uncertain)
        ));
        assert_eq!(fs::read(live).unwrap(), original_live);
        assert_eq!(fs::read(stage).unwrap(), original_stage);
        assert!(!root.join(ORIGINAL).exists() && !root.join(PREVIOUS).exists());
    }
}

#[test]
fn unchanged_body_rechecks_the_file_before_acknowledgment() {
    let (dir, cat, src) = env();
    let live = dir.path().join("config.yaml");
    let next = View::read(&src, &cat, &[9; 32])
        .unwrap()
        .change(&patch(&src, &cat), &cat)
        .unwrap();
    fs::write(&live, &next).unwrap();
    let req = patch(&next, &cat);
    assert!(
        View::read(&next, &cat, &[9; 32])
            .unwrap()
            .change(&req, &cat)
            .unwrap()
            == next
    );
    let concurrent = [b"# autre\n".as_slice(), next.as_slice()].concat();
    let ack = save(dir.path(), &cat, &[9; 32], &req, || {
        fs::write(&live, &concurrent).unwrap();
        Ok(())
    });
    assert!(matches!(ack, Err(Refusal::Conflict)));
    assert!(fs::read(live).unwrap() == concurrent);
}
