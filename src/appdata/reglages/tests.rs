use super::*;
use crate::settings::EXAMPLE;
use serde_json::json;

pub(super) fn legacy() -> Vec<u8> {
    EXAMPLE
        .replace("  theme: sombre", "  theme: sombre\n  theme_decor: nature")
        .replace("raccourcis: []",concat!(
            "  - {id: alerts, categorie: accueil, afficher: false}\n",
            "  - {id: cpu, categorie: accueil, afficher: false, taille: L}\n",
            "raccourcis: [{id: settings, nom: Aide, categorie: accueil, ordre: 1, url: 'https://example.invalid/aide'}]"))
        .replace("  canaux: []","  canaux: [smtp]")
        .into_bytes()
}
pub(super) fn catalog() -> Catalog {
    Catalog {
        active: ["ram", "clock", "alerts", "weather", "settings"]
            .into_iter()
            .map(String::from)
            .collect(),
        generation: 1,
        monitoring: false,
        themes: [("espace", "Espace"), ("nuit", "Nuit")]
            .into_iter()
            .map(|(id, name)| {
                (
                    DecorTheme::try_from(id.to_owned()).unwrap(),
                    name.to_owned(),
                )
            })
            .collect(),
        images: [1; 32],
        source: None,
    }
}
pub(super) fn values() -> Value {
    json!({"matiere_fond":"carbone","animation_fond":"interieur","animations":true,"couleur_lueur":"bleu"})
}
fn request(body: Value) -> Vec<u8> {
    serde_json::to_vec(&body).unwrap()
}
fn read(input: &[u8], catalog: &Catalog) -> View {
    View::read(input, catalog, &[8; 32]).unwrap()
}

#[test]
fn different_projections_hide_internal_configuration_and_do_not_persist_a_fallback() {
    let source = legacy();
    let mut cat = catalog();
    let old = read(&source, &cat);
    let public = old.public_positions();
    assert_eq!(public.as_object().unwrap().len(), 1);
    assert_eq!(public["positions"].as_array().unwrap().len(), 37);
    assert!(public["positions"][0].is_null());
    assert_eq!(public["positions"][1], "ram");
    assert_eq!(public["positions"][3], "settings");
    assert_eq!(public["positions"][18], "clock");
    assert_eq!(public["positions"][14], "date");
    let private = old.private();
    assert_eq!(private["positions"][0], "cpu");
    assert_eq!(private["libres"], json!([6, 9, 14, 28, 32]));
    assert_eq!(private["valeurs"]["theme_decor"], "espace");
    assert_eq!(private["themes"].as_array().unwrap().len(), 2);
    assert_eq!(private["revision"].as_str().unwrap().len(), 43);
    for marker in [
        "canaux",
        "example.invalid",
        "local_uniquement",
        "settings-2",
        "nature",
        "smtp",
    ] {
        assert!(!private.to_string().contains(marker));
        assert!(!public.to_string().contains(marker));
    }
    let mut input = values();
    input["theme_decor"] = json!("espace");
    let updated = old
        .change(
            &request(json!({"revision":private["revision"],"valeurs":input})),
            &cat,
        )
        .unwrap();
    let cfg = validate(&updated).unwrap();
    assert_eq!(cfg.apparence.theme_decor.id(), "nature");
    assert_eq!(cfg.raccourcis[0].id, "settings-2");
    assert!(cfg.alertes.local_uniquement && !cfg.modules[3].afficher);
    assert_eq!(cfg.alertes.canaux.len(), 1);
    cat.themes.insert(
        DecorTheme::try_from("nature".to_owned()).unwrap(),
        "Nature".into(),
    );
    assert_eq!(
        read(&updated, &cat).private()["valeurs"]["theme_decor"],
        "nature"
    );
    cat.themes.clear();
    assert!(read(&updated, &cat).private()["valeurs"]["theme_decor"].is_null());
}

#[test]
fn a_new_revision_covers_the_exact_document_the_active_catalog_generation_and_images() {
    let source = legacy();
    let mut cat = catalog();
    let old = read(&source, &cat);
    let revision = old.private()["revision"].clone();
    let patch = request(json!({"revision":revision,"valeurs":values()}));
    let other = [b"# autre\n".as_slice(), &source].concat();
    assert!(matches!(
        read(&other, &cat).change(&patch, &cat),
        Err(Refusal::Conflict)
    ));
    for i in 0..4 {
        cat = catalog();
        match i {
            0 => cat.generation += 1,
            1 => {
                cat.active.remove("ram");
            }
            2 => cat.images[1] += 1,
            _ => cat.themes.clear(),
        }
        assert!(matches!(
            read(&source, &cat).change(&patch, &cat),
            Err(Refusal::Conflict)
        ));
        assert!(matches!(old.change(&patch, &cat), Err(Refusal::Conflict)));
    }
}

#[test]
fn a_move_persists_both_arrays_and_never_touches_clock_or_a_reserved_slot() {
    let source = legacy();
    let cat = catalog();
    let current = read(&source, &cat);
    let old = current.private();
    let mut positions = old["positions"].as_array().unwrap().clone();
    let rev = &old["revision"];
    for (a, b) in [(0, 1), (18, 1)] {
        positions.swap(a, b);
        let invalid = json!({"positions":positions,"libres":old["libres"],"revision":rev});
        assert!(matches!(
            current.change(&request(invalid), &cat),
            Err(Refusal::Invalid)
        ));
        positions.swap(a, b);
    }
    positions.swap(1, 6);
    let mut input = values();
    input["theme_decor"] = json!("nuit");
    let both =
        json!({"positions":positions,"libres":[1,9,14,28,32],"revision":rev,"valeurs":input});
    let next = current.change(&request(both), &cat).unwrap();
    let stored = read(&next, &cat).private();
    for key in [
        "titre",
        "theme",
        "fond",
        "accent",
        "flou_px",
        "espacement_px",
    ] {
        input[key] = old["valeurs"][key].clone();
    }
    assert_eq!(stored["valeurs"], input);
    assert_eq!(stored["libres"], json!([1, 9, 14, 28, 32]));
    assert_eq!(stored["positions"][6], "ram");
    let swap = json!({"positions":positions,"libres":[9,1,14,28,32],"revision":stored["revision"]});
    let reordered = current.change(&request(swap.clone()), &cat);
    assert!(matches!(reordered, Err(Refusal::Conflict)));
    let updated = read(&next, &cat).change(&request(swap), &cat).unwrap();
    assert_eq!(
        read(&updated, &cat).private()["libres"],
        json!([9, 1, 14, 28, 32])
    );
}

#[test]
fn patch_rejects_partial_ambiguous_or_unrelated_changes() {
    let cat = catalog();
    let view = read(&legacy(), &cat);
    let before = view.private();
    let rev = &before["revision"];
    for mut bad in [
        json!({}),
        json!({"valeurs":null}),
        json!({"valeurs":[true,"fixe","carbone"]}),
        json!({"positions":before["positions"]}),
        json!({"libres":before["libres"]}),
        json!({"valeurs":values(),"modules":[]}),
        json!({"valeurs":values(),"libres":null}),
    ] {
        bad["revision"] = rev.clone();
        assert!(matches!(
            view.change(&request(bad), &cat),
            Err(Refusal::Invalid)
        ));
    }
    for (name, value) in [
        ("animations", json!("true")),
        ("matiere_fond", json!("xyz")),
        ("animation_fond", json!("absent")),
        ("couleur_lueur", Value::Null),
        ("theme_decor", json!("inconnu")),
        ("theme_decor", Value::Null),
        ("canaux", json!([])),
        ("fond", json!("url(https://example.invalid/)")),
        ("accent", json!("#FAZB12")),
        ("accent", json!("#ffffff00")),
        ("accent", Value::Null),
        ("flou_px", json!(65)),
        ("flou_px", json!("0")),
        ("espacement_px", json!(-1)),
        ("espacement_px", json!(2.5)),
        ("espacement_px", json!(65)),
        ("image_fond", json!("essai.png")),
    ] {
        let mut bad = values();
        bad[name] = value;
        let body = request(json!({"revision":rev,"valeurs":bad}));
        assert!(matches!(view.change(&body, &cat), Err(Refusal::Invalid)));
    }
    let valid = values();
    let duplicate = format!(r#"{{"revision":{rev},"revision":{rev},"valeurs":{valid}}}"#);
    let nested = format!(
        r#"{{"revision":{rev},"valeurs":{{"animations":true,"animations":false,"animation_fond":"fixe","matiere_fond":"carbone"}}}}"#
    );
    for body in [
        duplicate,
        nested,
        format!("[{rev},{valid}]"),
        " ".repeat(2049),
    ] {
        assert!(matches!(
            view.change(body.as_bytes(), &cat),
            Err(Refusal::Invalid)
        ));
    }
    assert_eq!(view.private(), before);
}

#[test]
fn monitoring_sky_preserves_private_owners_and_locked_positions() {
    let mut catalog = catalog();
    catalog
        .active
        .extend(["cpu".to_owned(), "storage".to_owned()]);
    catalog.monitoring = true;
    let view = read(EXAMPLE.as_bytes(), &catalog);
    let public = view.public_positions();
    let slots = public["positions"].as_array().unwrap();
    assert_eq!(slots.len(), 37);
    assert_eq!(slots[18], "clock");
    assert_eq!(slots[0], "cpu");
    assert_eq!(slots[1], "sun");
    assert_eq!(slots[2], Value::Null);
    assert_eq!(slots[6], "moon");
    assert_eq!(slots[9], "tonight");
    assert_eq!(slots[14], "date");
    assert!(view.private()["positions"][14].is_null());
    assert!(public.get("libres").is_none());
    let mut old = view.settings.clone();
    assert_eq!(old.grid().unwrap().positions()[1], Some("ram"));
    old.positions.as_mut().unwrap().swap(1, 6);
    old.libres.as_mut().unwrap()[0] = 1;
    old.libres.as_mut().unwrap().swap(2, 3);
    let updated = read(&normalized(&old).unwrap(), &catalog);
    let changed = updated.public_positions();
    assert_eq!(changed["positions"][6], "sun");
    assert_eq!(changed["positions"][1], "moon");
    assert_eq!(changed["positions"][28], "date");
    assert!(changed["positions"][14].is_null());
    assert!(updated.private()["positions"][28].is_null());
    assert_eq!(updated.settings.grid().unwrap().positions()[6], Some("ram"));
}
