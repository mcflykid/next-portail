//! Compteurs du relais filtré lus dans une projection atomique en lecture seule.
//! Aucune lecture Docker. Les scopes sont des jetons opaques, jamais des chemins.
use crate::smart_wire::containers::{
    EXACT, FRESH, Frame, MAX_FRAME, Measure, RETENTION, ROWS, Row, Summary, limited, token,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_INPUT: usize = 256 * 1024;
const US: i64 = 1_000_000;

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Input {
    version: u8,
    at: i64,
    revision: String,
    total: u8,
    running: Option<u8>,
    #[serde(deserialize_with = "limited::<_,_,ROWS>")]
    rows: Vec<Entry>,
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    summary: Summary,
    sample: Option<Sample>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Sample {
    generation: String,
    at: i64,
    us: i64,
    // nanosecondes consommées / temps hôte cumulé ; mémoire et cache inactif en octets.
    cpu: Option<[u64; 2]>,
    memory: Option<[u64; 2]>,
    io: Option<Device>,
    net: Option<Group>,
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Device {
    scope: String,
    bytes: [u64; 2],
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Group {
    scope: String,
    members: u8,
    bytes: Option<[u64; 2]>,
}

type Groups<'a> = BTreeMap<&'a str, Vec<(&'a str, &'a str, u8, bool)>>;
impl Input {
    // Une seule source d'octets par groupe complet. La permutation est sans effet.
    fn groups(&self) -> Groups<'_> {
        let mut groups = Groups::new();
        for r in &self.rows {
            if let (Some(name), Some(m)) = (&r.summary.name, &r.sample)
                && let Some(g) = &m.net
            {
                groups.entry(&g.scope).or_default().push((
                    &m.generation,
                    name,
                    g.members,
                    g.bytes.is_some(),
                ));
            }
        }
        groups.retain(|_, group| {
            group.sort_unstable();
            group.iter().all(|m| usize::from(m.2) == group.len())
                && group.iter().filter(|m| m.3).count() == 1
        });
        groups
    }
}
fn cpu(prev: &Sample, m: &Sample) -> Option<f64> {
    let [old, total] = prev.cpu?;
    let [new, host] = m.cpu?;
    let n = new.checked_sub(old)?;
    let d = host.checked_sub(total)?;
    if d == 0 || n > d {
        return None;
    }
    Some(n as f64 / d as f64 * 100.)
}
fn pair(us: i64, old: [u64; 2], new: [u64; 2]) -> Option<[f64; 2]> {
    let speed = |i: usize| {
        let v = new[i].checked_sub(old[i])? as f64 / us as f64 * US as f64;
        (v <= EXACT as f64).then_some(v)
    };
    Some([speed(0)?, speed(1)?])
}

#[derive(Default)]
pub(crate) struct Tracker {
    last: i64,
    revision: String,
    previous: Option<(Input, Frame)>,
}
impl Tracker {
    /// Un échec révoque les bases. La dernière date acceptée empêche de rejouer le lot révoqué.
    pub(crate) fn receive(&mut self, now: i64, data: Option<&[u8]>) -> Option<Frame> {
        let prior = self.previous.take();
        let data = data.filter(|d| d.len() <= MAX_INPUT)?;
        let b: Input = serde_json::from_slice(data).ok()?;
        if b.at <= 0 || b.at < self.last || !(0..=FRESH).contains(&now.checked_sub(b.at)?) {
            return None;
        }
        if self.last == b.at {
            let (old, out) = prior?;
            if old != b {
                return None;
            }
            self.previous = Some((old, out.clone()));
            return Some(out);
        }
        if self.revision == b.revision {
            return None;
        }
        let frame = calculate(&b, prior.as_ref())?;
        if !frame.valid(now) {
            return None;
        }
        self.last = b.at;
        self.revision.clone_from(&b.revision);
        self.previous = Some((b, frame.clone()));
        Some(frame)
    }
}

fn calculate(batch: &Input, prior: Option<&(Input, Frame)>) -> Option<Frame> {
    let mut previous = BTreeMap::new();
    let mut before = Groups::new();
    if let Some((old, frame)) = prior {
        before = old.groups();
        for (r, Row(_, v)) in old.rows.iter().zip(&frame.rows) {
            if let (Some(m), Some(v)) = (&r.sample, v) {
                previous.insert(m.generation.as_str(), (&r.summary.name, m, v));
            }
        }
    }
    let here = batch.groups();
    let mut reporters = BTreeMap::new();
    let mut interrupted = BTreeSet::new();
    let mut rows = Vec::with_capacity(batch.rows.len());
    for (i, r) in batch.rows.iter().enumerate() {
        let mut row = Row(r.summary.clone(), None);
        let Some(m) = &r.sample else {
            rows.push(row);
            continue;
        };
        if m.at != batch.at
            || m.us <= 0
            || m.cpu.is_some_and(|[n, d]| d == 0 || n > d)
            || m.io.as_ref().is_some_and(|d| !token(&d.scope))
            || m.net
                .as_ref()
                .is_some_and(|n| !token(&n.scope) || !(1..=ROWS).contains(&usize::from(n.members)))
        {
            return None;
        }
        let mut out = Measure {
            generation: m.generation.clone(),
            ..Measure::default()
        };
        if let Some([bytes, inactive]) = m.memory {
            if bytes > EXACT {
                return None;
            }
            out.memory = Some(bytes.checked_sub(inactive)?);
        }
        if let Some(&(name, p, v)) = previous.get(m.generation.as_str())
            && *name == r.summary.name
        {
            let wall = m.at - p.at;
            let dt = m.us - p.us;
            if (1..=FRESH * 2).contains(&wall)
                && (US..=FRESH * 2 * US).contains(&dt)
                && (dt - wall * US).abs() <= 2 * US
            {
                let aged = |age: u32| (age + wall as u32).min(RETENTION);
                out.cpu = cpu(p, m);
                if let (Some(a), Some(b)) = (&p.io, &m.io)
                    && a.scope == b.scope
                    && let Some([read, write]) = pair(dt, a.bytes, b.bytes)
                {
                    out.read = Some(read);
                    out.write = Some(write);
                    out.io_age = Some(v.io_age.map_or(0, aged));
                }
                if let (Some(a), Some(b)) = (&p.net, &m.net)
                    && a.scope == b.scope
                    && here.contains_key(b.scope.as_str())
                    && before.get(b.scope.as_str()) == here.get(b.scope.as_str())
                    && let (Some(old), Some(new)) = (a.bytes, b.bytes)
                    && let Some([rx, tx]) = pair(dt, old, new)
                {
                    out.network = Some(rx + tx);
                    out.network_age = Some(v.network_age.map_or(0, aged));
                    reporters.insert(&b.scope, ((i + 1) as u8, b.members));
                }
                out.age = aged(v.age);
            }
        }
        if out.age == 0
            && let Some(group) = &m.net
        {
            interrupted.insert(&group.scope);
        }
        row.1 = Some(out);
        rows.push(row);
    }
    // Un membre dont l’horloge recule invalide aussi le débit du rapporteur.
    for (r, Row(_, m)) in batch.rows.iter().zip(&mut rows) {
        if let Some(m) = m
            && let Some(g) = &r.sample.as_ref()?.net
        {
            if interrupted.contains(&g.scope) {
                m.network = None;
                m.network_age = None;
            } else if let Some(&(owner, members)) = reporters.get(&g.scope) {
                m.owner = owner;
                m.members = members;
            }
        }
    }
    Some(Frame {
        version: batch.version,
        at: batch.at,
        revision: batch.revision.clone(),
        total: batch.total,
        running: batch.running,
        rows,
    })
}

pub fn enable() -> Option<std::sync::Arc<std::sync::RwLock<Vec<u8>>>> {
    let snapshot = std::sync::Arc::new(std::sync::RwLock::new(Vec::new()));
    let output = std::sync::Arc::clone(&snapshot);
    std::thread::Builder::new()
        .name("docker".into())
        .spawn(move || {
            let mut tracker = Tracker::default();
            let mut log = crate::diagnostic::Journal::default();
            loop {
                let started = std::time::Instant::now();
                let input = read();
                let frame = tracker.receive(crate::now(), input.as_deref());
                let bytes = frame
                    .as_ref()
                    .and_then(|f| serde_json::to_vec(f).ok())
                    .filter(|b| b.len() <= MAX_FRAME)
                    .unwrap_or_default();
                let valid = !bytes.is_empty();
                if let Ok(mut cache) = output.write() {
                    *cache = bytes;
                }
                log.docker(input.is_some(), frame.as_ref(), valid, started.elapsed());
                std::thread::sleep(std::time::Duration::from_secs(
                    crate::wire::SYSTEM_PERIOD as u64,
                ));
            }
        })
        .ok()?;
    Some(snapshot)
}

// Un répertoire temporaire privé du relais, jamais un chemin fourni par la requête.
fn read() -> Option<Vec<u8>> {
    use crate::physical::{Mounts, filesystem_stats};
    use std::path::Path;
    let dir = Path::new("/run/next-containers");
    let table = Mounts::read(Path::new("/"))?;
    if !matches!(table.exact_mode(dir.to_str()?, true), Some((_, _, "tmpfs")))
        || table.exact("/run/next-containers/stats.json").is_some()
        || filesystem_stats(dir).ok()?.f_flag & libc::ST_RDONLY == 0
    {
        return None;
    }
    read_file(dir, 1000)
}

pub(super) fn read_file(dir: &std::path::Path, uid: u32) -> Option<Vec<u8>> {
    use std::{fs, os::unix::fs::MetadataExt};
    let folder = fs::symlink_metadata(dir).ok()?;
    if !folder.is_dir() || !private(&folder, uid) {
        return None;
    }
    let path = dir.join("stats.json");
    let before = fs::symlink_metadata(&path).ok()?;
    published(&path, uid, folder.dev(), before)
}

fn private(f: &std::fs::Metadata, uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    (f.uid() == 0 || f.uid() == uid) && f.mode() & 0o027 == 0
}

pub(super) fn published(
    path: &std::path::Path,
    uid: u32,
    volume: u64,
    before: std::fs::Metadata,
) -> Option<Vec<u8>> {
    use std::{
        fs,
        io::Read,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let valid = |f: &fs::Metadata| {
        f.is_file()
            && f.dev() == volume
            && private(f, uid)
            && f.nlink() == 1
            && (1..=MAX_INPUT as u64).contains(&f.len())
    };
    if !valid(&before) {
        return None;
    }
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .ok()?;
    let opened = f.metadata().ok()?;
    if !valid(&opened) {
        return None;
    }
    if opened.ino() != before.ino() {
        // Renommage atomique pendant l'ouverture. Une seule confirmation
        // du nouveau nom et de son inode, sans jamais rouvrir le fichier.
        let current = fs::symlink_metadata(path).ok()?;
        if !valid(&current) || current.ino() != opened.ino() {
            return None;
        }
    }
    let mut bytes = Vec::with_capacity(opened.len() as usize);
    f.take(MAX_INPUT as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == opened.len()).then_some(bytes)
}
