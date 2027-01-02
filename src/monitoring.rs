//! Un seul relevé par tâche du moteur. Seules les séries autorisées vont dans
//! SQLite. Les données instantanées privées expirent avec la collecte.
pub(crate) mod containers;
pub(crate) mod linux;
#[cfg(test)]
pub(crate) mod physical;
#[cfg(test)]
#[path = "../sonde/host.rs"]
mod probe_host;
#[cfg(test)]
#[path = "../sonde/storage.rs"]
pub(crate) mod probe_storage;
#[cfg(test)]
#[path = "../sonde/system.rs"]
pub(crate) mod sampler;

use crate::{
    Context,
    journal::Collection,
    monitoring_history::{FILE, History, MIN_INTERVAL, Sample},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::mpsc::{self, SyncSender},
    thread,
    time::Instant,
};

pub(crate) fn counters_until(stamp: &Value, now: i64) -> Option<i64> {
    let at = stamp.as_i64()?;
    let end = at.saturating_add(crate::smart_wire::SYSTEM_PERIOD * 3);
    (at > 0 && at <= now && now < end).then_some(end)
}

pub(crate) const BLOCK_AGE: i64 = crate::smart_wire::storage::PERIOD * 3;

pub(crate) fn block_time(value: &Value, now: i64) -> Option<i64> {
    value
        .as_i64()
        .filter(|t| *t > 0 && *t <= now && now - *t < BLOCK_AGE)
}

pub(crate) fn volume_io(name: &str) -> bool {
    name.split_once('_').is_some_and(|(role, metric)| {
        crate::smart_wire::VOLUMES.contains(&role) && io_metric(metric)
    })
}

pub(crate) const IO_SECTIONS: [&str; 5] = [
    "raid",
    "storage",
    "storage.root",
    "storage.home",
    "storage.data",
];

const IO_RATES: [&str; 11] = [
    "read",
    "write",
    "iops",
    "queue",
    "io_ms",
    "busy",
    "latency",
    "read_time",
    "write_time",
    "read_wait",
    "write_wait",
];

fn io_metric(name: &str) -> bool {
    matches!(name, "read_bytes" | "write_bytes") || IO_RATES.contains(&name)
}

pub(crate) fn io_key(section: &str, metric: &str) -> String {
    if section.starts_with("storage.") {
        format!("{section}_{metric}")
    } else {
        format!("{section}.{metric}")
    }
}

pub(crate) fn io_delta(
    a: [u64; 8],
    b: [u64; 8],
    seconds: f64,
    section: &str,
    data: &mut Value,
) -> Option<()> {
    if !seconds.is_finite() || seconds <= 0. {
        return None;
    }
    let mut d = [0.; 8];
    for i in 0..8 {
        d[i] = b[i].checked_sub(a[i])? as f64;
    }
    let ms = seconds * 1000.;
    let mut set = |name: &str, n: f64| data[io_key(section, name)] = json!(n);
    set("read", 512. * d[1] / seconds);
    set("write", 512. * d[4] / seconds);
    set("iops", (d[0] + d[3]) / seconds);
    set("queue", d[7] / ms);
    set("io_ms", d[6]);
    // Les durées de requêtes se cumulent en parallèle et peuvent dépasser
    // le temps écoulé. Une attente moyenne sans opération reste inconnue.
    set("read_time", 100. * d[2] / ms);
    set("write_time", 100. * d[5] / ms);
    if d[0] > 0. {
        set("read_wait", d[2] / d[0]);
    }
    if d[3] > 0. {
        set("write_wait", d[5] / d[3]);
    }
    if d[6] <= ms {
        set("busy", 100. * d[6] / ms);
    }
    if d[0] + d[3] > 0. {
        set("latency", (d[2] + d[5]) / (d[0] + d[3]));
    }
    Some(())
}

pub(crate) fn sensor(key: &str) -> Option<(u8, u8)> {
    let (a, b) = key.strip_prefix("sensor")?.split_once('_')?;
    let chip = a.parse::<u8>().ok()?;
    let channel = b.parse::<u8>().ok()?;
    ((1..=64).contains(&channel) && key == format!("sensor{chip}_{channel}"))
        .then_some((chip, channel))
}

pub(crate) fn allowed(section: &str, name: &str) -> bool {
    match (section, name) {
        (
            "cpu",
            "uptime" | "busy" | "user" | "nice" | "system" | "idle" | "iowait" | "irq" | "softirq"
            | "steal" | "load1" | "load5" | "load15" | "temperature",
        )
        | (
            "ram",
            "percent" | "used" | "free" | "total" | "cache" | "buffers" | "swap" | "swap_total"
            | "swap_in" | "swap_out",
        )
        | (
            "storage",
            "home" | "home_used" | "home_total" | "home_free" | "root" | "root_used" | "root_total"
            | "root_free" | "data" | "data_free" | "data_used" | "data_total",
        )
        | ("docker", "running" | "total")
        | ("raid", "progress" | "synced")
        | (
            "network",
            "rx" | "tx" | "rx_bytes" | "tx_bytes" | "rx_errors" | "tx_errors" | "rx_dropped"
            | "tx_dropped" | "tcp_established" | "tcp_time_wait",
        ) => true,
        ("storage", n) => {
            io_metric(n)
                || volume_io(n)
                || matches!(
                    n.split_once('_'),
                    Some(("root" | "data" | "home", "inodes" | "inodes_total"))
                )
        }
        ("raid", n) => io_metric(n),
        ("cpu", key) if sensor(key).is_some() => true,
        ("cpu", core) => core
            .strip_prefix("core")
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| n < 32 && core == format!("core{n}")),
        _ => false,
    }
}

/// Une panne est valable jusqu'au dernier échec attesté. Un succès exige
/// tous les membres et expire avec le plus ancien de leurs relevés.
#[derive(Default)]
pub(crate) struct SmartSummary {
    failure: Option<i64>,
    oldest: Option<i64>,
    partial: bool,
}

impl SmartSummary {
    pub(crate) fn observe(&mut self, disk: &Value, frame: &Value) -> Option<bool> {
        let Some((ok, at)) = smart_fact(disk, frame) else {
            self.partial = true;
            return None;
        };
        if ok {
            self.oldest = Some(at.min(self.oldest.unwrap_or(at)));
        } else {
            self.failure = self.failure.max(Some(at));
        }
        Some(ok)
    }

    pub(crate) fn checked(&self) -> Option<i64> {
        self.failure.or(self.oldest)
    }

    pub(crate) fn verdict(&self) -> Option<(bool, i64)> {
        if self.failure.is_none() && self.partial {
            return None;
        }
        self.checked().map(|t| (self.failure.is_none(), t))
    }
}

fn smart_fact(disk: &Value, frame: &Value) -> Option<(bool, i64)> {
    let checked = disk["smartAt"].as_i64()?;
    let observed = frame["observed"]["raid"].as_i64()?;
    let now = frame["timestamp"].as_i64()?;
    if checked > observed || observed > now || !crate::smart_wire::fresh(checked, now) {
        return None;
    }
    Some((disk["ok"].as_bool()?, checked))
}

// Le contrat privé ne transmet que le numéro d’emplacement et les valeurs vérifiées.
// Le noyau et la sonde peuvent fournir des capacités de portée différente.
pub(crate) fn smart_observation(
    entry: &mut Value,
    disk: &crate::smart_wire::Disk,
    checked: i64,
    now: i64,
    matched: bool,
) {
    use crate::smart_wire::{Health, fresh};
    let state = if !fresh(checked, now) {
        Health::Stale
    } else if !matched {
        Health::Unknown
    } else {
        disk.state
    };
    entry["smart"] = json!(state);
    entry["ok"] = Value::Null;
    if matches!(state, Health::Failed | Health::Passed) {
        entry["smartAt"] = json!(checked);
        entry["ok"] = json!(state == Health::Passed);
        entry["temp"] = json!(disk.celsius);
        if let Some(power) = disk.power {
            entry["power"] = json!(power);
        }
        if let Some(bytes) = disk.bytes {
            entry["size"] = json!((bytes as f64 * 10. / 1073741824.).round() / 10.);
        }
    }
}

// Réservé à la projection privée en mémoire. Aucun chemin, identifiant
// de bloc, champ du fournisseur SMART ou nom de disque dans les séries.
fn raid_disk(d: &mut Value) -> Value {
    let mut row = json!({"slot":d["slot"],"state":d["state"],"ok":d["ok"],"temp":d["temp"],
        "size":d["size"],"smart":d["smart"],"smartAt":d["smartAt"]});
    if let Some(power) = d.as_object_mut().and_then(|obj| obj.remove("power"))
        && d["ok"].is_boolean()
        && d["smartAt"].is_i64()
        && let Ok(v) = serde_json::from_value::<crate::smart_wire::Power>(power)
    {
        row["power"] = json!(v);
    }
    if let (Some(slot @ 1..=1024), Some(name)) = (d["slot"].as_u64(), d["label"].as_str())
        && matches!(d["state"].as_str(), Some("sync" | "fault" | "pending"))
        && crate::smart_wire::storage::safe_model(name)
    {
        row["display"] = json!(format!("{name} · n° {slot}"));
    }
    row
}

struct Batch {
    now: i64,
    at: i64,
    host_at: Option<i64>,
    fields: Value,
    containers: Vec<containers::Reading>,
}

fn persist(
    db: &mut Option<History>,
    path: &Path,
    batch: Batch,
) -> Result<(), crate::monitoring_history::Error> {
    if db.is_none() {
        *db = Some(History::open(path)?);
    }
    let points = batch
        .fields
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, value)| {
            Some(Sample {
                at: if matches!(id.as_str(), "cpu.temperature" | "cpu.uptime")
                    || id.starts_with("cpu.sensor")
                    || id.starts_with("network.")
                    || id
                        .strip_prefix("host.storage.")
                        .is_some_and(|name| !volume_io(name))
                {
                    batch.host_at.unwrap_or(batch.at)
                } else {
                    batch.at
                },
                series: id,
                value: value.as_f64()?,
            })
        })
        .collect::<Vec<_>>();
    let history = db.as_mut().unwrap();
    if batch.containers.is_empty() {
        history.record(batch.now, &points)?;
    } else {
        history.record_with_containers(
            batch.now,
            &points,
            Some(&crate::monitoring_history::ContainerBatch {
                at: batch.at,
                rows: &batch.containers,
            }),
        )?;
    }
    Ok(())
}

// Le minimum entre deux points s’applique à l’heure de la source. Une
// lecture trop rapprochée ne doit pas consommer des octets ou des erreurs
// que SQLite ne retiendra pas. Chaque sens peut redémarrer séparément.
#[derive(Clone, Copy, Default)]
struct CounterWindow {
    start: Option<(i64, u64)>,
    next: i64,
}

impl CounterWindow {
    fn delta(
        &mut self,
        time: i64,
        count: Option<u64>,
        continuous: bool,
        due: bool,
    ) -> Option<(u64, i64)> {
        if !continuous || count.is_none() {
            self.start = None;
        }
        if !due || time < self.next {
            return None;
        }
        let count = count?;
        let (before, previous) = self.start.replace((time, count))?;
        let elapsed = time.checked_sub(before)?;
        if elapsed <= 0 {
            return None;
        }
        let delta = count.checked_sub(previous)?;
        self.next = time.saturating_add(MIN_INTERVAL);
        Some((delta, elapsed))
    }
}

// Une file bornée empêche le compactage de retarder la publication. La perte
// d’un lot entraîne un trou. Aucun rejeu des instantanés au redémarrage.
pub(crate) struct Recorder {
    sender: Option<SyncSender<Batch>>,
    worker: Option<thread::JoinHandle<()>>,
    next: BTreeMap<&'static str, i64>,
    cpu_start: Value,
    disk_starts: BTreeMap<&'static str, Value>,
    byte_starts: [CounterWindow; 4],
    packet_starts: [CounterWindow; 4],
    docker: containers::Sampling,
    maintenance: i64,
    journal: Collection,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Recorder {
    pub fn start(root: &Path) -> Self {
        let path = root.join(FILE);
        let (sender, receiver) = mpsc::sync_channel(4);
        let worker = thread::Builder::new()
            .name("monitoring-sqlite".into())
            .spawn(move || {
                let mut db = None;
                let mut journal = Collection::default();
                for batch in receiver {
                    let start = Instant::now();
                    let failed = persist(&mut db, &path, batch).is_err();
                    if failed {
                        db = None;
                    }
                    journal.record(
                        "monitoring",
                        start.elapsed(),
                        failed.then_some("unavailable"),
                        !failed,
                    );
                }
            })
            .ok();
        Self {
            sender: Some(sender),
            worker,
            next: BTreeMap::new(),
            cpu_start: Value::Null,
            disk_starts: BTreeMap::new(),
            byte_starts: [CounterWindow::default(); 4],
            packet_starts: [CounterWindow::default(); 4],
            docker: containers::Sampling::default(),
            maintenance: 0,
            journal: Collection::default(),
        }
    }

    fn send(&mut self, batch: Batch) {
        self.maintenance = batch.now.saturating_add(60);
        let start = Instant::now();
        let failed = self
            .sender
            .as_ref()
            .is_none_or(|q| q.try_send(batch).is_err());
        self.journal.record(
            "monitoring",
            start.elapsed(),
            failed.then_some("unavailable"),
            !failed,
        );
    }

    // Une révocation doit rompre aussi les fenêtres en mémoire du moteur.
    pub(crate) fn reset_source(&mut self, source: &str) {
        self.next.remove(source);
        match source {
            "system" => {
                self.cpu_start = Value::Null;
                self.packet_starts.fill(CounterWindow::default());
                self.byte_starts.fill(CounterWindow::default());
            }
            "volumes" => self.disk_starts.clear(),
            "services" => self.docker.invalidate(),
            _ => (),
        }
    }

    pub fn maintain(&mut self, now: i64) {
        if now >= self.maintenance {
            self.send(Batch {
                now,
                at: now,
                host_at: None,
                fields: Value::Null,
                containers: Vec::new(),
            });
        }
    }

    // Le débit du dernier cycle reste dans le cache instantané. Le point
    // d'historique couvre deux compteurs réellement observés et conserve
    // l'horloge de la sonde, parfois différente de celle du moteur.
    fn byte_rates(
        &mut self,
        fields: &mut Value,
        swap: Value,
        at: i64,
        network_at: i64,
        repeated: bool,
        due: bool,
    ) {
        let counters = [
            (
                "network.rx",
                network_at,
                fields["network.rx_bytes"].as_u64(),
            ),
            (
                "network.tx",
                network_at,
                fields["network.tx_bytes"].as_u64(),
            ),
            ("ram.swap_in", at, swap["swap_in"].as_u64()),
            ("ram.swap_out", at, swap["swap_out"].as_u64()),
        ];
        for (window, (key, time, count)) in self.byte_starts.iter_mut().zip(counters) {
            let continuous = fields.get(key).is_some()
                || ((repeated || key.starts_with("ram."))
                    && window.start == count.map(|n| (time, n)));
            let delta = window.delta(time, count, continuous, due);
            if due && let Some(value) = fields.get_mut(key) {
                *value = json!(delta.map(|(bytes, seconds)| bytes as f64 / seconds as f64));
            }
        }
    }

    // Conserver l'identité et les huit compteurs d'un seul bloc par rôle.
    // Les latences se calculent sur les opérations, jamais sur une moyenne de moyennes.
    fn disk_rates(&mut self, ctx: &Context, fields: &mut Value, at: i64, due: bool) {
        for section in IO_SECTIONS {
            if fields.get(io_key(section, "read")).is_none() {
                if !due
                    && fields.get(io_key(section, "read_bytes")).is_some()
                    && let Some(first) = self.disk_starts.get(section)
                    && first["at"] == at
                    && ctx.cache_get(&format!("monitoring.io.{section}")).as_ref() == Some(first)
                {
                    continue;
                }
                self.disk_starts.remove(section);
            }
            if !due || fields.get(io_key(section, "read_bytes")).is_none() {
                continue;
            }
            let Some(end) = ctx
                .cache_get(&format!("monitoring.io.{section}"))
                .filter(|v| v["at"] == at)
            else {
                self.disk_starts.remove(section);
                continue;
            };
            if let Some(data) = fields.as_object_mut() {
                for metric in IO_RATES {
                    data.remove(&io_key(section, metric));
                }
            }
            let first = self.disk_starts.insert(section, end);
            let last = &self.disk_starts[section];
            if let Some(first) = first
                && first["identity"] == last["identity"]
                && let Some(start) = first["at"].as_i64()
                && let Ok(a) = serde_json::from_value(first["stats"].clone())
                && let Ok(b) = serde_json::from_value(last["stats"].clone())
            {
                let _ = io_delta(a, b, (at - start) as f64, section, fields);
            }
        }
    }

    pub fn observe(
        &mut self,
        ctx: &Context,
        source: &'static str,
        frame: &mut Value,
        at: i64,
        interval: u64,
    ) {
        let Some(mut fields) = frame.as_object_mut().and_then(|v| v.remove("_monitoring")) else {
            return;
        };
        if source == "services" && ctx.sonde_docker() {
            return;
        }
        let now = ctx.now();
        let ttl = interval.min(1800) + 60;
        if !(0..=ttl as i64).contains(&(now - at)) {
            return;
        }
        let Some(metrics) = fields.as_object_mut() else {
            return;
        };
        let storage_at = metrics
            .remove("storage_at")
            .filter(|_| source == "volumes")
            .and_then(|v| block_time(&v, at));
        // Une réponse SMART plus récente ne rajeunit pas les compteurs bloc.
        let recorded_at = storage_at.unwrap_or(at);
        let due = self.next.get(source).is_none_or(|t| recorded_at >= *t);
        let host = metrics
            .remove("host")
            .filter(|_| source == "system" && ctx.owns("system", "cpu"));
        let host_at = host
            .as_ref()
            .and_then(|v| v["at"].as_i64())
            .filter(|stamp| (1..=at).contains(stamp));
        if source == "system" && ctx.owns("system", "cpu") {
            // Les relevés intermédiaires détectent aussi un compteur reparti de
            // zéro puis revenu au-dessus de la valeur du point historique.
            let counts = metrics.remove("packet_totals").unwrap_or_default();
            let valid = metrics.remove("packet_continuous").unwrap_or_default();
            for (i, name) in ["rx_errors", "tx_errors", "rx_dropped", "tx_dropped"]
                .into_iter()
                .enumerate()
            {
                if let Some((n, _)) = self.packet_starts[i].delta(
                    host_at.unwrap_or(at),
                    counts[i].as_u64(),
                    valid[i] == true,
                    due,
                ) {
                    metrics.insert(format!("network.{name}"), json!(n));
                }
            }
        }
        let repeated = metrics.remove("repeated_nic") == Some(Value::Bool(true));
        let swap = metrics.remove("swap_totals").unwrap_or_default();
        let containers = metrics.remove("containers");
        let standalone = metrics.remove("standalone").filter(|_| {
            source == "system"
                && ctx.sonde_smart()
                && ctx.owns("volumes", "storage")
                && !ctx.owns("volumes", "raid")
        });
        let storage = source == "volumes"
            && ctx.owns("volumes", "storage")
            && ctx.settings.as_ref().is_some_and(|s| !s.volumes.is_empty());
        let volume_at = metrics
            .remove("volume_at")
            .and_then(|v| v.as_i64())
            .filter(|t| storage && *t > 0 && *t <= at && now - *t < crate::smart_wire::HOST_AGE);
        let array = metrics.remove("array");
        let volume_status = metrics.remove("volume_status");
        let volume_raid = metrics
            .remove("volume_raid")
            .filter(|_| ctx.owns("volumes", "raid"));
        let host_at = host_at.or(volume_at);
        metrics.retain(|id, v| {
            let Some((section, name)) = id.split_once('.') else {
                return false;
            };
            let owner = if section == "network" { "cpu" } else { section };
            let active = match (source, owner) {
                ("system", "cpu") => ctx.owns("system", "cpu"),
                ("system", "ram") => ctx.owns("system", "ram"),
                ("volumes", "raid") => ctx.owns("volumes", "raid"),
                ("services", "docker") => ctx.owns("services", "dockhand"),
                ("volumes", "storage") => {
                    ctx.owns("volumes", "storage")
                        && ((!storage && !volume_io(name))
                            || (volume_at.is_some()
                                && ctx.settings.as_ref().is_some_and(|s| {
                                    s.volumes
                                        .contains_key(name.split('_').next().unwrap_or_default())
                                })))
                }
                _ => false,
            };
            active
                && allowed(section, name)
                && v.as_f64().is_some_and(|x| {
                    if id.starts_with("cpu.sensor") {
                        host_at.is_some() && (-40.0..=150.).contains(&x)
                    } else {
                        x.is_finite() && x >= 0.
                    }
                })
        });
        let mut current = json!({"at":at,"expires":at.saturating_add(ttl as i64),"values":fields});
        if let Some(stamp) = storage_at {
            current["storage_at"] = json!(stamp);
        }
        if source == "system"
            && let Some(t) = frame["system"].get("_sampleAt")
        {
            current["system_at"] = t.clone();
        }
        if storage {
            current["volume_at"] = json!(volume_at);
            current["volume_status"] = json!(volume_status);
            current["volume_raid"] = json!(volume_raid);
        }
        if let Some(host) = host {
            current["host"] = host;
        }
        if let Some(disks) = standalone {
            current["standalone"] = disks;
        }
        if source == "volumes" && ctx.owns("volumes", "raid") {
            current["raid"] = frame["raid"].clone();
            if let Some(details) = array {
                current["array"] = details;
            }
            current["disks"] = Value::Array(
                frame
                    .get_mut("disks")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                    .filter(|d| d["state"] != "other")
                    .take(128)
                    .map(raid_disk)
                    .collect(),
            );
        }
        if source == "services"
            && ctx.owns("services", "dockhand")
            && let Some(inventory) = containers
        {
            current["containers"] = inventory;
        }
        ctx.cache_put(&format!("monitoring.live.{source}"), current, ttl);
        if source == "system" {
            if ctx.owns("system", "cpu") {
                linux::cpu_history(ctx, &mut self.cpu_start, &mut fields, at, due);
            }
            self.byte_rates(&mut fields, swap, at, host_at.unwrap_or(at), repeated, due);
        } else if source == "volumes" {
            self.disk_rates(ctx, &mut fields, recorded_at, due);
        }
        if !due {
            return;
        }
        self.next
            .insert(source, recorded_at.saturating_add(MIN_INTERVAL));
        if storage && let Some(map) = fields.as_object_mut() {
            // Les anciens relevés locaux ne décrivent pas les montages de l'hôte.
            *map = std::mem::take(map)
                .into_iter()
                .map(|(key, value)| {
                    let key = if key.starts_with("storage.") {
                        format!("host.{key}")
                    } else {
                        key
                    };
                    (key, value)
                })
                .collect();
        }
        self.send(Batch {
            now,
            at: recorded_at,
            host_at,
            containers: Vec::new(),
            fields,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_storage_history_never_mixes_ambient_and_configured_filesystems() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Context::mock(210, |_, _| panic!("réseau interdit"));
        let mut s = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        s.volumes.insert("data".into(), "Sauvegarde".into());
        ctx.settings = Some(s.into());
        let mut recorder = Recorder::start(dir.path());
        for at in [150, 210] {
            let mut v = json!({"_monitoring":{"storage.home":80,"storage.data":12,"storage.data_read":4,"storage.home_write":3,"volume_at":128,"raid.synced":3}});
            recorder.observe(&ctx, "volumes", &mut v, at, 30);
        }
        drop(recorder);
        let current = ctx.cache_get("monitoring.live.volumes").unwrap();
        assert_eq!(current["volume_at"], 128);
        assert!(current["values"]["storage.home"].is_null());
        let db = History::reader(dir.path()).unwrap();
        assert!(db.read("storage.data", 210, 100, 211).unwrap().is_empty());
        assert!(
            db.read("host.storage.home", 210, 100, 211)
                .unwrap()
                .is_empty()
        );
        let series = db.read("host.storage.data", 210, 100, 211).unwrap();
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].at, 128);
        assert!(
            db.read("host.storage.home_write", 210, 100, 211)
                .unwrap()
                .is_empty()
        );
        let io = db.read("host.storage.data_read", 210, 100, 211).unwrap();
        assert_eq!(io.iter().map(|p| p.at).collect::<Vec<_>>(), [150, 210]);
        assert_eq!(db.read("raid.synced", 210, 100, 211).unwrap().len(), 2);
    }

    #[test]
    fn host_rates_follow_source_time_even_when_the_first_reading_is_repeated() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::mock(200, |_, _| panic!("aucun accès distant"));
        let mut recorder = Recorder::start(dir.path());
        for (at, time, rx, repeat, speed) in [
            (140, 134, 400, false, None),
            (145, 134, 400, true, None),
            (170, 164, 970, false, Some(19.)),
            (200, 191, 970, false, Some(0.)),
        ] {
            let mut frame = json!({"_monitoring":{"network.rx_bytes":rx,
                "network.rx":speed,"host":{"at":time},"repeated_nic":repeat}});
            recorder.observe(&ctx, "system", &mut frame, at, 5);
        }
        let live = ctx.cache_get("monitoring.live.system").unwrap();
        assert_eq!(
            live["values"],
            json!({"network.rx":0., "network.rx_bytes":970})
        );
        drop(recorder);
        let db = History::reader(dir.path()).unwrap();
        let points = db.read("network.rx", 200, 100, 201).unwrap();
        assert_eq!(points.len(), 1);
        assert_eq!((points[0].at, points[0].mean()), (191, 10.));
    }

    #[test]
    fn short_probe_interval_does_not_consume_unrecorded_bytes_or_drops() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::mock(320, |_, _| panic!("aucun accès distant"));
        let mut recorder = Recorder::start(dir.path());
        for (at, time, rx, drops, speed, continuous) in [
            (140, 134, 100, 10, None, false),
            (200, 194, 700, 12, Some(10.), true),
            (260, 253, 1890, 15, Some(1190. / 59.), true),
            (320, 313, 1890, 16, Some(0.), true),
        ] {
            let mut frame = json!({"_monitoring":{"network.rx_bytes":rx,
                "network.rx":speed,"host":{"at":time},
                "packet_totals":[drops,0,drops,0],
                "packet_continuous":[continuous && time != 253,false,continuous,false]}});
            recorder.observe(&ctx, "system", &mut frame, at, 120);
        }
        let live = ctx.cache_get("monitoring.live.system").unwrap();
        assert_eq!(live["values"]["network.rx"], 0.);
        drop(recorder);
        let db = History::reader(dir.path()).unwrap();
        let points = |name| {
            db.read(name, 320, 100, 321)
                .unwrap()
                .into_iter()
                .map(|p| (p.at, p.mean()))
                .collect::<Vec<_>>()
        };
        assert_eq!(points("network.rx"), [(194, 10.), (313, 10.)]);
        assert_eq!(points("network.rx_dropped"), [(194, 2.), (313, 4.)]);
        assert_eq!(points("network.rx_errors"), [(194, 2.)], "rupture à 253");
    }

    #[test]
    fn sonde_history_uses_the_acquisition_time_of_the_probe() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::mock(210, |_, _| panic!("réseau interdit"));
        let mut recorder = Recorder::start(dir.path());
        for at in [150, 210] {
            let mut v = json!({"_monitoring":{"cpu.busy":15,"cpu.uptime":35,"network.rx_bytes":23,"network.tcp_established":3,"network.tcp_time_wait":0,"cpu.sensor8_3":-1.25,"cpu.sensor2_4":-145.,"host":{"at":130,"link":{"Ok":"up"}}}});
            recorder.observe(&ctx, "system", &mut v, at, 5);
            assert!(v.get("_monitoring").is_none());
        }
        drop(recorder);
        let db = History::reader(dir.path()).unwrap();
        assert_eq!(db.read("cpu.busy", 210, 100, 211).unwrap().len(), 2);
        assert!(db.read("cpu.sensor2_4", 210, 100, 211).unwrap().is_empty());
        for metric in [
            "cpu.uptime",
            "network.rx_bytes",
            "cpu.sensor8_3",
            "network.tcp_established",
            "network.tcp_time_wait",
        ] {
            let series = db.read(metric, 210, 100, 211).unwrap();
            assert_eq!(series.len(), 1);
            assert_eq!(series[0].at, 130);
        }
    }

    #[test]
    fn history_holds_the_allowed_host_after_a_change_of_mount_profile() {
        let mut db = History::open(Path::new(":memory:")).unwrap();
        let mut keys = Vec::new();
        let mut family = |group: &str, name: &str| {
            let api = group.strip_prefix("host.").unwrap_or(group);
            assert!(allowed(api, name), "{group}.{name}");
            keys.push(format!("{group}.{name}"));
        };
        for (group, names) in [
            (
                "cpu",
                "user nice system idle iowait irq softirq steal busy temperature uptime load1 load5 load15",
            ),
            (
                "ram",
                "percent used free total cache buffers swap swap_total swap_in swap_out",
            ),
            (
                "network",
                "rx tx rx_bytes tx_bytes rx_errors tx_errors rx_dropped tx_dropped tcp_established tcp_time_wait",
            ),
            ("docker", "running total"),
            ("raid", "synced progress"),
        ] {
            for name in names.split_whitespace() {
                family(group, name);
            }
        }
        for n in 0..32 {
            family("cpu", &format!("core{n}"));
        }
        for role in crate::smart_wire::VOLUMES {
            for kind in ["", "_used", "_free", "_total", "_inodes", "_inodes_total"] {
                let name = format!("{role}{kind}");
                family("host.storage", &name);
                if role != "data" {
                    family("storage", &name);
                }
            }
        }
        for field in "read write iops queue io_ms busy latency read_time write_time read_wait write_wait read_bytes write_bytes".split_whitespace(){
            family("storage",field);
            family("raid",field);
            for role in crate::smart_wire::VOLUMES{family("host.storage",&format!("{role}_{field}"));}
        }
        let mut accepted = 0;
        for chunk in keys.chunks(32) {
            let samples = chunk
                .iter()
                .map(|series| Sample {
                    series,
                    at: 400,
                    value: 1.,
                })
                .collect::<Vec<_>>();
            accepted += db.record(400, &samples).unwrap();
        }
        assert_eq!(accepted, keys.len());
        assert_eq!(accepted, 165);
        assert!(
            accepted + crate::smart_wire::CHANNEL_LIMIT <= crate::monitoring_history::MAX_SERIES
        );
    }

    #[test]
    fn monitoring_ingests_once_after_acceptance_without_exposing_or_replaying_frames() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::mock(200, |_, _| panic!("réseau interdit"));
        let mut recorder = Recorder::start(dir.path());
        for at in [140, 145, 200] {
            let mut frame = json!({"system":{"ram":25},"_monitoring":{"ram.percent":25,"ram.free":0,"cpu.core0":50,"cpu.core32":2,"network.token":456,"raid.synced":1}});
            recorder.observe(&ctx, "system", &mut frame, at, 5);
            assert!(frame.get("_monitoring").is_none());
        }
        let cached = ctx.cache_get("monitoring.live.system").unwrap();
        assert_eq!(
            cached["values"],
            json!({"ram.percent":25,"ram.free":0,"cpu.core0":50})
        );
        drop(recorder);
        let reader = History::reader(dir.path()).unwrap();
        assert_eq!(reader.read("ram.free", 200, 100, 201).unwrap().len(), 2);
        for id in ["cpu.core32", "network.token", "raid.synced"] {
            assert!(reader.read(id, 200, 100, 201).unwrap().is_empty());
        }
        drop(reader);
        let mut recorder = Recorder::start(dir.path());
        let next = 200 + crate::monitoring_history::RETENTION + 1;
        recorder.maintain(next);
        drop(recorder);
        let reader = History::reader(dir.path()).unwrap();
        assert!(reader.read("ram.free", next, 201, next).unwrap().is_empty());
    }
}
