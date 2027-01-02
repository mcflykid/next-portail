use std::{fs, process::Command};

fn install(args: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .envs(args.iter().copied())
        .args(["--network", "site"])
        .arg(dir.path())
        .arg("--once")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for stream in [&result.stdout, &result.stderr] {
        assert!(!String::from_utf8_lossy(stream).contains("private-example"));
    }
    let raw = fs::read_to_string(dir.path().join("cadrans.json")).unwrap();
    let index: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert!(index["failures"].as_object().unwrap().is_empty());
    assert!(!raw.contains("private-example"));
    dir
}

#[test]
fn empty_install_is_a_clock() {
    let dir = install(&[]);
    let catalog = fs::read_to_string(dir.path().join("portal/modules.txt")).unwrap();
    assert_eq!(catalog.lines().count(), 2);
    assert!(catalog.contains("\nclock "));
    assert!(!dir.path().join("meteo.json").exists());
}

#[test]
fn unknown_time_zone_must_not_silently_render_as_utc() {
    for zone in ["Etc/Unknown", "Example/Invalid"] {
        let out = tempfile::tempdir().unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_next-portal"))
            .env_clear()
            .env("TZ", zone)
            .args(["--network", "site"])
            .arg(out.path())
            .arg("--once")
            .output()
            .unwrap();
        assert!(!result.status.success(), "{zone}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("TZ invalide"));
        assert!(!out.path().join("index.html").exists());
    }
}

#[test]
fn partial_install_does_not_activate_missing_sources() {
    let dir = install(&[
        (
            "PORTAL_MODULES",
            "clock,github,cpu,ram,storage,raid,plex,bookorbit",
        ),
        ("NEXT_LINK_GITHUB", "https://example.org/"),
        ("NEXT_LINK_PLEX", "https://example.org/?private-example"),
        ("NEXT_LINK_BOOKORBIT", "https://example.org/reader"),
        ("PLEX_API", "private-example"),
        ("NEXT_REFRESH_BOOKORBIT", "120"),
        ("TZ", "UTC"),
    ]);
    let folder = dir.path().join("modules");
    assert!(folder.join("github/github.svg").is_file());
    assert!(!folder.join("plex").exists());
    let catalog = fs::read_to_string(dir.path().join("portal/modules.txt")).unwrap();
    for native in ["cpu", "ram", "storage", "raid"] {
        assert!(!folder.join(native).exists(), "{native}");
        assert!(
            !catalog
                .lines()
                .any(|line| line.starts_with(&format!("{native} ")))
        );
    }
    assert!(folder.join("bookorbit/widget.js").is_file());
    assert!(folder.join("additions/widget.js").is_file());
    assert!(!dir.path().join("nouveautes.json").exists());
    let text = fs::read_to_string(dir.path().join("index.html")).unwrap();
    assert!(text.contains("data-zone=\"UTC\""));
}

#[test]
fn never_reuse_demo_volume_for_live_data() {
    let dir = install(&[]);
    let result = Command::new(env!("CARGO_BIN_EXE_next-portal"))
        .env_clear()
        .args(["--demo", "site"])
        .arg(dir.path())
        .arg("--once")
        .output()
        .unwrap();
    assert!(!result.status.success());
}
