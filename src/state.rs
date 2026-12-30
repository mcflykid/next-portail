//! État privé du collecteur. L’index public est une projection distincte.
use crate::Result;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::Duration;

pub const DB_NAME: &str = "portail.sqlite3";
pub const SCHEMA: i64 = 2;
const PORTAL: i64 = 0x4e50544c;
const DAY: i64 = 86_400;
const RETENTION: i64 = 366 * DAY;
const MAX_INDEX: usize = 8 * 1024 * 1024;
const SHEETS: [(&str, &str); 6] = [
    ("weather", "meteo.json"),
    ("additions", "nouveautes.json"),
    ("plex", "details-plex.json"),
    ("requests", "details-requests.json"),
    ("releases", "details-releases.json"),
    ("downloads", "details-downloads.json"),
];

pub struct Attempt {
    pub source: &'static str,
    pub at: i64,
    pub success: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Metric {
    Cpu,
    Ram,
    Temperature,
    LocalFree,
    PortalFree,
    HostFree,
    Down,
    Up,
    Energy,
    NasFree,
}

impl Metric {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Ram => "ram",
            Self::Temperature => "temperature",
            Self::LocalFree => "local-free",
            Self::PortalFree => "portal-free",
            Self::HostFree => "host-free",
            Self::Down => "down",
            Self::Up => "up",
            Self::Energy => "energy",
            Self::NasFree => "nas-free",
        }
    }

    fn accepts(self, v: f64) -> bool {
        v.is_finite()
            && match self {
                Self::Cpu | Self::Ram => (0.0..=100.0).contains(&v),
                Self::Temperature => (0.0..=130.0).contains(&v),
                _ => v >= 0.0,
            }
    }
}

pub struct Measure {
    pub metric: Metric,
    pub at: i64,
    pub value: f64,
}

pub struct State {
    db: Connection,
    _lock: File,
}

fn private_file(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "private file")?;
    let meta = file.metadata().map_err(|_| "private file")?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err("private file");
    }
    Ok(file)
}

fn db_error(_: rusqlite::Error) -> &'static str {
    "storage"
}

fn schema(db: &mut Connection, mode: &str) -> Result<()> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let v: i64 = tx
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(db_error)?;
    let id: i64 = tx
        .pragma_query_value(None, "application_id", |r| r.get(0))
        .map_err(db_error)?;
    if v == 0 && id == 0 {
        let objects: i64 = tx
            .query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))
            .map_err(db_error)?;
        if objects != 0 {
            return Err("foreign database");
        }
        tx.execute_batch(
            "CREATE TABLE runtime(mode TEXT PRIMARY KEY NOT NULL) STRICT;
             CREATE TABLE documents(
               name TEXT PRIMARY KEY NOT NULL, revision TEXT NOT NULL, content BLOB NOT NULL
             ) STRICT;",
        )
        .map_err(db_error)?;
        tx.execute("INSERT INTO runtime VALUES (?1)", [mode])
            .map_err(db_error)?;
        tx.pragma_update(None, "application_id", PORTAL)
            .map_err(db_error)?;
        tx.pragma_update(None, "user_version", 1)
            .map_err(db_error)?;
    } else if id != PORTAL || !(1..=SCHEMA).contains(&v) {
        return Err("incompatible database");
    }
    let previous: String = tx
        .query_row("SELECT mode FROM runtime", [], |r| r.get(0))
        .map_err(db_error)?;
    if previous != mode {
        return Err("foreign mode");
    }
    if v < 2 {
        tx.execute_batch(
            "CREATE TABLE observations(
                source TEXT PRIMARY KEY NOT NULL, attempted INTEGER NOT NULL, success INTEGER
             ) STRICT;
             CREATE TABLE measures(
                metric TEXT NOT NULL, day INTEGER NOT NULL, stamp INTEGER NOT NULL, value REAL NOT NULL,
                PRIMARY KEY(metric, day)
             ) STRICT, WITHOUT ROWID;
             CREATE INDEX measures_by_day ON measures(day);"
        ).map_err(db_error)?;
        tx.pragma_update(None, "user_version", SCHEMA)
            .map_err(db_error)?;
    }
    tx.commit().map_err(db_error)
}

fn version(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))[..20].to_owned()
}

fn expected<'a>(frame: &'a Value, key: &str) -> Option<&'a str> {
    if key == "weather" {
        frame["weatherRevision"].as_str()
    } else {
        frame["versions"][key].as_str()
    }
}

fn save_document(tx: &Transaction<'_>, name: &str, bytes: &[u8]) -> Result<()> {
    tx.execute(
        "INSERT INTO documents(name, revision, content) VALUES(?1,?2,?3)
         ON CONFLICT(name) DO UPDATE SET revision=excluded.revision, content=excluded.content
         WHERE documents.revision <> excluded.revision",
        params![name, version(bytes), bytes],
    )
    .map_err(db_error)?;
    Ok(())
}

impl State {
    pub fn open(root: &Path, simulated: bool) -> Result<Self> {
        crate::files::directory(root)?;
        // Les dossiers temporaires de macOS passent par un alias de /private.
        // Résoudre exclusivement le parent validé, jamais le fichier de base.
        let root = root.canonicalize().map_err(|_| "directory")?;
        let lock = private_file(&root.join(".portal.lock"))?;
        lock.try_lock().map_err(|_| "busy")?;
        for suffix in ["-journal", "-wal", "-shm"] {
            match root.join(format!("{DB_NAME}{suffix}")).symlink_metadata() {
                Ok(meta) if !meta.is_file() || meta.nlink() != 1 => return Err("private file"),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err("private file"),
                _ => {}
            }
        }
        let path = root.join(DB_NAME);
        let _file = private_file(&path)?;
        let mut db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(db_error)?;
        db.busy_timeout(Duration::from_millis(500))
            .map_err(db_error)?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;
                           PRAGMA foreign_keys=ON; PRAGMA cache_size=-2048;",
        )
        .map_err(db_error)?;
        let ok: String = db
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(db_error)?;
        if ok != "ok" {
            return Err("integrity");
        }
        schema(&mut db, if simulated { "isolated" } else { "network" })?;
        let journal: String = db
            .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
            .map_err(db_error)?;
        if journal != "delete" {
            return Err("journal");
        }
        Ok(Self { db, _lock: lock })
    }

    fn document(&self, name: &str, max: usize) -> Result<Option<Vec<u8>>> {
        let row: Option<(String, Option<Vec<u8>>)> = self
            .db
            .query_row(
                "SELECT revision, CASE WHEN length(content)<=?2 THEN content END
             FROM documents WHERE name=?1",
                params![name, max as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        match row {
            None => Ok(None),
            Some((digest, Some(bytes))) if version(&bytes) == digest => Ok(Some(bytes)),
            _ => Err("integrity"),
        }
    }

    pub fn configuration(&self) -> Result<Option<Vec<u8>>> {
        self.document("settings", 128 * 1024)
    }

    /// Réhydrater uniquement les fiches liées à l’instantané, dans une zone privée vide.
    pub fn restore(&self, target: &Path) -> Result<Option<Value>> {
        use std::io::Write;
        let Some(bytes) = self.document("snapshot", MAX_INDEX)? else {
            return Ok(None);
        };
        let frame: Value = serde_json::from_slice(&bytes).map_err(|_| "integrity")?;
        if !frame.is_object() {
            return Err("integrity");
        }
        for (key, name) in SHEETS {
            if let Some(rev) = expected(&frame, key) {
                let sheet = self.document(name, 64 * 1024 * 1024)?.ok_or("integrity")?;
                if version(&sheet) != rev {
                    return Err("integrity");
                }
                File::create_new(target.join(name))
                    .and_then(|mut f| f.write_all(&sheet))
                    .map_err(|_| "restore")?;
            }
        }
        Ok(Some(frame))
    }

    /// Valider configuration, relevés, historique et fiches dans une même transaction.
    pub fn checkpoint(
        &mut self,
        config: &[u8],
        frame: &Value,
        root: &Path,
        attempts: &[Attempt],
        measures: &[Measure],
    ) -> Result<()> {
        let now = frame["timestamp"]
            .as_i64()
            .filter(|v| *v > 0)
            .ok_or("timestamp")?;
        let bytes = serde_json::to_vec(frame).map_err(|_| "invalid")?;
        if bytes.len() > MAX_INDEX || config.is_empty() || config.len() > 128 * 1024 {
            return Err("snapshot size");
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        save_document(&tx, "settings", config)?;
        save_document(&tx, "snapshot", &bytes)?;
        for (key, name) in SHEETS {
            let Some(rev) = expected(frame, key) else {
                tx.execute("DELETE FROM documents WHERE name=?1", [name])
                    .map_err(db_error)?;
                continue;
            };
            let stored: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM documents WHERE name=?1 AND revision=?2)",
                    [name, rev],
                    |r| r.get(0),
                )
                .map_err(db_error)?;
            if stored {
                continue;
            }
            let bytes = crate::files::read(&root.join(name), 64 * 1024 * 1024)?;
            if version(&bytes) != rev {
                return Err("integrity");
            }
            save_document(&tx, name, &bytes)?;
        }
        {
            let mut upsert = tx
                .prepare(
                    "INSERT INTO observations(source,attempted,success) VALUES(?1,?2,?3)
                 ON CONFLICT(source) DO UPDATE SET attempted=excluded.attempted,
                 success=CASE WHEN observations.success IS NULL OR
                     excluded.success > observations.success THEN excluded.success
                     ELSE observations.success END
                 WHERE observations.attempted < excluded.attempted OR
                 (excluded.attempted=observations.attempted AND excluded.success IS NOT NULL AND
                  (observations.success IS NULL OR excluded.success>observations.success))",
                )
                .map_err(db_error)?;
            for item in attempts {
                if item.at <= 0 || item.at > now || item.success.is_some_and(|s| s <= 0 || s > now)
                {
                    continue;
                }
                upsert
                    .execute(params![item.source, item.at, item.success])
                    .map_err(db_error)?;
            }
        }
        // Un point par jour et par grandeur, aucune copie des séries détaillées Beszel.
        let first = (now - RETENTION).div_euclid(DAY) + 1;
        {
            let mut insert = tx
                .prepare(
                    "INSERT INTO measures(metric,day,stamp,value) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(metric,day) DO UPDATE SET stamp=excluded.stamp,value=excluded.value
                 WHERE measures.stamp < excluded.stamp",
                )
                .map_err(db_error)?;
            for m in measures {
                let day = m.at.div_euclid(DAY);
                if day < first || m.at > now || m.at <= 0 || !m.metric.accepts(m.value) {
                    continue;
                }
                insert
                    .execute(params![m.metric.name(), day, m.at, m.value])
                    .map_err(db_error)?;
            }
        }
        tx.execute("DELETE FROM measures WHERE day<?1", [first])
            .map_err(db_error)?;
        tx.commit().map_err(db_error)
    }

    fn observation(&self, source: &str) -> Result<Option<(i64, Option<i64>)>> {
        self.db
            .query_row(
                "SELECT attempted,success FROM observations WHERE source=?1",
                [source],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)
    }
    pub fn last_success(&self, source: &str) -> Result<Option<i64>> {
        Ok(self.observation(source)?.and_then(|v| v.1))
    }
    pub fn last_attempt(&self, source: &str) -> Result<Option<i64>> {
        Ok(self.observation(source)?.map(|v| v.0))
    }
    pub fn history(&self, metric: Metric, now: i64) -> Result<Vec<(i64, f64)>> {
        let mut query = self
            .db
            .prepare(
                "SELECT stamp,value FROM measures WHERE metric=?1 AND stamp BETWEEN ?2 AND ?3
             ORDER BY day LIMIT 366",
            )
            .map_err(db_error)?;
        query
            .query_map(
                params![metric.name(), now.saturating_sub(RETENTION), now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn migrate_version_one_preserves_its_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let mut db = Connection::open(root.path().join(DB_NAME)).unwrap();
        db.execute_batch("CREATE TABLE runtime(mode TEXT PRIMARY KEY NOT NULL) STRICT;
               INSERT INTO runtime VALUES('network');
               CREATE TABLE documents(name TEXT PRIMARY KEY NOT NULL, revision TEXT NOT NULL, content BLOB NOT NULL) STRICT;
               PRAGMA user_version=1;").unwrap();
        db.pragma_update(None, "application_id", PORTAL).unwrap();
        let tx = db.transaction().unwrap();
        save_document(&tx, "snapshot", br#"{"timestamp":1750000000}"#).unwrap();
        tx.commit().unwrap();
        drop(db);
        let state = State::open(root.path(), false).unwrap();
        assert_eq!(
            state.restore(root.path()).unwrap().unwrap()["timestamp"],
            1750000000
        );
        assert!(state.history(Metric::Cpu, 1750000000).unwrap().is_empty());
        assert_eq!(
            state
                .db
                .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            SCHEMA
        );
    }

    #[test]
    fn full_database_never_commits_a_partial_configuration() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state
            .checkpoint(
                b"previous",
                &json!({"timestamp":1234}),
                root.path(),
                &[],
                &[],
            )
            .unwrap();
        let used: i64 = state
            .db
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap();
        state
            .db
            .pragma_update(None, "max_page_count", used)
            .unwrap();
        let next = json!({"timestamp":4567,"test":"x".repeat(512*1024)});
        assert_eq!(
            state.checkpoint(b"new", &next, root.path(), &[], &[]),
            Err("storage")
        );
        drop(state);
        let state = State::open(root.path(), true).unwrap();
        assert_eq!(state.configuration().unwrap().unwrap(), b"previous");
        assert_eq!(
            state.restore(root.path()).unwrap().unwrap()["timestamp"],
            1234
        );
    }
}
