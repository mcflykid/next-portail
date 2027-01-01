use super::super::tests::legacy;
use super::*;
use crate::appdata::{normalized, validate};
use crate::settings::EXAMPLE;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[test]
fn public_order_survives_a_reservation_and_only_installed_active_images_are_served() {
    let root = tempfile::tempdir().unwrap();
    let mut packs = Collections::default();
    let site = Path::new("site").canonicalize().unwrap();
    packs.refresh_with_defaults(&root.path().canonicalize().unwrap(), &site);
    let initial = validate(EXAMPLE.as_bytes()).unwrap();
    let active = initial
        .grid()
        .unwrap()
        .positions()
        .iter()
        .flatten()
        .filter(|&&id| id != "github")
        .map(|id| id.to_string())
        .collect::<BTreeSet<_>>();
    let catalog = Catalog::capture(active, 1, &packs);
    let current = View::read(EXAMPLE.as_bytes(), &catalog, &[8; 32]).unwrap();
    assert_eq!(current.public_positions()["positions"][31], Value::Null);
    assert_eq!(current.public_links().as_array().unwrap().len(), 0);
    let (body, tag) = current.public_grid(&packs);
    let mut expected = Sha256::new();
    expected.update(&body);
    for (index, rank) in [1, 2, 3, 4, 6, 5].into_iter().enumerate() {
        let path = format!("/decors/espace/{:02}.webp", index + 1);
        let received = current.decor(&packs, &path).unwrap();
        assert!(received == packs.image(&DecorTheme::default(), rank).unwrap());
        expected.update(Sha256::digest(received));
    }
    assert_eq!(tag, format!("{:x}", expected.finalize()));
    let mut moved = current.settings.clone();
    moved.libres.as_mut().unwrap().swap(0, 1);
    let swapped = View::read(&normalized(&moved).unwrap(), &catalog, &[8; 32]).unwrap();
    let (same_positions, other_tag) = swapped.public_grid(&packs);
    assert_eq!(same_positions, body);
    assert_ne!(other_tag, tag);
    let mut widgets = current.settings.clone();
    widgets.positions.as_mut().unwrap().swap(0, 1);
    let widgets = View::read(&normalized(&widgets).unwrap(), &catalog, &[8; 32]).unwrap();
    let (other_positions, widget_tag) = widgets.public_grid(&packs);
    assert_ne!(other_positions, body);
    assert_ne!(widget_tag, tag);
    for path in [
        "/decors/espace/00.webp",
        "/decors/espace/07.webp",
        "/decors/nature/01.webp",
        "/decors/espace/1.webp",
        "/decors/espace/01.webp?x",
        "/decors/espace/theme.yaml",
        "/themes/espace/01.webp",
        "/decors/espace/01.webp/",
        "/decors/espace/../nature/01.webp",
    ] {
        assert!(current.decor(&packs, path).is_none());
    }
    let source = legacy();
    let old = View::read(&source, &catalog, &[9; 32]).unwrap();
    assert!(old.decor(&packs, "/decors/nature/01.webp").is_some());
    assert!(old.decor(&packs, "/decors/espace/01.webp").is_none());
    assert_eq!(old.public_links()[0]["id"], "settings-2");
    assert_eq!(old.public_links()[0]["url"], "https://example.invalid/aide");
    assert_eq!(
        old.public_links(),
        json!([{"id":"settings-2","nom":"Aide","categorie":"accueil","ordre":1,"url":"https://example.invalid/aide"}])
    );
    assert!(!old.public_links().to_string().contains("smtp"));
    let empty = Collections::default();
    assert!(old.decor(&empty, "/decors/nature/01.webp").is_none());

    // Changer un choix privé et la clé de session, retirer Nature et changer
    // une image d'Espace hors de la plage de six rangs effectivement servis.
    let mut hidden = current.settings.clone();
    hidden.alertes.local_uniquement = !hidden.alertes.local_uniquement;
    let document = normalized(&hidden).unwrap();
    let other = root.path().canonicalize().unwrap().join("site");
    let target = other.join("themes/espace");
    let source = site.join("themes/espace");
    fs::create_dir_all(&target).unwrap();
    fs::copy(source.join("theme.yaml"), target.join("theme.yaml")).unwrap();
    for i in 1..=36 {
        fs::copy(
            source.join(format!("{:02}.webp", i.min(35))),
            target.join(format!("{i:02}.webp")),
        )
        .unwrap();
    }
    packs.refresh_with_defaults(&root.path().canonicalize().unwrap(), &other);
    assert_eq!(packs.names().len(), 1);
    assert_ne!(packs.revision(), catalog.images);
    let only_espace = Catalog::capture(catalog.active, 2, &packs);
    let private = View::read(&document, &only_espace, &[9; 32]).unwrap();
    assert_ne!(current.revision, private.revision);
    assert_eq!(private.public_grid(&packs), (body, tag));
}
