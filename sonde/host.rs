//! Mesures hôte. Les trois éventuels témoins de capacité sont en lecture seule.
use super::physical::{self, Mounts, interface, issue, read, temperature_celsius};
use crate::smart_wire::{self as wire, CHANNEL_LIMIT, Channel, Host, Issue, Kind, Space, VOLUMES};
use std::{fs, path::Path};

fn index(name: &str, prefix: &str) -> Option<u8> {
    let n = name.strip_prefix(prefix)?.parse::<u8>().ok()?;
    (name == format!("{prefix}{n}")).then_some(n)
}

fn sensors(root: &Path) -> Result<Vec<Channel>, Issue> {
    let mut found = Vec::new();
    let mut empty = Issue::Unsupported;
    for (i, chip) in fs::read_dir(root.join("sys/class/hwmon"))
        .map_err(issue)?
        .enumerate()
    {
        if i >= 64 {
            return Err(Issue::Unknown);
        }
        let chip = chip.map_err(issue)?;
        let Some(id) = chip.file_name().to_str().and_then(|s| index(s, "hwmon")) else {
            continue;
        };
        let path = chip.path();
        // Le lien de classe peut disparaître avec son périphérique pendant le relevé.
        let channels = match fs::read_dir(&path) {
            Ok(dir) => dir,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                empty = Issue::Missing;
                continue;
            }
            Err(e) => return Err(issue(e)),
        };
        let package = read(&path.join("name"), 64).is_ok_and(|s| s.trim() == "coretemp")
            && read(&path.join("temp1_label"), 96).is_ok_and(|s| s.trim() == "Package id 0");
        for (j, entry) in channels.enumerate() {
            if j >= 512 {
                return Err(Issue::Unknown);
            }
            let entry = entry.map_err(issue)?;
            let name = entry.file_name();
            let Some(sensor) = name.to_str().and_then(|s| s.strip_suffix("_input")) else {
                continue;
            };
            let (channel, kind) = if let Some(n) = index(sensor, "temp") {
                (
                    n,
                    if package && n == 1 {
                        Kind::Package
                    } else {
                        Kind::Temperature
                    },
                )
            } else if let Some(n) = index(sensor, "fan") {
                (n, Kind::Fan)
            } else {
                continue;
            };
            if !(1..=64).contains(&channel) {
                continue;
            }
            if found.len() == CHANNEL_LIMIT {
                return Err(Issue::Unsupported);
            }
            let value = physical::sensor_input(&path, sensor).and_then(|value| {
                let n = value.trim().parse::<i32>().map_err(|_| Issue::Unknown)?;
                match kind {
                    Kind::Fan if (0..=100_000).contains(&n) => Ok(n),
                    Kind::Package if temperature_celsius(&value).is_some() => Ok(n),
                    Kind::Temperature if (-40_000..=150_000).contains(&n) => Ok(n),
                    _ => Err(Issue::Unknown),
                }
            });
            found.push(Channel {
                chip: id,
                channel,
                kind,
                value,
            });
        }
    }
    found.sort_by_key(|x| (x.chip, x.kind == Kind::Fan, x.channel));
    if found.is_empty() {
        Err(empty)
    } else {
        Ok(found)
    }
}

// Un fichier ordinaire vide par volume, sans accès à son répertoire parent.
// Aucun chemin, périphérique ou argument ne provient de la requête.
fn marker(root: &Path, table: &Mounts, name: &str) -> Result<Space, Issue> {
    let target = table
        .block(&format!("/run/volumes/{name}"), true)
        .ok_or(Issue::Missing)?;
    let path = root.join("run/volumes").join(name);
    let meta = fs::symlink_metadata(&path).map_err(issue)?;
    if !meta.is_file() || meta.len() != 0 {
        return Err(Issue::Unsupported);
    }
    let (a, b) = target.split_once(':').ok_or(Issue::Unknown)?;
    let block = [
        a.parse().map_err(|_| Issue::Unknown)?,
        b.parse().map_err(|_| Issue::Unknown)?,
    ];
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if block != [libc::major(meta.dev()), libc::minor(meta.dev())] {
            return Err(Issue::Unknown);
        }
    }
    let stat = physical::filesystem_stats(&path)?;
    if stat.f_flag & libc::ST_RDONLY == 0 {
        return Err(Issue::Denied);
    }
    let [total, used, free] = physical::capacity(&stat).ok_or(Issue::Unknown)?;
    let sample = Space {
        block,
        total,
        used,
        free,
        inodes: physical::inodes(&stat),
    };
    sample.valid().then_some(sample).ok_or(Issue::Unknown)
}

// Quatre fichiers sysfs d'un même lien physique, sélectionnés par l'opérateur.
// Le nom de l'interface et les chemins de l'hôte ne quittent pas la sonde.
fn bound_interface(root: &Path, mounts: &Mounts) -> Result<wire::Interface, Issue> {
    let path = root.join("run/host-net");
    let mut origin = None;
    for (name, suffix) in [
        ("ifindex", "/ifindex"),
        ("operstate", "/operstate"),
        ("rx_bytes", "/statistics/rx_bytes"),
        ("tx_bytes", "/statistics/tx_bytes"),
    ] {
        let target = format!("/run/host-net/{name}");
        let Some((dev, source, "sysfs")) = mounts.exact_mode(&target, true) else {
            return Err(Issue::Unsupported);
        };
        let base = source.strip_suffix(suffix).ok_or(Issue::Unknown)?;
        let (bus, nic) = base.rsplit_once("/net/").ok_or(Issue::Unknown)?;
        if !dev.starts_with("0:")
            || !bus.starts_with("/devices/")
            || bus.split('/').any(|p| matches!(p, "." | ".." | "virtual"))
            || nic.is_empty()
            || nic.len() > 15
            || matches!(nic, "." | "..")
            || !nic
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || origin.is_some_and(|prior| prior != (dev, base))
            || !fs::symlink_metadata(path.join(name))
                .map_err(issue)?
                .is_file()
        {
            return Err(Issue::Unknown);
        }
        origin = Some((dev, base));
    }
    let (index, link) = physical::interface_status(&path)?;
    let bytes = |name: &str| {
        read(&path.join(name), 32)?
            .trim()
            .parse::<u64>()
            .map_err(|_| Issue::Unknown)
    };
    let faults = (|| {
        let (dev, base) = origin?;
        let mut counters = [0; 4];
        for (i, key) in ["rx_errors", "tx_errors", "rx_dropped", "tx_dropped"]
            .iter()
            .enumerate()
        {
            let dest = format!("/run/host-net/{key}");
            let source = format!("{base}/statistics/{key}");
            if mounts.exact_mode(&dest, true) != Some((dev, source.as_str(), "sysfs"))
                || !fs::symlink_metadata(path.join(key)).ok()?.is_file()
            {
                return None;
            }
            counters[i] = bytes(key).ok()?;
        }
        Some(counters)
    })();
    Ok(wire::Interface {
        index,
        faults,
        link,
        rx: bytes("rx_bytes")?,
        tx: bytes("tx_bytes")?,
    })
}

// Les deux résumés agrégés de l'hôte ne contiennent ni adresse ni port.
// Les fichiers /proc/net du processus décriraient la sonde, pas l'hôte.
fn tcp_summary(snmp: &str, sockstat: &str) -> Option<[u32; 2]> {
    let mut rows = snmp.lines().filter_map(|line| line.strip_prefix("Tcp:"));
    let labels = rows.next()?.split_ascii_whitespace();
    let mut values = rows.next()?.split_ascii_whitespace();
    let mut established = None;
    for label in labels {
        let v = values.next()?;
        if label == "CurrEstab" && established.replace(v.parse().ok()?).is_some() {
            return None;
        }
    }
    if rows.next().is_some() || values.next().is_some() {
        return None;
    }
    let mut lines = sockstat
        .lines()
        .filter_map(|line| line.strip_prefix("TCP:"));
    let mut fields = lines.next()?.split_ascii_whitespace();
    let mut waiting = None;
    while let Some(label) = fields.next() {
        let v = fields.next()?;
        if label == "tw" && waiting.replace(v.parse().ok()?).is_some() {
            return None;
        }
    }
    if lines.next().is_some() {
        return None;
    }
    Some([established?, waiting?])
}

fn host_tcp(root: &Path, mounts: &Mounts) -> Result<[u32; 2], Issue> {
    let Some((local, "/", "proc")) = mounts.exact("/proc") else {
        return Err(Issue::Unsupported);
    };
    let mut origin = None;
    let mut file = |name: &str, limit| {
        let dest = format!("/run/host-tcp/{name}");
        let Some((dev, source, "proc")) = mounts.exact_mode(&dest, true) else {
            return Err(Issue::Unsupported);
        };
        let path = root.join("run/host-tcp").join(name);
        if !dev.starts_with("0:")
            || dev == local
            || origin.replace(dev).is_some_and(|id| id != dev)
            // Le noyau peut détacher l'entrée du cache de noms d'un bind procfs.
            // Le fichier monté continue de lire les compteurs du même espace réseau.
            || source.strip_suffix("//deleted").unwrap_or(source) != format!("/1/net/{name}")
            || !fs::symlink_metadata(&path).map_err(issue)?.is_file()
        {
            return Err(Issue::Unknown);
        }
        read(&path, limit)
    };
    tcp_summary(&file("snmp", 16384)?, &file("sockstat", 2048)?).ok_or(Issue::Unknown)
}

pub fn collect(root: &Path, now: i64) -> Host {
    let mounts = Mounts::read(root);
    let allowed = |paths: &[&str]| mounts.as_ref().is_some_and(|m| m.proc_files(paths));
    let uptime = if allowed(&["/proc/uptime"]) {
        read(&root.join("proc/uptime"), 128).and_then(|s| {
            let seconds = s
                .split_ascii_whitespace()
                .next()
                .and_then(|n| n.parse::<f64>().ok())
                .filter(|s| s.is_finite() && *s >= 0.0 && *s < now as f64)
                .ok_or(Issue::Unknown)?;
            Ok(seconds as u64)
        })
    } else {
        Err(Issue::Unsupported)
    };
    let network = match fs::symlink_metadata(root.join("run/host-net")) {
        Ok(meta) if meta.is_dir() => mounts
            .as_ref()
            .ok_or(Issue::Unknown)
            .and_then(|table| bound_interface(root, table)),
        Ok(_) => Err(Issue::Unsupported),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if allowed(&["/proc/net", "/proc/net/dev", "/proc/self/net/dev"]) {
                interface(root)
            } else {
                Err(Issue::Unsupported)
            }
        }
        Err(e) => Err(issue(e)),
    };
    let tcp = match fs::symlink_metadata(root.join("run/host-tcp")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(Err(issue(e))),
        Ok(meta) if meta.is_dir() => Some(
            mounts
                .as_ref()
                .ok_or(Issue::Unknown)
                .and_then(|table| host_tcp(root, table)),
        ),
        Ok(_) => Some(Err(Issue::Unsupported)),
    };
    Host {
        at: now,
        uptime,
        network,
        tcp,
        sensors: sensors(root),
        volumes: mounts
            .as_ref()
            .map(|table| VOLUMES.map(|name| marker(root, table, name))),
    }
}
