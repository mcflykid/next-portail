use next_portal::{Context, engine::Engine, settings::EXAMPLE};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

#[test]
fn visibility_is_boolean_and_cannot_remove_a_native_module() {
    let valid = |yaml: &str| next_portal::appdata::validate(yaml.as_bytes()).is_ok();
    let example = EXAMPLE.replace(
        "raccourcis: []",
        "  - {id: cpu, categorie: accueil, taille: L, afficher: false}\nraccourcis: []",
    );
    assert!(valid(&example));
    assert!(!valid(&example.replace("taille: L,", "taille: XXL,")));
    assert!(!valid(&example.replace("id: cpu,", "id: plex,")));
    for id in ["clock", "weather"] {
        let line = format!("id: {id},");
        assert!(valid(
            &EXAMPLE.replace(&line, &format!("{line} afficher: true,"))
        ));
        assert!(!valid(
            &EXAMPLE.replace(&line, &format!("{line} afficher: false,"))
        ));
    }
    for value in ["null", "0", "'false'", "[]", "true, afficher: false"] {
        let yaml = EXAMPLE.replace(
            "raccourcis: []",
            &format!("  - {{id: cpu, categorie: accueil, afficher: {value}}}\nraccourcis: []"),
        );
        assert!(!valid(&yaml), "{value}");
    }
}

#[test]
fn a_hidden_modules_settings_survive_edits_and_last_good_recovery() {
    use next_portal::{appdata, state::State};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    let file = root.join("config.yaml");
    fs::create_dir(&root).unwrap();
    let hidden = EXAMPLE.replace(
        "raccourcis: []",
        "  - {id: cpu, categorie: accueil, afficher: false, taille: M}\nraccourcis: []",
    );
    let updated = hidden.replace("taille: M}", "taille: XL}");
    fs::write(&file, &hidden).unwrap();
    let mut engine = Engine::managed(Context::offline(), &temp.path().join("out"), &root).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(Path::new("site/modules")).unwrap();
    fs::write(&file, &updated).unwrap();
    engine.scan(Path::new("site/modules")).unwrap();
    engine.publish().unwrap();
    drop(engine);
    fs::write(&file, b"inacheve").unwrap();
    let restored = temp.path().join("restored");
    let mut fallback = Engine::managed(Context::offline(), &restored, &root).unwrap();
    fallback.install(Path::new("site")).unwrap();
    fallback.once(Path::new("site/modules")).unwrap();
    assert!(!restored.join("current/modules/cpu").exists());
    drop(fallback);
    let state = State::open(&root, true).unwrap();
    let saved = appdata::validate(&state.configuration().unwrap().unwrap()).unwrap();
    assert!(saved == appdata::validate(updated.as_bytes()).unwrap());
    assert_eq!(fs::read(&file).unwrap(), b"inacheve");
}

#[test]
fn hiding_dockhand_stops_its_own_collection_but_keeps_the_shared_airvpn_reading() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("appdata");
    let out = temp.path().join("out");
    let site = out.join("current");
    let file = data.join("config.yaml");
    let marker = data.join("temoin");
    fs::create_dir(&data).unwrap();
    fs::write(&marker, "conservé").unwrap();
    let original = EXAMPLE
        .replace(
            "raccourcis: []",
            r#"  - {id: airvpn, categorie: accueil, lien: "https://airvpn.example.invalid/"}
  - {id: dockhand, categorie: accueil, taille: L, lien: "https://dockhand.example.invalid/"}
raccourcis: []"#,
        )
        .replace("collectes: {}", "collectes: {dockhand: 60}");
    let hidden = original.replace("id: dockhand,", "id: dockhand, afficher: false,");
    let shown = hidden.replace("afficher: false", "afficher: true");
    fs::write(&file, &hidden).unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let updates = calls.clone();
    let ctx = Context::mock(90_000, move |service, _| {
        let body = match service {
            "docker" => r#"[{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]"#,
            "dockhand" => {
                updates.fetch_add(1, Ordering::SeqCst);
                r#"[{"containers":{"pendingUpdates":3}}]"#
            }
            "gluetun" => r#"{"country":"France"}"#,
            "airvpn" => r#"{"result":"ok","user":{"expiration_days":30},"sessions":[]}"#,
            _ => return Err("unavailable"),
        };
        Ok(body.as_bytes().to_vec())
    });
    let mut engine = Engine::managed(ctx, &out, &data).unwrap();
    engine.install(Path::new("site")).unwrap();
    for (yaml, visible) in [
        (&hidden, false),
        (&shown, true),
        (&hidden, false),
        (&original, true),
    ] {
        fs::write(&file, yaml).unwrap();
        let before = calls.load(Ordering::SeqCst);
        engine.once(Path::new("site/modules")).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst) - before, usize::from(visible));
        assert_eq!(&fs::read_to_string(&file).unwrap(), yaml);
        assert_eq!(fs::read_to_string(&marker).unwrap(), "conservé");
        let registry = fs::read_to_string(site.join("portal/modules.txt")).unwrap();
        assert_eq!(registry.contains("\ndockhand "), visible);
        assert_eq!(
            site.join("modules/dockhand/dockhand.svg").is_file(),
            visible
        );
        let read = |name: &str| {
            serde_json::from_slice::<Value>(&fs::read(site.join(name)).unwrap()).unwrap()
        };
        let index = read("cadrans.json");
        assert_eq!(index["vpn"], "healthy");
        assert_eq!(index["status"]["dockhand"].is_object(), visible);
        if visible {
            assert_eq!(index["maintenance"]["running"], 1);
            assert_eq!(index["docker_updates"], 3);
            let module = read("modules/dockhand/module.json");
            assert_eq!(module["size"], "L");
            assert_eq!(module["refreshSeconds"], 60);
        } else {
            assert!(!site.join("modules/dockhand").exists());
            assert!(index["maintenance"].is_null());
            assert!(index["docker_updates"].is_null());
        }
    }
}
