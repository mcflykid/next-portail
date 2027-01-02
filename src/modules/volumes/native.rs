//! Mesures locales à partir du montage exact et de la seule grappe identifiable.
use super::*;
use crate::monitoring::linux::{self, Mounts};
use crate::monitoring::{IO_SECTIONS, io_delta, io_key};

fn single(root: &Path) -> Option<Array> {
    let mut found = None;
    for entry in fs::read_dir(root).ok()? {
        let path = entry.ok()?.path();
        let name = path.file_name()?.to_str()?;
        if !name
            .strip_prefix("md")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        // Un id « raid » ne départage pas plusieurs grappes. Ne pas élire la pire.
        if found.is_some() {
            return None;
        }
        let md = path.join("md");
        let members = scan_array(&md);
        let state = linux::text(&md.join("array_state"), 64);
        let condition = state.as_deref().map(str::trim);
        let Some(mut selected) = members else {
            // Le noyau peut retirer sync_action et les membres à l’arrêt.
            // Seul un arrêt explicite reste concluant sans cette topologie.
            if !matches!(condition, Some("inactive" | "clear")) {
                return None;
            }
            found = Some(Array {
                name: Some(name.to_owned()),
                state: Some("offline"),
                details: json!({"condition":condition}),
                ..Array::default()
            });
            continue;
        };
        if let Some(level) = linux::text(&md.join("level"), 32)
            && matches!(
                level.trim(),
                "raid0" | "raid1" | "raid4" | "raid5" | "raid6" | "raid10" | "linear"
            )
        {
            selected.details["level"] = json!(level.trim());
        }
        if let Some(bytes) = linux::text(&path.join("size"), 64)
            .and_then(|n| n.trim().parse::<u64>().ok())
            .and_then(|n| n.checked_mul(512))
            .filter(|n| *n > 0)
        {
            selected.details["bytes"] = json!(bytes);
        }
        if let Some(state) = condition {
            if matches!(
                state,
                "clean"
                    | "active"
                    | "active-idle"
                    | "write-pending"
                    | "inactive"
                    | "clear"
                    | "readonly"
                    | "read-auto"
                    | "suspended"
            ) {
                selected.details["condition"] = json!(state);
            }
            match state {
                "inactive" | "clear" => selected.state = Some("offline"),
                "clean" | "active" | "active-idle" | "write-pending" => (),
                _ if selected.state == Some("healthy") => selected.state = Some("warning"),
                _ => (),
            }
        } else if selected.state == Some("healthy") {
            selected.state = None;
        }
        if selected.state == Some("offline") {
            selected.operation = Value::Null;
        } else if selected.members.values().any(|d| d["state"] == "fault") {
            selected.state = Some("degraded");
        }
        if selected.state == Some("healthy")
            && selected.members.values().any(|d| d["state"] == "pending")
        {
            selected.state = Some("warning");
        }
        selected.name = Some(name.to_owned());
        found = Some(selected);
    }
    found
}

// Source de transition en l’absence du profil de sonde. Aucun repli implicite.
// Corréler au système explicite et à une observation datée. Aucune reprise d'historique.
fn smart(ctx: &Context, now: i64) -> Result<Vec<Value>> {
    let id = ctx.env("BESZEL_SYSTEM_ID")?;
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        || !["NEXT_BESZEL_URL", "BESZEL_USERNAME", "BESZEL_PASSWORD"]
            .iter()
            .all(|name| crate::config::ready(ctx, name))
    {
        return Err("unavailable");
    }
    let rows = inventory(
        ctx,
        "smart_devices",
        &format!("&filter=system%3D%22{id}%22"),
    )?;
    let mut disks = BTreeMap::<String, Value>::new();
    for row in rows {
        if row["system"] != id || row["type"] == "mdraid" {
            continue;
        }
        let Some(name) = row["name"]
            .as_str()
            .and_then(|v| v.rsplit('/').next())
            .filter(|v| {
                !v.is_empty()
                    && v.len() <= 96
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            })
            .map(str::to_owned)
        else {
            continue;
        };
        let checked = row["updated"]
            .as_str()
            .and_then(|v| v.parse::<jiff::Timestamp>().ok())
            .map(|ts| ts.as_second())
            .filter(|&t| crate::smart_wire::fresh(t, now));
        // Garder le manque dans la couverture, sans emprunter une température
        // ou un état ancien. Deux alias ne valent pas deux disques. En cas de
        // contradiction seul un échec récent est concluant.
        let mut disk = if let Some(at) = checked {
            let mut item = row;
            // Une source de transition n’est pas propriétaire du nom matériel.
            if let Some(attrs) = item.as_object_mut() {
                attrs.remove("model");
            }
            item["_checked"] = json!(at);
            item
        } else {
            json!({"name":name})
        };
        if let Some(other) = disks.get(&name) {
            let failure = [other, &disk]
                .into_iter()
                .filter(|v| v["state"] == "FAILED")
                .filter_map(|v| v["_checked"].as_i64())
                .max();
            disk = if let Some(at) = failure {
                json!({"name":name,"state":"FAILED","_checked":at})
            } else {
                json!({"name":name})
            };
        }
        disks.insert(name, disk);
    }
    Ok(disks.into_values().collect())
}

// Raccorder le seul emplacement déclaré. Une panne reste un fait SMART
// lorsque md est illisible. Si md est lisible, vérifier aussi le parent bloc.
fn probe(ctx: &Context, array: &mut Array, now: i64) {
    let Some(snapshot) = ctx.sonde(now) else {
        return;
    };
    let known = !array.members.is_empty();
    for disk in snapshot.disks {
        let mut members = array.members.iter().filter(|(_, v)| v["slot"] == disk.slot);
        let member = members.next().map(|(name, _)| name.clone());
        if members.next().is_some() {
            continue;
        }
        let entry = array
            .members
            .entry(member.unwrap_or_else(|| format!("probe:{}", disk.slot)))
            .or_insert_with(|| json!({"state":"unknown","slot":disk.slot,"ok":null}));
        let expected = || {
            let name = entry["smart_parent"]
                .as_str()
                .or_else(|| entry["device"].as_str())?;
            if !device(name) {
                return None;
            }
            let dev = linux::text(&ctx.blocks.as_deref()?.join(name).join("dev"), 64)?;
            let (major, minor) = dev.trim().split_once(':')?;
            Some([major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?])
        };
        let matched = !known || disk.block.is_none() || disk.block == expected();
        crate::monitoring::smart_observation(entry, &disk, snapshot.checked, now, matched);
    }
}

fn mount<'a>(table: &'a Mounts, path: &Path) -> Option<&'a str> {
    table.block(path.to_str()?, false)
}

fn stats(raw: &str) -> Option<[u64; 8]> {
    let mut counters = [0; 8];
    let fields = raw.split_ascii_whitespace().take(11).collect::<Vec<_>>();
    for (out, key) in counters.iter_mut().zip([0, 2, 3, 4, 6, 7, 9, 10]) {
        *out = fields.get(key)?.parse().ok()?;
    }
    Some(counters)
}

fn io(
    ctx: &Context,
    path: &Path,
    now: i64,
    boot: &str,
    section: &str,
    expected: Option<&str>,
    data: &mut Value,
) -> Option<String> {
    let dev = linux::text(&path.join("dev"), 64)?;
    if expected.is_some_and(|id| id != dev.trim()) {
        return None;
    }
    let seq = linux::text(&path.join("diskseq"), 64)
        .or_else(|| linux::text(&path.join("../diskseq"), 64))?;
    let identity = format!("{boot}:{}:{}", dev.trim(), seq.trim().parse::<u64>().ok()?);
    let sample = stats(&linux::text(&path.join("stat"), 1024)?)?;
    for (key, n) in [("read_bytes", sample[1]), ("write_bytes", sample[4])] {
        data[io_key(section, key)] = json!(n.checked_mul(512)?);
    }
    let key = format!("monitoring.io.{section}");
    let old = ctx.cache_get(&key).unwrap_or_default();
    ctx.cache_put(
        &key,
        json!({"at":now,"identity":identity,"stats":sample}),
        3601,
    );
    if old["identity"] == identity
        && linux::recent(&old, now, linux::interval(ctx, "storage", "raid", 30))
    {
        // Un reset invalide le débit mais laisse lisibles les compteurs courants.
        let _ = io_delta(
            serde_json::from_value(old["stats"].clone()).ok()?,
            sample,
            (now - old["at"].as_i64()?) as f64,
            section,
            data,
        );
    }
    Some(dev.trim().to_owned())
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
    blocks: &mut BTreeMap<&'static str, String>,
) -> Option<Value> {
    use crate::smart_wire::{Issue, VOLUMES};
    let names = &ctx.settings.as_ref()?.volumes;
    if names.is_empty() {
        return None;
    }
    let mut storage = json!({"shared":false,"_count":names.len()});
    let source = ctx.sonde(now).and_then(|s| s.host);
    let mut status = json!({});
    for (i, key) in VOLUMES.iter().enumerate() {
        if !names.contains_key(*key) {
            continue;
        }
        let space = (|| {
            let host = source.as_ref().ok_or(Issue::Unavailable)?;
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
                blocks.insert(*key, format!("{}:{}", v.block[0], v.block[1]));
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

pub(super) fn collect(ctx: &Context, root: &Path, now: i64) -> Result<Value> {
    let mut data = json!({});
    let mounts = Mounts::read(root);
    let boot = linux::boot(root);
    let mut values = json!({});
    let mut blocks = BTreeMap::new();
    let mut raid_block = None;
    if ctx.owns("volumes", "storage") {
        let sample = |p: &Path| {
            let device = mount(mounts.as_ref()?, p)?;
            let (dev, v) = filesystem(p)?;
            let stats = (dev, usage_stats(&v)?);
            #[cfg(target_os = "linux")]
            if format!("{}:{}", libc::major(stats.0), libc::minor(stats.0)) != device {
                return None;
            }
            Some((device, stats, linux::inodes(&v)))
        };
        let storage = host_storage(ctx, now, &mut data, &mut blocks).unwrap_or_else(|| {
            let local = sample(Path::new("/"));
            let home = ctx.appdata.as_deref().and_then(sample);
            if let Some((_, _, counts)) = &local {
                record_inodes(&mut data, "root", *counts);
            }
            if let Some((dev, _, counts)) = &home
                && local.as_ref().is_none_or(|(other, ..)| other != dev)
            {
                record_inodes(&mut data, "home", *counts);
            }
            if let (Some((dev, ..)), Some(boot)) = (&home, &boot) {
                let path = root.join("sys/dev/block").join(dev);
                io(ctx, &path, now, boot, "storage", Some(dev), &mut data);
            }
            storage_projection(
                local.map(|(_, v, _)| v),
                home.map(|(_, v, _)| v),
                Value::Null,
            )
        });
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
    if ctx.owns("volumes", "raid") {
        let mut array = ctx.blocks.as_deref().and_then(single).unwrap_or_default();
        let state = array.state.unwrap_or("unknown");
        if let (Some(dir), Some(name)) = (&ctx.blocks, &array.name) {
            let path = dir.join(name);
            if state != "offline"
                && let Some(boot) = &boot
            {
                raid_block = io(ctx, &path, now, boot, "raid", None, &mut data);
            }
            if raid_block.is_none() {
                // Une grappe arrêtée ne devient pas un autre disque sous son rôle de volume.
                raid_block = linux::text(&path.join("dev"), 64).map(|id| id.trim().to_owned());
            }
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
        let mut combined = if ctx.sonde_smart() {
            probe(ctx, &mut array, now);
            combine(array, Vec::new())
        } else {
            combine(array, smart(ctx, now).unwrap_or_default())
        };
        // L’état SMART ne permet jamais de conclure à l’état de la grappe.
        combined["raid"] = json!(state);
        values
            .as_object_mut()
            .unwrap()
            .append(combined.as_object_mut().unwrap());
    }
    // Le témoin identifie le bloc. Seul son compteur est lu, jamais celui du
    // disque parent. Une grappe déjà mesurée reste dans sa propre section.
    for (role, dev) in blocks {
        if raid_block.as_ref() == Some(&dev) {
            data["volume_raid"] = json!(role);
        } else if let Some(boot) = &boot {
            let path = root.join("sys/dev/block").join(&dev);
            io(
                ctx,
                &path,
                now,
                boot,
                &format!("storage.{role}"),
                Some(&dev),
                &mut data,
            );
        }
    }
    // Un bloc absent ou non vérifié interrompt sa propre série, même s’il
    // revient sous le même numéro dès le cycle suivant.
    for section in IO_SECTIONS {
        if data.get(io_key(section, "write_bytes")).is_none() {
            ctx.cache_put(&format!("monitoring.io.{section}"), Value::Null, 0);
        }
    }
    values["_monitoring"] = data;
    values["_observed_at"] = json!(now);
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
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
            let v = collect(&ctx, root, 100).unwrap();
            assert_eq!(v["raid"], "healthy");
            assert!(v["disks"][0]["ok"].is_null());
        }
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
    fn monitoring_smart_only_accepts_current_disks_from_the_selected_system() {
        let tmp = tempfile::tempdir().unwrap();
        let mut ctx = Context::mock(7200, |service, path| {
            assert_eq!(service, "beszel");
            assert!(path.contains("smart_devices") && path.contains("chosen"));
            let items = json!([
              {"id":"1","system":"chosen","name":"sda","type":"sat","state":"FAILED","updated":"1970-01-01T01:58:00Z"},
              {"id":"2","system":"other","name":"sdb","type":"sat","state":"PASSED","updated":"1970-01-01T01:59:00Z"},
              {"id":"3","system":"chosen","name":"md1","type":"mdraid","state":"PASSED","updated":"1970-01-01T01:59:00Z"},
              {"id":"4","system":"chosen","name":"sdc","type":"sat","state":"PASSED","temp":42,"updated":"1970-01-01T00:00:00Z"},
              {"id":"5","system":"chosen","name":"/dev/sda","type":"sat","state":"PASSED","updated":"1970-01-01T01:58:00Z"},
              {"id":"6","system":"chosen","name":"sdd","type":"sat","state":"PASSED","updated":"1970-01-01T02:05:00Z"}
            ]);
            Ok(
                json!({"page":1,"perPage":100,"totalPages":1,"totalItems":6,"items":items})
                    .to_string()
                    .into_bytes(),
            )
        });
        ctx.cache_put("beszel_token", json!("fixture"), 60);
        ctx.inputs = Some(std::sync::Arc::new(
            [("BESZEL_SYSTEM_ID", Ok("chosen".to_owned()))].into(),
        ));
        ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
        let frame = collect(&ctx, tmp.path(), 7200).unwrap();
        assert_eq!(frame["raid"], "unknown");
        let disks = frame["disks"].as_array().unwrap();
        assert_eq!(disks.iter().filter(|d| d["device"] == "sda").count(), 1);
        assert_eq!(disks.len(), 3);
        let failure = disks.iter().find(|d| d["device"] == "sda").unwrap();
        assert_eq!(failure["smartAt"], 7080);
        assert!(
            disks
                .iter()
                .filter(|d| d["device"] != "sda")
                .all(|d| d["smartAt"].is_null())
        );
        assert!(
            disks
                .iter()
                .any(|d| d["device"] == "sda" && d["ok"] == false)
        );
        for disk in disks.iter().filter(|d| d["device"] != "sda") {
            assert!(disk["ok"].is_null() && disk["temp"].is_null());
        }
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
                io(&ctx, &p, at, "boot", section, None, &mut fields).unwrap();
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
        assert_eq!(mount(&mounts, Path::new("/appdata")), Some("8:2"));
        assert!(mount(&mounts, Path::new("/")).is_none());
        assert!(mount(&mounts, Path::new("/appdata/subdirectory")).is_none());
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
            io(&ctx, root, now, "boot", "storage", None, &mut data).unwrap();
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
