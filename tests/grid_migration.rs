use next_portal::{
    appdata::{migration::prepare, validate},
    settings::EXAMPLE,
};

fn old(alert: &str, shortcuts: &str) -> Vec<u8> {
    EXAMPLE
        .replace("raccourcis: []", &format!("{alert}raccourcis: {shortcuts}"))
        .replace("  canaux: []", "  canaux: [ntfy, smtp]")
        .replace(
            "  seuils: []",
            "  seuils: [{mesure: cpu, avertissement: 70, critique: 95}]",
        )
        .into_bytes()
}
const HIDDEN: &str = "  - {id: alerts, categorie: accueil, afficher: false, ordre: 7, portrait: 5, compact: 2, couleur: '#aabbcc', taille: L}\n";
const LINK: &str = "[{id: settings, nom: Aide, categorie: accueil, ordre: 1, portrait: 3, compact: 6, url: 'https://example.invalid/aide'}]";

#[test]
fn hidden_alerts_keep_their_options_and_are_visible_without_enabling_external_calls() {
    let source = old(HIDDEN, "[]");
    let before = validate(&source).unwrap();
    let result = prepare(&source).unwrap();
    let after = validate(&result.candidate).unwrap();
    assert!(result.original == source);
    let mut expected = before.modules.clone();
    expected[2].afficher = true;
    assert!(after.modules == expected);
    assert!(after.alertes.canaux == before.alertes.canaux);
    assert!(after.alertes.seuils == before.alertes.seuils);
    assert_eq!(
        after.positions.as_ref().unwrap()[36].as_deref(),
        Some("alerts")
    );
    assert_eq!(after.libres, Some([6, 9, 14, 28, 32]));
}

#[test]
fn personal_settings_link_survives_without_owning_the_native_slot() {
    let source = old("", LINK);
    let before = validate(&source).unwrap();
    let result = prepare(&source).unwrap();
    let after = validate(&result.candidate).unwrap();
    let mut expected = before.raccourcis.clone();
    expected[0].id = "settings-2".into();
    assert!(after.raccourcis == expected);
    assert_eq!(
        after.positions.as_ref().unwrap()[3].as_deref(),
        Some("settings")
    );
    assert!(after.modules == before.modules);
    assert!(result.original == source);
}

#[test]
fn visible_alerts_and_ordinary_links_are_unchanged() {
    let source = old(
        &HIDDEN.replace("false", "true"),
        &LINK.replace("settings", "aide"),
    );
    let before = validate(&source).unwrap();
    let result = prepare(&source).unwrap();
    let after = validate(&result.candidate).unwrap();
    assert!(before.modules == after.modules && before.raccourcis == after.raccourcis);
    assert!(before.alertes == after.alertes);
    assert!(result.original == source);
}

fn combined() -> Vec<u8> {
    let extra = "  - {id: cpu, categorie: accueil, afficher: false, taille: XL}\n";
    let links = format!(
        "\n  - {{id: settings-4, nom: Annuaire, categorie: accueil, ordre: 8, url: 'https://example.invalid/annuaire'}}\n  - {}\n  - {{id: settings-2, nom: Forum, categorie: accueil, ordre: 9, url: 'https://example.invalid/forum'}}",
        &LINK[1..LINK.len() - 1]
    );
    String::from_utf8(old(&format!("{HIDDEN}{extra}"), &links))
        .unwrap()
        .replace(
            "collectes: {}",
            "collectes: {weather: 900}\nbookorbit: {bd: 11, mangas: 14}",
        )
        .replace(
            "plages_silencieuses: []",
            "plages_silencieuses: [{debut: '23:05', fin: '06:20'}]",
        )
        .replace("avis_retablissement: true", "avis_retablissement: false")
        .replace("version: 1", "version: 1 # remarque à restaurer")
        .replace('\n', "\r\n")
        .into_bytes()
}

#[test]
fn both_changes_keep_every_other_setting_and_use_the_first_free_suffix_once() {
    let source = combined();
    let mut expected = validate(&source).unwrap();
    let result = prepare(&source).unwrap();
    let grid = expected.grid().unwrap();
    expected.positions = Some(
        grid.positions()
            .iter()
            .map(|id| id.map(str::to_owned))
            .collect(),
    );
    expected.libres = Some(grid.free());
    expected.modules[2].afficher = true;
    expected.alertes.local_uniquement = true;
    expected.raccourcis[1].id = "settings-3".into();
    assert!(validate(&result.candidate).unwrap() == expected);
    assert!(result.original == source);
    let next = prepare(&result.candidate).unwrap();
    assert!(next.candidate == result.candidate && next.original == result.candidate);
}

#[test]
fn a_previously_reordered_grid_is_not_reset() {
    let mut configured = validate(&prepare(EXAMPLE.as_bytes()).unwrap().candidate).unwrap();
    configured.positions.as_mut().unwrap().swap(3, 36);
    configured.libres.as_mut().unwrap().swap(1, 4);
    let text = format!(
        "{}\n...\n",
        serde_saphyr::to_string(&configured).unwrap().trim_end()
    );
    let result = prepare(text.as_bytes()).unwrap();
    assert!(validate(&result.candidate).unwrap() == configured);
    assert!(
        !String::from_utf8(result.candidate)
            .unwrap()
            .contains("local_uniquement")
    );
}

#[test]
fn invalid_inputs_are_rejected_without_repairing_or_exposing_them() {
    let input = String::from_utf8(old(HIDDEN, LINK)).unwrap();
    for invalid in [
        input.replace("id: clock,", "id: clock, afficher: false,"),
        input.replace("id: settings,", "id: settings, id: settings,"),
        input.replace("/aide", "/aide?private-marker"),
        input.replace("  canaux:", "  local_uniquement: 'false'\n  canaux:"),
        input.replace("  canaux:", "  local_uniquement: null\n  canaux:"),
        input.replace("\n...", "\npositions: []\n..."),
        input.replace("\n...", ""),
    ] {
        let error = prepare(invalid.as_bytes())
            .err()
            .expect("refus obligatoire");
        assert!(!error.to_string().contains("private-marker"));
    }
}

#[test]
fn reload_recovery_and_exact_rollback_keep_the_private_configuration_and_public_link() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use next_portal::{Context, engine::Engine, state::State};
    use std::{fs, path::Path};

    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let file = data.join("config.yaml");
    fs::create_dir(&data).unwrap();
    let replace = |bytes: &[u8]| {
        let stage = data.join("candidate");
        fs::write(&stage, bytes).unwrap();
        fs::rename(&stage, &file).unwrap();
    };
    let source = combined();
    replace(&source);
    let start = |name: &str| {
        let mut engine =
            Engine::managed(Context::offline(), &tmp.path().join(name), &data).unwrap();
        engine.install(Path::new("site")).unwrap();
        engine.once(Path::new("site/modules")).unwrap();
        engine
    };
    let mut engine = start("out");
    let result = prepare(&fs::read(&file).unwrap()).unwrap();
    assert!(fs::read(&file).unwrap() == source);
    replace(&result.candidate);
    engine.scan(Path::new("site/modules")).unwrap();
    engine.publish().unwrap();
    drop(engine);
    let check = |name: &str, document: &[u8]| {
        let current = tmp.path().join(name).join("current");
        let text = fs::read_to_string(current.join("portal/modules.txt")).unwrap();
        let mut seen_clock = false;
        for line in text.lines().skip(1) {
            let (id, body) = line.split_once(' ').unwrap();
            let bytes = STANDARD.decode(body).unwrap();
            let text = std::str::from_utf8(&bytes).unwrap();
            for private in [
                "local_uniquement",
                "canaux",
                "plages_silencieuses",
                "seuils",
            ] {
                assert!(!text.contains(private));
            }
            if id == "clock" {
                seen_clock = true;
                let public: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let links = &public["interface"]["raccourcis"];
                let saved = validate(&result.candidate).unwrap();
                assert_eq!(links, &serde_json::to_value(saved.raccourcis).unwrap());
                assert_eq!(links[1]["id"], "settings-3");
                assert_eq!(links[1]["url"], "https://example.invalid/aide");
            }
        }
        assert!(seen_clock);
        assert!(current.join("modules/alerts").exists());
        assert!(!current.join("modules/cpu").exists());
        let state = State::open(&data, true).unwrap();
        let saved = state.configuration().unwrap().unwrap();
        assert!(validate(&saved).unwrap() == validate(document).unwrap());
    };
    check("out", &result.candidate);
    replace(b"inacheve");
    drop(start("recovery"));
    check("recovery", &result.candidate);
    assert_eq!(fs::read(&file).unwrap(), b"inacheve");
    replace(&result.original);
    drop(start("restored"));
    assert!(fs::read(&file).unwrap() == source);
    // Le moteur 0.4.0 doit aussi interpréter l’ancien document à la lecture.
    check("restored", &source);
    replace(b"inacheve");
    drop(start("legacy_recovery"));
    check("legacy_recovery", &source);
    assert_eq!(fs::read(&file).unwrap(), b"inacheve");
    replace(&source);
    assert!(fs::read(&file).unwrap() == source);
    let saved = State::open(&data, true)
        .unwrap()
        .configuration()
        .unwrap()
        .unwrap();
    assert!(validate(&saved).unwrap() == validate(&source).unwrap());
}

#[test]
fn legacy_settings_and_local_alerts_work_before_the_first_edit_and_after_reload() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use next_portal::{Context, engine::Engine, state::State};
    use std::{fs, path::Path};

    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let file = data.join("config.yaml");
    fs::create_dir(&data).unwrap();
    let old = combined();
    let expected = validate(&prepare(&old).unwrap().candidate).unwrap();
    let out = tmp.path().join("out");
    let modules = Path::new("site/modules");
    let check = || {
        assert!(fs::read(&file).unwrap() == old);
        let current = out.join("current");
        let text = fs::read_to_string(current.join("portal/modules.txt")).unwrap();
        let clock = text.lines().find_map(|s| s.strip_prefix("clock ")).unwrap();
        let spec: serde_json::Value =
            serde_json::from_slice(&STANDARD.decode(clock).unwrap()).unwrap();
        assert_eq!(
            spec["interface"]["raccourcis"],
            serde_json::to_value(&expected.raccourcis).unwrap()
        );
        assert_eq!(spec["interface"]["raccourcis"][1]["id"], "settings-3");
        assert!(current.join("modules/alerts").is_dir());
        assert!(!current.join("modules/cpu").exists());
    };
    fs::write(&file, &old).unwrap();
    let mut engine = Engine::managed(Context::offline(), &out, &data).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(modules).unwrap();
    check();
    fs::write(&file, EXAMPLE).unwrap();
    engine.scan(modules).unwrap();
    engine.publish().unwrap();
    assert!(!out.join("current/modules/alerts").exists());
    fs::write(&file, &old).unwrap();
    engine.scan(modules).unwrap();
    engine.publish().unwrap();
    check();
    drop(engine);
    let saved = State::open(&data, true)
        .unwrap()
        .configuration()
        .unwrap()
        .unwrap();
    assert!(validate(&saved).unwrap() == validate(&old).unwrap());
}
