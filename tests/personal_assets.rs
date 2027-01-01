use next_portal::{Context, appdata, engine::Engine, settings::EXAMPLE};
use serde_json::Value;
use std::{fs, path::Path};

fn settings(extra: &str) -> String {
    EXAMPLE
        .replace("  animation_fond: pulse\n", "")
        .replace("  matiere_fond: plastique\n", "")
        .replace("  animations: true\n", &format!("  animations: true\n{extra}"))
        .replace("raccourcis: []", "  - {id: github, categorie: accueil, lien: \"https://example.invalid/\"}\nraccourcis: []")
}

fn read(root: &Path, id: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(format!("modules/{id}/module.json"))).unwrap())
        .unwrap()
}

fn scan(engine: &mut Engine) {
    engine.scan(Path::new("site/modules")).unwrap();
    engine.publish().unwrap();
}

#[test]
fn config_keeps_the_old_color_and_defaults_unknown_backgrounds_to_pulse() {
    for (given, want) in [
        ("", "pulse"),
        ("fixe", "fixe"),
        ("balayage", "balayage"),
        ("balayage_libre", "balayage_libre"),
        ("balayagelibre", "pulse"),
        ("futur", "pulse"),
        ("true", "pulse"),
    ] {
        let line = if given.is_empty() {
            String::new()
        } else {
            format!("  animation_fond: {given}\n")
        };
        let cfg = appdata::validate(settings(&line).as_bytes()).unwrap();
        let data = serde_json::to_value(&cfg.apparence).unwrap();
        assert_eq!(data["fond"], "#101522");
        assert_eq!(data["animation_fond"], want, "{given}");
        assert!(appdata::validate(cfg.to_yaml().unwrap().as_bytes()).unwrap() == cfg);
    }
    for bad in [
        "../secret.png",
        "/a.jpg",
        "a.svg",
        "clé.png",
        "a.gif",
        "a%00.webp",
    ] {
        assert!(
            appdata::validate(settings(&format!("  image_fond: \"{bad}\"\n")).as_bytes()).is_err()
        );
    }
}

#[test]
fn background_material_normalizes_old_and_unknown_values_without_changing_other_choices() {
    for (given, want) in [
        ("", "plastique"),
        ("plastique", "plastique"),
        ("metal_brosse", "metal_brosse"),
        ("metal_texture", "metal_texture"),
        ("carbone", "carbone"),
        ("Carbone", "plastique"),
        ("Metal_Brosse", "plastique"),
        ("inconnu-prive", "plastique"),
        ("true", "plastique"),
        ("42", "plastique"),
        ("null", "plastique"),
        ("[metal_brosse]", "plastique"),
        ("{nom: metal_texture}", "plastique"),
    ] {
        let mut extra = String::from("  animation_fond: fixe\n  image_fond: prive.png\n");
        if !given.is_empty() {
            extra.push_str(&format!("  matiere_fond: {given}\n"));
        }
        let cfg = appdata::validate(settings(&extra).as_bytes()).unwrap();
        let data = serde_json::to_value(&cfg.apparence).unwrap();
        assert_eq!(data["matiere_fond"], want, "{given}");
        assert_eq!(data["animation_fond"], "fixe");
        assert_eq!(data["image_fond"], "prive.png");
        assert!(appdata::validate(cfg.to_yaml().unwrap().as_bytes()).unwrap() == cfg);
    }
}

#[test]
fn only_valid_active_art_reaches_the_generation_and_removal_restores_builtin() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("appdata");
    let out = dir.path().join("out");
    let live = out.join("current");
    let icons = app.join("icons");
    let wallpapers = app.join("backgrounds");
    fs::create_dir_all(&icons).unwrap();
    fs::create_dir(&wallpapers).unwrap();
    let yaml = settings(
        "  image_fond: confidentiel.png\n  animation_fond: balayage\n  matiere_fond: metal_brosse\n",
    );
    let file = app.join("config.yaml");
    fs::write(&file, &yaml).unwrap();
    let mut engine = Engine::managed(Context::offline(), &out, &app).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(Path::new("site/modules")).unwrap();
    let builtin = read(&live, "github");
    let logo = live.join("modules/github/github.svg");
    let original = fs::read(&logo).unwrap();
    let absent = read(&live, "clock");
    assert_eq!(
        absent["interface"]["apparence"]["animation_fond"],
        "balayage"
    );
    assert_eq!(
        absent["interface"]["apparence"]["matiere_fond"],
        "metal_brosse"
    );
    assert!(!absent.to_string().contains("confidentiel"));
    assert!(absent.get("background").is_none());
    let icon = icons.join("github.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="13" fill="red"/></svg>"#;
    fs::write(&icon, svg).unwrap();
    fs::write(icons.join("plex.svg"), svg).unwrap();
    let unused = icons.join("clock.svg");
    fs::write(&unused, svg).unwrap();
    let wallpaper = wallpapers.join("confidentiel.png");
    image::RgbImage::new(8, 8).save(&wallpaper).unwrap();
    scan(&mut engine);
    let custom = read(&live, "github");
    let clock = read(&live, "clock");
    assert_eq!(custom["icon"], builtin["icon"]);
    assert_eq!(
        clock["interface"]["apparence"],
        absent["interface"]["apparence"]
    );
    assert!(!clock.to_string().contains("confidentiel"));
    assert!(clock.get("customIcon").is_none());
    assert!(
        fs::read_dir(live.join("modules/clock"))
            .unwrap()
            .all(|entry| {
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("custom-")
            })
    );
    assert_ne!(custom["revision"], builtin["revision"]);
    let public_logo = live
        .join("modules/github")
        .join(custom["customIcon"].as_str().unwrap());
    let bg = live
        .join("modules/clock")
        .join(clock["background"].as_str().unwrap());
    assert!(public_logo.is_file() && bg.is_file());
    assert_ne!(fs::read(&public_logo).unwrap(), original);
    assert!(!live.join("modules/plex").exists());
    let carbon = yaml
        .replace("metal_brosse", "carbone")
        .replace("balayage", "balayage_libre");
    fs::write(&file, carbon).unwrap();
    scan(&mut engine);
    let changed = read(&live, "clock");
    let appearance = &changed["interface"]["apparence"];
    assert_eq!(appearance["matiere_fond"], "carbone");
    assert_eq!(appearance["animation_fond"], "balayage_libre");
    assert_eq!(changed["background"], clock["background"]);
    assert!(bg.is_file());
    assert!(!changed.to_string().contains("confidentiel"));
    fs::write(&file, &yaml).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "clock"), clock);
    fs::write(&icon, svg.replace("red", "blue")).unwrap();
    scan(&mut engine);
    let updated = read(&live, "github");
    assert_ne!(custom["customIcon"], updated["customIcon"]);
    assert!(!public_logo.exists());
    fs::write(&icon, r#"<svg><script>alert('sentinel')</script></svg>"#).unwrap();
    fs::remove_file(&wallpaper).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "github"), builtin);
    assert_eq!(read(&live, "clock"), absent);
    assert!(!bg.exists());
    assert_eq!(fs::read_to_string(&unused).unwrap(), svg);
    fs::write(&icon, svg).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "github"), custom);
    fs::remove_file(&icon).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "github"), builtin);
    assert_eq!(fs::read(&logo).unwrap(), original);
    fs::write(&icon, svg).unwrap();
    fs::write(
        &file,
        yaml.replace("id: github,", "id: github, afficher: false,"),
    )
    .unwrap();
    scan(&mut engine);
    assert!(!live.join("modules/github").exists());
    assert_eq!(fs::read_to_string(&icon).unwrap(), svg);
    fs::write(&file, yaml).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "github"), custom);
    fs::write(&file, settings("  matiere_fond: {nom: confidentiel}\n")).unwrap();
    scan(&mut engine);
    let fallback = read(&live, "clock");
    assert_eq!(
        fallback["interface"]["apparence"]["matiere_fond"],
        "plastique"
    );
    assert!(!fallback.to_string().contains("confidentiel"));
}

#[test]
fn portal_logo_defaults_to_next_and_personal_files_remain_revocable() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("appdata");
    let out = dir.path().join("out");
    let live = out.join("current");
    fs::create_dir(&app).unwrap();
    fs::write(app.join("config.yaml"), settings("")).unwrap();
    let mut engine = Engine::managed(Context::offline(), &out, &app).unwrap();
    engine.install(Path::new("site")).unwrap();
    engine.once(Path::new("site/modules")).unwrap();
    let initial = read(&live, "clock");
    assert_eq!(initial["brand"], "next");
    assert!(!app.join("logo.next").exists());
    let marker = app.join("logo.next");
    fs::write(&marker, "next-portail\n").unwrap();
    scan(&mut engine);
    let animated = read(&live, "clock");
    assert_eq!(animated["brand"], "next");
    let catalog = fs::read_to_string(live.join("portal/modules.txt")).unwrap();
    let encoded = catalog
        .lines()
        .find_map(|line| line.strip_prefix("clock "))
        .unwrap();
    let projected: Value = serde_json::from_slice(&STANDARD.decode(encoded).unwrap()).unwrap();
    assert_eq!(projected, animated);
    assert_eq!(animated, initial);
    let png = app.join("logo.png");
    let webp = app.join("logo.webp");
    image::RgbImage::new(8, 8).save(&png).unwrap();
    let mut bytes = fs::read(&png).unwrap();
    bytes.extend_from_slice(b"metadata-private");
    fs::write(&png, bytes).unwrap();
    scan(&mut engine);
    let custom = read(&live, "clock");
    let brand = custom["brand"].as_str().unwrap();
    assert!(brand.starts_with("logo-") && brand.ends_with(".png") && brand.len() == 25);
    let public = live.join("modules/clock").join(brand);
    assert!(
        !fs::read(&public)
            .unwrap()
            .windows(16)
            .any(|s| s == b"metadata-private")
    );
    assert_eq!(initial["interface"], custom["interface"]);
    image::RgbImage::new(7, 7).save(&webp).unwrap();
    scan(&mut engine);
    let second = read(&live, "clock");
    let path = live
        .join("modules/clock")
        .join(second["brand"].as_str().unwrap());
    assert_eq!(image::image_dimensions(&path).unwrap(), (7, 7));
    assert!(!public.exists());
    fs::remove_file(&webp).unwrap();
    fs::write(&png, b"false-png").unwrap();
    scan(&mut engine);
    assert!(!path.exists());
    let neutral = read(&live, "clock");
    assert!(neutral.get("brand").is_none());
    assert_ne!(neutral["revision"], initial["revision"]);
    fs::remove_file(&png).unwrap();
    fs::write(&marker, b"unrecognized").unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "clock"), neutral);
    let private = app.join("private.png");
    image::RgbImage::new(8, 8).save(&private).unwrap();
    symlink(&private, &png).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "clock"), neutral);
    fs::remove_file(&png).unwrap();
    fs::hard_link(&private, &png).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "clock"), neutral);
    fs::remove_file(&png).unwrap();
    fs::remove_file(&marker).unwrap();
    scan(&mut engine);
    assert_eq!(read(&live, "clock"), initial);
}
