//! Lectures bornées communes aux deux profils, sans droit de gestion.
use crate::smart_wire::{Interface, Issue, Link};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::Path,
};

pub fn issue(e: io::Error) -> Issue {
    match e.kind() {
        io::ErrorKind::NotFound => Issue::Missing,
        io::ErrorKind::PermissionDenied => Issue::Denied,
        io::ErrorKind::Unsupported => Issue::Unsupported,
        _ => Issue::Unknown,
    }
}
pub fn read(path: &Path, max: u64) -> Result<String, Issue> {
    let mut value = String::new();
    fs::File::open(path)
        .map_err(issue)?
        .take(max + 1)
        .read_to_string(&mut value)
        .map_err(issue)?;
    if value.len() as u64 > max {
        return Err(Issue::Unknown);
    }
    Ok(value)
}
// Attributs hwmon facultatifs, pour les canaux tempN et fanN sélectionnés.
// Une alarme indique un seuil franchi et n'invalide pas la mesure.
pub fn sensor_input(chip: &Path, channel: &str) -> Result<String, Issue> {
    for (flag, valid) in [("enable", "1"), ("fault", "0")] {
        match read(&chip.join(format!("{channel}_{flag}")), 16) {
            Err(Issue::Missing) => continue,
            Err(reason) => return Err(reason),
            Ok(value) => match value.trim() {
                x if x == valid => (),
                "0" | "1" => return Err(Issue::Unavailable),
                _ => return Err(Issue::Unknown),
            },
        }
    }
    read(&chip.join(format!("{channel}_input")), 64)
}

/// A sensor selected by the source, e.g. hwmon tempN_input.
pub fn temperature_celsius(millidegrees: &str) -> Option<f64> {
    let degrees = millidegrees.trim().parse::<i64>().ok()? as f64 / 1000.0;
    (0.0..=130.0).contains(&degrees).then_some(degrees)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traffic {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub faults: Option<[u64; 4]>,
}

pub fn interface_counters(text: &str) -> Option<BTreeMap<&str, Traffic>> {
    let mut result = BTreeMap::new();
    for line in text.lines().skip(2) {
        let (name, data) = line.rsplit_once(':')?;
        let name = name.trim();
        let columns: Vec<_> = data.split_ascii_whitespace().collect();
        if name.is_empty() || columns.len() != 16 {
            return None;
        }
        let traffic = Traffic {
            rx_bytes: columns[0].parse().ok()?,
            tx_bytes: columns[8].parse().ok()?,
            faults: (|| {
                Some([
                    columns[2].parse().ok()?,
                    columns[10].parse().ok()?,
                    columns[3].parse().ok()?,
                    columns[11].parse().ok()?,
                ])
            })(),
        };
        if result.insert(name, traffic).is_some() {
            return None;
        }
    }
    Some(result)
}

// procfs ne publie pas de taille fiable. Limiter la lecture elle-même.
pub(crate) fn text(path: &Path, max: u64) -> Option<String> {
    read(path, max).ok()
}

pub fn filesystem_stats(path: &Path) -> Result<libc::statvfs, Issue> {
    let path =
        std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| Issue::Unknown)?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: chaîne C vivante, structure initialisée seulement après succès de statvfs.
    unsafe {
        if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return Err(issue(io::Error::last_os_error()));
        }
        Ok(stat.assume_init())
    }
}

pub fn capacity(v: &libc::statvfs) -> Option<[u64; 3]> {
    if v.f_blocks == 0 || v.f_frsize == 0 || v.f_bavail > v.f_bfree {
        return None;
    }
    let bytes = |n: libc::fsblkcnt_t| u64::try_from(u128::from(n) * u128::from(v.f_frsize)).ok();
    Some([
        bytes(v.f_blocks)?,
        bytes(v.f_blocks.checked_sub(v.f_bfree)?)?,
        bytes(v.f_bavail)?,
    ])
}

/// Inodes totaux puis utilisés. Un FS sans décompte ne vaut pas zéro.
pub fn inodes(v: &libc::statvfs) -> Option<[u64; 2]> {
    if v.f_files == 0 {
        return None;
    }
    let count = |n: libc::fsfilcnt_t| u64::try_from(u128::from(n)).ok();
    Some([count(v.f_files)?, count(v.f_files.checked_sub(v.f_ffree)?)?])
}

pub(crate) struct Mounts(String);
impl Mounts {
    pub fn read(root: &Path) -> Option<Self> {
        Some(Self(text(&root.join("proc/self/mountinfo"), 512 * 1024)?))
    }

    // Conserver exclusivement les points de montage exacts, sans repli sur leur parent.
    pub fn exact(&self, path: &str) -> Option<(&str, &str, &str)> {
        self.exact_mode(path, false)
    }

    pub(crate) fn exact_mode(&self, path: &str, readonly: bool) -> Option<(&str, &str, &str)> {
        let mut found = None;
        for line in self.0.lines() {
            let (left, right) = line.split_once(" - ")?;
            let mut fields = left.split_ascii_whitespace();
            let dev = fields.nth(2)?;
            let base = fields.next()?;
            if fields.next()? == path {
                if found.is_some() || (readonly && !fields.next()?.split(',').any(|v| v == "ro")) {
                    return None;
                }
                found = Some((dev, base, right.split_ascii_whitespace().next()?));
            }
        }
        found
    }

    pub fn block(&self, path: &str, marker: bool) -> Option<&str> {
        let (dev, base, kind) = self.exact_mode(path, marker)?;
        let (major, minor) = dev.split_once(':')?;
        if !(1..4096).contains(&major.parse::<u32>().ok()?)
            || minor.parse::<u32>().ok()? >= 1 << 20
            || !matches!(kind, "ext2" | "ext3" | "ext4" | "xfs" | "f2fs" | "btrfs")
            || (path == "/" && base != "/")
        {
            return None;
        }
        Some(dev)
    }

    pub fn proc_files(&self, paths: &[&str]) -> bool {
        matches!(self.exact("/proc"), Some((_, "/", "proc")))
            && paths.iter().all(|path| {
                !self
                    .0
                    .lines()
                    .any(|line| line.split_ascii_whitespace().nth(4) == Some(*path))
            })
    }
}

pub(crate) fn interface_status(path: &Path) -> Result<(u32, Result<Link, Issue>), Issue> {
    let index = read(&path.join("ifindex"), 32)?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|v| *v != 0)
        .ok_or(Issue::Unknown)?;
    let link = read(&path.join("operstate"), 32).and_then(|s| match s.trim() {
        "up" => Ok(Link::Up),
        "down" => Ok(Link::Down),
        "lowerlayerdown" => Ok(Link::LowerLayerDown),
        "dormant" => Ok(Link::Dormant),
        _ => Err(Issue::Unknown),
    });
    Ok((index, link))
}

// Les compteurs et l’état doivent provenir de la même interface physique.
// Plusieurs candidats, un pont ou le seul veth de la stack ne suffisent pas.
pub fn interface(root: &Path) -> Result<Interface, Issue> {
    let net = read(&root.join("proc/net/dev"), 256 * 1024)?;
    let counters = interface_counters(&net).ok_or(Issue::Unknown)?;
    let mut found = None;
    for (name, bytes) in counters {
        if matches!(name, "." | "..")
            || name.len() > 15
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            continue;
        }
        let path = root.join("sys/class/net").join(name);
        match fs::metadata(path.join("device")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(issue(e)),
            Ok(m) if !m.is_dir() => continue,
            _ => (),
        }
        if found.is_some() {
            return Err(Issue::Unknown);
        }
        let (index, link) = interface_status(&path)?;
        found = Some(Interface {
            index,
            link,
            rx: bytes.rx_bytes,
            tx: bytes.tx_bytes,
            faults: bytes.faults,
        });
    }
    found.ok_or(Issue::Unsupported)
}

#[test]
fn markers_require_exact_unique_readonly_filesystems() {
    let row = "12 10 8:3 /probe /run/volumes/data ro,nodev - ext4 /dev/other rw\n";
    for (input, valid) in [
        (row.to_owned(), true),
        (row.repeat(2), false),
        (row.replace(" ro,", " rw,"), false),
        (row.replace("ext4", "overlay"), false),
        (row.replace("8:3", "0:3"), false),
        (row.replace("8:3", "8:1048576"), false),
        (row.replace("data", "data2"), false),
    ] {
        let table = Mounts(input);
        assert_eq!(
            table.block("/run/volumes/data", true),
            valid.then_some("8:3")
        );
        assert!(table.block("/run/volumes", true).is_none());
    }
}
