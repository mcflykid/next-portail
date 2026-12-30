// Les processus enfants ont leur propre environnement. Les séparer des tests
// de reprise évite de transmettre brièvement un verrou détenu par un autre test.
use next_portal::{Context, engine::Engine};
use serde_json::json;
use std::fs;

fn isolated(env: &[(&str, &str)]) -> Option<String> {
    if std::env::var_os("NEXT_CATALOG_CHILD").is_some() {
        return None;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--nocapture",
        ])
        .env_clear()
        .env("NEXT_CATALOG_CHILD", "1")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let diagnostics = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{diagnostics}");
    Some(diagnostics)
}

#[test]
fn incomplete_folder_retires_module_and_warns_once_until_restored() {
    if let Some(diagnostics) = isolated(&[]) {
        assert_eq!(diagnostics.lines().count(), 2);
        assert!(diagnostics.lines().all(|s| s.contains("module.json")));
        assert!(!diagnostics.contains("hidden-example"));
        return;
    }

    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let id = "hidden-example";
    let dir = root.path().join(id);
    fs::create_dir(&dir).unwrap();
    let manifest = dir.join("module.json");
    fs::write(&manifest, "{}").unwrap();
    let public = out.path().join("modules").join(id);
    let mut engine = Engine::open(Context::offline(), out.path()).unwrap();
    for replacement in ["module.tmp", "Module.JSON"] {
        engine.scan(root.path()).unwrap();
        assert!(public.is_dir());
        fs::rename(&manifest, dir.join(replacement)).unwrap();
        for _ in 0..2 {
            engine.scan(root.path()).unwrap();
            assert!(!public.exists());
        }
        fs::rename(dir.join(replacement), &manifest).unwrap();
    }
    engine.scan(root.path()).unwrap();
    assert!(public.is_dir());
    fs::rename(dir, root.path().join("_removed")).unwrap();
    engine.scan(root.path()).unwrap();
    assert!(!public.exists());
}

#[test]
fn cached_posters_require_their_provider_credentials() {
    if isolated(&[
        ("NEXT_RADARR_URL", "https://example.invalid/"),
        ("NEXT_SONARR_URL", "https://example.invalid/"),
        ("SONARR_API", "test"),
    ])
    .is_some()
    {
        return;
    }
    let ctx = Context::network().budget(0);
    for app in ["radarr", "sonarr"] {
        ctx.cache_put(&format!("media_poster:{app}:7"), json!("cached"), 600);
    }
    assert_eq!(next_portal::modules::art::poster(&ctx, "radarr", "7"), None);
    assert_eq!(
        next_portal::modules::art::poster(&ctx, "sonarr", "7").as_deref(),
        Some("cached")
    );
}

#[test]
fn calendar_scope_excludes_a_provider_without_api_access_after_restart() {
    // Deux raccourcis restent actifs, mais une seule API reste autorisée.
    // Ne lancer aucun lecteur réseau.
    if isolated(&[
        ("PORTAL_MODULES", "radarr,sonarr,releases"),
        ("NEXT_RADARR_URL", "https://example.invalid/"),
        ("NEXT_SONARR_URL", "https://example.invalid/"),
        ("NEXT_LINK_RADARR", "https://example.invalid/films"),
        ("NEXT_LINK_SONARR", "https://example.invalid/series"),
        ("SONARR_API", "test"),
    ])
    .is_some()
    {
        return;
    }

    use sha2::{Digest, Sha256};
    let root = tempfile::tempdir().unwrap();
    for id in ["releases", "radarr", "sonarr"] {
        let dir = root.path().join(id);
        fs::create_dir(&dir).unwrap();
        let spec = if id == "releases" {
            json!({"sources":["releases"]})
        } else {
            fs::write(dir.join("app.svg"), "icon").unwrap();
            json!({"name":"Application","access":"server","url":"https://example.invalid/","icon":"app.svg"})
        };
        fs::write(dir.join("module.json"), spec.to_string()).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    let ctx = Context::network();
    let stamp = ctx.now();
    drop(Engine::open(ctx, out.path()).unwrap());
    let sheet = out.path().join("details-releases.json");
    let bytes = br#"[["2026-01-15","Film","Ancien",null]]"#;
    let previous = json!({
        "catalogScopes":{"releases":[true,true]},
        "observed":{"releases":stamp},
        "releases":{"count":1},
        "versions":{"releases":&format!("{:x}", Sha256::digest(bytes))[..20]}
    });
    fs::write(&sheet, bytes).unwrap();
    fs::write(out.path().join("cadrans.json"), previous.to_string()).unwrap();
    let mut engine = Engine::open(Context::network(), out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let data = engine.publish().unwrap();
    assert!(data["releases"].is_null());
    assert!(!sheet.exists());
    assert_eq!(data["catalogScopes"]["releases"], json!([false, true]));
}
