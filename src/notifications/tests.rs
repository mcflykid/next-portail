use super::*;
use crate::{
    report,
    settings::{Channel, Module, QuietHours},
};
use serde_json::json;
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn settings() -> Settings {
    let mut s = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
    s.modules = ["alerts", "airvpn", "freebox-delta"]
        .into_iter()
        .map(Module::new)
        .collect();
    s.alertes.confirmation_s = 30;
    s.alertes.retablissement_s = 30;
    s.alertes.regroupement_s = 10;
    s.alertes.silence_s = 0;
    s
}

fn vpn(t: i64, state: &str, s: &Settings, previous: &Value) -> Value {
    let data = json!({"timestamp":t,"vpn":state,"observed":{"vpn":t},
        "status":{"airvpn":{"state":"fresh","attempt":t,"lastSuccess":t}}});
    report::build(&data, s, previous)
}

fn confirmed(t: i64, s: &Settings) -> Value {
    let first = vpn(t - 30, "stopped", s, &Value::Null);
    let result = vpn(t, "stopped", s, &first);
    assert_eq!(result["events"][0]["kind"], "open");
    result
}

#[test]
fn browser_waits_for_confirmed_group_and_verified_recovery_across_restart() {
    let s = settings();
    let mut worker = Notifications::new();
    let mut last = Value::Null;
    let mut previous = Value::Null;
    for (t, status, expected) in [
        (1000, "stopped", None),
        (1030, "stopped", None),
        (1039, "stopped", None),
        (1040, "stopped", Some("critical")),
        (1050, "stopped", None),
        (1060, "unknown", None),
        (1070, "healthy", None),
        (1100, "healthy", None),
        (1110, "healthy", Some("recovery")),
        (1120, "healthy", None),
    ] {
        if t == 1039 || t == 1050 || t == 1110 {
            worker = Notifications::new();
        }
        let current = vpn(t, status, &s, &last);
        let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        if let Some(kind) = expected {
            assert_eq!(state["notice"], json!({"kind":kind,"at":t}));
        } else {
            assert_ne!(state["notice"]["at"], t);
        }
        last = current;
        previous = serde_json::from_str(&state.to_string()).unwrap();
    }
}

#[test]
fn withdrawn_or_unknown_reading_cannot_emit_a_delayed_incident_or_a_recovery() {
    let s = settings();
    let mut worker = Notifications::new();
    let current = confirmed(1000, &s);
    let pending = worker.prepare(1000, &current, &json!([]), &Value::Null, &s, true);
    let unknown = vpn(1010, "unknown", &s, &current);
    let held = worker.prepare(1010, &unknown, &json!([]), &pending, &s, true);
    assert!(held["notice"].is_null());
    let returned = vpn(1020, "stopped", &s, &unknown);
    let state = worker.prepare(1020, &returned, &json!([]), &held, &s, true);
    assert_eq!(state["notice"], json!({"kind":"critical","at":1020}));
    let gone = report::build(&json!({"timestamp":1030}), &s, &Value::Null);
    let state = worker.prepare(1030, &gone, &json!([]), &state, &s, true);
    assert!(state["notice"].is_null());
    let state = worker.prepare(1030, &returned, &json!([]), &pending, &s, false);
    assert!(state["notice"].is_null());
}

fn synthetic(key: &str) -> Option<String> {
    Some(
        match key {
            "NEXT_NOTIFY_WEBHOOK" | "NEXT_NOTIFY_NTFY" => "1",
            "NEXT_NOTIFY_WEBHOOK_URL" => "https://hooks.example.invalid/private-marker",
            "NEXT_NOTIFY_NTFY_URL" => "https://notify.example.invalid/private-marker",
            "NEXT_NOTIFY_NTFY_TOKEN" => "private-marker",
            _ => return None,
        }
        .to_owned(),
    )
}

fn simulation() -> (Notifications, mpsc::Receiver<Envelope>) {
    let (sender, receiver) = mpsc::channel();
    let mut worker = Notifications::new();
    worker.clock = Arc::new(|prepared| prepared);
    worker.read = synthetic;
    worker.zone = jiff::tz::TimeZone::get("Europe/Paris").unwrap();
    worker.send = Arc::new(move |item| {
        let _ = sender.send(item);
        true
    });
    (worker, receiver)
}

fn received(queue: &mpsc::Receiver<Envelope>) -> Envelope {
    queue
        .recv_timeout(Duration::from_secs(2))
        .expect("envoi simulé")
}

#[test]
fn host_volume_notices_match_the_report_without_copying_custom_names() {
    for (role, expected, host) in [
        ("root", "Volume système de l’hôte", true),
        ("home", "Volume Home de l’hôte", true),
        ("data", "Volume Data de l’hôte", true),
        ("root", "Stockage du conteneur", false),
        ("home", "Stockage du portail", false),
        ("data", "Stockage de l’hôte", false),
    ] {
        let mut s = settings();
        s.modules.push(Module::new("storage"));
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        s.alertes.avis_retablissement = true;
        if host {
            s.volumes.insert(role.to_owned(), "Alias privé".into());
        }
        let (mut worker, _) = simulation();
        let mut report = Value::Null;
        let mut delivery = Value::Null;
        for (t, pct, expected_text) in [
            (1000, 99, None),
            (1030, 99, Some("incident critique confirmé")),
            (1040, 99, None),
            (1050, 30, None),
            (1080, 30, Some("rétablissement confirmé")),
            (1090, 30, None),
        ] {
            let frame = json!({"timestamp":t,"status":{"storage":{"state":"fresh","attempt":t,"lastSuccess":t}},
                "observed":{"storage":t},"storage":{(role):{"total":100,"used":pct,"free":100-pct,"percent":pct}}});
            report = report::build(&frame, &s, &report);
            delivery = worker.prepare(t, &report, &json!([]), &delivery, &s, true);
            if let Some(text) = expected_text {
                if host {
                    assert!(report["report"].to_string().contains(expected));
                }
                assert_eq!(worker.queued.len(), 1, "{role} à {t}");
                assert_eq!(
                    worker.queued[0].text,
                    format!("Next Portail\n{expected} · {text}.")
                );
            } else {
                assert!(worker.queued.is_empty(), "{role} à {t}");
            }
        }
    }
}

#[test]
fn quiet_hours_cross_midnight_and_cover_both_occurrences_of_a_repeated_hour() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    s.alertes.plages_silencieuses = vec![QuietHours {
        debut: "23:00".into(),
        fin: "03:00".into(),
    }];
    let (mut worker, queue) = simulation();
    for (date, quiet) in [
        ("2026-10-24T20:59:59Z", false),
        ("2026-10-24T21:00:00Z", true),
        ("2026-10-25T00:30:00Z", true),
        ("2026-10-25T01:30:00Z", true),
        ("2026-10-25T02:00:00Z", false),
    ] {
        let t = date.parse::<jiff::Timestamp>().unwrap().as_second();
        let state = worker.prepare(t, &confirmed(t, &s), &json!([]), &Value::Null, &s, true);
        assert_eq!(state["notice"].is_null(), quiet, "{date}");
        assert_eq!(worker.queued.is_empty(), quiet, "{date}");
    }
    worker.dispatch();
    assert_eq!(received(&queue).channel, Channel::Ntfy);
}

#[test]
fn private_delivery_requires_both_permissions_and_never_relays_old_or_external_text() {
    let mut s = settings();
    s.alertes.regroupement_s = 0;
    let mut current = confirmed(1000, &s);
    current["events"][0]["text"] = json!("EXTERNAL @everyone https://example.invalid/");
    current["events"]
        .as_array_mut()
        .unwrap()
        .push(json!({"code":"EXTERNAL","kind":"open","level":"critical","at":1000,"since":970}));
    let (mut worker, queue) = simulation();
    let prior = json!({"notice":{"kind":"EXTERNAL","at":999},"payload":"EXTERNAL"});
    let state = worker.prepare(1000, &current, &json!([]), &prior, &s, true);
    assert!(worker.queued.is_empty());
    assert_eq!(state["notice"], json!({"kind":"critical","at":1000}));
    s.alertes.canaux = vec![
        Channel::Telegram,
        Channel::Discord,
        Channel::Smtp,
        Channel::Webhook,
    ];
    let state = worker.prepare(1000, &current, &json!([]), &prior, &s, true);
    assert!(!state.to_string().contains("private-marker"));
    assert!(!state.to_string().contains("EXTERNAL"));
    assert_eq!(worker.queued.len(), 1);
    assert!(queue.try_recv().is_err());
    worker.dispatch();
    worker.dispatch();
    let item = received(&queue);
    assert_eq!(item.channel, Channel::Webhook);
    assert!(item.text.contains("VPN"));
    assert!(!item.text.contains("EXTERNAL"));
    let (mut after, _) = simulation();
    let restarted = after.prepare(1000, &current, &json!([]), &state, &s, true);
    assert!(after.queued.is_empty());
    s.alertes.canaux.push(Channel::Ntfy);
    after.prepare(1000, &current, &json!([]), &restarted, &s, true);
    assert_eq!(after.queued.len(), 1);
    after.prepare(1000, &current, &json!([]), &restarted, &s, false);
    assert!(after.queued.is_empty());
}

#[test]
fn cancelled_commit_or_revocation_discards_uncommitted_work() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Webhook];
    s.alertes.regroupement_s = 0;
    let current = confirmed(1000, &s);
    let (mut worker, queue) = simulation();
    worker.prepare(1000, &current, &json!([]), &Value::Null, &s, true);
    assert_eq!(worker.queued.len(), 1);
    worker.read = |_| None;
    worker.prepare(1000, &current, &json!([]), &Value::Null, &s, true);
    worker.dispatch();
    assert!(worker.queued.is_empty());
    worker.read = synthetic;
    worker.prepare(1000, &current, &json!([]), &Value::Null, &s, true);
    s.alertes.canaux.clear();
    let state = worker.prepare(1000, &current, &json!([]), &Value::Null, &s, true);
    worker.dispatch();
    assert!(worker.queued.is_empty());
    assert!(queue.try_recv().is_err());
    assert!(!state.to_string().contains("webhook"));
}

#[test]
fn a_single_batch_combines_confirmed_causes_and_rechecks_after_quiet_hours() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Webhook];
    s.alertes.plages_silencieuses = vec![QuietHours {
        debut: "01:00".into(),
        fin: "01:18".into(),
    }];
    let (mut worker, queue) = simulation();
    let mut previous = Value::Null;
    let mut last = Value::Null;
    for t in [990, 1020, 1030, 1040, 1060, 1080] {
        let online = t < 1030;
        let status = json!({"state":"fresh","attempt":t,"lastSuccess":t});
        let current = report::build(
            &json!({"timestamp":t,"vpn":"stopped","freebox":{"online":online},
            "observed":{"vpn":t,"freebox":t},"status":{"airvpn":status,"freebox-delta":status}}),
            &s,
            &last,
        );
        let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        if t < 1080 {
            assert!(worker.queued.is_empty());
            assert!(state["notice"].is_null());
        } else {
            assert_eq!(state["notice"], json!({"kind":"critical","at":1080}));
            assert_eq!(worker.queued.len(), 1);
        }
        previous = state;
        last = current;
    }
    worker.dispatch();
    let item = received(&queue);
    assert_eq!(item.text.matches("VPN").count(), 1);
    assert_eq!(item.text.matches("Internet").count(), 1);
}

#[test]
fn financial_notices_remain_private_and_escalate_only_once_per_period() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    s.alertes.silence_s = 300;
    let budget = json!({"kind":"budget","provider":"openai","period":"1970-01","level":"warning",
        "unit":"microUSD","spent":850000,"limit":1000000,"measured":500000,"estimated":350000});
    let quota = json!({"kind":"quota","provider":"global","period":"1970-01-01","level":"critical",
        "unit":"requests","spent":7,"limit":7});
    let balance = json!({"kind":"balance","provider":"deepseek","level":"info","at":950,"currency":"CNY","amount":"14.27"});
    let mut notices = json!([budget, quota, balance, budget]);
    let (mut worker, queue) = simulation();
    let current = vpn(1000, "healthy", &s, &Value::Null);
    let state = worker.prepare(1000, &current, &notices, &Value::Null, &s, true);
    assert!(state["notice"].is_null());
    assert!(!state.to_string().contains("14.27"));
    assert_eq!(worker.queued.len(), 1);
    worker.dispatch();
    let item = received(&queue);
    assert_eq!(item.text.matches("OpenAI").count(), 1);
    assert!(item.text.contains("0,5") && item.text.contains("0,35"));
    assert!(item.text.contains("7") && item.text.contains("requêtes"));
    assert!(item.text.contains("14,27 CNY"));
    let (mut worker, queue) = simulation();
    let state = worker.prepare(1000, &current, &notices, &state, &s, true);
    assert!(worker.queued.is_empty());
    notices[0]["level"] = json!("critical");
    let state = worker.prepare(1000, &current, &notices, &state, &s, true);
    assert!(state["notice"].is_null());
    worker.dispatch();
    let item = received(&queue);
    assert!(item.text.contains("OpenAI"));
    assert!(!item.text.contains("CNY"));
    let (mut worker, _) = simulation();
    worker.prepare(1000, &current, &notices, &state, &s, true);
    assert!(worker.queued.is_empty());
}

#[test]
fn invalid_or_absent_private_notices_never_generate_a_diagnosis_or_recovery() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let (mut worker, _) = simulation();
    let current = vpn(100000, "healthy", &s, &Value::Null);
    let mut notices = json!([{"kind":"balance","provider":"deepseek","level":"warning","currency":"USD","amount":"-0.10","at":99999}]);
    let state = worker.prepare(100000, &current, &notices, &Value::Null, &s, true);
    assert_eq!(worker.queued.len(), 1);
    worker.prepare(100000, &current, &json!([]), &state, &s, true);
    assert!(worker.queued.is_empty());
    for (field, value) in [
        ("provider", json!("EXTERNAL")),
        ("amount", json!("EXTERNAL")),
        ("currency", json!("EXTERNAL")),
        ("amount", json!("1e7")),
        ("at", json!(100001)),
        ("at", json!(1)),
    ] {
        let old = notices[0][field].take();
        notices[0][field] = value;
        let state = worker.prepare(100000, &current, &notices, &Value::Null, &s, true);
        assert!(worker.queued.is_empty());
        assert!(!state.to_string().contains("EXTERNAL"));
        notices[0][field] = old;
    }
}

#[test]
fn a_busy_channel_cannot_block_collection_or_another_destination() {
    let mut s = settings();
    s.alertes.regroupement_s = 0;
    s.alertes.canaux = vec![Channel::Ntfy, Channel::Webhook];
    let (mut worker, _) = simulation();
    let (send, recv) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let (busy, started) = mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    worker.send = Arc::new(move |item| {
        if item.channel == Channel::Ntfy {
            busy.send(()).unwrap();
            let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(5));
        }
        let _ = send.send(item);
        true
    });
    let current = confirmed(1000, &s);
    let state = worker.prepare(1000, &current, &json!([]), &Value::Null, &s, true);
    worker.dispatch();
    assert_eq!(received(&recv).channel, Channel::Webhook);
    // Une tâche réservée dont le départ n’est pas encore engagé doit
    // être annulée quand les faits changent. Ici on vérifie l’autre cas.
    started.recv_timeout(Duration::from_secs(2)).unwrap();
    let other = confirmed(1100, &s);
    worker.prepare(1100, &other, &json!([]), &state, &s, true);
    assert!(!worker.queued.iter().any(|e| e.channel == Channel::Ntfy));
    resume.send(()).unwrap();
    assert_eq!(received(&recv).channel, Channel::Ntfy);
}

#[test]
fn confirmed_raid_degradation_between_critical_and_recovery_preserves_the_episode() {
    let mut s = settings();
    s.modules.push(Module::new("raid"));
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let (mut worker, _) = simulation();
    let mut last = Value::Null;
    let mut previous = Value::Null;
    for (t, status, expected) in [
        (1000, "offline", None),
        (1030, "offline", Some("critical")),
        (1060, "busy", None),
        (1090, "busy", None),
        (1120, "healthy", None),
        (1150, "healthy", Some("recovery")),
    ] {
        let current = report::build(
            &json!({"timestamp":t,"raid":status,"observed":{"raid":t},
            "status":{"raid":{"state":"fresh","attempt":t,"lastSuccess":t}}}),
            &s,
            &last,
        );
        let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        assert_eq!(state["notice"]["kind"].as_str(), expected, "{t}");
        assert_eq!(worker.queued.len(), usize::from(expected.is_some()), "{t}");
        previous = state;
        last = current;
    }
}

#[test]
fn repeat_silence_survives_the_next_confirmation_but_allows_verified_recovery() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    s.alertes.silence_s = 200;
    let (mut worker, _) = simulation();
    let mut last = Value::Null;
    let mut previous = Value::Null;
    for (t, status, expected) in [
        (970, "stopped", None),
        (1000, "stopped", Some("critical")),
        (1020, "healthy", None),
        (1050, "healthy", Some("recovery")),
        (1080, "stopped", None),
        (1110, "stopped", None),
        (1160, "stopped", None),
        (1199, "stopped", None),
        (1200, "stopped", Some("critical")),
    ] {
        let current = vpn(t, status, &s, &last);
        let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        assert_eq!(worker.queued.len(), usize::from(expected.is_some()), "{t}");
        assert_eq!(state["notice"]["kind"].as_str(), expected, "{t}");
        previous = state;
        last = current;
    }
}

#[test]
fn successive_balance_measurements_refresh_the_amount_without_deferring_the_batch_forever() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Webhook];
    s.alertes.regroupement_s = 180;
    let (mut worker, queue) = simulation();
    let mut previous = Value::Null;
    for t in [1000, 1060, 1120, 1180] {
        let notices = json!([{"kind":"balance","provider":"deepseek","level":"info","at":t,
            "currency":"USD","amount":t.to_string()}]);
        let current = vpn(t, "healthy", &s, &Value::Null);
        previous = worker.prepare(t, &current, &notices, &previous, &s, true);
        assert!(previous["notice"].is_null());
        assert_eq!(worker.queued.len(), usize::from(t == 1180), "{t}");
    }
    worker.dispatch();
    let item = received(&queue);
    assert!(item.text.contains("1180 USD"));
    assert!(!item.text.contains("1000"));
}

#[test]
fn expired_browser_notice_disappears_even_during_an_uninterrupted_outage() {
    let mut s = settings();
    s.alertes.regroupement_s = 0;
    let mut worker = Notifications::new();
    let mut previous = Value::Null;
    let mut last = Value::Null;
    for t in [970, 1000, 1040, 1089, 1090, 1100] {
        let current = vpn(t, "stopped", &s, &last);
        previous = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        if (1000..1090).contains(&t) {
            assert_eq!(previous["notice"], json!({"kind":"critical","at":1000}));
        } else {
            assert!(previous["notice"].is_null());
        }
        last = current;
    }
}

#[test]
fn contradictory_amounts_or_expired_periods_never_trigger_private_warnings() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let current = vpn(1000, "healthy", &s, &Value::Null);
    let (mut worker, _) = simulation();
    let valid = json!({"kind":"budget","unit":"microUSD","provider":"global","level":"warning",
        "period":"1970-01","spent":8,"measured":8,"estimated":0,"limit":10});
    for (field, value) in [
        ("limit", json!(0)),
        ("limit", json!(11)),
        ("limit", json!(8)),
        ("estimated", json!(10)),
        ("period", json!("1969-12")),
        ("unit", json!("requests")),
        ("provider", json!("not-an-api")),
    ] {
        let mut modified = valid.clone();
        modified[field] = value;
        worker.prepare(1000, &current, &json!([modified]), &Value::Null, &s, true);
        assert!(worker.queued.is_empty(), "{field}");
    }
}

#[test]
fn opting_out_of_recovery_cancels_both_notices_even_mid_group_without_replay() {
    for (disabled, grouping) in [(1060, 0), (1060, 10), (1070, 10)] {
        let mut s = settings();
        assert!(s.alertes.avis_retablissement);
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = grouping;
        let (mut worker, _) = simulation();
        let mut previous = Value::Null;
        let mut last = Value::Null;
        for t in [970, 1000, 1010, 1030, 1060, 1070, 1080, 1100] {
            s.alertes.avis_retablissement = t != disabled;
            let current = vpn(t, if t < 1030 { "stopped" } else { "healthy" }, &s, &last);
            previous = worker.prepare(t, &current, &json!([]), &previous, &s, true);
            if t == 1000 + i64::from(grouping) {
                assert_eq!(previous["notice"]["kind"], "critical");
                assert_eq!(worker.queued.len(), 1);
            }
            if t >= 1060 {
                assert_eq!(current["report"]["recoveries"][0]["at"], 1060);
                assert!(
                    previous["notice"].is_null(),
                    "{disabled} / {grouping} / {t}"
                );
                assert!(worker.queued.is_empty(), "{disabled} / {grouping} / {t}");
            }
            last = current;
        }
    }
}

#[test]
fn unsettled_quota_does_not_repeat_the_same_warning_after_silence() {
    for silence in [0, 60] {
        let mut s = settings();
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        s.alertes.silence_s = silence;
        let mut previous = Value::Null;
        for (now, count, expected) in [
            (1000, 8, true),
            (1100, 0, false),
            (1110, 8, false),
            (1200, 0, false),
            (1220, 9, false),
            (1300, 10, true),
            (1350, 0, false),
            (1370, 10, false),
            (87500, 8, true),
        ] {
            let notices = if count == 0 {
                json!([])
            } else {
                json!([{"kind":"quota","provider":"global","period":if now < 86400 {"1970-01-01"} else {"1970-01-02"},
                        "level":if count==10 {"critical"}else{"warning"},
                        "unit":"requests","spent":count,"limit":10}])
            };
            let current = vpn(now, "healthy", &s, &Value::Null);
            let (mut worker, queue) = simulation();
            previous = worker.prepare(now, &current, &notices, &previous, &s, true);
            assert!(previous["notice"].is_null());
            assert_eq!(
                worker.queued.len(),
                usize::from(expected),
                "{silence} / {now}"
            );
            if expected {
                worker.dispatch();
                let item = received(&queue);
                assert!(item.text.contains(&format!("{count}/10")));
            }
        }
    }
}

fn hold_before_dispatch(worker: &mut Notifications) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (ready, barrier) = mpsc::channel();
    let (wake, wait) = mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    worker.clock = Arc::new(move |t| {
        let _ = ready.send(());
        let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(3));
        t
    });
    (barrier, wake)
}

fn finish_blocked(worker: &mut Notifications, wake: mpsc::Sender<()>) {
    wake.send(()).unwrap();
    let limit = Instant::now() + Duration::from_secs(2);
    while worker.running.values().any(|task| !task.is_finished()) {
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    }
    worker.clock = Arc::new(|t| t);
}

#[test]
fn skipped_recovery_keeps_its_explicit_cancellation_across_a_second_publication() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let (mut original, first_queue) = simulation();
    let initial = confirmed(1000, &s);
    let opened = original.prepare(1000, &initial, &json!([]), &Value::Null, &s, true);
    original.dispatch();
    assert!(received(&first_queue).text.contains("VPN"));
    let (mut worker, queue) = simulation();
    let (ready, wake) = hold_before_dispatch(&mut worker);
    let middle = vpn(1030, "healthy", &s, &initial);
    let mut previous = worker.prepare(1030, &middle, &json!([]), &opened, &s, true);
    let mut last = vpn(1060, "healthy", &s, &middle);
    previous = worker.prepare(1060, &last, &json!([]), &previous, &s, true);
    assert_eq!(worker.queued.len(), 1);
    assert!(worker.queued[0].text.contains("rétablissement"));
    worker.dispatch();
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    s.alertes.avis_retablissement = false;
    last = vpn(1061, "healthy", &s, &last);
    previous = worker.prepare(1061, &last, &json!([]), &previous, &s, true);
    assert_eq!(previous["channels"]["ntfy"]["airvpn"]["cancelled"], true);
    finish_blocked(&mut worker, wake);
    assert!(queue.try_recv().is_err());
    s.alertes.avis_retablissement = true;
    last = vpn(1062, "healthy", &s, &last);
    previous = worker.prepare(1062, &last, &json!([]), &previous, &s, true);
    assert!(worker.queued.is_empty());
    assert_eq!(previous["channels"]["ntfy"]["airvpn"]["cancelled"], true);
    assert!(previous["channels"]["ntfy"]["airvpn"]["sent"]["recovery"].is_null());
}

#[test]
fn skipped_opening_preserves_the_next_incident_but_never_sends_an_orphan_recovery() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let (mut worker, queue) = simulation();
    let (ready, wake) = hold_before_dispatch(&mut worker);
    let mut last = confirmed(1000, &s);
    let mut previous = worker.prepare(1000, &last, &json!([]), &Value::Null, &s, true);
    worker.dispatch();
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    for t in [1030, 1060, 1061] {
        let status = json!({"state":"fresh","attempt":t,"lastSuccess":t});
        last = report::build(
            &json!({"timestamp":t,"vpn":"healthy","freebox":{"online":false},
           "observed":{"vpn":t,"freebox":t},"status":{"airvpn":status,"freebox-delta":status}}),
            &s,
            &last,
        );
        previous = worker.prepare(t, &last, &json!([]), &previous, &s, true);
        if t == 1060 {
            assert_eq!(previous["channels"]["ntfy"]["freebox-delta"]["first"], 1060);
            finish_blocked(&mut worker, wake.clone());
            assert!(queue.try_recv().is_err());
        }
    }
    assert_eq!(worker.queued.len(), 1);
    assert_eq!(previous["channels"]["ntfy"]["freebox-delta"]["first"], 1060);
    worker.dispatch();
    let sent = received(&queue);
    assert!(sent.text.contains("Internet"));
    assert!(!sent.text.contains("VPN"));
}

pub(crate) fn controlled() -> (Notifications, mpsc::Receiver<()>) {
    let (sender, receiver) = mpsc::channel();
    let (mut worker, _) = simulation();
    worker.send = Arc::new(move |_| sender.send(()).is_ok());
    (worker, receiver)
}

pub(crate) fn dispatched(worker: &Notifications) -> bool {
    !worker.running.is_empty()
}

#[test]
fn revoking_permission_cancels_the_reserved_notice_before_network_start() {
    for case in [
        "channel",
        "disabled",
        "module",
        "credentials",
        "quiet",
        "recovered",
    ] {
        let mut s = settings();
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        let (mut worker, queue) = simulation();
        let (ready, barrier) = mpsc::channel();
        let (wake, wait) = mpsc::channel();
        let wait = std::sync::Mutex::new(wait);
        worker.clock = Arc::new(move |t| {
            let _ = ready.send(());
            let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(3));
            t
        });
        let current = confirmed(1030, &s);
        let state = worker.prepare(1030, &current, &json!([]), &Value::Null, &s, true);
        worker.dispatch();
        barrier.recv_timeout(Duration::from_secs(2)).unwrap();
        match case {
            "channel" => s.alertes.canaux.clear(),
            "module" => s.modules.retain(|m| m.id != "alerts"),
            "credentials" => worker.read = |_| None,
            "quiet" => {
                s.alertes.plages_silencieuses = vec![QuietHours {
                    debut: "00:00".into(),
                    fin: "23:59".into(),
                }]
            }
            _ => {}
        }
        let status = if case == "recovered" {
            "healthy"
        } else {
            "stopped"
        };
        let next = vpn(1031, status, &s, &current);
        worker.prepare(1031, &next, &json!([]), &state, &s, case != "disabled");
        wake.send(()).unwrap();
        let limit = Instant::now() + Duration::from_secs(2);
        while worker.running.values().any(|task| !task.is_finished()) {
            assert!(Instant::now() < limit);
            std::thread::yield_now();
        }
        assert!(queue.try_recv().is_err(), "{case}");
    }
}

#[test]
fn a_proven_omission_can_resume_once_on_a_new_current_measurement() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let (mut worker, queue) = simulation();
    let mut current = confirmed(1030, &s);
    current["report"]["validUntil"] = json!(1031);
    worker.clock = Arc::new(|t| t + 1);
    let mut state = worker.prepare(1030, &current, &json!([]), &Value::Null, &s, true);
    worker.dispatch();
    let limit = Instant::now() + Duration::from_secs(2);
    while worker.running.values().any(|task| !task.is_finished()) {
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    }
    assert!(queue.try_recv().is_err());
    worker.clock = Arc::new(|t| t);
    for t in [1035, 1040, 1050] {
        current = vpn(t, "stopped", &s, &current);
        state = worker.prepare(t, &current, &json!([]), &state, &s, true);
        assert_eq!(worker.queued.len(), usize::from(t == 1035));
        worker.dispatch();
        if t == 1035 {
            assert_eq!(received(&queue).channel, Channel::Ntfy);
        }
    }
    assert!(queue.try_recv().is_err());
}

#[test]
fn delayed_dispatch_rechecks_quiet_hours_and_does_not_invent_a_recovery() {
    let edge = "2026-10-24T20:59:59Z"
        .parse::<Timestamp>()
        .unwrap()
        .as_second();
    for (at, shift, expires) in [(edge, 1, false), (1000, 1, true), (1000, -1, false)] {
        let mut s = settings();
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        if at == edge {
            s.alertes.plages_silencieuses = vec![QuietHours {
                debut: "23:00".into(),
                fin: "23:01".into(),
            }];
        }
        let mut current = confirmed(at, &s);
        if expires {
            current["report"]["validUntil"] = json!(at + 1);
        }
        let (mut worker, queue) = simulation();
        worker.clock = Arc::new(move |t| t + shift);
        let mut state = worker.prepare(at, &current, &json!([]), &Value::Null, &s, true);
        assert_eq!(worker.queued.len(), 1);
        worker.dispatch();
        let limit = Instant::now() + Duration::from_secs(2);
        while worker.running.values().any(|task| !task.is_finished()) {
            assert!(Instant::now() < limit);
            std::thread::yield_now();
        }
        assert!(queue.try_recv().is_err(), "{at}, {shift}");
        worker.clock = Arc::new(|t| t);
        for t in [at + 61, at + 91] {
            current = vpn(t, "healthy", &s, &current);
            state = worker.prepare(t, &current, &json!([]), &state, &s, true);
            assert!(worker.queued.is_empty(), "retour sans départ {at} {t}");
        }
    }
}

#[test]
fn a_second_rollback_must_reach_the_latest_confirmed_reading_before_recovery() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    for collection in [false, true] {
        let mut last = Value::Null;
        let mut previous = Value::Null;
        let mut openings = vec![];
        let mut returns = vec![];
        for (index, t) in [
            1000, 1030, 1040, 1005, 1035, 1045, 1095, 1140, 1060, 1090, 1141, 1171, 1201,
        ]
        .into_iter()
        .enumerate()
        {
            let (mut worker, _) = simulation();
            let current = if index >= 8 {
                vpn(t, "healthy", &s, &last)
            } else if collection {
                report::build(
                    &json!({"timestamp":t,"status":{"airvpn":{"state":"unavailable","attempt":t}}}),
                    &s,
                    &last,
                )
            } else {
                vpn(t, "stopped", &s, &last)
            };
            let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
            for item in &worker.queued {
                if item.text.contains("rétablissement") {
                    returns.push(t);
                } else {
                    openings.push(t);
                }
            }
            if index < 10 {
                assert!(
                    current["report"]["recoveries"]
                        .as_array()
                        .unwrap()
                        .is_empty(),
                    "{t}"
                );
                assert!(
                    current["report"]["incidents"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|row| row["since"].as_i64().is_none_or(|d| d <= t))
                );
            }
            previous = state;
            last = current;
        }
        assert_eq!(openings, [1030], "{collection}");
        assert_eq!(returns.len(), 1, "{collection}");
        assert_eq!(returns[0], if collection { 1171 } else { 1141 });
    }
}

#[test]
fn one_collection_outage_has_one_private_notice_and_exactly_one_return() {
    for modules in [
        &["radarr", "sonarr", "deemix"][..],
        &["sonarr"],
        &["airvpn"],
    ] {
        let mut s = settings();
        s.modules = modules
            .iter()
            .copied()
            .chain(["alerts"])
            .map(Module::new)
            .collect();
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        let mut last = Value::Null;
        let mut previous = Value::Null;
        for t in [1000, 1030, 1060, 1090, 1120, 1150] {
            let (mut worker, _) = simulation();
            let failed = t < 1090;
            let mut input = json!({"timestamp":t});
            for id in modules {
                input["status"][*id] = if failed {
                    json!({"state":"unavailable","attempt":t})
                } else {
                    json!({"state":"fresh","attempt":t,"lastSuccess":t})
                };
            }
            if !failed && modules.contains(&"airvpn") {
                input["vpn"] = json!("healthy");
                input["observed"]["vpn"] = json!(t);
            }
            let current = report::build(&input, &s, &last);
            let next = worker.prepare(t, &current, &json!([]), &previous, &s, true);
            let expected = matches!(t, 1030 | 1120);
            assert_eq!(
                worker.queued.len(),
                usize::from(expected),
                "{modules:?} {t}"
            );
            if let Some(item) = worker.queued.first() {
                assert_eq!(item.text.lines().count(), 2);
                assert!(item.text.contains("Collecte des"));
                assert_eq!(item.text.contains("rétablissement"), t == 1120);
            }
            if failed {
                assert_eq!(current["report"]["level"], "unknown");
            }
            assert!(
                next["notice"].is_null(),
                "aucune alerte critique publique n'a précédé ce retour"
            );
            previous = next;
            last = current;
        }
    }
}

#[test]
fn a_rewound_healthy_sample_requires_catchup_before_the_next_episode() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let mut previous = Value::Null;
    let mut last = Value::Null;
    for (t, status, expected) in [
        (1000, "stopped", None),
        (1030, "stopped", Some("critical")),
        (1040, "stopped", None),
        (940, "unknown", None),
        (950, "healthy", None),
        (980, "healthy", None),
        (1010, "healthy", None),
        (1041, "healthy", Some("recovery")),
        (1050, "stopped", None),
        (1080, "stopped", Some("critical")),
    ] {
        let (mut worker, _) = simulation();
        let current = vpn(t, status, &s, &last);
        let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        assert_eq!(worker.queued.len(), usize::from(expected.is_some()), "{t}");
        if let Some(kind) = expected {
            assert_eq!(state["notice"], json!({"kind":kind,"at":t}));
        } else if t < 1040 {
            assert!(
                current["report"]["recoveries"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
        }
        previous = state;
        last = current;
    }
}

#[test]
fn a_partially_rewound_episode_has_one_notification_and_one_return() {
    for rewind in [990, 1005] {
        let mut s = settings();
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        s.alertes.silence_s = 0;
        let mut last = Value::Null;
        let mut state = Value::Null;
        for t in [
            1000,
            1030,
            1040,
            rewind,
            rewind + 30,
            1045,
            1095,
            1110,
            1140,
        ] {
            let (mut worker, _) = simulation();
            let status = if t < 1110 { "stopped" } else { "healthy" };
            let current = vpn(t, status, &s, &last);
            let next = worker.prepare(t, &current, &json!([]), &state, &s, true);
            let expected = match t {
                1030 => Some("critical"),
                1140 => Some("recovery"),
                _ => None,
            };
            assert_eq!(
                worker.queued.len(),
                usize::from(expected.is_some()),
                "{rewind} {t}"
            );
            if let Some(kind) = expected {
                assert_eq!(next["notice"], json!({"kind":kind,"at":t}));
            } else {
                assert_ne!(next["notice"]["at"], t);
            }
            if t == rewind {
                assert_ne!(current["report"]["level"], "critical");
                assert!(
                    current["report"]["incidents"][0]["since"]
                        .as_i64()
                        .is_none_or(|v| v <= t)
                );
            }
            state = next;
            last = current;
        }
    }
}

#[test]
fn confirmation_during_clock_rollback_waits_until_catchup_and_is_rechecked() {
    for still_active in [true, false] {
        let mut s = settings();
        s.alertes.canaux = vec![Channel::Ntfy];
        s.alertes.regroupement_s = 0;
        s.alertes.silence_s = 200;
        let mut last = Value::Null;
        let mut state = Value::Null;
        let after = if still_active { "stopped" } else { "healthy" };
        for (t, status) in [
            (1030, "healthy"),
            (990, "stopped"),
            (1020, "stopped"),
            (1040, after),
            (1070, after),
        ] {
            let (mut worker, _) = simulation();
            let current = vpn(t, status, &s, &last);
            let next = worker.prepare(t, &current, &json!([]), &state, &s, true);
            let expected = still_active && t == 1040;
            assert_eq!(worker.queued.len(), usize::from(expected), "{t}");
            assert_eq!(next["notice"]["at"] == t, expected, "{t}");
            state = next;
            last = current;
        }
    }
}

#[test]
fn a_backward_clock_does_not_repeat_the_same_incident_in_any_lane() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.silence_s = 200;
    s.alertes.regroupement_s = 0;
    let mut state = Value::Null;
    let mut last = Value::Null;
    for t in [1000, 1030, 990, 1020, 1040, 1060] {
        let (mut worker, _) = simulation();
        let current = vpn(t, "stopped", &s, &last);
        let next = worker.prepare(t, &current, &json!([]), &state, &s, true);
        assert_eq!(worker.queued.len(), usize::from(t == 1030), "{t}");
        assert_eq!(next["notice"]["at"] == t, t == 1030, "{t}");
        if t < 1030 {
            assert!(next["notice"].is_null());
        }
        state = next;
        last = current;
    }
}

#[test]
fn muting_recovery_does_not_cancel_the_previous_critical_silence() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.avis_retablissement = false;
    s.alertes.regroupement_s = 0;
    s.alertes.silence_s = 200;
    let (mut worker, _) = simulation();
    let mut previous = Value::Null;
    let mut last = Value::Null;
    for t in [970, 1000, 1020, 1050, 1080, 1110, 1160, 1200] {
        let current = vpn(
            t,
            if (1020..1080).contains(&t) {
                "healthy"
            } else {
                "stopped"
            },
            &s,
            &last,
        );
        previous = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        let due = matches!(t, 1000 | 1200);
        assert_eq!(worker.queued.len(), usize::from(due), "{t}");
        assert_eq!(
            previous["notice"]["kind"].as_str(),
            due.then_some("critical"),
            "{t}"
        );
        last = current;
    }
}

fn regression_raid_path(
    path: &[(i64, &str)],
    group: u32,
) -> Vec<(i64, String, Option<String>, usize)> {
    let mut s = settings();
    s.modules.push(Module::new("raid"));
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = group;
    let (mut worker, _) = simulation();
    let mut last = Value::Null;
    let mut previous = Value::Null;
    let mut notes = Vec::new();
    for &(t, status) in path {
        let current = report::build(
            &json!({"timestamp":t,"raid":status,"observed":{"raid":t},
            "status":{"raid":{"state":"fresh","attempt":t,"lastSuccess":t}},"disks":[{"slot":1,"state":"sync","ok":true}]}),
            &s,
            &last,
        );
        let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
        notes.push((
            t,
            current["report"]["level"].as_str().unwrap().to_owned(),
            state["notice"]["kind"].as_str().map(str::to_owned),
            worker.queued.len(),
        ));
        previous = state;
        last = current;
    }
    notes
}
#[test]
fn regression_raid_critical_notice_for_new_unconfirmed_symptom() {
    let notes = regression_raid_path(
        &[(1000, "degraded"), (1030, "degraded"), (1040, "offline")],
        10,
    );
    assert_eq!(notes[2].1, "warning");
    assert!(notes[2].2.is_none() && notes[2].3 == 0, "{notes:?}");
}
#[test]
fn regression_raid_no_browser_recovery_if_preceded_by_a_new_warning() {
    let notes = regression_raid_path(
        &[
            (1000, "offline"),
            (1030, "offline"),
            (1060, "busy"),
            (1090, "busy"),
            (1120, "healthy"),
            (1150, "healthy"),
        ],
        0,
    );
    assert_eq!(notes[1].2.as_deref(), Some("critical"));
    assert_eq!(notes[5].2.as_deref(), Some("recovery"), "{notes:?}");
}
#[test]
fn regression_private_daily_quota_below_limit_must_not_claim_suspension() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    let (mut worker, _) = simulation();
    let budget = json!([{"provider":"global","kind":"quota","level":"critical",
                         "period":"1970-01-01","unit":"requests","spent":0,"limit":100}]);
    let _ = worker.prepare(1000, &Value::Null, &budget, &Value::Null, &s, true);
    assert_eq!(worker.queued.len(), 0);
}
#[test]
fn regression_disappearing_budget_must_not_erase_channel_silence() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    s.alertes.silence_s = 300;
    let (mut worker, _) = simulation();
    let mut last = Value::Null;
    let mut queued = Vec::new();
    let series = crate::providers::tests::regression_budget_lifecycle();
    assert_eq!(series[0].1[0]["level"], "critical");
    assert_eq!(series[1].1, json!([]));
    assert_eq!(series[2].1[0]["level"], "critical");
    for (now, budget) in series {
        last = worker.prepare(now, &Value::Null, &budget, &last, &s, true);
        queued.push(worker.queued.len());
    }
    assert_eq!(queued, vec![1, 0, 0]);
}

#[test]
fn a_brief_relapse_or_an_unannounced_recovery_does_not_end_the_silence() {
    let mut s = settings();
    s.alertes.canaux = vec![Channel::Ntfy];
    s.alertes.regroupement_s = 0;
    s.alertes.silence_s = 200;
    for relapse in [
        &[
            (1080, "stopped"),
            (1090, "healthy"),
            (1100, "stopped"),
            (1130, "stopped"),
        ][..],
        &[
            (1052, "stopped"),
            (1082, "stopped"),
            (1083, "healthy"),
            (1113, "healthy"),
            (1115, "stopped"),
            (1145, "stopped"),
        ][..],
    ] {
        let mut last = Value::Null;
        let mut previous = Value::Null;
        for &(t, status) in [
            (970, "stopped"),
            (1000, "stopped"),
            (1020, "healthy"),
            (1050, "healthy"),
        ]
        .iter()
        .chain(relapse)
        .chain(&[(1199, "stopped"), (1200, "stopped")])
        {
            // Le délai se conserve aussi quand le processus redémarre.
            let (mut worker, _) = simulation();
            let current = vpn(t, status, &s, &last);
            let state = worker.prepare(t, &current, &json!([]), &previous, &s, true);
            let expected = match t {
                1000 | 1200 => Some("critical"),
                1050 => Some("recovery"),
                _ => None,
            };
            assert_eq!(worker.queued.len(), usize::from(expected.is_some()), "{t}");
            assert_eq!(state["notice"]["kind"].as_str(), expected, "{t}");
            previous = serde_json::from_str(&state.to_string()).unwrap();
            last = current;
        }
    }
}
