use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("downloads", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("c411")
}

pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    // Une mise à jour différentielle ne représente pas l’inventaire complet.
    // Ne jamais compléter un delta avec des transferts conservés localement.
    const FALLBACK: &str = "seedbox:info-only";
    let fallback = || {
        let payload = ctx.api("seedbox", "/api/v2/torrents/info")?;
        totals(crate::rows(&payload)?.iter(), None)
    };
    if ctx.cache_get(FALLBACK).is_some() {
        return fallback();
    }
    let failure = match sync(ctx) {
        Ok(data) => return Ok(data),
        Err(error) => error,
    };
    // Seul un inventaire de repli complet justifie de le préférer
    // temporairement. Une panne ne doit pas masquer un refus d’accès.
    let data = fallback().map_err(|error| if failure == "auth" { failure } else { error })?;
    ctx.cache_put(FALLBACK, json!(true), 300);
    Ok(data)
}

fn sync(ctx: &Context) -> Result<Value> {
    let payload = ctx.budget(3).api("seedbox", "/api/v2/sync/maindata")?;
    if payload["full_update"] != true {
        return Err("invalid");
    }
    let torrents = payload["torrents"].as_object().ok_or("invalid")?;
    let free = payload["server_state"]["free_space_on_disk"]
        .as_u64()
        .filter(|_| same_destination(ctx, torrents));
    totals(torrents.values(), free)
}

fn same_destination(ctx: &Context, torrents: &serde_json::Map<String, Value>) -> bool {
    // qBittorrent mesure le disque du dossier par défaut. Exiger la même
    // destination explicite, y compris pour les données en cours d’écriture.
    // Aucun chemin ne doit survivre à la comparaison.
    let Some(path) = torrents
        .values()
        .next()
        .and_then(|row| row["save_path"].as_str())
    else {
        return false;
    };
    if !path.starts_with('/')
        || path.len() > 4096
        || path.chars().any(char::is_control)
        || torrents
            .values()
            .any(|row| row["save_path"] != path || row["download_path"] != path)
    {
        return false;
    }
    const DENIED: &str = "seedbox:no-default-path";
    if ctx.cache_get(DENIED).is_some() {
        return false;
    }
    match ctx
        .budget(2)
        .bytes("seedbox", "/api/v2/app/defaultSavePath")
    {
        Ok(bytes) => bytes == path.as_bytes(),
        Err(_) => {
            ctx.cache_put(DENIED, json!(true), 300);
            false
        }
    }
}

fn totals<'a>(rows: impl Iterator<Item = &'a Value>, free: Option<u64>) -> Result<Value> {
    let (mut downloads, mut uploads, mut waiting) = (0u64, 0u64, 0u64);
    let (mut incoming, mut outgoing) = (0u64, 0u64);
    let mut sharing = Some(0u64);
    let mut stalled = false;
    let mut eta = Some(0u64);
    for row in rows {
        let state = crate::string(&row["state"])?;
        if let Some(speed) = row.get("upspeed") {
            let speed = speed.as_u64().ok_or("invalid")?;
            outgoing = outgoing.checked_add(speed).ok_or("invalid")?;
            uploads += u64::from(speed > 0);
        } else if state == "uploading" {
            // Un envoi actif sans débit ne prouve pas l'absence de transfert.
            return Err("invalid");
        }
        match state {
            "queuedDL" => waiting += 1,
            "uploading" | "stalledUP" | "forcedUP" => sharing = sharing.map(|n| n + 1),
            "downloading" | "forcedDL" | "metaDL" | "forcedMetaDL" | "stalledDL" => {
                downloads += 1;
                stalled |= state == "stalledDL";
                let speed = row["dlspeed"].as_u64().ok_or("invalid")?;
                incoming = incoming.checked_add(speed).ok_or("invalid")?;
                let seconds = row["eta"].as_u64().filter(|t| *t < 8_640_000);
                eta = eta.zip(seconds).map(|(a, b)| a.max(b));
            }
            "pausedUP" | "stoppedUP" | "queuedUP" | "checkingUP" | "pausedDL" | "stoppedDL"
            | "checkingDL" | "checkingResumeData" | "moving" | "allocating" | "missingFiles"
            | "error" => {}
            _ => sharing = None,
        }
    }
    if stalled || downloads == 0 {
        eta = None;
    }
    Ok(json!({
        "downloads":{"count":downloads,"speed":incoming,"stalled":stalled,"eta":eta,
            "sharing":sharing,"freeBytes":free},
        "uploads":{"count":uploads,"speed":outgoing},"waiting":waiting
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn info(items: Value) -> Result<Value> {
        let ctx = Context::mock(1, move |service, path| {
            assert_eq!(service, "seedbox");
            match path {
                "/api/v2/sync/maindata" => Err("auth"),
                "/api/v2/torrents/info" => Ok(items.to_string().into_bytes()),
                _ => panic!("lecture inattendue"),
            }
        });
        read(&ctx, "downloads")
    }

    #[test]
    fn transfer_totals_and_privacy() {
        let data = info(json!([
            {"state":"downloading","added_on":2,"progress":0.29,"dlspeed":23,"upspeed":8,"name":"private","eta":32},
            {"state":"queuedDL"},
            {"state":"uploading","upspeed":5,"name":"private"},
            {"state":"forcedDL","dlspeed":14,"eta":48},
            {"state":"metaDL","dlspeed":2,"eta":2},
            {"state":"forcedMetaDL","dlspeed":1,"eta":3},
            {"state":"stalledDL","dlspeed":0,"eta":4},
            {"state":"stalledUP"},{"state":"forcedUP"},
            {"state":"stoppedUP"},{"state":"pausedUP"},{"state":"queuedUP"}
        ])).unwrap();
        assert_eq!(
            data,
            json!({
                "downloads":{"count":5,"speed":40,"stalled":true,"eta":null,"sharing":3,"freeBytes":null},
                "uploads":{"count":2,"speed":13},"waiting":1
            })
        );
        assert!(!data.to_string().contains("private"));
    }

    #[test]
    fn eta_requires_every_active_estimate_and_uses_the_slowest() {
        for (estimate, expected) in [
            (json!(13), json!(52)),
            (json!(84), json!(84)),
            (Value::Null, Value::Null),
            (json!(8640000), Value::Null),
            (json!(-1), Value::Null),
        ] {
            let data = info(json!([
                {"state":"downloading","dlspeed":4,"eta":estimate},
                {"state":"downloading","dlspeed":3,"eta":52},
                {"state":"queuedDL","eta":100}
            ]))
            .unwrap();
            assert_eq!(data["downloads"]["eta"], expected);
        }
        let empty = info(json!([])).unwrap();
        assert_eq!(
            empty,
            json!({"downloads":{"count":0,"speed":0,"stalled":false,"eta":null,"sharing":0,"freeBytes":null},
            "uploads":{"count":0,"speed":0},"waiting":0})
        );
        assert!(info(json!([{"state":"unknown"}])).unwrap()["downloads"]["sharing"].is_null());
    }

    #[test]
    fn upload_without_speed_never_becomes_an_idle_seedbox() {
        let ctx = Context::mock(1, |_, path| match path {
            "/api/v2/sync/maindata" => {
                Ok(br#"{"full_update":true,"torrents":{"a":{"state":"uploading"}}}"#.to_vec())
            }
            "/api/v2/torrents/info" => {
                Ok(br#"[{"state":"uploading","upspeed":2048,"name":"private"}]"#.to_vec())
            }
            _ => panic!("lecture inattendue"),
        });
        let result = read(&ctx, "downloads").unwrap();
        assert_eq!(result["uploads"], json!({"count":1,"speed":2048}));
        assert_eq!(result["downloads"]["sharing"], 1);
        assert_eq!(crate::public::seedbox(&result), Some(result.clone()));
        assert!(!result.to_string().contains("private"));
        assert_eq!(info(json!([{"state":"uploading"}])), Err("auth"));
        let zero = info(json!([{"state":"uploading","upspeed":0}])).unwrap();
        assert_eq!(zero["uploads"], json!({"count":0,"speed":0}));
        let incomplete = Context::mock(1, |_, path| match path {
            "/api/v2/sync/maindata" => {
                Ok(br#"{"full_update":true,"torrents":{"a":{"state":"uploading"}}}"#.to_vec())
            }
            "/api/v2/torrents/info" => Ok(br#"[{"state":"uploading"}]"#.to_vec()),
            _ => panic!("lecture inattendue"),
        });
        assert_eq!(read(&incomplete, "downloads"), Err("invalid"));
    }

    #[test]
    fn unavailable_or_invalid_source_does_not_invent_zeroes() {
        assert!(read(&Context::offline(), "downloads").is_err());
        assert!(info(json!({})).is_err());
        assert!(info(json!([{"name":"private"}])).is_err());
        assert!(info(json!([{"state":"downloading"}])).is_err());
        for (key, state) in [("dlspeed", "downloading"), ("upspeed", "uploading")] {
            assert!(info(json!([{"state":state,(key):u64::MAX},{"state":state,(key):1}])).is_err());
        }
    }

    #[test]
    fn denied_inventory_cannot_be_masked_by_an_unavailable_or_invalid_fallback() {
        for failure in ["timeout", "http", "invalid"] {
            let ctx = Context::mock(1, move |_, path| match path {
                "/api/v2/sync/maindata" => Err("auth"),
                "/api/v2/torrents/info" if failure == "invalid" => Ok(br#"[{}]"#.to_vec()),
                "/api/v2/torrents/info" => Err(failure),
                _ => panic!("lecture inattendue"),
            });
            for _ in 0..2 {
                assert_eq!(read(&ctx, "downloads"), Err("auth"));
            }
        }
        let ctx = Context::mock(1, |_, path| match path {
            "/api/v2/sync/maindata" => Err("timeout"),
            "/api/v2/torrents/info" => Err("auth"),
            _ => panic!("lecture inattendue"),
        });
        assert_eq!(read(&ctx, "downloads"), Err("auth"));
    }

    #[test]
    fn unavailable_fallback_does_not_delay_the_next_full_inventory() {
        let n = std::sync::atomic::AtomicUsize::new(0);
        let ctx = Context::mock(1, move |_, path| match path {
            "/api/v2/sync/maindata" if n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 => {
                Ok(br#"{"full_update":true,"torrents":{}}"#.to_vec())
            }
            _ => Err("timeout"),
        });
        assert_eq!(read(&ctx, "downloads"), Err("timeout"));
        assert_eq!(read(&ctx, "downloads").unwrap()["downloads"]["count"], 0);
    }

    #[test]
    fn partial_sync_falls_back_without_repeating_two_inventories_every_cycle() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let log = calls.clone();
        let ctx = Context::mock(1, move |_, path| {
            log.lock().unwrap().push(path.to_string());
            match path {
                "/api/v2/sync/maindata" => {
                    Ok(br#"{"full_update":false,"torrents":{},"server_state":{"free_space_on_disk":42}}"#.to_vec())
                }
                "/api/v2/torrents/info" => Ok(br#"[{"state":"queuedDL"}]"#.to_vec()),
                _ => panic!("lecture inattendue"),
            }
        });
        for _ in 0..2 {
            let data = read(&ctx, "downloads").unwrap();
            assert_eq!(data["waiting"], 1);
            assert!(data["downloads"]["freeBytes"].is_null());
        }
        assert_eq!(
            *calls.lock().unwrap(),
            [
                "/api/v2/sync/maindata",
                "/api/v2/torrents/info",
                "/api/v2/torrents/info"
            ]
        );
    }

    #[test]
    fn denied_default_path_preserves_the_inventory_without_repeated_probes() {
        let probes = Arc::new(Mutex::new(0));
        let counted = probes.clone();
        let ctx = Context::mock(1, move |_, route| {
            match route {
            "/api/v2/sync/maindata" => Ok(br#"{
                "full_update":true,"server_state":{"free_space_on_disk":123},
                "torrents":{"test":{"state":"stalledUP","save_path":"/test","download_path":"/test"}}
            }"#.to_vec()),
            "/api/v2/app/defaultSavePath" => {
                *counted.lock().unwrap() += 1;
                Err("auth")
            },
            _ => panic!("deuxième inventaire inutile"),
        }
        });
        for _ in 0..2 {
            let result = read(&ctx, "downloads").unwrap();
            assert_eq!(result["downloads"]["sharing"], 1);
            assert!(result["downloads"]["freeBytes"].is_null());
        }
        assert_eq!(*probes.lock().unwrap(), 1);
    }

    #[test]
    fn only_a_proven_common_destination_can_use_server_free_space() {
        let path = "/private-test/volume";
        for (save, temporary, default, free, expected) in [
            (path, path, Some(path), 817, Some(817)),
            (path, path, Some(path), 0, Some(0)),
            (path, path, Some(path), -1, None),
            (path, path, None, 817, None),
            (path, path, Some("/elsewhere"), 817, None),
            (path, "/other", Some(path), 817, None),
            ("/other", path, Some(path), 817, None),
            (path, "", Some(path), 817, None),
        ] {
            let fixture = json!({
                "full_update":true,"server_state":{"free_space_on_disk":free},
                "torrents":{
                    "private-id":{"name":"private-title","state":"downloading","dlspeed":15,"eta":45,
                        "save_path":path,"download_path":path},
                    "another":{"state":"forcedDL","dlspeed":5,"eta":30,
                        "save_path":save,"download_path":temporary}
                }
            });
            let ctx = Context::mock(1, move |_, route| match route {
                "/api/v2/sync/maindata" => Ok(fixture.to_string().into_bytes()),
                "/api/v2/app/defaultSavePath" => {
                    default.map(|p| p.as_bytes().to_vec()).ok_or("auth")
                }
                _ => panic!("deuxième inventaire inutile"),
            });
            let data = read(&ctx, "downloads").unwrap();
            assert_eq!(data["downloads"]["freeBytes"], json!(expected));
            assert_eq!(data["downloads"]["count"], 2);
            assert_eq!(data["downloads"]["speed"], 20);
            assert_eq!(data["downloads"]["eta"], 45);
            assert!(!data.to_string().contains("private"));
        }
    }
}
