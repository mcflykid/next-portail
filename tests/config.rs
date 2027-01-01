use next_portal::settings::{
    Background, BackgroundMaterial, Diagnostic, EXAMPLE, Module, Settings, Size, Theme,
};
use std::collections::BTreeSet;

const VALID: &str = r##"version: 1
apparence:
  titre: "Maison & jardin !"
  theme: clair
  fond: "#212244"
  accent: "#ff44cc"
  flou_px: 4
  espacement_px: 10
  animations: false
categories:
  - {id: accueil, nom: Accueil, ordre: 1}
  - {id: lecture, nom: Lecture, ordre: 2}
modules:
  - {id: clock, categorie: accueil}
  - {id: weather, categorie: accueil, taille: M}
  - {id: alerts, categorie: accueil, ordre: 31, couleur: "#ab23cc"}
  - {id: bookorbit, categorie: lecture, ordre: 1, portrait: 2, compact: 3, taille: XL, lien: "https://example.invalid/livres/"}
raccourcis:
  - {id: aide, nom: Aide, categorie: lecture, ordre: 4, url: "http://example.invalid/"}
collectes: {weather: 900, additions: 60}
bookorbit: {livres: 73, bd: 9, manga: 51}
alertes:
  seuils: [{mesure: cpu, avertissement: 80, critique: 95}]
  confirmation_s: 30
  retablissement_s: 60
  regroupement_s: 300
  silence_s: 3600
  plages_silencieuses: [{debut: "23:00", fin: "07:30"}]
  canaux: [telegram, discord, ntfy, smtp, webhook]
...
"##;

fn catalog() -> BTreeSet<String> {
    ["clock", "weather", "alerts", "bookorbit", "plex"]
        .map(String::from)
        .into()
}

fn parse(text: &str) -> Result<Settings, Diagnostic> {
    Settings::parse(text.as_bytes(), &catalog())
}

fn rejected(before: &str, after: &str) -> Diagnostic {
    let text = VALID.replacen(before, after, 1);
    assert_ne!(text, VALID);
    parse(&text)
        .err()
        .unwrap_or_else(|| panic!("accepted {after}"))
}

#[test]
fn first_install_needs_no_api_or_channel() {
    let settings = Settings::parse(EXAMPLE.as_bytes(), &BTreeSet::new()).unwrap();
    assert_eq!(
        settings
            .modules
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["clock", "weather"]
    );
    assert!(
        settings
            .modules
            .iter()
            .all(|m| m.ordre.is_none() && m.lien.is_none())
    );
    assert!(settings.raccourcis.is_empty());
    assert!(settings.bookorbit.is_none());
    assert!(settings.alertes.canaux.is_empty());
    assert_eq!(settings.apparence.theme, Theme::Sombre);
    assert!(matches!(
        settings.apparence.animation_fond,
        Background::Pulse
    ));
    assert!(matches!(
        settings.apparence.matiere_fond,
        BackgroundMaterial::Plastique
    ));
    assert!(settings.apparence.image_fond.is_none());
}

#[test]
fn existing_automatic_theme_becomes_dark_without_losing_background_fields() {
    let existing = VALID.replace("theme: clair", "theme: auto");
    let settings = parse(&existing).unwrap();
    assert_eq!(settings.apparence.theme, Theme::Sombre);
    assert!(matches!(
        settings.apparence.animation_fond,
        Background::Pulse
    ));
    assert!(matches!(
        settings.apparence.matiere_fond,
        BackgroundMaterial::Plastique
    ));
    assert!(settings.apparence.image_fond.is_none());
    assert!(!settings.apparence.animations);
}

#[test]
fn migration_preserves_customization_and_optional_fields() {
    let mut settings = parse(VALID).unwrap();
    assert_eq!(settings.modules[3].taille, Some(Size::XL));
    assert_eq!(settings.apparence.theme, Theme::Sombre);
    assert!(!settings.apparence.animations);
    let mut plex = Module::new("plex");
    plex.lien = Some("https://example.invalid/plex".into());
    settings.modules.push(plex);
    let generated = settings.to_yaml().unwrap();
    assert!(!generated.contains(": null"));
    let restored = parse(&generated).unwrap();
    assert!(settings == restored);
    assert_eq!(restored.modules[4].categorie, "accueil");
    assert!(restored.modules[4].ordre.is_none());
}

#[test]
fn requires_one_bounded_complete_document() {
    assert!(parse("").is_err());
    assert!(parse(VALID.trim_end_matches("...\n")).is_err());
    assert!(parse(&format!("{VALID}---\n{VALID}")).is_err());
    assert!(parse(&VALID.replace('\n', "\r\n")).is_ok());
    assert!(Settings::parse(&[0xff], &catalog()).is_err());
    let limit = format!("#{}\n{VALID}", "x".repeat(128 * 1024 - VALID.len() - 2));
    assert!(parse(&limit).is_ok());
    assert!(parse(&format!("#{limit}")).is_err());
    rejected("version: 1", "version: 2");
    rejected("version: 1", "version: 1\nversion: 1");
    rejected("weather: 900", "weather: 1, weather: 900");
    rejected("weather: 900", "weather: 1, 'weather': 900");
    rejected("theme: clair", "theme: clair\n  token: prive");
    rejected("animations: false", "animations: off");
    rejected("version: 1", "version: '1'");
    rejected(
        "[telegram, discord, ntfy, smtp, webhook]",
        &format!("{}{}", "[".repeat(500), "]".repeat(500)),
    );
}

#[test]
fn rejects_ambiguous_types_empty_values_and_multiple_end_markers() {
    rejected("...", "...\n...");
    rejected("nom: Accueil", "nom: false");
    rejected("nom: Accueil", "nom: 12");
    rejected("taille: M", "taille: ");
    rejected("ordre: 31", "ordre: null");
    rejected("bd: 9", "bd: null");
}

#[test]
fn forbids_yaml_indirections_even_when_the_resolved_data_would_pass() {
    rejected("version: 1", "version: !!int 1");
    rejected("version: 1", "version: ! 1");
    rejected("theme: clair", "theme: !include clair");
    rejected("theme: clair", "theme: &choix clair");
    rejected(
        "weather: 900, additions: 60",
        "weather: &n 900, additions: *n",
    );
    rejected("theme: clair", "<<: {theme: clair}");
}

#[test]
fn rejects_unknown_references_and_conflicting_positions() {
    for (from, to) in [
        ("id: clock", "id: plex"),
        ("id: weather", "id: plex"),
        ("id: alerts", "id: inconnu"),
        ("id: alerts", "id: additions"),
        ("id: alerts", "id: weather"),
        ("id: aide", "id: plex"),
        ("id: lecture", "id: accueil"),
        ("categorie: lecture", "categorie: prive"),
        ("ordre: 4", "ordre: 1"),
        ("ordre: 4", "ordre: 2"),
        ("ordre: 4", "ordre: 3"),
        ("ordre: 4", "ordre: 0"),
        ("taille: M", "taille: XXL"),
        ("#ab23cc", "red"),
        ("#212244", "url(example)"),
        ("weather: 900", "inconnu: 900"),
        ("weather: 900", "weather: 0"),
        ("weather: 900", "weather: 1801"),
    ] {
        rejected(from, to);
    }
}

#[test]
fn private_authorizations_are_explicit_positive_and_distinct() {
    let settings = parse(VALID).unwrap();
    assert_eq!(
        settings.bookorbit.unwrap().groups().collect::<Vec<_>>(),
        [("BD", 9), ("Livres", 73), ("Manga", 51)]
    );
    for value in [
        "bd: 0",
        "bd: -1",
        "bd: 73",
        "audio: 9",
        "inconnue: 9",
        "bd: 9, bd: 10",
    ] {
        rejected("bd: 9", value);
    }
    let complete = parse(&VALID.replace("bd: 9", "comics: 7, bd: 9")).unwrap();
    assert_eq!(
        complete.bookorbit.unwrap().groups().collect::<Vec<_>>(),
        [("BD", 9), ("Comics", 7), ("Livres", 73), ("Manga", 51)]
    );
}

#[test]
fn bookorbit_distinct_spelling_requires_an_explicit_key() {
    let source = VALID.replace("bd: 9, manga: 51", "bandes_dessinees: 9, mangas: 51");
    let settings = parse(&source).unwrap();
    let yaml = settings.to_yaml().unwrap();
    assert!(yaml.contains("bandes_dessinees: 9") && yaml.contains("mangas: 51"));
    assert!(parse(&yaml).unwrap() == settings);
    assert_eq!(
        settings.bookorbit.unwrap().groups().collect::<Vec<_>>(),
        [("BD", 9), ("Livres", 73), ("Manga", 51)]
    );
    for value in [
        "bandes_dessinees: 9, bd: 10",
        "mangas: 31",
        "mangas: 51",
        "bandes_dessinees: 0",
        "bandes_dessinees: 73",
        "bandes_dessinees: null",
        "bandes_dessinees: Livres audio",
    ] {
        rejected("bd: 9", value);
    }
    rejected("manga: 51", "mangas: 9");
    rejected("manga: 51", "mangas: -1");
    rejected("manga: 51", "mangas: null");
}

#[test]
fn service_and_standalone_links_reject_private_or_executable_values() {
    for url in [
        "https://user:prive@example.invalid/",
        "https://example.invalid/?cle=prive",
        "https://example.invalid/#prive",
        "https://example.invalid/token/prive",
        "https://example.invalid/token/../prive",
        "https:///example.invalid/livres/",
        "https://example.invalid/abc0123456789012345678901234567890123456789012345678901234567890",
        "https://example.invalid/%74oken/prive",
        "https://example.invalid/cle=prive",
        "https://example.invalid/\\nprive",
        "javascript:alert(1)",
        "file:///test",
        "//example.invalid/",
    ] {
        rejected("http://example.invalid/", url);
        rejected("https://example.invalid/livres/", url);
    }
}

#[test]
fn thresholds_channels_and_quiet_hours_are_validated_together() {
    for (from, to) in [
        ("critique: 95", "critique: 80"),
        ("critique: 95", "critique: 101"),
        ("mesure: cpu", "mesure: prive"),
        ("confirmation_s: 30", "confirmation_s: 0"),
        ("23:00", "24:00"),
        ("07:30", "23:00"),
        ("07:30", "7:30"),
        ("telegram,", "telegram, telegram,"),
        ("telegram,", "inconnu,"),
    ] {
        rejected(from, to);
    }
}

#[test]
fn diagnostics_identify_the_field_and_line_without_echoing_input() {
    let err = rejected("#ff44cc", "prive");
    assert_eq!(err.field, "accent");
    assert_eq!(err.line, Some(6));
    for err in [
        err,
        rejected("theme: clair", "theme: prive"),
        rejected("theme: clair", "prive: prive"),
        rejected("version: 1", "version: [prive"),
    ] {
        assert!(err.line.is_some());
        assert!(!format!("{err:?} {err}").contains("prive"));
    }
}

#[test]
fn the_optional_recovery_notice_switch_requires_an_explicit_boolean() {
    let get = |value: &str| {
        VALID.replace(
            "retablissement_s: 60",
            &format!("retablissement_s: 60\n  avis_retablissement: {value}"),
        )
    };
    for value in ["true", "false"] {
        let options = parse(&get(value)).unwrap();
        let reloaded = options.to_yaml().unwrap();
        assert!(
            reloaded
                .lines()
                .any(|s| s.trim() == format!("avis_retablissement: {value}"))
        );
        assert!(parse(&reloaded).unwrap() == options);
    }
    let previous = parse(VALID).unwrap().to_yaml().unwrap();
    assert!(previous.contains("avis_retablissement: true"));
    for invalid in ["", "falsee", "null", "0", "[]", "{}", "\"true\""] {
        assert!(parse(&get(invalid)).is_err(), "unexpected value {invalid}");
    }
}
