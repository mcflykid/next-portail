//! Les lectures et envois sont injectés. Aucun connecteur ne doit être
//! exécuté, même pour l'essai du chemin réservé au service continu.
use super::*;
use std::{fs, sync::Arc, time::Duration};

struct Rig {
    root: tempfile::TempDir,
    ctx: Context,
    service: Runtime,
    ai: std::sync::mpsc::Receiver<()>,
    notices: std::sync::mpsc::Receiver<()>,
}

impl Rig {
    fn new(simulated: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let out = root.path().join("out");
        fs::create_dir(&data).unwrap();
        let modules = "  - {id: alerts, categorie: accueil}\n  - {id: airvpn, categorie: accueil, lien: 'https://vpn.example.invalid/'}\nraccourcis: []";
        let yaml = crate::settings::EXAMPLE
            .replace("raccourcis: []", modules)
            .replace("  confirmation_s: 120", "  confirmation_s: 30")
            .replace("  regroupement_s: 300", "  regroupement_s: 0")
            .replace("  canaux: []", "  canaux: [ntfy]");
        fs::write(data.join("config.yaml"), yaml).unwrap();
        let mut output = Output::open(&out, simulated).unwrap();
        for name in crate::engine::CORE_FILES
            .iter()
            .copied()
            .chain(["portal/modules.txt"])
        {
            let path = out.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name.as_bytes()).unwrap();
        }
        let mut ctx = if simulated {
            Context::offline()
        } else {
            Context::network()
        };
        ctx.output = out;
        let (mut service, _) = Runtime::open(&mut ctx, &mut output, &data).unwrap();
        ctx.owners = Some(Arc::new([("services", "airvpn")].into()));
        ctx.active = Some(Arc::new(["airvpn".to_owned(), "alerts".to_owned()].into()));
        let (providers, ai) = crate::providers::tests::controlled();
        let (notification_worker, notices) = crate::notifications::tests::controlled();
        service.providers = providers;
        service.notifications = notification_worker;
        Self {
            root,
            ctx,
            service,
            ai,
            notices,
        }
    }
    fn publish(&mut self, at: i64, previous: &Value, continuous: bool) -> (Result<()>, Value) {
        self.measure(at, previous, continuous, "stopped")
    }
    fn measure(
        &mut self,
        at: i64,
        previous: &Value,
        continuous: bool,
        vpn: &str,
    ) -> (Result<()>, Value) {
        let mut frame = json!({"timestamp":at,"vpn":vpn,"observed":{"vpn":at,"services":at},
            "failures":{},"stale":{},"versions":{}});
        let result = self.service.publish(
            &self.ctx,
            &Catalog::default(),
            &mut frame,
            previous,
            &[Attempt {
                source: "services",
                at,
                success: Some(at),
            }],
            continuous,
        );
        (result, frame)
    }
    fn public(&self) -> Value {
        let body = fs::read(self.ctx.output.join("current/cadrans.json")).unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        for marker in [
            "private-marker",
            "valeur-fictive",
            "_providers",
            "_notifications",
            "_report",
            "_coverage",
            "postponed",
        ] {
            assert!(!text.contains(marker));
        }
        serde_json::from_slice(&body).unwrap()
    }
    fn assert_idle(&self) {
        assert!(!crate::providers::tests::dispatched(
            &self.service.providers
        ));
        assert!(!crate::notifications::tests::dispatched(
            &self.service.notifications
        ));
        assert!(self.ai.try_recv().is_err());
        assert!(self.notices.try_recv().is_err());
    }
}

#[test]
fn continuous_service_dispatches_after_both_commits_only() {
    for case in ["success", "database", "publication", "demo"] {
        let mut rig = Rig::new(case == "demo");
        let (result, first) = rig.publish(1000, &json!({}), true);
        result.unwrap();
        rig.assert_idle();
        let prior = rig.public();
        assert_ne!(prior["alerts"]["level"], "critical");
        match case {
            "database" => fs::rename(
                rig.root.path().join("data/.portal.lock"),
                rig.root.path().join("moved"),
            )
            .unwrap(),
            "publication" => fs::rename(
                rig.ctx.output.join("portal/modules.txt"),
                rig.ctx.output.join("moved"),
            )
            .unwrap(),
            _ => {}
        }
        let (result, confirmed) = rig.publish(1030, &first, true);
        assert_eq!(
            confirmed["_report"]["memory"]["airvpn"]["active"], "critical",
            "{case}"
        );
        if case != "demo" {
            assert_eq!(
                confirmed["_providers"]["accounting"]["pending"], true,
                "{case}"
            );
            assert_eq!(
                confirmed["_notifications"]["channels"]["ntfy"]["airvpn"]["sent"]["critical"],
                json!([1000, 1030])
            );
        }
        if matches!(case, "database" | "publication") {
            assert!(result.is_err());
            assert_eq!(rig.public(), prior);
            if case == "publication" {
                assert_eq!(
                    rig.service.state.restore_with(|_, _| Ok(())).unwrap(),
                    Some(confirmed.clone())
                );
            }
        } else {
            result.unwrap();
            assert_eq!(rig.public()["alerts"]["level"], "critical");
        }
        if case == "success" {
            rig.ai.recv_timeout(Duration::from_secs(2)).unwrap();
            rig.notices.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(rig.public()["alerts"]["notice"]["kind"], "critical");
            assert_eq!(
                rig.service.state.restore_with(|_, _| Ok(())).unwrap(),
                Some(confirmed)
            );
        } else {
            rig.assert_idle();
        }
    }
}

#[test]
fn one_shot_confirms_public_facts_without_private_side_effects() {
    let mut rig = Rig::new(false);
    let (result, first) = rig.publish(1000, &json!({}), false);
    result.unwrap();
    let (result, confirmed) = rig.publish(1030, &first, false);
    result.unwrap();
    let public = rig.public();
    assert_eq!(public["alerts"]["level"], "critical");
    rig.assert_idle();
    assert!(public["alerts"]["notice"].is_null());
    assert!(confirmed["_providers"].is_null());
    assert!(confirmed["_notifications"].is_null());
}

#[test]
fn one_shot_preserves_both_existing_private_ledgers_on_a_restart() {
    let mut rig = Rig::new(false);
    let (result, first) = rig.publish(1000, &json!({}), true);
    result.unwrap();
    let (result, confirmed) = rig.publish(1030, &first, true);
    result.unwrap();
    rig.ai.recv_timeout(Duration::from_secs(2)).unwrap();
    rig.notices.recv_timeout(Duration::from_secs(2)).unwrap();
    let mut next = Rig::new(false);
    let (result, point) = next.publish(1040, &confirmed, false);
    result.unwrap();
    next.assert_idle();
    assert_eq!(point["_providers"], confirmed["_providers"]);
    assert_eq!(point["_notifications"], confirmed["_notifications"]);
    assert!(next.public()["alerts"]["notice"].is_null());
}

#[test]
fn continuous_service_claims_a_still_verified_one_shot_transition_once() {
    for case in [
        "recovery",
        "opening",
        "stale_first",
        "closed_without_start",
        "already_notified",
    ] {
        let mut previous = Value::Null;
        let mut point = Rig::new(false);
        for at in [1000, 1030] {
            let service = matches!(case, "recovery" | "already_notified");
            let (result, next) = point.publish(at, &previous, service);
            result.unwrap();
            previous = next;
            if at == 1030 && service {
                point.notices.recv_timeout(Duration::from_secs(2)).unwrap();
                point.ai.recv_timeout(Duration::from_secs(2)).unwrap();
            } else {
                point.assert_idle();
            }
        }
        let stopped = matches!(case, "opening" | "already_notified" | "stale_first");
        let vpn = if stopped { "stopped" } else { "healthy" };
        for at in [1040, 1100, 1160, 1170] {
            let mut once = Rig::new(false);
            let (result, next) = once.measure(at, &previous, false, vpn);
            result.unwrap();
            once.assert_idle();
            assert!(once.public()["alerts"]["notice"].is_null());
            assert_eq!(next["_notifications"], previous["_notifications"]);
            assert_eq!(next["_providers"], previous["_providers"]);
            previous = next;
        }
        if case == "stale_first" {
            let mut waking = Rig::new(false);
            let (result, next) = waking.measure(1175, &previous, true, "unknown");
            result.unwrap();
            assert!(waking.public()["alerts"]["notice"].is_null());
            waking.assert_idle();
            previous = next;
        }
        for at in [1180, 1190] {
            let mut service = Rig::new(false);
            let (result, next) = service.measure(at, &previous, true, vpn);
            result.unwrap();
            if at == 1180 && matches!(case, "opening" | "recovery" | "stale_first") {
                let kind = if stopped { "critical" } else { "recovery" };
                assert_eq!(
                    service.public()["alerts"]["notice"],
                    json!({"kind":kind,"at":at}),
                    "{case}"
                );
                service
                    .notices
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap();
            } else {
                assert!(
                    !crate::notifications::tests::dispatched(&service.service.notifications),
                    "{case} à {at}"
                );
            }
            previous = next;
        }
    }
}

fn with_migrated_alerts() -> Rig {
    let mut rig = Rig::new(false);
    load_migrated_alerts(&mut rig);
    rig
}

fn load_migrated_alerts(rig: &mut Rig) {
    let path = rig.root.path().join("data/config.yaml");
    let hidden = fs::read_to_string(&path)
        .unwrap()
        .replace("id: alerts,", "id: alerts, afficher: false,");
    let result = crate::appdata::migration::prepare(hidden.as_bytes()).unwrap();
    fs::write(&path, result.candidate).unwrap();
    assert!(rig.service.config.reload());
}

#[test]
fn migrated_hidden_alerts_keep_a_local_report_without_sending_or_postponing() {
    for continuous in [true, false] {
        let mut rig = with_migrated_alerts();
        let (result, first) = rig.publish(1000, &json!({}), continuous);
        result.unwrap();
        rig.assert_idle();
        let (result, confirmed) = rig.publish(1030, &first, continuous);
        result.unwrap();
        assert_eq!(rig.public()["alerts"]["level"], "critical");
        assert!(rig.public()["alerts"]["notice"].is_null());
        rig.assert_idle();
        assert_ne!(confirmed["_providers"]["accounting"]["pending"], true);
        assert!(confirmed["_notifications"].is_null());
        assert!(confirmed["_report"]["postponed"].is_null());
    }
}

#[test]
fn migrated_hidden_alerts_never_resume_a_deferred_notice_or_an_old_booking() {
    let mut once = Rig::new(false);
    let mut previous = Value::Null;
    for at in [1000, 1030] {
        let (result, next) = once.publish(at, &previous, false);
        result.unwrap();
        once.assert_idle();
        previous = next;
    }
    assert!(previous["_report"]["postponed"].is_object());
    let mut prior = Rig::new(false);
    let (result, started) = prior.publish(1000, &Value::Null, true);
    result.unwrap();
    let (result, booked) = prior.publish(1030, &started, true);
    result.unwrap();
    prior.ai.recv_timeout(Duration::from_secs(2)).unwrap();
    prior.notices.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(booked["_providers"]["accounting"]["pending"], true);
    assert!(booked["_notifications"].is_object());
    previous["_providers"] = booked["_providers"].clone();
    previous["_notifications"] = booked["_notifications"].clone();
    for continuous in [false, true] {
        let mut rig = with_migrated_alerts();
        let (result, next) = rig.publish(1060, &previous, continuous);
        result.unwrap();
        rig.assert_idle();
        assert!(next["_report"]["postponed"].is_null());
        assert!(next["_notifications"].is_null());
        assert!(rig.public()["alerts"]["notice"].is_null());
        let mut account = booked["_providers"]["accounting"].clone();
        if continuous {
            // Le service solde la réservation et avance sa date, sans
            // réémettre la requête ni changer les compteurs ou l'estimation.
            account["pending"] = json!(false);
            account["updated"] = json!(1060);
        }
        assert_eq!(next["_providers"]["accounting"], account);
    }
}

#[test]
fn migrated_hidden_alerts_discard_unsent_work_after_a_failed_publication() {
    let mut rig = Rig::new(false);
    let (result, first) = rig.publish(1000, &json!({}), true);
    result.unwrap();
    let catalog = rig.ctx.output.join("portal/modules.txt");
    let moved = rig.ctx.output.join("moved");
    fs::rename(&catalog, &moved).unwrap();
    let (result, booked) = rig.publish(1030, &first, true);
    assert!(result.is_err());
    rig.assert_idle();
    assert_eq!(booked["_providers"]["accounting"]["pending"], true);
    assert_eq!(
        booked["_notifications"]["channels"]["ntfy"]["airvpn"]["sent"]["critical"],
        json!([1000, 1030])
    );
    assert_eq!(
        rig.service.state.restore_with(|_, _| Ok(())).unwrap(),
        Some(booked.clone())
    );
    fs::rename(&moved, &catalog).unwrap();
    load_migrated_alerts(&mut rig);
    let (result, next) = rig.publish(1060, &booked, true);
    result.unwrap();
    assert_eq!(rig.public()["alerts"]["level"], "critical");
    assert!(rig.public()["alerts"]["notice"].is_null());
    assert!(next["_notifications"].is_null());
    assert_eq!(next["_providers"]["accounting"]["pending"], false);
    assert_eq!(
        next["_providers"]["accounting"]["requests"],
        booked["_providers"]["accounting"]["requests"]
    );
    rig.assert_idle();
}
