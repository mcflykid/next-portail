//! Chargement atomique de l’unique document privé.
use crate::{
    Context, Result, files,
    modules::DISTRIBUTION,
    settings::{BookOrbit, Diagnostic, EXAMPLE, MAX_BYTES, Module, Settings},
    state::State,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

fn invalid(field: &'static str, code: &'static str) -> Diagnostic {
    Diagnostic {
        field,
        code,
        line: None,
    }
}

pub fn validate(bytes: &[u8]) -> std::result::Result<Settings, Diagnostic> {
    let ids = DISTRIBUTION
        .iter()
        .map(|(id, _)| (*id).to_owned())
        .collect();
    let settings = Settings::parse(bytes, &ids)?;
    for item in &settings.modules {
        if let Some((_, link)) = DISTRIBUTION.iter().find(|(id, _)| *id == item.id)
            && *link != item.lien.is_some()
        {
            return Err(invalid("lien", "lien incohérent pour le module"));
        }
    }
    Ok(settings)
}

fn defaults(ctx: &Context) -> std::result::Result<Vec<u8>, Diagnostic> {
    let mut defaults = validate(EXAMPLE.as_bytes())?;
    let legacy: BTreeSet<String> = if ctx.simulated() {
        DISTRIBUTION
            .iter()
            .filter(|(name, _)| *name != "alerts")
            .map(|(name, _)| (*name).into())
            .collect()
    } else {
        std::env::var("PORTAL_MODULES")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    if legacy
        .iter()
        .any(|id| !DISTRIBUTION.iter().any(|(key, _)| key == id))
    {
        return Err(invalid("modules", "module historique inconnu"));
    }
    for &(id, link) in DISTRIBUTION {
        let suffix = id.to_ascii_uppercase().replace('-', "_");
        if !ctx.simulated()
            && let Ok(value) = ctx.env(&format!("NEXT_REFRESH_{suffix}"))
        {
            let period = value
                .parse()
                .map_err(|_| invalid("collectes", "ancienne durée invalide"))?;
            defaults.collectes.insert(id.into(), period);
        }
        if !legacy.contains(id) || matches!(id, "clock" | "weather" | "additions") {
            continue;
        }
        let mut item = Module::new(id);
        if link {
            item.lien = Some(if ctx.simulated() {
                format!("https://{id}.example.invalid/")
            } else {
                ctx.env(&format!("NEXT_LINK_{suffix}"))
                    .map_err(|_| invalid("lien", "lien historique absent"))?
            });
        }
        defaults.modules.push(item);
    }
    if ctx.simulated() {
        defaults.bookorbit = Some(BookOrbit {
            bd: Some(4),
            comics: Some(2),
            livres: Some(3),
            manga: Some(1),
        });
    }
    let bytes = defaults.to_yaml()?.into_bytes();
    validate(&bytes)?;
    Ok(bytes)
}

fn seed(path: &Path, bytes: &[u8]) -> Result<()> {
    // Un nom privé distinct survit à la réutilisation d’un PID Docker. Le
    // renommage exclusif protège aussi le fichier qu’un éditeur vient de créer.
    let root = path.parent().ok_or("configuration")?;
    let candidate = files::temporary(root, "initial")?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&candidate)
        .map_err(|_| "configuration")?;
    let write = file.write_all(bytes).and_then(|_| file.sync_all());
    if write.is_err() {
        let _ = fs::remove_file(candidate);
        return Err("configuration");
    }
    let disk = candidate.symlink_metadata().map_err(|_| "configuration")?;
    let held = file.metadata().map_err(|_| "configuration")?;
    if !disk.is_file() || disk.nlink() != 1 || disk.dev() != held.dev() || disk.ino() != held.ino()
    {
        return Err("configuration");
    }
    match files::publish_new(&candidate, path) {
        Ok(()) => fs::File::open(root)
            .and_then(|dir| dir.sync_all())
            .map_err(|_| "configuration"),
        Err(e) => {
            fs::remove_file(candidate).map_err(|_| "configuration")?;
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Ok(())
            } else {
                Err("configuration")
            }
        }
    }
}

fn read_once(path: &Path) -> std::result::Result<Vec<u8>, Diagnostic> {
    let error = || invalid("document", "lecture impossible");
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| error())?;
    let before = file.metadata().map_err(|_| error())?;
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o444 == 0
        || before.len() > MAX_BYTES as u64
    {
        return Err(error());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error())?;
    let after = path.symlink_metadata().map_err(|_| error())?;
    if files::identity(&before) != files::identity(&after)
        || after.len() != bytes.len() as u64
        || !after.is_file()
    {
        return Err(invalid("document", "écriture en cours"));
    }
    Ok(bytes)
}

/// Le même parseur que la collecte, sans création d’état ni ouverture réseau.
pub fn check(path: &Path) -> Result<()> {
    let start = Instant::now();
    read_once(path)
        .and_then(|bytes| checked(&bytes))
        .map_err(|error| {
            log(start, Some(&error), 1);
            "configuration"
        })?;
    Ok(())
}

pub(crate) struct Configuration {
    path: PathBuf,
    fingerprint: Option<[u8; 32]>,
    pub settings: Arc<Settings>,
    pub normalized: Vec<u8>,
    failed: bool,
    sequence: u64,
}

fn log(start: Instant, error: Option<&Diagnostic>, sequence: u64) {
    // Les seules chaînes dynamiques viennent de la liste de diagnostics contrôlés.
    eprintln!(
        "{}",
        json!({"time":jiff::Timestamp::now().to_string(),
        "level":if error.is_some(){"warn"}else{"info"},
        "component":"configuration","operation":"lecture","correlation":sequence,
        "duration_ms":start.elapsed().as_millis(),"result":error.map_or("appliquée",|e|e.code),
        "field":error.map(|e|e.field),"line":error.and_then(|e|e.line)})
    );
}

fn checked(bytes: &[u8]) -> std::result::Result<(Settings, Vec<u8>), Diagnostic> {
    let settings = validate(bytes)?;
    let canonical = normalized(&settings)
        .map_err(|_| invalid("document", "configuration non reproductible"))?;
    Ok((settings, canonical))
}

fn normalized(settings: &Settings) -> Result<Vec<u8>> {
    let yaml = serde_saphyr::to_string(settings).map_err(|_| "configuration")?;
    let raw = format!("{}\n...\n", yaml.trim_end()).into_bytes();
    if validate(&raw).ok().as_ref() != Some(settings) {
        return Err("configuration");
    }
    Ok(raw)
}

impl Configuration {
    pub fn open(root: &Path, state: &State, ctx: &Context) -> Result<Self> {
        let start = Instant::now();
        let path = root.join("config.yaml");
        let previous = state.configuration()?;
        if path
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            && previous.is_none()
        {
            let bytes = defaults(ctx).map_err(|e| {
                log(start, Some(&e), 1);
                "configuration"
            })?;
            seed(&path, &bytes)?;
        }
        let read = read_once(&path);
        let fingerprint = read.as_ref().ok().map(|v| Sha256::digest(v).into());
        let ((settings, normalized), failed) = match read.and_then(|v| checked(&v)) {
            Ok(settings) => {
                log(start, None, 1);
                (settings, false)
            }
            Err(error) => {
                log(start, Some(&error), 1);
                let fallback = previous.as_deref().ok_or("configuration")?;
                (checked(fallback).map_err(|_| "configuration")?, true)
            }
        };
        Ok(Self {
            path,
            fingerprint,
            settings: Arc::new(settings),
            normalized,
            failed,
            sequence: 1,
        })
    }

    pub fn reload(&mut self) -> bool {
        let start = Instant::now();
        let read = read_once(&self.path);
        let hash = read.as_ref().ok().map(|v| Sha256::digest(v).into());
        if self.fingerprint == hash {
            return false;
        }
        self.fingerprint = hash;
        self.sequence = self.sequence.saturating_add(1);
        let latest = read.and_then(|v| checked(&v));
        let (settings, bytes) = match latest {
            Ok(valid) => valid,
            Err(error) => {
                log(start, Some(&error), self.sequence);
                self.failed = true;
                return false;
            }
        };
        if self.failed || settings != *self.settings {
            log(start, None, self.sequence)
        }
        self.failed = false;
        if settings == *self.settings {
            return false;
        }
        self.settings = Arc::new(settings);
        self.normalized = bytes;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_seed_does_not_block_reuse_of_container_pid() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir
            .path()
            .join(format!(".initial-{}.tmp", std::process::id()));
        fs::write(&other, b"interrupted").unwrap();
        let path = dir.path().join("config.yaml");
        seed(&path, b"complete").unwrap();
        assert_eq!(fs::read(other).unwrap(), b"interrupted");
        assert_eq!(read_once(&path).unwrap(), b"complete");
        assert_eq!(path.symlink_metadata().unwrap().nlink(), 1);
        assert_eq!(path.symlink_metadata().unwrap().mode() & 0o777, 0o600);
    }

    #[test]
    fn concurrent_configuration_always_wins_at_first_install() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        fs::write(&path, b"owner").unwrap();
        seed(&path, b"defaults").unwrap();
        assert_eq!(read_once(&path).unwrap(), b"owner");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
