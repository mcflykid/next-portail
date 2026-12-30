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
            let v: Value = serde_json::from_str(line).expect("un événement JSON par ligne");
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
            for field in ["component", "operation", "result"] {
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
    let out = binary().arg("--check-config").arg(path).output().unwrap();
    assert!(!out.status.success());
    let list = events(out);
    assert!(list.iter().any(|e| e["operation"] == "lecture"
        && e["component"] == "configuration"
        && e["level"] == "warn"
        && e.get("line").is_some()));
    assert_eq!(list.last().unwrap()["operation"], "arrêt");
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
