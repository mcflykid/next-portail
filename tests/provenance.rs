//! Chaque invocation a son propre environnement vide et son propre serveur
//! de boucle locale. Le même appdata survit aux changements d’autorisation.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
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

const SESSION: &str = r#"<MediaContainer size="1"><Video type="movie" title="Film-Jonquille" duration="100000" viewOffset="2000"><Player state="playing"/></Video></MediaContainer>"#;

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
                // macOS peut transmettre le mode non bloquant à la connexion.
                // Seule l'attente de nouveaux clients doit être non bloquante.
                stream.set_nonblocking(false).unwrap();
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
                    let body = SESSION;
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
        if let Err(failure) = self.worker.take().unwrap().join()
            && !thread::panicking()
        {
            std::panic::resume_unwind(failure);
        }
    }
}

#[test]
fn station_waits_for_a_split_http_request_on_a_nonblocking_listener() {
    let station = Station::new();
    let mut stream =
        std::net::TcpStream::connect(station.addr.strip_prefix("http://").unwrap()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    write!(stream, "GET /status/sessions HTTP/1.1\r\n").unwrap();
    thread::sleep(Duration::from_millis(80));
    write!(stream, "X-Plex-Token: fictif-1\r\n\r\n").unwrap();
    // La station ferme la connexion après le corps. Partir dès la ligne
    // de statut peut interrompre son écriture si la réponse est fragmentée.
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert_eq!(headers.lines().next(), Some("HTTP/1.1 200 OK"));
    let length = format!("Content-Length: {}", SESSION.len());
    assert!(headers.lines().any(|line| line == length));
    assert_eq!(body, SESSION);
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
    let sheet = fs::read(temp.path().join("out/current/details-plex.json")).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&sheet).unwrap(),
        serde_json::json!([{"title":"Session Plex"}])
    );
    assert_eq!(
        index["plex"],
        serde_json::json!([{"playing":true,"paused":false,"buffering":false}])
    );
    assert!(index.get("playback").is_none());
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

mod posters {
    use super::*;
    use next_portal::{Context, engine::Engine, settings::EXAMPLE};
    use serde_json::json;

    const NOW: i64 = 1_798_500_000;

    fn setup() -> TempDir {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        fs::create_dir(&data).unwrap();
        let config = EXAMPLE.replace(
            "raccourcis: []",
            r#"  - {id: seerr, categorie: accueil, lien: "https://seerr.example.invalid/"}
  - {id: releases, categorie: accueil}
  - {id: radarr, categorie: accueil, lien: "https://radarr.example.invalid/"}
  - {id: sonarr, categorie: accueil, lien: "https://sonarr.example.invalid/"}
raccourcis: []"#,
        );
        fs::write(data.join("config.yaml"), config).unwrap();
        temp
    }

    fn reply(service: &str, path: &str) -> next_portal::Result<Vec<u8>> {
        let day = next_portal::date(NOW)?.to_string();
        let body = match (service, path) {
            ("seerr", p) if p.starts_with("/api/v1/request?") => json!({
                "pageInfo":{"pages":1,"results":3},
                "results":[
                    {"id":1,"status":1,"media":{"mediaType":"movie","tmdbId":1,"externalServiceId":7}},
                    {"id":2,"status":1,"media":{"mediaType":"tv","tmdbId":2,"externalServiceId":7}},
                    {"id":3,"status":1,"media":{"mediaType":"movie","tmdbId":3,"externalServiceId":9}}
                ]
            }),
            ("seerr", "/api/v1/movie/1") => json!({"title":"Demande Iris"}),
            ("seerr", "/api/v1/tv/2") => json!({"name":"Demande Lilas"}),
            ("seerr", "/api/v1/movie/3") => json!({"title":"Demande Rose"}),
            ("radarr", p) if p.starts_with("/api/v3/calendar?") => {
                json!([{"id":7,"title":"Sortie Iris","digitalRelease":day}])
            }
            ("sonarr", p) if p.starts_with("/api/v3/calendar?") => {
                json!([{"seriesId":7,"series":{"title":"Sortie Lilas"},"airDate":day}])
            }
            ("radarr", "/api/v3/MediaCover/7/poster-250.jpg") => {
                return Ok(include_bytes!("../src/demo-art/501.jpg").to_vec());
            }
            ("sonarr", "/api/v3/MediaCover/7/poster-250.jpg") => {
                return Ok(include_bytes!("../src/demo-art/601.jpg").to_vec());
            }
            ("radarr", "/api/v3/MediaCover/9/poster-250.jpg") => {
                return Ok(include_bytes!("../src/demo-art/502.jpg").to_vec());
            }
            _ => return Err("unavailable"),
        };
        Ok(body.to_string().into_bytes())
    }

    struct Public {
        index: Value,
        requests: Value,
        releases: Value,
    }

    fn publish(temp: &TempDir, ctx: Context) -> Public {
        let out = temp.path().join("out");
        let mut engine = Engine::managed(ctx, &out, &temp.path().join("data")).unwrap();
        engine.install(Path::new("site")).unwrap();
        engine.once(Path::new("site/modules")).unwrap();
        let site = out.join("current");
        let read = |name: &str| {
            serde_json::from_slice::<Value>(&fs::read(site.join(name)).unwrap()).unwrap()
        };
        let index = read("cadrans.json");
        assert_eq!(index["requests"]["count"], 3);
        assert!(index["versions"]["requests"].is_string());
        assert!(index["catalogScopes"]["requests"].is_string());
        let requests = read("details-requests.json");
        assert_eq!(requests.as_array().unwrap().len(), 3);
        let releases = if site.join("details-releases.json").try_exists().unwrap() {
            let rows = read("details-releases.json");
            assert_eq!(index["releases"]["count"], rows.as_array().unwrap().len());
            rows
        } else {
            assert!(index["versions"]["releases"].is_null());
            Value::Null
        };
        Public {
            index,
            requests,
            releases,
        }
    }

    fn initial(temp: &TempDir, ctx: &Context) -> Public {
        let first = publish(temp, ctx.clone());
        let rows = &first.requests;
        for (i, title) in ["Demande Iris", "Demande Lilas", "Demande Rose"]
            .iter()
            .enumerate()
        {
            assert_eq!(rows[i]["title"], *title);
            assert_eq!(rows[i]["series"], i == 1);
            assert!(rows[i]["cover"].is_string());
        }
        assert!(rows[0]["cover"] != rows[1]["cover"]);
        assert!(rows[2]["cover"] != rows[0]["cover"] && rows[2]["cover"] != rows[1]["cover"]);
        let calendar = first.releases.as_array().unwrap();
        assert_eq!(calendar.len(), 2);
        for (i, title) in ["Sortie Iris", "Sortie Lilas"].iter().enumerate() {
            let entry = calendar.iter().find(|row| row[2] == *title).unwrap();
            assert!(entry[3] == rows[i]["cover"]);
        }
        for key in ["radarr:7", "sonarr:7", "radarr:9"] {
            assert!(ctx.cache_get(&format!("media_poster:{key}")).is_some());
        }
        first
    }

    fn calendar_denied(provider: &'static str, seerr_offline: bool) {
        let temp = setup();
        let denied = Arc::new(AtomicBool::new(false));
        let failing = denied.clone();
        let ctx = Context::mock(NOW, move |service, path| {
            if failing.load(Ordering::Acquire) {
                // Le transport traduit 401 et 403 en « auth », 503 en « http ».
                if service == provider && path.starts_with("/api/v3/calendar?") {
                    return Err("auth");
                }
                if service == "seerr" && seerr_offline {
                    return Err("http");
                }
            }
            reply(service, path)
        });
        let first = initial(&temp, &ctx);
        denied.store(true, Ordering::Release);
        let mut expected = first.requests.clone();
        for row in expected.as_array_mut().unwrap() {
            if row["series"] == (provider == "sonarr") {
                row["cover"] = Value::Null;
            }
        }
        let check = |next: Public| {
            // Autoriser un calendrier partiel comme son retrait intégral.
            let calendar = next.releases.to_string();
            let title = if provider == "radarr" {
                "Sortie Iris"
            } else {
                "Sortie Lilas"
            };
            assert!(!calendar.contains(title));
            for row in first.requests.as_array().unwrap() {
                if row["series"] == (provider == "sonarr") {
                    assert!(!calendar.contains(row["cover"].as_str().unwrap()));
                }
            }
            assert!(
                next.requests == expected,
                "affiches et textes Seerr après refus de {provider}"
            );
            for key in ["catalogScopes", "versions"] {
                assert_ne!(next.index[key]["requests"], first.index[key]["requests"]);
            }
        };
        // Réutiliser le cache chaud, puis repartir du seul état persistant.
        check(publish(&temp, ctx.clone()));
        assert!(
            ctx.cache_get(&format!("media_poster:{provider}:7"))
                .is_none()
        );
        check(publish(&temp, Context::mock(NOW + 1, |_, _| Err("http"))));
        let back = publish(&temp, Context::mock(NOW + 2, reply));
        assert!(back.requests == first.requests);
        assert!(back.releases == first.releases);
    }

    #[test]
    fn radarr_denial_revokes_only_movie_covers_even_when_seerr_is_down() {
        for offline in [true, false] {
            calendar_denied("radarr", offline);
        }
    }

    #[test]
    fn sonarr_denial_revokes_only_series_covers_even_when_seerr_is_down() {
        for offline in [true, false] {
            calendar_denied("sonarr", offline);
        }
    }

    #[test]
    fn a_calendar_timeout_cannot_hide_a_denial_or_lift_it_on_restart() {
        let temp = setup();
        let first = initial(&temp, &Context::mock(NOW, reply));
        let mut expected = first.requests.clone();
        expected[0]["cover"] = Value::Null;
        expected[2]["cover"] = Value::Null;
        for offset in 1..=2 {
            let next = publish(
                &temp,
                Context::mock(NOW + offset, move |service, path| {
                    if path.starts_with("/api/v3/calendar?") {
                        if service == "radarr" && offset == 1 {
                            return Err("auth");
                        }
                        return Err("timeout");
                    }
                    reply(service, path)
                }),
            );
            assert!(next.requests == expected, "reprise {offset}");
            assert!(next.releases.is_null());
        }
        let both = publish(
            &temp,
            Context::mock(NOW + 3, |service, path| {
                if path.starts_with("/api/v3/calendar?") {
                    return Err("auth");
                }
                reply(service, path)
            }),
        );
        expected[1]["cover"] = Value::Null;
        assert!(both.requests == expected);
        let one = publish(
            &temp,
            Context::mock(NOW + 4, |service, path| {
                if service == "sonarr" && path.starts_with("/api/v3/calendar?") {
                    return Err("auth");
                }
                reply(service, path)
            }),
        );
        expected[0]["cover"] = first.requests[0]["cover"].clone();
        expected[2]["cover"] = first.requests[2]["cover"].clone();
        assert!(
            one.requests == expected,
            "seul le cinéma est de nouveau autorisé"
        );
        assert!(publish(&temp, Context::mock(NOW + 5, reply)).requests == first.requests);
    }

    #[test]
    fn a_success_lifts_its_own_denial_while_the_other_provider_is_unreachable() {
        for absent in ["radarr", "sonarr"] {
            let temp = setup();
            let mut first = initial(&temp, &Context::mock(NOW, reply));
            let blocked = publish(
                &temp,
                Context::mock(NOW + 1, |service, path| {
                    if path.starts_with("/api/v3/calendar?") {
                        return Err("auth");
                    }
                    reply(service, path)
                }),
            );
            assert!(
                blocked
                    .requests
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|row| row["cover"].is_null())
            );
            let recovered = publish(
                &temp,
                Context::mock(NOW + 2, move |service, path| {
                    if service == absent && path.starts_with("/api/v3/calendar?") {
                        return Err("timeout");
                    }
                    reply(service, path)
                }),
            );
            for row in first.requests.as_array_mut().unwrap() {
                if row["series"] == (absent == "sonarr") {
                    row["cover"] = Value::Null;
                }
            }
            assert!(
                recovered.requests == first.requests,
                "indisponible {absent}"
            );
        }
    }

    #[test]
    fn an_empty_seerr_list_keeps_its_date_on_calendar_denial_during_an_outage() {
        let temp = setup();
        let site = temp.path().join("out");
        for offline in [false, true] {
            let ctx = Context::mock(NOW + i64::from(offline), move |service, path| {
                if service == "seerr" {
                    if offline {
                        return Err("http");
                    }
                    return Ok(br#"{"pageInfo":{"pages":0,"results":0},"results":[]}"#.to_vec());
                }
                if service == "sonarr" && offline && path.starts_with("/api/v3/calendar?") {
                    return Err("auth");
                }
                reply(service, path)
            });
            let mut engine = Engine::managed(ctx, &site, &temp.path().join("data")).unwrap();
            engine.install(Path::new("site")).unwrap();
            engine.once(Path::new("site/modules")).unwrap();
            let index: Value =
                serde_json::from_slice(&fs::read(site.join("current/cadrans.json")).unwrap())
                    .unwrap();
            assert_eq!(index["requests"]["count"], 0);
            assert_eq!(
                index[if offline { "stale" } else { "observed" }]["requests"],
                NOW
            );
            assert!(index["versions"]["requests"].is_null());
            assert!(!site.join("current/details-requests.json").exists());
        }
    }

    #[test]
    fn temporary_outage_preserves_both_sheets_and_scopes() {
        let temp = setup();
        let first = initial(&temp, &Context::mock(NOW, reply));
        let next = publish(&temp, Context::mock(NOW + 1, |_, _| Err("http")));
        assert!(next.requests == first.requests);
        assert!(next.releases == first.releases);
        for key in ["requests", "releases"] {
            assert_eq!(next.index["stale"][key], NOW);
            assert_eq!(
                next.index["catalogScopes"][key],
                first.index["catalogScopes"][key]
            );
        }
    }

    #[test]
    fn one_refused_poster_does_not_revoke_the_other_posters_or_calendar() {
        let temp = setup();
        let mut first = initial(&temp, &Context::mock(NOW, reply));
        let next = publish(
            &temp,
            Context::mock(NOW + 1, |service, path| {
                if service == "radarr" && path == "/api/v3/MediaCover/9/poster-250.jpg" {
                    return Err("auth");
                }
                reply(service, path)
            }),
        );
        first.requests[2]["cover"] = Value::Null;
        assert!(next.requests == first.requests);
        assert!(next.releases == first.releases);
    }
}
