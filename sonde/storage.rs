//! Lecture bornée des seuls compteurs bloc associés aux témoins et à la grappe déclarée.
use super::physical::text;
use crate::smart_wire::{
    Host,
    storage::{
        Array, Block, Io, MAX_MEMBERS, Member, Raid, Storage, block_id, device, label, round,
        safe_model,
    },
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

pub(crate) fn parent_device(name: &str, path: &Path) -> Option<String> {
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
// Le modèle suit le lien du membre md. Ne jamais associer une partition
// à un autre disque en déduisant simplement son nom de son numéro.
fn member_model(entry: &Path, name: &str, parent: Option<&str>) -> Option<String> {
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
pub(crate) fn scan_array(md: &Path) -> Option<Array> {
    let read = |p: &Path| text(p, 256).map(|s| s.trim().to_owned());
    let count = read(&md.join("raid_disks"))?.parse::<u16>().ok()?;
    if count == 0 || usize::from(count) > MAX_MEMBERS {
        return None;
    }
    let mut empty: BTreeSet<_> = (1..=count).collect();
    let mut array = Array::default();
    for (i, entry) in fs::read_dir(md).ok()?.enumerate() {
        if i >= 512 {
            return None;
        }
        let e = entry.ok()?;
        let Some(name) = e
            .file_name()
            .to_str()?
            .strip_prefix("dev-")
            .map(str::to_string)
        else {
            continue;
        };
        if array.members.len() >= MAX_MEMBERS {
            return None;
        }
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
    if empty.len() + array.members.len() > MAX_MEMBERS {
        return None;
    }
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
pub(crate) fn single(root: &Path) -> Option<Array> {
    let mut found = None;
    for (i, entry) in fs::read_dir(root).ok()?.enumerate() {
        if i >= 1024 {
            return None;
        }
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
        let state = text(&md.join("array_state"), 64);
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
        if let Some(level) = text(&md.join("level"), 32)
            && matches!(
                level.trim(),
                "raid0" | "raid1" | "raid4" | "raid5" | "raid6" | "raid10" | "linear"
            )
        {
            selected.details["level"] = json!(level.trim());
        }
        if let Some(bytes) = text(&path.join("size"), 64)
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
fn stats(raw: &str) -> Option<[u64; 8]> {
    let mut counters = [0; 8];
    let fields = raw.split_ascii_whitespace().take(11).collect::<Vec<_>>();
    for (out, key) in counters.iter_mut().zip([0, 2, 3, 4, 6, 7, 9, 10]) {
        *out = fields.get(key)?.parse().ok()?;
    }
    Some(counters)
}

pub(crate) fn dev(path: &Path) -> Option<Block> {
    let s = text(&path.join("dev"), 64)?;
    let (a, b) = s.trim().split_once(':')?;
    let id = [a.parse().ok()?, b.parse().ok()?];
    block_id(id).then_some(id)
}
pub(crate) fn sequence(path: &Path) -> Option<u64> {
    let disk = if path.join("partition").is_file() {
        path.join("..")
    } else {
        path.to_owned()
    };
    text(&disk.join("diskseq"), 64)?
        .trim()
        .parse()
        .ok()
        .filter(|n| *n > 0)
}
pub(crate) fn io(path: &Path, expected: Option<Block>) -> Option<Io> {
    let block = dev(path)?;
    if expected.is_some_and(|id| id != block) {
        return None;
    }
    let generation = sequence(path)?;
    let counters = stats(&text(&path.join("stat"), 1024)?)?;
    let io = Io {
        block,
        sequence: generation,
        counters,
    };
    (io.valid() && dev(path) == Some(block) && sequence(path) == Some(generation)).then_some(io)
}

// La position ne prouve pas l’identité physique. Pour une partition, vérifier
// aussi la cible du lien du membre et son lien au périphérique parent.
fn member_disk(root: &Path, array: &Path, name: &str, v: &Value) -> Option<Block> {
    let parent = v["smart_parent"].as_str();
    let disk = parent.unwrap_or(name);
    if !device(disk) || v["device"].as_str() != Some(name) {
        return None;
    }
    let target =
        fs::canonicalize(array.join("md").join(format!("dev-{name}")).join("block")).ok()?;
    if target.file_name()? != name {
        return None;
    }
    let path = if parent.is_some() {
        if !target.join("partition").is_file() {
            return None;
        }
        target.parent()?
    } else {
        target.as_path()
    };
    if path.file_name()? != disk || fs::canonicalize(root.join(disk)).ok()? != path {
        return None;
    }
    dev(path)
}

fn array(root: &Path) -> Option<(Raid, Option<Io>)> {
    let array = single(root)?;
    let path = root.join(array.name?);
    let block = dev(&path);
    let state = array.state.unwrap_or("unknown");
    let io = block
        .filter(|_| state != "offline")
        .and_then(|b| io(&path, Some(b)));
    let members = array
        .members
        .into_iter()
        .map(|(name, v)| {
            Some(Member {
                slot: v["slot"].as_u64().map(u16::try_from).transpose().ok()?,
                state: v["state"].as_str()?.to_owned(),
                block: member_disk(root, &path, &name, &v),
                size: v["size"].as_f64(),
                label: v["label"]
                    .as_str()
                    .filter(|s| safe_model(s))
                    .map(str::to_owned),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let raid = Raid {
        block,
        state: state.to_owned(),
        members,
        details: serde_json::from_value(array.details).ok()?,
        progress: array.operation["percent"].as_f64(),
    };
    raid.valid().then_some((raid, io))
}

pub(crate) fn collect(root: &Path, blocks: Option<&Path>, host: Option<&Host>, at: i64) -> Storage {
    let (array, raid_io) = blocks.and_then(array).unzip();
    let slots = host
        .filter(|h| h.current(at))
        .and_then(|h| h.volumes.as_ref());
    let volumes = std::array::from_fn(|i| {
        let slots = slots?;
        let v = slots[i].ok().filter(|v| v.valid())?;
        if slots
            .iter()
            .take(i)
            .any(|o| o.is_ok_and(|s| s.valid() && s.block == v.block))
            || array.as_ref().is_some_and(|a| a.block == Some(v.block))
        {
            return None;
        }
        let [major, minor] = v.block;
        io(
            &root.join("sys/dev/block").join(format!("{major}:{minor}")),
            Some(v.block),
        )
    });
    Storage {
        at,
        array,
        raid_io: raid_io.flatten(),
        volumes,
    }
}
