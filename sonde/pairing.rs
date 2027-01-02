//! Couplage local de la Sonde. Aucun secret dans les arguments ou la sortie.
use crate::{
    physical,
    probe_key::{self, Volume},
    wire::{self, Feed, Key, Snapshot},
};
use hmac::Mac;
use std::{
    env,
    ffi::{CString, OsStr},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::unix::{
        fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::Path,
    time::{Duration, Instant},
};

pub(super) fn key(create: bool) -> Option<Key> {
    load(
        env::var_os("PORTAL_PROBE_KEY").as_deref(),
        env::var_os("PORTAL_PROBE_KEY_FILE").as_deref(),
        env::var_os("PORTAL_PROBE_AUTOKEY").as_deref() == Some(OsStr::new("1")),
        create,
        || {
            let mounts = physical::Mounts::read(Path::new("/"))?;
            mounts.exact(probe_key::DIR)?;
            if mounts.exact(probe_key::KEY).is_some() {
                return None;
            }
            Volume::installed(false)
        },
    )
}

pub(super) fn load(
    value: Option<&OsStr>,
    file: Option<&OsStr>,
    auto: bool,
    create: bool,
    volume: impl FnOnce() -> Option<Volume>,
) -> Option<Key> {
    if let Some(path) = file.filter(|p| !p.is_empty()) {
        let (token, _) = if path == probe_key::KEY {
            volume()?.read()?
        } else {
            probe_key::secret(Path::new(path))?
        };
        return Key::parse(&token);
    }
    if let Some(token) = value {
        return Key::parse(token.to_str()?);
    }
    // Une source explicite vide, illisible ou invalide ne doit jamais provoquer
    // la création d'une nouvelle identité.
    if file.is_some() || !auto {
        return None;
    }
    let volume = volume()?;
    if create
        && volume
            .root
            .join("key")
            .symlink_metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        publish(&volume)?;
    }
    Key::parse(&volume.read()?.0)
}

fn random() -> Option<[u8; 32]> {
    let mut source = File::open("/dev/urandom").ok()?;
    if !source.metadata().ok()?.file_type().is_char_device() {
        return None;
    }
    let mut bytes = [0; 32];
    source.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

// Même publication exclusive que files::publish_new du Portail, sur le
// descripteur du volume. Aucun écrasement si deux démarrages se croisent.
fn publish(volume: &Volume) -> Option<()> {
    let owner = volume.directory()?;
    let mut token = [0; 64];
    let hex = b"0123456789abcdef";
    for (out, byte) in token.as_chunks_mut::<2>().0.iter_mut().zip(random()?) {
        out[0] = hex[usize::from(byte >> 4)];
        out[1] = hex[usize::from(byte & 15)];
    }
    Key::parse(std::str::from_utf8(&token).ok()?)?;
    let id = u128::from_ne_bytes(random()?[..16].try_into().ok()?);
    let name = format!(".new-{id:032x}");
    let source = CString::new(name.as_str()).ok()?;
    let path = volume.root.join(name);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)
        .ok()?;
    let result = (|| {
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.mode() & 0o7777 != 0o600
            || meta.nlink() != 1
            || (meta.dev(), meta.uid(), meta.gid()) != (owner.dev(), owner.uid(), owner.gid())
            || volume.directory().is_none()
        {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        file.write_all(&token)?;
        file.sync_all()?;
        let dir = volume.dir.as_raw_fd();
        // SAFETY: descripteur du répertoire ouvert, noms relatifs C vivants
        // pendant l'appel. Aucune variante sans exclusion.
        let status = unsafe {
            #[cfg(target_os = "linux")]
            {
                libc::syscall(
                    libc::SYS_renameat2,
                    dir,
                    source.as_ptr(),
                    dir,
                    c"key".as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            }
            #[cfg(target_os = "macos")]
            {
                libc::renameatx_np(
                    dir,
                    source.as_ptr(),
                    dir,
                    c"key".as_ptr(),
                    libc::RENAME_EXCL,
                )
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            {
                return Err(io::Error::from(io::ErrorKind::Unsupported));
            }
        };
        if status != 0 {
            return Err(io::Error::last_os_error());
        }
        volume.dir.sync_all()
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(path);
        if e.kind() != io::ErrorKind::AlreadyExists {
            return None;
        }
    }
    Some(())
}

pub(super) fn health(count: usize) -> Option<()> {
    let key = key(false)?;
    let nonce = random()?;
    let mut request = [0; 64];
    request[..32].copy_from_slice(&nonce);
    request[32..].copy_from_slice(&key.proof(Feed::Host, &nonce, None).finalize().into_bytes());
    let budget = Duration::from_millis(750);
    let until = Instant::now() + budget;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, wire::PORT));
    let mut stream = TcpStream::connect_timeout(&address, budget).ok()?;
    stream
        .set_write_timeout(Some(until.checked_duration_since(Instant::now())?))
        .ok()?;
    stream.write_all(&request).ok()?;
    check(wire::Reader(stream, until), &key, &nonce, count, crate::now)
}

pub(super) fn check(
    mut stream: impl Read,
    key: &Key,
    nonce: &[u8; 32],
    count: usize,
    clock: impl FnOnce() -> i64,
) -> Option<()> {
    let mut header = [0; 34];
    stream.read_exact(&mut header).ok()?;
    let len = usize::from(u16::from_be_bytes([header[0], header[1]]));
    if !(1..=Feed::Host.max()).contains(&len) {
        return None;
    }
    let mut body = vec![0; len];
    stream.read_exact(&mut body).ok()?;
    key.proof(Feed::Host, nonce, Some(&body))
        .verify_slice(&header[2..])
        .ok()?;
    let snapshot: Snapshot = serde_json::from_slice(&body).ok()?;
    let now = clock();
    (snapshot.version == 2
        && snapshot.valid(count, now)
        && now - snapshot.system?.at < wire::SYSTEM_PERIOD * 3)
        .then_some(())
}
