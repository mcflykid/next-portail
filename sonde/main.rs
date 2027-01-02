//! Next Sonde. Le serveur lit une copie expurgée, jamais les périphériques.
mod disks;
#[path = "../src/smart_wire.rs"]
mod smart_wire;
use smart_wire as wire;
mod host;
#[path = "../src/monitoring/physical.rs"]
mod physical;
mod storage;
mod system;
use hmac::Mac;
use std::{
    env,
    io::{self, Write},
    net::{TcpListener, TcpStream},
    process::ExitCode,
    sync::{Arc, RwLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use wire::{Key, MAX_FRAME, PERIOD, PORT, Snapshot};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

fn answer(key: &Key, challenge: &[u8; 64], body: &[u8]) -> Option<Vec<u8>> {
    let nonce = challenge[..32].try_into().ok()?;
    key.proof(nonce, None).verify_slice(&challenge[32..]).ok()?;
    if body.is_empty() || body.len() > MAX_FRAME {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() + 34);
    out.extend((body.len() as u16).to_be_bytes());
    out.extend(key.proof(nonce, Some(body)).finalize().into_bytes());
    out.extend(body);
    Some(out)
}

fn serve(mut stream: TcpStream, key: &Key, cache: &RwLock<Vec<u8>>) -> Option<()> {
    let until = Instant::now() + Duration::from_millis(500);
    let mut request = [0; 64];
    wire::receive(&stream, &mut request, until)?;
    let bytes = answer(key, &request, &cache.read().ok()?)?;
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

fn run() -> Option<()> {
    if !cfg!(target_os = "linux") || env::args_os().len() != 1 {
        return None;
    }
    let key = Key::parse(&env::var("PORTAL_PROBE_KEY").ok()?)?;
    let count = wire::count(&env::var("PORTAL_SMART_COUNT").ok()?)?;
    let list = disks::devices(&env::var("PORTAL_SMART_DEVICES").unwrap_or_default(), count)?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, PORT)).ok()?;
    let cache = Arc::new(RwLock::new(Vec::new()));
    let smart = Arc::new(RwLock::new(None));
    let measures = Arc::clone(&smart);
    if !list.is_empty() {
        thread::Builder::new()
            .name("smart".into())
            .spawn(move || {
                loop {
                    let checked = now();
                    let data = Snapshot {
                        version: 1,
                        checked,
                        disks: list.iter().map(disks::collect).collect(),
                        system: None,
                        storage: None,
                        host: None,
                    };
                    if let Ok(mut last) = measures.write() {
                        *last = (data.valid(count, now()) && wire::fresh(checked, now()))
                            .then_some(data);
                    }
                    thread::sleep(Duration::from_secs(PERIOD as u64));
                }
            })
            .ok()?;
    }
    let slow = Arc::new(RwLock::new(None));
    let sensors = Arc::clone(&slow);
    let md = env::var("PORTAL_MD").as_deref() == Ok("1");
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
                let storage = storage::collect(root, blocks.as_deref(), host.as_ref(), at);
                if let Ok(mut frame) = sensors.write() {
                    *frame = Some((host.clone(), storage));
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
                let mut data = smart
                    .read()
                    .ok()
                    .and_then(|v| v.clone())
                    .filter(|s| s.checked <= at)
                    .unwrap_or_else(|| Snapshot {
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
                if let Some((host, storage)) = slow.read().ok().and_then(|v| v.clone()) {
                    data.host = host.filter(|h| h.current(at));
                    data.storage = (storage.valid(at)
                        && at - storage.at < wire::storage::PERIOD * 3)
                        .then_some(storage);
                }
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
    let mut incoming = listener.incoming();
    while let Some(stream) = next_client(&mut incoming) {
        let _ = serve(stream, &key, &cache);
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
