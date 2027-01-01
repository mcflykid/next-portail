use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(crate) fn temporary(root: &Path, purpose: &str) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "clock")?
        .as_nanos();
    Ok(root.join(format!(
        ".{purpose}.{}.{}.{}",
        std::process::id(),
        stamp,
        NEXT.fetch_add(1, Ordering::Relaxed)
    )))
}

// Ni une destination apparue en concurrence, ni un arrêt entre deux noms
// d’un même inode ne doivent compromettre la reprise. La fonction standard
// rename_noreplace n’est pas encore stable avec le compilateur de ce projet.
pub(crate) fn publish_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    rename_mode(source, destination, false)
}

pub(crate) fn exchange(source: &Path, destination: &Path) -> std::io::Result<()> {
    rename_mode(source, destination, true)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename_mode(source: &Path, destination: &Path, swap: bool) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let path = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(std::io::Error::other);
    let source = path(source)?;
    let destination = path(destination)?;
    // SAFETY: les CString restent vivantes pendant l’appel synchrone et
    // fournissent deux chaînes C terminées par zéro, lues sans mutation.
    let status = unsafe {
        #[cfg(target_os = "linux")]
        {
            // Le compilateur Alpine statique ne fournit pas toujours le
            // symbole C renameat2. Employer le numéro de la cible Linux.
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                destination.as_ptr(),
                if swap {
                    libc::RENAME_EXCHANGE
                } else {
                    libc::RENAME_NOREPLACE
                },
            )
        }
        #[cfg(target_os = "macos")]
        {
            libc::renamex_np(
                source.as_ptr(),
                destination.as_ptr(),
                if swap {
                    libc::RENAME_SWAP
                } else {
                    libc::RENAME_EXCL
                },
            )
        }
    };
    if status != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn rename_mode(_: &Path, _: &Path, _: bool) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata().map_err(|_| "missing")?;
    if !meta.is_file() || meta.len() > limit {
        return Err("invalid");
    }
    fs::read(path).map_err(|_| "read")
}
pub fn directory(path: &Path) -> Result<()> {
    if !path.exists() {
        fs::create_dir(path).map_err(|_| "directory")?
    }
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("directory");
    }
    Ok(())
}
type Identity = (u64, i64, i64);
pub fn identity(m: &fs::Metadata) -> Identity {
    (m.ino(), m.ctime(), m.ctime_nsec())
}
struct OutputLock(fs::File);
impl Drop for OutputLock {
    fn drop(&mut self) {
        // Comme pour PrivateLock, un enfant peut encore détenir le descripteur hérité.
        let _ = self.0.unlock();
    }
}
pub struct Output {
    pub root: PathBuf,
    hashes: HashMap<PathBuf, ([u8; 32], Identity)>,
    _lock: OutputLock,
}
impl Output {
    pub fn open(root: &Path, simulated: bool) -> Result<Self> {
        directory(root)?;
        let marker = root.join(".next-portal-rust");
        let mode = if simulated { "isolated" } else { "network" };
        if fs::read_dir(root)
            .map_err(|_| "directory")?
            .next()
            .is_none()
        {
            fs::File::create_new(&marker)
                .and_then(|mut f| f.write_all(mode.as_bytes()))
                .map_err(|_| "marker")?;
        }
        if read(&marker, 16)? != mode.as_bytes() {
            return Err("foreign output");
        }
        let lock = fs::File::open(marker).map_err(|_| "lock")?;
        lock.try_lock().map_err(|_| "busy")?;
        let lock = OutputLock(lock);
        for name in ["modules", "portal"] {
            directory(&root.join(name))?
        }
        Ok(Self {
            root: root.to_owned(),
            hashes: HashMap::new(),
            _lock: lock,
        })
    }
    pub fn unchanged(&self, path: &Path) -> bool {
        self.hashes.get(path).is_some_and(|(_, id)| {
            path.symlink_metadata()
                .is_ok_and(|m| m.is_file() && identity(&m) == *id)
        })
    }
    pub fn write(&mut self, name: &str, bytes: &[u8]) -> Result<String> {
        let path = self.root.join(name);
        let hash: [u8; 32] = Sha256::digest(bytes).into();
        let revision = hash[..10].iter().map(|b| format!("{b:02x}")).collect();
        if let Ok(meta) = path.symlink_metadata() {
            if !meta.is_file() {
                return Err("unsafe target");
            }
            if meta.len() == bytes.len() as u64
                && (self.hashes.get(&path) == Some(&(hash, identity(&meta)))
                    || (!self.hashes.contains_key(&path)
                        && fs::read(&path).is_ok_and(|v| v == bytes)))
            {
                self.hashes.insert(path, (hash, identity(&meta)));
                return Ok(revision);
            }
        }
        let tmp = path.with_extension("tmp");
        if tmp.symlink_metadata().is_ok_and(|m| m.is_file()) {
            fs::remove_file(&tmp).map_err(|_| "temporary")?
        }
        let mut file = fs::File::create_new(&tmp).map_err(|_| "temporary")?;
        file.write_all(bytes)
            .and_then(|_| fs::rename(tmp, &path))
            .map_err(|_| "write")?;
        let meta = path.symlink_metadata().map_err(|_| "write")?;
        self.hashes.insert(path, (hash, identity(&meta)));
        Ok(revision)
    }
    pub fn remove(&mut self, name: &str) -> Result<()> {
        let p = self.root.join(name);
        self.hashes.remove(&p);
        if p.symlink_metadata().is_ok_and(|m| m.is_file()) {
            fs::remove_file(p).map_err(|_| "remove")?
        }
        Ok(())
    }
}
#[test]
fn output_lock_follows_the_owner_even_with_an_inherited_descriptor() {
    let temp = tempfile::tempdir().unwrap();
    let open = || Output::open(temp.path(), true);
    let first = open().unwrap();
    // Même description de fichier ouverte, comme entre fork et exec.
    let inherited = first._lock.0.try_clone().unwrap();
    assert!(matches!(open(), Err("busy")));
    drop(first);
    let second = open().unwrap();
    drop(inherited);
    assert!(matches!(open(), Err("busy")));
    drop(second);
    assert!(open().is_ok());
}

#[test]
fn separate_outputs() {
    let t = tempfile::tempdir().unwrap();
    let mut out = Output::open(t.path(), true).unwrap();
    assert!(Output::open(t.path(), true).is_err());
    assert_eq!(
        out.write("test.json", b"[]").unwrap(),
        "4f53cda18c2baa0c0354"
    );
    fs::write(t.path().join("test.json"), b"{}").unwrap();
    out.write("test.json", b"[]").unwrap();
    assert_eq!(fs::read(t.path().join("test.json")).unwrap(), b"[]");
    drop(out);
    assert!(Output::open(t.path(), false).is_err());
    assert!(Output::open(t.path(), true).is_ok());
}
