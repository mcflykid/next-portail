//! Chaque invocation a son propre environnement vide et son propre serveur
//! de boucle locale. Le même appdata survit aux changements d’autorisation.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU16, Ordering},
    },
    thread,
    time::Duration,
};
use tempfile::TempDir;

struct Station {
    addr: String,
    stop: Arc<AtomicBool>,
    response: Arc<AtomicU16>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Station {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let shutdown = stop.clone();
        let response = Arc::new(AtomicU16::new(200));
        let status = response.clone();
        let worker = thread::spawn(move || {
            while !shutdown.load(Ordering::Acquire) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut lines = BufReader::new(&stream).lines().map(|l| l.unwrap());
                let query = lines.next().unwrap();
                let allowed = lines
                    .take_while(|line| !line.is_empty())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .any(|line| line.eq_ignore_ascii_case("X-Plex-Token: fictif-1"));
                let code = if allowed {
                    status.load(Ordering::Acquire)
                } else {
                    503
                };
                if code == 200 && query.starts_with("GET /status/sessions ") {
                    let body = r#"<MediaContainer size="1"><Video type="movie" title="Film-Jonquille" duration="100000" viewOffset="2000"><Player state="playing"/></Video></MediaContainer>"#;
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                } else {
                    write!(
                        stream,
                        "HTTP/1.1 {code} Refus\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                }
            }
        });
        Self {
            addr,
            stop,
            response,
            worker: Some(worker),
        }
    }
}

impl Drop for Station {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn clean(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    for marker in [
        "fictif-",
        "127.0.0.1:",
        "_origins",
        "origin-seed",
        "/run/secrets",
    ] {
        assert!(!text.contains(marker), "référence privée");
    }
}
fn inspect(path: &Path) {
    for entry in path.read_dir().unwrap() {
        let file = entry.unwrap().path();
        if file.is_dir() {
            inspect(&file);
        } else if file.extension().is_some_and(|v| v == "json") {
            clean(&fs::read(file).unwrap());
        }
    }
}

fn sample(temp: &TempDir, addr: &str, key: &str, success: bool) -> Value {
    let root = temp.path();
    let result = Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .env("PORTAL_APPDATA", root.join("data"))
        .env("PORTAL_MODULES", "plex")
        .env("NEXT_LINK_PLEX", "https://example.invalid/lectures/")
        .env("NEXT_PLEX_URL", addr)
        .env("PLEX_API", key)
        .args(["--network", "site"])
        .arg(root.join("out"))
        .arg("--once")
        .output()
        .unwrap();
    clean(&result.stdout);
    clean(&result.stderr);
    assert_eq!(result.status.success(), success);
    let public = root.join("out/current");
    inspect(&public);
    serde_json::from_slice(&fs::read(public.join("cadrans.json")).unwrap()).unwrap()
}

fn established() -> (TempDir, Station, Value) {
    let temp = tempfile::tempdir().unwrap();
    let station = Station::new();
    let index = sample(&temp, &station.addr, "fictif-1", true);
    assert_eq!(index["status"]["plex"]["state"], "fresh");
    assert!(
        fs::read_to_string(temp.path().join("out/current/details-plex.json"))
            .unwrap()
            .contains("Film-Jonquille")
    );
    (temp, station, index)
}

fn revoked(temp: &TempDir, index: &Value) {
    assert!(index["plex"].is_null());
    assert!(index["stale"]["plex"].is_null());
    assert!(index["versions"]["plex"].is_null());
    assert!(index["status"]["plex"]["lastSuccess"].is_null());
    assert!(!temp.path().join("out/current/details-plex.json").exists());
}

#[test]
fn same_access_during_outage_preserves_the_sheet_and_last_success() {
    let (temp, station, first) = established();
    station.response.store(503, Ordering::Release);
    let next = sample(&temp, &station.addr, "fictif-1", false);
    assert_eq!(next["status"]["plex"]["state"], "stale");
    assert_eq!(
        next["status"]["plex"]["lastSuccess"],
        first["observed"]["plex"]
    );
    assert_eq!(next["versions"]["plex"], first["versions"]["plex"]);
    assert!(temp.path().join("out/current/details-plex.json").is_file());
}

#[test]
fn new_credential_cannot_recover_the_previous_sheet_or_date() {
    let (temp, station, _) = established();
    let next = sample(&temp, &station.addr, "fictif-2", false);
    revoked(&temp, &next);
    let retry = sample(&temp, &station.addr, "fictif-2", false);
    revoked(&temp, &retry);
    assert!(retry["status"]["plex"]["attempt"].is_number());
}

#[test]
fn new_host_cannot_recover_the_previous_sheet_even_with_broken_yaml() {
    let (temp, _station, _) = established();
    let file = temp.path().join("data/config.yaml");
    fs::write(&file, b"version:").unwrap();
    let other = Station::new();
    other.response.store(503, Ordering::Release);
    let next = sample(&temp, &other.addr, "fictif-1", false);
    assert_eq!(fs::read(&file).unwrap(), b"version:");
    revoked(&temp, &next);
}

#[test]
fn removing_access_retires_the_public_sheet_and_its_status() {
    let (temp, station, _) = established();
    let next = sample(&temp, &station.addr, "", true);
    assert_eq!(next["status"]["plex"]["state"], "unconfigured");
    revoked(&temp, &next);
}

fn permission_denied(code: u16) {
    let (temp, station, first) = established();
    // Le même jeton et le même serveur ont explicitement refusé la lecture.
    // La date réelle reste utile au diagnostic mais le contenu est retiré.
    for expected in [code, 503] {
        station.response.store(expected, Ordering::Release);
        let next = sample(&temp, &station.addr, "fictif-1", false);
        assert!(next["plex"].is_null(), "après un refus {code}");
        assert!(next["playback"].is_null());
        for section in ["observed", "stale", "versions", "catalogScopes"] {
            assert!(next[section]["plex"].is_null(), "{section}");
        }
        let status = &next["status"]["plex"];
        assert_eq!(status["state"], "unavailable");
        assert_eq!(status["lastSuccess"], first["observed"]["plex"]);
        assert!(status["attempt"].is_number());
        assert!(!temp.path().join("out/current/details-plex.json").exists());
    }
    station.response.store(200, Ordering::Release);
    let next = sample(&temp, &station.addr, "fictif-1", true);
    assert_eq!(next["status"]["plex"]["state"], "fresh");
    assert_eq!(next["versions"]["plex"], first["versions"]["plex"]);
}

#[test]
fn refused_credential_revokes_the_sheet_before_offline_restart() {
    permission_denied(401);
}

#[test]
fn forbidden_library_revokes_the_sheet_before_offline_restart() {
    permission_denied(403);
}
