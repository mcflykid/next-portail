//! Lecture partagée par les deux services. Seule la Sonde sait publier une clé.
use std::{
    fs::{File, Metadata, OpenOptions},
    io::Read,
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawFd, FromRawFd},
    },
    path::{Path, PathBuf},
};

pub(super) const DIR: &str = "/run/next-probe";
pub(super) const KEY: &str = "/run/next-probe/key";

pub(super) struct Volume {
    pub root: PathBuf,
    pub dir: File,
    owner: (u32, u32),
    readonly: bool,
}

fn readonly(file: &File) -> Option<bool> {
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: descripteur vivant, structure lue seulement après succès.
    unsafe {
        if libc::fstatvfs(file.as_raw_fd(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        Some(stat.assume_init().f_flag & libc::ST_RDONLY != 0)
    }
}

impl Volume {
    pub fn installed(ro: bool) -> Option<Self> {
        Self::open(Path::new(DIR), (1000, 1000), ro)
    }

    pub fn open(root: &Path, owner: (u32, u32), ro: bool) -> Option<Self> {
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(root)
            .ok()?;
        if readonly(&dir)? != ro {
            return None;
        }
        let volume = Self {
            root: root.into(),
            dir,
            owner,
            readonly: ro,
        };
        volume.directory()?;
        Some(volume)
    }

    pub fn directory(&self) -> Option<Metadata> {
        let dir = self.dir.metadata().ok()?;
        let named = self.root.symlink_metadata().ok()?;
        (named.is_dir()
            && named.dev() == dir.dev()
            && named.ino() == dir.ino()
            && named.mode() & 0o7777 == 0o700
            && (named.uid(), named.gid()) == self.owner)
            .then_some(named)
    }

    pub fn read(&self) -> Option<(String, Metadata)> {
        let dir = self.directory()?;
        let path = self.root.join("key");
        let private = |m: &Metadata| {
            m.is_file()
                && m.nlink() == 1
                && m.len() == 64
                && m.mode() & 0o7777 == 0o600
                && m.uid() == dir.uid()
                && m.gid() == dir.gid()
                && m.dev() == dir.dev()
        };
        let before = path.symlink_metadata().ok()?;
        if !private(&before) {
            return None;
        }
        // SAFETY: nom fixe relatif au descripteur vérifié. Transfert de
        // propriété à File uniquement si openat fournit un nouveau descripteur.
        let file = unsafe {
            let fd = libc::openat(
                self.dir.as_raw_fd(),
                c"key".as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            );
            if fd < 0 {
                return None;
            }
            File::from_raw_fd(fd)
        };
        let info = file.metadata().ok()?;
        if !private(&info) || !same(&before, &info) || readonly(&file)? != self.readonly {
            return None;
        }
        let mut token = [0; 64];
        (&file).read_exact(&mut token).ok()?;
        let after = path.symlink_metadata().ok()?;
        self.directory()?;
        if !private(&after) || !same(&info, &after) {
            return None;
        }
        let value = std::str::from_utf8(&token).ok()?;
        crate::smart_wire::Key::parse(value)?;
        Some((value.to_owned(), info))
    }
}

fn open(path: &Path) -> Option<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .ok()
}

fn same(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}

// Règles historiques de *_FILE. Aucun autre chemin n'est permis ici.
pub(super) fn secret(path: &Path) -> Option<(String, Metadata)> {
    if path.parent() != Some(Path::new("/run/secrets")) {
        return None;
    }
    let file = open(path)?;
    let before = file.metadata().ok()?;
    if !before.is_file() || before.len() > 65536 {
        return None;
    }
    let mut data = Vec::new();
    (&file).take(65537).read_to_end(&mut data).ok()?;
    let after = path.symlink_metadata().ok()?;
    if data.len() as u64 != before.len() || !after.is_file() || !same(&before, &after) {
        return None;
    }
    let value = std::str::from_utf8(&data)
        .ok()?
        .trim_end_matches(['\r', '\n']);
    (!value.is_empty()).then(|| (value.to_owned(), before))
}
