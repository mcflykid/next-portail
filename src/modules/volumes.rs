use super::metrics::{current, inventory, parse};
use crate::{Context, Result, rows, string};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
};

mod native;

fn device(s: &str) -> bool {
    if let Some(end) = s.strip_prefix("sd") {
        return !end.is_empty() && end.bytes().all(|c| c.is_ascii_lowercase());
    }
    fn digits(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
    }
    s.strip_prefix("nvme").is_some_and(|x| {
        x.split_once('n')
            .map_or_else(|| digits(x), |(a, b)| digits(a) && digits(b))
    })
}
fn parent_device(name: &str, path: &Path) -> Option<String> {
    let block = path.join("block");
    if block.join("partition").is_file()
        && let Ok(block) = fs::canonicalize(block)
        && let Some(parent) = block
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
        && device(parent)
    {
        return Some(parent.to_owned());
    }
    if let Some((parent, partition)) = name.split_once('p')
        && parent.starts_with("nvme")
        && !partition.is_empty()
        && partition.bytes().all(|c| c.is_ascii_digit())
        && device(parent)
    {
        return Some(parent.to_owned());
    }
    let parent = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (parent != name && parent.starts_with("sd") && device(parent)).then(|| parent.to_owned())
}
fn label(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect()
}
// Le modèle suit le lien du membre md. Ne jamais associer une partition
// à un autre disque en déduisant simplement son nom de son numéro.
fn member_model(entry: &Path, name: &str, parent: Option<&str>) -> Option<String> {
    use crate::monitoring::linux::text;
    let block = entry.join("block");
    let device = if block.is_symlink() {
        let target = fs::canonicalize(block).ok()?;
        if target.file_name()? != name {
            return None;
        }
        if let Some(parent) = parent {
            let disk = target.parent()?;
            if !target.join("partition").is_file() || disk.file_name()? != parent {
                return None;
            }
            disk.join("device")
        } else {
            target.join("device")
        }
    } else {
        block.join("device")
    };
    let model = label(&text(&device.join("model"), 96)?);
    if model.is_empty() {
        return None;
    }
    if let Some(vendor) = text(&device.join("vendor"), 24) {
        let brand = vendor.trim();
        if !matches!(brand, "" | "ATA" | "NVMe" | "SCSI")
            && brand
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b' ')
            && !model
                .to_ascii_lowercase()
                .starts_with(&brand.to_ascii_lowercase())
        {
            return Some(format!("{brand} {model}"));
        }
    }
    Some(model)
}

fn round(n: f64) -> f64 {
    (n * 10.).round() / 10.
}
#[derive(Default)]
struct Array {
    name: Option<String>,
    members: BTreeMap<String, Value>,
    state: Option<&'static str>,
    operation: Value,
    details: Value,
}
fn severity(state: Option<&str>) -> u8 {
    match state {
        Some("degraded") => 4,
        Some("warning") => 3,
        Some("busy") => 2,
        Some(_) => 1,
        None => 0,
    }
}
fn scan(root: &Path) -> Option<Array> {
    let mut dirs: Vec<_> = fs::read_dir(root)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("md"))
        .map(|e| e.path().join("md"))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    // Ne jamais mélanger les numéros d'emplacements de deux grappes.
    dirs.iter()
        .map(|dir| {
            let mut array = scan_array(dir).unwrap_or_else(|| Array {
                state: Some("warning"),
                ..Array::default()
            });
            array.name = dir
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .map(str::to_owned);
            array
        })
        .max_by_key(|array| severity(array.state))
}
fn scan_array(md: &Path) -> Option<Array> {
    let read = |p: &Path| fs::read_to_string(p).ok().map(|s| s.trim().to_owned());
    let count = read(&md.join("raid_disks"))?.parse::<u16>().ok()?;
    if !(1..=1024).contains(&count) {
        return None;
    }
    let mut empty: BTreeSet<_> = (1..=count).collect();
    let mut array = Array::default();
    for entry in fs::read_dir(md).ok()? {
        let e = entry.ok()?;
        let Some(name) = e
            .file_name()
            .to_str()?
            .strip_prefix("dev-")
            .map(str::to_string)
        else {
            continue;
        };
        let flags = read(&e.path().join("state"))?;
        let slot = match read(&e.path().join("slot"))?.as_str() {
            "none" | "-1" => None,
            raw => {
                let n = raw.parse::<u16>().ok()?.checked_add(1)?;
                // Un doublon ou un numéro hors grappe ne prouve aucune
                // correspondance fiable entre l’emplacement et le disque.
                if !empty.remove(&n) {
                    return None;
                }
                Some(n)
            }
        };
        let state = if flags.split(',').any(|s| s == "faulty") {
            "fault"
        } else if flags.split(',').any(|s| s == "in_sync") {
            "sync"
        } else if slot.is_some() {
            "pending"
        } else {
            "spare"
        };
        let mut member = json!({"slot":slot,"state":state,"ok":null});
        let parent = parent_device(&name, &e.path());
        if device(&name) || parent.is_some() {
            member["device"] = json!(name);
            if let Some(model) = member_model(&e.path(), &name, parent.as_deref()) {
                member["label"] = json!(model);
            }
            if let Some(size) =
                read(&e.path().join("block/size")).and_then(|s| s.parse::<u64>().ok())
            {
                member["size"] = json!(round(size as f64 / 2097152.))
            }
        }
        if let Some(parent) = parent {
            member["smart_parent"] = json!(parent);
        }
        array.members.insert(name, member);
    }
    let degraded = read(&md.join("degraded"))?.parse::<u32>().ok()?;
    let action = read(&md.join("sync_action"))?;
    array.details = json!({"members":count, "degraded":degraded});
    let running = matches!(
        action.as_str(),
        "check" | "repair" | "recover" | "resync" | "reshape"
    );
    if running || matches!(action.as_str(), "idle" | "frozen") {
        array.details["action"] = json!(action);
    }
    array.state = Some(match action.as_str() {
        _ if degraded > 0 || !empty.is_empty() => "degraded",
        _ if running => "busy",
        "idle" => "healthy",
        // md suspend la synchronisation et interdit de démarrer la suivante.
        "frozen" => "warning",
        _ => "unknown",
    });
    for slot in empty {
        array.members.insert(
            format!("missing:{slot}"),
            json!({"state":"missing","slot":slot,"ok":null}),
        );
    }
    if running
        && let Some(s) = read(&md.join("sync_completed"))
        && let Some((a, b)) = s.split_once('/')
        && let (Ok(done), Ok(total)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>())
        && done <= total
        && total > 0
    {
        array.operation = json!({"action":action,"percent":round(100.*done as f64/total as f64)});
    }
    Some(array)
}
fn filesystem(path: &Path) -> Option<(u64, libc::statvfs)> {
    Some((
        fs::metadata(path).ok()?.dev(),
        crate::monitoring::linux::filesystem_stats(path).ok()?,
    ))
}
fn usage(path: &Path) -> Option<(u64, Value)> {
    let (device, v) = filesystem(path)?;
    Some((device, usage_stats(&v)?))
}
fn usage_stats(v: &libc::statvfs) -> Option<Value> {
    Some(space_values(crate::monitoring::linux::capacity(v)?))
}

fn space_values([total, used, free]: [u64; 3]) -> Value {
    let gib = |n: u64| (n as f64 / 1073741824. * 100.).round() / 100.;
    json!({"total":gib(total),"used":gib(used),"free":gib(free),"percent":round(100.*used as f64/total as f64)})
}
pub fn read(ctx: &Context) -> Result<Value> {
    if ctx.monitoring() {
        return native::collect(ctx, Path::new("/"), ctx.now());
    }
    if !ctx.owns("volumes", "raid") {
        return Ok(json!({"storage":storage(ctx,&current(ctx).unwrap_or_default())}));
    }
    let md = ctx.blocks.as_deref().and_then(scan).unwrap_or_default();
    let snapshot = current(ctx);
    let smart = match &snapshot {
        Ok(sample) => string(&sample["query"])
            .and_then(|query| inventory(ctx, "smart_devices", &format!("&{query}"))),
        Err(reason) => Err(*reason),
    };
    let snapshot = snapshot.unwrap_or_default();
    if md.members.is_empty()
        && let Err(reason) = smart
    {
        // Un refus doit remplacer le relevé précédent, même si seul le stockage reste lisible.
        return match reason {
            "auth" if ctx.owns("volumes", "storage") => {
                Ok(json!({"storage":storage(ctx,&snapshot)}))
            }
            "auth" => Err("auth"),
            _ => Err("unavailable"),
        };
    }
    let mut fields = combine(md, smart.unwrap_or_default());
    if ctx.owns("volumes", "storage") {
        fields["storage"] = storage(ctx, &snapshot);
    }
    Ok(fields)
}

fn combine(mut md: Array, smart: Vec<Value>) -> Value {
    let mut raid = None;
    let fallback = if md.members.is_empty() {
        "unknown"
    } else {
        "other"
    };
    let mut disks = Vec::new();
    for d in smart {
        let state = d["state"].as_str().unwrap_or("");
        let kind = d["type"].as_str().unwrap_or("");
        if kind == "mdraid" {
            // Si Linux a choisi une grappe, ne lui associer que son propre relevé SMART.
            if let Some(selected) = md.name.as_deref()
                && d["name"].as_str().and_then(|n| n.rsplit('/').next()) != Some(selected)
            {
                continue;
            }
            let attrs = parse(&d["attributes"]).unwrap_or_default();
            let attr =
                |name: &str| rows(&attrs).ok()?.iter().find(|x| x["n"] == name)?["rs"].as_str();
            let state = Some(
                if state == "FAILED" || matches!(attr("ArrayState"), Some("degraded" | "broken")) {
                    "degraded"
                } else if matches!(
                    attr("SyncAction"),
                    Some("recover" | "resync" | "reshape" | "check" | "repair")
                ) {
                    "busy"
                } else if state == "PASSED"
                    && matches!(
                        attr("ArrayState"),
                        Some("active" | "clean" | "active-idle" | "write-pending")
                    )
                {
                    "healthy"
                } else {
                    "warning"
                },
            );
            if severity(state) > severity(raid) {
                raid = state;
            }
            continue;
        }
        let name = d["name"]
            .as_str()
            .unwrap_or("")
            .rsplit('/')
            .next()
            .unwrap_or("");
        if name.trim().is_empty() {
            continue;
        }
        let mut member = md
            .members
            .remove(name)
            .or_else(|| {
                let mut candidates = md
                    .members
                    .iter()
                    .filter(|(_, disk)| disk["smart_parent"] == name);
                let key = candidates.next()?.0.clone();
                if candidates.next().is_some() {
                    return None;
                }
                md.members.remove(&key)
            })
            .unwrap_or_else(|| json!({"state":fallback}));
        if let Some(fields) = member.as_object_mut() {
            fields.remove("smart_parent");
        }
        if device(name) {
            member["device"] = json!(name)
        }
        member["model"] = json!(match kind.to_lowercase().as_str() {
            "sat" => "SATA",
            "nvme" => "NVMe",
            _ => "Disque",
        });
        if let Ok(model) = string(&d["model"]) {
            member["label"] = json!(label(model))
        }
        if let Some(size) = d["capacity"].as_u64().filter(|s| *s > 0) {
            member["size"] = json!(round(size as f64 / 1073741824.))
        }
        if let Some(checked) = d["_checked"].as_i64() {
            member["smartAt"] = json!(checked);
        }
        member["temp"] = json!(d["temp"].as_f64());
        member["ok"] = match state {
            "PASSED" => json!(true),
            "FAILED" => json!(false),
            _ => Value::Null,
        };
        disks.push(member);
    }
    for member in md.members.values_mut() {
        if let Some(fields) = member.as_object_mut() {
            fields.remove("smart_parent");
        }
    }
    disks.extend(md.members.into_values());
    disks.sort_by_key(|d| d["slot"].as_u64().unwrap_or(u64::MAX));
    let raid = [md.state, raid]
        .into_iter()
        .max_by_key(|s| severity(*s))
        .flatten()
        .or_else(|| {
            disks
                .iter()
                .any(|disk| disk["ok"].is_boolean())
                .then_some("unknown")
        });
    json!({"raid":raid,"disks":disks,"operation":md.operation})
}

fn storage(ctx: &Context, snapshot: &Value) -> Value {
    let volumes = &snapshot["stats"]["efs"];
    let fs = if !ctx.simulated()
        && let Ok(label) = ctx.env("BESZEL_VOLUME")
    {
        &volumes[label.as_str()]
    } else {
        volumes
            .as_object()
            .filter(|o| o.len() == 1)
            .and_then(|o| o.values().next())
            .unwrap_or(&Value::Null)
    };
    let mut data = Value::Null;
    if let (Some(t), Some(u)) = (fs["d"].as_f64(), fs["du"].as_f64())
        && t > 0.
        && (0.0..=t).contains(&u)
    {
        data = json!({"total":t,"used":u,"free":t-u,"percent":round(100.*u/t)});
    }
    let (root, home) = if ctx.simulated() {
        (
            Some((1, json!({"total":80,"used":36,"free":44,"percent":45}))),
            Some((2, json!({"total":100,"used":28,"free":72,"percent":28}))),
        )
    } else {
        (
            usage(Path::new("/")),
            usage(ctx.appdata.as_deref().unwrap_or(&ctx.output)),
        )
    };
    storage_projection(root, home, data)
}

fn storage_projection(
    root: Option<(u64, Value)>,
    home: Option<(u64, Value)>,
    data: Value,
) -> Value {
    // Deux chemins locaux peuvent désigner le même système de fichiers. Les
    // capacités seules ne permettent jamais un rapprochement avec l'hôte Beszel.
    let shared = matches!((&root,&home),(Some((a,_)),Some((b,_))) if a==b);
    let home = home.filter(|_| !shared).map(|(_, v)| v);
    json!({"data":data,"home":home,"root":root.map(|(_,v)|v),"shared":shared})
}
#[test]
fn storage_without_raid_skips_smart() {
    let mut ctx = Context::mock(100, |_, _| panic!("appel inutile"));
    ctx.active = Some(std::sync::Arc::new(["storage".to_string()].into()));
    ctx.cache_put(
        "system_sample",
        json!({"query":"test","stats":{"efs":{"RAID6":{"d":20,"du":5}}}}),
        2,
    );
    assert_eq!(read(&ctx).unwrap()["storage"]["data"]["free"], 15.0);
    assert!(super::export::affected(
        "volumes",
        &["storage".to_string(), "raid".to_string()].into(),
        &ctx
    ));
}

#[test]
fn raid_without_local_members_distinguishes_denied_access_from_an_outage() {
    for cached_sample in [false, true] {
        for (cause, expected) in [("timeout", "unavailable"), ("auth", "auth")] {
            let mut ctx = Context::mock(100, move |service, path| {
                assert_eq!(service, "beszel");
                assert!(path.ends_with("/auth-with-password"));
                Err(cause)
            });
            ctx.active = Some(std::sync::Arc::new(["raid".to_string()].into()));
            if cached_sample {
                ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
            }
            assert_eq!(read(&ctx), Err(expected), "cached_sample={cached_sample}");
        }
    }
}

#[test]
fn smart_rejection_invalidates_the_beszel_token_without_retrying() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let mut ctx = Context::mock(100, move |service, path| {
        assert_eq!(service, "beszel");
        match count.fetch_add(1, Ordering::SeqCst) {
            0 => {
                assert!(path.contains("/smart_devices/"));
                Err("auth") // 401 ou 403 du transport
            }
            1 => {
                assert!(path.ends_with("/auth-with-password"));
                Ok(br#"{"token":"renewed"}"#.to_vec())
            }
            2 => {
                assert!(path.contains("/smart_devices/"));
                Ok(br#"{"page":1,"perPage":100,"totalPages":1,"totalItems":1,
                    "items":[{"id":"disk","name":"sda","state":"PASSED"}]}"#
                    .to_vec())
            }
            _ => panic!("appel inattendu"),
        }
    });
    ctx.active = Some(Arc::new(["raid".to_string()].into()));
    ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
    ctx.cache_put("beszel_token", json!("expired"), 20);
    assert_eq!(read(&ctx), Err("auth"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(ctx.cache_get("beszel_token").is_none());
    assert_eq!(read(&ctx).unwrap()["disks"][0]["ok"], true);
    assert_eq!(ctx.cache_get("beszel_token"), Some(json!("renewed")));
}

#[test]
fn denied_raid_without_local_members_keeps_only_available_storage() {
    for cached_sample in [false, true] {
        let ctx = Context::mock(100, |_, _| Err("auth"));
        if cached_sample {
            ctx.cache_put(
                "system_sample",
                json!({"query":"test","stats":{"efs":{"RAID6":{"d":20,"du":5}}}}),
                20,
            );
        }
        let fields = read(&ctx).unwrap();
        assert!(fields.get("raid").is_none());
        assert!(fields.get("operation").is_none());
        assert!(fields.get("disks").is_none());
        assert_eq!(fields["storage"]["root"]["free"], 44);
        assert_eq!(fields["storage"]["home"]["free"], 72);
        if cached_sample {
            assert_eq!(fields["storage"]["data"]["free"], 15.);
        } else {
            assert!(fields["storage"]["data"].is_null());
        }
    }
}

#[test]
fn local_mounts_are_distinct_in_demo_and_never_reuse_ambiguous_beszel_volumes() {
    let ctx = Context::offline();
    let snapshot = json!({"stats":{"efs":{"first":{"d":10,"du":5},"second":{"d":10,"du":5}}}});
    let data = storage(&ctx, &snapshot);
    assert_eq!(data["shared"], false);
    assert_eq!(data["root"]["percent"], 45);
    assert_eq!(data["home"]["percent"], 28);
    assert!(data["data"].is_null());
    assert!(!data.to_string().contains("first"));
}

#[test]
fn shared_storage_counts_one_filesystem_without_exposing_device_numbers() {
    let volume = json!({"total":10,"used":5,"free":5,"percent":50});
    for (device, shared) in [(321, true), (456, false)] {
        let data = storage_projection(
            Some((321, volume.clone())),
            Some((device, volume.clone())),
            volume.clone(),
        );
        assert_eq!(data["shared"], shared);
        assert_eq!(data["home"].is_null(), shared);
        assert_eq!(data["root"], volume);
        assert_eq!(data["data"], volume);
        assert!(!data.to_string().contains("321"));
        assert!(!data.to_string().contains("456"));
    }
    let unavailable = storage_projection(None, None, Value::Null);
    assert_eq!(unavailable["shared"], false);
}

#[test]
fn impossible_filesystem_counts_are_unavailable() {
    // Structure C de compteurs numériques, sans pointeur utilisé.
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    v.f_blocks = 100;
    v.f_bfree = 60;
    v.f_bavail = 55;
    assert!(usage_stats(&v).is_none());
    v.f_frsize = 1 << 30;
    assert_eq!(crate::monitoring::linux::inodes(&v), None);
    v.f_files = 41;
    v.f_ffree = 42;
    assert_eq!(crate::monitoring::linux::inodes(&v), None);
    v.f_ffree = 41;
    assert_eq!(crate::monitoring::linux::inodes(&v), Some([41, 0]));
    v.f_ffree = 11;
    assert_eq!(crate::monitoring::linux::inodes(&v), Some([41, 30]));
    v.f_bavail = 70;
    assert!(usage_stats(&v).is_none());
}

#[test]
fn reserved_space_is_not_available() {
    // Structure C de compteurs numériques, sans pointeur utilisé.
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    assert!(usage_stats(&v).is_none());
    v.f_blocks = 100;
    v.f_bfree = 60;
    v.f_bavail = 55;
    v.f_frsize = 1 << 30;
    assert_eq!(
        usage_stats(&v).unwrap(),
        json!({"total":100.0,"used":40.0,"free":55.0,"percent":40.0})
    );
}
#[test]
fn tied_arrays_use_last_sorted_path() {
    for names in [["md0", "md1"], ["md1", "md0"], ["md10", "md2"]] {
        let tmp = tempfile::tempdir().unwrap();
        for name in names {
            let md = tmp.path().join(name).join("md");
            fs::create_dir_all(md.join("dev-sda/block/device")).unwrap();
            for (file, value) in [
                ("raid_disks", "1"),
                ("degraded", "0"),
                ("sync_action", "idle"),
                ("dev-sda/state", "in_sync"),
                ("dev-sda/slot", "0"),
                ("dev-sda/block/device/model", name),
            ] {
                fs::write(md.join(file), value).unwrap();
            }
        }
        let array = scan(tmp.path()).unwrap();
        assert_eq!(
            array.members["sda"]["label"],
            names.into_iter().max().unwrap()
        );
        let mut ctx = Context::mock(1, |_, _| {
            Ok(br#"{"page":1,"perPage":100,"totalPages":1,"totalItems":1,
              "items":[{"id":"md9","name":"/dev/md9","type":"mdraid","state":"FAILED","attributes":[]}]}"#.to_vec())
        });
        ctx.blocks = Some(tmp.path().into());
        ctx.cache_put("beszel_token", json!("example"), 20);
        ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
        assert_eq!(read(&ctx).unwrap()["raid"], "healthy");
    }
}

#[test]
fn fallback_keeps_models_and_slots() {
    let tmp = tempfile::tempdir().unwrap();
    let md = tmp.path().join("md0/md");
    fs::create_dir_all(md.join("dev-sda/block/device")).unwrap();
    for (file, value) in [
        ("raid_disks", "2"),
        ("degraded", "1"),
        ("sync_action", "recover"),
        ("sync_completed", "1 / 4"),
        ("dev-sda/state", "in_sync"),
        ("dev-sda/slot", "0"),
        ("dev-sda/block/device/model", "Disk   Test"),
        ("dev-sda/block/size", "2097152"),
    ] {
        fs::write(md.join(file), value).unwrap();
    }
    let mut ctx = Context::mock(1, |_, _| Err("unavailable"));
    ctx.blocks = Some(tmp.path().into());
    ctx.cache_put(
        "system_sample",
        json!({"query":"test","stats":{"efs":{"RAID6":{"du":1,"d":4}}}}),
        20,
    );
    let d = read(&ctx).unwrap();
    assert_eq!(d["raid"], "degraded");
    assert_eq!(d["operation"]["percent"], 25.);
    assert_eq!(d["disks"][0]["device"], "sda");
    assert_eq!(d["disks"][0]["label"], "Disk Test");
    assert_eq!(d["disks"][0]["size"], 1.);
    assert_eq!(d["disks"][1]["state"], "missing");
    ctx.cache.invalidate("system_sample");
    let local = read(&ctx).unwrap();
    assert_eq!(local["raid"], "degraded");
    assert_eq!(local["disks"], d["disks"]);
    let mut denied = Context::mock(1, |_, _| Err("auth"));
    denied.blocks = ctx.blocks.clone();
    assert_eq!(read(&denied).unwrap(), local);
    let mut broken = Context::mock(1, |_, _| {
        Ok(
            br#"{"page":1,"perPage":100,"totalPages":1,"totalItems":3,
              "items":[null,{"id":"md0","type":"mdraid","name":"/dev/md0","attributes":"!"},{"id":"bad","name":4}]}"#
                .to_vec(),
        )
    });
    broken.blocks = ctx.blocks.clone();
    broken.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
    broken.cache_put("beszel_token", json!("example"), 20);
    assert_eq!(read(&broken).unwrap()["disks"], d["disks"]);
    fs::write(md.join("sync_completed"), "none").unwrap();
    assert!(read(&broken).unwrap()["operation"].is_null());
    assert!(local["storage"]["data"].is_null());
    let other = tmp.path().join("md1/md");
    fs::create_dir_all(other.join("dev-sdb")).unwrap();
    for (name, value) in [
        ("raid_disks", "1"),
        ("degraded", "0"),
        ("sync_action", "idle"),
        ("dev-sdb/state", "in_sync"),
        ("dev-sdb/slot", "0"),
    ] {
        fs::write(other.join(name), value).unwrap();
    }
    assert_eq!(read(&ctx).unwrap()["raid"], "degraded");
}

#[test]
fn aggregate_smart_keeps_seven_linux_members_without_inventing_health() {
    let tmp = tempfile::tempdir().unwrap();
    let md = tmp.path().join("md0/md");
    for (index, name) in (b'a'..=b'g').enumerate() {
        let device = format!("sd{}", name as char);
        let member = md.join(format!("dev-{device}/block/device"));
        fs::create_dir_all(&member).unwrap();
        fs::write(member.join("model"), format!("Model {device}")).unwrap();
        fs::write(md.join(format!("dev-{device}/state")), "in_sync").unwrap();
        fs::write(md.join(format!("dev-{device}/slot")), index.to_string()).unwrap();
    }
    fs::create_dir_all(&md).unwrap();
    for (file, value) in [
        ("raid_disks", "7"),
        ("degraded", "0"),
        ("sync_action", "idle"),
    ] {
        fs::write(md.join(file), value).unwrap();
    }
    let mut ctx = Context::mock(1, |_, _| {
        Ok(br#"{"page":1,"perPage":100,"totalPages":1,"totalItems":1,
          "items":[{"id":"md0","name":"/dev/md0","type":"mdraid","state":"PASSED","attributes":[{"n":"ArrayState","rs":"clean"}]}]}"#.to_vec())
    });
    ctx.blocks = Some(tmp.path().into());
    ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);

    let value = read(&ctx).unwrap();
    assert_eq!(value["raid"], "healthy");
    assert_eq!(value["disks"].as_array().unwrap().len(), 7);
    for (index, disk) in value["disks"].as_array().unwrap().iter().enumerate() {
        let device = format!("sd{}", (b'a' + index as u8) as char);
        assert_eq!(disk["device"], device);
        assert_eq!(disk["label"], format!("Model {device}"));
        assert_eq!(disk["state"], "sync");
        assert!(disk["temp"].is_null());
        assert!(disk["ok"].is_null());
    }
}

#[test]
fn aggregate_failure_survives_smart_error_and_uses_worst_reported_state() {
    for reverse in [false, true] {
        let mut reports = vec![
            json!({"id":"md0","name":"/dev/md0","type":"mdraid","state":"PASSED","attributes":[{"n":"ArrayState","rs":"clean"}]}),
            json!({"id":"md1","name":"/dev/md1","type":"mdraid","state":"FAILED","attributes":[]}),
        ];
        if reverse {
            reports.reverse();
        }
        let encoded = json!({"page":1,"perPage":100,"totalPages":1,"totalItems":2,"items":reports})
            .to_string()
            .into_bytes();
        let ctx = Context::mock(1, move |_, _| Ok(encoded.clone()));
        ctx.cache_put("beszel_token", json!("example"), 20);
        ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
        assert_eq!(read(&ctx).unwrap()["raid"], "degraded");
    }

    let tmp = tempfile::tempdir().unwrap();
    let md = tmp.path().join("md0/md");
    fs::create_dir_all(md.join("dev-sda")).unwrap();
    for (file, value) in [
        ("raid_disks", "1"),
        ("degraded", "0"),
        ("sync_action", "idle"),
        ("dev-sda/state", "in_sync"),
        ("dev-sda/slot", "0"),
    ] {
        fs::write(md.join(file), value).unwrap();
    }
    let mut ctx = Context::mock(1, |_, _| Err("unavailable"));
    ctx.blocks = Some(tmp.path().into());
    ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
    ctx.cache_put("beszel_token", json!("example"), 20);
    let value = read(&ctx).unwrap();
    assert_eq!(value["raid"], "healthy");
    assert_eq!(value["disks"][0]["device"], "sda");
}

#[test]
fn array_states_and_operation_follow_the_selected_linux_array() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, action, completed, degraded) in [
        ("md0", "recover", "100 / 400", "0"),
        ("md1", "idle", "none", "0"),
    ] {
        let md = tmp.path().join(name).join("md");
        fs::create_dir_all(md.join("dev-sda")).unwrap();
        for (file, value) in [
            ("raid_disks", "1"),
            ("degraded", degraded),
            ("sync_action", action),
            ("sync_completed", completed),
            ("dev-sda/state", "in_sync"),
            ("dev-sda/slot", "0"),
        ] {
            fs::write(md.join(file), value).unwrap();
        }
    }
    let mut ctx = Context::mock(1, |_, _| Err("unavailable"));
    ctx.blocks = Some(tmp.path().into());
    ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
    let value = read(&ctx).unwrap();
    assert_eq!(value["raid"], "busy");
    assert_eq!(
        value["operation"],
        json!({"action":"recover","percent":25.})
    );
    assert_eq!(value["disks"][0]["device"], "sda");
    fs::write(tmp.path().join("md0/md/sync_completed"), "none").unwrap();
    assert!(read(&ctx).unwrap()["operation"].is_null());
}

#[test]
fn degraded_array_supplies_missing_member_and_progress() {
    let blocks = tempfile::tempdir().unwrap();
    for (name, count, action) in [("md0", "0", "idle"), ("md1", "1", "recover")] {
        let md = blocks.path().join(name).join("md");
        std::fs::create_dir_all(&md).unwrap();
        for (f, v) in [
            ("raid_disks", count),
            ("degraded", count),
            ("sync_action", action),
            ("sync_completed", "1 / 4"),
        ] {
            std::fs::write(md.join(f), v).unwrap();
        }
    }
    let mut ctx = Context::mock(1, |_, _| Err("offline"));
    ctx.blocks = Some(blocks.path().into());
    let data = read(&ctx).unwrap();
    assert_eq!(data["raid"], "degraded");
    assert_eq!(data["disks"][0]["state"], "missing");
    assert_eq!(data["operation"]["percent"], 25.0);
}

#[test]
fn smart_parent_matches_partition_members_and_leaves_ambiguous_matches_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let md = tmp.path().join("md0/md");
    for name in ["sda1", "nvme0n1p2"] {
        let member = md.join(format!("dev-{name}"));
        let block = member.join("block");
        let parent = if name == "sda1" { "sda" } else { "nvme0n1" };
        let target = tmp.path().join("devices").join(parent).join(name);
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("partition"), "1").unwrap();
        fs::create_dir_all(&member).unwrap();
        std::os::unix::fs::symlink(&target, &block).unwrap();
        assert_eq!(parent_device(name, &member).as_deref(), Some(parent));
    }
    let whole = md.join("dev-sdb");
    fs::create_dir_all(&whole).unwrap();
    assert_eq!(parent_device("sdb", &whole), None);

    let array_root = tempfile::tempdir().unwrap();
    let md = array_root.path().join("md0/md");
    fs::create_dir_all(&md).unwrap();
    let mut ctx = Context::mock(1, |_, _| {
        Ok(br#"{"page":1,"perPage":100,"totalPages":1,"totalItems":1,
          "items":[{"id":"sda","name":"/dev/sda","type":"sat","state":"PASSED"}]}"#
            .to_vec())
    });
    fs::create_dir_all(md.join("dev-sda1")).unwrap();
    fs::create_dir_all(md.join("dev-sda2")).unwrap();
    for (file, value) in [
        ("raid_disks", "2"),
        ("degraded", "0"),
        ("sync_action", "idle"),
        ("dev-sda1/state", "in_sync"),
        ("dev-sda1/slot", "0"),
        ("dev-sda2/state", "in_sync"),
        ("dev-sda2/slot", "1"),
    ] {
        fs::write(md.join(file), value).unwrap();
    }
    ctx.blocks = Some(array_root.path().into());
    assert_eq!(scan(array_root.path()).unwrap().members.len(), 2);
    ctx.cache_put("beszel_token", json!("example"), 20);
    ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
    let disks = read(&ctx).unwrap()["disks"].clone();
    assert_eq!(disks.as_array().unwrap().len(), 3);
    assert_eq!(disks[0]["device"], "sda1");
    assert_eq!(disks[1]["device"], "sda2");
    assert_eq!(disks[2]["device"], "sda");
    assert!(!disks.to_string().contains("smart_parent"));
    fs::rename(md.join("dev-sda2"), md.join("dev-sdb")).unwrap();
    let data = read(&ctx).unwrap();
    assert_eq!(data["disks"][0]["slot"], 1);
    assert_eq!(data["disks"][0]["ok"], true);
}
