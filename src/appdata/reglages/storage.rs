//! Le document privé est l'unique point de décision. Le service possède le
//! verrou logique du catalogue, a déjà authentifié la demande et recontrôle
//! l'autorisation après la préparation. Aucun affichage ou renvoi du YAML.
use super::{Catalog, Refusal, View};
use crate::{
    appdata::{read_once, seed, validate},
    files,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const ORIGINAL: &str = ".reglages-original.yaml";
const PREVIOUS: &str = ".reglages-precedent.yaml";

fn same(path: &Path, file: &File) -> bool {
    let (Ok(a), Ok(b)) = (path.symlink_metadata(), file.metadata()) else {
        return false;
    };
    a.is_file() && a.nlink() == 1 && (a.dev(), a.ino()) == (b.dev(), b.ino())
}

fn private(path: &Path, owner: u32) -> Result<Vec<u8>, Refusal> {
    let meta = path.symlink_metadata().map_err(|_| Refusal::Unavailable)?;
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o777 != 0o600 || meta.nlink() != 1 {
        return Err(Refusal::Unavailable);
    }
    read_once(path).map_err(|_| Refusal::Unavailable)
}

fn check_backup(path: &Path, owner: u32) -> Result<(), Refusal> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => validate(&private(path, owner)?)
            .map(|_| ())
            .map_err(|_| Refusal::Unavailable),
    }
}

/// Toute erreur après l'échange impose une relecture. Ne jamais répéter
/// automatiquement la requête si l'état de la transaction est incertain.
pub(super) fn save<T>(
    root: &Path,
    catalog: &Catalog,
    key: &[u8; 32],
    body: &[u8],
    recheck: impl FnOnce() -> Result<T, Refusal>,
) -> Result<(T, View), Refusal> {
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_NONBLOCK)
        .open(root)
        .map_err(|_| Refusal::Unavailable)?;
    let meta = dir.metadata().map_err(|_| Refusal::Unavailable)?;
    if meta.mode() & 0o077 != 0 {
        return Err(Refusal::Unavailable);
    }
    let owner = meta.uid();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join(".reglages.lock"))
        .map_err(|_| Refusal::Unavailable)?;
    let stat = lock.metadata().map_err(|_| Refusal::Unavailable)?;
    if !stat.is_file() || stat.nlink() != 1 || stat.uid() != owner || stat.mode() & 0o077 != 0 {
        return Err(Refusal::Unavailable);
    }
    lock.try_lock().map_err(|_| Refusal::Conflict)?;
    // Un arrêt a pu avoir lieu de part ou d'autre de l'échange. Le fichier
    // de travail peut donc contenir la seule copie intacte du prédécesseur.
    // Ne jamais l'effacer ni déduire qu'une reprise est sans risque.
    for entry in fs::read_dir(root).map_err(|_| Refusal::Unavailable)? {
        let name = entry.map_err(|_| Refusal::Unavailable)?.file_name();
        if name.as_encoded_bytes().starts_with(b".edition.") {
            return Err(Refusal::Uncertain);
        }
    }
    let live = root.join("config.yaml");
    let original = root.join(ORIGINAL);
    let previous = root.join(PREVIOUS);
    let bytes = private(&live, owner)?;
    let view = View::current(&bytes, catalog, key)?;
    let next = view.change(body, catalog)?;
    check_backup(&original, owner)?;
    check_backup(&previous, owner)?;
    if next == bytes {
        let permit = recheck()?;
        if private(&live, owner)? != bytes || !same(&root.join(".reglages.lock"), &lock) {
            return Err(Refusal::Conflict);
        }
        return Ok((permit, view));
    }
    // La réponse sera celle du document vérifié, même si le propriétaire
    // le remplace à nouveau juste après la libération du verrou.
    let saved = View::read(&next, catalog, key)?;

    let path = files::temporary(root, "edition").map_err(|_| Refusal::Unavailable)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| Refusal::Unavailable)?;
    let result = (|| {
        file.write_all(&next)
            .and_then(|_| file.sync_all())
            .map_err(|_| Refusal::Unavailable)?;
        if !same(&path, &file) || private(&path, owner)? != next {
            return Err(Refusal::Unavailable);
        }
        let permission = recheck()?;
        if private(&live, owner)? != bytes
            || !same(&path, &file)
            || !same(&root.join(".reglages.lock"), &lock)
        {
            return Err(Refusal::Conflict);
        }
        // L'ancien fichier reste récupérable même en cas d'arrêt juste après
        // le changement de nom. Pas de repli sur un effacement suivi d'écriture.
        files::exchange(&path, &live).map_err(|_| Refusal::Unavailable)?;
        if !same(&live, &file) {
            return Err(Refusal::Uncertain);
        }
        if private(&path, owner).as_deref() != Ok(bytes.as_slice()) {
            if same(&live, &file) && files::exchange(&path, &live).is_ok() && same(&path, &file) {
                dir.sync_all().map_err(|_| Refusal::Uncertain)?;
                return Err(Refusal::Conflict);
            }
            return Err(Refusal::Uncertain);
        }
        dir.sync_all().map_err(|_| Refusal::Uncertain)?;
        if !original.try_exists().map_err(|_| Refusal::Uncertain)? {
            seed(&original, &bytes).map_err(|_| Refusal::Uncertain)?;
            if private(&original, owner).as_deref() != Ok(bytes.as_slice()) {
                return Err(Refusal::Uncertain);
            }
        }
        fs::rename(&path, &previous).map_err(|_| Refusal::Uncertain)?;
        dir.sync_all().map_err(|_| Refusal::Uncertain)?;
        if private(&live, owner).as_deref() != Ok(next.as_slice()) {
            return Err(Refusal::Uncertain);
        }
        Ok((permission, saved))
    })();
    // Seul le fichier de travail qui nous appartient peut être retiré. En
    // cas d'incertitude l'éventuel prédécesseur complet reste sur le disque.
    if same(&path, &file) && !matches!(result, Err(Refusal::Uncertain)) {
        let _ = fs::remove_file(&path);
    }
    result
}

#[cfg(test)]
mod tests;
