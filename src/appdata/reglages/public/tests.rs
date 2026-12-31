use super::super::tests::legacy;
use super::*;
use crate::appdata::validate;
use crate::settings::EXAMPLE;
use std::collections::BTreeSet;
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
    for (index, rank) in [1, 2, 3, 4, 6, 5].into_iter().enumerate() {
        let path = format!("/decors/espace/{:02}.webp", index + 1);
        let received = current.decor(&packs, &path).unwrap();
        assert!(received == packs.image(&DecorTheme::default(), rank).unwrap());
    }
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
}
