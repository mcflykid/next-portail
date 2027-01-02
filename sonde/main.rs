//! Next Sonde. Le serveur lit une copie expurgée, jamais les périphériques.
mod containers;
mod diagnostic;
mod disks;
#[path = "../src/smart_wire.rs"]
mod smart_wire;
use smart_wire as wire;
mod host;
mod pairing;
#[path = "../src/monitoring/physical.rs"]
mod physical;
#[path = "../src/context/probe_key.rs"]
mod probe_key;
mod storage;
mod system;
use hmac::Mac;
use std::{
    env,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    process::ExitCode,
    sync::{Arc, RwLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use wire::{Feed, Key, PERIOD, PORT, Snapshot};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

struct Authenticated<'a> {
    feed: Feed,
    nonce: &'a [u8; 32],
}

fn authenticate<'a>(key: &Key, feed: Feed, challenge: &'a [u8; 64]) -> Option<Authenticated<'a>> {
    let nonce = challenge[..32].try_into().ok()?;
    let accepts = |f| {
        key.proof(f, nonce, None)
            .verify_slice(&challenge[32..])
            .is_ok()
    };
    let feed = if accepts(feed) {
        feed
    } else if feed == Feed::Host && accepts(Feed::HostV1) {
        Feed::HostV1
    } else {
        return None;
    };
    Some(Authenticated { feed, nonce })
}

fn packet(key: &Key, request: &Authenticated<'_>, body: &[u8]) -> Option<Vec<u8>> {
    let Authenticated { feed, nonce } = *request;
    // Projeter uniquement sur demande historique authentifiée, à partir de la
    // même génération de cache, sans refaire de lecture matérielle.
    let legacy;
    let body = if feed == Feed::HostV1 {
        if body.len() > wire::MAX_FRAME {
            return None;
        }
        let mut sample = serde_json::from_slice::<Snapshot>(body).ok()?;
        if sample.version != 2 {
            return None;
        }
        sample.project_v1();
        legacy = serde_json::to_vec(&sample).ok()?;
        &legacy[..]
    } else {
        body
    };
    if body.is_empty() || body.len() > feed.max() {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() + 36);
    match feed {
        Feed::Host | Feed::HostV1 => out.extend((body.len() as u16).to_be_bytes()),
        Feed::Containers => out.extend((body.len() as u32).to_be_bytes()),
    }
    out.extend(key.proof(feed, nonce, Some(body)).finalize().into_bytes());
    out.extend(body);
    Some(out)
}

fn serve(
    stream: TcpStream,
    key: &Key,
    cache: &RwLock<Vec<u8>>,
    docker: Option<&RwLock<Vec<u8>>>,
    log: &mut diagnostic::Journal,
) {
    let start = Instant::now();
    let until = start + Duration::from_millis(500);
    let mut request = [0; 64];
    let local = stream.peer_addr().is_ok_and(|addr| addr.ip().is_loopback());
    let mut input = wire::Reader(stream, until);
    let Some(verified) = input.read_exact(&mut request).ok().and_then(|_| {
        authenticate(key, Feed::Host, &request)
            .or_else(|| authenticate(key, Feed::Containers, &request))
    }) else {
        log.rejected(start.elapsed());
        return;
    };
    let selected = match verified.feed {
        Feed::Host | Feed::HostV1 => Some(cache),
        Feed::Containers => docker,
    };
    let bytes = selected.and_then(|c| packet(key, &verified, &c.read().ok()?));
    let result = bytes.map(|bytes| {
        until
            .checked_duration_since(Instant::now())
            .is_some_and(|remaining| {
                input.0.set_write_timeout(Some(remaining)).is_ok()
                    && input.0.write_all(&bytes).is_ok()
            })
    });
    // Le contrôle de santé sur localhost ne confirme pas une reprise du Portail.
    if !local {
        log.response(&verified, result, start.elapsed());
    }
}

fn next_client<T>(incoming: &mut impl Iterator<Item = io::Result<T>>) -> Option<T> {
    // Une erreur de la connexion entrante ne ferme pas la socket d’écoute.
    // Les erreurs locales (droits, descripteurs épuisés…) restent fatales.
    use io::ErrorKind::*;
    for result in incoming {
        let err = match result {
            Ok(client) => return Some(client),
            Err(err) if err.kind() == Interrupted => continue,
            Err(err) => err,
        };
        let retry = matches!(
            err.kind(),
            ConnectionAborted
                | ConnectionReset
                | WouldBlock
                | TimedOut
                | NetworkDown
                | HostUnreachable
                | NetworkUnreachable
        );
        // Autres erreurs réseau que Linux peut remonter par accept(2).
        #[cfg(target_os = "linux")]
        let retry = retry
            || matches!(
                err.raw_os_error(),
                Some(
                    libc::EPROTO
                        | libc::ENOPROTOOPT
                        | libc::EHOSTDOWN
                        | libc::ENONET
                        | libc::EOPNOTSUPP
                )
            );
        if !retry {
            return None;
        }
        thread::sleep(Duration::from_millis(50));
    }
    None
}

struct SmartSample {
    frame: Snapshot,
    sequences: Vec<Option<u64>>,
}

impl SmartSample {
    fn current(&self, root: &std::path::Path, at: i64) -> Option<Snapshot> {
        if self.frame.checked > at || self.frame.disks.len() != self.sequences.len() {
            return None;
        }
        let mut sample = self.frame.clone();
        for (disk, before) in sample.disks.iter_mut().zip(&self.sequences) {
            if matches!(
                disk.state,
                wire::Health::Passed | wire::Health::Failed | wire::Health::Standby
            ) && (before.is_none()
                || disk.block.and_then(|id| disks::generation(root, id)) != *before)
            {
                // Le nom de nœud comme le numéro bloc peuvent avoir été réattribués.
                // L'identité de démarrage Linux ne quitte jamais la Sonde.
                disk.state = wire::Health::Unknown;
                disk.block = None;
                disk.power = None;
                disk.bytes = None;
                disk.celsius = None;
            }
        }
        Some(sample)
    }
}

#[derive(Default)]
struct Readings {
    host: Option<wire::Host>,
    storage: Option<wire::storage::Storage>,
    latest: Option<Arc<SmartSample>>,
    before_md: Option<Arc<SmartSample>>,
    round: u64,
    proof: Option<(u64, i64, Snapshot)>,
}
impl Readings {
    fn storage(&self, at: i64) -> Option<&wire::storage::Storage> {
        self.storage.as_ref().filter(|s| {
            s.at > 0 && s.at <= at && at - s.at < wire::storage::PERIOD * 3 && s.valid(at)
        })
    }
    fn to_verify(&self, at: i64) -> (u64, Option<Arc<SmartSample>>) {
        // Avec md, le relevé matériel doit précéder la lecture des membres.
        let prior = if self.storage(at).is_some_and(|s| s.array.is_some()) {
            &self.before_md
        } else {
            &self.latest
        };
        (self.round, prior.clone())
    }
    fn select(
        &self,
        at: i64,
    ) -> (
        Option<wire::Host>,
        Option<wire::storage::Storage>,
        Option<Snapshot>,
    ) {
        let storage = self.storage(at);
        let smart = self
            .proof
            .as_ref()
            .filter(|(round, start, data)| {
                // Jamais de rattachement à une nouvelle lecture md avant le
                // contrôle de diskseq. L'attente ne bloque pas le lot système.
                (storage.is_none_or(|s| s.array.is_none()) || *round == self.round)
                    && *start > 0
                    && *start <= at
                    && at - *start < wire::storage::PERIOD * 3
                    && wire::fresh(data.checked, at)
            })
            .map(|(_, _, d)| d.clone());
        (
            self.host.as_ref().filter(|v| v.current(at)).cloned(),
            storage.cloned(),
            smart,
        )
    }
}

fn acquisition_flag(value: Result<String, env::VarError>) -> Option<bool> {
    match value.as_deref() {
        Ok("0") | Err(env::VarError::NotPresent) => Some(false),
        Ok("1") => Some(true),
        _ => None,
    }
}

fn required_key(value: Option<Key>, configured: bool) -> Result<Key, diagnostic::Stop> {
    value.ok_or(if configured {
        diagnostic::Stop::KeyInvalid
    } else {
        diagnostic::Stop::KeyMissing
    })
}

fn run() -> Result<(), diagnostic::Stop> {
    use diagnostic::Stop;
    let start = Instant::now();
    if !cfg!(target_os = "linux") || env::args_os().len() != 1 {
        return Err(Stop::Invalid);
    }
    let count =
        wire::count(&env::var("PORTAL_SMART_COUNT").unwrap_or_default()).ok_or(Stop::Devices)?;
    let list = disks::devices(&env::var("PORTAL_SMART_DEVICES").unwrap_or_default(), count)
        .ok_or(Stop::Devices)?;
    let md = acquisition_flag(env::var("PORTAL_MD")).ok_or(Stop::Flag)?;
    let collect_containers = acquisition_flag(env::var("PORTAL_PROBE_DOCKER")).ok_or(Stop::Flag)?;
    let auto = acquisition_flag(env::var("PORTAL_PROBE_AUTOKEY")).ok_or(Stop::Flag)?;
    let configured = auto
        || env::var_os("PORTAL_PROBE_KEY").is_some()
        || env::var_os("PORTAL_PROBE_KEY_FILE").is_some();
    let key = required_key(pairing::key(true), configured)?;
    let listener =
        TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, PORT)).map_err(|_| Stop::Bind)?;
    let cache = Arc::new(RwLock::new(Vec::new()));
    let slow = Arc::new(RwLock::new(Readings::default()));
    let (wake, changes) = std::sync::mpsc::sync_channel(1);
    if !list.is_empty() {
        let measures = Arc::clone(&slow);
        let ready = wake.clone();
        thread::Builder::new()
            .name("smart".into())
            .spawn(move || {
                loop {
                    let checked = now();
                    let (disks, sequences) = list.iter().map(disks::collect).unzip();
                    let data = Snapshot {
                        version: 1,
                        checked,
                        disks,
                        system: None,
                        storage: None,
                        host: None,
                    };
                    if let Ok(mut last) = measures.write() {
                        last.latest = (data.valid(count, now()) && wire::fresh(checked, now()))
                            .then(|| {
                                Arc::new(SmartSample {
                                    frame: data,
                                    sequences,
                                })
                            });
                    }
                    let _ = ready.try_send(());
                    thread::sleep(Duration::from_secs(PERIOD as u64));
                }
            })
            .map_err(|_| Stop::Worker)?;
        // Un seul vérificateur si SMART est déclaré. Le noyau peut bloquer
        // une lecture sysfs : ne jamais garder de verrou pendant cette lecture.
        let checks = Arc::clone(&slow);
        thread::Builder::new()
            .name("identity".into())
            .spawn(move || {
                let period = Duration::from_secs(wire::storage::PERIOD as u64);
                loop {
                    let at = now();
                    let (round, source) = match checks.read() {
                        Ok(v) => v.to_verify(at),
                        Err(_) => return,
                    };
                    let proof = source
                        .filter(|s| wire::fresh(s.frame.checked, at))
                        .and_then(|s| s.current(std::path::Path::new("/"), at));
                    if let Ok(mut state) = checks.write() {
                        state.proof = proof.map(|sample| (round, at, sample));
                    }
                    if let Err(std::sync::mpsc::RecvTimeoutError::Disconnected) =
                        changes.recv_timeout(period)
                    {
                        return;
                    }
                }
            })
            .map_err(|_| Stop::Worker)?;
    }
    let sensors = Arc::clone(&slow);
    thread::Builder::new()
        .name("host".into())
        .spawn(move || {
            let root = std::path::Path::new("/");
            let blocks = md.then(|| root.join("sys/block"));
            let mut host = None;
            loop {
                let start = Instant::now();
                let at = now();
                if host
                    .as_ref()
                    .is_none_or(|h: &wire::Host| h.at > at || at - h.at >= wire::HOST_PERIOD)
                {
                    host = Some(host::collect(root, at));
                }
                let observations = sensors.read().ok().and_then(|v| v.latest.clone());
                let storage = storage::collect(root, blocks.as_deref(), host.as_ref(), at);
                if let Ok(mut frame) = sensors.write() {
                    frame.host = host.clone();
                    frame.storage = Some(storage);
                    frame.round = frame.round.wrapping_add(1);
                    frame.before_md = observations;
                }
                if count > 0 {
                    let _ = wake.try_send(());
                }
                let wait = Duration::from_secs(wire::storage::PERIOD as u64)
                    .saturating_sub(start.elapsed());
                thread::sleep(wait.max(Duration::from_millis(100)));
            }
        })
        .map_err(|_| Stop::Worker)?;
    // Les lectures lentes (capteurs, SMART) ne bloquent pas les compteurs du noyau.
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Stop::Clock)?
        .as_nanos();
    let output = Arc::clone(&cache);
    thread::Builder::new()
        .name("system".into())
        .spawn(move || {
            let mut log = diagnostic::Journal::default();
            loop {
                let begin = Instant::now();
                let at = now();
                let sample = system::collect(std::path::Path::new("/"), at, started);
                let (host, storage, smart) =
                    slow.read().ok().map(|v| v.select(at)).unwrap_or_default();
                let verified = smart.is_some();
                let mut data = smart.unwrap_or_else(|| Snapshot {
                    version: 2,
                    checked: at,
                    disks: (1..=count)
                        .map(|i| wire::Disk {
                            slot: i as u8,
                            block: None,
                            state: wire::Health::Unavailable,
                            celsius: None,
                            bytes: None,
                            power: None,
                        })
                        .collect(),
                    host: None,
                    system: None,
                    storage: None,
                });
                data.version = 2;
                data.system = Some(sample);
                data.host = host;
                data.storage = storage;
                let bytes = if data.valid(count, at) {
                    serde_json::to_vec(&data).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let valid = !bytes.is_empty() && bytes.len() <= wire::MAX_FRAME;
                if let Ok(mut cache) = output.write() {
                    *cache = bytes;
                }
                log.snapshot(&data, md, verified, valid, begin.elapsed());
                let wait =
                    Duration::from_secs(wire::SYSTEM_PERIOD as u64).saturating_sub(begin.elapsed());
                thread::sleep(wait.max(Duration::from_millis(100)));
            }
        })
        .map_err(|_| Stop::Worker)?;
    let docker = if collect_containers {
        Some(containers::enable().ok_or(Stop::Worker)?)
    } else {
        None
    };
    diagnostic::started(md, count, collect_containers, start.elapsed());
    let mut incoming = listener.incoming();
    let mut log = diagnostic::Journal::default();
    while let Some(stream) = next_client(&mut incoming) {
        serve(stream, &key, &cache, docker.as_deref(), &mut log);
    }
    Err(Stop::Listener)
}

fn main() -> ExitCode {
    // Une vérification locale ne démarre aucun collecteur et ne crée jamais de clé.
    if env::args_os().len() == 2 && env::args_os().nth(1).is_some_and(|v| v == "--health") {
        return if env::var("PORTAL_SMART_COUNT")
            .ok()
            .and_then(|v| wire::count(&v))
            .and_then(pairing::health)
            .is_some()
        {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let start = Instant::now();
    if let Err(cause) = run() {
        diagnostic::stop(cause, start.elapsed());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests;
