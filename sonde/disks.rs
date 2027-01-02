use crate::wire::{Disk, Health, MAX_DISKS};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::FileTypeExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: usize = 64 * 1024;
const READER: &str = "/usr/sbin/smartctl";

pub struct Device {
    pub slot: u8,
    transport: String,
    identity: String,
}

pub fn devices(config: &str, count: usize) -> Option<Vec<Device>> {
    if count == 0 && config.is_empty() {
        return Some(Vec::new());
    }
    if config.len() > 1536 || !(1..=MAX_DISKS).contains(&count) {
        return None;
    }
    let mut list = Vec::<Device>::new();
    for (i, entry) in config.split(',').enumerate() {
        let (transport, identity) = entry.split_once(':')?;
        let (kind, hex) = identity.split_once('-')?;
        let n = match kind {
            "wwn" if transport != "nvme" => 16,
            "serial" => 64,
            _ => return None,
        };
        if i >= count
            || !matches!(transport, "sat" | "ata" | "nvme")
            || hex.len() != n
            || hex.bytes().all(|c| c == b'0')
            || !hex
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || list.iter().any(|d| d.identity == identity)
        {
            return None;
        }
        list.push(Device {
            slot: (i + 1) as u8,
            transport: transport.to_owned(),
            identity: identity.to_owned(),
        });
    }
    (list.len() == count).then_some(list)
}

impl Device {
    pub fn path(&self) -> String {
        format!("/dev/npdisk{}", self.slot)
    }

    pub fn args(&self) -> Vec<String> {
        let mut args = vec![
            "--json".into(),
            "--info".into(),
            "--health".into(),
            "--attributes".into(),
            "--device".into(),
            self.transport.clone(),
        ];
        if self.transport != "nvme" {
            args.push("--nocheck=standby,3,5".into());
        }
        args.push(self.path());
        args
    }

    fn matches(&self, v: &Value) -> Option<bool> {
        let protocol = if self.transport == "nvme" {
            "NVMe"
        } else {
            "ATA"
        };
        if v["device"]["protocol"] != protocol {
            return None;
        }
        let expected = if self.identity.starts_with("wwn-") {
            let w = &v["wwn"];
            let naa = w["naa"].as_u64()?;
            let oui = w["oui"].as_u64()?;
            let id = w["id"].as_u64()?;
            if naa > 15 || oui > 0xffffff || id >= 1u64 << 36 {
                return None;
            }
            format!("wwn-{naa:x}{oui:06x}{id:09x}")
        } else {
            let serial = v["serial_number"].as_str()?.trim();
            if serial.is_empty()
                || serial.len() > 128
                || !serial.bytes().all(|c| c.is_ascii_graphic() || c == b' ')
            {
                return None;
            }
            format!("serial-{:x}", Sha256::digest(serial.as_bytes()))
        };
        Some(self.identity == expected)
    }
}

pub fn status(exit: i32, v: &Value) -> Health {
    if !(0..=255).contains(&exit) || v["smartctl"]["exit_status"].as_i64() != Some(exit.into()) {
        return Health::Unknown;
    }
    let message = |pattern: &str| {
        v["smartctl"]["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .take(16)
            .any(|m| m["string"].as_str().is_some_and(|s| s.contains(pattern)))
    };
    if exit == 3 {
        // smartctl 7.5 donne le nom et le code ATA. Un texte ne corrige jamais
        // un mode structuré incohérent, et le code de sortie seul ne suffit pas.
        let standby = match &v["power_mode"] {
            Value::Object(mode) => matches!(
                (
                    mode.get("ata_value").and_then(Value::as_i64),
                    mode.get("name").and_then(Value::as_str)
                ),
                (Some(-1), Some("SLEEP"))
                    | (Some(0), Some("STANDBY"))
                    | (Some(1), Some("STANDBY_Y"))
            ),
            Value::String(name) => matches!(name.as_str(), "SLEEP" | "STANDBY" | "STANDBY_Y"),
            Value::Null => {
                message("in STANDBY mode")
                    || message("in STANDBY_Y mode")
                    || message("in SLEEP mode")
            }
            _ => false,
        };
        if standby {
            return Health::Standby;
        }
    }
    if exit & 8 != 0 || v["smart_status"]["passed"] == false {
        return Health::Failed;
    }
    if exit == 5 || v["smart_support"]["available"] == false {
        return Health::Unsupported;
    }
    if exit != 0 && (message("Permission denied") || message("Operation not permitted")) {
        return Health::Denied;
    }
    if exit & 2 != 0 && exit != 3 {
        return Health::Unavailable;
    }
    if exit == 0 && v["smart_status"]["passed"] == true {
        return Health::Passed;
    }
    Health::Unknown
}

pub fn decode(device: &Device, block: [u32; 2], exit: i32, data: &[u8]) -> Disk {
    let mut disk = empty(device, Health::Unknown, Some(block));
    if data.len() > LIMIT {
        return disk;
    }
    let Ok(value) = serde_json::from_slice::<Value>(data) else {
        return disk;
    };
    let verdict = status(exit, &value);
    if matches!(verdict, Health::Standby | Health::Unsupported)
        && device.transport == "nvme"
        && matches!(exit, 3 | 5)
    {
        return disk;
    }
    if matches!(verdict, Health::Passed | Health::Failed) {
        // Un nœud réattribué ne vaut ni panne ni guérison du disque déclaré.
        if device.matches(&value) != Some(true) {
            return disk;
        }
        let count = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        disk.power = Some(crate::wire::Power {
            kind: if device.transport == "nvme" {
                crate::wire::Bus::Nvme
            } else {
                crate::wire::Bus::Ata
            },
            hours: count(&value["power_on_time"]["hours"]),
            cycles: count(&value["power_cycle_count"]),
        });
        disk.celsius = value["temperature"]["current"]
            .as_i64()
            .filter(|v| (-40..=125).contains(v))
            .map(|v| v as i16);
        disk.bytes = value["user_capacity"]["bytes"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= i64::MAX as u64);
    }
    disk.state = verdict;
    disk
}

fn empty(device: &Device, state: Health, block: Option<[u32; 2]>) -> Disk {
    Disk {
        slot: device.slot,
        state,
        block,
        celsius: None,
        bytes: None,
        power: None,
    }
}

pub fn reason(error: &io::Error) -> Health {
    match error.kind() {
        io::ErrorKind::NotFound => Health::Missing,
        io::ErrorKind::TimedOut => Health::Timeout,
        io::ErrorKind::PermissionDenied => Health::Denied,
        io::ErrorKind::Unsupported => Health::Unsupported,
        _ => Health::Unknown,
    }
}

fn block(device: &Device) -> Result<[u32; 2], Health> {
    let meta = fs::symlink_metadata(device.path()).map_err(|e| reason(&e))?;
    if !meta.file_type().is_block_device() {
        return Err(Health::Unsupported);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        Ok([libc::major(meta.rdev()), libc::minor(meta.rdev())])
    }
    #[cfg(not(target_os = "linux"))]
    Err(Health::Unsupported)
}

// Un processus à la fois, sans shell, secret hérité, écriture ou auto-test.
// Drainer le pipe en parallèle pour que sa capacité ne fasse pas office de délai.
fn read(device: &Device) -> io::Result<(i32, Vec<u8>)> {
    let mut child = Command::new(READER)
        .args(device.args())
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let pipe = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("pipe"))?;
    let reader = std::thread::Builder::new().spawn(move || {
        let mut data = Vec::new();
        pipe.take(LIMIT as u64 + 1).read_to_end(&mut data)?;
        Ok::<_, io::Error>(data)
    });
    let started = Instant::now();
    loop {
        if reader.is_err() || started.elapsed() >= Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if reader.is_err() {
                io::Error::other("reader")
            } else {
                io::ErrorKind::TimedOut.into()
            });
        }
        match child.try_wait() {
            Ok(Some(exit)) => {
                return Ok((
                    exit.code().ok_or_else(|| io::Error::other("exit"))?,
                    reader?.join().map_err(|_| io::Error::other("reader"))??,
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }
    }
}

// Les nœuds SMART déclarés désignent le disque entier. Ne déduire aucune
// génération de parent pour une partition ou un chemin non reconnu.
pub fn generation(root: &std::path::Path, id: [u32; 2]) -> Option<u64> {
    let [major, minor] = id;
    let path = root.join("sys/dev/block").join(format!("{major}:{minor}"));
    if path.join("partition").is_file() || crate::storage::dev(&path) != Some(id) {
        return None;
    }
    crate::storage::sequence(&path)
}

pub fn collect(device: &Device) -> (Disk, Option<u64>) {
    let id = match block(device) {
        Ok(v) => v,
        Err(reason) => return (empty(device, reason, None), None),
    };
    let root = std::path::Path::new("/");
    let Some(seq) = generation(root, id) else {
        return (empty(device, Health::Unknown, None), None);
    };
    let (exit, data) = match read(device) {
        Ok(v) => v,
        Err(e) => {
            return (
                empty(
                    device,
                    match reason(&e) {
                        Health::Missing => Health::Unsupported,
                        other => other,
                    },
                    Some(id),
                ),
                None,
            );
        }
    };
    if block(device) != Ok(id) || generation(root, id) != Some(seq) {
        return (empty(device, Health::Unknown, None), None);
    }
    (decode(device, id, exit, &data), Some(seq))
}
