//! Seule la Sonde lit les compteurs du noyau. Aucun point de montage fourni par le client.
use super::physical::{Mounts, text};
use crate::smart_wire::{CORE_LIMIT, CpuTicks, Memory, System};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

fn fields(text: &str, delimiter: char) -> Option<BTreeMap<&str, &str>> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line.split_once(delimiter)?;
        if values.insert(key.trim(), value.trim()).is_some() {
            return None;
        }
    }
    Some(values)
}

/// proc/stat. user and nice already include guest and guest_nice respectively.
fn cpu_ticks(text: &str) -> Option<BTreeMap<&str, CpuTicks>> {
    let mut cpus = BTreeMap::new();
    for line in text.lines() {
        let mut columns = line.split_ascii_whitespace();
        let Some(label) = columns.next() else {
            continue;
        };
        let Some(core) = label.strip_prefix("cpu") else {
            continue;
        };
        if !core.is_empty()
            && !core
                .parse::<u8>()
                .is_ok_and(|n| usize::from(n) < CORE_LIMIT && core == n.to_string())
        {
            continue;
        }
        let mut ticks = [0; 8];
        for tick in &mut ticks {
            *tick = columns.next()?.parse().ok()?;
        }
        if cpus.insert(label, ticks).is_some() {
            return None;
        }
    }
    cpus.contains_key("cpu").then_some(cpus)
}

pub(crate) fn host_memory(text: &str) -> Option<Memory> {
    let map = fields(text, ':')?;
    let bytes = |key| {
        let mut values = map.get(key)?.split_ascii_whitespace();
        let number = values.next()?.parse::<u64>().ok()?;
        if values.next()? != "kB" || values.next().is_some() {
            return None;
        }
        number.checked_mul(1024)
    };
    let total = bytes("MemTotal")?;
    let available = bytes("MemAvailable")?;
    let cache = || {
        bytes("Cached")?
            .checked_add(bytes("SReclaimable")?)?
            .checked_sub(bytes("Shmem")?)
    };
    let swap_total = bytes("SwapTotal");
    if total == 0 {
        return None;
    }
    Some(Memory {
        total_bytes: total,
        available_bytes: available,
        used_bytes: total.checked_sub(available)?,
        cache_bytes: cache(),
        buffers_bytes: bytes("Buffers"),
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_total.and_then(|total| total.checked_sub(bytes("SwapFree")?)),
    })
}

fn load(text: &str) -> Option<[f64; 3]> {
    let mut values = text.split_ascii_whitespace();
    let mut average = [0.0; 3];
    for entry in &mut average {
        let n: f64 = values.next()?.parse().ok()?;
        if !crate::smart_wire::valid_load(n) {
            return None;
        }
        *entry = n;
    }
    Some(average)
}

fn epoch(root: &Path, started: u128) -> Option<[u64; 2]> {
    let value = text(&root.join("proc/sys/kernel/random/boot_id"), 64)?;
    let id = value.trim();
    (id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        }))
    .then(|| {
        let hash = Sha256::new()
            .chain_update(b"next-sonde/boot/v2")
            .chain_update(started.to_be_bytes())
            .chain_update(id.as_bytes())
            .finalize();
        [
            u64::from_be_bytes(hash[..8].try_into().unwrap()),
            u64::from_be_bytes(hash[8..16].try_into().unwrap()),
        ]
    })
}

fn swap_bytes(raw: &str) -> [Option<u64>; 2] {
    // SAFETY: sysconf lit un paramètre scalaire, sans pointeur ni tampon.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    ["pswpin ", "pswpout "].map(|field| {
        let mut values = raw.lines().filter_map(|line| line.strip_prefix(field));
        let n = values.next()?.trim().parse::<u64>().ok()?;
        if page <= 0 || values.next().is_some() {
            return None;
        }
        n.checked_mul(page as u64)
    })
}

pub fn collect(root: &Path, at: i64, started: u128) -> System {
    let table = Mounts::read(root);
    let allowed = |path: &str| table.as_ref().is_some_and(|t| t.proc_files(&[path]));
    let read = |path: &str, max| {
        allowed(path)
            .then(|| text(&root.join(&path[1..]), max))
            .flatten()
    };
    let epoch = allowed("/proc/sys/kernel/random/boot_id")
        .then(|| epoch(root, started))
        .flatten();
    let mut cpu = None;
    let mut cores = Vec::new();
    let mut swap = [None; 2];
    if epoch.is_some() {
        if let Some(raw) = read("/proc/stat", 1024 * 1024)
            && let Some(mut rows) = cpu_ticks(&raw)
        {
            cpu = rows.remove("cpu");
            cores = rows
                .into_iter()
                .filter_map(|(name, ticks)| Some((name.strip_prefix("cpu")?.parse().ok()?, ticks)))
                .collect();
            cores.sort_unstable_by_key(|(id, _)| *id);
        }
        if let Some(raw) = read("/proc/vmstat", 128 * 1024) {
            swap = swap_bytes(&raw);
        }
    }
    let memory = read("/proc/meminfo", 128 * 1024)
        .as_deref()
        .and_then(host_memory)
        .filter(Memory::valid);
    let load = read("/proc/loadavg", 256).as_deref().and_then(load);
    System {
        at,
        epoch,
        cpu,
        cores,
        swap,
        memory,
        load,
    }
}
