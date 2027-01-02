//! Vérifier la sortie réellement remise à Docker, y compris les refus
//! précédant le démarrage du collecteur. N'utiliser qu'un faux serveur local.
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const CANARY: &str = "private-journal-fixture";

fn binary() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_next-portal"));
    command.env_clear();
    command
}

fn events(out: Output) -> Vec<Value> {
    for stream in [&out.stdout, &out.stderr] {
        let s = String::from_utf8_lossy(stream);
        for private in [CANARY, "127.0.0.1", "example.invalid"] {
            assert!(!s.contains(private), "donnée de test privée trouvée");
        }
    }
    let stream = String::from_utf8(out.stderr).unwrap();
    assert!(!stream.is_empty());
    stream
        .lines()
        .map(|line| {
            assert!(line.len() < 1024, "ligne de journal trop longue");
            let v: Value = serde_json::from_str(line).expect("un événement JSON par ligne");
            assert_eq!(v["service"], "portail");
            assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
            let expected = option_env!("PORTAL_BUILD_SHA")
                .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(v.get("build").is_some(), expected.is_some());
            assert_eq!(v["build"].as_str(), expected);
            let code = v["code"].as_str().unwrap();
            assert!((1..=48).contains(&code.len()));
            assert!(
                code.bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'_')
            );
            assert!(
                v["time"]
                    .as_str()
                    .unwrap()
                    .parse::<jiff::Timestamp>()
                    .is_ok()
            );
            assert!(matches!(
                v["level"].as_str(),
                Some("info" | "warn" | "error")
            ));
            for field in ["component", "operation", "result", "message", "hint"] {
                assert!(v[field].as_str().is_some_and(|s| !s.is_empty()));
            }
            assert!(v["duration_ms"].is_u64());
            assert!(v["correlation"].as_u64().unwrap() > 0);
            v
        })
        .collect()
}

#[test]
fn config_and_invocation_errors_are_structured_and_redacted_at_the_binary_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(CANARY);
    std::fs::write(&path, format!("version: 1\n{CANARY}: true\n...\n")).unwrap();
    let out = binary().arg("--check-config").arg(&path).output().unwrap();
    assert!(!out.status.success());
    let list = events(out);
    assert!(list.iter().any(|e| e["operation"] == "lecture"
        && e["component"] == "configuration"
        && e["code"] == "config.invalid"
        && e["level"] == "warn"
        && e["field"] == "document"
        && e["line"].as_u64() == Some(2)));
    assert_eq!(list.last().unwrap()["operation"], "arrêt");
    std::fs::write(&path, format!("version: 1\nvolumes: !!str {CANARY}\n...\n")).unwrap();
    let out = binary().arg("--check-config").arg(&path).output().unwrap();
    assert!(!out.status.success());
    assert!(
        events(out)
            .iter()
            .any(|e| e["field"] == "volumes" && e["line"] == 2 && e["code"] == "config.invalid")
    );
    std::fs::write(&path, format!("# {CANARY}\nversion: {CANARY}\n...\n")).unwrap();
    let out = binary().arg("--check-config").arg(&path).output().unwrap();
    assert!(!out.status.success());
    assert!(events(out).iter().any(|e| e["operation"] == "lecture"
        && e["component"] == "configuration"
        && e["level"] == "warn"
        && e["field"] == "version"
        && e["line"].as_u64() == Some(2)));
    let out = binary().arg(CANARY).output().unwrap();
    assert!(!out.status.success());
    let list = events(out);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["level"], "error");
    assert!(
        list[0]["result"]
            .as_str()
            .unwrap()
            .contains("--check-config")
    );
}

#[test]
fn incomplete_galleries_do_not_announce_a_recovery() {
    if std::env::var_os("JOURNAL_TEST_CHILD").is_none() {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env_clear()
            .env("JOURNAL_TEST_CHILD", "1")
            .output()
            .unwrap();
        assert!(out.status.success());
        let list = events(out);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["code"], "collection.unavailable");
        assert_eq!(list[1]["code"], "collection.partial");
        assert_eq!(list[2]["code"], "collection.restored");
        for (event, expected) in list.iter().zip(["indisponible", "partielle", "rétablie"]) {
            assert_eq!(event["source"], "additions");
            assert_eq!(event["result"], expected);
            assert_eq!(event["correlation"], list[0]["correlation"]);
            for name in ["Films", "Séries", "Albums", "sonarr", "radarr", "deemix"] {
                assert!(!event.to_string().contains(name));
            }
        }
        return;
    }

    use next_portal::{Context, engine::Engine};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let modules = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let add = |name: &str, body: &str| {
        let dir = modules.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("module.json"), body).unwrap();
    };
    add("additions", r#"{"sources":["additions"]}"#);
    let step = AtomicUsize::new(0);
    let ctx = Context::mock(180_000, move |_, path| {
        if path == "/library/sections" {
            if step.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(CANARY);
            }
            return Ok(br#"<MediaContainer><Directory key="1" type="movie"/><Directory key="2" type="show"/><Directory key="3" type="artist"/></MediaContainer>"#.to_vec());
        }
        if path.starts_with("/library/sections/2/") && step.load(Ordering::SeqCst) == 2 {
            return Err(CANARY);
        }
        Ok(br#"<MediaContainer totalSize="0"/>"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    // Étendre la sélection relance la même tâche immédiatement, sans temporisation.
    for id in ["radarr", "sonarr", "deemix"] {
        add(id, "{}");
        engine.once(modules.path()).unwrap();
    }
}

#[test]
fn collector_logs_one_failure_without_the_diagnostic_url_token_or_body() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let start = Instant::now();
        let mut client = loop {
            match listener.accept() {
                Ok((client, _)) => break client,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(8) =>
                {
                    std::thread::sleep(Duration::from_millis(5))
                }
                _ => panic!("connexion locale attendue"),
            }
        };
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = BufReader::new(&client);
        loop {
            let mut line = String::new();
            assert!(request.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
        }
        write!(client,"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{CANARY}",CANARY.len()).unwrap();
    });
    let out = binary()
        .env("PORTAL_MODULES", "clock,c411,plex")
        .env("NEXT_SEEDBOX_URL", url)
        .env("NEXT_LINK_C411", "https://example.invalid/transferts/")
        .env(
            "NEXT_LINK_PLEX",
            format!("https://example.invalid/?{CANARY}"),
        )
        .env("SEEDBOX_API", CANARY)
        .args(["--network", "site"])
        .arg(dir.path())
        .arg("--once")
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(!out.status.success());
    let list = events(out);
    assert!(list.iter().any(|e| e["operation"] == "inventaire"
        && e["component"] == "catalogue"
        && e["level"] == "warn"));
    assert_eq!(
        list.iter().filter(|e| e["operation"] == "collecte").count(),
        1
    );
    let loss = list.iter().find(|e| e["source"] == "downloads").unwrap();
    assert_eq!(loss["result"], "indisponible");
    assert_eq!(loss["repetitions"], 0);
    assert_eq!(list.last().unwrap()["operation"], "arrêt");
}
