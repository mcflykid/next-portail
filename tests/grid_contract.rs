use next_portal::{
    appdata,
    modules::DISTRIBUTION,
    settings::{EXAMPLE, Settings, grid::DecorTheme},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn reference() -> Vec<Value> {
    json!([
        "cpu",
        "ram",
        "raid",
        "settings",
        "storage",
        "dockhand",
        null,
        "beszel",
        "freebox-delta",
        null,
        "homebridge",
        "myelectricaldata",
        "weather",
        "freetv",
        null,
        "dsm",
        "tautulli",
        "releases",
        "clock",
        "plex",
        "seerr",
        "bookorbit",
        "agregarr",
        "freshrss",
        "posterizarr",
        "radarr",
        "sonarr",
        "c411",
        null,
        "prowlarr",
        "deemix",
        "github",
        null,
        "cloudflare",
        "airvpn",
        "c411-site",
        "alerts"
    ])
    .as_array()
    .unwrap()
    .clone()
}

fn document(slots: &[Value], extra: &str) -> String {
    EXAMPLE.replace(
        "\n...\n",
        &format!("\npositions: {}\n{extra}...\n", json!(slots)),
    )
}

fn parse(yaml: &str) -> Settings {
    appdata::validate(yaml.as_bytes()).unwrap()
}

fn reject(yaml: &str) {
    let error = appdata::validate(yaml.as_bytes()).err().expect("refus");
    assert!(!format!("{error:?}").contains("inconnu-prive"));
}

fn catalog() -> BTreeSet<String> {
    DISTRIBUTION
        .iter()
        .filter(|(id, _)| *id != "additions")
        .map(|(id, _)| (*id).to_owned())
        .chain(["settings".to_owned()])
        .collect()
}

#[test]
fn legacy_yaml_and_default_grid_agree_with_the_distribution() {
    let cfg = parse(EXAMPLE);
    let canonical = cfg.to_yaml().unwrap();
    assert!(parse(&canonical) == cfg);
    for field in [
        "\npositions:",
        "\nlibres:",
        "  couleur_lueur:",
        "  theme_decor:",
    ] {
        assert!(!canonical.contains(field));
    }
    let grid = cfg.grid().unwrap();
    assert_eq!(grid.free(), [6, 9, 14, 28, 32]);
    let effective = catalog();
    let expected = reference();
    assert_eq!(effective.len(), 32);
    assert_eq!(json!(grid.positions()), json!(expected));
    let projected = grid.project(&effective);
    assert_eq!(json!(projected), json!({"positions":expected}));
    for id in ["clock", "weather", "alerts", "settings"] {
        assert!(next_portal::settings::grid::native(id));
    }
    assert!(!next_portal::settings::grid::native("cpu"));
    assert_eq!(json!(cfg.apparence.couleur_lueur), "jaune");
    assert_eq!(cfg.apparence.theme_decor.id(), "espace");
}

#[test]
fn positions_are_complete_closed_and_centered_even_with_no_optional_modules() {
    let slots = reference();
    let migrated = parse(&document(&slots, ""));
    assert_eq!(migrated.libres, Some([6, 9, 14, 28, 32]));
    assert!(parse(&migrated.to_yaml().unwrap()) == migrated);
    reject(&document(&slots[1..], ""));
    let mut extra = slots.clone();
    extra.push(Value::Null);
    reject(&document(&extra, ""));
    for value in [
        json!("inconnu-prive"),
        json!("additions"),
        json!("ram"),
        json!("null"),
        Value::Null,
        json!(true),
        json!(1),
        json!({"url":"inconnu-prive"}),
    ] {
        let mut bad = slots.clone();
        bad[0] = value;
        reject(&document(&bad, ""));
    }
    for i in [3, 12, 18, 36] {
        let mut bad = slots.clone();
        bad[i] = Value::Null;
        reject(&document(&bad, ""));
    }
    let mut moved = slots.clone();
    moved.swap(18, 12);
    reject(&document(&moved, ""));
    for field in ["positions: null", "libres: [6,9,14,28,32]"] {
        reject(&EXAMPLE.replace("\n...\n", &format!("\n{field}\n...\n")));
    }
    for free in [
        "null",
        "[6,9]",
        "[6,9,14,28,32,1]",
        "[6,6,14,28,32]",
        "[6,9,14,28,18]",
        "[6,9,14,28,37]",
        "[6,9,14,28,-1]",
        "[true,9,14,28,32]",
    ] {
        reject(&document(&slots, &format!("libres: {free}\n")));
    }
    for id in ["weather", "clock", "alerts", "settings"] {
        let source = document(&slots, "");
        let hidden = format!("  - {{id: {id}, categorie: accueil, afficher: false}}");
        let yaml = if matches!(id, "weather" | "clock") {
            source.replace(&format!("  - {{id: {id}, categorie: accueil}}"), &hidden)
        } else {
            source.replace("raccourcis: []", &format!("{hidden}\nraccourcis: []"))
        };
        reject(&yaml);
    }
}

#[test]
fn a_missing_widget_keeps_its_slot_and_never_appears_in_the_public_layout() {
    let initial = parse(EXAMPLE).grid().unwrap();
    let mut live = catalog();
    live.remove("github");
    let github_hidden = initial.project(&live);
    assert_eq!(github_hidden.manifest_rank(5), Some(6));
    assert_eq!(github_hidden.manifest_rank(6), Some(5));
    live.remove("cpu");
    let view = initial.project(&live);
    let mut expected = reference();
    expected[0] = Value::Null;
    expected[31] = Value::Null;
    assert_eq!(json!(view), json!({"positions":expected}));
    assert_eq!(view.manifest_rank(0), None);
    assert_eq!(view.manifest_rank(8), None);
    let ranks: Vec<_> = (1..=7).map(|i| view.manifest_rank(i).unwrap()).collect();
    assert_eq!(ranks, [6, 1, 2, 3, 4, 7, 5]);
    let mut bad = reference();
    bad.swap(0, 6);
    let stolen = parse(&document(&bad, "")).grid().unwrap();
    assert!(!initial.permits(&stolen, &live));
    bad.swap(0, 6);
    bad.swap(0, 31);
    assert!(!initial.permits(&parse(&document(&bad, "")).grid().unwrap(), &live));
    let native_only = json!(initial.project(&BTreeSet::new()));
    assert_eq!(
        native_only["positions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>(),
        ["settings", "weather", "clock", "alerts"]
    );
    // Un service en panne reste dans le catalogue. Aucun échantillon n'est demandé.
    live.insert("cpu".into());
    live.insert("github".into());
    assert_eq!(
        json!(initial.project(&live)),
        json!({"positions":reference()})
    );
}

#[test]
fn a_decor_swap_survives_yaml_and_reservations_without_changing_public_identifiers() {
    let initial = parse(EXAMPLE).grid().unwrap();
    let swapped = parse(&document(&reference(), "libres: [9,6,14,28,32]\n"));
    let saved = parse(&swapped.to_yaml().unwrap()).grid().unwrap();
    let all = catalog();
    assert!(initial.permits(&saved, &all));
    assert_eq!(saved.free(), [9, 6, 14, 28, 32]);
    assert_eq!(json!(saved.project(&all)), json!(initial.project(&all)));
    assert_eq!(saved.project(&all).manifest_rank(1), Some(2));
    let mut slots = reference();
    slots.swap(1, 6);
    slots.swap(12, 36);
    let moved = parse(&document(&slots, "libres: [9,1,14,28,32]\n"))
        .grid()
        .unwrap();
    let mut live = all.clone();
    live.remove("cpu");
    assert!(saved.permits(&moved, &live));
    assert_eq!(moved.project(&live).manifest_rank(1), Some(6));
    assert_eq!(moved.project(&live).manifest_rank(2), Some(2));
    assert_eq!(moved.project(&all).manifest_rank(1), Some(2));
    assert_eq!(json!(moved.project(&all))["positions"][6], "ram");
}

#[test]
fn selected_themes_come_only_from_the_validated_catalog() {
    let appearance = |extra: &str| EXAMPLE.replace("  animation_fond: pulse", extra);
    for mode in ["circuit", "interieur"] {
        for color in ["jaune", "bleu", "rouge", "vert"] {
            let yaml = appearance(&format!(
                "  animation_fond: {mode}\n  couleur_lueur: {color}\n  theme_decor: nuit-2"
            ));
            let cfg = parse(&yaml);
            assert!(parse(&cfg.to_yaml().unwrap()) == cfg);
            assert_eq!(json!(cfg.apparence.couleur_lueur), color);
            assert_eq!(json!(cfg.apparence.animation_fond), mode);
        }
    }
    for id in [
        "../prive",
        "inconnu-prive/x",
        "Nature",
        "prototype",
        "null",
        "true",
        "0nuit",
        "été",
        "a23456789012345678901234567890123",
        "[]",
    ] {
        reject(&appearance(&format!("  theme_decor: {id}")));
    }
    for value in [
        "null",
        "true",
        "violet",
        "[]",
        "jaune\n  chemin: inconnu-prive",
    ] {
        reject(&appearance(&format!("  couleur_lueur: {value}")));
    }
    let cfg = parse(&appearance("  theme_decor: nuit-2"));
    let requested = &cfg.apparence.theme_decor;
    let mut valid = BTreeSet::new();
    assert_eq!(requested.selected(&valid), None);
    for (id, expected) in [
        ("nature", "nature"),
        ("espace", "espace"),
        ("nuit-2", "nuit-2"),
    ] {
        valid.insert(DecorTheme::try_from(id.to_owned()).unwrap());
        assert_eq!(requested.selected(&valid), Some(expected));
    }
    assert_eq!(requested.id(), "nuit-2");
    let missing = &parse(EXAMPLE).apparence.theme_decor;
    assert_eq!(missing.selected(&valid), Some("espace"));
}
