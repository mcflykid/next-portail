//! Stockage privé de Monitoring. Le service appelant contrôle la session avant toute lecture.
use rusqlite::OpenFlags;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{os::unix::fs::MetadataExt, path::Path};
mod containers;
pub(crate) use containers::{ContainerBatch, ContainerWindow};

pub const FILE: &str = "monitoring.sqlite3";
const APPLICATION: i64 = 0x4e504d31;

const HOUR: i64 = 3600;
const RAW_WINDOW: i64 = 48 * HOUR;
pub const RETENTION: i64 = 60 * 24 * HOUR;
// Avec les 32 cœurs, trois volumes, RAID, TCP et l’ancien profil de
// montages, 165 séries peuvent coexister. Conserver 29 places pour les
// capteurs sans changer le nombre de points lus ni la rétention.
pub const MAX_SERIES: usize = 194;
const MAX_SENSOR_SERIES: usize = MAX_SERIES - 165;
pub const MAX_ROWS: usize = 4096;
pub(crate) const MIN_INTERVAL: i64 = 60;

#[derive(Debug)]
pub enum Error {
    Invalid,
    Capacity,
    TooManyRows,
    Database,
}

impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Database
    }
}

#[derive(Clone, Copy)]
pub struct Sample<'a> {
    pub series: &'a str,
    pub at: i64,
    pub value: f64,
}

#[derive(Debug, PartialEq)]
pub struct Point {
    pub at: i64,
    pub width: i64,
    pub minimum: f64,
    pub maximum: f64,
    pub total: f64,
    pub samples: i64,
    pub(crate) minutes: Option<i64>,
}

impl Point {
    pub fn mean(&self) -> f64 {
        self.total / self.samples as f64
    }
}

pub struct History(Connection, Option<Identity>);

struct Identity {
    path: std::path::PathBuf,
    file: (u64, u64),
}
impl Identity {
    fn check(&self) -> Result<(), Error> {
        crate::state::check_database(&self.path, self.file).map_err(|_| Error::Database)
    }
}

fn valid_series(series: &str) -> bool {
    !series.is_empty()
        && series.len() <= 96
        && series
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_.".contains(&c))
}

// Seules ces séries sont additionnées ou empilées par le client privé.
fn composable(series: &str) -> bool {
    match series.strip_prefix("host.").unwrap_or(series) {
        "ram.used" | "ram.cache" | "ram.buffers" | "ram.swap_in" | "ram.swap_out"
        | "cpu.system" | "cpu.user" | "cpu.iowait" | "cpu.steal" | "cpu.idle" | "cpu.irq"
        | "cpu.softirq" | "cpu.nice" | "network.rx" | "network.tx" => true,
        name => matches!(name.split_once('.'), Some(("storage"|"raid",field)) if
            ["read","write","read_time","write_time"].iter().any(|metric|field.ends_with(metric))),
    }
}

impl History {
    /// Ouvrir uniquement un fichier dédié dans le dossier AppData privé.
    pub fn open(path: &Path) -> Result<Self, Error> {
        #[cfg(test)]
        if path == Path::new(":memory:") {
            return Self::initialize(Connection::open_in_memory()?, None);
        }
        let (db, id) = Self::connect(path, false)?;
        Self::initialize(db, Some(id))
    }

    pub fn reader(root: &Path) -> Result<Self, Error> {
        let (db, id) = Self::connect(&root.join(FILE), true)?;
        Ok(Self(db, Some(id)))
    }

    fn connect(path: &Path, read: bool) -> Result<(Connection, Identity), Error> {
        // Résoudre uniquement le dossier AppData, comme la base principale.
        let root = path
            .parent()
            .ok_or(Error::Invalid)?
            .canonicalize()
            .map_err(|_| Error::Database)?;
        let name = path.file_name().ok_or(Error::Invalid)?;
        let path = &root.join(name);
        if !read
            && path
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            drop(crate::state::private_file(path, true).map_err(|_| Error::Database)?);
        }
        let meta = path.symlink_metadata().map_err(|_| Error::Database)?;
        let id = Identity {
            path: path.to_owned(),
            file: (meta.dev(), meta.ino()),
        };
        id.check()?;
        let flags = if read {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        };
        let db = Connection::open_with_flags(
            path,
            flags | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(std::time::Duration::from_millis(150))?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA cache_size=-1024; PRAGMA temp_store=MEMORY;",
        )?;
        id.check()?;
        let app: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if app != APPLICATION && (read || app != 0 || meta.len() != 0) {
            return Err(Error::Database);
        }
        Ok((db, id))
    }

    fn initialize(db: Connection, id: Option<Identity>) -> Result<Self, Error> {
        db.execute_batch(
            "PRAGMA secure_delete=ON; BEGIN IMMEDIATE;
             PRAGMA application_id=0x4e504d31;
             CREATE TABLE IF NOT EXISTS maintenance (
                slot INTEGER PRIMARY KEY CHECK (slot = 1), last INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS series (
                id TEXT PRIMARY KEY, last INTEGER NOT NULL
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS points (
                series TEXT NOT NULL, ts INTEGER NOT NULL, value REAL NOT NULL,
                PRIMARY KEY (series, ts)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS hours (
                series TEXT NOT NULL, ts INTEGER NOT NULL, minimum REAL NOT NULL,
                maximum REAL NOT NULL, total REAL NOT NULL, samples INTEGER NOT NULL,
                PRIMARY KEY (series, ts)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS hour_minutes (
                ts INTEGER NOT NULL, series TEXT NOT NULL, bits INTEGER NOT NULL,
                PRIMARY KEY (ts, series)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS points_by_time ON points(ts);
             CREATE INDEX IF NOT EXISTS hours_by_time ON hours(ts);",
        )?;
        containers::initialize(&db)?;
        db.execute_batch("COMMIT;")?;
        Ok(Self(db, id))
    }

    /// Une transaction par cycle. Un lot vide effectue uniquement la maintenance.
    /// Les doublons et les points anciens ou trop rapprochés sont ignorés.
    pub fn record(&mut self, now: i64, batch: &[Sample<'_>]) -> Result<usize, Error> {
        self.record_with_containers(now, batch, None)
            .map(|(n, _)| n)
    }

    pub(crate) fn record_with_containers(
        &mut self,
        now: i64,
        batch: &[Sample<'_>],
        docker: Option<&ContainerBatch<'_>>,
    ) -> Result<(usize, usize), Error> {
        if now < 0
            || batch.len() > MAX_SERIES
            || batch.iter().any(|s| {
                !valid_series(s.series)
                    || !(0..=now).contains(&s.at)
                    || !s.value.is_finite()
                    || s.value.abs() > 1e100
            })
        {
            return Err(Error::Invalid);
        }

        if let Some(id) = &self.1 {
            id.check()?;
        }
        let cutoff = now - RETENTION;
        let closed = ((now - RAW_WINDOW).div_euclid(HOUR)) * HOUR;
        let first_full_hour = (cutoff + HOUR - 1).div_euclid(HOUR) * HOUR;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let advanced = tx.execute(
            "INSERT INTO maintenance VALUES (1, ?1)
             ON CONFLICT(slot) DO UPDATE SET last = excluded.last WHERE last <= excluded.last",
            [now],
        )?;
        if advanced == 0 {
            return Err(Error::Invalid);
        }
        let written = containers::maintain(&tx, now, docker)?;
        // Avant le nouveau lot, un long arrêt peut avoir fermé toutes les
        // heures brutes. Tester les bornes par index dans la transaction.
        let (compact, keep_raw, expire_all): (bool, bool, bool) = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM points WHERE ts < ?1),
                    EXISTS(SELECT 1 FROM points WHERE ts >= ?1),
                    COALESCE((SELECT max(ts) FROM hours) < ?2, 0)",
            [closed, cutoff],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        tx.execute("DELETE FROM hour_minutes WHERE ts < ?1", [cutoff])?;
        if expire_all {
            tx.execute("DELETE FROM hours", [])?;
        } else {
            tx.execute("DELETE FROM hours WHERE ts < ?1", [cutoff])?;
        }
        if compact {
            // Le parcours par série suit la clé (series, ts). Les points trop
            // anciens sont exclus de la consolidation puis purgés avec le lot.
            tx.execute(
                "INSERT INTO hours
                 SELECT s.id, p.ts / 3600 * 3600, min(p.value), max(p.value), sum(p.value), count(*)
                 FROM (SELECT DISTINCT series AS id FROM points WHERE ts >= ?1 AND ts < ?2) s
                 CROSS JOIN points p ON p.series = s.id
                 WHERE p.ts >= ?1 AND p.ts < ?2 GROUP BY s.id, p.ts / 3600
                 ON CONFLICT(series, ts) DO UPDATE SET
                     minimum = min(minimum, excluded.minimum),
                     maximum = max(maximum, excluded.maximum),
                     total = total + excluded.total,
                     samples = samples + excluded.samples",
                [first_full_hour, closed],
            )?;
            // Deux échantillons d’une même série sont espacés d’au moins
            // 60 s. Une addition des bits des minutes est donc exacte.
            let mut keys = tx.prepare("SELECT id FROM series WHERE last >= ?1")?;
            let mut minutes = tx.prepare(
                "INSERT INTO hour_minutes
                 SELECT ts/3600*3600, series, sum(1 << ((ts % 3600) / 60)) FROM points
                 WHERE series=?1 AND ts>=?2 AND ts<?3
                 GROUP BY ts/3600 HAVING count(*) < 60",
            )?;
            for key in keys.query_map([first_full_hour], |row| row.get::<_, String>(0))? {
                let key = key?;
                if composable(&key) {
                    minutes.execute(params![key, first_full_hour, closed])?;
                }
            }
            if keep_raw {
                tx.execute("DELETE FROM points WHERE ts < ?1", [closed])?;
            } else {
                tx.execute("DELETE FROM points", [])?;
            }
        }
        tx.execute("DELETE FROM series WHERE last < ?1", [first_full_hour])?;
        let mut accepted = 0;
        if !batch.is_empty() {
            // Les préparations ne dépendent pas de la série. Garder la lecture
            // du dernier instant dans la transaction, y compris entre doublons.
            let mut last = tx.prepare("SELECT last FROM series WHERE id = ?1")?;
            let mut point = tx.prepare("INSERT INTO points VALUES (?1, ?2, ?3)")?;
            let mut update = tx.prepare(
                "INSERT INTO series VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET last = excluded.last",
            )?;
            let mut count: i64 =
                tx.query_row("SELECT count(*) FROM series", [], |row| row.get(0))?;
            for sample in batch.iter().filter(|s| s.at >= closed) {
                let prior: Option<i64> = last
                    .query_row([sample.series], |row| row.get(0))
                    .optional()?;
                if let Some(at) = prior {
                    if sample.at - at < MIN_INTERVAL {
                        continue;
                    }
                } else {
                    // Une renumérotation hwmon ne doit pas épuiser les places
                    // réservées à la collecte des séries stables.
                    if sample.series.starts_with("cpu.sensor")
                        && tx.query_row(
                            "SELECT count(*) FROM series WHERE id GLOB 'cpu.sensor*'",
                            [],
                            |r| r.get::<_, i64>(0),
                        )? >= MAX_SENSOR_SERIES as i64
                    {
                        continue;
                    }
                    if count >= MAX_SERIES as i64 {
                        return Err(Error::Capacity);
                    }
                    count += 1;
                }
                point.execute(params![sample.series, sample.at, sample.value])?;
                update.execute(params![sample.series, sample.at])?;
                accepted += 1;
            }
        }
        tx.commit()?;
        Ok((accepted, written))
    }

    /// Une série exacte, une fenêtre semi-ouverte. Le serveur fixe `now`.
    pub fn read(&self, series: &str, now: i64, start: i64, end: i64) -> Result<Vec<Point>, Error> {
        if !valid_series(series)
            || now < 0
            || start < 0
            || start < now - RETENTION
            || start >= end
            || end <= 0
            || end - 1 > now
        {
            return Err(Error::Invalid);
        }
        if let Some(id) = &self.1 {
            id.check()?;
        }
        // Les minutes couvrent au plus 48 h plus l’heure courante. Sur les
        // longues périodes, vérifier la 4 097e ligne dans les index avant de
        // construire un vecteur détaillé qui serait aussitôt écarté.
        const MAX_RAW: i64 = (RAW_WINDOW + HOUR) / MIN_INTERVAL;
        if end - start > (MAX_ROWS as i64 - MAX_RAW) * HOUR {
            // Les mesures combinées mais collectées indépendamment gardent
            // une résolution commune, même après la perte d’un compteur.
            let group: &[&str] = match series {
                "ram.used" | "ram.cache" | "ram.buffers" => {
                    &["ram.used", "ram.cache", "ram.buffers"]
                }
                "ram.swap_in" | "ram.swap_out" => &["ram.swap_in", "ram.swap_out"],
                "network.rx" | "network.tx" => &["network.rx", "network.tx"],
                _ => std::slice::from_ref(&series),
            };
            let mut size = self.0.prepare(
                "SELECT EXISTS(
                    SELECT 1 FROM points WHERE series = ?1 AND ts >= ?2 AND ts < ?3
                    UNION ALL
                    SELECT 1 FROM hours WHERE series = ?1 AND ts >= ?2 AND ts <= ?3 - 3600
                    LIMIT 1 OFFSET ?4)",
            )?;
            for key in group {
                if size.query_row(params![key, start, end, MAX_ROWS as i64], |row| {
                    row.get::<_, bool>(0)
                })? {
                    return self.query_points(series, start, end, true);
                }
            }
        }
        // Un autre cycle a pu écrire depuis le test, ou l’entretien être retardé.
        let points = self.query_points(series, start, end, false)?;
        if points.len() <= MAX_ROWS {
            return Ok(points);
        }
        self.query_points(series, start, end, true)
    }

    fn query_points(
        &self,
        series: &str,
        start: i64,
        end: i64,
        hourly: bool,
    ) -> Result<Vec<Point>, Error> {
        // Une ancienne base reste lisible par le serveur privé avant même
        // le premier cycle d’écriture. Aucune couverture n’est extrapolée.
        let grouped = composable(series);
        let (join, mask) =
            if grouped && end - start >= HOUR && self.0.table_exists(None, "hour_minutes")? {
                (
                    " LEFT JOIN hour_minutes m ON m.ts=h.ts AND m.series=h.series",
                    "m.bits",
                )
            } else {
                ("", "NULL")
            };
        let raw = if hourly {
            "SELECT max(bucket, ?2), min(3600 - (max(bucket, ?2) - bucket), ?3 - max(bucket, ?2)),
                    min(value), max(value), sum(value), count(*), sum(1 << ((ts % 3600) / 60))
             FROM (SELECT ts / 3600 * 3600 AS bucket, ts, value FROM points
                   WHERE series = ?1 AND ts >= ?2 AND ts < ?3)
             GROUP BY bucket"
        } else {
            "SELECT ts, 0, value, value, value, 1, NULL FROM points
             WHERE series = ?1 AND ts >= ?2 AND ts < ?3"
        };
        let mut stmt = self.0.prepare(&format!(
            "{raw} UNION ALL
             SELECT h.ts, 3600, h.minimum, h.maximum, h.total, h.samples, {mask} FROM hours h{join}
             WHERE h.series = ?1 AND h.ts >= ?2 AND h.ts <= ?3 - 3600
             ORDER BY 1 LIMIT ?4"
        ))?;
        let points = stmt
            .query_map(params![series, start, end, MAX_ROWS as i64 + 1], |row| {
                let samples = row.get::<_, i64>(5)?;
                let minutes = row.get::<_, Option<i64>>(6)?.filter(|m| {
                    grouped
                        && samples < 60
                        && *m > 0
                        && *m < 1 << 60
                        && i64::from(m.count_ones()) == samples
                });
                Ok(Point {
                    at: row.get(0)?,
                    width: row.get(1)?,
                    minimum: row.get(2)?,
                    maximum: row.get(3)?,
                    total: row.get(4)?,
                    samples,
                    minutes,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if hourly && points.len() > MAX_ROWS {
            return Err(Error::TooManyRows);
        }
        Ok(points)
    }
}

#[derive(Clone, Copy)]
pub struct Counter<'a> {
    pub generation: &'a str,
    pub at: i64,
    pub count: u64,
}

/// Une mesure absente, un reset ou une génération différente laisse un trou.
pub fn rate(
    previous: Option<Counter<'_>>,
    current: Option<Counter<'_>>,
    interval: i64,
) -> Option<f64> {
    let (previous, current) = (previous?, current?);
    let elapsed = current.at.checked_sub(previous.at)?;
    if current.generation != previous.generation
        || !(1..=interval.checked_mul(2)?).contains(&elapsed)
    {
        return None;
    }
    Some(current.count.checked_sub(previous.count)? as f64 / elapsed as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: i64 = 100 * 24 * HOUR;

    fn point(series: &str, at: i64, value: f64) -> Sample<'_> {
        Sample { series, at, value }
    }

    #[test]
    fn private_file_rejects_foreign_data_links_and_open_permissions() {
        use std::{
            fs,
            os::unix::fs::{MetadataExt, PermissionsExt, symlink},
        };
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("monitoring.sqlite3");
        let target = dir.path().join("portail.sqlite3");
        assert!(History::reader(dir.path()).is_err());
        assert!(!db.exists());
        fs::write(&target, b"private").unwrap();
        symlink(&target, &db).unwrap();
        assert!(History::open(&db).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"private");
        fs::remove_file(&db).unwrap();
        let mut history = History::open(&db).unwrap();
        assert_eq!(db.metadata().unwrap().mode() & 0o777, 0o600);
        history.record(BASE, &[point("ram", BASE, 0.)]).unwrap();
        drop(history);
        let mut reader = History::reader(dir.path()).unwrap();
        assert_eq!(
            reader.read("ram", BASE, BASE - 1, BASE + 1).unwrap()[0].mean(),
            0.
        );
        assert!(reader.record(BASE + 60, &[]).is_err());
        drop(reader);
        let link = dir.path().join("other");
        fs::hard_link(&db, &link).unwrap();
        assert!(History::open(&db).is_err());
        fs::remove_file(&link).unwrap();
        fs::set_permissions(&db, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(History::open(&db).is_err());
        fs::set_permissions(&db, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&target, dir.path().join("monitoring.sqlite3-journal")).unwrap();
        assert!(History::open(&db).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"private");
        let foreign = dir.path().join("existing.sqlite");
        drop(crate::state::private_file(&foreign, true).unwrap());
        Connection::open(&foreign)
            .unwrap()
            .execute_batch("CREATE TABLE elsewhere (n);")
            .unwrap();
        assert!(History::open(&foreign).is_err());
    }

    #[test]
    fn compaction_reopen_and_expiration_keep_holes_and_exact_statistics() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monitoring.sqlite");
        let mut history = History::open(&path).unwrap();
        let points = [point("cpu", BASE, 2.), point("cpu", BASE + 120, 6.)];
        assert_eq!(history.record(BASE + 120, &points).unwrap(), 2);
        let raw = history.read("cpu", BASE + 120, BASE, BASE + 121).unwrap();
        assert_eq!(
            raw.iter().map(|p| p.at).collect::<Vec<_>>(),
            [BASE, BASE + 120]
        );
        drop(history);
        let mut history = History::open(&path).unwrap();
        assert_eq!(history.record(BASE + 120, &points).unwrap(), 0);
        let next = BASE + RAW_WINDOW + HOUR;
        for _ in 0..2 {
            history.record(next, &[]).unwrap();
            assert_eq!(
                history.read("cpu", next, BASE, BASE + HOUR).unwrap(),
                [Point {
                    at: BASE,
                    width: HOUR,
                    minimum: 2.,
                    maximum: 6.,
                    total: 8.,
                    samples: 2,
                    minutes: None,
                },]
            );
        }
        let expired = BASE + RETENTION + 1;
        history.record(expired, &[]).unwrap();
        assert!(
            history
                .read("cpu", expired, BASE + 1, expired)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            history
                .0
                .query_row("SELECT count(*) FROM hours", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(matches!(history.record(next, &[]), Err(Error::Invalid)));
    }

    #[test]
    fn maintenance_keeps_all_unexpired_samples_and_the_restarting_batch() {
        let mut history = History::open(Path::new(":memory:")).unwrap();
        let now = BASE + RAW_WINDOW + HOUR;
        // La mesure reste une source d'historique même si sa dernière date
        // d'écriture n'est plus disponible dans le catalogue.
        history
            .0
            .execute("INSERT INTO points VALUES ('cpu.busy', ?1, 5)", [BASE])
            .unwrap();
        let batch = [point("cpu.busy", now, 0.)];
        assert_eq!(history.record(now, &batch).unwrap(), 1);
        let rows = history.read("cpu.busy", now, BASE, now + 1).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].at, rows[0].width, rows[0].mean()),
            (BASE, HOUR, 5.)
        );
        assert_eq!((rows[1].at, rows[1].width, rows[1].mean()), (now, 0, 0.));
    }

    #[test]
    fn one_batch_preserves_order_zero_and_unique_timestamps() {
        let mut history = History::open(Path::new(":memory:")).unwrap();
        let batch = [
            point("ram.free", BASE, 0.),
            point("ram.free", BASE, 2.),
            point("cpu.busy", BASE, 100.),
            point("ram.free", BASE + 59, 3.),
            point("ram.free", BASE + 60, 1.),
            point("cpu.busy", BASE - 1, 4.),
        ];
        let now = BASE + 60;
        assert_eq!(history.record(now, &batch).unwrap(), 3);
        assert_eq!(history.record(now, &batch).unwrap(), 0);
        let values = |id| {
            history
                .read(id, now, BASE - 1, now + 1)
                .unwrap()
                .iter()
                .map(Point::mean)
                .collect::<Vec<_>>()
        };
        assert_eq!(values("ram.free"), [0., 1.]);
        assert_eq!(values("cpu.busy"), [100.]);
    }

    #[test]
    fn sensor_renumbering_keeps_space_for_host_metrics() {
        let mut history = History::open(Path::new(":memory:")).unwrap();
        let channels = (0..=MAX_SENSOR_SERIES)
            .map(|i| format!("cpu.sensor{i}_1"))
            .collect::<Vec<_>>();
        let mut batch = channels
            .iter()
            .map(|k| point(k, BASE, 4.))
            .collect::<Vec<_>>();
        batch.push(point("cpu.busy", BASE, 25.));
        assert_eq!(history.record(BASE, &batch).unwrap(), MAX_SENSOR_SERIES + 1);
        assert!(
            history
                .read(channels.last().unwrap(), BASE, BASE, BASE + 1)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            history
                .read("cpu.busy", BASE, BASE, BASE + 1)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn limits_and_transaction_rollback() {
        let mut history = History::open(Path::new(":memory:")).unwrap();
        let ids: Vec<_> = (0..MAX_SERIES).map(|id| format!("cpu.{id}")).collect();
        let batch: Vec<_> = ids.iter().map(|id| point(id, BASE, 1.)).collect();
        assert_eq!(history.record(BASE, &batch).unwrap(), MAX_SERIES);
        let next = BASE + 60;
        let batch = [point(&ids[0], next, 2.), point("extra", next, 3.)];
        assert!(matches!(history.record(next, &batch), Err(Error::Capacity)));
        assert_eq!(
            history.read(&ids[0], next, BASE, next + 1).unwrap().len(),
            1
        );
        assert!(matches!(
            history.read("cpu*", next, BASE, next),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            history.read(&ids[0], next, BASE, next + 2),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            history.read(&ids[0], next, BASE - RETENTION, next),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            history.record(next, &[point("cpu", next, f64::NAN)]),
            Err(Error::Invalid)
        ));
    }

    #[test]
    fn read_caps_dense_series_and_maintenance_expires_raw_after_downtime() {
        let mut history = History::open(Path::new(":memory:")).unwrap();
        let raw_start = BASE + RETENTION - RAW_WINDOW;
        let gap = raw_start + HOUR;
        let end = BASE + RETENTION - 17;
        let now = end - 1;
        history
            .0
            .execute(
                "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i < 1391)
             INSERT INTO hours SELECT 'cpu', ?1+i*3600, 0,59,1770,60 FROM n",
                [BASE],
            )
            .unwrap();
        history
            .0
            .execute(
                "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i < 2879)
             INSERT INTO points SELECT 'cpu', ?1+i*60, i%60 FROM n WHERE i/60 != 1",
                [raw_start],
            )
            .unwrap();
        assert_eq!(
            history.query_points("cpu", BASE, end, false).unwrap().len(),
            MAX_ROWS + 1
        );
        let boundary = BASE + 116 * HOUR;
        let exact = history.read("cpu", now, boundary, end).unwrap();
        assert_eq!(exact.len(), MAX_ROWS);
        assert_eq!(exact.last().unwrap().width, 0);
        let overflow = history.read("cpu", now, boundary - HOUR, end).unwrap();
        assert_eq!(overflow.len(), 1439 - 115);
        assert!(overflow.iter().all(|p| p.width > 0));
        let points = history.read("cpu", now, BASE - 16, end).unwrap();
        assert_eq!(points.len(), 1439);
        let last = points.last().unwrap();
        assert_eq!(last.at + last.width, end);
        assert!(points.iter().all(|p| p.at >= BASE && p.at + p.width <= end));
        assert!(points.iter().all(|p| p.at != gap));
        for p in [&points[0], &points[1392], last] {
            assert_eq!(
                (p.minimum, p.maximum, p.mean(), p.samples),
                (0., 59., 29.5, 60)
            );
        }
        history.record(now + RETENTION + 1, &[]).unwrap();
        for table in ["points", "hours"] {
            let count = history
                .0
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap();
            assert_eq!(count, 0);
        }
    }

    #[test]
    fn coverage_respects_partial_hours_raw_edges_and_absolute_purge() {
        let mut history = History::open(Path::new(":memory:")).unwrap();
        let mut batch = Vec::new();
        let keys = [
            "ram.cache",
            "ram.buffers",
            "network.rx",
            "cpu.idle",
            "host.storage.root_read",
            "raid.write_time",
            "cpu.busy",
        ];
        for key in keys {
            for minute in [0, 29, 30, 59] {
                batch.push(point(key, BASE + minute * 60, minute as f64));
            }
        }
        // Une seule entrée par série et minute, même quand les secondes diffèrent.
        batch.push(point("network.rx", BASE + 3599, 1.));
        assert_eq!(history.record(BASE + 3599, &batch).unwrap(), 28);
        let edge = history
            .query_points("ram.cache", BASE + 60, BASE + 1801, true)
            .unwrap();
        assert_eq!(
            (edge[0].at, edge[0].width, edge[0].samples),
            (BASE + 60, 1741, 2)
        );
        assert_eq!(edge[0].minutes, Some((1 << 29) | (1 << 30)));
        let next = BASE + RAW_WINDOW + HOUR;
        history.record(next, &[]).unwrap();
        let mask = Some(1 | (1 << 29) | (1 << 30) | (1 << 59));
        for key in keys {
            let points = history.read(key, next, BASE, BASE + 3600).unwrap();
            assert_eq!(points[0].samples, 4);
            assert_eq!(
                points[0].minutes,
                if key == "cpu.busy" { None } else { mask }
            );
        }
        assert!(
            history
                .read("ram.cache", next, BASE + 1, BASE + 3600)
                .unwrap()
                .is_empty()
        );
        let count = |h: &History| {
            h.0.query_row("SELECT count(*) FROM hour_minutes", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        history.record(BASE + RETENTION, &[]).unwrap();
        assert_eq!(count(&history), 6);
        history.record(BASE + RETENTION + 1, &[]).unwrap();
        assert_eq!(count(&history), 0);
    }

    #[test]
    fn one_missing_tx_sample_does_not_desynchronize_two_days_of_traffic() {
        let history = History::open(Path::new(":memory:")).unwrap();
        let end = BASE + RETENTION;
        let raw = end - RAW_WINDOW;
        // 1 392 heures + 2 705 minutes RX mais une minute TX manquante.
        for key in ["network.rx", "network.tx", "network.rx_errors"] {
            history
                .0
                .execute(
                    "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<1391)
                INSERT INTO hours SELECT ?1,?2+i*3600,1,1,60,60 FROM n",
                    params![key, BASE],
                )
                .unwrap();
            history
                .0
                .execute(
                    "WITH RECURSIVE n(i) AS (SELECT 175 UNION ALL SELECT i+1 FROM n WHERE i<2879)
                INSERT INTO points SELECT ?1,?2+i*60,1 FROM n WHERE ?1='network.rx' OR i!=201",
                    params![key, raw],
                )
                .unwrap();
        }
        let read = |key, start| history.read(key, end - 1, start, end).unwrap();
        let rx = read("network.rx", BASE);
        let tx = read("network.tx", BASE);
        assert_eq!(rx.len(), 1440 - 2);
        assert_eq!(tx.len(), rx.len());
        let lost = 1393;
        assert_eq!(tx[lost].at, raw + 3 * HOUR);
        assert_eq!((rx[lost].samples, tx[lost].samples), (60, 59));
        assert_eq!(tx[lost].minutes, Some(((1_i64 << 60) - 1) ^ (1 << 21)));
        assert_eq!(rx[lost + 1..], tx[lost + 1..]);
        assert_eq!(read("network.rx_errors", BASE).len(), MAX_ROWS);
        for key in ["network.rx", "network.tx"] {
            let day = read(key, end - 86400);
            assert_eq!(day.len(), 1440);
            assert_eq!(day.last().unwrap().width, 0);
        }
    }

    #[test]
    fn memory_layers_keep_the_same_recent_hours_after_a_new_series_appears() {
        let history = History::open(Path::new(":memory:")).unwrap();
        let end = BASE + RETENTION;
        let raw = end - RAW_WINDOW;
        history
            .0
            .execute(
                "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<1391)
             INSERT INTO hours SELECT 'ram.used', ?1+i*3600, 7,7,420,60 FROM n",
                [BASE],
            )
            .unwrap();
        history
            .0
            .execute(
                "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<2879)
             INSERT INTO points SELECT 'ram.used', ?1+i*60, 7 FROM n
             UNION ALL SELECT 'ram.cache', ?1+i*60, 2 FROM n
             UNION ALL SELECT 'ram.buffers', ?1+i*60, i%60 FROM n WHERE i/60 IN (45,47)",
                [raw],
            )
            .unwrap();
        let read = |key, start| history.read(key, end - 1, start, end).unwrap();
        let boundary = BASE + 176 * HOUR;
        assert_eq!(read("ram.used", boundary).len(), MAX_ROWS);
        assert_eq!(read("ram.buffers", boundary).len(), 120);
        for key in ["ram.used", "ram.cache", "ram.buffers"] {
            let points = read(key, BASE);
            let last = points.last().unwrap();
            assert_eq!(
                (last.at, last.width, last.samples),
                (end - HOUR, HOUR, 60),
                "{key}"
            );
        }
        let buffers = read("ram.buffers", BASE);
        assert_eq!(buffers.len(), 2);
        assert_eq!(buffers[0].at, end - 3 * HOUR);
        assert_eq!(
            (buffers[1].minimum, buffers[1].maximum, buffers[1].mean()),
            (0., 59., 29.5)
        );
        // Une autre pile évolue indépendamment de la mémoire.
        history
            .0
            .execute("INSERT INTO points VALUES ('ram.swap_out', ?1, 0)", [raw])
            .unwrap();
        assert_eq!(read("ram.swap_out", BASE)[0].width, 0);
        history
            .0
            .execute_batch(
                "UPDATE points SET series='ram.swap_in' WHERE series='ram.used';
             UPDATE hours SET series='ram.swap_in' WHERE series='ram.used';",
            )
            .unwrap();
        assert_eq!(read("ram.swap_out", BASE)[0].width, HOUR);
        assert_eq!(read("ram.buffers", BASE).len(), 120);
    }

    #[test]
    fn counter_deltas_preserve_resets_and_missing_intervals() {
        let previous = Counter {
            generation: "boot",
            at: 100,
            count: 800,
        };
        for (generation, at, count, expected) in [
            ("boot", 110, 900, Some(10.)),
            ("boot", 110, 800, Some(0.)),
            ("boot", 110, 20, None),
            ("other", 110, 900, None),
            ("boot", 130, 900, None),
            ("boot", 99, 900, None),
        ] {
            assert_eq!(
                rate(
                    Some(previous),
                    Some(Counter {
                        generation,
                        at,
                        count
                    }),
                    10
                ),
                expected
            );
        }
        assert_eq!(rate(Some(previous), None, 10), None);
    }
}
