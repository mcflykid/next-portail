use super::collections::Collections;
use crate::settings::grid::DecorTheme;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};

#[test]
fn the_two_supplied_collections_work_on_a_fresh_volume_and_keep_their_order() {
    let source = Path::new("site").canonicalize().unwrap();
    let empty = tempfile::tempdir().unwrap();
    let root = empty.path().canonicalize().unwrap();
    let mut catalog = Collections::default();
    catalog.refresh_with_defaults(&root, &source);
    let initial = catalog.revision();
    assert_eq!(catalog.names().len(), 2);
    assert_eq!(catalog.selected(&DecorTheme::default()), Some("espace"));
    let mut images = BTreeSet::new();
    for slug in ["espace", "nature"] {
        let id = DecorTheme::try_from(slug.to_owned()).unwrap();
        assert_eq!(catalog.selected(&id), Some(slug));
        let folder = source.join("themes").join(slug);
        let yaml = std::fs::read_to_string(folder.join("theme.yaml")).unwrap();
        let order = yaml
            .lines()
            .skip(2)
            .map(|s| s.trim().strip_prefix("- ").unwrap().trim_matches('"'))
            .collect::<Vec<_>>();
        assert_eq!(order.len(), 36);
        for (i, name) in order.iter().enumerate() {
            let bytes = catalog.image(&id, i + 1).unwrap();
            let private = std::fs::read(folder.join(name)).unwrap();
            let decoded = image::load_from_memory(bytes).unwrap().to_rgba8();
            assert_eq!(decoded.dimensions(), (362, 362));
            assert!(
                decoded.as_raw()
                    == image::load_from_memory(&private)
                        .unwrap()
                        .to_rgba8()
                        .as_raw()
            );
            assert!(images.insert(Sha256::digest(bytes)));
        }
        assert!(catalog.image(&id, 0).is_none());
        assert!(catalog.image(&id, 37).is_none());
    }
    assert_eq!(images.len(), 72);
    let addr = catalog.image(&DecorTheme::default(), 1).unwrap().as_ptr();
    catalog.refresh_with_defaults(&root, &source);
    assert_eq!(initial, catalog.revision());
    assert_eq!(
        addr,
        catalog.image(&DecorTheme::default(), 1).unwrap().as_ptr()
    );
    assert_eq!(root.read_dir().unwrap().count(), 0);
}
