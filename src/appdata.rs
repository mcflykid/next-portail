//! Chargement atomique de l’unique document privé.
use crate::{
    Context, Result, files, journal,
    modules::DISTRIBUTION,
    settings::{BookOrbit, Diagnostic, EXAMPLE, MAX_BYTES, Module, Settings},
    state::State,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub(crate) mod alertes;
pub mod migration;
mod reglages;
pub(crate) mod server;
mod session;
mod transport;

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
            ..Default::default()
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
        .and_then(|bytes| checked(&bytes, false))
        .map_err(|error| {
            journal::configuration(start.elapsed(), Some(&error));
            "configuration"
        })?;
    Ok(())
}

pub(crate) struct Configuration {
    path: PathBuf,
    pub(crate) fingerprint: Option<[u8; 32]>,
    pub settings: Arc<Settings>,
    pub normalized: Vec<u8>,
    pub(crate) failed: bool,
    monitoring: bool,
}

fn checked(bytes: &[u8], monitoring: bool) -> std::result::Result<(Settings, Vec<u8>), Diagnostic> {
    let mut settings = validate(bytes)?;
    let canonical = normalized(&settings)
        .map_err(|_| invalid("document", "configuration non reproductible"))?;
    // Avant la première édition, interpréter les deux cas historiques sans
    // réécrire le YAML ni remplacer sa forme intégrale dans la sauvegarde.
    if settings.positions.is_none() {
        settings = validate(&migration::prepare(bytes)?.candidate)?;
    }
    // La sauvegarde reste complète. Tous les lecteurs du catalogue effectif
    // suivent le même parcours qu'après le retrait d'une entrée facultative.
    if monitoring {
        // Le fichier reste réversible. L’entrée RAID déclare la grappe, même
        // sans permission de lire md. Aucun scan ne peut ajouter cette entrée.
        let category = settings
            .modules
            .iter()
            .find(|m| m.id == "clock")
            .map(|m| m.categorie.clone())
            .unwrap_or_else(|| "accueil".to_owned());
        for id in ["cpu", "ram", "storage", "raid"] {
            if let Some(item) = settings.modules.iter_mut().find(|m| m.id == id) {
                item.afficher = true;
            } else if id != "raid" {
                let mut item = Module::new(id);
                item.categorie = category.clone();
                settings.modules.push(item);
            }
        }
    }
    settings.modules.retain(|module| module.afficher);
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
                journal::configuration(start.elapsed(), Some(&e));
                "configuration"
            })?;
            seed(&path, &bytes)?;
        }
        let read = read_once(&path);
        let fingerprint = read.as_ref().ok().map(|v| Sha256::digest(v).into());
        let monitoring = !ctx.simulated();
        let ((settings, normalized), failed) = match read.and_then(|v| checked(&v, monitoring)) {
            Ok(settings) => {
                journal::configuration(start.elapsed(), None);
                (settings, false)
            }
            Err(error) => {
                journal::configuration(start.elapsed(), Some(&error));
                let fallback = previous.as_deref().ok_or("configuration")?;
                (
                    checked(fallback, monitoring).map_err(|_| "configuration")?,
                    true,
                )
            }
        };
        Ok(Self {
            path,
            fingerprint,
            settings: Arc::new(settings),
            normalized,
            failed,
            monitoring,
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
        let latest = read.and_then(|v| checked(&v, self.monitoring));
        let (settings, bytes) = match latest {
            Ok(valid) => valid,
            Err(error) => {
                journal::configuration(start.elapsed(), Some(&error));
                self.failed = true;
                return false;
            }
        };
        if self.failed || bytes != self.normalized {
            journal::configuration(start.elapsed(), None)
        }
        self.failed = false;
        if bytes == self.normalized {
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
    fn legacy_alerts_are_local_in_memory_while_recovery_keeps_the_complete_source() {
        let source=EXAMPLE.replace("raccourcis: []",concat!(
            "  - {id: alerts, categorie: accueil, afficher: false}\n",
            "  - {id: cpu, categorie: accueil, afficher: false, taille: L}\n",
            "raccourcis: [{id: settings, nom: Aide, categorie: accueil, ordre: 1, url: 'https://example.invalid/aide'}]"
        )).replace("  canaux: []","  canaux: [smtp]");
        let old = validate(source.as_bytes()).unwrap();
        let (active, backup) = checked(source.as_bytes(), false).unwrap();
        assert!(active.alertes.local_uniquement);
        assert!(active.alertes.canaux == old.alertes.canaux);
        assert!(
            active
                .modules
                .iter()
                .any(|m| m.id == "alerts" && m.afficher)
        );
        assert!(!active.modules.iter().any(|m| m.id == "cpu"));
        assert_eq!(active.raccourcis[0].id, "settings-2");
        assert!(validate(&backup).unwrap() == old);
        assert!(!old.alertes.local_uniquement);
        let (again, second) = checked(&backup, false).unwrap();
        assert!(again == active && second == backup);
    }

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
