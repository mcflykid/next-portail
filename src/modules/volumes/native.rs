//! Projection des seuls relevés authentifiés, sans accès direct aux montages.
use super::*;
use crate::{
    monitoring::{IO_SECTIONS, io_delta, io_key, linux},
    smart_wire::{
        Host, Snapshot, VOLUMES,
        storage::{Block, Io, Raid},
    },
};

fn members(raid: Option<&Raid>) -> Array {
    let Some(raid) = raid else {
        return Array::default();
    };
    let mut array = Array {
        details: serde_json::to_value(&raid.details).unwrap_or_default(),
        ..Array::default()
    };
    if let Some(progress) = raid.progress {
        array.operation = json!({"action":raid.details.action,"percent":progress});
    }
    for (i, member) in raid.members.iter().enumerate() {
        let mut v = json!({"slot":member.slot,"state":member.state,"ok":null});
        if let Some(label) = &member.label {
            v["label"] = json!(label);
        }
        if let Some(size) = member.size {
            v["size"] = json!(size);
        }
        array.members.insert(i.to_string(), v);
    }
    array
}

// RAID-01. Une panne SMART reste concluante si md est inconnu. Dès que la
// topologie est connue, vérifier le parent réel avant de joindre la mesure.
fn probe(snapshot: &Snapshot, raid: Option<&Raid>, array: &mut Array, now: i64) {
    for disk in &snapshot.disks {
        let member = raid.and_then(|r| {
            r.members
                .iter()
                .enumerate()
                .find(|(_, m)| m.slot == Some(disk.slot.into()))
        });
        let known = raid.is_some_and(|r| !r.members.is_empty());
        let matched =
            !known || disk.block.is_none() || disk.block == member.and_then(|(_, m)| m.block);
        let key = member.map_or_else(|| format!("probe:{}", disk.slot), |(i, _)| i.to_string());
        let entry = array
            .members
            .entry(key)
            .or_insert_with(|| json!({"state":"unknown","slot":disk.slot,"ok":null}));
        crate::monitoring::smart_observation(entry, disk, snapshot.checked, now, matched);
    }
}

fn io(ctx: &Context, io: &Io, now: i64, epoch: [u64; 2], section: &str, data: &mut Value) {
    let sample = io.counters;
    let key = format!("monitoring.io.{section}");
    let old = ctx.cache_get(&key).unwrap_or_default();
    let identity = json!([epoch, io.block, io.sequence]);
    let mut fields = json!({});
    if let Some(last) = old["at"].as_i64().filter(|t| *t >= now) {
        if last == now && old["identity"] == identity && old["stats"] == json!(sample) {
            fields = old["rates"].clone();
        } else {
            ctx.cache_put(&key, json!({"at":last}), 3601);
            return;
        }
    } else {
        if old["identity"] == identity
            && linux::recent(&old, now, linux::interval(ctx, "storage", "raid", 30))
            && let Some(start) = old["at"].as_i64()
            && let Ok(previous) = serde_json::from_value(old["stats"].clone())
        {
            let _ = io_delta(previous, sample, (now - start) as f64, section, &mut fields);
        }
        ctx.cache_put(
            &key,
            json!({"at":now,"identity":identity,"stats":sample,"rates":fields}),
            3601,
        );
    }
    for (key, n) in [("read_bytes", sample[1]), ("write_bytes", sample[4])] {
        data[io_key(section, key)] = json!(n * 512);
    }
    if let Some(rates) = fields.as_object_mut() {
        data.as_object_mut().unwrap().append(rates);
    }
}

fn record_inodes(data: &mut Value, role: &str, counts: Option<[u64; 2]>) {
    if let Some([total, used]) = counts
        && (1..=i64::MAX as u64).contains(&total)
        && used <= total
    {
        data[format!("storage.{role}_inodes")] = json!(used);
        data[format!("storage.{role}_inodes_total")] = json!(total);
    }
}

fn host_storage(
    ctx: &Context,
    now: i64,
    data: &mut Value,
    blocks: &mut [Option<Block>; VOLUMES.len()],
    source: Option<&Host>,
) -> Option<Value> {
    use crate::smart_wire::Issue;
    let names = &ctx.settings.as_ref()?.volumes;
    if names.is_empty() {
        return None;
    }
    let mut storage = json!({"shared":false,"_count":names.len()});
    let mut status = json!({});
    for (i, key) in VOLUMES.iter().enumerate() {
        if !names.contains_key(*key) {
            continue;
        }
        let space = (|| {
            let host = source.ok_or(Issue::Unavailable)?;
            if !host.current(now) {
                return Err(Issue::Stale);
            }
            let slots = host.volumes.as_ref().ok_or(Issue::Unsupported)?;
            let s = slots[i]?;
            if !s.valid()
                || slots.iter().enumerate().any(|(j, other)| {
                    i != j
                        && names.contains_key(VOLUMES[j])
                        && other.is_ok_and(|v| v.block == s.block)
                })
            {
                return Err(Issue::Unknown);
            }
            Ok((s, host.at))
        })();
        match space {
            Ok((v, at)) => {
                blocks[i] = Some(v.block);
                storage[*key] = space_values([v.total, v.used, v.free]);
                record_inodes(data, key, v.inodes);
                storage["_at"] = json!(at);
                data["volume_at"] = json!(at);
            }
            Err(issue) => status[*key] = json!(issue),
        }
    }
    data["volume_status"] = status;
    Some(storage)
}

fn requested(ctx: &Context) -> bool {
    ctx.owns("volumes", "raid")
        || (ctx.owns("volumes", "storage")
            && ctx.settings.as_ref().is_some_and(|s| !s.volumes.is_empty()))
}
pub(super) fn collect(ctx: &Context, now: i64) -> Result<Value> {
    let s = requested(ctx).then(|| ctx.sonde(now)).flatten();
    project(ctx, s.as_ref(), now)
}
fn project(ctx: &Context, snapshot: Option<&Snapshot>, now: i64) -> Result<Value> {
    let mut data = json!({});
    let mut values = json!({});
    let mut blocks = [None; VOLUMES.len()];
    let storage = snapshot
        .and_then(|s| s.storage.as_ref())
        .filter(|s| (0..crate::monitoring::BLOCK_AGE).contains(&(now - s.at)));
    let epoch = snapshot.and_then(|s| s.system.as_ref()?.epoch);
    if let Some(s) = storage {
        data["storage_at"] = json!(s.at);
    }
    if ctx.owns("volumes", "storage") {
        let storage = host_storage(
            ctx,
            now,
            &mut data,
            &mut blocks,
            snapshot.and_then(|s| s.host.as_ref()),
        )
        .unwrap_or_else(|| storage_projection(None, None, Value::Null));
        for id in crate::smart_wire::VOLUMES {
            if let Some(pct) = storage[id]["percent"].as_f64() {
                data[format!("storage.{id}")] = json!(pct);
                for name in ["free", "used", "total"] {
                    if let Some(n) = storage[id][name].as_f64() {
                        data[format!("storage.{id}_{name}")] = json!(n);
                    }
                }
            }
        }
        values["storage"] = storage;
    }
    let mut raid_block = None;
    let mut observed = data["volume_at"]
        .as_i64()
        .into_iter()
        .chain(storage.map(|s| s.at))
        .max();
    if ctx.owns("volumes", "raid") {
        let raid = storage.and_then(|v| v.array.as_ref());
        if let Some(s) = storage {
            values["raidAt"] = json!(s.at);
        }
        let state = raid.map_or("unknown", |r| r.state.as_str());
        let mut array = members(raid);
        raid_block = raid.and_then(|v| v.block);
        if let (Some(s), Some(boot)) = (storage, epoch)
            && let Some(reading) = &s.raid_io
        {
            io(ctx, reading, s.at, boot, "raid", &mut data);
        }
        if array.details.is_object() {
            data["array"] = array.details.take();
        }
        if let Some(p) = array.operation["percent"].as_f64() {
            data["raid.progress"] = json!(p);
        }
        if state != "offline" && !array.members.is_empty() {
            data["raid.synced"] = json!(
                array
                    .members
                    .values()
                    .filter(|d| d["state"] == "sync")
                    .count()
            );
        }
        if let Some(s) = snapshot.filter(|s| !s.disks.is_empty()) {
            probe(s, raid, &mut array, now);
            if array.members.values().any(|d| d["smartAt"].is_i64()) {
                observed = observed.max(Some(s.checked));
            }
        }
        let mut combined = combine(array, Vec::new());
        // L’état SMART ne permet jamais de conclure à l’état de la grappe.
        combined["raid"] = json!(state);
        values
            .as_object_mut()
            .unwrap()
            .append(combined.as_object_mut().unwrap());
    }
    // Le témoin identifie le bloc. Seul son compteur est lu, jamais celui du
    // disque parent. Une grappe déjà mesurée reste dans sa propre section.
    for (i, maybe) in blocks.into_iter().enumerate() {
        let Some(block) = maybe else { continue };
        let role = VOLUMES[i];
        if raid_block == Some(block) {
            data["volume_raid"] = json!(role);
        } else if let (Some(s), Some(boot)) = (storage, epoch)
            // Le propriétaire peut ne déclarer qu'un des témoins d’un même bloc.
            // Un compteur md reste alors utilisable localement sous ce rôle,
            // sans publier l'état ou le nom d'une grappe non déclarée.
            && let Some(reading) = s.volumes.iter().flatten().chain(&s.raid_io).find(|r|r.block==block)
        {
            io(
                ctx,
                reading,
                s.at,
                boot,
                &format!("storage.{role}"),
                &mut data,
            );
        }
    }
    // Une coupure révoque le point de départ. Conserver l'heure limite
    // pour ne pas recréer une base avec une ancienne trame.
    for section in IO_SECTIONS {
        if data.get(io_key(section, "write_bytes")).is_none() {
            let key = format!("monitoring.io.{section}");
            if let Some(prior) = ctx.cache_get(&key)
                && prior.get("stats").is_some()
            {
                ctx.cache_put(&key, json!({"at":prior["at"]}), 3601);
            }
        }
    }
    values["_monitoring"] = data;
    values["_observed_at"] = json!(observed.unwrap_or(now));
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitoring::{
        physical::Mounts,
        probe_storage::{self, single},
        sampler,
    };
    // Même code de collecte que dans le binaire Sonde, sur arbres synthétiques.
    fn collect(ctx: &Context, root: &Path, now: i64) -> Result<Value> {
        if !requested(ctx) {
            return super::collect(ctx, now);
        }
        let mut sample = ctx.sonde(now).unwrap_or_else(|| Snapshot {
            version: 2,
            checked: now,
            disks: Vec::new(),
            system: None,
            host: None,
            storage: None,
        });
        let system = sampler::collect(root, now, 1);
        sample.system = Some(system);
        sample.version = 2;
        sample.storage = Some(probe_storage::collect(
            root,
            ctx.blocks.as_deref(),
            sample.host.as_ref(),
            now,
        ));
        if sample.host.as_ref().is_some_and(|h| !h.valid(now)) {
            sample.host = None
        }
        assert!(sample.valid(sample.disks.len(), now), "trame du banc");
        project(ctx, Some(&sample), now)
    }
    fn io(ctx: &Context, path: &Path, at: i64, section: &str, fields: &mut Value) {
        let s = probe_storage::io(path, None).unwrap();
        super::io(ctx, &s, at, [1, 7], section, fields);
    }

    #[test]
    fn host_storage_requires_a_declared_distinct_and_fresh_marker() {
        use crate::settings::EXAMPLE;
        use std::sync::Arc;
        let settings = |map: &str| {
            crate::appdata::validate(
                EXAMPLE
                    .replace("collectes: {}", &format!("volumes: {map}\ncollectes: {{}}"))
                    .as_bytes(),
            )
        };
        for v in [
            "{x: Nom}",
            "{data: /dev/md0}",
            "{root: A, home: a}",
            "{home: 1234567890123z}",
            "{home: ' '}",
        ] {
            assert!(settings(v).is_err(), "{v}");
        }
        let mut ctx = Context::mock(120, |_, _| Err("unavailable"));
        ctx.settings = Some(Arc::new(settings("{root: Système, data: Images}").unwrap()));
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
            ]
            .into(),
        ));
        ctx.active = Some(Arc::new(["storage".to_owned()].into()));
        let tmp = tempfile::tempdir().unwrap();
        let read = |now| collect(&ctx, tmp.path(), now).unwrap();
        let bad = read(120);
        assert!(bad["storage"]["root"].is_null());
        assert_eq!(bad["_monitoring"]["volume_status"]["data"], "unavailable");
        let inject = |block, used: u64| {
            let volume = |n, u| {
                let mut sample =
                    json!({"Ok":{"block":[8,n],"total":10737418240_u64,"free":0,"used":u}});
                if n != 1 {
                    sample["Ok"]["inodes"] = json!([900, if n == 2 { 0 } else { 311 }]);
                }
                sample
            };
            ctx.cache_put("monitoring.sonde",json!({"version":1,"checked":20,"disks":[],
            "host":{"at":110,"uptime":{"Ok":90},"network":{"Err":"missing"},"sensors":{"Err":"missing"},
            "volumes":[volume(1,1073741824_u64),volume(4,0),volume(block,used)]}}),60);
        };
        inject(2, 10737418240);
        let fresh = read(120);
        assert_eq!(fresh["storage"]["root"]["percent"], 10.);
        assert_eq!(fresh["_monitoring"]["storage.data_inodes"], 0);
        assert_eq!(fresh["_monitoring"]["storage.data_inodes_total"], 900);
        assert!(fresh["_monitoring"]["storage.root_inodes"].is_null());
        assert!(!fresh["storage"].to_string().contains("inodes"));
        assert!(read(200)["_monitoring"]["storage.data_inodes"].is_null());
        inject(3, 0);
        assert_eq!(read(120)["_monitoring"]["storage.data_inodes"], 311);
        assert!(crate::monitoring::allowed("storage", "data_inodes"));
        assert!(!crate::monitoring::allowed("storage", "other_inodes"));
        assert_eq!(fresh["storage"]["data"]["percent"], 100.);
        assert!(fresh["storage"].get("home").is_none());
        assert_eq!(fresh["_monitoring"]["storage.data_free"], 0.);
        assert_eq!(fresh["_monitoring"]["volume_at"], 110);
        assert!(!fresh.to_string().contains("block"));
        assert_eq!(read(200)["_monitoring"]["volume_status"]["data"], "stale");
        inject(1, 0);
        let duplicate = read(120);
        assert!(duplicate["storage"]["root"].is_null() && duplicate["storage"]["data"].is_null());
        inject(7, u64::MAX);
        let bad = read(120);
        assert!(bad["storage"]["data"].is_null());
        assert_eq!(bad["storage"]["root"]["total"], 10.);
    }

    fn seed(root: &Path, name: &str) {
        let md = root.join(name).join("md");
        fs::create_dir_all(md.join("dev-sda")).unwrap();
        for (file, value) in [
            ("array_state", "clean"),
            ("raid_disks", "1"),
            ("degraded", "0"),
            ("sync_action", "idle"),
            ("dev-sda/state", "in_sync"),
            ("dev-sda/slot", "0"),
        ] {
            fs::write(md.join(file), value).unwrap();
        }
    }

    #[test]
    fn raid_model_follows_the_actual_block_only_in_the_private_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        seed(root, "md0");
        let md = root.join("md0/md");
        fs::write(md.join("raid_disks"), "6").unwrap();
        fs::write(md.join("level"), "raid6").unwrap();
        fs::write(root.join("md0/size"), "2048").unwrap();
        for (index, (member, disk, model)) in [
            ("sda", "sda", "Atlas   A12"),
            ("sdb1", "sdb", "Atlas A12"),
            ("nvme0n1p2", "nvme0n1", "Mini SSD 2"),
            ("sdc", "sdd", "Mauvais disque"),
            ("sde", "sde", "wwn-00000000deadbeef"),
        ]
        .into_iter()
        .enumerate()
        {
            let device = root.join(disk);
            fs::create_dir_all(device.join("device")).unwrap();
            fs::write(device.join("device/model"), model).unwrap();
            fs::write(device.join("device/serial"), "PRIVE").unwrap();
            let entry = md.join(format!("dev-{member}"));
            fs::create_dir_all(&entry).unwrap();
            fs::write(entry.join("state"), "in_sync").unwrap();
            fs::write(entry.join("slot"), index.to_string()).unwrap();
            let block = if member.ends_with(['1', '2']) {
                let part = device.join(member);
                fs::create_dir(&part).unwrap();
                fs::write(part.join("partition"), "1").unwrap();
                part
            } else {
                device
            };
            std::os::unix::fs::symlink(block, entry.join("block")).unwrap();
        }
        let mut ctx = Context::mock(200, |_, _| Err("offline"));
        ctx.blocks = Some(root.to_owned());
        ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
        let mut frame = collect(&ctx, root, 200).unwrap();
        let mut recorder = crate::monitoring::Recorder::start(root);
        recorder.observe(&ctx, "volumes", &mut frame, 200, 30);
        let cached = ctx.cache_get("monitoring.live.volumes").unwrap();
        let disks = cached["disks"].as_array().unwrap();
        assert_eq!(disks.len(), 6);
        assert_eq!(
            cached["array"],
            json!({"level":"raid6","members":6,"degraded":0,"action":"idle","condition":"clean","bytes":1048576})
        );
        assert_eq!(cached["raid"], "degraded", "un membre manque malgré clean");
        assert!(frame.get("array").is_none());
        assert_eq!(disks[0]["display"], "Atlas A12 · n° 1");
        assert_eq!(disks[1]["display"], "Atlas A12 · n° 2");
        assert_eq!(disks[2]["display"], "Mini SSD 2 · n° 3");
        assert!(disks[3..].iter().all(|d| d["display"].is_null()));
        assert_eq!(disks[5]["state"], "missing");
        for marker in [
            "PRIVE", "wwn-", "Mauvais", "sda", "nvme", "device", "serial",
        ] {
            assert!(!cached.to_string().contains(marker));
        }
    }

    #[test]
    fn sonde_scope_single_probe_md_independent_freshness_and_block_binding() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut ctx = Context::mock(100, move |service, path| {
            assert_eq!((service, path), ("sonde", "/snapshot"));
            observed.fetch_add(1, Ordering::Relaxed);
            Ok(include_bytes!("../../../sonde/raid-01.json").to_vec())
        });
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("1".to_owned())),
                ("BESZEL_SYSTEM_ID", Ok("forbidden".to_owned())),
            ]
            .into(),
        ));
        ctx.blocks = Some(root.to_owned());
        ctx.active = Some(Arc::new(["storage".to_owned()].into()));
        assert!(collect(&ctx, root, 100).unwrap().get("disks").is_none());
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        ctx.active = Some(Arc::new(["raid".to_owned()].into()));
        let read = |now| collect(&ctx, root, now).unwrap();
        let failed = read(100);
        assert_eq!(failed["raid"], "unknown");
        assert_eq!(failed["disks"][0]["ok"], false);
        seed(root, "md0");
        fs::create_dir(root.join("sda")).unwrap();
        std::os::unix::fs::symlink(root.join("sda"), root.join("md0/md/dev-sda/block")).unwrap();
        fs::write(root.join("sda/dev"), "8:16").unwrap();
        assert_eq!(read(101)["disks"][0]["smart"], "unknown");
        assert!(read(102)["disks"][0]["ok"].is_null());
        fs::write(root.join("sda/dev"), "8:0").unwrap();
        let result = read(103);
        assert_eq!(result["disks"][0]["ok"], false);
        assert_eq!(result["disks"][0]["smartAt"], 100);
        assert_eq!(result["disks"][0]["size"], 1.0);
        assert_eq!(result["raid"], "healthy");
        let md = root.join("md0/md");
        fs::write(md.join("dev-sda/state"), "faulty").unwrap();
        assert_eq!(read(104)["raid"], "degraded");
        fs::write(md.join("array_state"), "inactive").unwrap();
        let offline = read(105);
        assert_eq!(offline["raid"], "offline");
        assert_eq!(offline["disks"][0]["state"], "fault");
        assert_eq!(offline["disks"][0]["ok"], false);
        fs::remove_file(md.join("sync_action")).unwrap();
        for condition in ["inactive", "clear"] {
            fs::write(md.join("array_state"), condition).unwrap();
            let stopped = read(106);
            assert_eq!(stopped["raid"], "offline");
            assert_eq!(stopped["_monitoring"]["array"]["condition"], condition);
            assert_eq!(stopped["disks"][0]["ok"], false);
            assert!(stopped["operation"].is_null());
        }
        fs::write(md.join("array_state"), "clean").unwrap();
        assert_eq!(read(107)["raid"], "unknown");
        seed(root, "md0");
        let expired = read(100 + crate::smart_wire::MAX_AGE);
        assert_eq!(expired["disks"][0]["smart"], "stale");
        assert!(expired["disks"][0]["smartAt"].is_null());
        assert!(expired["disks"][0]["temp"].is_null() && expired["disks"][0]["ok"].is_null());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn sonde_no_new_smart_observation_for_standby_failure_to_read_or_skip() {
        let tmp = tempfile::tempdir().unwrap();
        for reason in [
            "standby",
            "missing",
            "timeout",
            "unavailable",
            "denied",
            "unknown",
            "unsupported",
        ] {
            let mut ctx = Context::mock(120, move |_, _| {
                Ok(json!({"version":1,"checked":120,
                "disks":[{"slot":1,"state":reason}]})
                .to_string()
                .into_bytes())
            });
            ctx.inputs = Some(std::sync::Arc::new(
                [
                    ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                    ("PORTAL_SMART_COUNT", Ok("1".to_owned())),
                ]
                .into(),
            ));
            ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
            let v = collect(&ctx, tmp.path(), 120).unwrap();
            let d = &v["disks"][0];
            assert_eq!(d["smart"], reason);
            assert!(d["ok"].is_null() && d["smartAt"].is_null() && d["temp"].is_null());
        }
    }

    #[test]
    fn old_or_conflicting_arrays_must_not_restore_health_or_hide_smart_failure() {
        use std::sync::{Arc, Mutex};
        let cycle = Arc::new(Mutex::new(Vec::new()));
        let source = cycle.clone();
        let mut ctx = Context::mock(125, move |service, path| {
            assert_eq!((service, path), ("sonde", "/snapshot"));
            Ok(source.lock().unwrap().clone())
        });
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("1".to_owned())),
            ]
            .into(),
        ));
        ctx.active = Some(Arc::new(["raid".to_owned()].into()));
        let read = |at: i64, healthy: bool| {
            let fields = json!({"version":2,"checked":121,"disks":[{"slot":1,"block":[8,0],"state":"failed"}],
                "system":{"at":124,"cores":[],"swap":[null,null],"load":[1.25,2.0,1.0]},
                "storage":{"at":at,"array":{"block":[9,0],"state":if healthy{"healthy"}else{"degraded"},
                  "members":[{"slot":1,"block":[8,0],"state":if healthy{"sync"}else{"fault"}}],
                  "details":{"members":1,"degraded":if healthy{0}else{1},"condition":"clean","action":"idle"}},
                  "volumes":[null,null,null]}});
            *cycle.lock().unwrap() = serde_json::to_vec(&fields).unwrap();
            ctx.cache_put("monitoring.sonde", Value::Null, 0);
            let projected = super::collect(&ctx, 125).unwrap();
            assert_eq!(projected["disks"][0]["ok"], false);
            assert_eq!(
                ctx.sonde(125).unwrap().system.unwrap().load.unwrap()[0],
                1.25
            );
            projected["raid"].clone()
        };
        assert_eq!(read(120, false), "degraded");
        assert_eq!(read(120, false), "degraded");
        assert_eq!(read(119, true), "unknown");
        assert_eq!(read(120, true), "unknown");
        assert_eq!(read(121, true), "healthy");
        assert_eq!(read(121, false), "unknown");
        assert_eq!(read(121, true), "unknown");
        assert_eq!(read(122, false), "degraded");
    }

    #[test]
    fn old_or_contradictory_smart_cannot_clear_a_failure() {
        use std::sync::{Arc, Mutex};
        let cycle = Arc::new(Mutex::new(Vec::new()));
        let source = cycle.clone();
        let mut ctx = Context::mock(140, move |service, _| {
            assert_eq!(service, "sonde");
            Ok(source.lock().unwrap().clone())
        });
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("2".to_owned())),
            ]
            .into(),
        ));
        ctx.active = Some(Arc::new(["raid".to_owned()].into()));
        let read = |checked: i64, state: &str| {
            let d = json!({"version":2,"checked":checked,"disks":[{"slot":1,"block":[8,0],"state":state},{"slot":2,"block":[8,16],"state":"failed"}],
               "system":{"at":139,"cores":[],"swap":[null,null]}});
            *cycle.lock().unwrap() = serde_json::to_vec(&d).unwrap();
            ctx.cache_put("monitoring.sonde", Value::Null, 0);
            let f = super::collect(&ctx, 140).unwrap();
            assert_eq!(f["raid"], "unknown");
            f["disks"].clone()
        };
        *cycle.lock().unwrap() = serde_json::to_vec(&json!({"version":2,"checked":138,
           "disks":[{"slot":1,"state":"unavailable"},{"slot":2,"state":"unavailable"}],
           "system":{"at":139,"cores":[],"swap":[null,null]}}))
        .unwrap();
        assert_eq!(
            super::collect(&ctx, 140).unwrap()["disks"][0]["smart"],
            "unavailable"
        );
        assert_eq!(read(120, "failed")[0]["ok"], false);
        let old = read(119, "passed");
        assert!(old[0]["ok"].is_null() && old[0]["smartAt"].is_null());
        let conflict = read(120, "passed");
        assert!(conflict[0]["ok"].is_null() && conflict[0]["smartAt"].is_null());
        assert_eq!(conflict[1]["ok"], false);
        assert_eq!(conflict[1]["smartAt"], 120);
        let current = read(125, "passed");
        assert_eq!(current[0]["ok"], true);
        assert_eq!(current[0]["smartAt"], 125);
        assert_eq!(read(130, "standby")[0]["smart"], "standby");
        assert!(read(125, "passed")[0]["ok"].is_null());
    }

    #[test]
    fn sonde_failure_does_not_fall_back_to_beszel() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        seed(root, "md0");
        let mut ctx = Context::mock(100, |service, _| {
            assert_eq!(service, "sonde");
            Err("unavailable")
        });
        ctx.blocks = Some(root.to_owned());
        ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
        for value in ["1", "17", "?"] {
            ctx.inputs = Some(std::sync::Arc::new(
                [
                    ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                    ("PORTAL_SMART_COUNT", Ok(value.to_owned())),
                    ("BESZEL_SYSTEM_ID", Ok("forbidden".to_owned())),
                ]
                .into(),
            ));
            let v = super::collect(&ctx, 100).unwrap();
            assert_eq!(v["raid"], "unknown");
            assert!(v["disks"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn managed_storage_cannot_read_the_portal_block_tree_on_a_probe_outage() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        seed(root, "md0");
        let mut ctx = Context::mock(120, |service, _| {
            assert_eq!(service, "sonde", "aucune transition Beszel");
            Err("unavailable")
        });
        ctx.blocks = Some(root.to_owned());
        ctx.active = Some(std::sync::Arc::new(
            ["raid".to_owned(), "storage".to_owned()].into(),
        ));
        ctx.inputs = Some(std::sync::Arc::new(
            [
                ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
                ("PORTAL_PROBE_KEY", Ok("a3dc".repeat(16))),
                ("BESZEL_SYSTEM_ID", Ok("forbidden".to_owned())),
            ]
            .into(),
        ));
        let frame = super::collect(&ctx, 120).unwrap();
        assert_eq!(frame["raid"], "unknown");
        assert!(frame["storage"]["root"].is_null() && frame["storage"]["home"].is_null());
        assert!(frame["disks"].as_array().unwrap().is_empty());
        assert!(frame["_monitoring"]["raid.synced"].is_null());
    }

    #[test]
    fn monitoring_frozen_raid_does_not_claim_an_operation() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        seed(root, "md0");
        let md = root.join("md0/md");
        fs::write(md.join("sync_completed"), "1 / 4").unwrap();
        let mut ctx = Context::mock(100, |_, _| panic!("accès externe"));
        ctx.inputs = Some(std::sync::Arc::default());
        ctx.blocks = Some(root.to_owned());
        ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
        let mut portal = Context::network();
        portal.appdata = Some(root.to_owned());
        portal.active = ctx.active.clone();
        let sample = |action: &str| {
            fs::write(md.join("sync_action"), action).unwrap();
            let mut frame = collect(&ctx, root, 100).unwrap();
            frame["timestamp"] = json!(100);
            frame["observed"] = json!({"raid":100});
            crate::public::project(&portal, &frame)
        };
        let pause = sample("frozen");
        assert_eq!(pause["raid"], "warning");
        assert_eq!(pause["raidUntil"], 145);
        assert_eq!(pause["raidCount"], json!({"synced":1,"total":1}));
        assert!(pause.get("operation").is_none());
        assert_eq!(sample("inconnu")["raid"], "unknown");
        assert_eq!(sample("idle")["raid"], "healthy");
        for name in ["check", "repair", "resync", "recover", "reshape"] {
            let active = sample(name);
            assert_eq!(active["raid"], "busy");
            assert_eq!(active["operation"], json!({"action":name,"percent":25.}));
        }
        fs::write(md.join("degraded"), "1").unwrap();
        assert_eq!(sample("frozen")["raid"], "degraded");
        fs::write(md.join("array_state"), "inactive").unwrap();
        assert_eq!(sample("frozen")["raid"], "offline");
    }

    #[test]
    fn monitoring_ambiguous_slots_never_make_an_array_healthy() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        seed(root, "md0");
        let extra = root.join("md0/md/dev-sdb");
        fs::create_dir(&extra).unwrap();
        fs::write(extra.join("state"), "in_sync").unwrap();
        for bad in ["0", "1", "65535", "bad"] {
            fs::write(extra.join("slot"), bad).unwrap();
            assert_ne!(single(root).and_then(|a| a.state), Some("healthy"), "{bad}");
        }
        fs::write(extra.join("state"), "spare").unwrap();
        fs::write(extra.join("slot"), "none").unwrap();
        assert_eq!(single(root).and_then(|a| a.state), Some("healthy"));
    }

    #[test]
    fn monitoring_declared_array_ambiguous_missing_or_unreadable() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut ctx = Context::mock(100, |_, _| panic!("accès externe"));
        ctx.inputs = Some(std::sync::Arc::default());
        ctx.blocks = Some(root.to_owned());
        ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
        let read = || collect(&ctx, root, 100).unwrap();
        assert_eq!(read()["raid"], "unknown");
        seed(root, "md0");
        assert_eq!(read()["raid"], "healthy");
        fs::remove_file(root.join("md0/md/array_state")).unwrap();
        assert_eq!(read()["raid"], "unknown");
        fs::write(root.join("md0/md/degraded"), "1").unwrap();
        assert_eq!(read()["raid"], "degraded");
        seed(root, "md1");
        assert_eq!(read()["raid"], "unknown");
        ctx.active = Some(std::sync::Arc::new(["storage".to_owned()].into()));
        let result = collect(&ctx, root, 100).unwrap();
        assert!(result.get("raid").is_none());
        assert!(result["storage"]["root"].is_null() && result["storage"]["home"].is_null());
    }

    #[test]
    fn storage_does_not_read_old_credentials_or_cached_beszel_health() {
        let mut ctx = Context::mock(7200, |_, _| panic!("accès Beszel sans profil"));
        ctx.inputs = Some(std::sync::Arc::new(
            [
                ("BESZEL_SYSTEM_ID", Ok("chosen".to_owned())),
                ("BESZEL_USERNAME", Ok("fixture".to_owned())),
                ("BESZEL_PASSWORD", Ok("fixture".to_owned())),
                ("NEXT_BESZEL_URL", Ok("http://fixture.invalid".to_owned())),
            ]
            .into(),
        ));
        ctx.cache_put("beszel_token", json!("fixture"), 60);
        ctx.cache_put(
            "system_sample",
            json!({"query":"chosen","stats":{"efs":{"root":{"d":10,"du":8}}}}),
            60,
        );
        ctx.active = Some(std::sync::Arc::new(
            ["raid".to_owned(), "storage".to_owned()].into(),
        ));
        let fields = super::collect(&ctx, 7200).unwrap();
        assert_eq!(fields["raid"], "unknown");
        assert!(fields["disks"].as_array().unwrap().is_empty());
        assert!(fields["storage"]["data"].is_null() && fields["storage"]["root"].is_null());
        let root = tempfile::tempdir().unwrap();
        seed(root.path(), "md0");
        ctx.blocks = Some(root.path().to_owned());
        let healthy = collect(&ctx, root.path(), 7200).unwrap();
        assert_eq!(healthy["raid"], "healthy");
        assert!(healthy["disks"][0]["ok"].is_null());
    }

    #[test]
    fn host_storage_reads_partition_io_once_and_skips_an_already_counted_array() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let blocks = root.join("sys/block");
        seed(&blocks, "md0");
        let mut ctx = Context::mock(120, |_, _| panic!("aucun accès extérieur"));
        ctx.blocks = Some(blocks.clone());
        let mut s = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        s.volumes = [
            ("root".into(), "Système".into()),
            ("data".into(), "Données".into()),
        ]
        .into();
        ctx.settings = Some(s.into());
        ctx.inputs = Some(std::sync::Arc::new(
            [
                ("PORTAL_PROBE_KEY", Ok("41ef".repeat(16))),
                ("PORTAL_SMART_COUNT", Ok("0".to_owned())),
            ]
            .into(),
        ));
        ctx.active = Some(std::sync::Arc::new(
            ["storage".into(), "raid".into()].into(),
        ));
        fs::create_dir_all(root.join("proc/sys/kernel/random")).unwrap();
        fs::create_dir_all(root.join("proc/self")).unwrap();
        fs::write(
            root.join("proc/self/mountinfo"),
            "17 2 0:18 / /proc rw - proc proc rw\n",
        )
        .unwrap();
        fs::write(
            root.join("proc/sys/kernel/random/boot_id"),
            "11111111-2222-3333-4444-555555555555",
        )
        .unwrap();
        let part = blocks.join("sda/sda1");
        fs::create_dir_all(&part).unwrap();
        fs::create_dir_all(root.join("sys/dev/block")).unwrap();
        std::os::unix::fs::symlink(&part, root.join("sys/dev/block/8:1")).unwrap();
        std::os::unix::fs::symlink(blocks.join("md0"), root.join("sys/dev/block/9:0")).unwrap();
        for (f, v) in [
            ("sda/diskseq", "11"),
            ("sda/stat", "999 0 999 2 0 0 0 0 0 0 0"),
            ("sda/sda1/dev", "8:1"),
            ("sda/sda1/partition", "1"),
            ("sda/sda1/stat", "2 0 5 5 2 0 4 3 0 2 5"),
            ("md0/dev", "9:0"),
            ("md0/diskseq", "25"),
            ("md0/stat", "8 0 14 2 1 0 0 0 0 2 3"),
        ] {
            fs::write(blocks.join(f), v).unwrap();
        }
        let read = |now, at| {
            let slot = |block: [u32; 2]| json!({"Ok":{"block":block,"total":4096,"free":1024,"used":3072}});
            ctx.cache_put("monitoring.sonde",json!({"version":1,"checked":20,"disks":[],
            "host":{"at":at,"uptime":{"Ok":90},"network":{"Err":"missing"},"sensors":{"Err":"missing"},
            "volumes":[slot([8,1]),{"Err":"missing"},slot([9,0])]}}),60);
            collect(&ctx, root, now).unwrap()["_monitoring"].clone()
        };
        let first = read(120, 110);
        assert_eq!(first["storage.root_read_bytes"], 2560);
        assert!(first["storage.root_read"].is_null());
        assert_eq!(first["raid.read_bytes"], 7168);
        assert_eq!(first["volume_raid"], "data");
        assert!(first["storage.data_read_bytes"].is_null());
        assert!(!first.to_string().contains("8:1"));
        fs::write(part.join("stat"), "4 0 35 7 3 0 4 4 0 7 8").unwrap();
        let second = read(150, 140);
        assert_eq!(second["storage.root_read"], 512.);
        assert_eq!(second["storage.root_write"], 0.);
        assert_eq!(second["storage.root_latency"], 1.);
        fs::write(blocks.join("sda/diskseq"), "12").unwrap();
        assert!(read(180, 170)["storage.root_read"].is_null());
        fs::write(part.join("dev"), "8:3").unwrap();
        assert!(read(210, 200)["storage.root_read_bytes"].is_null());
        fs::write(part.join("dev"), "8:1").unwrap();
        fs::write(part.join("stat"), "8 0 75 12 3 0 4 4 0 9 10").unwrap();
        let recovered = read(220, 215);
        assert_eq!(recovered["storage.root_read_bytes"], 75 * 512);
        assert!(recovered["storage.root_read"].is_null(), "lien interrompu");
        assert_eq!(recovered["raid.read"], 0.);
        assert_eq!(read(230, 225)["storage.root_read"], 0.);
        assert!(read(240, 150)["storage.root_read_bytes"].is_null());
        let fresh = read(270, 260);
        assert!(fresh["storage.root_read"].is_null(), "témoin périmé");
        assert_eq!(fresh["storage.root_read_bytes"], 75 * 512);
        assert_eq!(fresh["raid.read"], 0.);
        let md = blocks.join("md0/md");
        fs::write(md.join("array_state"), "inactive").unwrap();
        for now in [300, 330] {
            let stopped = read(now, now - 10);
            assert_eq!(stopped["volume_raid"], "data");
            assert!(stopped["storage.data_read_bytes"].is_null());
            assert!(stopped["raid.read_bytes"].is_null());
            assert!(stopped["raid.synced"].is_null());
            if now == 300 {
                fs::remove_file(md.join("sync_action")).unwrap();
            }
        }
        seed(&blocks, "md0");
        let resumed = read(360, 350);
        assert_eq!(resumed["raid.read_bytes"], 7168);
        assert!(resumed["raid.read"].is_null());
        assert_eq!(read(390, 380)["raid.read"], 0.);
        fs::remove_file(md.join("raid_disks")).unwrap();
        assert!(read(420, 410)["raid.read_bytes"].is_null());
        seed(&blocks, "md0");
        let recovered = read(450, 440);
        assert_eq!(recovered["raid.read_bytes"], 7168);
        assert!(recovered["raid.read"].is_null(), "topologie interrompue");
        assert_eq!(read(480, 470)["raid.read"], 0.);
    }

    #[test]
    fn separate_parallel_io_time_and_wait_per_direction() {
        let mut data = json!({});
        let current = [30, 82, 2100, 0, 0, 0, 800, 2300];
        io_delta([0; 8], current, 1., "raid", &mut data).unwrap();
        assert_eq!(data["raid.busy"], 80.);
        assert_eq!(data["raid.read_time"], 210.);
        assert_eq!(data["raid.write_time"], 0.);
        assert_eq!(data["raid.read_wait"], 70.);
        assert!(data["raid.write_wait"].is_null());
        assert_eq!(data["raid.queue"], 2.3);
        let mut second = json!({});
        io_delta(
            current,
            [30, 82, 2100, 5, 37, 35, 980, 2400],
            1.,
            "storage.home",
            &mut second,
        )
        .unwrap();
        assert_eq!(second["storage.home_write_time"], 3.5);
        assert!(second["storage.home_read_wait"].is_null());
        assert_eq!(second["storage.home_write_wait"], 7.);
        for frame in [data, second] {
            for id in frame.as_object().unwrap().keys() {
                let (group, key) = id.split_once('.').unwrap();
                assert!(crate::monitoring::allowed(group, key), "{id}");
            }
        }
        let mut reset = json!({});
        assert!(io_delta(current, [0; 8], 1., "raid", &mut reset).is_none());
        assert_eq!(reset, json!({}));
    }

    #[test]
    fn probe_storage_preserves_source_time_and_does_not_consume_a_repeated_first_point() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::mock(210, |_, _| panic!("accès extérieur"));
        let mut recorder = crate::monitoring::Recorder::start(dir.path());
        for (clk, at, sectors) in [(150, 128, 100), (155, 128, 100), (210, 188, 220)] {
            let sample = Io {
                block: [9, 11],
                sequence: 8,
                counters: [sectors, sectors, 0, 0, 0, 0, 0, 0],
            };
            let mut measures = json!({"storage_at":at,"raid.synced":7});
            super::io(&ctx, &sample, at, [1, 7], "raid", &mut measures);
            let mut fields = json!({"_monitoring":measures,"raid":"healthy"});
            recorder.observe(&ctx, "volumes", &mut fields, clk, 30);
        }
        drop(recorder);
        let db = crate::monitoring_history::History::reader(dir.path()).unwrap();
        let read = |k| db.read(k, 210, 100, 211).unwrap();
        for key in ["raid.synced", "raid.read_bytes"] {
            assert_eq!(
                read(key).iter().map(|p| p.at).collect::<Vec<_>>(),
                [128, 188],
                "{key}"
            );
        }
        let rate = read("raid.read");
        assert_eq!(rate.len(), 1);
        assert_eq!((rate[0].at, rate[0].mean()), (188, 1024.));
    }

    #[test]
    fn probe_storage_keeps_io_of_a_declared_volume_without_an_array_tile() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let blocks = root.join("sys/block");
        seed(&blocks, "md0");
        for (k, v) in [
            ("dev", "9:0"),
            ("diskseq", "6"),
            ("stat", "10 0 42 100 0 0 0 0 0 0 0"),
        ] {
            fs::write(blocks.join("md0").join(k), v).unwrap();
        }
        fs::create_dir_all(root.join("sys/dev/block")).unwrap();
        std::os::unix::fs::symlink(blocks.join("md0"), root.join("sys/dev/block/9:0")).unwrap();
        let mut ctx = Context::mock(121, |_, _| panic!("accès extérieur"));
        let mut settings = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        settings.volumes.insert("data".into(), "Data".into());
        ctx.settings = Some(settings.into());
        ctx.active = Some(std::sync::Arc::new(["storage".into()].into()));
        let mut system = sampler::collect(root, 120, 1);
        system.epoch = Some([1, 7]);
        let volume = json!({"Ok":{"block":[9,0],"total":1024,"used":512,"free":500}});
        for (md, alias) in [(true, false), (false, true)] {
            let host:Host=serde_json::from_value(json!({"at":110,"network":{"Err":"missing"},"uptime":{"Ok":90},"sensors":{"Err":"missing"},"volumes":[if alias{volume.clone()}else{json!({"Err":"missing"})},{"Err":"missing"},volume]})).unwrap();
            let storage =
                probe_storage::collect(root, md.then_some(blocks.as_path()), Some(&host), 118);
            let frame = Snapshot {
                version: 2,
                checked: 120,
                disks: vec![],
                host: Some(host),
                storage: Some(storage),
                system: Some(system.clone()),
            };
            assert!(frame.valid(0, 121));
            let out = project(&ctx, Some(&frame), 121).unwrap();
            assert!(out["raid"].is_null() && out["disks"].is_null());
            assert!(
                out["_monitoring"]["array"].is_null()
                    && out["_monitoring"]["raid.read_bytes"].is_null()
            );
            assert_eq!(
                out["_monitoring"]["storage.data_read_bytes"],
                42 * 512,
                "md {md}, témoin d’un rôle non déclaré {alias}"
            );
            assert!(out["_monitoring"]["storage.root_read_bytes"].is_null());
        }
    }

    #[test]
    fn history_io_accounts_for_early_reads_without_crossing_a_disk_change() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let ctx = Context::mock(200, |_, _| panic!("aucun accès distant"));
        let mut recorder = crate::monitoring::Recorder::start(root);
        for at in [140, 170, 200] {
            let mut fields = json!({});
            for (device, section) in [("vol", "storage"), ("array", "raid")] {
                let p = root.join(device);
                fs::create_dir_all(&p).unwrap();
                fs::write(p.join("dev"), if device == "vol" { "8:3" } else { "9:0" }).unwrap();
                let changed = section == "raid" && at >= 170;
                fs::write(p.join("diskseq"), if changed { "2" } else { "1" }).unwrap();
                let stats = if at == 140 {
                    "0 0 0 0 0 0 0 0 0 0 0"
                } else {
                    "40 0 120 400 0 0 0 0 0 600 1200"
                };
                fs::write(p.join("stat"), stats).unwrap();
                io(&ctx, &p, at, section, &mut fields);
            }
            let mut frame = json!({"_monitoring":fields});
            recorder.observe(&ctx, "volumes", &mut frame, at, 30);
        }
        let live = ctx.cache_get("monitoring.live.volumes").unwrap();
        assert_eq!(live["values"]["storage.read"], 0.);
        assert!(live["values"]["storage.read_wait"].is_null());
        drop(recorder);
        let db = crate::monitoring_history::History::reader(root).unwrap();
        let read = |key: &str| db.read(key, 200, 140, 201).unwrap();
        for (key, n) in [
            ("read", 1024.),
            ("write", 0.),
            ("read_wait", 10.),
            ("busy", 1.),
            ("queue", 0.02),
            ("io_ms", 600.),
            ("latency", 10.),
            ("iops", 40. / 60.),
        ] {
            let points = read(&format!("storage.{key}"));
            assert_eq!(points.len(), 1, "{key}");
            assert_eq!(points[0].mean(), n, "{key}");
        }
        assert!(read("storage.write_wait").is_empty());
        assert!(read("raid.read").is_empty());
        assert_eq!(read("raid.read_bytes").last().unwrap().mean(), 61440.);
    }
    #[test]
    fn monitoring_mount_and_io_are_tied_to_one_device() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("proc/self")).unwrap();
        fs::write(root.join("proc/self/mountinfo"),"1 0 0:27 / / rw - overlay overlay rw\n2 1 8:2 /portal /appdata rw - ext4 /dev/sda2 rw\n").unwrap();
        let mounts = Mounts::read(root).unwrap();
        assert_eq!(mounts.block("/appdata", false), Some("8:2"));
        assert!(mounts.block("/", false).is_none());
        assert!(mounts.block("/appdata/subdirectory", false).is_none());
        for (name, value) in [
            ("dev", "8:2"),
            ("diskseq", "8"),
            ("stat", "10 0 10 5 0 0 0 0 0 40 80"),
        ] {
            fs::write(root.join(name), value).unwrap();
        }
        let ctx = Context::offline();
        let read = |now| {
            let mut data = json!({});
            io(&ctx, root, now, "storage", &mut data);
            data
        };
        assert!(read(100)["storage.read"].is_null());
        fs::write(root.join("stat"), "20 0 30 55 0 0 0 0 0 3040 6080").unwrap();
        let next = read(120);
        assert_eq!(next["storage.read"], 512.);
        assert_eq!(next["storage.busy"], 15.);
        assert_eq!(next["storage.latency"], 5.);
        assert_eq!(next["storage.queue"], 0.3);
        assert!(read(140)["storage.latency"].is_null());
        fs::write(root.join("diskseq"), "9").unwrap();
        assert!(read(160)["storage.read"].is_null());
        fs::write(root.join("stat"), "1 0 3 2 0 0 0 0 0 0 0").unwrap();
        let reset = read(180);
        assert!(reset["storage.read"].is_null());
        assert_eq!(reset["storage.read_bytes"], 1536);
    }
}
