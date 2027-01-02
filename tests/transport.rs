use std::{
    fs,
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener},
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn local_http_contract() {
    check_local_http(false, 1);
}

#[test]
fn local_http_refuses_a_diagnostic_larger_than_the_read_buffer() {
    check_local_http(false, 1024);
}

#[test]
fn local_http_confirms_default_seedbox_volume_without_a_second_inventory() {
    check_local_http(true, 1);
}

// Une réponse 403 est rejetée dès son en-tête. Si des octets du diagnostic
// restent en attente, Linux peut signaler la fermeture par RST au lieu de FIN.
fn confirms_close(path: &str, status: &str, read: &io::Result<usize>) -> bool {
    match read {
        Ok(n) => *n == 0,
        Err(e) => {
            path == "/api/v2/sync/maindata"
                && status == "403 Forbidden"
                && e.kind() == ErrorKind::ConnectionReset
        }
    }
}

#[test]
fn only_the_rejected_inventory_can_close_with_a_reset() {
    let path = "/api/v2/sync/maindata";
    let denied = "403 Forbidden";
    let reset = Err(ErrorKind::ConnectionReset.into());
    assert!(confirms_close(path, denied, &reset));
    assert!(confirms_close(path, "200 OK", &Ok(0)));
    assert!(!confirms_close(path, "200 OK", &reset));
    assert!(!confirms_close("/status/sessions", denied, &reset));
    assert!(!confirms_close(path, denied, &Ok(1)));
    for kind in [
        ErrorKind::TimedOut,
        ErrorKind::WouldBlock,
        ErrorKind::InvalidData,
    ] {
        assert!(!confirms_close(path, denied, &Err(kind.into())));
    }
}

fn check_local_http(sync: bool, repetitions: usize) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let modules = dir.join("modules");
    for id in ["additions", "bookorbit", "c411", "plex"] {
        let file = modules.join(id);
        fs::create_dir_all(&file).unwrap();
        let source = match id {
            "additions" => "bookorbit",
            "c411" => "downloads",
            "plex" => "plex",
            _ => "none",
        };
        fs::write(
            file.join("module.json"),
            serde_json::json!({"sources":[source],"usedBy":if id=="additions"{vec!["bookorbit"]}else{vec![]}}).to_string(),
        )
        .unwrap();
    }
    // La distribution gérée requiert aussi CPU, RAM et Stockage. L’absence de
    // METEO_URL garantit que les cinq requêtes de ce test restent locales.
    for id in ["clock", "weather", "cpu", "ram", "storage"] {
        let target = modules.join(id);
        fs::create_dir(&target).unwrap();
        let resources: &[_] = match id {
            "clock" | "weather" => &["module.json", "widget.js", "style.css"],
            _ => &["module.json", "widget.js"],
        };
        for resource in resources {
            fs::copy(
                std::path::Path::new("site/modules").join(id).join(resource),
                target.join(resource),
            )
            .unwrap();
        }
    }
    for folder in ["icons", "portal"] {
        fs::create_dir(dir.join(folder)).unwrap()
    }
    for name in [
        "index.html",
        "icons/next.svg",
        "icons/vpn-map.svg",
        "portal/accueil.js",
        "portal/artwork.js",
        "portal/backdrop.css",
        "portal/backdrop.js",
        "portal/boitier-bluray.webp",
        "portal/boitier-cd.webp",
        "portal/boitier-dvd.webp",
        "portal/boitier-livre.webp",
        "portal/cache.js",
        "portal/cadrans.js",
        "portal/carbone.png",
        "portal/carousel.css",
        "portal/carousel.js",
        "portal/catalog.js",
        "portal/circuit.js",
        "portal/complications.js",
        "portal/components.css",
        "portal/components.js",
        "portal/core.js",
        "portal/details.js",
        "portal/grid.css",
        "portal/grid.js",
        "portal/grille.js",
        "portal/identite.js",
        "portal/indicators.js",
        "portal/layout.js",
        "portal/lumiere.js",
        "portal/media.js",
        "portal/menu.js",
        "portal/metal-brosse.png",
        "portal/metal-texture.png",
        "portal/modules.js",
        "portal/natifs.js",
        "portal/navigation.js",
        "portal/onde.js",
        "portal/panels.css",
        "portal/placement.js",
        "portal/preferences.js",
        "portal/radial.js",
        "portal/reglages.css",
        "portal/reglages.js",
        "portal/relief-bleu.png",
        "portal/relief-jaune.png",
        "portal/relief-rouge.png",
        "portal/relief-vert.png",
        "portal/roue.svg",
        "portal/swipe.js",
        "portal/synthese.js",
        "portal/ui.js",
        "portal/verticale.js",
    ] {
        fs::write(dir.join(name), []).unwrap()
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let start = Instant::now();
        let mut calls = Vec::new();
        let diagnostic = "private-diagnostic".repeat(repetitions);
        while calls.len() < 5 && start.elapsed() < Duration::from_secs(8) {
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut header = String::new();
            while !header.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut header).unwrap() > 0 && header.len() < 8192);
            }
            // Le chemin HTTP est sensible à la casse, contrairement aux noms d’en-têtes.
            let path = header
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap();
            let header = header.to_lowercase();
            assert!(header.lines().any(|line| line == "connection: close"));
            let mut status = "200 OK";
            let body = match path {
                "/api/v2/sync/maindata" => {
                    assert!(
                        header.starts_with("get ")
                            && header.contains("authorization: bearer test\r\n")
                    );
                    if sync {
                        r#"{"full_update":true,"server_state":{"free_space_on_disk":8292},"torrents":{
                            "private-id":{"name":"private-title","state":"queuedDL","save_path":"/private-folder","download_path":"/private-folder"},
                            "private-share":{"state":"stalledUP","save_path":"/private-folder","download_path":"/private-folder"}
                        }}"#
                    } else {
                        status = "403 Forbidden";
                        diagnostic.as_str()
                    }
                }
                "/api/v2/app/defaultSavePath" if sync => {
                    assert!(
                        header.starts_with("get ")
                            && header.contains("authorization: bearer test\r\n")
                    );
                    "/private-folder"
                }
                "/api/v2/torrents/info" if !sync => {
                    assert!(
                        header.starts_with("get ")
                            && header.contains("authorization: bearer test\r\n")
                    );
                    r#"[{"state":"queuedDL"}]"#
                }
                "/status/sessions" => {
                    assert!(header.contains("x-plex-token: test\r\n"));
                    "<MediaContainer/>"
                }
                "/api/v1/libraries" => {
                    assert!(header.contains("x-api-key: test\r\n"));
                    r#"[{"id":7,"name":"Comics","bookCount":0}]"#
                }
                "/api/v1/libraries/7/books" => {
                    assert!(header.starts_with("post ") && header.contains("x-api-key: test\r\n"));
                    let size: usize = header
                        .lines()
                        .find_map(|s| s.strip_prefix("content-length: "))
                        .unwrap()
                        .parse()
                        .unwrap();
                    let mut raw = vec![0; size];
                    reader.read_exact(&mut raw).unwrap();
                    let data: serde_json::Value = serde_json::from_slice(&raw).unwrap();
                    assert_eq!(data["pagination"]["page"], 0);
                    assert_eq!(data["pagination"]["size"], 50);
                    assert_eq!(data["sort"][0]["field"], "addedAt");
                    r#"{"page":0,"size":50,"total":0,"items":[]}"#
                }
                _ => panic!("Requête inattendue"),
            };
            calls.push(path.to_string());
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            reader.get_mut().write_all(response.as_bytes()).unwrap();
            // Même sans confirmation du serveur, ne jamais recycler cette connexion.
            let next = reader.read(&mut [0]);
            assert!(
                confirms_close(path, status, &next),
                "{path} {status} {next:?}"
            );
        }
        calls.sort();
        calls.dedup();
        assert_eq!(calls.len(), 5);
    });
    let out = dir.join("result");
    // La requête vers la bibliothèque de test doit être autorisée par le
    // même fichier que dans l’image. Une simple clé API ne désigne plus de livres.
    let appdata = dir.join("appdata");
    fs::create_dir(&appdata).unwrap();
    let config = next_portal::settings::EXAMPLE.replace(
        "raccourcis: []",
        r#"  - {id: plex, categorie: accueil, lien: "https://example.invalid/plex/"}
  - {id: c411, categorie: accueil, lien: "https://example.invalid/transferts/"}
  - {id: bookorbit, categorie: accueil, lien: "https://example.invalid/livres/"}
bookorbit: {comics: 7}
raccourcis: []"#,
    );
    fs::write(appdata.join("config.yaml"), config).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .env("PORTAL_APPDATA", &appdata)
        .env("PORTAL_MODULES", "plex,c411,bookorbit,additions")
        .env("NEXT_PLEX_URL", &url)
        .env("NEXT_SEEDBOX_URL", &url)
        .env("NEXT_BOOKORBIT_URL", &url)
        .env("PLEX_API", "test")
        .env("SEEDBOX_API", "test")
        .env("BOOKORBIT_API", "test")
        .arg("--network")
        .arg(dir)
        .arg(&out)
        .arg("--once")
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(result.status.success());
    let d: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("current/cadrans.json")).unwrap()).unwrap();
    assert_eq!(d["waiting"], 1);
    assert_eq!(
        d["downloads"],
        serde_json::json!({
            "count":0,"speed":0,"stalled":false,"eta":null,"sharing":u64::from(sync),
            "freeBytes":sync.then_some(8292)
        })
    );
    assert_eq!(d["uploads"], serde_json::json!({"count":0,"speed":0}));
    assert!(!d.to_string().contains("private-"));
    assert!(!String::from_utf8_lossy(&result.stdout).contains("private-"));
    assert!(!String::from_utf8_lossy(&result.stderr).contains("private-"));
    assert_eq!(d["additions"]["counts"]["Comics"], 0);
}
