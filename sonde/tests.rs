use super::disks::{decode, devices, status};
use super::*;
use serde_json::json;
use wire::{Health, MAX_FRAME};

#[test]
fn pairing_publishes_once_and_health_only_reads() {
    use std::{
        ffi::OsStr,
        fs,
        os::unix::fs::{DirBuilderExt, MetadataExt},
    };
    let root = env::temp_dir().join(format!("np-key-{}-{}", std::process::id(), now()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let path = root.join("key");
    let m = root.metadata().unwrap();
    let open = || probe_key::Volume::open(&root, (m.uid(), m.gid()), false);
    let load = |create| pairing::load(None, None, true, create, open);
    assert!(pairing::load(None, None, false, true, open).is_none());
    let explicit = "1bf4".repeat(16);
    let token = Some(OsStr::new(&explicit));
    assert!(pairing::load(token, None, true, true, open).is_some());
    assert!(pairing::load(token, Some(OsStr::new("/invalid")), true, true, open).is_none());
    for bad in ["", "bad"] {
        assert!(pairing::load(Some(OsStr::new(bad)), None, true, true, open).is_none());
        assert!(pairing::load(None, Some(OsStr::new(bad)), true, true, open).is_none());
    }
    assert!(load(false).is_none() && !path.exists());
    let barrier = std::sync::Barrier::new(6);
    let keys = thread::scope(|scope| {
        let workers = (0..6)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    load(true).expect("démarrage concurrent")
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    let proof = keys[0]
        .proof(Feed::Host, &[3; 32], None)
        .finalize()
        .into_bytes();
    for key in keys {
        assert!(
            key.proof(Feed::Host, &[3; 32], None)
                .verify_slice(&proof)
                .is_ok()
        );
    }
    let metadata = path.metadata().unwrap();
    assert_eq!(metadata.len(), 64);
    assert_eq!(metadata.mode() & 0o7777, 0o600);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert!(probe_key::Volume::open(&root, (m.uid(), m.gid()), true).is_none());
    let selected =
        pairing::load(token, Some(OsStr::new(probe_key::KEY)), true, true, open).unwrap();
    assert!(
        selected
            .proof(Feed::Host, &[3; 32], None)
            .verify_slice(&proof)
            .is_ok()
    );
    assert!(load(false).is_some() && load(true).is_some());
    assert_eq!(path.metadata().unwrap().ino(), metadata.ino());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn pairing_never_replaces_invalid_or_exposed_files() {
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink},
    };
    let root = env::temp_dir().join(format!("np-invalid-key-{}-{}", std::process::id(), now()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let path = root.join("key");
    let m = root.metadata().unwrap();
    let owner = (m.uid(), m.gid());
    let open = || probe_key::Volume::open(&root, owner, false);
    let load = || pairing::load(None, None, true, true, open);
    assert!(probe_key::Volume::open(&root, (owner.0 ^ 1, owner.1), false).is_none());
    assert!(probe_key::Volume::open(&root, (owner.0, owner.1 ^ 1), false).is_none());
    fs::set_permissions(&root, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(load().is_none() && !path.exists());
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let alias = root.join("alias");
    symlink(&root, &alias).unwrap();
    assert!(probe_key::Volume::open(&alias, owner, false).is_none());
    fs::remove_file(&alias).unwrap();
    let token = "1bf4".repeat(16);
    for bad in [
        String::new(),
        "0".repeat(64),
        "X".repeat(64),
        token.repeat(1024),
    ] {
        fs::write(&path, &bad).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let inode = path.metadata().unwrap().ino();
        assert!(load().is_none() && path.metadata().unwrap().ino() == inode);
    }
    fs::write(&path, token).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(load().is_none());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&path, &alias).unwrap();
    assert!(load().is_none());
    fs::remove_file(&path).unwrap();
    symlink(&alias, &path).unwrap();
    assert!(load().is_none() && path.is_symlink());
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(load().is_none() && path.is_dir());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn pairing_pins_the_directory_before_reading_the_key() {
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    };
    let root = env::temp_dir().join(format!("np-swap-key-{}-{}", std::process::id(), now()));
    let private = |p: &std::path::Path| fs::DirBuilder::new().mode(0o700).create(p).unwrap();
    private(&root);
    let path = root.join("volume");
    private(&path);
    let m = path.metadata().unwrap();
    let volume = probe_key::Volume::open(&path, (m.uid(), m.gid()), false).unwrap();
    fs::rename(&path, root.join("previous")).unwrap();
    private(&path);
    fs::write(path.join("key"), "1bf4".repeat(16)).unwrap();
    fs::set_permissions(path.join("key"), fs::Permissions::from_mode(0o600)).unwrap();
    let refused = volume.read().is_none();
    fs::remove_dir_all(&root).unwrap();
    assert!(refused);
}

#[test]
fn pairing_health_requires_a_current_authenticated_local_snapshot() {
    let key = Key::parse(&"1bf4".repeat(16)).unwrap();
    let nonce = [2; 32];
    let mut challenge = [0; 64];
    challenge[..32].copy_from_slice(&nonce);
    challenge[32..].copy_from_slice(&key.proof(Feed::Host, &nonce, None).finalize().into_bytes());
    let body = br#"{"version":2,"checked":101,"disks":[],"system":{"at":101,"cores":[],"swap":[null,null]}}"#;
    let mut reply = answer(&key, Feed::Host, &challenge, body).unwrap();
    let check = |bytes: &[u8], time| pairing::check(bytes, &key, &nonce, 0, || time).is_some();
    assert!(check(&reply, 101) && check(&reply, 115));
    assert!(!check(&reply, 116) && !check(&reply, 100));
    assert!(!check(&reply[..34], 101));
    assert!(!check(&[255; 34], 101));
    assert!(pairing::check(&reply[..], &key, &nonce, 1, || 101).is_none());
    assert!(pairing::check(&reply[..], &key, &[4; 32], 0, || 101).is_none());
    reply[3] ^= 1;
    assert!(!check(&reply, 101));
}

#[test]
fn acquisition_flags_reject_unknown_values_instead_of_disabling_a_source() {
    use std::{env::VarError, ffi::OsString, os::unix::ffi::OsStringExt};
    assert_eq!(acquisition_flag(Err(VarError::NotPresent)), Some(false));
    assert_eq!(acquisition_flag(Ok("0".into())), Some(false));
    assert_eq!(acquisition_flag(Ok("1".into())), Some(true));
    for typo in ["", "2", "true", "1 ", " 0", "00"] {
        assert_eq!(acquisition_flag(Ok(typo.into())), None);
    }
    assert_eq!(
        acquisition_flag(Err(VarError::NotUnicode(OsString::from_vec(vec![255])))),
        None
    );
}

fn answer(key: &Key, feed: Feed, challenge: &[u8; 64], body: &[u8]) -> Option<Vec<u8>> {
    packet(key, &authenticate(key, feed, challenge)?, body)
}

#[test]
fn logging_distinguishes_absent_keys_from_failed_provisioning() {
    use crate::diagnostic::Stop;
    assert!(matches!(required_key(None, false), Err(Stop::KeyMissing)));
    assert!(matches!(required_key(None, true), Err(Stop::KeyInvalid)));
    assert!(required_key(Key::parse(&"01a9".repeat(16)), true).is_ok());
}

#[test]
fn logging_only_authenticated_frames_correlate_by_a_fixed_prefix() {
    let secret = "01a9".repeat(16);
    let key = Key::parse(&secret).unwrap();
    let mut nonce = [0xf1; 32];
    nonce[..8].copy_from_slice(&[0, 1, 2, 3, 4, 5, 6, 0xab]);
    let mut challenge = [0; 64];
    challenge[..32].copy_from_slice(&nonce);
    let elapsed = Duration::from_millis(42);
    let mut log = diagnostic::Journal::default();
    assert!(authenticate(&key, Feed::Host, &challenge).is_none());
    for _ in 0..100 {
        log.rejected(elapsed);
    }
    assert_eq!(log.lines.len(), 1);
    let refusal: serde_json::Value = serde_json::from_str(&log.lines[0]).unwrap();
    assert_eq!(refusal["code"], "sonde.request.rejected");
    assert!(refusal.get("frame_id").is_none());
    for (feed, source) in [
        (Feed::Host, "host_v2"),
        (Feed::HostV1, "host_v1"),
        (Feed::Containers, "docker"),
    ] {
        challenge[32..].copy_from_slice(&key.proof(feed, &nonce, None).finalize().into_bytes());
        let wanted = if feed == Feed::Containers {
            feed
        } else {
            Feed::Host
        };
        let auth = authenticate(&key, wanted, &challenge).unwrap();
        let before = log.lines.len();
        let mut correlation = None;
        for (sent, code) in [
            (None, "unavailable"),
            (Some(false), "write"),
            (Some(true), "restored"),
        ] {
            log.response(&auth, sent, elapsed);
            let line = log.lines.last().unwrap();
            assert!(line.len() <= 1024 && line.lines().count() == 1);
            assert!(!line.contains(&secret) && !line.contains("f1f1f1"));
            let event: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(event["frame_id"], "00010203040506ab");
            assert_eq!(event["source"], source);
            assert_eq!(event["service"], "sonde");
            assert_eq!(event["code"], format!("sonde.frame.{code}"));
            assert_eq!(event["duration_ms"], 42);
            assert_eq!(
                event["correlation"].as_u64().unwrap(),
                *correlation.get_or_insert(event["correlation"].as_u64().unwrap())
            );
        }
        assert_eq!(log.lines.len(), before + 3);
    }
}

#[test]
fn logging_separates_incidents_and_omits_raw_sensor_data() {
    let mut sample:Snapshot=serde_json::from_value(json!({
        "version":2, "checked":2000,
        "disks":[{"slot":1,"state":"denied"},{"slot":2,"block":[8,0],"state":"failed","bytes":123456789}],
        "system":{"at":2000,"cores":[],"swap":[null,null]},
        "host":{"at":2000,"uptime":{"Err":"unknown"},"network":{"Err":"unsupported"},
            "tcp":{"Err":"denied"},"sensors":{"Err":"missing"},
            "volumes":[{"Err":"denied"},{"Err":"missing"},{"Err":"missing"}]},
        "storage":{"at":2000,"volumes":[null,null,null]}
    })).unwrap();
    assert!(sample.valid(2, 2000));
    let mut log = diagnostic::Journal::default();
    log.snapshot(&sample, true, true, true, Duration::ZERO);
    let codes = log
        .lines
        .iter()
        .map(|line| {
            assert!(
                !line.contains("123456789") && !line.contains("slot") && !line.contains("block")
            );
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            assert!(v.get("frame_id").is_none() && v["hint"].is_string());
            v["code"].as_str().unwrap().to_string()
        })
        .collect::<Vec<_>>();
    for code in [
        "cpu.epoch",
        "ram.unavailable",
        "smart.failed",
        "raid.unavailable",
        "host.unknown",
        "temperature.missing",
        "network.unsupported",
        "tcp.denied",
        "volumes.denied",
    ] {
        assert!(codes.contains(&format!("sonde.{code}")), "{code}");
    }
    let count = log.lines.len();
    log.snapshot(&sample, true, true, true, Duration::ZERO);
    assert_eq!(log.lines.len(), count);
    sample.host.as_mut().unwrap().tcp = None;
    sample.disks.clear();
    let mut initial = diagnostic::Journal::default();
    initial.snapshot(&sample, false, false, true, Duration::ZERO);
    assert!(initial.lines.iter().all(|l| !l.contains("sonde.tcp.")
        && !l.contains("sonde.raid.")
        && !l.contains("sonde.smart.")));
    log.snapshot(&sample, true, false, true, Duration::ZERO);
    assert!(log.lines.last().unwrap().contains("sonde.tcp.missing"));
    sample.host.as_mut().unwrap().volumes = Some([Err(wire::Issue::Missing); 3]);
    log.snapshot(&sample, true, false, true, Duration::ZERO);
    assert!(log.lines.last().unwrap().contains("sonde.volumes.missing"));
}

#[test]
fn volume_markers_follow_the_same_root_as_the_mount_table() {
    use std::{fs, os::unix::fs::symlink};
    let root = env::temp_dir().join(format!("np-volumes-{}-{}", std::process::id(), now()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("proc/self")).unwrap();
    fs::create_dir_all(root.join("run/volumes")).unwrap();
    fs::write(
        root.join("proc/self/mountinfo"),
        "1 0 0:18 / /proc rw - proc proc rw\n\
         2 1 8:1 /temoin /run/volumes/root ro,nodev - ext4 exemple rw\n\
         3 1 8:2 /temoin /run/volumes/home ro,nodev - ext4 exemple rw\n\
         4 1 8:3 /temoin /run/volumes/data rw,nodev - ext4 exemple rw\n",
    )
    .unwrap();
    fs::write(root.join("run/volumes/root"), b"non vide").unwrap();
    symlink("root", root.join("run/volumes/home")).unwrap();
    fs::write(root.join("run/volumes/data"), b"").unwrap();
    let result = json!(host::collect(&root, 1800));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        result["volumes"],
        json!([{"Err":"unsupported"},{"Err":"unsupported"},{"Err":"missing"}])
    );
}

#[test]
fn sleep_is_not_a_fault_and_open_errors_are_not_sleep() {
    assert_eq!(
        status(
            3,
            &json!({"smartctl":{"exit_status":3},"power_mode":"STANDBY"})
        ),
        Health::Standby
    );
    assert_eq!(
        status(3, &json!({"smartctl":{"exit_status":3}})),
        Health::Unknown
    );
    assert_eq!(
        status(
            2,
            &json!({"smartctl":{"exit_status":2,"messages":[{"string":"open failed: Permission denied"}]}})
        ),
        Health::Denied
    );
    assert_eq!(
        status(5, &json!({"smartctl":{"exit_status":5}})),
        Health::Unsupported
    );
    assert_eq!(
        status(2, &json!({"smartctl":{"exit_status":2}})),
        Health::Unavailable
    );
    assert_eq!(
        disks::reason(&std::io::ErrorKind::TimedOut.into()),
        Health::Timeout
    );
    for code in [1, 4, 16, 32, 64, 128] {
        assert_eq!(
            status(
                code,
                &json!({"smartctl":{"exit_status":code},"smart_status":{"passed":true}})
            ),
            Health::Unknown
        );
    }
    assert_eq!(status(3, &json!({})), Health::Unknown);
}

#[test]
fn sleep_error_needs_a_confirmed_standby_state() {
    // Depuis smartctl 7.5, SLEEP/-1 peut désigner une commande refusée.
    let mut v = json!({"smartctl":{"exit_status":3}});
    for mode in [
        json!({"ata_value":-1,"name":"SLEEP"}),
        json!("SLEEP"),
        serde_json::Value::Null,
    ] {
        v["power_mode"] = mode;
        v["smartctl"]["messages"] = json!([{"string":"Device is in SLEEP mode, exit(3)"}]);
        assert_eq!(status(3, &v), Health::Unknown);
        v["smartctl"]["messages"] = json!([{"string":"Operation not permitted"}]);
        assert_eq!(status(3, &v), Health::Denied);
    }
    v["power_mode"] = json!({"ata_value":0,"name":"STANDBY"});
    assert_eq!(status(3, &v), Health::Denied);
    v["smart_status"] = json!({"passed":false});
    assert_eq!(status(3, &v), Health::Failed);
    assert_eq!(status(11, &v), Health::Unknown);
    v["smartctl"]["exit_status"] = json!(11);
    assert_eq!(status(11, &v), Health::Failed);
    let no_identity = &devices("sat:wwn-5000001000000002", 1).unwrap()[0];
    assert_eq!(
        decode(no_identity, [8, 0], 11, &serde_json::to_vec(&v).unwrap()).state,
        Health::Unknown
    );
}

#[test]
fn ata_power_object_proves_standby_without_publishing_a_measurement() {
    let d = &devices("sat:wwn-5000001000000002", 1).unwrap()[0];
    let read = |v: &serde_json::Value| decode(d, [8, 0], 3, &serde_json::to_vec(v).unwrap());
    for (ata, name) in [(0, "STANDBY"), (1, "STANDBY_Y")] {
        let v = json!({
            "smartctl":{"exit_status":3},
            "power_mode":{"ata_value":ata,"name":name},
            "temperature":{"current":36},"user_capacity":{"bytes":4096}
        });
        let result = read(&v);
        assert_eq!(result.state, Health::Standby, "{name}");
        assert!(result.celsius.is_none() && result.bytes.is_none() && result.power.is_none());
        assert_eq!(status(2, &v), Health::Unknown);
    }
    let mut v = json!({
        "smartctl":{"exit_status":3,"messages":[{"string":"Device is in STANDBY mode, exit(3)"}]},
        "power_mode":{"ata_value":128,"name":"STANDBY"}
    });
    assert_eq!(read(&v).state, Health::Unknown);
    v["power_mode"] = json!({"ata_value":128,"name":"IDLE"});
    assert_eq!(read(&v).state, Health::Unknown);
    v["power_mode"] = serde_json::Value::Null;
    assert_eq!(read(&v).state, Health::Standby);
}

#[test]
fn status_needs_a_verdict_and_consistent_process_exit() {
    for (exit, passed, expected) in [
        (0, true, Health::Passed),
        (0, false, Health::Failed),
        (8, false, Health::Failed),
        (8, true, Health::Failed),
        (12, false, Health::Failed),
        (4, true, Health::Unknown),
    ] {
        let body = json!({"smartctl":{"exit_status":exit},"smart_status":{"passed":passed}});
        assert_eq!(status(exit, &body), expected);
        assert_eq!(status(exit + 1, &body), Health::Unknown);
    }
    assert_eq!(
        status(0, &json!({"smartctl":{"exit_status":0}})),
        Health::Unknown
    );
}

fn demo() -> serde_json::Value {
    json!({"device":{"name":"/dev/private","protocol":"ATA"},
        "serial_number":"never-publish","model_name":"never-publish",
        "wwn":{"naa":5,"oui":1,"id":2},"smartctl":{"exit_status":0},
        "smart_status":{"passed":true},"temperature":{"current":0},
        "user_capacity":{"bytes":8000000000u64}})
}

#[test]
fn explicit_devices_fixed_arguments_and_transport() {
    let name = "sat:wwn-5000001000000002";
    for invalid in [
        "",
        "sat:wwn-0000000000000000",
        "/dev/sda",
        "sat:wwn-123",
        "auto:wwn-5000001000000002",
        "nvme:wwn-5000001000000002",
        "sat --test=long:wwn-5000001000000002",
    ] {
        assert!(devices(invalid, 1).is_none());
    }
    assert!(devices(name, 2).is_none());
    assert!(devices(&format!("{name},{name}"), 2).is_none());
    assert!(devices(name, 0).is_none());
    assert!(devices(name, 17).is_none());
    let d = &devices(name, 1).unwrap()[0];
    assert_eq!(
        d.args(),
        [
            "--json",
            "--info",
            "--health",
            "--attributes",
            "--device",
            "sat",
            "--nocheck=standby,3,5",
            "/dev/npdisk1"
        ]
    );
    assert_eq!(
        disks::reason(&std::io::ErrorKind::NotFound.into()),
        Health::Missing
    );
    assert_eq!(
        disks::reason(&std::io::ErrorKind::PermissionDenied.into()),
        Health::Denied
    );
}

#[test]
fn identity_range_and_minimisation() {
    let d = &devices("sat:wwn-5000001000000002", 1).unwrap()[0];
    let read = |v: &serde_json::Value| decode(d, [8, 0], 0, &serde_json::to_vec(v).unwrap());
    let mut v = demo();
    v["power_on_time"] = json!({"hours":437,"minutes":14});
    v["power_cycle_count"] = json!(0);
    let result = read(&v);
    assert_eq!(result.state, Health::Passed);
    assert_eq!(
        json!(result)["power"],
        json!({"kind":"ata","hours":437,"cycles":0})
    );
    v["power_on_time"]["hours"] = json!(u64::MAX);
    v["power_cycle_count"] = json!(-1);
    let invalid = json!(read(&v));
    assert!(invalid["power"]["hours"].is_null() && invalid["power"]["cycles"].is_null());
    assert_eq!(result.celsius, Some(0));
    let payload = serde_json::to_string(&result).unwrap();
    for field in [
        "/dev",
        "wwn",
        "serial",
        "model",
        "never-publish",
        "protocol",
    ] {
        assert!(!payload.contains(field));
    }
    v["temperature"]["current"] = json!(999);
    v["user_capacity"]["bytes"] = json!(0);
    assert!(read(&v).celsius.is_none() && read(&v).bytes.is_none());
    v["wwn"]["id"] = json!(3);
    v["smart_status"]["passed"] = json!(false);
    assert_eq!(read(&v).state, Health::Unknown);
    assert!(read(&v).bytes.is_none());
    assert!(json!(read(&v))["power"].is_null());
    assert_eq!(decode(d, [8, 1], 0, b"{").state, Health::Unknown);
    assert_eq!(decode(d, [8, 1], 0, &vec![0; 65537]).state, Health::Unknown);
}

#[test]
fn nvme_matches_a_private_serial_digest_and_cannot_be_in_ata_standby() {
    use sha2::{Digest, Sha256};
    let id = format!("nvme:serial-{:x}", Sha256::digest(b"never-publish"));
    let d = &devices(&id, 1).unwrap()[0];
    assert!(!d.args().iter().any(|arg| arg.contains("standby")));
    let asleep =
        json!({"smartctl":{"exit_status":3},"power_mode":{"ata_value":1,"name":"STANDBY_Y"}});
    assert_eq!(
        decode(d, [259, 0], 3, &serde_json::to_vec(&asleep).unwrap()).state,
        Health::Unknown
    );
    let mut v = demo();
    let read = |v: &serde_json::Value| decode(d, [259, 0], 0, &serde_json::to_vec(v).unwrap());
    assert_eq!(read(&v).state, Health::Unknown);
    v["device"]["protocol"] = json!("NVMe");
    assert_eq!(read(&v).state, Health::Passed);
    v["serial_number"] = json!("replacement");
    assert_eq!(read(&v).state, Health::Unknown);
}

#[test]
fn published_portal_gets_only_the_v1_contract() {
    // Domaines et JSON du Portail 0.5.0, indépendants du choix de version actuel.
    let secret = "1bf4".repeat(16);
    let key = Key::parse(&secret).unwrap();
    let nonce = [9; 32];
    let legacy = |domain: &[u8], data: &[u8]| {
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(domain);
        mac.update(&nonce);
        mac.update(data);
        mac
    };
    let mut challenge = [0; 64];
    challenge[..32].copy_from_slice(&nonce);
    challenge[32..].copy_from_slice(
        &legacy(b"next-smart/v1/request", &[])
            .finalize()
            .into_bytes(),
    );
    let old = json!({
        "version":1,"checked":101,
        "disks":[{"slot":1,"block":[8,0],"state":"failed","celsius":29,"bytes":4096}],
        "host":{"at":102,"uptime":{"Ok":98},"sensors":{"Err":"missing"},
            "network":{"Ok":{"index":2,"link":{"Ok":"up"},"rx":11,"tx":12}},
            "volumes":[{"Ok":{"block":[8,0],"total":4096,"used":100,"free":3900}},
                       {"Err":"missing"},{"Err":"denied"}]}
    });
    let mut current = old.clone();
    current["version"] = json!(2);
    current["system"] = json!({"at":103,"cores":[],"swap":[null,null]});
    current["storage"] = json!({"at":102,"volumes":[null,null,null]});
    current["disks"][0]["power"] = json!({"kind":"ata","hours":7,"cycles":1});
    current["host"]["tcp"] = json!({"Err":"denied"});
    current["host"]["network"]["Ok"]["faults"] = json!([1, 2, 3, 4]);
    current["host"]["volumes"][0]["Ok"]["inodes"] = json!([20, 1]);
    let bytes = serde_json::to_vec(&current).unwrap();
    assert!(
        serde_json::from_slice::<Snapshot>(&bytes)
            .unwrap()
            .valid(1, 103)
    );
    let out = answer(&key, Feed::Host, &challenge, &bytes).unwrap();
    let payload = &out[34..];
    assert_eq!(
        u16::from_be_bytes(out[..2].try_into().unwrap()) as usize,
        payload.len()
    );
    assert!(payload.len() <= 8192);
    legacy(b"next-smart/v1/response", payload)
        .verify_slice(&out[2..34])
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(payload).unwrap(),
        old
    );
    assert!(answer(&key, Feed::Containers, &challenge, &bytes).is_none());
    assert!(
        key.proof(Feed::Host, &nonce, Some(payload))
            .verify_slice(&out[2..34])
            .is_err()
    );
    challenge[32..].copy_from_slice(&key.proof(Feed::Host, &nonce, None).finalize().into_bytes());
    assert_eq!(
        &answer(&key, Feed::Host, &challenge, &bytes).unwrap()[34..],
        bytes
    );
}

#[test]
fn bounded_authenticated_snapshot_is_bound_to_one_challenge() {
    let key = Key::parse(&"01a9".repeat(16)).unwrap();
    assert!(Key::parse(&"a".repeat(64)).is_none());
    let mut req = [0; 64];
    let nonce = [2; 32];
    req[..32].copy_from_slice(&nonce);
    req[32..].copy_from_slice(&key.proof(Feed::Host, &nonce, None).finalize().into_bytes());
    let bytes = answer(&key, Feed::Host, &req, b"{}").unwrap();
    assert_eq!(u16::from_be_bytes(bytes[..2].try_into().unwrap()), 2);
    assert!(
        key.proof(Feed::Host, &nonce, Some(b"{}"))
            .verify_slice(&bytes[2..34])
            .is_ok()
    );
    assert!(
        key.proof(Feed::Host, &[1; 32], Some(b"{}"))
            .verify_slice(&bytes[2..34])
            .is_err()
    );
    assert!(
        key.proof(Feed::Host, &nonce, Some(b"[]"))
            .verify_slice(&bytes[2..34])
            .is_err()
    );
    assert!(answer(&key, Feed::Host, &req, &[]).is_none());
    assert!(answer(&key, Feed::Host, &req, &vec![1; MAX_FRAME + 1]).is_none());
    req[63] ^= 1;
    assert!(answer(&key, Feed::Host, &req, b"{}").is_none());
}

#[test]
fn containers_use_an_independent_authenticated_envelope() {
    let key = Key::parse(&"2fa1".repeat(16)).unwrap();
    let nonce = [12; 32];
    let mut challenge = [0; 64];
    challenge[..32].copy_from_slice(&nonce);
    challenge[32..].copy_from_slice(
        &key.proof(Feed::Containers, &nonce, None)
            .finalize()
            .into_bytes(),
    );
    assert!(answer(&key, Feed::Host, &challenge, b"{}").is_none());
    let body = vec![b'a'; wire::containers::MAX_FRAME];
    let out = answer(&key, Feed::Containers, &challenge, &body).unwrap();
    assert_eq!(&out[..4], &(body.len() as u32).to_be_bytes());
    assert_eq!(&out[36..], body);
    assert!(
        key.proof(Feed::Containers, &nonce, Some(&body))
            .verify_slice(&out[4..36])
            .is_ok()
    );
    assert!(
        key.proof(Feed::Containers, &nonce, Some(&body[1..]))
            .verify_slice(&out[4..36])
            .is_err()
    );
    assert!(
        key.proof(Feed::Host, &nonce, Some(&body))
            .verify_slice(&out[4..36])
            .is_err()
    );
    assert!(answer(&key, Feed::Containers, &challenge, &vec![0; body.len() + 1]).is_none());
    assert!(answer(&key, Feed::Containers, &challenge, &[]).is_none());
}

#[test]
fn containers_link_to_a_generation_and_one_network_reporter() {
    let batch = |t: i64, dt: i64| {
        let row = |i| {
            let mut net = json!({"scope":"a".repeat(32),"members":2});
            if i == 0 {
                net["bytes"] = json!([t * 3, t * 2]);
            }
            json!({"summary":{"name":format!("service-{i}"),"state":"running"},
             "sample":{"generation":format!("{:032x}",i+1),"at":t,"us":t*1_000_000+if i==1{dt}else{0},
             "cpu":[t,10*t],"memory":[1000,250],"io":{"scope":"b".repeat(32),"bytes":[t*100,t*50]},"net":net}})
        };
        json!({"version":1,"at":t,"revision":format!("{t:032x}"),"total":2,"running":2,"rows":[row(0),row(1)]})
    };
    let get = |tr: &mut containers::Tracker, v: &serde_json::Value| {
        tr.receive(
            v["at"].as_i64().unwrap(),
            Some(&serde_json::to_vec(v).unwrap()),
        )
    };
    for (delta, ok) in [(-999_999, false), (-1, false), (0, true)] {
        let mut tr = containers::Tracker::default();
        let first = get(&mut tr, &batch(1000, 0)).unwrap();
        assert_eq!(first.rows[0].1.as_ref().unwrap().cpu, None);
        let mut recovery = diagnostic::Journal::default();
        recovery.docker(false, None, false, Duration::ZERO);
        recovery.docker(true, Some(&first), true, Duration::ZERO);
        assert!(
            !recovery
                .lines
                .last()
                .unwrap()
                .contains("sonde.docker.restored")
        );
        let f = get(&mut tr, &batch(1001, delta)).unwrap();
        recovery.docker(true, Some(&f), true, Duration::ZERO);
        assert_eq!(
            recovery
                .lines
                .last()
                .unwrap()
                .contains("sonde.docker.restored"),
            ok
        );
        let member = f.rows[1].1.as_ref().unwrap();
        assert_eq!(member.memory, Some(750));
        assert_eq!(member.cpu, ok.then_some(10.));
        assert_eq!(member.read, ok.then_some(100.));
        assert_eq!(member.network, None);
        let owner = f.rows[0].1.as_ref().unwrap();
        assert_eq!(owner.network, ok.then_some(5.));
        assert_eq!(owner.members, if ok { 2 } else { 0 });
    }
    let mut tr = containers::Tracker::default();
    for t in [1000, 1030, 1060] {
        get(&mut tr, &batch(t, 0)).unwrap();
    }
    let mut f = get(&mut tr, &batch(1090, 0)).unwrap();
    let mut journal = diagnostic::Journal::default();
    journal.docker(false, None, false, Duration::ZERO);
    journal.docker(true, None, false, Duration::ZERO);
    journal.docker(true, Some(&f), true, Duration::ZERO);
    for (line, code) in journal
        .lines
        .iter()
        .zip(["unreadable", "invalid", "restored"])
    {
        assert!(line.contains(&format!("sonde.docker.{code}")) && !line.contains("service-"));
    }
    assert_eq!(journal.lines.len(), 3);
    let s = serde_json::to_vec(&f).unwrap();
    let r: wire::containers::Frame = serde_json::from_slice(&s).unwrap();
    assert!(r.valid(1120) && !r.valid(1121));
    let m = f.rows[1].1.as_mut().unwrap();
    m.age = 30;
    m.io_age = Some(30);
    assert!(!f.valid(1090));
    let mut next = batch(1120, 0);
    next["rows"][1]["sample"]["generation"] = json!("c".repeat(32));
    let f = get(&mut tr, &next).unwrap();
    assert_eq!(f.rows[0].1.as_ref().unwrap().network, None);
    assert_eq!(f.rows[1].1.as_ref().unwrap().cpu, None);
    assert!(tr.receive(1120, None).is_none());
    assert!(get(&mut tr, &next).is_none());
    let mut raw = batch(1150, 0);
    raw["rows"][0]["summary"]["command"] = json!("refus");
    assert!(get(&mut tr, &raw).is_none());
    assert!(
        get(&mut tr, &batch(1180, 0)).unwrap().rows[0]
            .1
            .as_ref()
            .unwrap()
            .network
            .is_none()
    );
}
#[test]
fn containers_accept_only_the_dedicated_regular_file() {
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink},
    };
    let dir = env::temp_dir().join(format!("np-stats-{}-{}", std::process::id(), now()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let uid = fs::metadata(&dir).unwrap().uid();
    let path = dir.join("stats.json");
    fs::write(&path, b"{}").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        containers::read_file(&dir, uid).as_deref(),
        Some(b"{}".as_slice())
    );
    let publish = |mode| {
        let before = fs::symlink_metadata(&path).unwrap();
        let next = dir.join("nouveau");
        fs::write(&next, b"{\"at\":204}").unwrap();
        fs::set_permissions(&next, fs::Permissions::from_mode(mode)).unwrap();
        fs::rename(&next, &path).unwrap();
        containers::published(&path, uid, before.dev(), before)
    };
    assert_eq!(
        publish(0o600).as_deref(),
        Some(b"{\"at\":204}".as_slice()),
        "nouveau fichier privé publié avant ouverture"
    );
    assert!(publish(0o664).is_none());

    assert!(containers::read_file(&dir, uid).is_none());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&path, dir.join("second")).unwrap();
    assert!(containers::read_file(&dir, uid).is_none());
    fs::remove_file(dir.join("second")).unwrap();
    fs::write(&path, vec![0; 256 * 1024 + 1]).unwrap();
    assert!(containers::read_file(&dir, uid).is_none());
    fs::rename(&path, dir.join("other")).unwrap();
    fs::write(dir.join("other"), "{}").unwrap();
    symlink("other", &path).unwrap();
    assert!(containers::read_file(&dir, uid).is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn raid_01_exit_bit_three_preserves_the_failure_without_identifiers() {
    let d = &devices("sat:wwn-5000001000000002", 1).unwrap()[0];
    let legacy = include_bytes!("raid-01.json");
    let prior: Snapshot = serde_json::from_slice(legacy).unwrap();
    assert!(prior.valid(1, 100) && prior.disks[0].power.is_none());
    let mut expected: serde_json::Value = serde_json::from_slice(legacy).unwrap();
    expected["disks"][0]["power"] = json!({"kind":"ata","hours":null,"cycles":null});
    for code in [8, 12] {
        let mut v = demo();
        v["temperature"]["current"] = json!(40);
        v["user_capacity"]["bytes"] = json!(1073741824);
        v["smartctl"]["exit_status"] = json!(code);
        v["smart_status"] = serde_json::Value::Null;
        let disk = decode(d, [8, 0], code, &serde_json::to_vec(&v).unwrap());
        assert_eq!(
            json!(Snapshot {
                version: 1,
                checked: 100,
                disks: vec![disk],
                storage: None,
                system: None,
                host: None
            }),
            expected
        );
    }
}

#[test]
fn interrupted_client_does_not_stop_the_probe() {
    let mut connections = [
        Ok(1),
        Err(io::Error::from_raw_os_error(libc::ECONNABORTED)),
        Ok(2),
        Err(io::ErrorKind::Interrupted.into()),
        Err(io::Error::from_raw_os_error(libc::ENETUNREACH)),
        #[cfg(target_os = "linux")]
        Err(io::Error::from_raw_os_error(libc::EPROTO)),
        Ok(3),
        Err(io::ErrorKind::PermissionDenied.into()),
        Ok(4),
    ]
    .into_iter();
    let mut served = Vec::new();
    while let Some(id) = next_client(&mut connections) {
        served.push(id);
    }
    assert_eq!(served, [1, 2, 3]);
    assert_eq!(connections.len(), 1);
}

#[test]
fn kernel_frame_is_bounded_generation_aware_and_omits_raw_identifiers() {
    use std::fs;
    let root = env::temp_dir().join(format!("next-system-{}-{}", std::process::id(), now()));
    fs::create_dir(&root).unwrap();
    let seed = |name: &str, text: &str| {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    let table = "17 2 0:18 / /proc rw - proc proc rw\n";
    seed("proc/self/mountinfo", table);
    let id = "11111111-2222-3333-9999-000000000001";
    seed("proc/sys/kernel/random/boot_id", id);
    seed("proc/meminfo", "MemTotal: 1024 kB\nMemAvailable: 256 kB\n");
    seed(
        "proc/stat",
        "cpu 100 0 0 100 0 0 0 0\ncpu10 8 0 0 9 0 0 0 0\ncpu2 1 0 0 2 0 0 0 0\ncpu32 3 0 0 3 0 0 0 0",
    );
    seed("proc/loadavg", "0.1 0.2 0.3 1/2 4");
    seed("proc/vmstat", "pswpin 1\npswpout 2\npswpout 2\n");
    let sample = system::collect(&root, 101, 17);
    assert!(sample.valid(101) && !sample.valid(100));
    assert_eq!(
        sample.cores.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [2, 10]
    );
    assert_eq!(sample.memory.unwrap().used_bytes, 768 * 1024);
    assert_eq!(sample.load, Some([0.1, 0.2, 0.3]));
    assert!(sample.swap[0].is_some_and(|n| n > 0) && sample.swap[1].is_none());
    let json = serde_json::to_string(&sample).unwrap();
    assert!(!json.contains(id) && !json.contains("proc/"));
    assert_eq!(system::collect(&root, 102, 17).epoch, sample.epoch);
    assert_ne!(system::collect(&root, 102, 18).epoch, sample.epoch);
    seed(
        "proc/self/mountinfo",
        &format!("{table}18 2 0:31 / /proc/meminfo ro - fuse.lxcfs lxcfs ro\n"),
    );
    let masked = system::collect(&root, 103, 17);
    assert!(masked.memory.is_none() && masked.cpu.is_some());
    seed("proc/loadavg", "1.7976931348623157e308 1.0 0.5");
    let bad_load = system::collect(&root, 104, 17);
    assert!(bad_load.cpu.is_some() && bad_load.load.is_none());
    seed("proc/sys/kernel/random/boot_id", "invalid");
    let missing = system::collect(&root, 104, 17);
    assert!(missing.cpu.is_none() && missing.cores.is_empty() && missing.epoch.is_none());
    assert_eq!(missing.swap, [None, None]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn version_two_respects_the_envelope_at_full_capacity() {
    use wire::*;
    let max = u64::MAX;
    let mut frame = Snapshot {
        version: 2,
        checked: 1700000000,
        disks: (1..=MAX_DISKS)
            .map(|i| Disk {
                slot: i as u8,
                block: Some([4095, 1048575 - i as u32]),
                state: Health::Failed,
                celsius: Some(-40),
                bytes: Some(i64::MAX as u64),
                power: Some(Power {
                    kind: Bus::Nvme,
                    hours: Some(u32::MAX),
                    cycles: Some(u32::MAX),
                }),
            })
            .collect(),
        storage: Some({
            use wire::storage::{Details, Io, MAX_MEMBERS, Member, Raid, Storage};
            let io = |i: u32| Io {
                block: [4095, 1048575 - i],
                sequence: max,
                counters: [max, max / 512, max, max, max / 512, max, max, max],
            };
            Storage {
                at: 1700000000,
                array: Some(Raid {
                    block: Some(io(500).block),
                    state: "busy".into(),
                    progress: Some(99.9),
                    details: Details {
                        members: Some(MAX_MEMBERS as u16),
                        degraded: Some(0),
                        action: Some("recover".into()),
                        level: Some("raid10".into()),
                        condition: Some("write-pending".into()),
                        bytes: Some(max),
                    },
                    members: (1..=MAX_MEMBERS)
                        .map(|i| Member {
                            slot: Some(i as u16),
                            state: "pending".into(),
                            block: Some(io(i as u32).block),
                            label: Some("Z".repeat(64)),
                            size: Some(112345678901.12345),
                        })
                        .collect(),
                }),
                raid_io: Some(io(500)),
                volumes: std::array::from_fn(|i| Some(io(i as u32))),
            }
        }),
        system: Some(System {
            at: 1700000000,
            epoch: Some([max; 2]),
            cpu: Some([max; 8]),
            cores: (0..CORE_LIMIT).map(|i| (i as u8, [max; 8])).collect(),
            swap: [Some(max); 2],
            load: Some([1.7976931348623157e99; 3]),
            memory: Some(Memory {
                total_bytes: max,
                available_bytes: max / 2,
                used_bytes: max / 2 + 1,
                cache_bytes: Some(max),
                buffers_bytes: Some(max),
                swap_total_bytes: Some(max),
                swap_used_bytes: Some(max),
            }),
        }),
        host: Some(Host {
            at: 1700000000,
            uptime: Ok(1600000000),
            network: Ok(Interface {
                index: u32::MAX,
                link: Ok(Link::LowerLayerDown),
                rx: max,
                tx: max,
                faults: Some([max; 4]),
            }),
            tcp: Some(Ok([u32::MAX; 2])),
            sensors: Ok((1..=CHANNEL_LIMIT)
                .map(|id| Channel {
                    chip: 255,
                    channel: id as u8,
                    kind: Kind::Temperature,
                    value: Err(Issue::Unavailable),
                })
                .collect()),
            volumes: Some(std::array::from_fn(|i| {
                Ok(Space {
                    block: [4095, 1048575 - i as u32],
                    total: i64::MAX as u64,
                    used: max / 4,
                    free: max / 4,
                    inodes: Some([max, max / 2]),
                })
            })),
        }),
    };
    assert!(frame.valid(MAX_DISKS, 1700000000));
    let bytes = serde_json::to_vec(&frame).unwrap();
    println!(
        "compteurs, hôte, stockage, md et SMART {} octets sur {}",
        bytes.len(),
        MAX_FRAME
    );
    assert!(bytes.len() <= MAX_FRAME);
    let key = Key::parse(&"1bf4".repeat(16)).unwrap();
    let mut challenge = [4; 64];
    challenge[32..].copy_from_slice(
        &key.proof(Feed::HostV1, &[4; 32], None)
            .finalize()
            .into_bytes(),
    );
    let legacy = answer(&key, Feed::Host, &challenge, &bytes).unwrap();
    assert!(legacy.len() <= 8192 + 34);
    let old: Snapshot = serde_json::from_slice(&legacy[34..]).unwrap();
    assert!(old.version == 1 && old.valid(MAX_DISKS, 1700000000));
    assert!(
        old.disks
            .iter()
            .all(|d| d.state == Health::Failed && d.power.is_none())
    );
    assert!(
        serde_json::from_slice::<Snapshot>(&bytes)
            .unwrap()
            .valid(MAX_DISKS, 1700000000)
    );
    frame.version = 1;
    assert!(!frame.valid(MAX_DISKS, 1700000000));
    frame.version = 2;
    let sys = frame.system.as_mut().unwrap();
    sys.cores[1].0 = 0;
    assert!(!sys.valid(1700000000));
    sys.cores[1].0 = 1;
    sys.memory.as_mut().unwrap().available_bytes = max;
    assert!(!sys.valid(1700000000));
}

#[test]
fn cached_smart_does_not_transfer_to_a_replacement_with_the_same_block() {
    let dir = env::temp_dir().join(format!("np-check-{}-{}", std::process::id(), now()));
    let sys = dir.join("sys/dev/block/8:0");
    std::fs::create_dir_all(&sys).unwrap();
    std::fs::write(sys.join("dev"), "8:0").unwrap();
    std::fs::write(sys.join("diskseq"), "1234567").unwrap();
    let d = &devices("sat:wwn-5000001000000002", 1).unwrap()[0];
    let disk = decode(d, [8, 0], 0, &serde_json::to_vec(&demo()).unwrap());
    assert_eq!(disk.state, Health::Passed);
    let sample = SmartSample {
        frame: Snapshot {
            version: 1,
            checked: 100,
            disks: vec![disk],
            system: None,
            host: None,
            storage: None,
        },
        sequences: vec![Some(1234567)],
    };
    assert_eq!(
        sample.current(&dir, 115).unwrap().disks[0].state,
        Health::Passed
    );
    assert!(sample.current(&dir, 99).is_none());
    std::fs::write(sys.join("dev"), "8:1").unwrap();
    assert_eq!(
        sample.current(&dir, 116).unwrap().disks[0].state,
        Health::Unknown
    );
    std::fs::write(sys.join("dev"), "8:0").unwrap();
    let mut sample = sample;
    sample.frame.disks[0].state = Health::Failed;
    assert_eq!(
        sample.current(&dir, 117).unwrap().disks[0].state,
        Health::Failed
    );
    let mut standby = SmartSample {
        frame: sample.frame.clone(),
        sequences: sample.sequences.clone(),
    };
    standby.frame.disks[0] = decode(
        d,
        [8, 0],
        3,
        br#"{"smartctl":{"exit_status":3},"power_mode":{"ata_value":0,"name":"STANDBY"}}"#,
    );
    assert_eq!(
        standby.current(&dir, 118).unwrap().disks[0].state,
        Health::Standby
    );
    std::fs::write(sys.join("diskseq"), "1234568").unwrap();
    let replacement = standby.current(&dir, 130).unwrap();
    let next = sample.current(&dir, 130).unwrap();
    assert_eq!(next.disks[0].state, Health::Unknown);
    assert!(
        next.disks[0].bytes.is_none()
            && next.disks[0].power.is_none()
            && next.disks[0].celsius.is_none()
    );
    assert_eq!(next.checked, 100);
    assert!(next.valid(1, 130));
    assert!(!serde_json::to_string(&next).unwrap().contains("123456"));
    std::fs::remove_file(sys.join("diskseq")).unwrap();
    sample.frame.disks[0].state = Health::Passed;
    assert_eq!(
        sample.current(&dir, 145).unwrap().disks[0].state,
        Health::Unknown
    );
    let missing = standby.current(&dir, 145).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    for state in [replacement, missing] {
        assert_eq!(state.disks[0].state, Health::Unknown);
        assert!(state.disks[0].block.is_none());
        assert_eq!(state.checked, 100);
    }
}
#[test]
fn suspended_host_and_identity_check_have_separate_deadlines() {
    let frame: Snapshot = serde_json::from_slice(include_bytes!("raid-01.json")).unwrap();
    let mut readings = Readings {
        proof: Some((1, 130, frame.clone())),
        round: 1,
        ..Default::default()
    };
    let failed = |r: &Readings, at| {
        let disk = r.select(at).2.unwrap();
        assert_eq!(disk.checked, 100);
        assert_eq!(disk.disks[0].state, Health::Failed);
    };
    let storage = |at| {
        serde_json::from_value::<wire::storage::Storage>(json!({"at":at,
        "volumes":[null,null,null],"array":{"state":"healthy","members":[{"slot":1,"block":[8,0],"state":"sync"}],
            "details":{"condition":"clean","action":"idle","members":1,"degraded":0}}})).unwrap()
    };
    readings.storage = Some(storage(100));
    let recent = Arc::new(SmartSample {
        frame: Snapshot {
            checked: 125,
            ..frame.clone()
        },
        sequences: vec![Some(3)],
    });
    readings.latest = Some(Arc::clone(&recent));
    assert!(
        readings.to_verify(144).1.is_none(),
        "un remplacement postérieur à md n'est pas attribué"
    );
    readings.before_md = Some(Arc::new(SmartSample {
        frame: frame.clone(),
        sequences: vec![Some(2)],
    }));
    assert_eq!(readings.to_verify(144).1.unwrap().frame.checked, 100);
    assert!(Arc::ptr_eq(&readings.to_verify(145).1.unwrap(), &recent));
    assert!(readings.select(144).1.is_some());
    assert!(readings.select(145).1.is_none());
    failed(&readings, 145);
    readings.storage = None;
    failed(&readings, 145);
    readings.storage = Some(storage(170));
    let (.., array, smart) = readings.select(175);
    assert!(
        array.is_some() && smart.is_none(),
        "un contrôle des blocs figé ne retarde pas md"
    );
    readings.round = 2;
    readings.proof = Some((1, 169, frame.clone()));
    assert!(
        readings.select(171).2.is_none(),
        "deux lectures md différentes"
    );
    readings.proof = Some((2, 171, frame.clone()));
    failed(&readings, 171);
    assert!(readings.select(170).2.is_none());
    readings.proof = Some((2, 2199, frame));
    failed(&readings, 2199);
    assert!(
        readings.select(2200).2.is_none(),
        "revalider l'identité ne rajeunit pas smartctl"
    );
}

#[test]
fn host_only_profile_does_not_require_a_disk() {
    assert_eq!(wire::count("0"), Some(0));
    assert!(devices("", 0).is_some());
    assert!(devices("sat:wwn-5000001000000002", 0).is_none());
}

#[test]
fn explicit_host_link_requires_four_read_only_files_from_one_physical_interface() {
    use std::fs;
    use wire::{Issue, Link};
    let root = env::temp_dir().join(format!("next-sonde-net-{}-{}", std::process::id(), now()));
    fs::create_dir(&root).unwrap();
    let seed = |name: &str, text: &str| {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    let mut table = String::from("1 0 0:18 / /proc rw - proc proc rw\n");
    seed(
        "proc/net/dev",
        "h\nh\nveth: 40 0 0 0 0 0 0 0 55 0 0 0 0 0 0 0\n",
    );
    for (i, (field, v)) in [
        ("ifindex", "4"),
        ("operstate", "up"),
        ("statistics/rx_bytes", "0"),
        ("statistics/tx_bytes", "500"),
    ]
    .into_iter()
    .enumerate()
    {
        let dest = format!("run/host-net/{}", field.rsplit('/').next().unwrap());
        seed(&dest, v);
        table.push_str(&format!(
            "{} 1 0:32 /devices/pci0/bus/net/wan/{field} /{dest} ro,nodev - sysfs sysfs rw\n",
            i + 2
        ));
    }
    let sample = |text: &str| {
        seed("proc/self/mountinfo", text);
        host::collect(&root, 1800).network
    };
    let nic = sample(&table).unwrap();
    assert_eq!(
        (nic.index, nic.link, nic.rx, nic.tx),
        (4, Ok(Link::Up), 0, 500)
    );
    assert!(!json!(nic).to_string().contains("wan"));
    assert!(json!(nic)["faults"].is_null());
    let mut extra = table.clone();
    for (i, key) in ["rx_errors", "tx_errors", "rx_dropped", "tx_dropped"]
        .iter()
        .enumerate()
    {
        seed(&format!("run/host-net/{key}"), &format!("{i}"));
        extra.push_str(&format!("{} 1 0:32 /devices/pci0/bus/net/wan/statistics/{key} /run/host-net/{key} ro,nodev - sysfs sysfs rw\n",i+8));
    }
    assert_eq!(
        json!(sample(&extra).unwrap())["faults"],
        json!([0, 1, 2, 3])
    );
    for bad in [
        extra.replace("wan/statistics/tx_errors", "other/statistics/tx_errors"),
        extra.replace("rx_errors ro", "rx_errors rw"),
        extra.replace(
            "net/wan/statistics/tx_dropped",
            "net/wan/statistics/tx_bytes",
        ),
        extra.lines().take(7).collect::<Vec<_>>().join("\n"),
    ] {
        let entry = sample(&bad).unwrap();
        assert_eq!(entry.tx, 500);
        assert!(json!(entry)["faults"].is_null());
    }
    // Aucun repli sur le namespace conteneur si le montage explicite est partiel.
    seed("sys/class/net/veth/device/marker", "private");
    seed("sys/class/net/veth/ifindex", "5");
    seed("sys/class/net/veth/operstate", "up");
    for invalid in [
        table.replace("/devices/pci0/bus", "/devices/virtual"),
        table.replace("wan/statistics/tx_bytes", "other/statistics/tx_bytes"),
        table.replace("wan/statistics/tx_bytes", "wan/statistics/rx_bytes"),
        table.replacen("0:32", "0:33", 1),
        table.replace("ro,nodev", "rw,nodev"),
        table.replace(" - sysfs", " - ext4"),
        table.replace("net/wan/", "net/../"),
        table.lines().take(4).collect::<Vec<_>>().join("\n"),
        format!("{}{}\n", table, table.lines().last().unwrap()),
    ] {
        assert!(sample(&invalid).is_err());
    }
    seed("run/host-net/operstate", "unknown");
    assert_eq!(sample(&table).unwrap().link, Err(Issue::Unknown));
    seed("run/host-net/rx_bytes", "-1");
    assert_eq!(sample(&table), Err(Issue::Unknown));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tcp_uses_only_two_readonly_host_summaries_or_nothing() {
    use std::fs;
    let root = env::temp_dir().join(format!("next-sonde-tcp-{}-{}", std::process::id(), now()));
    fs::create_dir(&root).unwrap();
    let seed = |name: &str, body: &str| {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    };
    let snmp = "Ip: ignore\nTcp: MaxConn CurrEstab OutSegs\nTcp: -1 0 42\n";
    let sock = "sockets: used 132\nTCP: inuse 3 orphan 0 tw 19 alloc 9 mem 130\n";
    let table = "1 0 0:18 / /proc rw - proc proc rw\n\
        2 1 0:24 /1/net/snmp /run/host-tcp/snmp ro,nodev - proc proc rw\n\
        3 1 0:24 /1/net/sockstat /run/host-tcp/sockstat ro,nodev - proc proc rw\n";
    let read = |s: &str| {
        seed("proc/self/mountinfo", s);
        json!(host::collect(&root, 1800))["tcp"].clone()
    };
    seed("proc/net/snmp", &snmp.replace("-1 0", "-1 777"));
    seed("proc/net/sockstat", sock);
    assert!(read("").is_null());
    seed("run/host-tcp/snmp", snmp);
    seed("run/host-tcp/sockstat", sock);
    assert_eq!(read(table), json!({"Ok":[0,19]}));
    let detached = table.replace(" /run/host-tcp", "//deleted /run/host-tcp");
    assert_eq!(read(&detached), json!({"Ok":[0,19]}));
    seed("run/host-tcp/snmp", &snmp.replace("-1 0", "-1 3"));
    assert_eq!(read(&detached), json!({"Ok":[3,19]}));
    seed("run/host-tcp/snmp", snmp);
    assert_eq!(
        read(&table.replacen(" /run/host-tcp", "//deleted /run/host-tcp", 1)),
        json!({"Ok":[0,19]})
    );
    for wrong in [
        detached.replace("//deleted", "/deleted"),
        detached.replace("//deleted", "//deleted//deleted"),
        detached.replace("/1/net/snmp", "/1/net/other"),
        detached.replace("/1/net/sockstat", "/2/net/sockstat"),
        detached.replace("snmp ro,", "snmp rw,"),
        detached.replace("0:24", "0:18"),
        table.replacen("0:24", "0:25", 1),
        table.replace("0:24", "0:18"),
        table.replace("/1/net/snmp", "/self/net/snmp"),
        table.replace("sockstat ro", "sockstat rw"),
        table.replace("nodev - proc", "nodev - ext4"),
        table.lines().take(2).collect::<Vec<_>>().join("\n"),
        format!("{table}{table}"),
    ] {
        assert!(read(&wrong)["Ok"].is_null());
    }
    for raw in [
        snmp.replace("CurrEstab", "Unused"),
        snmp.replace("MaxConn", "CurrEstab"),
        snmp.replace("-1 0", "-1 -1"),
        snmp.replace("-1 0", "-1 4294967296"),
        snmp.replace("-1 0 42", "1 2"),
        format!("{snmp}{snmp}"),
        format!("{snmp}{}", "x".repeat(17000)),
    ] {
        seed("run/host-tcp/snmp", &raw);
        assert!(read(table)["Ok"].is_null());
    }
    seed("run/host-tcp/snmp", snmp);
    for raw in ["TCP: inuse 1", "TCP: tw 4 tw 1", "TCP6: tw 0", "TCP: tw -2"] {
        seed("run/host-tcp/sockstat", raw);
        assert!(read(table)["Ok"].is_null());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sensors_hotplug_preserves_the_neighbouring_package() {
    use std::{fs, os::unix::fs::symlink};
    use wire::{Issue, Kind};
    let root = env::temp_dir().join(format!(
        "next-sonde-hotplug-{}-{}",
        std::process::id(),
        now()
    ));
    fs::create_dir(&root).unwrap();
    let dir = root.join("sys/class/hwmon");
    fs::create_dir_all(&dir).unwrap();
    symlink("removed", dir.join("hwmon4")).unwrap();
    let absent = host::collect(&root, 1800).sensors;
    let cpu = dir.join("hwmon0");
    fs::create_dir(&cpu).unwrap();
    fs::write(cpu.join("name"), "coretemp").unwrap();
    fs::write(cpu.join("temp1_label"), "Package id 0").unwrap();
    fs::write(cpu.join("temp1_input"), "43800").unwrap();
    let partial = host::collect(&root, 1830).sensors;
    fs::create_dir(dir.join("removed")).unwrap();
    fs::write(dir.join("removed/temp1_input"), "31000").unwrap();
    let back = host::collect(&root, 1860).sensors;
    fs::remove_dir_all(root).unwrap();
    assert_eq!(absent, Err(Issue::Missing));
    let found = partial.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, Kind::Package);
    assert_eq!(found[0].value, Ok(43800));
    let found = back.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].value, Ok(31000));
}

#[test]
fn sensors_boot_link_and_failures_on_an_isolated_tree() {
    use std::fs;
    use wire::{Issue, Kind, Link};
    let root = env::temp_dir().join(format!("next-sonde-test-{}-{}", std::process::id(), now()));
    fs::create_dir(&root).unwrap();
    let seed = |name: &str, text: &str| {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    let absent = host::collect(&root, 1800);
    assert_eq!(absent.sensors, Err(Issue::Missing));
    assert_eq!(absent.uptime, Err(Issue::Unsupported));
    assert_eq!(
        physical::issue(std::io::ErrorKind::PermissionDenied.into()),
        Issue::Denied
    );
    seed(
        "proc/self/mountinfo",
        "17 2 0:18 / /proc rw - proc proc rw\n",
    );
    seed("proc/uptime", "900.64 35.10\n");
    seed("sys/class/hwmon/hwmon1/name", "coretemp");
    seed("sys/class/hwmon/hwmon1/temp1_label", "Package id 0");
    seed("sys/class/hwmon/hwmon1/temp1_input", "42000");
    seed("sys/class/hwmon/hwmon1/fan1_input", "0");
    seed("sys/class/hwmon/hwmon1/fan2_input", "oops");
    seed("sys/class/hwmon/hwmon2/temp1_input", "-1000");
    seed(
        "proc/net/dev",
        "h\nh\neth0: 140 0 0 0 0 0 0 0 230 0 0 0 0 0 0 0\nveth1: 20 0 0 0 0 0 0 0 30 0 0 0 0 0 0 0\n",
    );
    assert_eq!(host::collect(&root, 1800).network, Err(Issue::Unsupported));
    seed("sys/class/net/eth0/device/marker", "private");
    seed("sys/class/net/eth0/ifindex", "2");
    seed("sys/class/net/eth0/operstate", "down");
    let h = host::collect(&root, 1800);
    assert!(h.current(1800) && !h.current(1800 + wire::HOST_AGE));
    assert_eq!(h.uptime, Ok(900));
    let nic = h.network.unwrap();
    assert_eq!((nic.link, nic.rx, nic.tx), (Ok(Link::Down), 140, 230));
    let s = h.sensors.as_ref().unwrap();
    assert_eq!(s[0].kind, Kind::Package);
    assert_eq!(s[1].value, Ok(0));
    assert_eq!(s[2].value, Err(Issue::Unknown));
    assert_eq!(s[3].value, Ok(-1000));
    for field in ["eth0", "veth1", "private", "coretemp", "hwmon"] {
        assert!(!json!(h).to_string().contains(field));
    }
    // Une alarme thermique ne doit pas dissimuler la valeur qui la déclenche.
    seed("sys/class/hwmon/hwmon1/temp1_alarm", "1");
    seed("sys/class/hwmon/hwmon1/fan1_fault", "1");
    seed("sys/class/hwmon/hwmon2/temp1_enable", "0");
    let values = host::collect(&root, 1801).sensors.unwrap();
    assert_eq!(values[0].value, Ok(42000));
    assert_eq!(values[1].value, Err(Issue::Unavailable));
    assert_eq!(values[3].value, Err(Issue::Unavailable));
    seed("sys/class/hwmon/hwmon1/temp1_fault", "1");
    seed("sys/class/hwmon/hwmon1/fan1_fault", "0");
    seed("sys/class/hwmon/hwmon2/temp1_enable", "1");
    let values = host::collect(&root, 1802).sensors.unwrap();
    assert_eq!(values[0].value, Err(Issue::Unavailable));
    assert_eq!(values[1].value, Ok(0));
    assert_eq!(values[3].value, Ok(-1000));
    seed("sys/class/hwmon/hwmon1/temp1_fault", "?");
    let values = host::collect(&root, 1803).sensors.unwrap();
    assert_eq!(values[0].value, Err(Issue::Unknown));
    seed("sys/class/net/veth1/device/marker", "private");
    assert_eq!(host::collect(&root, 1810).network, Err(Issue::Unknown));
    seed(
        "proc/self/mountinfo",
        "17 2 0:18 / /proc rw - proc proc rw\n18 2 0:17 / /proc/uptime rw - tmpfs tmpfs rw\n",
    );
    assert_eq!(host::collect(&root, 1840).uptime, Err(Issue::Unsupported));
    fs::remove_dir_all(root).unwrap();
}
