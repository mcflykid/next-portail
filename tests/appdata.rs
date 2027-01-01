use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_next-portal"));
    cmd.env_clear()
        .env("PORTAL_APPDATA", root.join("appdata"))
        .args(["--network", "site"])
        .arg(root.join("out"));
    cmd
}
fn once(root: &Path) -> Output {
    command(root).arg("--once").output().unwrap()
}
fn success(result: Output) {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
fn catalog(root: &Path) -> Vec<(String, Value)> {
    let text = fs::read_to_string(root.join("out/current/portal/modules.txt")).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("catalog-v1"));
    lines
        .map(|line| {
            let (id, encoded) = line.split_once(' ').unwrap();
            (
                id.to_owned(),
                serde_json::from_slice(&STANDARD.decode(encoded).unwrap()).unwrap(),
            )
        })
        .collect()
}
fn config(title: &str, extra: &str) -> String {
    next_portal::settings::EXAMPLE
        .replace("Next Portail\"", &format!("{title}\""))
        .replace("raccourcis: []", &format!("{extra}raccourcis: []"))
}
fn index(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(root.join("out/current/cadrans.json")).unwrap()).unwrap()
}
fn wait_for(ready: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(12);
    while !ready() {
        assert!(Instant::now() < end, "publication absente");
        std::thread::sleep(Duration::from_millis(80));
    }
}

#[test]
fn fresh_defaults_keep_native_monitoring_without_secrets_or_network() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(once(root));
    assert!(root.join("appdata/portail.sqlite3").is_file());
    let yaml = fs::read_to_string(root.join("appdata/config.yaml")).unwrap();
    assert!(yaml.contains("# Apparence") && yaml.trim_end().ends_with("..."));
    let items = catalog(root);
    assert_eq!(
        items.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["clock", "cpu", "ram", "storage", "weather"]
    );
    for (id, spec) in &items {
        assert_eq!(
            spec["monitoring"] == true,
            matches!(id.as_str(), "cpu" | "ram" | "storage")
        );
    }
    assert!(root.join("appdata/monitoring.sqlite3").is_file());
    let public = index(root);
    for id in ["cpu", "ram", "storage"] {
        assert_ne!(public["status"][id]["state"], "unconfigured");
        if !cfg!(target_os = "linux") {
            assert_eq!(public["status"][id]["state"], "unavailable");
            assert!(public["status"][id]["lastSuccess"].is_null());
        }
    }
    assert!(public["status"].get("raid").is_none());
    assert!(public["system"]["cpu"].is_null()); // le premier intervalle n’est pas encore mesuré
    for secret in ["_monitoring", "containers", "disks", "raid"] {
        assert!(public.get(secret).is_none());
    }
    assert_eq!(index(root)["status"]["weather"]["state"], "unconfigured");
    for name in [
        "config.yaml",
        "portail.sqlite3",
        "monitoring.sqlite3",
        ".progress",
        ".next-portal-rust",
        "meteo.json",
    ] {
        assert!(!root.join("out/current").join(name).exists(), "{name}");
    }
}

#[test]
fn optional_visibility_follows_the_file_without_moving_native_tiles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = root.join("appdata");
    fs::create_dir(&data).unwrap();
    let file = data.join("config.yaml");
    for show in [true, false, true] {
        let module = format!(
            "  - {{id: github, categorie: accueil, lien: 'https://example.invalid/', afficher: {show}}}\n"
        );
        let config = config("Essai", &module);
        fs::write(&file, &config).unwrap();
        success(once(root));
        assert_eq!(fs::read_to_string(&file).unwrap(), config);
        let entries = catalog(root);
        let visible = |id: &str| entries.iter().any(|(name, _)| name == id);
        assert_eq!(visible("github"), show);
        assert!(["cpu", "ram", "storage"].into_iter().all(visible));
    }
}

#[test]
fn monitoring_declared_raid_stays_unknown_without_access_then_disappears() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = root.join("appdata");
    fs::create_dir(&data).unwrap();
    let yaml = data.join("config.yaml");
    for declared in [true, false] {
        let raid = if declared {
            "  - {id: raid, categorie: accueil, afficher: false}\n"
        } else {
            ""
        };
        let contents = config(
            "Essai",
            &format!("  - {{id: alerts, categorie: accueil}}\n{raid}"),
        );
        fs::write(&yaml, &contents).unwrap();
        success(once(root));
        assert_eq!(fs::read_to_string(&yaml).unwrap(), contents);
        let page = index(root);
        let items = catalog(root);
        assert_eq!(items.iter().any(|(id, _)| id == "raid"), declared);
        assert_eq!(
            items
                .iter()
                .filter(|(_, s)| s["acknowledgements"] == true)
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["alerts"]
        );
        assert_eq!(
            items
                .iter()
                .filter(|(_, s)| s["monitoring"] == true)
                .count(),
            if declared { 4 } else { 3 }
        );
        assert!(
            items
                .iter()
                .filter(|(id, _)| id == "raid")
                .all(|(_, s)| s["monitoring"] == true)
        );
        assert_eq!(page["status"].get("raid").is_some(), declared);
        assert!(page.get("disks").is_none());
        assert!(page["alerts"].is_object());
        if declared {
            assert_eq!(page["raid"], "unknown");
            assert_eq!(page["status"]["raid"]["state"], "partial");
            assert!(page["status"]["raid"]["lastSuccess"].is_null());
        } else {
            assert!(page.get("raid").is_none());
            assert!(page.get("raidSmart").is_none());
            assert!(!page["alerts"].to_string().contains("RAID"));
            assert!(!page["alerts"].to_string().contains("SMART"));
        }
    }
}

#[test]
fn migrates_whitelisted_environment_once_and_never_rewrites_the_owner_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let result = command(root)
        .env("PORTAL_MODULES", "clock,github,plex,additions")
        .env("NEXT_LINK_GITHUB", "https://example.invalid/code")
        .env("NEXT_LINK_PLEX", "https://example.invalid/films/")
        .env("NEXT_REFRESH_PLEX", "32")
        .env("PLEX_API", "private-sentinel-test")
        .arg("--once")
        .output()
        .unwrap();
    success(result);
    let path = root.join("appdata/config.yaml");
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("private-sentinel-test"));
    let items = catalog(root);
    let plex = &items.iter().find(|(id, _)| id == "plex").unwrap().1;
    assert_eq!(plex["refreshSeconds"], 32);
    assert_eq!(plex["url"], "https://example.invalid/films/");
    assert_eq!(index(root)["status"]["plex"]["state"], "unconfigured");
    let owner = format!("# Entête conservé\n{}", config("Mon jardin", ""));
    fs::write(&path, &owner).unwrap();
    success(once(root));
    assert_eq!(fs::read_to_string(&path).unwrap(), owner);
    assert_eq!(catalog(root).len(), 5);
}

#[test]
fn invalid_first_file_blocks_start_without_overwriting_or_echoing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("appdata")).unwrap();
    let path = root.join("appdata/config.yaml");
    for bytes in ["", "version: 1\n", "private-sentinel-test: 1\n...\n"] {
        fs::write(&path, bytes).unwrap();
        let reply = once(root);
        assert!(!reply.status.success());
        assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
        let err = String::from_utf8_lossy(&reply.stderr);
        assert!(err.contains("configuration") && !err.contains("private-sentinel-test"));
        assert!(!root.join("out/current").exists());
    }
}

#[test]
fn invalid_edit_and_restart_keep_the_complete_last_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("appdata/config.yaml");
    fs::create_dir(root.join("appdata")).unwrap();
    let fixture = config(
        "Jardin",
        "  - {id: github, categorie: accueil, lien: \"https://example.invalid/\"}\n",
    );
    fs::write(&path, fixture).unwrap();
    success(once(root));
    let before = catalog(root);
    assert_eq!(before.len(), 6);
    for broken in [
        config("Faux", "  - {id: github, categorie: accueil}\n"),
        config("Faux", "  - {id: invalide, categorie: accueil}\n"),
        "version: 1\n...".into(),
        "".into(),
    ] {
        fs::write(&path, &broken).unwrap();
        let result = once(root);
        assert!(String::from_utf8_lossy(&result.stderr).contains("configuration"));
        success(result);
        assert_eq!(catalog(root), before);
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
    fs::write(&path, config("Reprise", "")).unwrap();
    success(once(root));
    assert_eq!(catalog(root).len(), 5);
    assert_eq!(
        catalog(root)[0].1["interface"]["apparence"]["titre"],
        "Reprise"
    );
}

struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn hot_reload_changes_one_generation_and_rejects_mixed_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("appdata/config.yaml");
    let mut cmd = command(root);
    let child = Child(
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(|| root.join("out/current/cadrans.json").exists());
    let initial = catalog(root);
    let invalid = config(
        "Privé",
        "  - {id: github, categorie: absente, lien: \"https://example.invalid/\"}\n",
    );
    fs::write(&path, &invalid).unwrap();
    std::thread::sleep(Duration::from_millis(2750));
    assert_eq!(catalog(root), initial);
    assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
    let next=config("Clairière","  - {id: github, categorie: accueil, ordre: 1, taille: L, couleur: \"#fefedd\", lien: \"https://example.invalid/\"}\n")
        .replace("theme: sombre","theme: clair").replace("animations: true","animations: false")
        .replace("seuils: []","seuils: [{mesure: cpu, avertissement: 70, critique: 90}]")
        .replace("raccourcis: []","raccourcis: [{id: aide, nom: Aide, categorie: accueil, ordre: 3, url: 'https://help.example.invalid/'}]");
    fs::write(&path, next).unwrap();
    wait_for(|| catalog(root).len() == 6);
    let items = catalog(root);
    let ui = &items[0].1["interface"];
    let github = &items.iter().find(|(id, _)| id == "github").unwrap().1;
    assert_eq!(ui["apparence"]["titre"], "Clairière");
    assert_eq!(ui["apparence"]["theme"], "sombre");
    assert_eq!(ui["apparence"]["animations"], false);
    assert_eq!(ui["raccourcis"][0]["id"], "aide");
    assert!(ui.get("alertes").is_none());
    assert_eq!(github["size"], "L");
    assert_eq!(github["order"], 1);
    assert_eq!(github["placement"], serde_json::json!({"order":1}));
    assert!(items[0].1.get("placement").is_none());
    assert_eq!(github["color"], "#fefedd");
    fs::write(&path, config("Retour", "")).unwrap();
    wait_for(|| catalog(root).len() == 5);
    assert!(!root.join("out/current/modules/github").exists());
    drop(child);
    success(once(root));
    assert_eq!(
        catalog(root)[0].1["interface"]["apparence"]["titre"],
        "Retour"
    );
}

fn demo(root: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .env("PORTAL_APPDATA", root.join("appdata"))
        .args(["--demo", "site"])
        .arg(root.join("out"))
        .arg("--once")
        .output()
        .unwrap()
}

fn check_config(path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .arg("--check-config")
        .arg(path)
        .output()
        .unwrap()
}

#[test]
fn validate_without_opening_a_database_or_exposing_the_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    fs::write(&path, config("Vérification", "")).unwrap();
    success(check_config(&path));
    let bytes = config(
        "Exemple",
        "  - {id: github, categorie: accueil, lien: 'https://example.invalid/?private-sentinel-test'}\n",
    );
    fs::write(&path, &bytes).unwrap();
    let result = check_config(&path);
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains("lien")
            && error.contains("line")
            && !error.contains("private-sentinel-test")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn setup_checks_private_paths_before_touching_existing_content() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let out = root.join("out");
    for destination in [
        out.clone(),
        out.join("private"),
        root.to_owned(),
        "./relative".into(),
        "".into(),
    ] {
        let result = command(root)
            .env("PORTAL_APPDATA", &destination)
            .arg("--once")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!out.exists());
    }
    fs::create_dir(&out).unwrap();
    fs::write(out.join(".next-portal-rust"), b"network").unwrap();
    let target = root.join("sentinelle");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("owner"), b"private-sentinel-test").unwrap();
    symlink(&target, out.join("current")).unwrap();
    assert!(!once(root).status.success());
    assert_eq!(
        fs::read_to_string(target.join("owner")).unwrap(),
        "private-sentinel-test"
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
    assert_eq!(fs::read_link(out.join("current")).unwrap(), target);
}

#[test]
fn unreadable_linked_or_removed_config_never_replaces_the_owner_file() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let appdata = root.join("appdata");
    fs::create_dir(&appdata).unwrap();
    let path = appdata.join("config.yaml");
    let wrong = appdata.join("externe");
    fs::write(&wrong, config("Valeur non retenue", "")).unwrap();
    symlink(&wrong, &path).unwrap();
    assert!(!once(root).status.success());
    fs::remove_file(&path).unwrap();
    fs::hard_link(&wrong, &path).unwrap();
    assert!(!once(root).status.success());
    fs::remove_file(&path).unwrap();
    fs::write(&path, config("Dernier état valide", "")).unwrap();
    success(once(root));
    let before = catalog(root);
    fs::write(&path, config("Refusé", "")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    success(once(root));
    assert_eq!(catalog(root), before);
    fs::remove_file(&path).unwrap();
    success(once(root));
    assert!(!path.exists());
    assert_eq!(catalog(root), before);
    symlink(&wrong, &path).unwrap();
    success(once(root));
    assert_eq!(fs::read_link(&path).unwrap(), wrong);
    assert_eq!(catalog(root), before);
}

#[test]
fn managed_projection_is_limited_and_restores_real_dates_without_a_live_source() {
    use next_portal::{Context, engine::Engine};
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("appdata")).unwrap();
    let path = root.join("appdata/config.yaml");
    let permitted = config(
        "Accès partiel",
        "  - {id: cpu, categorie: accueil}\n  - {id: plex, categorie: accueil, lien: 'https://example.invalid/films'}\n",
    );
    fs::write(&path, &permitted).unwrap();
    success(demo(root));
    let before = index(root);
    for key in [
        "incidents",
        "debug",
        "library_count",
        "_bookScope",
        "gallerySamples",
        "storage",
        "maintenance",
        "vpn",
        "downloads",
    ] {
        assert!(before.get(key).is_none(), "{key}");
    }
    assert!(before["system"].get("ram").is_none());
    assert_eq!(before["system"]["cpu"], 8);
    assert!(before["system"]["history"][0][2].is_null());
    assert_eq!(before["status"]["plex"]["state"], "fresh");
    let good = before["status"]["plex"]["lastSuccess"].as_i64().unwrap();
    let oldfile = fs::read(root.join("out/current/details-plex.json")).unwrap();
    assert_eq!(
        before["versions"]["plex"],
        &format!("{:x}", Sha256::digest(&oldfile))[..20]
    );
    assert!(!root.join("out/current/nouveautes.json").exists());
    // Simuler la perte du tmpfs lors d’une recréation, sans réutiliser /out.
    fs::rename(root.join("out"), root.join("old-output")).unwrap();
    let ctx = Context::mock(good + 300, |_, _| Err("timeout"));
    let mut engine = Engine::managed(ctx, &root.join("out"), &root.join("appdata")).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(Path::new("site/modules")).unwrap();
    let stale = index(root);
    assert_eq!(stale["status"]["plex"]["state"], "stale");
    assert_eq!(stale["status"]["plex"]["attempt"], good + 300);
    assert_eq!(stale["status"]["plex"]["lastSuccess"], good);
    assert_eq!(before["versions"]["plex"], stale["versions"]["plex"]);
    assert_eq!(
        fs::read(root.join("out/current/details-plex.json")).unwrap(),
        oldfile
    );
    assert!(!stale.to_string().contains("timeout"));
    assert!(stale.get("incidents").is_none());
    let changed = config("Réduction", "  - {id: ram, categorie: accueil}\n");
    fs::write(&path, changed).unwrap();
    engine.scan(Path::new("site/modules")).unwrap();
    engine.publish().unwrap();
    let removed = index(root);
    for key in ["plex", "cpu"] {
        assert!(removed["status"].get(key).is_none())
    }
    assert!(removed["versions"].get("plex").is_none());
    assert!(removed["system"].get("cpu").is_none());
    assert!(!root.join("out/current/details-plex.json").exists());
    assert!(!root.join("out/current/modules/plex").exists());
    assert!(root.join("out/current/modules/ram/widget.js").exists());
}

#[test]
fn bookorbit_spelling_change_at_same_id_revokes_only_books_during_outage() {
    use next_portal::{Context, engine::Engine};

    // Horloge fixe pour ne jamais traverser minuit entre deux tentatives.
    let now = 1_800_000_000;
    for (group, old, new, name, id, hot) in [
        ("BD", "bd", "bandes_dessinees", "BD", 4, false),
        ("BD", "bandes_dessinees", "bd", "Bandes dessinées", 4, true),
        ("Manga", "manga", "mangas", "Manga", 1, true),
        ("Manga", "mangas", "manga", "Mangas", 1, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let data = root.join("appdata");
        let out = root.join("out");
        fs::create_dir(&data).unwrap();
        let path = data.join("config.yaml");
        let yaml = |key: &str| {
            config(
                "Galeries",
                &format!(
                    "  - {{id: radarr, categorie: accueil, lien: 'https://example.invalid/films/'}}\n  - {{id: bookorbit, categorie: accueil, lien: 'https://example.invalid/livres/'}}\nbookorbit: {{{key}: {id}}}\n"
                ),
            )
        };
        let sheet = || -> Value {
            serde_json::from_slice(&fs::read(out.join("current/nouveautes.json")).unwrap()).unwrap()
        };
        fs::write(&path, yaml(old)).unwrap();
        let initial = Context::mock(now, move |service, endpoint| {
            match (service,endpoint) {
            ("plex","/library/sections")=>Ok(br#"<MediaContainer><Directory key="1" type="movie"/></MediaContainer>"#.to_vec()),
            ("plex",p) if p.starts_with("/library/sections/1/")=>Ok(format!(r#"<MediaContainer><Video type="movie" ratingKey="7" title="Horizon" addedAt="{}"/></MediaContainer>"#,now-1).into_bytes()),
            ("bookorbit","/api/v1/libraries")=>Ok(serde_json::json!([{"id":id,"name":name}]).to_string().into_bytes()),
            ("bookorbit",p) if p==format!("/api/v1/libraries/{id}/books")=>Ok(serde_json::json!({"page":0,"size":50,"total":1,"items":[{"id":101,"title":"Ouvrage témoin","addedAt":now-1}]}).to_string().into_bytes()),
            ("bookorbit","/api/v1/books/101/thumbnail")=>Ok(include_bytes!("../src/demo-art/101.jpg").to_vec()),
            _=>Err("timeout"),
        }
        });
        let mut engine = Engine::managed(initial, &out, &data).unwrap();
        engine.install(Path::new("site")).unwrap();
        engine.once(Path::new("site/modules")).unwrap();
        drop(engine);
        let before = index(root);
        let first = sheet();
        assert!(first[group][0]["cover"].is_string());
        for name in [group, "Films"] {
            assert!(first[name][0].is_object());
            assert!(before["additions"]["counts"][name].is_number());
        }
        let modules = Path::new("site/modules");
        let open = |at| {
            let ctx = Context::mock(at, |_, _| Err("timeout"));
            let mut engine = Engine::managed(ctx, &out, &data).unwrap();
            engine.install(Path::new("site")).unwrap();
            engine
        };

        // Témoin à droits inchangés. Seule SQLite peut restaurer la fiche.
        fs::rename(&out, root.join("initial")).unwrap();
        let mut engine = open(now + 30);
        engine.once(modules).unwrap();
        assert_eq!(index(root)["status"]["bookorbit"]["state"], "stale");
        assert_eq!(sheet(), first);

        fs::write(&path, yaml(new)).unwrap();
        if !hot {
            drop(engine);
            fs::rename(&out, root.join("before-change")).unwrap();
            engine = open(now + 60);
        }
        // La panne persiste à la première lecture et à la reprise suivante.
        for retry in [false, true] {
            if retry {
                drop(engine);
                fs::rename(&out, root.join("after-change")).unwrap();
                engine = open(now + 90);
            }
            engine.once(modules).unwrap();
            let index = index(root);
            let current = sheet();
            assert_eq!(index["status"]["bookorbit"]["state"], "unavailable");
            assert!(index["status"]["bookorbit"]["lastSuccess"].is_null());
            assert!(index["galleryStatus"].get(group).is_none());
            assert!(index["additions"]["counts"].get(group).is_none());
            assert!(current.get(group).is_none());
            assert_eq!(current["Films"], first["Films"]);
            assert_eq!(index["status"]["radarr"]["state"], "stale");
            assert_eq!(
                index["galleryStatus"]["Films"]["at"],
                before["galleryStatus"]["Films"]["at"]
            );
        }
    }
}

#[test]
fn old_volume_keeps_its_contents_but_is_not_a_source_of_public_documents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = root.join("appdata");
    fs::create_dir(&data).unwrap();
    let sample=br#"{"incidents":[],"library_count":100,"versions":{"additions":"private-sentinel-test"},"location":{"city":"private-sentinel-test"}}"#;
    fs::write(data.join(".next-portal-rust"), b"network").unwrap();
    fs::write(data.join("cadrans.json"), sample).unwrap();
    fs::write(
        data.join("nouveautes.json"),
        br#"{"Livres":[{"title":"private-sentinel-test"}]}"#,
    )
    .unwrap();
    success(once(root));
    assert_eq!(fs::read(data.join("cadrans.json")).unwrap(), sample);
    assert!(!index(root).to_string().contains("private-sentinel-test"));
    assert!(!root.join("out/current/nouveautes.json").exists());
    assert!(!demo(root).status.success());
}

#[test]
fn compact_document_must_also_fit_the_recovery_format() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(once(root));
    let before = catalog(root);
    let path = root.join("appdata/config.yaml");
    let categories = (2..=1021)
        .map(|i| format!("{{id: c{i},nom: {},ordre: {i}}}", "z".repeat(98)))
        .collect::<Vec<_>>()
        .join(",");
    let yaml = format!(
        "version:{}",
        next_portal::settings::EXAMPLE
            .split_once("\nversion:")
            .unwrap()
            .1
    )
    .replace(
        "categories:\n  - {id: accueil, nom: Accueil, ordre: 1}",
        &format!("categories: [{{id: accueil,nom: Accueil,ordre: 1}},{categories}]"),
    );
    assert!(yaml.len() <= next_portal::settings::MAX_BYTES);
    let settings = next_portal::appdata::validate(yaml.as_bytes()).unwrap();
    assert!(serde_saphyr::to_string(&settings).unwrap().len() > next_portal::settings::MAX_BYTES);
    fs::write(&path, &yaml).unwrap();
    let result = check_config(&path);
    assert!(
        !result.status.success(),
        "la CLI a annoncé une configuration impossible à conserver"
    );
    let restart = once(root);
    assert!(!String::from_utf8_lossy(&restart.stderr).contains("appliquée"));
    success(restart);
    assert_eq!(catalog(root), before);
    assert_eq!(fs::read_to_string(path).unwrap(), yaml);
}

#[test]
fn managed_catalog_never_installs_or_replaces_a_generation_without_both_natives() {
    use next_portal::{Context, engine::Engine};
    for id in ["clock", "weather"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let modules = root.join("modules");
        for item in ["clock", "weather"] {
            fs::create_dir_all(modules.join(item)).unwrap();
            for name in ["module.json", "widget.js", "style.css"] {
                fs::copy(
                    Path::new("site/modules").join(item).join(name),
                    modules.join(item).join(name),
                )
                .unwrap();
            }
        }
        let mut engine = Engine::managed(
            Context::mock(120, |_, _| Err("unavailable")),
            &root.join("out"),
            &root.join("appdata"),
        )
        .unwrap();
        engine.install(Path::new("site")).unwrap();
        let hidden = root.join("disabled");
        fs::rename(modules.join(id), &hidden).unwrap();
        assert!(engine.scan(&modules).is_err(), "installation sans {id}");
        assert!(!root.join("out/current").exists());
        fs::rename(&hidden, modules.join(id)).unwrap();
        engine.scan(&modules).unwrap();
        engine.publish().unwrap();
        let intact = catalog(root);
        assert_eq!(intact.len(), 2);
        for name in ["module.json", "widget.js", "style.css"] {
            let resource = modules.join(id).join(name);
            fs::rename(&resource, &hidden).unwrap();
            assert!(engine.scan(&modules).is_err(), "retrait de {id}/{name}");
            assert_eq!(catalog(root), intact);
            fs::rename(&hidden, &resource).unwrap();
            engine.scan(&modules).unwrap();
            engine.publish().unwrap();
            assert_eq!(catalog(root), intact);
        }
    }
}

#[test]
fn truncated_native_dials_with_or_without_yaml_colors_are_rejected_safely() {
    use next_portal::{Context, engine::Engine};
    for (id, tinted) in [("clock", false), ("weather", true)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let modules = root.join("modules");
        let private = root.join("appdata");
        fs::create_dir(&private).unwrap();
        let mut yaml = config("Stable", "");
        if tinted {
            yaml = yaml.replace(
                "id: weather, categorie: accueil",
                "id: weather, categorie: accueil, couleur: '#abcdef'",
            );
        }
        fs::write(private.join("config.yaml"), yaml).unwrap();
        for item in ["clock", "weather"] {
            fs::create_dir_all(modules.join(item)).unwrap();
            for name in ["module.json", "widget.js", "style.css"] {
                fs::copy(
                    Path::new("site/modules").join(item).join(name),
                    modules.join(item).join(name),
                )
                .unwrap();
            }
        }
        let mut engine = Engine::managed(
            Context::mock(120, |_, _| Err("unavailable")),
            &root.join("out"),
            &private,
        )
        .unwrap();
        engine.install(Path::new("site")).unwrap();
        engine.scan(&modules).unwrap();
        engine.publish().unwrap();
        let first = catalog(root);
        for dial in [
            serde_json::json!([id]),
            serde_json::json!([id, "Titre", "#aabbcc", "<invalid/>"]),
        ] {
            fs::write(
                modules.join(id).join("module.json"),
                serde_json::json!({"dial":dial}).to_string(),
            )
            .unwrap();
            assert!(
                engine.scan(&modules).is_err(),
                "manifeste incomplet du cadran {id}"
            );
            assert_eq!(catalog(root), first);
        }
    }
}

const ALERTS: &str = "  - {id: alerts, categorie: accueil, ordre: 31, taille: L}\n";

#[test]
fn shared_report_is_enabled_by_yaml_and_never_part_of_the_old_demo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .args(["--demo", "site"])
        .arg(root.join("old"))
        .arg("--once")
        .output()
        .unwrap();
    success(old);
    let list = fs::read_to_string(root.join("old/portal/modules.txt")).unwrap();
    assert_eq!(list.lines().count(), 32);
    assert!(!list.contains("\nalerts "));
    success(demo(root));
    assert_eq!(catalog(root).len(), 31);
    assert!(index(root).get("alerts").is_none());
    let path = root.join("appdata/config.yaml");
    let mut settings = next_portal::appdata::validate(&fs::read(&path).unwrap()).unwrap();
    let mut module = next_portal::settings::Module::new("alerts");
    module.ordre = Some(31);
    settings.modules.push(module);
    fs::write(&path, settings.to_yaml().unwrap()).unwrap();
    success(demo(root));
    let current = catalog(root);
    assert_eq!(current.len(), 32);
    assert_eq!(current.iter().filter(|(id, _)| id == "alerts").count(), 1);
    let data = index(root);
    let report = &data["alerts"];
    assert_eq!(report["updatedAt"], data["timestamp"]);
    assert!(report["validUntil"].as_i64().unwrap() > data["timestamp"].as_i64().unwrap());
    assert!(
        report["summary"]
            .as_str()
            .is_some_and(|s| s.chars().count() > 25)
    );
    assert!(
        report["resources"]
            .as_array()
            .is_some_and(|v| !v.is_empty())
    );
    assert!(report["verified"].as_array().is_some_and(|v| !v.is_empty()));
    // Une lecture anonyme ne fait que relire la génération déjà publiée.
    let state = next_portal::state::State::open(&root.join("appdata"), true).unwrap();
    let scratch = root.join("restored");
    fs::create_dir(&scratch).unwrap();
    let saved = state.restore(&scratch).unwrap().unwrap();
    assert!(saved["_report"]["memory"].is_object());
    assert!(saved["_report"]["revision"].is_string());
    assert_eq!(index(root)["alerts"], *report);
    for name in [
        "history",
        "_report",
        "incidents",
        "events",
        "memory",
        "facts",
        "_providers",
        "_notifications",
    ] {
        assert!(data.get(name).is_none());
        assert!(report.get(name).is_none() || name == "incidents");
    }
}

fn install_alert_settings(root: &Path) {
    fs::create_dir(root.join("appdata")).unwrap();
    let modules = format!(
        "{ALERTS}  - {{id: airvpn, categorie: accueil, lien: 'https://vpn.example.invalid/'}}\n"
    );
    fs::write(
        root.join("appdata/config.yaml"),
        config("Commun", &modules)
            .replace("confirmation_s: 120", "confirmation_s: 30")
            .replace("retablissement_s: 120", "retablissement_s: 30"),
    )
    .unwrap();
}

fn restart_with_tunnel(root: &Path, now: i64, state: &'static str) -> next_portal::engine::Engine {
    let ctx = next_portal::Context::mock(now, move |name, _| {
        if name != "docker" || state == "missing" {
            return Err("unavailable");
        }
        let status = if state == "exited" {
            "Exited"
        } else {
            "Up (healthy)"
        };
        Ok(serde_json::json!([{"Names":["/gluetun","/private-sentinel-test"],"State":state,"Status":status}])
            .to_string().into_bytes())
    });
    let mut engine =
        next_portal::engine::Engine::managed(ctx, &root.join("out"), &root.join("appdata"))
            .unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(Path::new("site/modules")).unwrap();
    engine
}

#[test]
fn report_resumes_from_private_state_and_drops_disabled_observations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    install_alert_settings(root);
    let t = 1_780_000_000;
    drop(restart_with_tunnel(root, t, "exited"));
    assert_eq!(index(root)["alerts"]["level"], "warning");
    fs::rename(root.join("out"), root.join("out-before")).unwrap();
    drop(restart_with_tunnel(root, t + 30, "exited"));
    let first = index(root);
    assert_eq!(first["alerts"]["level"], "critical");
    assert_eq!(first["alerts"]["incidents"][0]["since"], t);
    assert!(!first.to_string().contains("private-sentinel-test"));
    drop(restart_with_tunnel(root, t + 45, "missing"));
    assert_eq!(index(root)["alerts"]["level"], "unknown");
    assert_eq!(index(root)["alerts"]["recoveries"], serde_json::json!([]));
    let mut engine = restart_with_tunnel(root, t + 60, "exited");
    let active = index(root);
    assert_eq!(active["alerts"]["level"], "critical");
    assert_eq!(active["alerts"]["incidents"][0]["since"], t);
    assert_eq!(
        engine.publish().unwrap()["_report"]["memory"]["airvpn"]["since"],
        t
    );
    assert_eq!(index(root)["alerts"], active["alerts"]);
    let path = root.join("appdata/config.yaml");
    fs::write(&path, config("Limité", ALERTS)).unwrap();
    engine.scan(Path::new("site/modules")).unwrap();
    let private = engine.publish().unwrap();
    assert!(private["_report"]["memory"].get("airvpn").is_none());
    assert!(!index(root)["alerts"].to_string().contains("VPN"));
    fs::write(&path, config("Retrait", "")).unwrap();
    engine.scan(Path::new("site/modules")).unwrap();
    assert!(engine.publish().unwrap().get("_report").is_none());
    assert!(index(root).get("alerts").is_none());
    assert!(!root.join("out/current/modules/alerts").exists());
    drop(engine);
    drop(restart_with_tunnel(root, t + 100, "exited"));
    assert!(index(root).get("alerts").is_none());
}

#[test]
fn report_imports_only_a_still_relevant_incident_start_from_legacy_volume() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    install_alert_settings(root);
    let t = 1_780_000_000;
    let data = root.join("appdata");
    let legacy = serde_json::json!({"incidents":[
        {"kind":"vpn","start":t-900,"since":t-600,"end":null,"message":"private-sentinel-test"},
        {"kind":"api_plex","start":t-500,"end":null,"debug":"private-sentinel-test"}],
        "_report":{"report":{"summary":"private-sentinel-test"}}});
    fs::write(data.join(".next-portal-rust"), b"isolated").unwrap();
    fs::write(data.join("cadrans.json"), legacy.to_string()).unwrap();
    drop(restart_with_tunnel(root, t, "exited"));
    assert_ne!(index(root)["alerts"]["level"], "critical");
    drop(restart_with_tunnel(root, t + 30, "exited"));
    let public = index(root);
    assert_eq!(public["alerts"]["level"], "critical");
    assert_eq!(public["alerts"]["incidents"][0]["since"], t - 600);
    assert!(!public.to_string().contains("private-sentinel-test"));
    assert_eq!(
        fs::read_to_string(data.join("cadrans.json")).unwrap(),
        legacy.to_string()
    );
}

#[test]
fn the_generated_yaml_accepts_its_own_commented_module_example_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    success(once(dir.path()));
    let file = dir.path().join("appdata/config.yaml");
    let yaml = fs::read_to_string(&file).unwrap();
    let example = yaml
        .lines()
        .find(|line| line.starts_with("#   - {id: alerts,"))
        .unwrap()
        .strip_prefix("# ")
        .unwrap();
    let changed = yaml.replace("\nraccourcis:", &format!("\n{example}\nraccourcis:"));
    fs::write(&file, changed).unwrap();
    success(check_config(&file));
}

#[test]
fn daily_history_enters_active_dials_as_differences_only() {
    use next_portal::state::{Measure, Metric, State};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    success(demo(root));
    let initial = index(root);
    assert!(initial.get("comparisons").is_none());
    let day = 86_400;
    let now = initial["timestamp"].as_i64().unwrap();
    let data = root.join("appdata");
    let file = data.join("config.yaml");
    let config = fs::read(&file).unwrap();
    let mut settings = next_portal::appdata::validate(&config).unwrap();
    settings
        .modules
        .push(next_portal::settings::Module::new("alerts"));
    fs::write(&file, settings.to_yaml().unwrap()).unwrap();

    // La démo fonctionne avec les mêmes tables et la même projection que le service.
    // Les observations à la semaine et au mois survivent à la perte de /out.
    {
        let mut state = State::open(&data, true).unwrap();
        let recovered = root.join("restored");
        fs::create_dir(&recovered).unwrap();
        let frame = state.restore(&recovered).unwrap().unwrap();
        // Comme le collecteur, attribuer ces mesures de démonstration à
        // l’accès réellement enregistré. Un point sans origine doit rester privé.
        let metrics = [
            ("cpu", "system.cpu"),
            ("ram", "system.ram"),
            ("temperature", "system.cpu"),
            ("host-free", "volumes.storage"),
        ]
        .map(|(metric, key)| {
            let proof: [u8; 32] = serde_json::from_value(frame["_origins"][key].clone()).unwrap();
            (metric, proof)
        });
        state.bind_origins(Default::default(), metrics.into());
        let samples = [
            Measure {
                metric: Metric::Cpu,
                at: now - 7 * day,
                value: 17.,
            },
            Measure {
                metric: Metric::Ram,
                at: now - 30 * day,
                value: 41.,
            },
            Measure {
                metric: Metric::Temperature,
                at: now - 7 * day,
                value: 38.,
            },
            Measure {
                metric: Metric::HostFree,
                at: now - 7 * day,
                value: 30.,
            },
        ];
        state
            .checkpoint(&config, &frame, &recovered, &[], &samples)
            .unwrap();
    }
    fs::rename(root.join("out"), root.join("first")).unwrap();
    success(demo(root));
    let active = index(root);
    let deltas = &active["comparisons"];
    assert_eq!(deltas["cpu"]["week"]["at"], now - 7 * day);
    assert_eq!(
        deltas["cpu"]["week"]["delta"],
        active["system"]["cpu"].as_f64().unwrap() - 17.
    );
    assert_eq!(
        deltas["ram"]["month"]["delta"],
        active["system"]["ram"].as_f64().unwrap() - 41.
    );
    assert_eq!(
        deltas["temperature"]["at"],
        active["system"]["temperatures"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()[0]
    );
    assert_eq!(
        deltas["host_free"]["week"]["delta"],
        active["storage"]["data"]["free"].as_f64().unwrap() - 30.
    );
    assert!(
        active["alerts"]["resources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["module"] == "storage"
                && r["text"]
                    .as_str()
                    .unwrap()
                    .contains("de moins qu’il y a sept jours"))
    );
    assert!(active.get("history").is_none());
    assert!(active["alerts"].get("history").is_none());
    assert!(!deltas.to_string().contains("value"));
    settings
        .modules
        .retain(|m| !matches!(m.id.as_str(), "cpu" | "storage"));
    fs::write(&file, settings.to_yaml().unwrap()).unwrap();
    success(demo(root));
    let reduced = index(root);
    assert!(reduced["comparisons"]["ram"]["month"].is_object());
    for name in ["cpu", "temperature", "host_free"] {
        assert!(reduced["comparisons"].get(name).is_none());
    }
    assert!(
        reduced["alerts"]["resources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["module"] != "cpu" && r["module"] != "storage")
    );
    let state = State::open(&data, true).unwrap();
    assert!(
        state
            .history(Metric::Cpu, now)
            .unwrap()
            .contains(&(now - 7 * day, 17.))
    );
}

#[test]
fn first_projection_after_clock_rollback_keeps_the_new_attempt() {
    use next_portal::{Context, engine::Engine, state::State};
    use serde_json::json;
    for available in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let data = root.join("appdata");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("config.yaml"), config("Météo", "")).unwrap();
        let collect = |t, success| {
            let ctx = Context::mock(t, move |name, _| {
                if name != "weather" || !success {
                    return Err("unavailable");
                }
                Ok(json!({
                    "current":{"time":t,"temperature_2m":14,"apparent_temperature":13,"weather_code":1,"is_day":1},
                    "daily":{"time":[t],"temperature_2m_max":[21],"temperature_2m_min":[10]},
                    "hourly":{"time":(1..=24).map(|h|t+h*3600).collect::<Vec<_>>(),
                        "temperature_2m":vec![13;24],"weather_code":vec![1;24],
                        "is_day":vec![1;24],"precipitation_probability":vec![0;24]}
                }).to_string().into_bytes())
            });
            let mut engine = Engine::managed(ctx, &root.join("out"), &data).unwrap();
            engine.install(Path::new("site")).unwrap();
            engine.once(Path::new("site/modules")).unwrap();
            index(root)["status"]["weather"].clone()
        };
        let t = 1_780_000_000;
        assert_eq!(collect(t + 100, true)["lastSuccess"], t + 100);
        let result = collect(t, available);
        let state = State::open(&data, true).unwrap();
        assert_eq!(state.last_attempt("weather").unwrap(), Some(t));
        assert_eq!(
            state.last_success("weather").unwrap(),
            available.then_some(t)
        );
        assert_eq!(
            result["state"],
            if available { "fresh" } else { "unavailable" }
        );
        assert_eq!(result["attempt"], t);
        assert_eq!(result["lastSuccess"], json!(available.then_some(t)));
    }
}

#[test]
fn the_demo_cannot_dispatch_or_reset_a_reserved_cost_or_publish_a_private_record() {
    use next_portal::state::State;
    use serde_json::json;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    install_alert_settings(root);
    let data = root.join("appdata");
    let file = data.join("config.yaml");
    fs::write(
        &file,
        fs::read_to_string(&file)
            .unwrap()
            .replace("canaux: []", "canaux: [webhook]"),
    )
    .unwrap();
    let offline = || {
        let result = Command::new(env!("CARGO_BIN_EXE_next-portal"))
            .env_clear()
            .env("PORTAL_APPDATA", &data)
            .env("PORTAL_AI_ALERTS", "1")
            .env("PORTAL_AI_ORDER", "local")
            .env("PORTAL_AI_LOCAL_FREE", "1")
            .env("PORTAL_AI_LOCAL_MODEL", "private-sentinel-test")
            .env(
                "PORTAL_AI_LOCAL_URL",
                "http://127.0.0.1:1/v1/chat/completions",
            )
            .env("NEXT_NOTIFY_WEBHOOK", "1")
            .env(
                "NEXT_NOTIFY_WEBHOOK_URL",
                "https://example.invalid/private-sentinel-test",
            )
            .args(["--demo", "site"])
            .arg(root.join("out"))
            .arg("--once")
            .output()
            .unwrap();
        assert!(!String::from_utf8_lossy(&result.stderr).contains("private-sentinel-test"));
        success(result);
        let public = index(root);
        for key in [
            "_report",
            "facts",
            "events",
            "_providers",
            "_notifications",
            "notices",
            "accounting",
        ] {
            assert!(public.get(key).is_none());
        }
        assert!(!public.to_string().contains("private-sentinel-test"));
        assert!(public["alerts"].get("notice").is_none());
    };
    offline();
    let restored = root.join("saved");
    fs::create_dir(&restored).unwrap();
    {
        let mut state = State::open(&data, true).unwrap();
        let mut frame = state.restore(&restored).unwrap().unwrap();
        let ledger = &mut frame["_providers"]["accounting"];
        assert_eq!(ledger["pending"], false);
        assert_eq!(ledger["serial"], 0);
        assert_eq!(ledger["requests"], 0);
        ledger["serial"] = json!(1);
        ledger["requests"] = json!(1);
        ledger["pending"] = json!(true);
        ledger["providers"] = json!({"openai":{"requests":1,"daily":1,"estimated":50,"measured":0,"remaining":null,"at":0}});
        frame["_providers"]["attempt"] = json!("a".repeat(64));
        frame["_providers"]["summary"] = json!("private-sentinel-test");
        frame["_notifications"] = json!({"channels":{"webhook":"private-sentinel-test"}});
        frame["_report"]["report"] = json!({"title":"private-sentinel-test"});
        state
            .checkpoint(&fs::read(&file).unwrap(), &frame, &restored, &[], &[])
            .unwrap();
    }
    for active in [true, false, true] {
        fs::write(
            &file,
            config("Démonstration", if active { ALERTS } else { "" }),
        )
        .unwrap();
        offline();
        assert_eq!(index(root).get("alerts").is_some(), active);
        let state = State::open(&data, true).unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let frame = state.restore(scratch.path()).unwrap().unwrap();
        let account = &frame["_providers"]["accounting"];
        assert_eq!(account["providers"]["openai"]["estimated"], 50);
        assert_eq!(account["serial"], 1);
        assert_eq!(account["pending"], false);
        assert!(!frame.to_string().contains("private-sentinel-test"));
        assert!(frame.get("_notifications").is_none());
        assert_eq!(frame.get("_report").is_some(), active);
    }
}
