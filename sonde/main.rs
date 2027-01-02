//! Next Sonde. Le serveur lit une copie expurgée, jamais les périphériques.
mod containers;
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

fn answer(key: &Key, feed: Feed, challenge: &[u8; 64], body: &[u8]) -> Option<Vec<u8>> {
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
) -> Option<()> {
    let until = Instant::now() + Duration::from_millis(500);
    let mut request = [0; 64];
    let mut input = wire::Reader(stream, until);
    input.read_exact(&mut request).ok()?;
    let mut stream = input.0;
    let bytes = answer(key, Feed::Host, &request, &cache.read().ok()?)
        .or_else(|| answer(key, Feed::Containers, &request, &docker?.read().ok()?))?;
    stream
        .set_write_timeout(Some(until.checked_duration_since(Instant::now())?))
        .ok()?;
    stream.write_all(&bytes).ok()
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
            if matches!(disk.state, wire::Health::Passed | wire::Health::Failed)
                && (before.is_none()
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

fn run() -> Option<()> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let count = wire::count(&env::var("PORTAL_SMART_COUNT").ok()?)?;
    let mut args = env::args_os().skip(1);
    if let Some(flag) = args.next() {
        return (flag == "--health" && args.next().is_none()).then(|| pairing::health(count))?;
    }
    let list = disks::devices(&env::var("PORTAL_SMART_DEVICES").unwrap_or_default(), count)?;
    let md = acquisition_flag(env::var("PORTAL_MD"))?;
    let collect_containers = acquisition_flag(env::var("PORTAL_PROBE_DOCKER"))?;
    let key = pairing::key(true)?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, PORT)).ok()?;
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
            .ok()?;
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
            .ok()?;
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
        .ok()?;
    // Les lectures lentes (capteurs, SMART) ne bloquent pas les compteurs du noyau.
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let output = Arc::clone(&cache);
    thread::Builder::new()
        .name("system".into())
        .spawn(move || {
            loop {
                let begin = Instant::now();
                let at = now();
                let sample = system::collect(std::path::Path::new("/"), at, started);
                let (host, storage, smart) =
                    slow.read().ok().map(|v| v.select(at)).unwrap_or_default();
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
                if let Ok(mut cache) = output.write() {
                    *cache = bytes;
                }
                let wait =
                    Duration::from_secs(wire::SYSTEM_PERIOD as u64).saturating_sub(begin.elapsed());
                thread::sleep(wait.max(Duration::from_millis(100)));
            }
        })
        .ok()?;
    let docker = if collect_containers {
        Some(containers::enable()?)
    } else {
        None
    };
    let mut incoming = listener.incoming();
    while let Some(stream) = next_client(&mut incoming) {
        let _ = serve(stream, &key, &cache, docker.as_deref());
    }
    None
}

fn main() -> ExitCode {
    if run().is_none() {
        eprintln!("Next Sonde indisponible. Vérifier la configuration et le réseau interne.");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests;
