//! Colonnes dans monitoring.sqlite3, avec la même transaction que les séries hôte.
//! Ordre CPU %, mémoire o, réseau RX + TX o/s, disque lecture + écriture o/s.
use super::{
    Connection, Error, HOUR, History, MAX_ROWS, MIN_INTERVAL, Point, RAW_WINDOW, RETENTION, params,
};
use std::collections::BTreeSet;

const LIMIT: usize = crate::smart_wire::containers::ROWS;
type Key = [u8; 16];
pub(crate) struct ContainerBatch<'a> {
    pub at: i64,
    pub rows: &'a [(Key, [Option<f64>; 4])],
}
pub(crate) struct ContainerWindow {
    pub now: i64,
    pub begin: i64,
    pub end: i64,
    pub hourly: bool,
    pub metric: usize,
}

impl ContainerWindow {
    pub(crate) fn page_size(&self) -> usize {
        // La première et la dernière heure peuvent être partielles.
        if self.begin < 0 || self.end <= self.begin || self.end - self.begin > RETENTION {
            return 0;
        }
        let points = if self.hourly {
            (self.end - 1) / HOUR - self.begin / HOUR + 1
        } else {
            (self.end - self.begin + MIN_INTERVAL - 1) / MIN_INTERVAL
        };
        LIMIT.min(MAX_ROWS / points as usize)
    }
}

pub(super) fn initialize(db: &Connection) -> Result<(), Error> {
    let stats = (0..4)
        .map(|k| {
            format!("lo{k} REAL,hi{k} REAL,sum{k} REAL,mask{k} INTEGER NOT NULL,first{k} INTEGER")
        })
        .collect::<Vec<_>>()
        .join(",");
    db.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS docker_minutes(ts INTEGER NOT NULL,id BLOB NOT NULL,
            v0 REAL,v1 REAL,v2 REAL,v3 REAL,PRIMARY KEY(ts,id)) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS docker_minutes_id ON docker_minutes(id,ts);
         CREATE TABLE IF NOT EXISTS docker_hours(ts INTEGER NOT NULL,id BLOB NOT NULL,
            {stats},PRIMARY KEY(ts,id)) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS docker_hours_id ON docker_hours(id,ts);"
    ))?;
    Ok(())
}

pub(super) fn maintain(
    db: &Connection,
    now: i64,
    batch: Option<&ContainerBatch<'_>>,
) -> Result<usize, Error> {
    // La lecture vérifie également la limite absolue tant qu’un retard de purge subsiste.
    let cutoff = now - RETENTION;
    for table in ["docker_minutes", "docker_hours"] {
        db.execute(
            &format!(
                "DELETE FROM {table} WHERE (ts,id) IN
            (SELECT ts,id FROM {table} WHERE ts<?1 ORDER BY ts,id LIMIT 4096)"
            ),
            [cutoff],
        )?;
    }
    let old: Option<i64> = db.query_row(
        "SELECT min(ts) FROM docker_minutes WHERE ts>=?1 AND ts<?2",
        params![
            (cutoff + HOUR - 1).div_euclid(HOUR) * HOUR,
            (now - RAW_WINDOW).div_euclid(HOUR) * HOUR
        ],
        |r| r.get(0),
    )?;
    if let Some(t) = old {
        let at = t.div_euclid(HOUR) * HOUR;
        let stats = (0..4)
            .map(|k| {
                format!(
                    "min(v{k}),max(v{k}),sum(v{k}),
                 sum(CASE WHEN v{k} IS NULL THEN 0 ELSE 1<<((ts%3600)/60) END),
                 min(CASE WHEN v{k} IS NOT NULL THEN ts%3600 END)"
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        db.execute(
            &format!(
                "INSERT INTO docker_hours SELECT ?1,id,{stats}
             FROM docker_minutes WHERE ts>=?1 AND ts<?2 GROUP BY id"
            ),
            params![at, at + HOUR],
        )?;
        db.execute(
            "DELETE FROM docker_minutes WHERE ts>=?1 AND ts<?2",
            params![at, at + HOUR],
        )?;
    }
    let Some(b) = batch else { return Ok(0) };
    // Le plus grand horodatage d’un lot écrit est indexé et résiste à un redémarrage.
    if b.at <= 0 || b.at > now || b.rows.len() > LIMIT {
        return Err(Error::Invalid);
    }
    // Une source périmée ne doit pas faire perdre le lot hôte.
    if now - b.at > crate::smart_wire::containers::FRESH {
        return Ok(0);
    }
    let recent: Option<i64> =
        db.query_row("SELECT max(ts) FROM docker_minutes", [], |r| r.get(0))?;
    if recent.is_some_and(|last| b.at - last < MIN_INTERVAL) {
        return Ok(0);
    }
    let mut keys = BTreeSet::new();
    let mut insert = db.prepare("INSERT INTO docker_minutes VALUES(?1,?2,?3,?4,?5,?6)")?;
    let mut count = 0;
    for (id, v) in b.rows {
        if *id == [0; 16]
            || !keys.insert(id)
            || v[0].is_some_and(|x| x > 100.)
            || v.iter()
                .flatten()
                .any(|x| !(0.0..=(1u64 << 54) as f64).contains(x))
        {
            return Err(Error::Invalid);
        }
        if v.iter().any(Option::is_some) {
            count += insert.execute(params![b.at, id, v[0], v[1], v[2], v[3]])?;
        }
    }
    Ok(count)
}

impl History {
    // La file d'écriture est asynchrone. Toutes les pages d'un même
    // inventaire s'arrêtent au dernier lot déjà enregistré lors de l'ouverture.
    pub(crate) fn container_end(&self, at: i64) -> Result<i64, Error> {
        if let Some(id) = &self.1 {
            id.check()?;
        }
        Ok(self.0.query_row(
            "SELECT coalesce((SELECT max(ts)+1 FROM docker_minutes WHERE ts<=?1),
              (SELECT max(ts)+3600 FROM docker_hours WHERE ts<=?1-3599),0)",
            [at],
            |row| row.get(0),
        )?)
    }

    /// Une page de la cohorte autorisée, dans l’ordre de la copie privée.
    /// None exclut cette ligne de la métrique. Les clés et bornes viennent du serveur.
    pub(crate) fn read_containers(
        &self,
        w: ContainerWindow,
        scope: &[Option<(Key, i64)>],
    ) -> Result<Vec<Vec<Point>>, Error> {
        let page_size = w.page_size();
        let ContainerWindow {
            now,
            begin,
            end,
            hourly,
            metric: k,
        } = w;
        let step = if hourly { HOUR } else { MIN_INTERVAL };
        if k >= 4
            || now < 0
            || begin < 0
            || begin < now - RETENTION
            || begin >= end
            || end - 1 > now
            || end - begin > RETENTION
            || !(1..=page_size).contains(&scope.len())
        {
            return Err(Error::Invalid);
        }
        if let Some(id) = &self.1 {
            id.check()?;
        }
        let mut points = vec![];
        let mut used = BTreeSet::new();
        let mut count = 0;
        // Même instantané de lecture, y compris si un compactage se déclenche entre deux lignes.
        let tx = self.0.unchecked_transaction()?;
        let sql = if hourly {
            format!("SELECT ts,sum{k},lo{k},hi{k},mask{k} FROM docker_hours WHERE id=?1 AND ts>=?2/3600*3600 AND ts<=?3-3600 AND mask{k}>0 AND ts+first{k}>=?2
                UNION ALL SELECT ts/3600*3600 AS bucket,sum(v{k}),min(v{k}),max(v{k}),sum(1<<((ts%3600)/60)) FROM docker_minutes
                WHERE id=?1 AND ts>=?4 AND ts<?3 AND v{k} IS NOT NULL GROUP BY bucket HAVING min(ts)>=?2 ORDER BY 1 LIMIT 4097")
        } else {
            format!(
                "SELECT ts,v{k},v{k},v{k},1 FROM docker_minutes
                WHERE id=?1 AND ts>=?2 AND ts<?3 AND v{k} IS NOT NULL ORDER BY ts LIMIT 4097"
            )
        };
        let mut stmt = tx.prepare(&sql)?;
        for entry in scope {
            let mut line = Vec::new();
            if let Some((id, since)) = *entry {
                if id == [0; 16] || !used.insert(id) || !(0..=now).contains(&since) {
                    return Err(Error::Invalid);
                }
                let lower = begin.max(since);
                // Conserver l'heure initiale d'une nouvelle génération. Pour une
                // heure close, prouver qu'aucune mesure ne vient de l'ancienne
                // portée, avant comme après compactage. L'heure ouverte est
                // lue minute par minute depuis la nouvelle borne.
                let mut cursor = if hourly {
                    let scan = if since < end / HOUR * HOUR {
                        begin.max(since / HOUR * HOUR)
                    } else {
                        lower
                    };
                    stmt.query(params![id, lower, end, scan])?
                } else {
                    stmt.query(params![id, lower, end])?
                };
                let mut previous = None;
                while let Some(row) = cursor.next()? {
                    count += 1;
                    if count > MAX_ROWS {
                        return Err(Error::TooManyRows);
                    }
                    let (at, bits): (i64, i64) = (row.get(0)?, row.get(4)?);
                    let samples = i64::from(bits.count_ones());
                    let p = Point {
                        at: at.max(lower),
                        width: if hourly {
                            at.saturating_add(HOUR).min(end) - at.max(lower)
                        } else {
                            0
                        },
                        minimum: row.get(2)?,
                        maximum: row.get(3)?,
                        total: row.get(1)?,
                        samples,
                        minutes: (hourly && samples < 60).then_some(bits),
                    };
                    if !(1..(1i64 << 60)).contains(&bits)
                        || (hourly
                            && (at % HOUR != 0 || p.width <= 0 || samples > (p.width + 59) / 60))
                        || previous.is_some_and(|t| at - t < step)
                        || !p.total.is_finite()
                        || p.total < 0.
                        || p.minimum < 0.
                        || p.maximum < p.minimum
                        || !p.maximum.is_finite()
                    {
                        return Err(Error::Invalid);
                    }
                    previous = Some(at);
                    line.push(p);
                }
            }
            points.push(line);
        }
        drop(stmt);
        tx.commit()?;
        Ok(points)
    }
}

#[test]
fn containers_keep_the_first_unmixed_hour_at_second_resolution() {
    const START: i64 = 1_800_000_000;
    let key = [88; 16];
    let mut db = History::open(std::path::Path::new(":memory:")).unwrap();
    // Un nouvel espace réseau apparaît après le premier relevé CPU.
    for at in [START + 5, START + 65, START + 125] {
        let rows = [(key, [Some(1.), None, (at > START + 5).then_some(16.), None])];
        db.record_with_containers(at, &[], Some(&ContainerBatch { at, rows: &rows }))
            .unwrap();
    }
    for now in [START + HOUR, START + 49 * HOUR] {
        db.record(now, &[]).unwrap();
        let read = |metric, since| {
            db.read_containers(
                ContainerWindow {
                    now,
                    begin: START,
                    end: START + HOUR,
                    hourly: true,
                    metric,
                },
                &[Some((key, since))],
            )
            .unwrap()
        };
        let cpu = read(0, START + 5);
        assert_eq!(
            cpu[0].len(),
            1,
            "le premier relevé ne précède pas la génération"
        );
        assert_eq!(cpu[0][0].samples, 3);
        let net = read(2, START + 65);
        assert_eq!(net[0].len(), 1);
        assert_eq!((net[0][0].minutes, net[0][0].samples), (Some(6), 2));
        assert!(
            read(2, START + 66)[0].is_empty(),
            "deux groupes dans l’heure close"
        );
    }
}

#[test]
fn containers_clip_the_current_hour_and_page_at_4096_points() {
    use std::path::Path;
    const BASE: i64 = 1_800_000_000;
    let mut db = History::open(Path::new(":memory:")).unwrap();
    let key = [42u8; 16];
    for at in [BASE, BASE + 63, BASE + 121, BASE + 123] {
        let rows = [(key, [Some(5.), None, None, None])];
        db.record_with_containers(at, &[], Some(&ContainerBatch { at, rows: &rows }))
            .unwrap();
    }
    let period = |now| ContainerWindow {
        now,
        begin: BASE - 7200,
        end: now + 1,
        hourly: true,
        metric: 0,
    };
    let now = BASE + 125;
    let values = db
        .read_containers(period(now), &[Some((key, BASE + 61))])
        .unwrap();
    let p = &values[0][0];
    assert_eq!(
        (p.at, p.width, p.minutes, p.samples),
        (BASE + 61, 65, Some(6), 2)
    );
    let long = ContainerWindow {
        now,
        begin: now - RETENTION + 1,
        end: now + 1,
        hourly: true,
        metric: 0,
    };
    assert!(db.read_containers(long, &[None; 3]).is_err());
}

#[test]
fn containers_preserve_gaps_compact_and_expire_even_without_new_readings() {
    use super::Sample;
    use std::path::Path;
    const T: i64 = 1_800_000_000;
    let a = [1_u8; 16];
    let b = [2_u8; 16];
    let mut db = History::open(Path::new(":memory:")).unwrap();
    let host = Sample {
        series: "ram.used",
        at: T,
        value: 8.,
    };
    let rows = [
        (a, [Some(0.), Some(16.), Some(80.), None]),
        (b, [Some(1.), Some(10.), None, None]),
    ];
    let batch = ContainerBatch { at: T, rows: &rows };
    assert_eq!(
        db.record_with_containers(T, &[host], Some(&batch)).unwrap(),
        (1, 2)
    );
    let frame = |at| ContainerBatch { at, rows: &rows };
    assert_eq!(
        db.record_with_containers(T + 59, &[], Some(&frame(T + 59)))
            .unwrap(),
        (0, 0)
    );
    assert_eq!(
        db.record_with_containers(T + 120, &[], Some(&frame(T + 120)))
            .unwrap(),
        (0, 2)
    );
    assert_eq!(
        db.record_with_containers(T + 31 * 60, &[], Some(&frame(T + 31 * 60)))
            .unwrap(),
        (0, 2)
    );
    let more = Sample {
        series: "ram.used",
        at: T + HOUR,
        value: 19.,
    };
    assert_eq!(
        db.record_with_containers(T + HOUR, &[more], Some(&frame(T + HOUR - 31)))
            .unwrap(),
        (1, 0)
    );
    let window = |now, metric| ContainerWindow {
        now,
        begin: T,
        end: T + HOUR,
        hourly: true,
        metric,
    };
    for now in [T + HOUR, T + 49 * HOUR] {
        db.record(now, &[]).unwrap();
        let data = db
            .read_containers(window(now, 2), &[Some((a, T)), None])
            .unwrap();
        assert_eq!(data[0][0].minutes, Some(5 + (1 << 31)));
        assert_eq!(data[0][0].mean(), 80.);
        assert_eq!(data[0][0].samples, 3);
        assert!(data[1].is_empty());
        let data = db
            .read_containers(window(now, 0), &[Some((a, T)), Some((b, T + 1))])
            .unwrap();
        assert_eq!(data[0][0].mean(), 0.);
        assert!(data[1].is_empty());
        assert_eq!(db.read("ram.used", now, T, T + HOUR).unwrap()[0].mean(), 8.);
    }
    assert!(
        db.read_containers(window(T + 49 * HOUR, 2), &[Some((a, T)), Some((a, T))])
            .is_err()
    );
    let count = |db: &History, t: &str| {
        db.0.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert_eq!(count(&db, "docker_minutes"), 0);
    assert_eq!(count(&db, "docker_hours"), 2);
    assert_eq!(count(&db, "series"), 1);
    let expired = T + RETENTION + 1;
    assert!(
        db.read_containers(window(expired, 2), &[Some((a, T))])
            .is_err()
    );
    db.record(expired, &[]).unwrap();
    assert_eq!(count(&db, "docker_hours"), 0);
    // La seconde heure hôte est toujours dans la rétention.
    assert_eq!(count(&db, "hours"), 1);
    assert_eq!(
        db.read("ram.used", expired, T + HOUR, T + 2 * HOUR)
            .unwrap()[0]
            .mean(),
        19.
    );
    db.record(expired + HOUR, &[]).unwrap();
    assert_eq!(count(&db, "hours"), 0);
}
