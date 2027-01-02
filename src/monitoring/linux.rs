//! Mesures du noyau visible. Aucune commande externe ni lecture libre de chemin.
use super::physical::{self, temperature_celsius};
pub(crate) use super::physical::{Mounts, capacity, filesystem_stats, inodes, text};
use crate::smart_wire::Interface;
use crate::{Context, Result};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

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

pub type CpuTicks = [u64; 8];

/// proc/stat. user and nice already include guest and guest_nice respectively.
pub fn cpu_ticks(text: &str) -> Option<BTreeMap<&str, CpuTicks>> {
    let mut cpus = BTreeMap::new();
    for line in text.lines() {
        let mut columns = line.split_ascii_whitespace();
        let Some(label) = columns.next() else {
            continue;
        };
        let Some(core) = label.strip_prefix("cpu") else {
            continue;
        };
        if !core.bytes().all(|n| n.is_ascii_digit()) {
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

#[derive(Debug, PartialEq)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub cache_bytes: Option<u64>,
    pub buffers_bytes: Option<u64>,
    pub swap_total_bytes: Option<u64>,
    pub swap_used_bytes: Option<u64>,
}

pub fn host_memory(text: &str) -> Option<Memory> {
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

pub fn load(text: &str) -> Option<[f64; 3]> {
    let mut values = text.split_ascii_whitespace();
    let mut average = [0.0; 3];
    for entry in &mut average {
        let n: f64 = values.next()?.parse().ok()?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        *entry = n;
    }
    Some(average)
}

pub(crate) fn boot(root: &Path) -> Option<String> {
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
    .then(|| id.to_owned())
}

fn temperature(root: &Path) -> Option<f64> {
    let mut found = None;
    for entry in fs::read_dir(root.join("sys/class/hwmon")).ok()?.take(64) {
        let p = entry.ok()?.path();
        if text(&p.join("name"), 64).as_deref().map(str::trim) != Some("coretemp")
            || text(&p.join("temp1_label"), 96).as_deref().map(str::trim) != Some("Package id 0")
        {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(temperature_celsius(
            &physical::sensor_input(&p, "temp1").ok()?,
        )?);
    }
    found
}

fn usage(current: CpuTicks, previous: CpuTicks) -> Option<[f64; 9]> {
    let mut delta = [0.; 9];
    for i in 0..8 {
        delta[i] = current[i].checked_sub(previous[i])? as f64;
    }
    let total: f64 = delta.iter().sum();
    if total == 0. {
        return None;
    }
    delta[8] = total - delta[3] - delta[4];
    Some(delta.map(|v| 100. * v / total))
}

const CPU_LABELS: [&str; 9] = [
    "cpu.user",
    "cpu.nice",
    "cpu.system",
    "cpu.idle",
    "cpu.iowait",
    "cpu.irq",
    "cpu.softirq",
    "cpu.steal",
    "cpu.busy",
];

fn processor(
    ctx: &Context,
    root: &Path,
    now: i64,
    generation: &str,
    data: &mut Value,
) -> Option<()> {
    let raw = text(&root.join("proc/stat"), 1024 * 1024)?;
    let ticks = cpu_ticks(&raw)?;
    let prior = ctx.cache_get("monitoring.ticks").unwrap_or_default();
    ctx.cache_put(
        "monitoring.ticks",
        json!({"boot":generation,"at":now,"ticks":ticks}),
        3601,
    );
    let period = interval(ctx, "cpu", "ram", 5);
    if prior["boot"] != generation || !recent(&prior, now, period) {
        return Some(());
    }
    for (name, current) in ticks {
        let Ok(before) = serde_json::from_value::<CpuTicks>(prior["ticks"][name].clone()) else {
            continue;
        };
        let Some(values) = usage(current, before) else {
            continue;
        };
        if name == "cpu" {
            for (key, value) in CPU_LABELS.into_iter().zip(values) {
                data[key] = json!(value);
            }
        } else if let Some(core) = name
            .strip_prefix("cpu")
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| *n < 32)
        {
            data[format!("cpu.core{core}")] = json!(values[8]);
        }
    }
    Some(())
}

// Le relevé instantané porte sur un seul cycle. L'historique doit compter
// les ticks entre deux points retenus, même si le dernier cycle est inactif.
pub(super) fn cpu_history(
    ctx: &Context,
    start: &mut Value,
    fields: &mut Value,
    at: i64,
    due: bool,
) {
    // Une réinitialisation intermédiaire invalide uniquement le compteur
    // correspondant, même s'il a rattrapé son ancienne valeur entre-temps.
    if let Some(ticks) = start.get_mut("ticks").and_then(Value::as_object_mut) {
        ticks.retain(|name, _| {
            if name == "cpu" {
                fields.get("cpu.busy").is_some()
            } else {
                name.strip_prefix("cpu")
                    .is_some_and(|id| fields.get(format!("cpu.core{id}")).is_some())
            }
        });
    }
    if !due {
        return;
    }
    let end = ctx.cache_get("monitoring.ticks").filter(|v| v["at"] == at);
    let first = std::mem::replace(start, end.unwrap_or_default());
    if start.is_null() && first.is_null() {
        return;
    }
    let delta = |name: &str| {
        if first["boot"] != start["boot"] {
            return None;
        }
        let previous = serde_json::from_value(first["ticks"][name].clone()).ok()?;
        let current = serde_json::from_value(start["ticks"][name].clone()).ok()?;
        usage(current, previous)
    };
    let total = delta("cpu");
    if let Some(data) = fields.as_object_mut() {
        data.retain(|key, value| {
            let mean = if let Some(id) = key.strip_prefix("cpu.core") {
                delta(&format!("cpu{id}")).map(|v| v[8])
            } else if let Some(i) = CPU_LABELS.iter().position(|k| k == key) {
                total.map(|v| v[i])
            } else {
                return true;
            };
            if let Some(n) = mean {
                *value = json!(n);
            }
            mean.is_some()
        });
    }
}

pub(crate) fn interval(ctx: &Context, first: &str, second: &str, default: u16) -> i64 {
    let refresh = |key: &str| {
        ctx.settings
            .as_ref()
            .and_then(|s| s.collectes.get(key))
            .copied()
            .unwrap_or(default)
    };
    i64::from(if ctx.enabled(second) {
        refresh(first).min(refresh(second))
    } else {
        refresh(first)
    })
    .clamp(if first == "cpu" { 5 } else { 15 }, 1800)
}

pub(crate) fn recent(prior: &Value, now: i64, interval: i64) -> bool {
    prior["at"]
        .as_i64()
        .is_some_and(|at| (1..=interval * 2).contains(&(now - at)))
}

// Une interface virtuelle ou une paire veth n'établit pas le trafic de l'hôte.
// Sans interface matérielle unique dans ce namespace, laisser la série absente.
fn network(ctx: &Context, root: &Path, now: i64, generation: &str, data: &mut Value) -> Option<()> {
    let nic = physical::interface(root).ok()?;
    traffic(
        ctx,
        now,
        generation,
        nic,
        interval(ctx, "cpu", "ram", 5),
        data,
    );
    Some(())
}
fn traffic(
    ctx: &Context,
    now: i64,
    generation: &str,
    nic: Interface,
    period: i64,
    data: &mut Value,
) {
    use crate::monitoring_history::{Counter, rate};
    let id = format!("{generation}/{}", nic.index);
    let old = ctx.cache_get("monitoring.nic").unwrap_or_default();
    let repeated = old["id"] == id
        && old["at"] == now
        && old["rx"] == nic.rx
        && old["tx"] == nic.tx
        && old["faults"] == json!(nic.faults);
    if !repeated
        && old["id"] == id
        && let Some(last) = old["at"].as_i64().filter(|at| *at >= now)
    {
        // Ne pas faire d'un compteur revenu en arrière dans le temps une base
        // au prochain passage. Conserver la date seule, sans prolonger sa durée.
        if old.get("rx").is_some() {
            ctx.cache_put(
                "monitoring.nic",
                json!({"id":id,"at":last}),
                crate::smart_wire::HOST_AGE as u64,
            );
        }
        data["network.rx_bytes"] = Value::Null;
        return;
    }
    let mut previous = json!({"id":id,"at":now,"rx":nic.rx,"tx":nic.tx});
    if let Some(counts) = nic.faults {
        previous["faults"] = json!(counts);
        data["packet_totals"] = json!(counts);
        if old["id"] == id && old["faults"].is_array() && (repeated || recent(&old, now, period)) {
            let valid: [bool; 4] =
                std::array::from_fn(|i| old["faults"][i].as_u64().is_some_and(|v| v <= counts[i]));
            data["packet_continuous"] = json!(valid);
        }
    }
    for (key, count) in [("rx", nic.rx), ("tx", nic.tx)] {
        data[format!("network.{key}_bytes")] = json!(count);
        let before = old["id"]
            .as_str()
            .zip(old["at"].as_i64())
            .zip(old[key].as_u64())
            .map(|((generation, at), count)| Counter {
                generation,
                at,
                count,
            });
        let current = Counter {
            generation: &id,
            at: now,
            count,
        };
        let speed = if repeated {
            old["speed"][key].as_f64()
        } else {
            rate(before, Some(current), period)
        };
        if let Some(speed) = speed {
            previous["speed"][key] = json!(speed);
            data[format!("network.{key}")] = json!(speed);
        }
    }
    if repeated {
        data["repeated_nic"] = json!(true);
    } else {
        ctx.cache_put("monitoring.nic", previous, 3601);
    }
}

// Linux compte les pages échangées, dont la taille dépend du noyau hôte.
fn swap_io(ctx: &Context, root: &Path, now: i64, generation: &str, data: &mut Value) -> Option<()> {
    use crate::monitoring_history::{Counter, rate};
    let raw = text(&root.join("proc/vmstat"), 128 * 1024)?;
    // SAFETY: sysconf lit un paramètre scalaire, sans pointeur ni tampon.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page <= 0 {
        return None;
    }
    let prior = ctx.cache_get("monitoring.swap").unwrap_or_default();
    let mut next = json!({"id":generation,"at":now});
    let period = interval(ctx, "cpu", "ram", 5);
    for (field, key) in [("pswpin ", "swap_in"), ("pswpout ", "swap_out")] {
        let mut values = raw.lines().filter_map(|line| line.strip_prefix(field));
        let Some(count) = values.next().and_then(|n| n.trim().parse::<u64>().ok()) else {
            continue;
        };
        if values.next().is_some() {
            continue;
        }
        next[key] = json!(count);
        data["swap_totals"][key] = json!(count.checked_mul(page as u64));
        let before = prior["id"]
            .as_str()
            .zip(prior["at"].as_i64())
            .zip(prior[key].as_u64())
            .map(|((generation, at), count)| Counter {
                generation,
                at,
                count,
            });
        if let Some(pages) = rate(
            before,
            Some(Counter {
                generation,
                at: now,
                count,
            }),
            period,
        ) {
            data[format!("ram.{key}")] = json!(pages * page as f64);
        }
    }
    ctx.cache_put("monitoring.swap", next, 3601);
    Some(())
}

fn probe_system(
    ctx: &Context,
    now: i64,
    generation: Option<&str>,
    data: &mut Value,
) -> Option<(i64, f64)> {
    use crate::smart_wire::{HOST_PERIOD, Kind};
    let snapshot = ctx.sonde(now);
    // Sans grappe, exposer les seuls emplacements déclarés dans Stockage.
    // Réutiliser la lecture système, sans solliciter la source RAID ni Beszel.
    if ctx.sonde_smart()
        && ctx.owns("volumes", "storage")
        && !ctx.owns("volumes", "raid")
        && let Some(n) = ctx
            .env("PORTAL_SMART_COUNT")
            .ok()
            .and_then(|v| crate::smart_wire::count(&v))
    {
        data["standalone"] = Value::Array(
            (0..n)
                .map(|i| {
                    let mut item = json!({"slot":i+1,"smart":"unavailable","ok":null});
                    if let Some(s) = &snapshot {
                        super::smart_observation(&mut item, &s.disks[i], s.checked, now, true);
                    }
                    item
                })
                .collect(),
        );
    }
    let Some(h) = snapshot.and_then(|s| s.host) else {
        data["host"] = json!({"state":"unavailable"});
        return None;
    };
    if !h.current(now) {
        data["host"] = json!({"state":"stale"});
        return None;
    }
    data["host"] = json!({"state":"current","at":h.at,"uptime":h.uptime,"sensors":h.sensors,
        "link":h.network.and_then(|n|n.link)});
    if let Ok(seconds) = h.uptime {
        data["cpu.uptime"] = json!(seconds);
    }
    if let Some(Ok([established, waiting])) = h.tcp {
        data["network.tcp_established"] = json!(established);
        data["network.tcp_time_wait"] = json!(waiting);
    }
    if let (Ok(nic), Some(id)) = (h.network, generation) {
        // La sonde échantillonne à son rythme, le Portail peut la lire moins souvent.
        let cadence = HOST_PERIOD.max(interval(ctx, "cpu", "ram", 5));
        traffic(ctx, h.at, &format!("probe/{id}"), nic, cadence, data);
    }
    let sensors = h.sensors.as_ref().ok()?;
    for s in sensors {
        if s.kind == Kind::Temperature
            && let Ok(v) = s.value
        {
            data[format!("cpu.sensor{}_{}", s.chip, s.channel)] = json!(f64::from(v) / 1000.);
        }
    }
    let mut packages = sensors.iter().filter(|v| v.kind == Kind::Package);
    let point = packages.next()?;
    if packages.next().is_some() {
        return None;
    }
    Some((h.at, temperature_celsius(&point.value.ok()?.to_string())?))
}

pub(crate) fn system(ctx: &Context, root: &Path, now: i64) -> Result<Value> {
    let Some(mounts) = Mounts::read(root) else {
        for key in ["monitoring.ticks", "monitoring.swap", "monitoring.nic"] {
            ctx.cache_put(key, Value::Null, 0);
        }
        return Err("unavailable");
    };
    let mut summary = json!({});
    let mut data = json!({});
    let generation = boot(root);
    let sonde = ctx.sonde_configured();
    // Une lecture manquée rompt la continuité, même si la lecture suivante
    // arrive avant la limite de temps. Les autres familles restent autonomes.
    let cpu = generation
        .as_deref()
        .filter(|_| mounts.proc_files(&["/proc/stat"]));
    if cpu
        .and_then(|id| processor(ctx, root, now, id, &mut data))
        .is_none()
    {
        ctx.cache_put("monitoring.ticks", Value::Null, 0);
    }
    if let Some(value) = data["cpu.busy"].as_f64() {
        summary["cpu"] = json!(value.round_ties_even() as i64);
    }
    if !sonde
        && let Some(id) = cpu
        && mounts.proc_files(&["/proc/net", "/proc/net/dev", "/proc/self/net/dev"])
    {
        network(ctx, root, now, id, &mut data);
    }
    if mounts.proc_files(&["/proc/meminfo"])
        && let Some(m) = text(&root.join("proc/meminfo"), 128 * 1024)
            .as_deref()
            .and_then(host_memory)
    {
        let used = 100. * m.used_bytes as f64 / m.total_bytes as f64;
        summary["ram"] = json!(used.round_ties_even() as i64);
        data["ram.percent"] = json!(used);
        for (key, value) in [
            ("used", m.used_bytes),
            ("free", m.available_bytes),
            ("total", m.total_bytes),
        ] {
            summary[key] = json!(value as f64 / 1e9);
            data[format!("ram.{key}")] = json!(value);
        }
        for (key, value) in [
            ("cache", m.cache_bytes),
            ("buffers", m.buffers_bytes),
            ("swap", m.swap_used_bytes),
            ("swap_total", m.swap_total_bytes),
        ] {
            if let Some(v) = value {
                data[format!("ram.{key}")] = json!(v);
            }
        }
    }
    if !mounts.proc_files(&["/proc/vmstat"])
        || generation
            .as_deref()
            .and_then(|id| swap_io(ctx, root, now, id, &mut data))
            .is_none()
    {
        ctx.cache_put("monitoring.swap", Value::Null, 0);
    }
    if mounts.proc_files(&["/proc/loadavg"])
        && let Some(loads) = text(&root.join("proc/loadavg"), 256)
            .as_deref()
            .and_then(load)
    {
        for (suffix, load) in [1, 5, 15].into_iter().zip(loads) {
            data[format!("cpu.load{suffix}")] = json!(load);
        }
    }
    let measured = if sonde {
        probe_system(ctx, now, generation.as_deref(), &mut data)
    } else {
        temperature(root).map(|t| (now, t))
    };
    if data.get("network.rx_bytes").is_none() {
        // Une absence interrompt le débit. Un null explicite de traffic a
        // déjà écarté les compteurs et garde la borne de temps à respecter.
        ctx.cache_put("monitoring.nic", Value::Null, 0);
    }
    if let Some((at, t)) = measured {
        data["cpu.temperature"] = json!(t);
        summary["temp"] = json!(t);
        summary["_tempAt"] = json!(at);
        summary["temperatures"] = json!([[at, t]]);
    }
    if data.as_object().is_none_or(|o| o.is_empty()) {
        return Err("unavailable");
    }
    Ok(json!({"system":summary,"_monitoring":data,"_observed_at":now}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seed(root: &Path, file: &str, content: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    const MOUNT: &str = "17 2 0:18 / /proc rw - proc proc rw\n";
    const BOOT: &str = "55555555-eeee-4444-9999-000000000001";
    fn host() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        seed(root, "proc/self/mountinfo", MOUNT);
        seed(root, "proc/sys/kernel/random/boot_id", BOOT);
        seed(
            root,
            "proc/stat",
            "cpu 100 0 0 100 0 0 0 0 10 5\ncpu0 50 0 0 50 0 0 0 0",
        );
        seed(
            root,
            "proc/meminfo",
            "MemTotal: 1024 kB\nMemAvailable: 256 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
        );
        seed(root, "proc/loadavg", "0.5 0.6 0.7 2/100 9");
        seed(root, "sys/class/hwmon/hwmon0/name", "coretemp\n");
        seed(root, "sys/class/hwmon/hwmon0/temp1_label", "Package id 0");
        seed(root, "sys/class/hwmon/hwmon0/temp1_input", "42500");
        temp
    }
    #[test]
    fn host_cache_buffers_and_swap_need_independent_counters() {
        let temp = host();
        let root = temp.path();
        let ctx = Context::mock(120, |_, _| panic!("hors réseau"));
        let read = |now| system(&ctx, root, now).unwrap()["_monitoring"].clone();
        assert!(read(100)["ram.buffers"].is_null());
        seed(
            root,
            "proc/meminfo",
            "MemTotal: 1024 kB\nMemAvailable: 256 kB\nSwapTotal: 512 kB\nSwapFree: 64 kB\nCached: 180 kB\nSReclaimable: 20 kB\nShmem: 10 kB\nBuffers: 12 kB\n",
        );
        let counters = |t, ins, outs| {
            seed(
                root,
                "proc/vmstat",
                &format!("pgfault 0\npswpin {ins}\npswpout {outs}\n"),
            );
            read(t)
        };
        let first = counters(105, 10, 20);
        assert_eq!(first["ram.cache"], 190 * 1024);
        assert_eq!(first["ram.buffers"], 12 * 1024);
        assert!(first["ram.swap_in"].is_null());
        let next = counters(110, 20, 20);
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        assert_eq!(next["ram.swap_in"], 2. * page as f64);
        assert_eq!(next["ram.swap_out"], 0.);
        let reset = counters(115, 0, 25);
        assert!(reset["ram.swap_in"].is_null());
        assert_eq!(reset["ram.swap_out"], page as f64);
        for id in ["buffers", "swap_in", "swap_out"] {
            assert!(super::super::allowed("ram", id));
        }
        assert!(counters(126, 1, 26)["ram.swap_out"].is_null());
        seed(
            root,
            "proc/sys/kernel/random/boot_id",
            "00000000-1111-2222-3333-444444444444",
        );
        assert!(counters(131, 3, 28)["ram.swap_in"].is_null());
        seed(
            root,
            "proc/self/mountinfo",
            &format!("{MOUNT}18 2 0:27 / /proc/vmstat rw - tmpfs tmpfs rw\n"),
        );
        assert!(counters(136, 5, 30)["ram.swap_in"].is_null());
    }

    #[test]
    fn sonde_system_uses_source_time_and_never_blends_a_local_fallback() {
        use std::sync::Arc;
        let temp = host();
        let root = temp.path();
        let mut ctx = Context::mock(120, |service, path| {
            assert_eq!((service, path), ("sonde", "/snapshot"));
            Err("unavailable")
        });
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
            ]
            .into(),
        ));
        let read = |now| system(&ctx, root, now).unwrap();
        let unreachable = read(120);
        assert!(unreachable["system"]["temp"].is_null());
        assert_eq!(unreachable["_monitoring"]["host"]["state"], "unavailable");
        let inject = |at, uptime, rx| {
            ctx.cache_put("monitoring.sonde",json!({"version":1,"checked":20,"disks":[],
            "host":{"at":at,"uptime":{"Ok":uptime},"network":{"Ok":{"index":2,"link":{"Ok":"up"},"rx":rx,"tx":0}},
              "sensors":{"Ok":[{"chip":0,"channel":1,"kind":"package","value":{"Ok":36500}},
              {"chip":8,"channel":3,"kind":"temperature","value":{"Ok":-1250}},
              {"chip":8,"channel":2,"kind":"fan","value":{"Ok":1000}}]}}}),60);
        };
        inject(120, 100, 10);
        let measured = read(121);
        assert_eq!(measured["system"]["_tempAt"], 120);
        assert_eq!(measured["system"]["temp"], 36.5);
        assert_eq!(measured["_monitoring"]["cpu.uptime"], 100);
        assert_eq!(measured["_monitoring"]["cpu.sensor8_3"], -1.25);
        assert!(measured["_monitoring"]["cpu.sensor0_1"].is_null());
        assert!(measured["_monitoring"]["cpu.sensor8_2"].is_null());
        assert!(measured["_monitoring"]["network.rx"].is_null());
        assert!(
            !measured["_monitoring"]["host"]
                .to_string()
                .contains("index")
        );
        inject(150, 130, 310);
        for at in [151, 156] {
            assert_eq!(read(at)["_monitoring"]["network.rx"], 10.);
        }
        seed(
            root,
            "proc/sys/kernel/random/boot_id",
            "55555555-eeee-4444-9999-000000000002",
        );
        inject(180, 7, 500);
        assert!(read(180)["_monitoring"]["network.rx"].is_null());
        let aged = read(180 + crate::smart_wire::HOST_AGE);
        assert!(aged["_monitoring"]["cpu.uptime"].is_null() && aged["system"]["temp"].is_null());
        assert_eq!(aged["_monitoring"]["host"]["state"], "stale");
    }

    #[test]
    fn host_tcp_counts_survive_a_missing_interface_but_not_expiry() {
        let mut ctx = Context::mock(120, |_, _| panic!("aucun accès réseau"));
        ctx.inputs = Some(std::sync::Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
            ]
            .into(),
        ));
        ctx.cache_put(
            "monitoring.sonde",
            json!({"version":1,"checked":20,"disks":[],
            "host":{"at":120,"uptime":{"Ok":90},"network":{"Err":"missing"},
            "tcp":{"Ok":[15,0]},"sensors":{"Err":"missing"}}}),
            60,
        );
        let mut current = json!({});
        probe_system(&ctx, 121, None, &mut current);
        assert_eq!(current["network.tcp_established"], 15);
        assert_eq!(current["network.tcp_time_wait"], 0);
        assert!(current["network.rx"].is_null());
        let mut expired = json!({});
        probe_system(&ctx, 120 + crate::smart_wire::HOST_AGE, None, &mut expired);
        assert!(expired["network.tcp_established"].is_null());
        assert!(expired["network.tcp_time_wait"].is_null());
    }

    #[test]
    fn probe_network_reordered_or_conflicting_readings_cannot_be_a_baseline() {
        for late in [149, 150] {
            let temp = host();
            let root = temp.path();
            let mut recorder = super::super::Recorder::start(root);
            let mut ctx = Context::mock(242, |_, _| panic!("accès extérieur"));
            ctx.inputs = Some(std::sync::Arc::new(
                [
                    ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                    ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
                ]
                .into(),
            ));
            let mut inspect = |now, at, rx| {
                ctx.cache_put("monitoring.sonde",json!({"version":1,"checked":20,"disks":[],
                    "host":{"at":at,"uptime":{"Ok":at-5},"network":{"Ok":{"index":2,"link":{"Ok":"up"},"rx":rx,"tx":0,
                    "faults":[rx,0,0,0]}},"sensors":{"Err":"missing"}}}),60);
                let mut frame = system(&ctx, root, now).unwrap();
                let result = frame["_monitoring"].clone();
                recorder.observe(&ctx, "system", &mut frame, now, 120);
                result
            };
            assert!(inspect(121, 120, 10)["network.rx"].is_null());
            assert_eq!(inspect(151, 150, 310)["network.rx"], 10.);
            assert_eq!(inspect(156, 150, 310)["network.rx"], 10.);
            for now in [161, 166] {
                let v = inspect(now, late, 5);
                assert!(v["network.rx_bytes"].is_null(), "{now} : {v}");
                assert!(v["packet_totals"].is_null());
                assert_eq!(v["ram.percent"], 75.);
            }
            let first = inspect(181, 180, 610);
            assert_eq!(first["network.rx_bytes"], 610);
            assert!(first["network.rx"].is_null());
            assert!(first["packet_continuous"].is_null());
            let next = inspect(211, 210, 910);
            assert_eq!(next["network.rx"], 10.);
            assert_eq!(next["network.tx"], 0.);
            assert_eq!(next["packet_continuous"][0], true);
            inspect(241, 240, 1210);
            drop(recorder);
            let db = crate::monitoring_history::History::reader(root).unwrap();
            for (key, n) in [
                ("network.rx", 10.),
                ("network.tx", 0.),
                ("network.rx_errors", 600.),
            ] {
                let rows = db.read(key, 242, 100, 243).unwrap();
                assert_eq!(
                    rows.iter().map(|p| (p.at, p.mean())).collect::<Vec<_>>(),
                    [(240, n)],
                    "{key}"
                );
            }
        }
    }

    #[test]
    fn probe_network_follows_the_configured_reader_interval_and_stops_at_gaps() {
        let temp = host();
        let root = temp.path();
        let cache = std::sync::Arc::default();
        let mut cfg = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        cfg.collectes = [("cpu".into(), 120), ("ram".into(), 300)].into();
        let settings = std::sync::Arc::new(cfg);
        let inputs = std::sync::Arc::<crate::origins::Inputs>::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
            ]
            .into(),
        );
        let mut recorder = super::super::Recorder::start(root);
        for at in [120, 240, 360, 480, 600, 900] {
            let mut ctx = Context::mock(at + 2, |_, _| panic!("aucun accès distant"));
            ctx.cache = std::sync::Arc::clone(&cache);
            ctx.settings = Some(settings.clone());
            ctx.inputs = Some(inputs.clone());
            let nic = if at == 360 {
                json!({"Err":"unavailable"})
            } else {
                json!({"Ok":{"index":2,"link":{"Ok":"up"},"rx":at*10,"tx":0,
                    "faults":[at/60,0,0,0]}})
            };
            ctx.cache_put(
                "monitoring.sonde",
                json!({"version":1,"checked":20,"disks":[],
                    "host":{"at":at,"uptime":{"Ok":at-5},"network":nic,"sensors":{"Err":"missing"}}}),
                60,
            );
            let mut frame = system(&ctx, root, at + 2).unwrap();
            let speed = frame["_monitoring"]["network.rx"].as_f64();
            let expected = matches!(at, 240 | 600).then_some(10.);
            assert_eq!(speed, expected, "lecture à {at}");
            if at < 900 {
                recorder.observe(&ctx, "system", &mut frame, at + 2, 120);
            }
        }
        drop(recorder);
        let db = crate::monitoring_history::History::reader(root).unwrap();
        for (key, value) in [
            ("network.rx", 10.),
            ("network.tx", 0.),
            ("network.rx_errors", 2.),
        ] {
            let points = db.read(key, 902, 100, 903).unwrap();
            assert_eq!(
                points.iter().map(|p| (p.at, p.mean())).collect::<Vec<_>>(),
                [(240, value), (600, value)],
                "{key}"
            );
        }
    }

    #[test]
    fn sonde_without_declared_array_only_feeds_the_private_storage_view() {
        use std::sync::Arc;
        let temp = host();
        let data = tempfile::tempdir().unwrap();
        let mut ctx = Context::mock(120, |service, path| {
            assert_eq!((service, path), ("sonde", "/snapshot"));
            Ok(include_bytes!("../../sonde/raid-01.json").to_vec())
        });
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("1".to_owned())),
            ]
            .into(),
        ));
        ctx.active = Some(Arc::new(
            ["cpu", "ram", "storage"].map(str::to_owned).into(),
        ));
        let mut frame = system(&ctx, temp.path(), 120).unwrap();
        let mut recorder = crate::monitoring::Recorder::start(data.path());
        recorder.observe(&ctx, "system", &mut frame, 120, 5);
        let current = ctx.cache_get("monitoring.live.system").unwrap();
        assert_eq!(current["standalone"][0]["smart"], "failed");
        assert_eq!(current["standalone"][0]["smartAt"], 100);
        assert!(current["standalone"][0].get("block").is_none());
        for key in ["raid", "disks", "standalone", "_monitoring", "raidSmart"] {
            assert!(frame.get(key).is_none());
        }
        assert!(!current["values"].to_string().contains("failed"));
        Arc::make_mut(ctx.active.as_mut().unwrap()).insert("raid".into());
        let attached = system(&ctx, temp.path(), 121).unwrap();
        assert!(attached["_monitoring"].get("standalone").is_none());
    }

    #[test]
    fn native_counter_gaps_need_two_observations_after_recovery() {
        let temp = host();
        let root = temp.path();
        let ctx = Context::mock(140, |_, _| panic!("aucun accès extérieur"));
        let read = |now, cpu: &str, swap: &str| {
            seed(root, "proc/stat", cpu);
            seed(root, "proc/vmstat", swap);
            system(&ctx, root, now).unwrap()
        };
        read(100, "cpu 100 0 0 100 0 0 0 0", "pswpin 2\npswpout 2");
        let gap = read(105, "cpu 10", "pswpin 3\npswpout 2");
        assert!(gap["system"]["cpu"].is_null());
        assert_eq!(gap["_monitoring"]["ram.swap_out"], 0.);
        let mut recovered = read(110, "cpu 130 0 0 110 0 0 0 0", "pswpin 4\npswpout 2");
        assert_eq!(recovered["system"]["ram"], 75);
        assert!(recovered["system"]["cpu"].is_null(), "CPU après un trou");
        assert!(recovered["_monitoring"]["ram.swap_in"].as_f64().unwrap() > 0.);
        let mut recorder = super::super::Recorder::start(root);
        recorder.observe(&ctx, "system", &mut recovered, 110, 5);
        let live = ctx.cache_get("monitoring.live.system").unwrap();
        assert!(live["values"]["cpu.busy"].is_null());
        assert_eq!(live["values"]["ram.percent"], 75.);
        drop(recorder);
        let db = crate::monitoring_history::History::reader(root).unwrap();
        assert!(db.read("cpu.busy", 140, 100, 141).unwrap().is_empty());
        assert_eq!(db.read("ram.percent", 140, 100, 141).unwrap().len(), 1);
        fs::remove_file(root.join("proc/vmstat")).unwrap();
        seed(root, "proc/stat", "cpu 140 0 0 120 0 0 0 0");
        let gap = system(&ctx, root, 115).unwrap();
        assert_eq!(gap["system"]["cpu"], 50);
        assert!(gap["_monitoring"]["ram.swap_in"].is_null());
        let again = read(120, "cpu 150 0 0 130 0 0 0 0", "pswpin 6\npswpout 2");
        assert!(again["_monitoring"]["ram.swap_in"].is_null());
        assert!(again["_monitoring"]["ram.swap_out"].is_null());
        ctx.cache_put("monitoring.nic", json!({"at":120}), 60);
        fs::remove_file(root.join("proc/self/mountinfo")).unwrap();
        assert!(system(&ctx, root, 125).is_err());
        assert!(ctx.cache_get("monitoring.nic").is_none());
        seed(root, "proc/self/mountinfo", MOUNT);
        let back = read(130, "cpu 210 0 0 150 0 0 0 0", "pswpin 9\npswpout 3");
        assert!(back["system"]["cpu"].is_null());
        assert!(back["_monitoring"]["ram.swap_out"].is_null());
        let stable = read(135, "cpu 220 0 0 180 0 0 0 0", "pswpin 9\npswpout 3");
        assert_eq!(stable["system"]["cpu"], 25);
        assert_eq!(stable["_monitoring"]["ram.swap_out"], 0.);
    }

    #[test]
    fn host_sensor_fault_makes_a_gap_until_the_input_is_valid_again() {
        let temp = host();
        let root = temp.path();
        let mut recorder = super::super::Recorder::start(root);
        for (at, flag, value, temp) in [
            (120, "alarm", "1", Some(42.5)),
            (180, "fault", "1", None),
            (240, "fault", "bad", None),
            (300, "fault", "0", Some(42.5)),
            (360, "enable", "0", None),
            (420, "enable", "1", Some(42.5)),
        ] {
            let ctx = Context::mock(at, |_, _| panic!("accès externe"));
            seed(root, &format!("sys/class/hwmon/hwmon0/temp1_{flag}"), value);
            let mut frame = system(&ctx, root, at).unwrap();
            assert_eq!(frame["system"]["temp"].as_f64(), temp, "à {at}");
            assert_eq!(frame["system"]["ram"], 75);
            recorder.observe(&ctx, "system", &mut frame, at, 60);
        }
        drop(recorder);
        let db = crate::monitoring_history::History::reader(root).unwrap();
        let readings = db.read("cpu.temperature", 420, 100, 421).unwrap();
        assert_eq!(
            readings.iter().map(|p| p.at).collect::<Vec<_>>(),
            [120, 300, 420]
        );
    }

    #[test]
    fn native_cpu_memory_reset_and_scope() {
        let ctx = Context::offline();
        let temp = host();
        let root = temp.path();
        let first = system(&ctx, root, 100).unwrap();
        assert_eq!(first["system"]["ram"], 75);
        assert!(first["system"]["cpu"].is_null());
        assert_eq!(first["_monitoring"]["ram.free"], 262144);
        assert_eq!(first["_monitoring"]["ram.swap"], 0);
        assert!(first["_monitoring"]["ram.cache"].is_null());
        assert_eq!(first["_monitoring"]["cpu.load5"], 0.6);
        assert_eq!(first["system"]["temp"], 42.5);
        seed(
            root,
            "proc/stat",
            "cpu 110 0 10 140 20 0 0 0 10 5\ncpu0 60 0 0 60 0 0 0 0",
        );
        let v = system(&ctx, root, 105).unwrap();
        assert_eq!(v["system"]["cpu"], 25);
        assert_eq!(v["_monitoring"]["cpu.iowait"], 25.);
        assert_eq!(v["_monitoring"]["cpu.core0"], 50.);
        seed(root, "proc/stat", "cpu 1 0 10 230 20 0 0 0");
        assert!(system(&ctx, root, 110).unwrap()["system"]["cpu"].is_null());
        seed(root, "proc/stat", "cpu 20 0 10 300 20 0 0 0");
        seed(
            root,
            "proc/sys/kernel/random/boot_id",
            &BOOT.replace("0001", "0002"),
        );
        assert!(system(&ctx, root, 115).unwrap()["system"]["cpu"].is_null());
        seed(root, "proc/stat", "cpu 60 0 10 340 20 0 0 0");
        assert!(system(&ctx, root, 190).unwrap()["system"]["cpu"].is_null());
        seed(
            root,
            "proc/self/mountinfo",
            &format!("{MOUNT}18 2 1:0 / /proc/meminfo ro - fuse.lxcfs lxcfs ro\n"),
        );
        assert!(system(&ctx, root, 195).unwrap()["system"]["ram"].is_null());
        assert!(host_memory("MemTotal: 1 kB\nMemAvailable: 2 kB").is_none());
        assert!(host_memory("MemTotal: 0 kB\nMemAvailable: 0 kB").is_none());
        assert!(host_memory("MemTotal: 12 MB\nMemAvailable: 3 kB").is_none());
    }
    #[test]
    fn cpu_history_spans_the_recording_interval_and_rejects_an_intermediate_reset() {
        let temp = host();
        let root = temp.path();
        let ctx = Context::mock(200, |_, _| panic!("aucun accès distant"));
        let mut recorder = super::super::Recorder::start(root);
        for i in 0..=12 {
            let at = 140 + i * 5;
            let user = 100 + i.min(11) * 5;
            let idle = 100 + (i - 11).max(0) * 5;
            let reset = if i == 3 { 0 } else { user };
            seed(
                root,
                "proc/stat",
                &format!(
                    "cpu {user} 0 0 {idle} 0 0 0 0\ncpu0 {user} 0 0 {idle} 0 0 0 0\ncpu1 {reset} 0 0 {idle} 0 0 0 0\ncpu2 0 0 0 {at} 0 0 0 0"
                ),
            );
            let mut frame = system(&ctx, root, at).unwrap();
            recorder.observe(&ctx, "system", &mut frame, at, 5);
            assert!(frame.get("_monitoring").is_none());
        }
        let cached = ctx.cache_get("monitoring.live.system").unwrap();
        assert_eq!(cached["values"]["cpu.busy"], 0.);
        assert_eq!(cached["values"]["cpu.core0"], 0.);
        assert!(!cached.to_string().contains(BOOT));
        drop(recorder);
        let db = crate::monitoring_history::History::reader(root).unwrap();
        let read = |key| db.read(key, 200, 140, 201).unwrap();
        for key in ["cpu.busy", "cpu.user", "cpu.core0"] {
            let points = read(key);
            assert_eq!(points.len(), 1);
            let value = points[0].mean();
            assert!((value - 100. * 55. / 60.).abs() < 1e-10, "{key}: {value}");
        }
        assert!((read("cpu.idle")[0].mean() - 100. / 12.).abs() < 1e-10);
        assert!(read("cpu.core1").is_empty());
        assert_eq!(read("cpu.core2")[0].mean(), 0.);
    }
    #[test]
    fn host_packet_faults_are_counts_between_recorded_samples() {
        use crate::monitoring_history::History;
        let temp = host();
        let root = temp.path();
        let ctx = Context::mock(200, |_, _| panic!("hors réseau"));
        seed(root, "sys/class/net/eno1/ifindex", "1");
        fs::create_dir(root.join("sys/class/net/eno1/device")).unwrap();
        let mut recorder = super::super::Recorder::start(root);
        for t in (140..=200).step_by(5) {
            let (rx, tx, drop) = match t {
                140 => (10, 9, 65),
                145 => (20, 2, 70),
                _ => (21, 12, 71),
            };
            let received = if t == 140 { 100 } else { 700 };
            let sent = match t {
                140 => 200,
                145 => 0,
                _ => 250,
            };
            let pages = if t == 140 { 5 } else { 125 };
            seed(root, "proc/vmstat", &format!("pswpin {pages}\npswpout 2\n"));
            seed(
                root,
                "proc/net/dev",
                &format!("h\nh\neno1: {received} 8 {rx} {drop} 0 0 0 0 {sent} 6 {tx} 7 0 0 0 0\n"),
            );
            let mut f = system(&ctx, root, t).unwrap();
            recorder.observe(&ctx, "system", &mut f, t, 5);
            assert!(f.get("_monitoring").is_none());
        }
        drop(recorder);
        let db = History::reader(root).unwrap();
        let read = |suffix| {
            db.read(&format!("network.{suffix}"), 200, 100, 201)
                .unwrap()
        };
        for (key, n) in [("rx_errors", 11.), ("rx_dropped", 6.), ("tx_dropped", 0.)] {
            let points = read(key);
            assert_eq!(points.len(), 1, "{key}");
            assert_eq!(points[0].mean(), n);
            assert!(super::super::allowed("network", key));
        }
        assert!(read("tx_errors").is_empty());
        let current = ctx.cache_get("monitoring.live.system").unwrap();
        assert_eq!(current["values"]["network.rx"], 0.);
        assert_eq!(current["values"]["ram.swap_in"], 0.);
        assert_eq!(read("rx")[0].mean(), 10.);
        assert!(read("tx").is_empty(), "reset entre deux points retenus");
        assert_eq!(read("tx_bytes").last().unwrap().mean(), 250.);
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f64;
        let swap = |key| db.read(key, 200, 100, 201).unwrap()[0].mean();
        assert_eq!(swap("ram.swap_in"), 2. * page);
        assert_eq!(swap("ram.swap_out"), 0.);
    }
    #[test]
    fn native_network_never_adds_virtual_and_physical_counters() {
        let temp = host();
        let root = temp.path();
        let ctx = Context::offline();
        let row = |name: &str, n: u64| format!("{name}: {n} 0 0 0 0 0 0 0 200 0 0 0 0 0 0 0\n");
        let measure = |at, n| {
            seed(
                root,
                "proc/net/dev",
                &format!("h\nh\n{}{}", row("eno1", n), row("veth0", 1000000)),
            );
            system(&ctx, root, at).unwrap()["_monitoring"].clone()
        };
        assert!(measure(100, 10)["network.rx_bytes"].is_null());
        seed(root, "sys/class/net/eno1/ifindex", "1");
        fs::create_dir(root.join("sys/class/net/eno1/device")).unwrap();
        assert!(measure(105, 10)["network.rx"].is_null());
        let next = measure(110, 110);
        assert_eq!(next["network.rx"], 20.);
        assert_eq!(next["network.tx"], 0.);
        assert!(measure(115, 1)["network.rx"].is_null());
        seed(root, "sys/class/net/eno1/ifindex", "2");
        assert!(measure(120, 400)["network.rx"].is_null());
        fs::create_dir_all(root.join("sys/class/net/veth0/device")).unwrap();
        assert!(measure(125, 600)["network.rx"].is_null());
    }
}
