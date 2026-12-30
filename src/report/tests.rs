use super::*;
use crate::settings::{Metric, Module, Threshold};

fn config(ids: &[&str]) -> Settings {
    let mut s = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
    s.modules = ids
        .iter()
        .copied()
        .chain(["alerts"])
        .map(Module::new)
        .collect();
    s.alertes.confirmation_s = 60;
    s.alertes.retablissement_s = 60;
    s
}
fn fresh(id: &str, key: &str, t: i64) -> Value {
    json!({"timestamp":t,"status":{(id):{"state":"fresh","attempt":t,"lastSuccess":t}},"observed":{(key):t}})
}
fn vpn(t: i64, status: &str) -> Value {
    let mut data = fresh("airvpn", "vpn", t);
    data["vpn"] = json!(status);
    data
}

#[test]
fn current_critical_finding_outranks_other_missing_readings_then_recovers_once() {
    let s = config(&["airvpn", "plex"]);
    let frame = |at, state| {
        let mut f = vpn(at, state);
        f["status"]["plex"] = json!({"state":"unavailable","lastSuccess":830});
        f
    };
    let first = build(&frame(1000, "stopped"), &s, &Value::Null);
    assert_ne!(first["report"]["level"], "critical");
    let mut duplicate = frame(1000, "stopped");
    duplicate["timestamp"] = json!(1060);
    assert_ne!(build(&duplicate, &s, &first)["report"]["level"], "critical");
    let second = build(&frame(1060, "stopped"), &s, &first);
    assert_eq!(second["report"]["level"], "critical");
    assert_eq!(second["events"][0]["kind"], "open");
    assert_eq!(second["events"][0]["since"], 1000);
    let restored = build(
        &frame(1090, "stopped"),
        &s,
        &serde_json::from_str(&second.to_string()).unwrap(),
    );
    assert_eq!(restored["events"], json!([]));
    let old = build(&frame(1100, "unknown"), &s, &restored);
    assert_eq!(old["report"]["level"], "unknown");
    assert_eq!(old["report"]["recoveries"], json!([]));
    let recovering = build(&frame(1110, "healthy"), &s, &old);
    assert_eq!(recovering["events"], json!([]));
    let back = build(&frame(1170, "healthy"), &s, &recovering);
    assert_eq!(back["events"][0]["kind"], "recovery");
    assert_eq!(back["report"]["recoveries"][0]["at"], 1170);
    assert_eq!(back["report"]["level"], "unknown");
    let again = build(&frame(1200, "healthy"), &s, &back);
    assert_eq!(again["events"], json!([]));
    assert_eq!(again["report"]["recoveries"][0]["at"], 1170);
}

#[test]
fn an_old_unknown_or_absent_tunnel_is_not_an_outage() {
    for state in ["unconfigured", "waiting", "stale", "unavailable"] {
        let mut f = vpn(1000, "stopped");
        f["status"]["airvpn"]["state"] = json!(state);
        let result = build(&f, &config(&["airvpn"]), &Value::Null);
        assert_eq!(result["report"]["level"], "unknown");
        assert!(!result["report"].to_string().contains("arrêté"));
        assert_eq!(result["events"], json!([]));
    }
    let mut f = vpn(1000, "healthy");
    f["timestamp"] = json!(4600);
    assert_eq!(
        build(&f, &config(&["airvpn"]), &Value::Null)["report"]["level"],
        "unknown"
    );
}

#[test]
fn public_only_active_and_generated_phrases_never_restore_private_text() {
    let s = config(&["plex", "airvpn"]);
    let mut data = fresh("plex", "plex", 1000);
    data["plex"] = json!([{"title":"PRIVATE","position":10,"paused":true}]);
    data["status"]["PRIVATE"] = json!({"state":"fresh"});
    data["location"] = json!({"city":"PRIVATE"});
    let prior = build(&vpn(950, "stopped"), &s, &Value::Null);
    let mut prior = build(&vpn(1010, "stopped"), &s, &prior);
    prior["report"]["summary"] = json!("PRIVATE");
    let result = build(&data, &config(&["plex"]), &prior);
    assert_eq!(result["report"]["level"], "ok");
    let body = result.to_string();
    assert!(!body.contains("PRIVATE") && !body.contains("airvpn") && !body.contains("VPN"));
    assert!(body.contains("pause"));
    assert!(result["report"]["validUntil"].as_i64().unwrap() > 1000);
}

#[test]
fn group_three_plex_galleries_but_never_attribute_a_playback_failure() {
    let s = config(&["radarr", "sonarr", "deemix", "plex"]);
    let mut f = fresh("plex", "plex", 1000);
    f["plex"] = json!([]);
    for name in ["radarr", "sonarr", "deemix"] {
        f["status"][name] = json!({"state":"unavailable","attempt":995});
    }
    let v = build(&f, &s, &Value::Null);
    assert_eq!(v["report"]["incidents"].as_array().unwrap().len(), 1);
    let row = v["report"]["incidents"][0].to_string();
    for word in ["Films", "Séries", "Albums", "Plex"] {
        assert!(row.contains(word), "{word}");
    }
    assert_eq!(v["report"]["verified"][0]["module"], "plex");
    assert_eq!(v["report"]["level"], "unknown");
}

#[test]
fn a_synchronised_array_without_smart_is_incomplete() {
    let s = config(&["raid"]);
    let mut f = fresh("raid", "raid", 1500);
    f["raid"] = json!("healthy");
    f["disks"] = json!([{"state":"sync","slot":1,"ok":null}]);
    let v = build(&f, &s, &Value::Null);
    assert_eq!(v["report"]["level"], "unknown");
    assert!(v["report"].to_string().contains("synchronisé"));
    assert!(v["report"].to_string().contains("SMART"));
    f["disks"][0]["ok"] = json!(true);
    assert_eq!(build(&f, &s, &v)["report"]["level"], "ok");
}

#[test]
fn cpu_spike_and_sustained_load_use_distinct_evidence_and_custom_thresholds() {
    let mut s = config(&["cpu"]);
    s.alertes.seuils.push(Threshold {
        mesure: Metric::Cpu,
        avertissement: 65,
        critique: 78,
    });
    let mut f = fresh("cpu", "system", 3000);
    f["system"] = json!({"cpu":20,"history":[[2940,81,null],[2970,20,null],[3000,20,null]]});
    let result = build(&f, &s, &Value::Null);
    assert_eq!(result["report"]["level"], "ok");
    assert!(result["report"]["resources"].to_string().contains("pointe"));
    f["system"] = json!({"cpu":81,"history":[[2940,81,null],[2970,80,null],[3000,81,null]]});
    let high = build(&f, &s, &Value::Null);
    assert_eq!(high["report"]["level"], "critical");
    assert_eq!(high["events"][0]["since"], 2940);
    assert_ne!(high["revision"], result["revision"]);
    f["system"]["history"] = json!([[100, 99, null], [3000, 81, null]]);
    assert_ne!(build(&f, &s, &Value::Null)["report"]["level"], "critical");
}

#[test]
fn ram_and_space_comparisons_require_actual_samples() {
    let now = 2_000_000;
    let s = config(&["ram", "storage"]);
    let mut f = fresh("ram", "system", now);
    f["status"]["storage"] = f["status"]["ram"].clone();
    f["observed"]["storage"] = json!(now);
    f["system"] = json!({"ram":50});
    f["storage"] = json!({"root":{"total":100,"used":40,"free":60,"percent":40},"shared":true});
    f["history"] = json!({"ram":[[now-86400*3,50],[now-86400*2,51],[now-86400,49]]});
    let report = build(&f, &s, &Value::Null);
    let text = report["report"]["resources"].to_string();
    assert!(
        text.contains("stable") && text.contains("historique insuffisant"),
        "{text}"
    );
    f["history"] = json!({"ram":[[now-86400*3,28],[now-86400*2,35],[now-86400,45]],
        "local_free":[[now-86400*7,73],[now-86400,61]]});
    let text = build(&f, &s, &Value::Null)["report"]["resources"].to_string();
    assert!(
        text.contains("hausse") && text.contains("13 Gio") && text.contains("sept jours"),
        "{text}"
    );
}

#[test]
fn two_confirmed_incidents_have_distinct_events_and_only_selected_facts() {
    let s = config(&["freebox-delta", "airvpn"]);
    let frame = |at| {
        let mut f = vpn(at, "unhealthy");
        f["status"]["freebox-delta"] = f["status"]["airvpn"].clone();
        f["observed"]["freebox"] = json!(at);
        f["freebox"] = json!({"online":false});
        f
    };
    let first = build(&frame(1200), &s, &Value::Null);
    let second = build(&frame(1260), &s, &first);
    assert_eq!(second["events"].as_array().unwrap().len(), 2);
    assert_ne!(second["events"][0]["code"], second["events"][1]["code"]);
    let facts = second["facts"].as_array().unwrap();
    assert_eq!(facts.len(), 2);
    for (i, f) in facts.iter().enumerate() {
        assert_eq!(f["index"], i);
        assert_eq!(f["section"], "incidents");
        assert_eq!(f.as_object().unwrap().len(), 4);
        assert_eq!(f["level"], "critical");
    }
    let unchanged = build(&frame(1280), &s, &second);
    assert_eq!(unchanged["revision"], second["revision"]);
    assert_eq!(unchanged["events"], json!([]));
}

#[test]
fn empty_scope_and_a_stale_success_are_never_green() {
    let s = config(&["weather"]);
    for f in [
        json!({"timestamp":100}),
        json!({"timestamp":100,
        "status":{"weather":{"state":"fresh","lastSuccess":90}},
        "observed":{"weather":90},"stale":{"weather":80}}),
    ] {
        let v = build(&f, &s, &Value::Null);
        assert_eq!(v["report"]["level"], "unknown");
        assert!(v["report"]["verified"].as_array().unwrap().is_empty());
    }
}

#[test]
fn bounded_facts_exclude_all_raw_titles_and_identifiers() {
    let ids = [
        "cpu",
        "ram",
        "raid",
        "storage",
        "freebox-delta",
        "plex",
        "seerr",
        "dockhand",
        "airvpn",
        "weather",
        "tautulli",
        "bookorbit",
        "releases",
        "dsm",
        "c411",
        "myelectricaldata",
    ];
    let mut f = json!({"timestamp":2000,"status":{}});
    for id in ids {
        f["status"][id] = json!({"state":"unavailable","reason":"PRIVATE","title":"PRIVATE"});
    }
    let r = build(&f, &config(&ids), &Value::Null);
    let facts = r["facts"].as_array().unwrap();
    assert!(!facts.is_empty() && facts.len() <= 12);
    assert!(!r.to_string().contains("PRIVATE"));
    assert_eq!(r["report"]["level"], "unknown");
}

#[test]
fn unknown_smart_after_a_restart_neither_resolves_nor_forgets_a_confirmed_fault() {
    let s = config(&["raid"]);
    let raid = |at, good| {
        let mut f = fresh("raid", "raid", at);
        f["raid"] = json!("healthy");
        f["disks"] = json!([{"slot":1,"state":"sync","ok":good}]);
        f
    };
    let first = build(&raid(1200, false), &s, &Value::Null);
    let active = build(&raid(1260, false), &s, &first);
    assert_eq!(active["events"][0]["code"], "smart");
    let gap = json!({"timestamp":1290,"status":{"raid":{"state":"waiting"}}});
    let restart = build(&gap, &s, &active);
    assert_eq!(restart["events"], json!([]));
    assert!(!restart["report"].to_string().contains("SMART"));
    let resumed = build(&raid(1300, false), &s, &restart);
    assert_eq!(resumed["report"]["level"], "critical");
    assert_eq!(resumed["events"], json!([]));
    assert_eq!(resumed["report"]["incidents"][0]["since"], 1200);
    let observing = build(&raid(1350, true), &s, &resumed);
    assert_eq!(observing["events"], json!([]));
    let recovered = build(&raid(1410, true), &s, &observing);
    assert_eq!(recovered["events"][0]["kind"], "recovery");
}

#[test]
fn changing_an_unrelated_threshold_does_not_cancel_a_confirmed_tunnel_alert() {
    let mut s = config(&["airvpn", "cpu"]);
    let first = build(&vpn(2300, "stopped"), &s, &Value::Null);
    let second = build(&vpn(2360, "stopped"), &s, &first);
    s.alertes.seuils.push(Threshold {
        mesure: Metric::Cpu,
        avertissement: 72,
        critique: 93,
    });
    let unchanged = build(&vpn(2390, "stopped"), &s, &second);
    assert_eq!(unchanged["report"]["level"], "critical");
    assert_eq!(unchanged["events"], json!([]));
    assert_eq!(unchanged["revision"], second["revision"]);
    let removed = build(&vpn(2400, "stopped"), &config(&["cpu"]), &unchanged);
    assert_eq!(removed["memory"], json!({}));
    assert_ne!(removed["revision"], second["revision"]);
}

#[test]
fn configuration_changes_dont_turn_a_reclassified_measurement_into_a_recovery() {
    let mut s = config(&["ram"]);
    let mut f = fresh("ram", "system", 10_000);
    f["system"] = json!({"ram":92,"history":[[9940,null,92],[9970,null,93],[10000,null,92]]});
    let first = build(&f, &s, &Value::Null);
    assert_eq!(first["report"]["level"], "critical");
    s.alertes.seuils.push(Threshold {
        mesure: Metric::Ram,
        avertissement: 94,
        critique: 98,
    });
    let next = build(&f, &s, &first);
    assert_eq!(next["report"]["level"], "ok");
    assert_eq!(next["events"], json!([]));
    assert_eq!(next["report"]["recoveries"], json!([]));
}

#[test]
fn real_collector_minimums_prevent_a_false_expiry() {
    let mut s = config(&["weather"]);
    s.collectes.insert("weather".to_owned(), 1);
    let mut f = fresh("weather", "weather", 300);
    f["timestamp"] = json!(900);
    f["weatherRevision"] = json!("aaaabbbbccccddddeeee");
    let result = build(&f, &s, &Value::Null);
    assert_eq!(result["report"]["level"], "ok");
    assert!(result["report"]["validUntil"].as_i64().unwrap() > 900);
}

#[test]
fn thresholds_are_applied_only_to_an_actual_displayable_volume() {
    let s = config(&["storage"]);
    let mut f = fresh("storage", "storage", 1500);
    f["storage"] = json!({"root":{"total":100,"used":98,"free":40,"percent":98},"shared":true});
    let report = build(&f, &s, &Value::Null);
    assert_eq!(report["report"]["level"], "unknown");
    assert!(!report["report"].to_string().contains("98 %"));
}

#[test]
fn memory_trends_are_significant_but_small_live_fluctuations_are_not() {
    let now = 2_000_000;
    let mut f = fresh("ram", "system", now);
    let s = config(&["ram"]);
    f["system"] = json!({"ram":51,"history":[[now-600,null,52],[now-400,null,51],[now-200,null,50],[now,null,51]]});
    let stable = build(&f, &s, &Value::Null);
    assert!(stable["report"]["resources"].to_string().contains("stable"));
    f["system"]["ram"] = json!(52);
    let similar = build(&f, &s, &stable);
    assert_eq!(similar["revision"], stable["revision"]);
    f["system"]["history"] = json!([
        [now - 600, null, 29],
        [now - 400, null, 35],
        [now - 200, null, 46],
        [now, null, 52]
    ]);
    let rising = build(&f, &s, &similar);
    assert!(rising["report"]["resources"].to_string().contains("hausse"));
    assert_ne!(rising["revision"], stable["revision"]);
}

#[test]
fn a_normal_report_gives_specific_information_even_without_incidents() {
    let result = build(&vpn(5200, "healthy"), &config(&["airvpn"]), &Value::Null);
    assert_eq!(result["report"]["level"], "ok");
    assert!(
        result["report"]["summary"]
            .as_str()
            .unwrap()
            .contains("tunnel VPN")
    );
}

#[test]
fn measured_network_and_energy_are_distinct_from_estimated_transfer_duration() {
    let s = config(&["freebox-delta", "c411", "myelectricaldata"]);
    let f = json!({"timestamp":1_800_000_000,"status":{"freebox-delta":{"state":"fresh"},
        "c411":{"state":"fresh"},"myelectricaldata":{"state":"fresh"}},
        "observed":{"freebox":1_800_000_000,"downloads":1_800_000_000,"myelectricaldata":1_800_000_000},
        "freebox":{"online":true,"down":1_250_000,"up":1_000},
        "downloads":[{"stalled":false,"eta":481,"speed":300,"name":"PRIVATE"}],
        "myelectricaldata":{"end":"2027-01-13","days":[1000,1000,1000,1000,1000,1000,1000],"previous":9000}});
    let generated = build(&f, &s, &Value::Null);
    let r = generated["report"].to_string();
    for phrase in [
        "10 Mbit/s",
        "moins de 0,1 Mbit/s",
        "7 kWh",
        "9 kWh",
        "estimée",
        "9 minutes",
    ] {
        assert!(r.contains(phrase), "{phrase}");
    }
    assert!(!generated.to_string().contains("PRIVATE"));
}

#[test]
fn a_old_thermal_sample_must_not_generate_a_current_alarm() {
    let s = config(&["cpu"]);
    let mut f = fresh("cpu", "system", 10_000);
    f["system"] = json!({"cpu":12,"temp":99,"temperatures":[[5000,99]]});
    let r = build(&f, &s, &Value::Null);
    assert_eq!(r["report"]["level"], "unknown");
    assert!(r["events"].as_array().unwrap().is_empty());
    assert!(!r["report"].to_string().contains("99 °C"));
}

#[test]
fn a_single_peak_followed_by_a_normal_sample_does_not_imply_stable_load() {
    let s = config(&["cpu"]);
    let mut f = fresh("cpu", "system", 1000);
    f["system"] = json!({"cpu":80,"history":[[970,81,null],[1000,80,null]]});
    let first = build(&f, &s, &Value::Null);
    assert_eq!(first["report"]["level"], "warning");
    assert_eq!(first["events"], json!([]));
    let mut g = fresh("cpu", "system", 1020);
    g["system"] = json!({"cpu":13,"history":[[970,81,null],[1000,80,null],[1020,13,null]]});
    let second = build(&g, &s, &first);
    assert_eq!(second["report"]["level"], "ok");
    assert_eq!(second["events"], json!([]));
    assert_eq!(second["report"]["recoveries"], json!([]));
}
