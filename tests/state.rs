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

// Les témoins anciens sont construits à partir d’une base fraîche. Une
// simple baisse du numéro de version laisserait le schéma v4 en place et
// ferait échouer les essais avant le contrôle des données visé.
fn restore_v3_schema(db: &Connection) {
    db.execute_batch(
        "ALTER TABLE observations DROP COLUMN origin;
         ALTER TABLE measures DROP COLUMN origin;
         DELETE FROM documents WHERE name='origin-seed';
         PRAGMA user_version=3;",
    )
    .unwrap();
}

const A: [u8; 32] = [17; 32];
const B: [u8; 32] = [42; 32];

fn bind(state: &mut State, origin: [u8; 32]) {
    state.bind_origins([("system.cpu", origin)].into(), [("cpu", origin)].into());
}

fn point(state: &mut State, dir: &Path, at: i64, reading: Option<f64>) {
    let measures = reading.map(|value| Measure {
        metric: Metric::Cpu,
        at,
        value,
    });
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp":at}),
            dir,
            &[Attempt {
                source: "system.cpu",
                at,
                success: reading.map(|_| at),
            }],
            measures.as_slice(),
        )
        .unwrap();
}

#[test]
fn origin_changes_never_adopt_a_success_or_mix_a_metric_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut state = State::open(path, true).unwrap();
    bind(&mut state, A);
    point(&mut state, path, EPOCH - 86400, Some(12.));
    point(&mut state, path, EPOCH, Some(13.));
    drop(state);
    let mut state = State::open(path, true).unwrap();
    bind(&mut state, B);
    assert_eq!(state.last_attempt("system.cpu").unwrap(), None);
    assert_eq!(state.last_success("system.cpu").unwrap(), None);
    assert!(state.history(Metric::Cpu, EPOCH).unwrap().is_empty());
    point(&mut state, path, EPOCH, None);
    assert_eq!(state.last_attempt("system.cpu").unwrap(), Some(EPOCH));
    assert_eq!(state.last_success("system.cpu").unwrap(), None);
    bind(&mut state, A);
    assert_eq!(
        state.history(Metric::Cpu, EPOCH).unwrap(),
        [(EPOCH - 86400, 12.), (EPOCH, 13.)]
    );
    bind(&mut state, B);
    point(&mut state, path, EPOCH, Some(30.));
    point(&mut state, path, EPOCH + 1, None);
    assert_eq!(state.last_success("system.cpu").unwrap(), Some(EPOCH));
    assert_eq!(
        state.history(Metric::Cpu, EPOCH + 1).unwrap(),
        [(EPOCH, 30.)]
    );
    bind(&mut state, A);
    assert_eq!(
        state.history(Metric::Cpu, EPOCH + 1).unwrap(),
        [(EPOCH - 86400, 12.)]
    );
    assert_eq!(state.last_attempt("system.cpu").unwrap(), None);
}

#[test]
fn origin_missing_is_not_private_access_even_for_nullable_legacy_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut state = State::open(path, true).unwrap();
    point(&mut state, path, EPOCH, Some(1.));
    state.bind_origins(Default::default(), Default::default());
    assert_eq!(state.last_attempt("system.cpu").unwrap(), None);
    assert!(state.history(Metric::Cpu, EPOCH).unwrap().is_empty());
    point(&mut state, path, EPOCH + 1, Some(2.));
    bind(&mut state, A);
    assert_eq!(state.last_success("system.cpu").unwrap(), None);
    assert!(state.history(Metric::Cpu, EPOCH + 1).unwrap().is_empty());
    drop(state);
    let mut state = State::open(path, true).unwrap();
    assert_eq!(state.last_success("system.cpu").unwrap(), Some(EPOCH));
    assert_eq!(
        state.history(Metric::Cpu, EPOCH + 1).unwrap(),
        [(EPOCH, 1.)]
    );
    bind(&mut state, A);
    point(&mut state, path, EPOCH + 2, Some(3.));
    state.bind_origins([("system", A)].into(), [("ram", A)].into());
    point(&mut state, path, EPOCH + 3, Some(4.));
    assert_eq!(state.last_attempt("system.cpu").unwrap(), None);
    assert!(state.history(Metric::Cpu, EPOCH + 3).unwrap().is_empty());
    bind(&mut state, A);
    assert_eq!(state.last_attempt("system.cpu").unwrap(), Some(EPOCH + 2));
    assert_eq!(
        state.history(Metric::Cpu, EPOCH + 3).unwrap(),
        [(EPOCH + 2, 3.)]
    );
}

#[test]
fn origin_clock_correction_and_retention_still_apply_to_each_bound_read() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    let mut state = State::open(path, true).unwrap();
    bind(&mut state, A);
    point(&mut state, path, EPOCH, Some(36.));
    point(&mut state, path, EPOCH - 30, Some(12.));
    assert_eq!(state.last_success("system.cpu").unwrap(), Some(EPOCH - 30));
    assert_eq!(
        state.history(Metric::Cpu, EPOCH).unwrap(),
        [(EPOCH - 30, 12.)]
    );
    bind(&mut state, B);
    assert!(state.history(Metric::Cpu, EPOCH).unwrap().is_empty());
    point(&mut state, path, EPOCH + 367 * 86400, None);
    bind(&mut state, A);
    assert!(state.history(Metric::Cpu, EPOCH).unwrap().is_empty());
}

#[test]
fn origin_seed_is_private_stable_and_specific_to_one_database() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    let seed = state.origin_seed().unwrap();
    save(&mut state, dir.path());
    drop(state);
    let state = State::open(dir.path(), true).unwrap();
    assert!(seed == state.origin_seed().unwrap());
    assert!(
        seed != State::open(other.path(), true)
            .unwrap()
            .origin_seed()
            .unwrap()
    );
    let restored = state.restore(other.path()).unwrap().unwrap();
    assert_eq!(
        restored,
        json!({"timestamp": EPOCH, "incidents":[{"kind":"api_plex","start":EPOCH}]})
    );
    assert!(!other.path().join("origin-seed").exists());
    assert_eq!(state.configuration().unwrap().unwrap(), FIRST);
}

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
fn origin_v3_migration_keeps_calendar_and_config_without_assigning_past_access() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let now = next_portal::config::timezone()
        .to_timestamp(jiff::civil::date(2026, 12, 30).at(12, 0, 0, 0))
        .unwrap()
        .as_second();
    let yesterday = now - 86400;
    let mut store = State::open(root, true).unwrap();
    let meter = |at, value| Measure {
        metric: Metric::Energy,
        at,
        value,
    };
    store
        .checkpoint(
            FIRST,
            &json!({"timestamp":now}),
            root,
            &[Attempt {
                source: "meter",
                at: now,
                success: Some(now),
            }],
            &[meter(yesterday, 12.)],
        )
        .unwrap();
    drop(store);
    restore_v3_schema(&Connection::open(root.join(DB_NAME)).unwrap());
    let mut store = State::open(root, true).unwrap();
    let seed = store.origin_seed().unwrap();
    assert_eq!(store.configuration().unwrap().unwrap(), FIRST);
    assert_eq!(
        store.history(Metric::Energy, now).unwrap(),
        [(yesterday, 12.)]
    );
    assert_eq!(store.last_success("meter").unwrap(), Some(now));
    store.bind_origins([("meter", A)].into(), [("energy", A)].into());
    assert_eq!(store.last_attempt("meter").unwrap(), None);
    assert!(store.history(Metric::Energy, now).unwrap().is_empty());
    store
        .checkpoint(
            SECOND,
            &json!({"timestamp":now}),
            root,
            &[Attempt {
                source: "meter",
                at: now,
                success: None,
            }],
            &[meter(now, 16.)],
        )
        .unwrap();
    drop(store);
    let mut store = State::open(root, true).unwrap();
    assert!(store.origin_seed().unwrap() == seed);
    assert_eq!(store.configuration().unwrap().unwrap(), SECOND);
    assert_eq!(
        store.history(Metric::Energy, now).unwrap(),
        [(yesterday, 12.), (now, 16.)]
    );
    store.bind_origins([("meter", A)].into(), [("energy", B)].into());
    assert_eq!(store.last_attempt("meter").unwrap(), Some(now));
    assert_eq!(store.last_success("meter").unwrap(), None);
    assert!(store.history(Metric::Energy, now).unwrap().is_empty());
    store.bind_origins([("meter", B)].into(), [("energy", A)].into());
    assert_eq!(store.last_attempt("meter").unwrap(), None);
    assert_eq!(store.history(Metric::Energy, now).unwrap(), [(now, 16.)]);
}

#[test]
fn origin_v3_migration_rejects_missing_meter_clock_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_NAME);
    let mut state = State::open(dir.path(), true).unwrap();
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH}),
            dir.path(),
            &[],
            &[Measure {
                metric: Metric::Energy,
                at: EPOCH - 86400,
                value: 19.,
            }],
        )
        .unwrap();
    drop(state);
    let db = Connection::open(&path).unwrap();
    restore_v3_schema(&db);
    assert_eq!(
        db.execute("DELETE FROM documents WHERE name='meter-clock'", [])
            .unwrap(),
        1
    );
    drop(db);
    let before = fs::read(&path).unwrap();
    assert!(State::open(dir.path(), true).is_err());
    assert!(fs::read(path).unwrap() == before);
}

#[test]
fn origin_seed_cannot_be_truncated_or_replaced_mid_generation_even_with_a_new_revision() {
    for len in [31, 32] {
        let dir = tempfile::tempdir().unwrap();
        let state = State::open(dir.path(), true).unwrap();
        let mut changed = state.origin_seed().unwrap();
        changed[0] ^= 1;
        let replacement = &changed[..len];
        let digest = format!("{:x}", Sha256::digest(replacement));
        let file = dir.path().join(DB_NAME);
        assert_eq!(
            Connection::open(&file)
                .unwrap()
                .execute(
                    "UPDATE documents SET content=?1,revision=?2 WHERE name='origin-seed'",
                    rusqlite::params![replacement, &digest[..20]],
                )
                .unwrap(),
            1
        );
        let before = fs::read(&file).unwrap();
        assert!(state.origin_seed().is_err());
        assert!(state.configuration().is_err());
        drop(state);
        if len != 32 {
            assert!(State::open(dir.path(), true).is_err());
        }
        assert!(fs::read(file).unwrap() == before);
    }
}

#[test]
fn origin_integrity_is_checked_before_live_reuse_and_restart() {
    for sql in [
        "DELETE FROM documents WHERE name='origin-seed'",
        "UPDATE documents SET content=randomblob(32) WHERE name='origin-seed'",
        "UPDATE observations SET origin=zeroblob(31)",
        "UPDATE measures SET origin=zeroblob(33)",
        "ALTER TABLE measures DROP COLUMN origin",
        "ALTER TABLE observations DROP COLUMN origin",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(DB_NAME);
        let mut state = State::open(root, true).unwrap();
        bind(&mut state, A);
        point(&mut state, root, EPOCH, Some(12.));
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA ignore_check_constraints=ON")
            .unwrap();
        db.execute_batch(sql).unwrap();
        drop(db);
        let before = fs::read(&path).unwrap();
        assert!(state.origin_seed().is_err(), "{sql}");
        assert!(state.history(Metric::Cpu, EPOCH).is_err(), "{sql}");
        assert!(
            state
                .checkpoint(SECOND, &json!({"timestamp":EPOCH+1}), root, &[], &[])
                .is_err(),
            "{sql}"
        );
        drop(state);
        assert!(State::open(root, true).is_err(), "{sql}");
        assert!(fs::read(path).unwrap() == before);
    }
}

#[test]
fn existing_empty_files_and_unsigned_databases_remain_untouched() {
    for sql in [
        "",
        "CREATE TABLE foreign_owner(value); DROP TABLE foreign_owner;",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_NAME);
        fs::File::create_new(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        if !sql.is_empty() {
            Connection::open(&path).unwrap().execute_batch(sql).unwrap();
            assert!(fs::metadata(&path).unwrap().len() >= 8192);
        }
        let before = fs::read(&path).unwrap();
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn native_checkpoint_requires_both_configuration_and_index() {
    for name in ["settings", "snapshot"] {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path(), true).unwrap();
        state
            .checkpoint(FIRST, &json!({"timestamp": EPOCH}), dir.path(), &[], &[])
            .unwrap();
        let path = dir.path().join(DB_NAME);
        Connection::open(&path)
            .unwrap()
            .execute("DELETE FROM documents WHERE name=?1", [name])
            .unwrap();
        let before = fs::read(&path).unwrap();
        assert!(state.configuration().is_err());
        assert!(
            state
                .checkpoint(SECOND, &json!({"timestamp": EPOCH+1}), dir.path(), &[], &[])
                .is_err()
        );
        drop(state);
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn replaced_lock_file_invalidates_the_previous_owner() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    save(&mut state, dir.path());
    let lock = dir.path().join(".portal.lock");
    fs::rename(&lock, dir.path().join("old-lock")).unwrap();
    let owner = State::open(dir.path(), true).unwrap();
    assert!(state.configuration().is_err());
    assert!(
        state
            .checkpoint(SECOND, &json!({"timestamp":EPOCH+10}), dir.path(), &[], &[])
            .is_err()
    );
    assert_eq!(owner.configuration().unwrap().unwrap(), FIRST);
    drop(state);
    assert!(State::open(dir.path(), true).is_err());
}

#[test]
fn altered_metric_value_day_and_retention_are_checked_before_reuse() {
    for sql in [
        "UPDATE measures SET value=150",
        "UPDATE measures SET day=day+1",
        "UPDATE measures SET metric='unknown'",
        "UPDATE measures SET value=1e999",
        "UPDATE measures SET stamp=stamp+1",
        "UPDATE measures SET stamp=stamp-366*86400, day=day-366",
        "UPDATE measures SET stamp=0, day=0",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path(), true).unwrap();
        state
            .checkpoint(
                FIRST,
                &json!({"timestamp":EPOCH}),
                dir.path(),
                &[],
                &[Measure {
                    metric: Metric::Cpu,
                    at: EPOCH,
                    value: 75.,
                }],
            )
            .unwrap();
        let path = dir.path().join(DB_NAME);
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(state.history(Metric::Cpu, EPOCH).is_err(), "{sql}");
        assert!(
            state
                .checkpoint(
                    SECOND,
                    &json!({"timestamp": EPOCH+10}),
                    dir.path(),
                    &[],
                    &[]
                )
                .is_err()
        );
        drop(state);
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn clock_rollback_hides_future_samples_without_losing_them_or_blocking_neighbors() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    let past = EPOCH - 86400;
    state
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH}),
            dir.path(),
            &[Attempt {
                source: "removed",
                at: EPOCH,
                success: Some(EPOCH - 5),
            }],
            &[Measure {
                metric: Metric::Cpu,
                at: EPOCH,
                value: 75.,
            }],
        )
        .unwrap();
    state
        .checkpoint(
            SECOND,
            &json!({"timestamp":past}),
            dir.path(),
            &[Attempt {
                source: "neighbor",
                at: past,
                success: Some(past),
            }],
            &[Measure {
                metric: Metric::Ram,
                at: past,
                value: 21.,
            }],
        )
        .unwrap();
    drop(state);
    let mut state = State::open(dir.path(), true).unwrap();
    assert_eq!(state.configuration().unwrap().unwrap(), SECOND);
    assert_eq!(state.last_attempt("removed").unwrap(), None);
    assert_eq!(state.last_success("removed").unwrap(), None);
    assert_eq!(state.last_attempt("neighbor").unwrap(), Some(past));
    assert!(state.history(Metric::Cpu, past).unwrap().is_empty());
    assert_eq!(state.history(Metric::Ram, past).unwrap(), [(past, 21.)]);
    state
        .checkpoint(SECOND, &json!({"timestamp":EPOCH+10}), dir.path(), &[], &[])
        .unwrap();
    drop(state);
    let state = State::open(dir.path(), true).unwrap();
    assert_eq!(state.last_attempt("removed").unwrap(), Some(EPOCH));
    assert_eq!(state.last_success("removed").unwrap(), Some(EPOCH - 5));
    assert_eq!(
        state.history(Metric::Cpu, EPOCH + 10).unwrap(),
        [(EPOCH, 75.)]
    );
}

#[test]
fn clock_rollback_accepts_a_new_sample_from_the_same_source_and_day() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path(), true).unwrap();
    let stamp = (EPOCH / 86400) * 86400 + 400;
    for (at, value, success) in [
        (stamp, 75., true),
        (stamp - 60, 21., true),
        (stamp - 30, 29., false),
    ] {
        state
            .checkpoint(
                FIRST,
                &json!({"timestamp":at}),
                dir.path(),
                &[Attempt {
                    source: "system",
                    at,
                    success: success.then_some(at),
                }],
                &[Measure {
                    metric: Metric::Cpu,
                    at,
                    value,
                }],
            )
            .unwrap();
        drop(state);
        state = State::open(dir.path(), true).unwrap();
        assert_eq!(state.last_attempt("system").unwrap(), Some(at));
        assert_eq!(
            state.last_success("system").unwrap(),
            Some(if success { at } else { stamp - 60 })
        );
        assert_eq!(state.history(Metric::Cpu, at).unwrap(), [(at, value)]);
    }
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
        fs::set_permissions(&db, fs::Permissions::from_mode(0o600)).unwrap();
        let before = fs::read(&db).unwrap();
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(&db).unwrap(), before);
    }
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join(DB_NAME);
    fs::write(&db, b"this is not SQLite").unwrap();
    fs::set_permissions(&db, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(State::open(dir.path(), true).is_err());
    assert_eq!(fs::read(&db).unwrap(), b"this is not SQLite");
}

#[test]
fn incomplete_schema_is_not_upgraded_even_with_a_valid_signature() {
    for (version, statement) in [
        (
            1,
            "DROP TABLE observations; DROP TABLE measures; DROP TABLE documents",
        ),
        (
            1,
            "DROP TABLE observations; DROP TABLE measures; ALTER TABLE documents DROP COLUMN content",
        ),
        (2, "DROP TABLE observations"),
        (2, "ALTER TABLE measures DROP COLUMN value"),
        (2, "INSERT INTO runtime VALUES('network')"),
        (
            2,
            "CREATE TRIGGER foreign_write BEFORE DELETE ON documents BEGIN SELECT 1; END",
        ),
        (2, "DROP INDEX measures_by_day"),
        (2, "CREATE TABLE foreign_table(x)"),
        (2, "ALTER TABLE documents ADD COLUMN extra TEXT"),
        (
            2,
            "DROP TABLE observations; CREATE TABLE observations(source TEXT, attempted INTEGER, success INTEGER)",
        ),
        (2, "DELETE FROM runtime"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        drop(State::open(dir.path(), true).unwrap());
        let path = dir.path().join(DB_NAME);
        let db = Connection::open(&path).unwrap();
        restore_v3_schema(&db);
        db.execute_batch(statement).unwrap();
        db.pragma_update(None, "user_version", version).unwrap();
        drop(db);
        let before = fs::read(&path).unwrap();
        assert!(State::open(dir.path(), true).is_err(), "{statement}");
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn corrupted_documents_block_migration_and_reuse_without_repairing_bytes() {
    for version in [1, SCHEMA] {
        for name in ["settings", "snapshot", "details-plex.json"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(DB_NAME);
            let mut store = State::open(dir.path(), true).unwrap();
            let stage = tempfile::tempdir().unwrap();
            let bytes = br#"[{"title":"Test"}]"#;
            fs::write(stage.path().join("details-plex.json"), bytes).unwrap();
            let frame = json!({"timestamp": EPOCH, "versions":{"plex": &format!("{:x}", Sha256::digest(bytes))[..20]}});
            store
                .checkpoint(FIRST, &frame, stage.path(), &[], &[])
                .unwrap();
            let other = Connection::open(&path).unwrap();
            if version == 1 {
                restore_v3_schema(&other);
                other
                    .execute_batch(
                        "DROP TABLE observations; DROP TABLE measures; PRAGMA user_version=1",
                    )
                    .unwrap();
            }
            assert_eq!(
                other
                    .execute(
                        "UPDATE documents SET content=?1 WHERE name=?2",
                        rusqlite::params![b"[]", name]
                    )
                    .unwrap(),
                1
            );
            drop(other);
            let corrupted = fs::read(&path).unwrap();
            if version == SCHEMA {
                let target = tempfile::tempdir().unwrap();
                assert!(store.restore(target.path()).is_err());
                assert!(target.path().read_dir().unwrap().next().is_none());
                assert!(
                    store
                        .checkpoint(FIRST, &frame, stage.path(), &[], &[])
                        .is_err()
                );
            }
            drop(store);
            assert!(State::open(dir.path(), true).is_err(), "{name}, v{version}");
            assert_eq!(fs::read(&path).unwrap(), corrupted);
        }
    }
}

#[test]
fn changed_database_structure_cannot_run_a_trigger_at_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    save(&mut store, dir.path());
    let path = dir.path().join(DB_NAME);
    let other = Connection::open(&path).unwrap();
    other
        .execute_batch(
            "CREATE TRIGGER unexpected AFTER UPDATE ON documents BEGIN DELETE FROM runtime; END",
        )
        .unwrap();
    drop(other);
    let before = fs::read(&path).unwrap();
    assert!(
        store
            .checkpoint(SECOND, &json!({"timestamp": EPOCH+1}), dir.path(), &[], &[])
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn checks_document_links_even_when_individual_hashes_match() {
    for statement in [
        "DELETE FROM documents WHERE name='details-plex.json'",
        "UPDATE documents SET name='details-downloads.json' WHERE name='details-plex.json'",
        "INSERT INTO documents SELECT 'private',revision,content FROM documents WHERE name='snapshot'",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = State::open(dir.path(), true).unwrap();
        let bytes = b"[]";
        fs::write(dir.path().join("details-plex.json"), bytes).unwrap();
        let frame = json!({"timestamp": EPOCH, "versions":{"plex": &format!("{:x}", Sha256::digest(bytes))[..20]}});
        store
            .checkpoint(FIRST, &frame, dir.path(), &[], &[])
            .unwrap();
        let path = dir.path().join(DB_NAME);
        let other = Connection::open(&path).unwrap();
        other.execute_batch(statement).unwrap();
        drop(other);
        assert!(
            store
                .checkpoint(FIRST, &frame, dir.path(), &[], &[])
                .is_err()
        );
        drop(store);
        assert!(State::open(dir.path(), true).is_err());
    }
}

#[test]
fn invalid_or_late_attempts_never_advance_success_beyond_the_finished_attempt() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    save(&mut store, dir.path());
    for (at, success) in [
        (EPOCH + 1, Some(EPOCH + 2)),
        (EPOCH + 25, Some(EPOCH + 25)),
        (EPOCH - 100, None),
        (EPOCH + 10, None),
        (EPOCH + 9, None),
    ] {
        store
            .checkpoint(
                FIRST,
                &json!({"timestamp": EPOCH+20}),
                dir.path(),
                &[Attempt {
                    source: "plex",
                    at,
                    success,
                }],
                &[],
            )
            .unwrap();
    }
    assert_eq!(store.last_attempt("plex").unwrap(), Some(EPOCH + 10));
    assert_eq!(store.last_success("plex").unwrap(), Some(EPOCH - 5));
}

#[test]
fn corrupt_dates_from_another_connection_are_not_restored_or_overwritten() {
    for sql in [
        "UPDATE observations SET success=attempted+1",
        "UPDATE observations SET attempted=attempted+1",
        "UPDATE observations SET success=0",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path(), true).unwrap();
        save(&mut state, dir.path());
        let path = dir.path().join(DB_NAME);
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(state.last_success("plex").is_err());
        assert!(
            state
                .checkpoint(
                    SECOND,
                    &json!({"timestamp": EPOCH+10}),
                    dir.path(),
                    &[],
                    &[]
                )
                .is_err()
        );
        drop(state);
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(before, fs::read(&path).unwrap());
    }
}

#[test]
fn only_json_sheets_can_enter_the_snapshot_even_with_a_matching_revision() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    for bytes in [b"[\"\xff\"]".as_slice(), b"{}", b"[", b"[] []"] {
        fs::write(dir.path().join("details-plex.json"), bytes).unwrap();
        let frame = json!({"timestamp": EPOCH, "versions":{"plex": &format!("{:x}", Sha256::digest(bytes))[..20]}});
        assert!(
            store
                .checkpoint(FIRST, &frame, dir.path(), &[], &[])
                .is_err()
        );
        assert!(store.configuration().unwrap().is_none());
    }
}

#[test]
fn changed_permissions_are_checked_even_with_the_same_sqlite_data_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    save(&mut store, dir.path());
    let path = dir.path().join(DB_NAME);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let before = fs::read(&path).unwrap();
    assert!(store.configuration().is_err());
    assert!(
        store
            .checkpoint(SECOND, &json!({"timestamp":EPOCH+10}), dir.path(), &[], &[])
            .is_err()
    );
    assert_eq!(before, fs::read(&path).unwrap());
}

#[test]
fn world_readable_restore_and_journal_are_refused_before_any_operation() {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let dir = tempfile::tempdir().unwrap();
        drop(State::open(dir.path(), true).unwrap());
        let path = dir.path().join(format!("{DB_NAME}{suffix}"));
        if !suffix.is_empty() {
            fs::write(&path, "keep").unwrap();
        }
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(State::open(dir.path(), true).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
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

#[test]
fn delayed_energy_keeps_at_most_366_meter_days_and_expires_when_disabled() {
    const DAY: i64 = 86_400;
    let dir = tempfile::tempdir().unwrap();
    let end = EPOCH - 2 * DAY;
    let samples = (0..395)
        .map(|d| Measure {
            metric: Metric::Energy,
            at: end - d * DAY,
            value: d as f64,
        })
        .collect::<Vec<_>>();
    let mut store = State::open(dir.path(), true).unwrap();
    store
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH}),
            dir.path(),
            &[],
            &samples,
        )
        .unwrap();
    drop(store);
    let mut store = State::open(dir.path(), true).unwrap();
    let series = store.history(Metric::Energy, end).unwrap();
    assert_eq!(series.len(), 366);
    assert_eq!(series[0], (end - 365 * DAY, 365.));
    assert_eq!(*series.last().unwrap(), (end, 0.));
    store
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH+DAY}),
            dir.path(),
            &[],
            &[Measure {
                metric: Metric::Energy,
                at: end + DAY,
                value: 29.,
            }],
        )
        .unwrap();
    let series = store.history(Metric::Energy, end + DAY).unwrap();
    assert_eq!(series.len(), 366);
    assert_eq!(series[0], (end - 364 * DAY, 364.));
    assert_eq!(store.history(Metric::Energy, end).unwrap().len(), 365);
    store
        .checkpoint(
            FIRST,
            &json!({"timestamp":EPOCH+380*DAY}),
            dir.path(),
            &[],
            &[],
        )
        .unwrap();
    assert!(store.history(Metric::Energy, end + DAY).unwrap().is_empty());
}

#[test]
fn the_eleventh_meter_day_is_counted_in_the_portal_time_zone_even_before_midnight() {
    // Le cache du fuseau du collecteur est propre au processus.
    const CHILD: &str = "NEXT_TEST_METER_ZONE";
    if std::env::var_os(CHILD).is_none() {
        for zone in [
            "America/New_York",
            "Europe/Paris",
            "Pacific/Auckland",
            "Pacific/Kiritimati",
        ] {
            let result = Command::new(std::env::current_exe().unwrap())
                .args(["--exact","the_eleventh_meter_day_is_counted_in_the_portal_time_zone_even_before_midnight"])
                .env_clear().env("TZ",zone).env(CHILD,"1").output().unwrap();
            assert!(
                result.status.success(),
                "{zone} {}",
                String::from_utf8_lossy(&result.stdout)
            );
        }
        return;
    }
    use jiff::ToSpan;
    let zone = next_portal::config::timezone();
    let date = jiff::civil::date(2026, 12, 30);
    let now = zone
        .to_timestamp(date.at(23, 59, 59, 0))
        .unwrap()
        .as_second();
    let samples = (11..=391)
        .map(|d| {
            let local = date.checked_sub(d.days()).unwrap();
            Measure {
                metric: Metric::Energy,
                at: zone
                    .to_timestamp(local.at(12, 0, 0, 0))
                    .unwrap()
                    .as_second(),
                value: d as f64,
            }
        })
        .collect::<Vec<_>>();
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    store
        .checkpoint(FIRST, &json!({"timestamp":now}), dir.path(), &[], &samples)
        .unwrap();
    drop(store);
    let mut store = State::open(dir.path(), true).unwrap();
    let history = store.history(Metric::Energy, samples[0].at).unwrap();
    assert_eq!(history.len(), 366);
    for (sample, point) in samples.iter().zip(history.iter().rev()) {
        assert_eq!((sample.at, sample.value), *point);
    }
    store
        .checkpoint(FIRST, &json!({"timestamp":now+86400}), dir.path(), &[], &[])
        .unwrap();
    assert_eq!(
        store.history(Metric::Energy, samples[0].at).unwrap().len(),
        365
    );
}

#[test]
fn meter_calendar_restores_between_zones_without_publishing_a_future_reading() {
    const CHILD: &str = "NEXT_TEST_METER_TRANSFER";
    let Ok(root) = std::env::var(CHILD) else {
        for (from, to, instant, lag) in [
            (
                "America/New_York",
                "Europe/Paris",
                "2026-12-30T23:30:00Z",
                "11",
            ),
            (
                "Pacific/Kiritimati",
                "America/New_York",
                "2026-12-29T11:00:00Z",
                "1",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            for (step, zone) in [("write", from), ("read", to), ("again", to)] {
                let output = Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "meter_calendar_restores_between_zones_without_publishing_a_future_reading",
                    ])
                    .env_clear()
                    .env("TZ", zone)
                    .env(CHILD, dir.path())
                    .env("INSTANT", instant)
                    .env("LAG", lag)
                    .env("STEP", step)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{from}→{to} {step}: {}",
                    String::from_utf8_lossy(&output.stdout)
                );
            }
        }
        return;
    };
    use jiff::ToSpan;
    let now = std::env::var("INSTANT")
        .unwrap()
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second();
    let lag = std::env::var("LAG").unwrap().parse::<i32>().unwrap();
    let root = Path::new(&root);
    let mut store = State::open(root, true).unwrap();
    if std::env::var("STEP").unwrap() == "write" {
        let date = next_portal::date(now).unwrap();
        let zone = next_portal::config::timezone();
        let samples = (lag..lag + 366)
            .map(|d| Measure {
                metric: Metric::Energy,
                at: zone
                    .to_timestamp(date.checked_sub(d.days()).unwrap().at(12, 0, 0, 0))
                    .unwrap()
                    .as_second(),
                value: d as f64,
            })
            .collect::<Vec<_>>();
        store
            .checkpoint(FIRST, &json!({"timestamp":now}), root, &[], &samples)
            .unwrap();
        return;
    }
    assert_eq!(store.configuration().unwrap().unwrap(), FIRST);
    let history = store.history(Metric::Energy, now).unwrap();
    assert!(history.iter().all(|(at, _)| *at <= now));
    assert!(history.len() >= 350);
    let expected = if lag == 1 { 2. } else { 11. };
    assert_eq!(history.last().unwrap().1, expected);
    store
        .checkpoint(FIRST, &json!({"timestamp":now+1}), root, &[], &[])
        .unwrap();
}

#[test]
fn meter_v2_migrates_unix_days_once_and_refuses_a_damaged_anchor() {
    // Révision de travail V2, avant la normalisation du calendrier.
    let root = tempfile::tempdir().unwrap();
    let mut store = State::open(root.path(), true).unwrap();
    let date = jiff::civil::date(2026, 12, 30);
    let at = next_portal::config::timezone()
        .to_timestamp(date.at(12, 0, 0, 0))
        .unwrap()
        .as_second();
    let now = at + 86400;
    let frame = json!({"timestamp":now});
    store
        .checkpoint(FIRST, &frame, root.path(), &[], &[])
        .unwrap();
    drop(store);
    let file = root.path().join(DB_NAME);
    {
        let db = Connection::open(&file).unwrap();
        restore_v3_schema(&db);
        db.execute_batch("PRAGMA user_version=2; DELETE FROM documents WHERE name='meter-clock'")
            .unwrap();
        for d in 0..=365 {
            let time = at - 86400 * d;
            db.execute(
                "INSERT INTO measures(metric,day,stamp,value) VALUES ('energy',?1,?2,?3)",
                rusqlite::params![time / 86400, time, d as f64],
            )
            .unwrap();
        }
    }
    for _ in 0..2 {
        let store = State::open(root.path(), true).unwrap();
        assert_eq!(store.configuration().unwrap().unwrap(), FIRST);
        let points = store.history(Metric::Energy, at).unwrap();
        assert_eq!(points.len(), 366);
        assert_eq!(points.last(), Some(&(at, 0.)));
        assert_eq!(points.first(), Some(&(at - 365 * 86400, 365.)));
    }
    let db = Connection::open(&file).unwrap();
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        db.execute(
            "UPDATE documents SET content=?1 WHERE name='meter-clock'",
            [(now + 90_000).to_be_bytes()]
        )
        .unwrap(),
        1
    );
    drop(db);
    let original = fs::read(&file).unwrap();
    assert!(State::open(root.path(), true).is_err());
    assert_eq!(fs::read(&file).unwrap(), original);
    let db = Connection::open(&file).unwrap();
    let digest = format!("{:x}", Sha256::digest((now + 90_000).to_be_bytes()));
    assert_eq!(
        db.execute(
            "UPDATE documents SET revision=?1 WHERE name='meter-clock'",
            [&digest[..20]],
        )
        .unwrap(),
        1
    );
    drop(db);
    let original = fs::read(&file).unwrap();
    assert!(matches!(State::open(root.path(), true), Err("timestamp")));
    assert_eq!(fs::read(file).unwrap(), original);
}

#[test]
fn meter_v2_already_normalized_is_verified_on_its_civil_day() {
    const CHILD: &str = "NEXT_TEST_CIVIL_V2";
    if std::env::var_os(CHILD).is_none() {
        let mut failures = vec![];
        for zone in ["America/New_York", "Pacific/Kiritimati"] {
            let result = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "meter_v2_already_normalized_is_verified_on_its_civil_day",
                ])
                .env_clear()
                .env("TZ", zone)
                .env(CHILD, "1")
                .output()
                .unwrap();
            if !result.status.success() {
                failures.push((zone, String::from_utf8_lossy(&result.stdout).into_owned()));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
        return;
    }
    use jiff::ToSpan;
    let zone = next_portal::config::timezone();
    let date = jiff::civil::date(2026, 12, 30);
    let (hour, delay) = if std::env::var("TZ").unwrap() == "America/New_York" {
        (23, 11)
    } else {
        (1, 1)
    };
    let now = zone
        .to_timestamp(date.at(hour, 59, 0, 0))
        .unwrap()
        .as_second();
    let samples = (delay..delay + 366)
        .map(|d| Measure {
            metric: Metric::Energy,
            at: zone
                .to_timestamp(date.checked_sub(d.days()).unwrap().at(12, 0, 0, 0))
                .unwrap()
                .as_second(),
            value: d as f64,
        })
        .collect::<Vec<_>>();
    let dir = tempfile::tempdir().unwrap();
    let mut store = State::open(dir.path(), true).unwrap();
    store
        .checkpoint(FIRST, &json!({"timestamp":now}), dir.path(), &[], &samples)
        .unwrap();
    drop(store);
    {
        let db = Connection::open(dir.path().join(DB_NAME)).unwrap();
        restore_v3_schema(&db);
        db.execute_batch("PRAGMA user_version=2; DELETE FROM documents WHERE name='meter-clock'")
            .unwrap();
    }
    for _ in 0..2 {
        let store = State::open(dir.path(), true).unwrap();
        // La fenêtre de lecture s'achève à la date demandée. L'historique
        // annuel complet, lui, s'achève au dernier relevé connu du compteur.
        let current = store.history(Metric::Energy, now).unwrap();
        assert_eq!(current.len(), 366 - delay as usize);
        assert!(current.iter().all(|(at, _)| *at <= now));
        let history = store.history(Metric::Energy, samples[0].at).unwrap();
        assert_eq!(history.len(), 366);
        for (sample, point) in samples.iter().zip(history.iter().rev()) {
            assert_eq!((sample.at, sample.value), *point);
        }
    }
}
