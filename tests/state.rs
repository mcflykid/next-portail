use next_portal::state::{Attempt, DB_NAME, Measure, Metric, SCHEMA, State};
use rusqlite::Connection;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;

const FIRST: &[u8] = b"version: 1\n# premiere\n...\n";
const SECOND: &[u8] = b"version: 1\n# deuxieme\n...\n";
const EPOCH: i64 = 1_800_000_000;

fn save(state: &mut State, dir: &Path) {
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp": EPOCH, "incidents":[{"kind":"api_plex","start":EPOCH}]}),
            dir,
            &[Attempt {
                source: "plex",
                at: EPOCH,
                success: Some(EPOCH - 5),
            }],
            &[],
        )
        .unwrap();
}

#[test]
fn fresh_private_database_refuses_another_owner_or_runtime_mode() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    assert!(store.configuration().unwrap().is_none());
    assert!(State::open(dir.path(), true).is_err());
    save(&mut store, dir.path());
    drop(store);
    assert_eq!(
        fs::metadata(dir.path().join(DB_NAME))
            .unwrap()
            .permissions()
            .mode()
            & 0o077,
        0
    );
    assert!(State::open(dir.path(), false).is_err());
    let store = State::open(dir.path(), true).unwrap();
    assert_eq!(store.configuration().unwrap().unwrap(), FIRST);
    assert_eq!(store.last_success("plex").unwrap(), Some(EPOCH - 5));
    let out = tempfile::tempdir().unwrap();
    let restored = store.restore(out.path()).unwrap().unwrap();
    assert_eq!(restored["incidents"][0]["start"], EPOCH);
    assert!(out.path().read_dir().unwrap().next().is_none());
}

#[test]
fn only_verified_sheets_move_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    let sheet = stage.path().join("details-plex.json");
    let bytes = br#"[{"title":"Test"}]"#;
    let data = json!({"timestamp":EPOCH, "versions":{"plex":&format!("{:x}",Sha256::digest(bytes))[..20]}});
    fs::write(&sheet, b"wrong bytes").unwrap();
    assert!(
        state
            .checkpoint(SECOND, &data, stage.path(), &[], &[])
            .is_err()
    );
    assert!(state.configuration().unwrap().is_none());
    fs::write(&sheet, bytes).unwrap();
    state
        .checkpoint(FIRST, &data, stage.path(), &[], &[])
        .unwrap();
    let target = tempfile::tempdir().unwrap();
    assert_eq!(state.restore(target.path()).unwrap(), Some(data));
    assert_eq!(
        fs::read(target.path().join("details-plex.json")).unwrap(),
        bytes
    );
    // Le retrait effectif du module retire aussi sa fiche de reprise.
    state
        .checkpoint(
            SECOND,
            &json!({"timestamp":EPOCH+10}),
            stage.path(),
            &[],
            &[],
        )
        .unwrap();
    let empty = tempfile::tempdir().unwrap();
    state.restore(empty.path()).unwrap();
    assert!(!empty.path().join("details-plex.json").exists());
    assert_eq!(state.configuration().unwrap().unwrap(), SECOND);
}

#[test]
fn failures_do_not_erase_the_last_success_or_create_a_zero() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), false).unwrap();
    save(&mut state, dir.path());
    let attempted = Attempt {
        source: "plex",
        at: EPOCH + 300,
        success: None,
    };
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH+300}),
            dir.path(),
            &[attempted],
            &[],
        )
        .unwrap();
    // Un résultat retardé ne peut faire reculer le succès d’une source.
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH+305}),
            dir.path(),
            &[Attempt {
                source: "plex",
                at: EPOCH + 300,
                success: Some(EPOCH - 90),
            }],
            &[],
        )
        .unwrap();
    drop(state);
    let state = State::open(dir.path(), false).unwrap();
    assert_eq!(state.last_attempt("plex").unwrap(), Some(EPOCH + 300));
    assert_eq!(state.last_success("plex").unwrap(), Some(EPOCH - 5));
    assert_eq!(state.last_success("unknown").unwrap(), None);
    assert!(state.history(Metric::Cpu, EPOCH + 300).unwrap().is_empty());
}

#[test]
fn history_is_bounded_even_across_restarts_and_does_not_duplicate_a_bucket() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    let mut measures = vec![];
    for day in 0..400 {
        measures.push(Measure {
            metric: Metric::Cpu,
            at: EPOCH - day * 86400,
            value: 10.,
        });
    }
    measures.push(Measure {
        metric: Metric::Cpu,
        at: EPOCH + 1,
        value: 35.,
    });
    measures.push(Measure {
        metric: Metric::Cpu,
        at: EPOCH + 2,
        value: f64::NAN,
    });
    measures.push(Measure {
        metric: Metric::Cpu,
        at: EPOCH + 3,
        value: 150.,
    });
    measures.push(Measure {
        metric: Metric::Cpu,
        at: EPOCH + 10000,
        value: 88.,
    });
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH+10}),
            dir.path(),
            &[],
            &measures,
        )
        .unwrap();
    drop(state);
    let state = State::open(dir.path(), true).unwrap();
    let history = state.history(Metric::Cpu, EPOCH + 10).unwrap();
    assert_eq!(history.len(), 366);
    assert_eq!(history.last().copied(), Some((EPOCH + 1, 35.)));
    assert!(state.history(Metric::Ram, EPOCH + 10).unwrap().is_empty());
    assert!(
        state
            .history(Metric::Cpu, EPOCH + 400 * 86400)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn foreign_future_and_corrupt_databases_are_preserved() {
    for version in [0, SCHEMA + 1] {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_NAME);
        if version > 0 {
            drop(State::open(dir.path(), true).unwrap())
        }
        let connection = Connection::open(&db).unwrap();
        connection
            .execute_batch("CREATE TABLE protected(x); INSERT INTO protected VALUES ('keep');")
            .unwrap();
        connection
            .pragma_update(None, "user_version", version)
            .unwrap();
        drop(connection);
        let before = fs::read(&db).unwrap();
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(&db).unwrap(), before);
    }
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join(DB_NAME);
    fs::write(&db, b"this is not SQLite").unwrap();
    assert!(State::open(dir.path(), true).is_err());
    assert_eq!(fs::read(&db).unwrap(), b"this is not SQLite");
}

#[test]
fn refuses_symlinks_and_an_alias_of_a_foreign_database() {
    for name in [DB_NAME, ".portal.lock", &format!("{DB_NAME}-journal")] {
        let dir = tempfile::tempdir().unwrap();
        let foreign = dir.path().join("keep");
        fs::write(&foreign, b"unchanged").unwrap();
        symlink(&foreign, dir.path().join(name)).unwrap();
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"unchanged");
    }
    let dir = tempfile::tempdir().unwrap();
    let foreign = dir.path().join("keep");
    fs::write(&foreign, b"").unwrap();
    fs::hard_link(&foreign, dir.path().join(DB_NAME)).unwrap();
    assert!(State::open(dir.path(), true).is_err());
    assert_eq!(fs::metadata(foreign).unwrap().len(), 0);
}

#[test]
fn interruption_mid_transaction_preserves_the_previous_checkpoint() {
    if let Some(path) = std::env::var_os("PORTAL_TEST_ABORT_DB") {
        let connection = Connection::open_with_flags(
            Path::new(&path),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .unwrap();
        connection.execute_batch("PRAGMA cache_size=2; BEGIN IMMEDIATE; UPDATE documents SET content=zeroblob(524288);").unwrap();
        // Sortie sans Drop ni COMMIT, comme un arrêt brutal du collecteur.
        std::process::exit(42);
    }
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    save(&mut state, dir.path());
    drop(state);
    let child = Command::new(std::env::current_exe().unwrap())
        .env_clear()
        .env("PORTAL_TEST_ABORT_DB", dir.path().join(DB_NAME))
        .args([
            "--exact",
            "interruption_mid_transaction_preserves_the_previous_checkpoint",
        ])
        .output()
        .unwrap();
    assert_eq!(child.status.code(), Some(42));
    let state = State::open(dir.path(), true).unwrap();
    assert_eq!(state.configuration().unwrap().unwrap(), FIRST);
    assert_eq!(state.last_success("plex").unwrap(), Some(EPOCH - 5));
}
