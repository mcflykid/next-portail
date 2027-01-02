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
fn host_volume_alert_cannot_outlive_the_probe_sample() {
    let mut s = config(&["storage"]);
    s.collectes.insert("storage".into(), 300);
    let mut frame = fresh("storage", "storage", 1000);
    frame["timestamp"] = json!(1089);
    frame["storage"] = json!({"data":{"total":100,"used":98,"free":2,"percent":98}});
    s.volumes.insert("data".into(), "Data".into());
    let last = build(&frame, &s, &Value::Null);
    assert_eq!(last["report"]["validUntil"], 1090);
    assert!(last["report"].to_string().contains("Data"));
    frame["timestamp"] = json!(1090);
    let expired = build(&frame, &s, &last);
    assert_eq!(expired["report"]["level"], "unknown");
    assert!(!expired["report"].to_string().contains("98 %"));
    assert_eq!(expired["events"], json!([]));
    assert_eq!(readings::lifetime(&s, "storage"), 361);
    s.volumes.clear();
    assert_eq!(readings::valid_for(&s, "storage", 361), 361);
    assert_eq!(readings::valid_for(&s, "dsm", 361), 361);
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
        "downloads":{"count":1,"stalled":false,"eta":481,"speed":300,"name":"PRIVATE"},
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
fn probe_temperature_expires_independently_of_the_cpu_reading() {
    let mut ctx = crate::Context::network();
    ctx.appdata = Some(Default::default());
    ctx.active = Some(std::sync::Arc::new(["cpu".to_owned()].into()));
    ctx.inputs = Some(std::sync::Arc::new(
        [("PORTAL_SMART_COUNT", Ok("0".to_owned()))].into(),
    ));
    let s = config(&["cpu"]);
    ctx.settings = Some(s.clone().into());
    let observe = |now| {
        let mut frame = fresh("cpu", "system", now);
        frame["system"] = json!({"cpu":12,"temp":95,"_tempAt":1000,"temperatures":[[1000,95]]});
        let mut public = crate::public::project(&ctx, &frame);
        public["status"] = frame["status"].clone();
        public
    };
    let measured = observe(1089);
    assert_eq!(measured["system"]["temp"], 95);
    let expired = observe(1090);
    assert!(expired["system"]["temp"].is_null());
    assert!(expired["system"]["tones"]["temp"].is_null());
    assert_eq!(expired["system"]["cpu"], 12);
    assert_eq!(expired["system"]["temperatures"], json!([[1000, 95]]));
    assert_eq!(measured["system"]["tempUntil"], 1090);
    let first = build(&measured, &s, &Value::Null);
    assert_eq!(first["report"]["validUntil"], 1090);
    let second = build(&expired, &s, &first);
    assert_eq!(second["events"], json!([]));
    assert!(!second["report"].to_string().contains("95 °C"));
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

#[test]
fn missing_secondary_critical_reading_cannot_turn_green() {
    for (id, key, code) in [
        ("storage", "storage", "host_free"),
        ("cpu", "system", "temperature"),
        ("dsm", "dsm", "nas_free"),
    ] {
        let s = config(&[id]);
        let frame = |at, measured| {
            let mut p = fresh(id, key, at);
            p[key] = match id {
                "storage" => {
                    json!({"root":{"total":100,"used":40,"free":60,"percent":40},"shared":true})
                }
                "cpu" => json!({"cpu":12}),
                _ => json!({"cpu":10,"ram":10}),
            };
            if measured {
                match id {
                    "storage" => {
                        p[key]["data"] = json!({"total":100,"used":98,"free":2,"percent":98})
                    }
                    "cpu" => {
                        p[key]["temp"] = json!(95);
                        p[key]["temperatures"] = json!([[at, 95]]);
                    }
                    _ => p[key]["volume"] = json!({"total":1_000_000_000,"free":10_000_000}),
                }
            }
            p
        };
        let warning = build(&frame(1000, true), &s, &Value::Null);
        let mut result = build(&frame(1060, true), &s, &warning);
        assert_eq!(result["report"]["level"], "critical", "{id}");
        for at in [1070, 1130] {
            result = build(&frame(at, false), &s, &result);
            assert_eq!(result["report"]["level"], "unknown", "{id}");
            assert_eq!(result["report"]["incidents"][0]["module"], id);
            assert_eq!(result["memory"][code]["active"], "critical");
            assert_eq!(result["events"], json!([]));
            assert_eq!(result["report"]["recoveries"], json!([]));
            assert!(!result["report"].to_string().contains("95 °C"));
        }
        let again = build(&frame(1150, true), &s, &result);
        assert_eq!(again["events"], json!([]));
        assert_eq!(again["report"]["incidents"][0]["since"], 1000);
    }
}

#[test]
fn running_is_not_healthy_and_partial_counts_can_confirm_an_error() {
    let s = config(&["airvpn", "dockhand"]);
    let mut p = fresh("airvpn", "vpn", 1900);
    p["vpn"] = json!("starting");
    p["observed"]["maintenance"] = json!(1900);
    p["status"]["dockhand"] = json!({"state":"fresh","lastSuccess":1900});
    p["maintenance"] = json!({"total":2,"running":2,"unhealthy":0});
    let ok = build(&p, &s, &Value::Null);
    assert!(!ok["report"].to_string().contains("opérationnels"));
    assert!(
        ok["report"]["verified"][0]["text"]
            .as_str()
            .unwrap()
            .contains("exécution")
    );
    p["status"]["dockhand"]["state"] = json!("partial");
    p["maintenance"] = json!({"total":2,"running":null,"unhealthy":1});
    let partial = build(&p, &s, &ok);
    assert_eq!(partial["report"]["level"], "warning");
    assert_eq!(partial["report"]["incidents"][0]["module"], "dockhand");
    assert!(
        partial["report"]["summary"]
            .as_str()
            .unwrap()
            .contains("erreur")
    );
    p["maintenance"]["unhealthy"] = json!(0);
    assert_eq!(build(&p, &s, &partial)["report"]["level"], "unknown");
}

#[test]
fn an_observed_gap_interrupts_confirmation_even_when_the_chart_spans_it() {
    let s = config(&["cpu"]);
    let reading = |t| {
        let mut p = fresh("cpu", "system", t);
        p["system"] = json!({"cpu":99,"history":[[1000,99,null],[1060,99,null],[t,99,null]]});
        p
    };
    let mut first = reading(1000);
    first["system"]["history"] = json!([[1000, 99, null]]);
    let first = build(&first, &s, &Value::Null);
    let stale = json!({"timestamp":1030,"status":{"cpu":{"state":"stale","lastSuccess":1000}}});
    let gap = build(&stale, &s, &first);
    let resumed = build(&reading(1060), &s, &gap);
    assert_eq!(resumed["events"], json!([]));
    assert_eq!(resumed["report"]["level"], "warning");
    assert_eq!(resumed["report"]["incidents"][0]["since"], 1060);
    assert!(
        !resumed["report"]["summary"]
            .as_str()
            .unwrap()
            .contains("reste au niveau critique")
    );
    let confirmed = build(&reading(1120), &s, &resumed);
    assert_eq!(confirmed["events"][0]["since"], 1060);
    assert_eq!(confirmed["report"]["level"], "critical");
}

#[test]
fn report_uses_only_public_known_raid_operations_with_a_valid_progress() {
    let s = config(&["raid"]);
    let mut p = fresh("raid", "raid", 800);
    p["raid"] = json!("busy");
    p["disks"] = json!([{"slot":1,"state":"sync","ok":true}]);
    p["operation"] = json!({"action":"recover","percent":24.2,"device":"private-sentinel-test"});
    let text = build(&p, &s, &Value::Null)["report"].to_string();
    assert!(text.contains("24,2 %") && text.contains("reconstruction"));
    assert!(!text.contains("private-sentinel-test"));
    for op in [
        json!({"action":"recover","percent":148}),
        json!({"action":"private-sentinel-test","percent":16}),
    ] {
        p["operation"] = op;
        let text = build(&p, &s, &Value::Null)["report"].to_string();
        assert!(!text.contains("private-sentinel-test") && !text.contains('%'));
    }
}

#[test]
fn fewer_smart_or_container_checks_do_not_prove_a_recovery() {
    for (id, key) in [("raid", "raid"), ("dockhand", "maintenance")] {
        let s = config(&[id]);
        let frame = |at, count, ok| {
            let mut p = fresh(id, key, at);
            if id == "raid" {
                p[key] = json!("healthy");
                p["disks"] = if count == 1 {
                    json!([{"ok":true}])
                } else {
                    json!([{"ok":ok},{"ok":true}])
                };
            } else {
                p[key] = json!({"total":count,"running":count,"unhealthy":if ok {0} else {1}});
            }
            p
        };
        let pending = build(&frame(1000, 2, false), &s, &Value::Null);
        let mut result = build(&frame(1060, 2, false), &s, &pending);
        assert_eq!(result["events"][0]["kind"], "open");
        for at in [1090, 1150] {
            result = build(&frame(at, 1, true), &s, &result);
            assert_eq!(result["report"]["level"], "unknown", "{id}");
            assert_eq!(result["events"], json!([]));
            assert_eq!(result["report"]["recoveries"], json!([]));
        }
        let wait = build(&frame(1180, 2, true), &s, &result);
        assert_eq!(wait["events"], json!([]));
        let recovered = build(&frame(1240, 2, true), &s, &wait);
        assert_eq!(recovered["events"][0]["kind"], "recovery", "{id}");
        assert!(!recovered["report"].to_string().contains("opérationnels"));
    }
}

#[test]
fn an_undated_temperature_cannot_borrow_the_cpu_timestamp() {
    let s = config(&["cpu"]);
    for chart in [json!([]), json!([[999, 45]]), json!([[1090, 95]])] {
        let mut result = Value::Null;
        for at in [1000, 1060] {
            let mut p = fresh("cpu", "system", at);
            p["system"] = json!({"cpu":12,"temp":95,"temperatures":chart});
            result = build(&p, &s, &result);
            assert_eq!(result["report"]["level"], "unknown");
            assert_eq!(result["events"], json!([]));
        }
    }
}

#[test]
fn a_short_normal_reading_survives_chart_downsampling() {
    for id in ["cpu", "ram"] {
        let s = config(&[id]);
        let mut history = Vec::<Value>::new();
        let mut result = Value::Null;
        for (t, v) in [(1000, 98), (1030, 22), (1040, 98), (1060, 98)] {
            let mut p = fresh(id, "system", t);
            history.retain(|v| v[0].as_i64().unwrap() / 30 < t / 30);
            history.push(json!([t, v, v]));
            p["system"] = json!({(id):v,"history":history});
            result = build(&p, &s, &result);
            assert_eq!(result["events"], json!([]), "{id} {t}");
        }
        assert_eq!(result["report"]["level"], "warning");
        assert_eq!(result["report"]["incidents"][0]["since"], 1040);
    }
}

#[test]
fn the_shared_summary_covers_separate_uses_without_recomposing_on_a_new_timestamp() {
    let settings = config(&["freebox-delta", "plex", "seerr"]);
    let mut cache = Cache::default();
    let frame = |at| {
        let mut p = fresh("freebox-delta", "freebox", at);
        p["freebox"] = json!({"online":true,"down":12,"up":1});
        for (id, key) in [("plex", "plex"), ("seerr", "requests")] {
            p["observed"][key] = json!(at);
            p["status"][id] = p["status"]["freebox-delta"].clone();
        }
        p["plex"] = json!([{"paused":true,"title":"private-sentinel-test"}]);
        p["requests"] = json!({"count":1});
        p
    };
    let first = update(&frame(1500), &settings, &Value::Null, &mut cache);
    let summary = first["report"]["summary"].as_str().unwrap();
    assert!(
        summary.contains("Plex") && summary.contains("demandes"),
        "{summary}"
    );
    assert!(!summary.contains("private-sentinel-test"));
    let later = update(&frame(1505), &settings, &first, &mut cache);
    assert_eq!(later["report"]["summary"], summary);
    assert_eq!(later["report"]["updatedAt"], 1505);
    assert_eq!(cache.updated, 1500);
    let mut changed = frame(1510);
    changed["plex"] = json!([]);
    let next = update(&changed, &settings, &later, &mut cache);
    assert_ne!(next["report"]["summary"], summary);
    assert_eq!(cache.updated, 1510);
}

#[test]
fn a_first_gap_prevents_confirming_from_an_older_graph() {
    for id in ["cpu", "ram"] {
        let s = config(&[id]);
        for state in ["stale", "unavailable", "waiting"] {
            let first = json!({"timestamp":1030,"status":{(id):{"state":state,"lastSuccess":1000}},
                "stale":{"system":1000},"system":{(id):99,"history":[[1000,99,99]]}});
            let old = build(&first, &s, &Value::Null);
            assert_eq!(old["report"]["level"], "unknown");
            let mut first_real = fresh(id, "system", 1060);
            first_real["system"] = json!({(id):99,"history":[[1000,99,99],[1060,99,99]]});
            let current = build(&first_real, &s, &old);
            assert_eq!(current["events"], json!([]), "{id} {state}");
            assert_eq!(current["report"]["level"], "warning");
            assert_eq!(current["report"]["incidents"][0]["since"], 1060);
            let mut second_real = fresh(id, "system", 1120);
            second_real["system"] =
                json!({(id):99,"history":[[1000,99,99],[1060,99,99],[1120,99,99]]});
            let confirmed = build(&second_real, &s, &current);
            assert_eq!(confirmed["events"][0]["since"], 1060);
        }
    }
}

#[test]
fn another_raid_operation_never_inherits_a_degradation_start() {
    let settings = config(&["raid"]);
    let old = json!({"incidents":[{"kind":"raid","start":100,"since":200,"end":null}]});
    let mut result = migrate(&old, 1000);
    for (t, state) in [(1000, "degraded"), (1030, "busy"), (1090, "busy")] {
        let mut p = fresh("raid", "raid", t);
        p["raid"] = json!(state);
        p["disks"] = json!([{"slot":1,"state":"sync","ok":true}]);
        result = build(&p, &settings, &result);
    }
    assert_eq!(result["events"][0]["since"], 1030);
    assert_eq!(result["report"]["incidents"][0]["since"], 1030);
}

#[test]
fn two_raid_symptoms_with_the_same_level_cannot_confirm_each_other() {
    let settings = config(&["raid"]);
    for (first, second) in [("degraded", "offline"), ("warning", "busy")] {
        let read = |t, state: &str| {
            let mut p = fresh("raid", "raid", t);
            p["raid"] = json!(state);
            p["disks"] = json!([{"slot":1,"state":"sync","ok":true}]);
            p
        };
        let observed = build(&read(1000, first), &settings, &Value::Null);
        let changed = build(&read(1060, second), &settings, &observed);
        assert!(changed["events"].as_array().unwrap().is_empty());
        assert_eq!(changed["report"]["incidents"][0]["since"], 1060);
        let confirmed = build(&read(1120, second), &settings, &changed);
        assert_eq!(confirmed["events"][0]["since"], 1060);
    }
}

#[test]
fn one_transient_raid_change_must_not_erase_a_prior_incident() {
    let settings = config(&["raid"]);
    for interim in ["degraded", "busy", "offline"] {
        let mut result = Value::Null;
        for (t, state) in [
            (1000, "degraded"),
            (1060, "degraded"),
            (1090, interim),
            (1120, "healthy"),
            (1180, "healthy"),
        ] {
            let mut p = fresh("raid", "raid", t);
            p["raid"] = json!(state);
            p["disks"] = json!([{"slot":1,"state":"sync","ok":true}]);
            result = build(&p, &settings, &result);
            if t == 1060 {
                assert_eq!(result["report"]["level"], "critical");
            }
            if t == 1090 {
                assert_eq!(result["events"], json!([]));
                if interim != "degraded" {
                    assert_eq!(result["report"]["incidents"][0]["since"], 1090);
                    assert_eq!(result["report"]["level"], "warning");
                }
            }
            if t == 1120 {
                assert_eq!(result["report"]["level"], "warning", "{interim}");
                assert!(
                    result["report"]["recoveries"]
                        .as_array()
                        .unwrap()
                        .is_empty()
                );
                assert_eq!(result["report"]["incidents"][0]["since"], 1000);
            }
        }
        assert_eq!(result["events"][0]["kind"], "recovery");
        assert_eq!(result["events"][0]["since"], 1000);
    }
}

#[test]
fn the_start_of_a_raid_check_never_dates_a_reconstruction() {
    let settings = config(&["raid"]);
    let mut result = Value::Null;
    for (t, action, percent) in [
        (1000, "check", 99),
        (1060, "recover", 1),
        (1120, "recover", 9),
    ] {
        let mut p = fresh("raid", "raid", t);
        p["raid"] = json!("busy");
        p["operation"] = json!({"action":action,"percent":percent});
        p["disks"] = json!([{"slot":1,"state":"sync","ok":true}]);
        result = build(&p, &settings, &result);
        if t == 1060 {
            assert_eq!(result["report"]["incidents"][0]["since"], 1060);
            assert!(result["events"].as_array().unwrap().is_empty());
        }
    }
    assert_eq!(result["events"][0]["since"], 1060);
    assert!(
        result["report"]["incidents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("reconstruction")
    );
}

#[test]
fn monitoring_smart_and_raid_follow_independent_confirmed_cycles() {
    // Moteur pur : aucun canal externe ni transport n’est appelé.
    let settings = config(&["raid"]);
    let mut report = Value::Null;
    let mut at = 1000;
    for (raid, disks, quality, event) in [
        (
            "unknown",
            Some(json!([{"ok":false},{"ok":true}])),
            "partial",
            None,
        ),
        (
            "unknown",
            Some(json!([{"ok":false},{"ok":true}])),
            "partial",
            Some(("smart", "open")),
        ),
        (
            "unknown",
            Some(json!([{"ok":false},{"ok":true}])),
            "repeat",
            None,
        ),
        ("unknown", None, "fresh", None),
        ("unknown", Some(json!([{"ok":true}])), "partial", None),
        ("unknown", Some(json!([{"ok":true}])), "partial", None),
        (
            "unknown",
            Some(json!([{"ok":true},{"ok":true}])),
            "stale",
            None,
        ),
        (
            "unknown",
            Some(json!([{"ok":true},{"ok":true}])),
            "stale",
            None,
        ),
        (
            "degraded",
            Some(json!([{"ok":false},{"ok":true}])),
            "fresh",
            None,
        ),
        (
            "degraded",
            Some(json!([{"ok":false},{"ok":true}])),
            "fresh",
            Some(("raid", "open")),
        ),
        (
            "healthy",
            Some(json!([{"ok":false},{"ok":true}])),
            "fresh",
            None,
        ),
        (
            "healthy",
            Some(json!([{"ok":false},{"ok":true}])),
            "fresh",
            Some(("raid", "recovery")),
        ),
        (
            "unknown",
            Some(json!([{"ok":true},{"ok":true}])),
            "partial",
            None,
        ),
        (
            "unknown",
            Some(json!([{"ok":true},{"ok":true}])),
            "partial",
            Some(("smart", "recovery")),
        ),
        (
            "unknown",
            Some(json!([{"ok":true},{"ok":true}])),
            "repeat",
            None,
        ),
    ] {
        let mut frame = fresh("raid", "raid", at);
        frame["raid"] = json!(raid);
        if let Some(disks) = disks {
            frame["disks"] = disks;
        }
        frame["status"]["raid"]["state"] = json!(if quality == "repeat" {
            "partial"
        } else {
            quality
        });
        if quality == "repeat" {
            frame["observed"]["raid"] = json!(at - 60);
        }
        if quality == "stale" {
            frame["stale"]["raid"] = json!(at - 240);
        }
        report = build(&frame, &settings, &report);
        let events = report["events"].as_array().unwrap();
        if let Some((code, kind)) = event {
            assert_eq!(events.len(), 1, "{at}: {events:?}");
            assert_eq!(events[0]["code"], code, "{at}");
            assert_eq!(events[0]["kind"], kind, "{at}");
        } else {
            assert!(events.is_empty(), "{at}: {events:?}");
        }
        if at == 1060 || at == 1660 {
            assert_eq!(report["report"]["level"], "critical", "{at}");
        }
        at += 60;
    }
}

#[test]
fn sonde_one_snapshot_never_confirms_itself() {
    let settings = config(&["raid"]);
    let mut previous = Value::Null;
    for (now, checked, ok, expected) in [
        (1000, 1000, Some(false), None),
        (1060, 1000, Some(false), None),
        (2800, 2800, Some(false), Some("open")),
        (2860, 2800, Some(false), None),
        (2920, 2800, None, None),
        (4600, 4600, Some(true), None),
        (4660, 4600, Some(true), None),
        (6400, 6400, Some(true), Some("recovery")),
    ] {
        let mut frame = fresh("raid", "raid", now);
        frame["raid"] = json!("unknown");
        frame["disks"] = if ok == Some(false) {
            serde_json::from_slice::<Value>(include_bytes!("../../sonde/raid-01.json")).unwrap()["disks"]
                .as_array().unwrap().iter().map(|d|json!({"slot":d["slot"],"ok":d["state"]=="passed"})).collect()
        } else {
            json!([{"slot":1,"ok":ok}])
        };
        frame["_smartAt"] = json!(checked);
        previous = build(&frame, &settings, &previous);
        assert_eq!(
            previous["events"].as_array().unwrap().len(),
            usize::from(expected.is_some()),
            "at {now}"
        );
        if let Some(kind) = expected {
            assert_eq!(previous["events"][0]["code"], "smart");
            assert_eq!(previous["events"][0]["kind"], kind);
        }
    }
}
