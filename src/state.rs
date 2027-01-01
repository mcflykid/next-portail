//! État privé du collecteur. L’index public est une projection distincte.
use crate::Result;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs::{File, Metadata, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DB_NAME: &str = "portail.sqlite3";
pub const SCHEMA: i64 = 4;
const PORTAL: i64 = 0x4e50544c;
const DAY: i64 = 86_400;
const RETENTION: i64 = 366 * DAY;
// Le connecteur lit 24 jours et en exige 14 consécutifs terminés.
// La dernière journée complète peut donc dater de onze jours.
const METER_LAG_DAYS: i64 = 11;
const MAX_INDEX: usize = 8 * 1024 * 1024;
const MAX_SHEET: usize = 64 * 1024 * 1024;
const MAX_CONFIG: usize = 128 * 1024;
pub(crate) const SHEETS: [(&str, &str); 6] = [
    ("weather", "meteo.json"),
    ("additions", "nouveautes.json"),
    ("plex", "details-plex.json"),
    ("requests", "details-requests.json"),
    ("releases", "details-releases.json"),
    // Lecture et contrôle des instantanés antérieurs à la 0.3.0 uniquement.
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
    pub(crate) fn day(self, at: i64) -> Result<i64> {
        let stamp = if self == Self::Energy {
            meter_calendar(at)?
        } else {
            at
        };
        Ok(stamp.div_euclid(DAY))
    }

    const ALL: [Self; 10] = [
        Self::Cpu,
        Self::Ram,
        Self::Temperature,
        Self::LocalFree,
        Self::PortalFree,
        Self::HostFree,
        Self::Down,
        Self::Up,
        Self::Energy,
        Self::NasFree,
    ];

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

    pub(crate) fn accepts(self, v: f64) -> bool {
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
    lock: PrivateLock,
    root: PathBuf,
    identity: (u64, u64),
    mode: &'static str,
    verified: Cell<Verified>,
    origins: Option<Origins>,
}

struct Origins {
    sources: BTreeMap<&'static str, [u8; 32]>,
    metrics: BTreeMap<&'static str, [u8; 32]>,
}

#[derive(Clone, Copy, Default)]
struct Verified {
    data_version: i64,
    origin_seed: Option<[u8; 32]>,
    now: i64,
    // Dernière date effectivement atteinte, y compris si l’horloge a reculé.
    latest: i64,
    // Date civile d'écriture du compteur. Un redémarrage peut se faire
    // dans un autre fuseau que celui qui a alimenté le dernier point.
    meter_latest: Option<i64>,
}

// Une création de processus concurrente peut temporairement hériter du
// descripteur avant exec. Libérer explicitement le verrou après la connexion.
struct PrivateLock(File);
impl PrivateLock {
    fn check(&self, root: &Path) -> Result<()> {
        let held = self.0.metadata().map_err(|_| "lock")?;
        let disk = root
            .join(".portal.lock")
            .symlink_metadata()
            .map_err(|_| "lock")?;
        if !private(&disk) || (held.dev(), held.ino()) != (disk.dev(), disk.ino()) {
            return Err("lock");
        }
        Ok(())
    }
}
impl Drop for PrivateLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn private(meta: &Metadata) -> bool {
    meta.is_file() && meta.nlink() == 1 && meta.mode() & 0o7777 == 0o600
}

fn check_files(root: &Path, identity: (u64, u64)) -> Result<()> {
    check_database(&root.join(DB_NAME), identity)
}

pub(crate) fn check_database(path: &Path, identity: (u64, u64)) -> Result<()> {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        match Path::new(&name).symlink_metadata() {
            Ok(meta)
                if private(&meta)
                    && (!suffix.is_empty() || (meta.dev(), meta.ino()) == identity) => {}
            Err(e) if !suffix.is_empty() && e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err("private file"),
        }
    }
    Ok(())
}

pub(crate) fn private_file(path: &Path, create: bool) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "private file")?;
    let meta = file.metadata().map_err(|_| "private file")?;
    if !private(&meta) {
        return Err("private file");
    }
    Ok(file)
}

fn db_error(_: rusqlite::Error) -> &'static str {
    "storage"
}

const V1: &str = "CREATE TABLE runtime(mode TEXT PRIMARY KEY NOT NULL) STRICT;
    CREATE TABLE documents(
        name TEXT PRIMARY KEY NOT NULL, revision TEXT NOT NULL, content BLOB NOT NULL
    ) STRICT;";
const V2: &str = "CREATE TABLE observations(
        source TEXT PRIMARY KEY NOT NULL, attempted INTEGER NOT NULL, success INTEGER
    ) STRICT;
    CREATE TABLE measures(
        metric TEXT NOT NULL, day INTEGER NOT NULL, stamp INTEGER NOT NULL, value REAL NOT NULL,
        PRIMARY KEY(metric, day)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX measures_by_day ON measures(day);";
// Les lignes existantes restent consultables en privé. Une origine nulle
// n’autorise jamais une attribution rétrospective aux paramètres courants.
const V4: &str = "ALTER TABLE observations ADD COLUMN origin BLOB CHECK(length(origin)=32);
    ALTER TABLE measures ADD COLUMN origin BLOB CHECK(length(origin)=32);";

fn data_version(db: &Connection) -> Result<i64> {
    db.pragma_query_value(None, "data_version", |r| r.get(0))
        .map_err(db_error)
}

// Construire le schéma attendu avec la même SQLite pour vérifier aussi les
// index automatiques. Seule la mise en forme des déclarations peut différer.
type Object = (String, String, String, Option<String>);
fn objects(db: &Connection) -> Result<Vec<Object>> {
    let mut statement = db
        .prepare("SELECT type,name,tbl_name,sql FROM sqlite_schema ORDER BY type,name")
        .map_err(db_error)?;
    let mut rows = statement.query([]).map_err(db_error)?;
    let mut result = Vec::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        if result.len() >= 8 {
            return Err("schema");
        }
        let definition = row.get::<_, Option<String>>(3).map_err(db_error)?.map(|s| {
            s.replace('(', " ( ")
                .replace(')', " ) ")
                .replace(',', " , ")
                .split_ascii_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        });
        result.push((
            row.get(0).map_err(db_error)?,
            row.get(1).map_err(db_error)?,
            row.get(2).map_err(db_error)?,
            definition,
        ));
    }
    Ok(result)
}

fn verify(db: &Connection, mode: &str, version: i64) -> Result<Verified> {
    let reference = Connection::open_in_memory().map_err(db_error)?;
    reference.execute_batch(V1).map_err(db_error)?;
    if version >= 2 {
        reference.execute_batch(V2).map_err(db_error)?;
    }
    if version >= 4 {
        reference.execute_batch(V4).map_err(db_error)?;
    }
    if objects(db)? != objects(&reference)? {
        return Err("schema");
    }
    let valid: bool = db
        .query_row(
            "SELECT count(*)=1 AND min(mode)=?1 FROM runtime",
            [mode],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if !valid {
        return Err("foreign mode");
    }
    let ok: String = db
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(db_error)?;
    if ok != "ok" {
        return Err("integrity");
    }
    let mut verified = verify_documents(db, version)?;
    // Pour les dernières v2, contrôler aussi la rétention et le dernier
    // point en jours civils, avant la migration. Les v2 Unix conservent
    // le contrôle original jusqu’à la conversion de toutes leurs mesures.
    if version == 2
        && db
            .query_row(
                "SELECT count(*) > 0 AND min(stamp % ?1 = ?2)
         FROM measures WHERE metric='energy'",
                params![DAY, DAY / 2],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
    {
        verified.meter_latest = Some(meter_calendar(verified.latest)?);
    }
    if version >= 2 {
        verify_attempts(db, verified.latest)?;
        verify_measures(db, &verified, version)?;
    }
    Ok(verified)
}

fn schema(db: &mut Connection, mode: &str, creating: bool) -> Result<Verified> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let v: i64 = tx
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(db_error)?;
    let id: i64 = tx
        .pragma_query_value(None, "application_id", |r| r.get(0))
        .map_err(db_error)?;
    let mut verified = if creating && v == 0 && id == 0 {
        let objects: i64 = tx
            .query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))
            .map_err(db_error)?;
        if objects != 0 {
            return Err("foreign database");
        }
        tx.execute_batch(V1).map_err(db_error)?;
        tx.execute("INSERT INTO runtime VALUES (?1)", [mode])
            .map_err(db_error)?;
        tx.pragma_update(None, "application_id", PORTAL)
            .map_err(db_error)?;
        tx.pragma_update(None, "user_version", 1)
            .map_err(db_error)?;
        Verified::default()
    } else if creating || id != PORTAL || !(1..=SCHEMA).contains(&v) {
        return Err("incompatible database");
    } else {
        verify(&tx, mode, v)?
    };
    if v < 2 {
        // La v1 permettait un relevé sans réglages. Marquer explicitement
        // cette seule provenance, jusqu’au premier point de reprise complet.
        tx.execute(
            "UPDATE documents SET name='snapshot-v1' WHERE name='snapshot'
            AND NOT EXISTS(SELECT 1 FROM documents WHERE name='settings')",
            [],
        )
        .map_err(db_error)?;
        tx.execute_batch(V2).map_err(db_error)?;
    }
    if v == 2 {
        migrate_meter(&tx, &mut verified)?;
    }
    if v < 4 {
        tx.execute_batch(V4).map_err(db_error)?;
        let seed: Vec<u8> = tx
            .query_row("SELECT randomblob(32)", [], |r| r.get(0))
            .map_err(db_error)?;
        save_document(&tx, "origin-seed", &seed)?;
    }
    if v < SCHEMA {
        tx.pragma_update(None, "user_version", SCHEMA)
            .map_err(db_error)?;
        verified = verify(&tx, mode, SCHEMA)?;
    }
    verified.data_version = data_version(&tx)?;
    tx.commit().map_err(db_error)?;
    Ok(verified)
}

fn version(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))[..20].to_owned()
}

pub(crate) fn expected<'a>(frame: &'a Value, key: &str) -> Option<&'a str> {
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

fn document(
    db: &Connection,
    name: &str,
    max: usize,
    expected: Option<&str>,
) -> Result<Option<Vec<u8>>> {
    let row: Option<(String, Option<Vec<u8>>)> = db
        .query_row(
            "SELECT revision, CASE WHEN length(content) BETWEEN 1 AND ?2 THEN content END
             FROM documents WHERE name=?1",
            params![name, max as i64],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    match row {
        None if expected.is_none() => Ok(None),
        Some((digest, Some(bytes)))
            if expected.is_none_or(|rev| rev == digest) && version(&bytes) == digest =>
        {
            Ok(Some(bytes))
        }
        _ => Err("integrity"),
    }
}

fn validate_frame(frame: &Value) -> Result<i64> {
    let now = frame["timestamp"]
        .as_i64()
        .filter(|v| *v > 0)
        .ok_or("timestamp")?;
    if frame.get("weatherRevision").is_some_and(|v| !v.is_string())
        || frame.get("versions").is_some_and(|v| {
            !v.as_object().is_some_and(|map| {
                map.iter().all(|(key, value)| {
                    value.is_string() && key != "weather" && SHEETS.iter().any(|(k, _)| k == key)
                })
            })
        })
    {
        return Err("integrity");
    }
    Ok(now)
}

fn snapshot(db: &Connection, name: &str) -> Result<Option<Value>> {
    let Some(bytes) = document(db, name, MAX_INDEX, None)? else {
        return Ok(None);
    };
    let frame = serde_json::from_slice(&bytes).map_err(|_| "integrity")?;
    validate_frame(&frame)?;
    Ok(Some(frame))
}

fn validate_sheet(key: &str, bytes: &[u8]) -> Result<()> {
    let expected = if matches!(key, "weather" | "additions") {
        b'{'
    } else {
        b'['
    };
    let text = std::str::from_utf8(bytes).map_err(|_| "integrity")?;
    if bytes.trim_ascii_start().first() != Some(&expected)
        || serde_json::from_str::<serde::de::IgnoredAny>(text).is_err()
    {
        return Err("integrity");
    }
    Ok(())
}

fn verify_documents(db: &Connection, schema_version: i64) -> Result<Verified> {
    let count: i64 = db
        .query_row("SELECT count(*) FROM documents", [], |r| r.get(0))
        .map_err(db_error)?;
    let settings = document(db, "settings", MAX_CONFIG, None)?;
    if settings
        .as_deref()
        .is_some_and(|bytes| std::str::from_utf8(bytes).is_err())
    {
        return Err("integrity");
    }
    let mut linked = i64::from(settings.is_some());
    let origin_seed = if schema_version >= 4 {
        let seed = document(db, "origin-seed", 32, None)?.ok_or("integrity")?;
        linked += 1;
        Some(seed.try_into().map_err(|_| "integrity")?)
    } else {
        None
    };
    let legacy = schema_version >= 2 && settings.is_none();
    let frame = snapshot(db, if legacy { "snapshot-v1" } else { "snapshot" })?;
    if settings.is_some() && frame.is_none() {
        return Err("integrity");
    }
    if let Some(frame) = frame.as_ref() {
        linked += 1;
        for (key, name) in SHEETS {
            if let Some(rev) = expected(frame, key) {
                let bytes = document(db, name, MAX_SHEET, Some(rev))?.ok_or("integrity")?;
                validate_sheet(key, &bytes)?;
                linked += 1;
            }
        }
    }
    let now = frame
        .and_then(|frame| frame["timestamp"].as_i64())
        .unwrap_or_default();
    let mut latest = now;
    if let Some(bytes) = document(db, "clock", 8, None)? {
        latest = i64::from_be_bytes(bytes.try_into().map_err(|_| "timestamp")?);
        if latest <= now || schema_version < 2 || settings.is_none() {
            return Err("timestamp");
        }
        linked += 1;
    }
    let meter_latest = if let Some(bytes) = document(db, "meter-clock", 8, None)? {
        let at = i64::from_be_bytes(bytes.try_into().map_err(|_| "timestamp")?);
        if schema_version < 3
            || settings.is_none()
            || !(latest.saturating_sub(12 * 3600)..=latest.saturating_add(14 * 3600)).contains(&at)
        {
            return Err("timestamp");
        }
        linked += 1;
        Some(at)
    } else {
        None
    };
    if count != linked {
        return Err("integrity");
    }
    Ok(Verified {
        now,
        latest,
        origin_seed,
        meter_latest,
        data_version: data_version(db)?,
    })
}

fn first_day(now: i64) -> i64 {
    now.saturating_sub(RETENTION).div_euclid(DAY) + 1
}

// Une date de compteur est un jour civil, sans instant de mesure précis.
// Dans la base, son heure est exprimée sur un calendrier à jours entiers.
// Midi reste midi, même lors d’un changement d’heure à Auckland. Les
// autres grandeurs gardent leur horodatage Unix.
fn meter_calendar(at: i64) -> Result<i64> {
    let instant = jiff::Timestamp::from_second(at).map_err(|_| "timestamp")?;
    let civil = crate::config::timezone().to_datetime(instant);
    jiff::tz::TimeZone::UTC
        .to_timestamp(civil)
        .map(|t| t.as_second())
        .map_err(|_| "timestamp")
}

fn meter_instant(at: i64) -> Result<i64> {
    let value = jiff::Timestamp::from_second(at).map_err(|_| "timestamp")?;
    let civil = jiff::tz::TimeZone::UTC.to_datetime(value);
    crate::config::timezone()
        .to_timestamp(civil)
        .map(|t| t.as_second())
        .map_err(|_| "timestamp")
}

// Conserver au maximum 366 journées du compteur. Un arrêt de collecte
// ne doit pas geler la conservation de la série indéfiniment.
fn first_meter_day(db: &Connection, latest: i64) -> Result<i64> {
    let last: Option<i64> = db
        .query_row(
            "SELECT max(day) FROM measures WHERE metric='energy'",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    let today = latest.div_euclid(DAY);
    let lag = today
        .saturating_sub(last.unwrap_or(today))
        .clamp(0, METER_LAG_DAYS);
    Ok(first_day(latest) - lag)
}

// La v2 de développement utilisait des instants Unix. Les dernières
// copies de travail encodaient déjà chaque midi civil à 12 h UTC.
// En cas de collision, SQLite annule l'intégralité de la migration.
fn migrate_meter(tx: &Transaction<'_>, verified: &mut Verified) -> Result<()> {
    let mut read = tx
        .prepare("SELECT stamp,value FROM measures WHERE metric='energy' ORDER BY day")
        .map_err(db_error)?;
    let previous: Vec<(i64, f64)> = read
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db_error)?;
    drop(read);
    if previous.is_empty() {
        return Ok(());
    }
    if verified.meter_latest.is_none() {
        tx.execute("DELETE FROM measures WHERE metric='energy'", [])
            .map_err(db_error)?;
        let mut insert = tx
            .prepare("INSERT INTO measures(metric,day,stamp,value) VALUES('energy',?1,?2,?3)")
            .map_err(db_error)?;
        for (at, value) in previous {
            let civil = meter_calendar(at)?;
            insert
                .execute(params![civil.div_euclid(DAY), civil, value])
                .map_err(db_error)?;
        }
    }
    let bound = meter_calendar(verified.latest)?;
    save_document(tx, "meter-clock", &bound.to_be_bytes())?;
    verified.meter_latest = Some(bound);
    Ok(())
}

fn verify_measures(db: &Connection, verified: &Verified, schema_version: i64) -> Result<()> {
    let latest = verified.latest;
    let meter_now = verified.meter_latest.unwrap_or(latest);
    let meter_first = first_meter_day(db, meter_now)?;
    let mut query = db
        .prepare("SELECT metric,day,stamp,value FROM measures")
        .map_err(db_error)?;
    let mut rows = query.query([]).map_err(db_error)?;
    let mut meter = false;
    while let Some(row) = rows.next().map_err(db_error)? {
        let name = row
            .get_ref(0)
            .map_err(db_error)?
            .as_str()
            .map_err(|_| "measure")?;
        let metric = Metric::ALL
            .into_iter()
            .find(|m| m.name() == name)
            .ok_or("measure")?;
        let day: i64 = row.get(1).map_err(db_error)?;
        let at: i64 = row.get(2).map_err(db_error)?;
        let value: f64 = row.get(3).map_err(db_error)?;
        meter |= metric == Metric::Energy;
        if !metric.accepts(value)
            || at <= 0
            || at
                > if metric == Metric::Energy {
                    meter_now
                } else {
                    latest
                }
            || at.div_euclid(DAY) != day
            || day
                < if metric == Metric::Energy {
                    meter_first
                } else {
                    first_day(latest)
                }
        {
            return Err("measure");
        }
    }
    if schema_version >= 3 && meter != verified.meter_latest.is_some() {
        return Err("measure");
    }
    Ok(())
}

fn verify_attempts(db: &Connection, now: i64) -> Result<()> {
    let invalid: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM observations
          WHERE attempted NOT BETWEEN 1 AND ?1 OR success NOT BETWEEN 1 AND attempted)",
            [now],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if invalid {
        return Err("timestamp");
    }
    Ok(())
}

const DB_FLAGS: OpenFlags = OpenFlags::SQLITE_OPEN_READ_WRITE
    .union(OpenFlags::SQLITE_OPEN_NO_MUTEX)
    .union(OpenFlags::SQLITE_OPEN_NOFOLLOW);

fn initialize(root: &Path, lock: &PrivateLock, mode: &str) -> Result<()> {
    // Un arrêt avant le renommage ne laisse qu'une base provisoire sans
    // données de collecte. Ne jamais adopter ni effacer un ancien temporaire.
    for suffix in ["-journal", "-wal", "-shm"] {
        if !root
            .join(format!("{DB_NAME}{suffix}"))
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err("foreign database");
        }
    }
    let temporary = crate::files::temporary(root, DB_NAME)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(|_| "initialization")?;
    let mut db = Connection::open_with_flags(&temporary, DB_FLAGS).map_err(db_error)?;
    schema(&mut db, mode, true)?;
    db.close().map_err(|_| "initialization")?;
    file.sync_all().map_err(|_| "initialization")?;
    let held = file.metadata().map_err(|_| "initialization")?;
    let disk = temporary.symlink_metadata().map_err(|_| "initialization")?;
    if !private(&disk) || (held.dev(), held.ino()) != (disk.dev(), disk.ino()) {
        return Err("initialization");
    }
    lock.check(root)?;
    crate::files::publish_new(&temporary, &root.join(DB_NAME)).map_err(|_| "initialization")?;
    File::open(root)
        .and_then(|d| d.sync_all())
        .map_err(|_| "initialization")
}

impl State {
    /// Graine propre à l’installation, conservée hors des fiches et du relevé.
    pub fn origin_seed(&self) -> Result<[u8; 32]> {
        let _tx = self.checked()?;
        self.verified.get().origin_seed.ok_or("integrity")
    }

    /// Remplace les deux périmètres ensemble. Avant la première liaison,
    /// les lectures privées voient aussi les anciennes lignes sans origine.
    /// Une fois lié, même un périmètre vide reste restrictif.
    pub fn bind_origins(
        &mut self,
        sources: BTreeMap<&'static str, [u8; 32]>,
        metrics: BTreeMap<&'static str, [u8; 32]>,
    ) {
        self.origins = Some(Origins { sources, metrics });
    }

    pub fn open(root: &Path, simulated: bool) -> Result<Self> {
        crate::files::directory(root)?;
        // Les dossiers temporaires de macOS passent par un alias de /private.
        // Résoudre exclusivement le parent validé, jamais le fichier de base.
        let root = root.canonicalize().map_err(|_| "directory")?;
        let lock = private_file(&root.join(".portal.lock"), true)?;
        lock.try_lock().map_err(|_| "busy")?;
        let lock = PrivateLock(lock);
        lock.check(&root)?;
        let mode = if simulated { "isolated" } else { "network" };
        let path = root.join(DB_NAME);
        if path
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            initialize(&root, &lock, mode)?;
        }
        let meta = private_file(&path, false)?
            .metadata()
            .map_err(|_| "private file")?;
        let identity = (meta.dev(), meta.ino());
        check_files(&root, identity)?;
        let mut db = Connection::open_with_flags(&path, DB_FLAGS).map_err(db_error)?;
        db.busy_timeout(Duration::from_millis(500))
            .map_err(db_error)?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;
                           PRAGMA foreign_keys=ON; PRAGMA cache_size=-2048;",
        )
        .map_err(db_error)?;
        lock.check(&root)?;
        let verified = Cell::new(schema(&mut db, mode, false)?);
        let journal: String = db
            .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
            .map_err(db_error)?;
        if journal != "delete" {
            return Err("journal");
        }
        Ok(Self {
            db,
            lock,
            mode,
            root,
            identity,
            verified,
            origins: None,
        })
    }

    // data_version ne change que pour une écriture d'une autre connexion.
    // Le verrou couvre la vérification et la réutilisation des fiches inchangées.
    fn checked(&self) -> Result<Transaction<'_>> {
        self.lock.check(&self.root)?;
        check_files(&self.root, self.identity)?;
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let current = data_version(&tx)?;
        if current != self.verified.get().data_version {
            let id: i64 = tx
                .pragma_query_value(None, "application_id", |r| r.get(0))
                .map_err(db_error)?;
            let v: i64 = tx
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(db_error)?;
            if id != PORTAL || v != SCHEMA {
                return Err("incompatible database");
            }
            let verified = verify(&tx, self.mode, v)?;
            if verified.origin_seed != self.verified.get().origin_seed {
                return Err("integrity");
            }
            self.verified.set(verified);
        }
        Ok(tx)
    }

    pub fn configuration(&self) -> Result<Option<Vec<u8>>> {
        let tx = self.checked()?;
        document(&tx, "settings", MAX_CONFIG, None)
    }

    /// Réhydrater uniquement les fiches liées à l’instantané, dans une zone privée vide.
    pub fn restore(&self, target: &Path) -> Result<Option<Value>> {
        use std::io::Write;
        self.restore_with(|name, bytes| {
            File::create_new(target.join(name))
                .and_then(|mut f| f.write_all(bytes))
                .map_err(|_| "restore")
        })
    }

    pub(crate) fn restore_with(
        &self,
        mut write: impl FnMut(&str, &[u8]) -> Result<()>,
    ) -> Result<Option<Value>> {
        let tx = self.checked()?;
        let frame = match snapshot(&tx, "snapshot")? {
            Some(frame) => frame,
            None => match snapshot(&tx, "snapshot-v1")? {
                Some(legacy) => legacy,
                None => return Ok(None),
            },
        };
        for (key, name) in SHEETS {
            if let Some(rev) = expected(&frame, key) {
                let sheet = document(&tx, name, MAX_SHEET, Some(rev))?.ok_or("integrity")?;
                write(name, &sheet)?;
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
        let now = validate_frame(frame)?;
        let bytes = serde_json::to_vec(frame).map_err(|_| "invalid")?;
        if bytes.len() > MAX_INDEX
            || config.is_empty()
            || config.len() > MAX_CONFIG
            || std::str::from_utf8(config).is_err()
        {
            return Err("snapshot size");
        }
        let tx = self.checked()?;
        let previous = self.verified.get();
        let latest = previous.latest.max(now);
        if now < latest {
            save_document(&tx, "clock", &latest.to_be_bytes())?;
        } else if previous.now < previous.latest {
            tx.execute("DELETE FROM documents WHERE name='clock'", [])
                .map_err(db_error)?;
        }
        tx.execute("DELETE FROM documents WHERE name='snapshot-v1'", [])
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
            let bytes = crate::files::read(&root.join(name), MAX_SHEET as u64)?;
            if version(&bytes) != rev {
                return Err("integrity");
            }
            validate_sheet(key, &bytes)?;
            save_document(&tx, name, &bytes)?;
        }
        {
            // Après un recul, une vraie tentative remplace la date devenue
            // future de sa source. Un résultat simplement retardé ne le peut pas.
            let mut upsert = tx
                .prepare(
                    "INSERT INTO observations(source,attempted,success,origin) VALUES(?1,?2,?3,?5)
                 ON CONFLICT(source) DO UPDATE SET attempted=excluded.attempted,origin=excluded.origin,
                 success=CASE WHEN observations.origin IS NOT excluded.origin OR
                     observations.success IS NULL OR observations.success>excluded.attempted OR
                     excluded.success > observations.success THEN excluded.success
                     ELSE observations.success END
                 WHERE observations.origin IS NOT excluded.origin OR
                 observations.attempted > ?4 OR observations.attempted < excluded.attempted OR
                 (excluded.attempted=observations.attempted AND excluded.success IS NOT NULL AND
                  (observations.success IS NULL OR excluded.success>observations.success))",
                )
                .map_err(db_error)?;
            for item in attempts {
                let origin = self
                    .origins
                    .as_ref()
                    .and_then(|o| o.sources.get(item.source));
                if (self.origins.is_some() && origin.is_none())
                    || item.at <= 0
                    || item.at > now
                    || item.success.is_some_and(|s| s <= 0 || s > item.at)
                {
                    continue;
                }
                upsert
                    .execute(params![item.source, item.at, item.success, now, origin])
                    .map_err(db_error)?;
            }
        }
        // Un point par jour et par grandeur, aucune copie des séries détaillées Beszel.
        let first = first_day(latest);
        let meter_latest = meter_calendar(latest)?.max(previous.meter_latest.unwrap_or(i64::MIN));
        let meter_now = meter_calendar(now)?;
        {
            let mut insert = tx
                .prepare(
                    "INSERT INTO measures(metric,day,stamp,value,origin) VALUES(?1,?2,?3,?4,?6)
                 ON CONFLICT(metric,day) DO UPDATE SET stamp=excluded.stamp,value=excluded.value,
                     origin=excluded.origin
                 WHERE measures.origin IS NOT excluded.origin OR
                     measures.stamp > ?5 OR measures.stamp < excluded.stamp",
                )
                .map_err(db_error)?;
            for m in measures {
                let origin = self
                    .origins
                    .as_ref()
                    .and_then(|o| o.metrics.get(m.metric.name()));
                if (self.origins.is_some() && origin.is_none())
                    || m.at > now
                    || m.at <= 0
                    || !m.metric.accepts(m.value)
                {
                    continue;
                }
                let (at, lower, ceiling) = if m.metric == Metric::Energy {
                    (
                        meter_calendar(m.at)?,
                        first_day(meter_latest) - METER_LAG_DAYS,
                        meter_now,
                    )
                } else {
                    (m.at, first, now)
                };
                let day = at.div_euclid(DAY);
                if day < lower || at <= 0 || at > ceiling {
                    continue;
                }
                insert
                    .execute(params![m.metric.name(), day, at, m.value, ceiling, origin])
                    .map_err(db_error)?;
            }
        }
        let meter_first = first_meter_day(&tx, meter_latest)?;
        tx.execute(
            "DELETE FROM measures WHERE (metric!='energy' AND day<?1) OR (metric='energy' AND day<?2)",
            [first, meter_first],
        )
        .map_err(db_error)?;
        // Les comparaisons quotidiennes des deux sources natives respectent
        // aussi le plafond. Les anciennes origines et les autres modules
        // gardent leur politique existante.
        if self.mode == "network"
            && let Some(scope) = self.origins.as_ref()
        {
            tx.execute(
                "DELETE FROM measures WHERE stamp<?1 AND
                ((metric IN ('cpu','ram','temperature') AND origin=?2)
                OR (metric IN ('local-free','portal-free','host-free') AND origin=?3))",
                params![
                    latest.saturating_sub(crate::monitoring_history::RETENTION),
                    scope.metrics.get("cpu"),
                    scope.metrics.get("portal-free")
                ],
            )
            .map_err(db_error)?;
        }
        let has_meter: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM measures WHERE metric='energy')",
                [],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        if has_meter {
            save_document(&tx, "meter-clock", &meter_latest.to_be_bytes())?;
        } else if previous.meter_latest.is_some() {
            tx.execute("DELETE FROM documents WHERE name='meter-clock'", [])
                .map_err(db_error)?;
        }
        verify_attempts(&tx, latest)?;
        self.lock.check(&self.root)?;
        tx.commit().map_err(db_error)?;
        self.verified.set(Verified {
            now,
            latest,
            meter_latest: has_meter.then_some(meter_latest),
            ..previous
        });
        Ok(())
    }

    fn observation(&self, source: &str) -> Result<Option<(i64, Option<i64>)>> {
        let tx = self.checked()?;
        let origin = self.origins.as_ref().and_then(|o| o.sources.get(source));
        if self.origins.is_some() && origin.is_none() {
            return Ok(None);
        }
        tx
            .query_row(
                "SELECT attempted,success FROM observations WHERE source=?1 AND (?2 IS NULL OR origin=?2)",
                params![source, origin],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)
    }
    pub fn last_success(&self, source: &str) -> Result<Option<i64>> {
        Ok(self
            .observation(source)?
            .and_then(|v| v.1)
            .filter(|v| *v <= self.verified.get().now))
    }
    pub fn last_attempt(&self, source: &str) -> Result<Option<i64>> {
        Ok(self
            .observation(source)?
            .map(|v| v.0)
            .filter(|v| *v <= self.verified.get().now))
    }
    pub fn history(&self, metric: Metric, now: i64) -> Result<Vec<(i64, f64)>> {
        let tx = self.checked()?;
        let origin = self
            .origins
            .as_ref()
            .and_then(|o| o.metrics.get(metric.name()));
        if self.origins.is_some() && origin.is_none() {
            return Ok(Vec::new());
        }
        let limit = if metric == Metric::Energy {
            meter_calendar(now)?
        } else {
            now
        };
        let since = if self.mode == "network"
            && origin.is_some()
            && matches!(
                metric,
                Metric::Cpu
                    | Metric::Ram
                    | Metric::Temperature
                    | Metric::LocalFree
                    | Metric::PortalFree
                    | Metric::HostFree
            ) {
            limit.saturating_sub(crate::monitoring_history::RETENTION)
        } else {
            i64::MIN
        };
        let mut query = tx
            .prepare(
                "SELECT stamp,value FROM measures WHERE metric=?1 AND day>=?2 AND stamp<=?3
             AND (?4 IS NULL OR origin=?4) AND stamp>=?5
             ORDER BY day LIMIT 366",
            )
            .map_err(db_error)?;
        let mut points: Vec<(i64, f64)> = query
            .query_map(
                params![metric.name(), first_day(limit), limit, origin, since],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db_error)?;
        if metric == Metric::Energy {
            for (at, _) in &mut points {
                *at = meter_instant(*at)?;
            }
        }
        Ok(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn monitoring_daily_comparisons_expire_only_for_native_origins() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), false).unwrap();
        let start = 1750000000;
        let scope = |ram| [("cpu", [1; 32]), ("ram", [ram; 32]), ("down", [3; 32])].into();
        state.bind_origins(BTreeMap::new(), scope(2));
        state
            .checkpoint(
                b"fixture",
                &json!({"timestamp":start}),
                root.path(),
                &[],
                &[
                    Measure {
                        metric: Metric::Cpu,
                        at: start,
                        value: 55.,
                    },
                    Measure {
                        metric: Metric::Ram,
                        at: start,
                        value: 33.,
                    },
                    Measure {
                        metric: Metric::Down,
                        at: start,
                        value: 7.,
                    },
                ],
            )
            .unwrap();
        state.bind_origins(BTreeMap::new(), scope(4));
        let next = start + crate::monitoring_history::RETENTION + 1;
        state
            .checkpoint(
                b"fixture",
                &json!({"timestamp":next}),
                root.path(),
                &[],
                &[],
            )
            .unwrap();
        assert!(state.history(Metric::Cpu, next).unwrap().is_empty());
        assert_eq!(state.history(Metric::Down, next).unwrap().len(), 1);
        assert!(state.history(Metric::Ram, next).unwrap().is_empty());
        assert_eq!(
            state
                .db
                .query_row(
                    "SELECT COUNT(*) FROM measures WHERE metric='ram'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        assert_eq!(
            state
                .db
                .query_row(
                    "SELECT COUNT(*) FROM measures WHERE metric='cpu'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn interrupted_first_install_does_not_adopt_temporary_or_replace_another_database() {
        let root = tempfile::tempdir().unwrap();
        let temporary = root.path().join(format!(".{DB_NAME}.1.1"));
        let path = root.path().join(DB_NAME);
        std::fs::write(&temporary, b"partial").unwrap();
        let state = State::open(root.path(), true).unwrap();
        assert!(state.configuration().unwrap().is_none());
        drop(state);
        let before = std::fs::read(&path).unwrap();
        assert!(crate::files::publish_new(&temporary, &path).is_err());
        assert_eq!(std::fs::read(&temporary).unwrap(), b"partial");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(State::open(root.path(), true).is_ok());
    }

    #[test]
    fn restore_callback_only_receives_verified_linked_sheets() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let sheet = br#"{"hours":[]}"#;
        std::fs::write(root.path().join("meteo.json"), sheet).unwrap();
        std::fs::write(root.path().join("details-plex.json"), b"[]").unwrap();
        let frame = json!({"timestamp":1234,"weatherRevision":version(sheet)});
        state
            .checkpoint(b"config", &frame, root.path(), &[], &[])
            .unwrap();
        let mut names = Vec::new();
        let restored = state
            .restore_with(|name, bytes| {
                names.push(name.to_owned());
                assert_eq!(bytes, sheet);
                Ok(())
            })
            .unwrap();
        assert_eq!(restored, Some(frame));
        assert_eq!(names, ["meteo.json"]);
        assert_eq!(state.restore_with(|_, _| Err("write")), Err("write"));
    }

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
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            root.path().join(DB_NAME),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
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
        // La migration doit rester lisible après un second redémarrage, même
        // si le premier point de reprise moderne n'est pas encore validé.
        drop(state);
        let mut state = State::open(root.path(), false).unwrap();
        assert!(state.configuration().unwrap().is_none());
        assert_eq!(
            state.restore(root.path()).unwrap().unwrap()["timestamp"],
            1750000000
        );
        state
            .checkpoint(
                b"config",
                &json!({"timestamp":1750000001}),
                root.path(),
                &[],
                &[],
            )
            .unwrap();
        drop(state);
        let state = State::open(root.path(), false).unwrap();
        assert_eq!(state.configuration().unwrap().unwrap(), b"config");
        assert_eq!(
            state.restore(root.path()).unwrap().unwrap()["timestamp"],
            1750000001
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
