use serde_json::{Value, json};
use std::collections::BTreeMap;
pub fn update(
    d: &mut Value,
    old: &Value,
    now: i64,
    monitored: impl Fn(&str) -> bool,
    enabled: impl Fn(&str) -> bool,
) {
    let mut checks = BTreeMap::new();
    for (key, field, active) in [
        (
            "vpn",
            "vpn",
            matches!(d["vpn"].as_str(), Some("stopped" | "unhealthy")),
        ),
        ("raid", "raid", d["raid"] == "degraded"),
        (
            "smart",
            "disks",
            d["disks"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v["ok"] == false)),
        ),
        (
            "services",
            "maintenance",
            d["maintenance"]["problems"].as_u64().is_some_and(|n| n > 0),
        ),
        (
            "weather",
            "maintenance",
            d["maintenance"]["weather_failed"] == true,
        ),
    ] {
        if !monitored(key) {
            continue;
        }
        if d[field].is_null()
            || (key == "vpn" && !active && d[field] != "healthy")
            || (key == "raid" && !active && d[field] != "healthy")
            || (key == "services" && d[field]["problems"].as_u64().is_none())
            || (key == "weather"
                && (!d[field]["weather_failed"].is_boolean()
                    || (!d["observed"]["weather"].is_number() && !active)))
        {
            // Une mesure expirée ne prouve ni la panne ni le rétablissement.
            checks.insert(key.into(), (false, None, true));
        } else {
            let incomplete = key == "smart"
                && !active
                && d["disks"].as_array().is_none_or(|disks| {
                    disks.is_empty() || disks.iter().any(|disk| disk["ok"].is_null())
                });
            checks.insert(
                key.into(),
                (active, None, incomplete || d["stale"][field].is_number()),
            );
        }
    }
    for &(name, _) in super::PLUGINS.iter().flat_map(|p| p.sources) {
        let failure = &d["failures"][name];
        if enabled(name) {
            let pending = !failure.is_object() && !d["observed"][name].is_number();
            checks.insert(
                format!("api_{name}"),
                (failure.is_object(), Some(name), pending),
            );
        }
    }
    let mut events = vec![];
    for (kind, (active, api, hold)) in checks {
        let mut found = false;
        for prior in old["incidents"]
            .as_array()
            .into_iter()
            .flatten()
            .take(100)
            .filter(|v| v["kind"] == kind)
        {
            let Some(start) = prior["start"].as_i64().filter(|s| *s > 0 && *s <= now) else {
                continue;
            };
            let end = prior["end"].as_i64();
            if end.is_some_and(|t| t < now - 604800 || t > now) {
                continue;
            }
            let mut event = json!({"kind":kind,"start":start,"end":end,"count":prior["count"].as_u64().unwrap_or(1)});
            for k in ["attempts", "lastTry", "lastGood", "elapsed", "since"] {
                if let Some(n) = prior[k].as_u64() {
                    event[k] = json!(n)
                }
            }
            if let Some(source) = api {
                event["source"] = json!(source);
                if matches!(
                    prior["reason"].as_str(),
                    Some(
                        "invalid"
                            | "http"
                            | "connection"
                            | "catalog"
                            | "timeout"
                            | "unavailable"
                            | "partial"
                    )
                ) {
                    event["reason"] = prior["reason"].clone()
                }
            }
            if !hold && !found {
                if active && end.is_none_or(|t| now - t <= 300) {
                    if end.is_some() {
                        event["count"] =
                            json!(event["count"].as_u64().unwrap_or(1).saturating_add(1));
                        event["end"] = Value::Null;
                        event["since"] = json!(now);
                    }
                    if let Some(source) = api {
                        record(&mut event, d, source)
                    }
                    found = true;
                } else if !active && end.is_none() {
                    event["end"] = json!(now);
                    event["elapsed"] = json!(
                        event["elapsed"]
                            .as_i64()
                            .unwrap_or_default()
                            .saturating_add(
                                now.saturating_sub(event["since"].as_i64().unwrap_or(start))
                            )
                    );
                }
            }
            events.push(event);
        }
        if active && !found && !hold {
            let mut event = json!({"kind":kind,"start":now,"end":null,"count":1,"since":now});
            if let Some(source) = api {
                record(&mut event, d, source)
            }
            events.push(event);
        }
    }
    events.sort_by_key(|e| {
        (
            e["end"].is_number(),
            std::cmp::Reverse(e["end"].as_i64().or(e["start"].as_i64())),
        )
    });
    events.truncate(100);
    d["incidents"] = Value::Array(events);
}
fn record(event: &mut Value, d: &Value, source: &str) {
    let error = &d["failures"][source];
    if event["lastTry"] != error["at"] {
        event["source"] = json!(source);
        event["reason"] = error["reason"].clone();
        event["lastTry"] = error["at"].clone();
        event["attempts"] = json!(event["attempts"].as_u64().unwrap_or(0).saturating_add(1));
        if let Some(t) = d["stale"][source].as_i64() {
            event["lastGood"] = json!(t)
        }
    }
}

#[test]
fn unknown_status_neither_opens_nor_closes_an_incident() {
    for (kind, field, bad, good, unknown) in [
        (
            "vpn",
            "vpn",
            json!("stopped"),
            json!("healthy"),
            vec![
                json!("unknown"),
                json!("starting"),
                json!("absent"),
                json!("other"),
            ],
        ),
        (
            "raid",
            "raid",
            json!("degraded"),
            json!("healthy"),
            vec![json!("unknown"), json!("busy")],
        ),
        (
            "services",
            "maintenance",
            json!({"problems":1}),
            json!({"problems":0}),
            vec![json!({"problems":null}), json!({})],
        ),
    ] {
        let next = |previous: &Value, now, state: &Value| {
            let mut data = json!({(field):state});
            update(&mut data, previous, now, |k| k == kind, |_| false);
            data
        };
        let healthy = next(&json!({}), 5, &good);
        for unclear in unknown {
            let pending = next(&healthy, 10, &unclear);
            assert_eq!(pending["incidents"], json!([]), "{kind} {unclear}");
            let down = next(&pending, 20, &bad);
            assert_eq!(down["incidents"][0]["kind"], kind);
            let unclear_again = next(&down, 30, &unclear);
            assert_eq!(
                unclear_again["incidents"], down["incidents"],
                "{kind} {unclear}"
            );
            let back = next(&unclear_again, 40, &good);
            assert_eq!(back["incidents"][0]["start"], 20);
            assert_eq!(back["incidents"][0]["end"], 40);
        }
    }
}

#[test]
fn smart_recovery_requires_positive_evidence() {
    let mut previous = json!({});
    for (now, disks, closed) in [
        (10, json!([{"ok":false}]), false),
        (20, json!([{"ok":null},{"ok":true}]), false),
        (30, json!([]), false),
        (40, json!([{"ok":true}]), true),
    ] {
        let mut next = json!({"disks":disks});
        update(&mut next, &previous, now, |_| true, |_| false);
        assert_eq!(next["incidents"][0]["kind"], "smart");
        assert_eq!(next["incidents"][0]["start"], 10);
        assert_eq!(next["incidents"][0]["end"].is_number(), closed);
        previous = next;
    }
}

#[test]
fn missing_samples_preserve_disk_incidents_until_removal() {
    let mut first = json!({"disks":[{"ok":false}],"raid":"degraded"});
    update(&mut first, &json!({}), 10, |_| true, |_| false);
    let mut expired = json!({});
    update(&mut expired, &first, 4000, |_| true, |_| false);
    assert_eq!(expired["incidents"], first["incidents"]);
    assert_eq!(expired["incidents"].as_array().unwrap().len(), 2);
    let mut removed = json!({});
    update(&mut removed, &expired, 4001, |_| false, |_| false);
    assert_eq!(removed["incidents"], json!([]));
}

#[test]
fn partial_reason_survives_republication_and_recovery() {
    let active = |key: &str| key == "plex";
    let mut previous = json!({});
    for now in 10..14 {
        let mut next = if now < 13 {
            json!({"failures":{"plex":{"at":10,"reason":"partial"}}})
        } else {
            json!({"observed":{"plex":13}})
        };
        update(&mut next, &previous, now, |_| false, active);
        assert_eq!(next["incidents"][0]["reason"], "partial");
        assert_eq!(next["incidents"][0]["attempts"], 1);
        previous = serde_json::from_slice(&serde_json::to_vec(&next).unwrap()).unwrap();
    }
    assert_eq!(previous["incidents"][0]["end"], 13);
}

#[test]
fn pending_source_keeps_open_incident() {
    let active = |key: &str| key == "plex";
    let mut first = json!({"failures":{"plex":{"at":10,"reason":"timeout"}}});
    update(&mut first, &json!({}), 10, |_| false, active);
    let mut pending = json!({"stale":{"plex":8}});
    update(&mut pending, &first, 11, |_| false, active);
    assert_eq!(pending["incidents"], first["incidents"]);
    let mut next = json!({"observed":{"plex":12}});
    update(&mut next, &pending, 12, |_| false, active);
    assert_eq!(next["incidents"][0]["end"], 12);
    let mut removed = json!({});
    update(&mut removed, &pending, 12, |_| false, |_| false);
    assert_eq!(removed["incidents"], json!([]));
}

#[test]
fn service_expiry_is_not_recovery_or_removal() {
    let mut first = json!({"vpn":"unhealthy","maintenance":{"problems":1}});
    update(&mut first, &json!({}), 10, |_| true, |_| false);
    assert_eq!(first["incidents"].as_array().unwrap().len(), 2);
    let mut expired = json!({});
    update(&mut expired, &first, 4000, |_| true, |_| false);
    assert_eq!(expired["incidents"], first["incidents"]);
    let mut next = json!({"maintenance":{"problems":0}});
    update(&mut next, &expired, 4001, |k| k == "services", |_| false);
    assert_eq!(next["incidents"].as_array().unwrap().len(), 1);
    assert_eq!(next["incidents"][0]["kind"], "services");
    assert_eq!(next["incidents"][0]["end"], 4001);
}

#[test]
fn recurring_incidents_and_source_retirement() {
    let old = json!({"incidents":[{"kind":"vpn","start":10,"end":30}]});
    let mut next = json!({"vpn":"unhealthy","failures":{"dsm":{"at":99},"freebox":{"at":99},"airvpn":{"at":99}}});
    update(
        &mut next,
        &old,
        100,
        |k| k == "vpn",
        |k| matches!(k, "dsm" | "freebox" | "airvpn"),
    );
    let events = next["incidents"].as_array().unwrap();
    let vpn = events.iter().find(|e| e["kind"] == "vpn").unwrap();
    assert_eq!(vpn["count"], 2);
    assert!(vpn["end"].is_null());
    assert_eq!(events.len(), 4);
    let mut d = json!({"observed":{"freebox":109}});
    update(
        &mut d,
        &next,
        110,
        |_| false,
        |k| matches!(k, "dsm" | "freebox"),
    );
    let events = d["incidents"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .any(|e| e["kind"] == "api_freebox" && e["end"] == 110)
    );
    assert!(
        events
            .iter()
            .any(|e| e["kind"] == "api_dsm" && e["end"].is_null())
    );
}
