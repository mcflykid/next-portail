//! Une ligne JSON par événement. Seuls des libellés contrôlés quittent le collecteur.
use crate::{modules::PLUGINS, settings::Diagnostic};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn build(revision: &str) -> Option<&str> {
    (revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit())).then_some(revision)
}

// Conserver ici les libellés de chaque opération. Les appelants fournissent
// un état ou un motif à traduire, jamais une ligne ou un message libre.
fn entry(
    level: &'static str,
    component: &'static str,
    operation: &'static str,
    duration: Duration,
    result: &'static str,
    correlation: u64,
    (code, message, hint): (&'static str, &'static str, &'static str),
) -> Value {
    let mut event = json!({
        "time": jiff::Timestamp::now().to_string(),
        "service": "portail", "version": env!("CARGO_PKG_VERSION"),
        "level": level, "component": component, "operation": operation,
        "duration_ms": u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        "result": result, "correlation": correlation,
        "code": code, "message": message, "hint": hint,
    });
    if let Some(sha) = option_env!("PORTAL_BUILD_SHA").and_then(build) {
        event["build"] = json!(sha);
    }
    event
}

fn format_line(event: &Value) -> String {
    // Préparer la ligne entière avant d'écrire sur le flux partagé du conteneur.
    let mut line = event.to_string();
    if line.len() >= 1024 {
        // Ne pas tronquer un objet JSON ni réimprimer le contenu refusé.
        line = entry(
            "warn",
            "journal",
            "écriture",
            Duration::ZERO,
            "ligne trop longue",
            next_id(),
            (
                "log.oversize",
                "Le journal a écarté un événement trop long.",
                "Vérifiez la taille des libellés dans le journal du Portail.",
            ),
        )
        .to_string();
    }
    line.push('\n');
    line
}

fn emit(event: Value) {
    let line = format_line(&event);
    // Une sortie fermée ne doit pas faire échouer une collecte ni relancer une panique.
    let _ = io::stderr().lock().write_all(line.as_bytes());
}

mod limite;

// Le canal suit le flux logique. Le passage v2 → v1 est une négociation,
// la réception correcte dans l'autre version peut solder le même incident.
#[derive(Default)]
struct FrameChannel {
    cadence: limite::Cadence,
    last: Option<(&'static str, Option<&'static str>, u64)>,
}

impl FrameChannel {
    fn event(
        &mut self,
        now: Instant,
        debug: bool,
        source: &'static str,
        duration: Duration,
        error: Option<&'static str>,
        frame_id: Option<u64>,
    ) -> Option<Value> {
        if !matches!(source, "host_v1" | "host_v2" | "docker") {
            return None;
        }
        let (reason, hint) = match error {
            Some("key") => (
                "key",
                "Contrôlez la présence et les droits de la clé d’appairage.",
            ),
            Some("dns") => (
                "dns",
                "Vérifiez le nom du service next-sonde sur le réseau privé.",
            ),
            Some("peer") => (
                "peer",
                "Il faut une seule adresse IPv4 privée pour la Sonde.",
            ),
            Some("timeout") => (
                "timeout",
                "Vérifiez la charge et la disponibilité de la Sonde.",
            ),
            Some("connect") => (
                "connect",
                "Contrôlez l’état du service et son réseau interne.",
            ),
            Some("write") => ("write", "Vérifiez la liaison pendant l’envoi du défi."),
            Some("random") => (
                "random",
                "La création du défi a échoué. Vérifiez le système.",
            ),
            Some("read") => (
                "read",
                "Vérifiez le flux de réponse et le redémarrage du service.",
            ),
            Some("empty") => (
                "empty",
                "Vérifiez l’appairage et les versions de protocole acceptées.",
            ),
            Some("size") => (
                "size",
                "Vérifiez le protocole et la limite de taille du flux.",
            ),
            Some("auth") => ("auth", "Vérifiez l’appairage et la version de la Sonde."),
            Some("invalid") => (
                "invalid",
                "Vérifiez le contrat de réponse, les horloges et la fraîcheur des mesures.",
            ),
            None if frame_id.is_none() => (
                "unverified",
                "Aucune réponse authentifiée n’est disponible.",
            ),
            None if source == "host_v1" => (
                "compatible",
                "Protocole v1. Les champs supplémentaires restent indisponibles.",
            ),
            None => (
                "ok",
                "Consultez les états des collecteurs dans le journal de la Sonde.",
            ),
            Some(_) => ("unknown", "Contrôlez la disponibilité de la Sonde."),
        };
        let failure = error.is_some() || frame_id.is_none();
        let cause = failure.then_some(reason);
        let same = self
            .last
            .is_some_and(|(previous, known, _)| previous == source && known == cause);
        if same && !failure && !debug {
            return None;
        }
        let repetitions = self.cadence.admit(now, same, !failure)?;
        let incident = self.last.filter(|(_, e, _)| e.is_some());
        let id = incident.map_or_else(next_id, |(_, _, id)| id);
        let (level, code, result, message) = if failure {
            (
                "warn",
                "sonde.frame.unavailable",
                "indisponible",
                "La lecture de la trame a échoué.",
            )
        } else if incident.is_some() {
            (
                "info",
                "sonde.frame.restored",
                "rétablie",
                "Une trame valide confirme la reprise.",
            )
        } else {
            (
                if same { "debug" } else { "info" },
                "sonde.frame.received",
                "reçue",
                "Le Portail a vérifié la trame.",
            )
        };
        self.last = Some((source, cause, id));
        let mut event = entry(
            level,
            "sonde",
            "réception",
            duration,
            result,
            id,
            (code, message, hint),
        );
        event["reason"] = json!(reason);
        event["source"] = json!(source);
        event["repetitions"] = json!(repetitions);
        if let Some(prefix) = frame_id.filter(|_| !failure || reason == "invalid") {
            event["frame_id"] = json!(format!("{prefix:016x}"));
        }
        Some(event)
    }
}

pub(crate) fn sonde_frame(
    source: &'static str,
    duration: Duration,
    error: Option<&'static str>,
    frame_id: Option<u64>,
) {
    use std::sync::{LazyLock, Mutex};
    static HOST: LazyLock<Mutex<FrameChannel>> = LazyLock::new(Default::default);
    static DOCKER: LazyLock<Mutex<FrameChannel>> = LazyLock::new(Default::default);
    static DEBUG: LazyLock<bool> =
        LazyLock::new(|| std::env::var("PORTAL_LOG_LEVEL").as_deref() == Ok("debug"));
    let channel = if source == "docker" { &DOCKER } else { &HOST };
    let event = channel.lock().unwrap_or_else(|e| e.into_inner()).event(
        Instant::now(),
        *DEBUG,
        source,
        duration,
        error,
        frame_id,
    );
    if let Some(event) = event {
        emit(event);
    }
}

fn configuration_event(duration: Duration, error: Option<&Diagnostic>) -> Value {
    // Un diagnostic YAML ne doit jamais pouvoir reproduire une clé inconnue.
    let field = error.map(|e| match e.field {
        known @ ("version"
        | "apparence"
        | "titre"
        | "volumes"
        | "theme"
        | "fond"
        | "animation_fond"
        | "couleur_lueur"
        | "theme_decor"
        | "positions"
        | "libres"
        | "matiere_fond"
        | "image_fond"
        | "accent"
        | "flou_px"
        | "espacement_px"
        | "animations"
        | "categories"
        | "modules"
        | "raccourcis"
        | "collectes"
        | "bookorbit"
        | "alertes"
        | "seuils"
        | "plages_silencieuses"
        | "canaux"
        | "confirmation_s"
        | "retablissement_s"
        | "avis_retablissement"
        | "regroupement_s"
        | "silence_s"
        | "id"
        | "nom"
        | "categorie"
        | "afficher"
        | "ordre"
        | "portrait"
        | "compact"
        | "taille"
        | "couleur"
        | "lien"
        | "url"
        | "bd"
        | "bandes_dessinees"
        | "comics"
        | "livres"
        | "manga"
        | "mangas"
        | "debut"
        | "fin"
        | "mesure"
        | "avertissement"
        | "critique") => known,
        _ => "document",
    });
    let result = error.map_or("appliquée", |e| match e.code {
        known @ ("YAML invalide"
        | "fichier trop grand"
        | "UTF-8 invalide"
        | "fin de document absente"
        | "plusieurs fins de document"
        | "modèle invalide"
        | "sérialisation impossible"
        | "valeur ou référence invalide"
        | "collecte invalide"
        | "lien incohérent pour le module"
        | "module historique inconnu"
        | "ancienne durée invalide"
        | "lien historique absent"
        | "identifiant indisponible"
        | "lecture impossible"
        | "écriture en cours"
        | "configuration non reproductible") => known,
        _ => "configuration invalide",
    });
    let level = if error.is_some() { "warn" } else { "info" };
    let mut event = entry(
        level,
        "configuration",
        "lecture",
        duration,
        result,
        next_id(),
        match result {
            "appliquée" => (
                "config.applied",
                "Le Portail a chargé la configuration.",
                "Vérifiez les réglages actifs dans le Portail.",
            ),
            "lecture impossible" => (
                "config.unreadable",
                "Le Portail ne peut pas lire la configuration.",
                "Vérifiez la présence de config.yaml et ses droits de lecture.",
            ),
            "écriture en cours" => (
                "config.changing",
                "La configuration a changé pendant sa lecture.",
                "Attendez la fin de l’écriture de config.yaml.",
            ),
            _ => (
                "config.invalid",
                "Le Portail a refusé la configuration.",
                "Vérifiez le champ et la ligne indiqués avec la commande --check-config.",
            ),
        },
    );
    event["field"] = json!(field);
    event["line"] = json!(error.and_then(|e| e.line));
    event
}

pub(crate) fn configuration(duration: Duration, error: Option<&Diagnostic>) {
    emit(configuration_event(duration, error));
}

fn catalog_event(duration: Duration, reason: &str) -> Value {
    let (code, result) = match reason {
        "manifest" => (
            "catalog.manifest",
            "Module ignoré, fichier module.json absent ou non conforme.",
        ),
        "link" => ("catalog.link", "Module ignoré, vérifier le lien public."),
        "refresh" => (
            "catalog.refresh",
            "Module ignoré, vérifier la fréquence de collecte.",
        ),
        "unconfigured" => (
            "catalog.unconfigured",
            "Module ignoré, paramètres de connexion incomplets.",
        ),
        _ => ("catalog.invalid", "Module ignoré, vérifier ses paramètres."),
    };
    entry(
        "warn",
        "catalogue",
        "inventaire",
        duration,
        result,
        next_id(),
        (
            code,
            "Le Portail a écarté un module du catalogue.",
            "Comparez la déclaration du module avec sa fiche de configuration.",
        ),
    )
}

pub(crate) fn catalog(duration: Duration, reason: &str) {
    emit(catalog_event(duration, reason));
}

fn fatal_event(error: &str, duration: Duration) -> Value {
    let (code, result, hint) = match error {
        "usage" => (
            "portal.usage",
            "next-portal (--demo | --network) SITE SORTIE [--once]\nnext-portal --check-config FICHIER",
            "Vérifiez les arguments de la commande.",
        ),
        "TZ invalide" => (
            "portal.timezone",
            "TZ invalide",
            "Utilisez un fuseau horaire IANA valide.",
        ),
        "configuration" => (
            "config.failed",
            "configuration invalide ou inaccessible",
            "Vérifiez les droits et validez config.yaml avec --check-config.",
        ),
        "settings" => (
            "settings.unavailable",
            "service privé indisponible",
            "Vérifiez le socket privé, les droits du dossier temporaire et les ressources du conteneur.",
        ),
        "collection" => (
            "collection.failed",
            "collecte incomplète",
            "Consultez les incidents de collecte précédents.",
        ),
        "busy" | "lock" => (
            "storage.locked",
            "espace de travail verrouillé",
            "Vérifiez qu’un seul Portail utilise ce dossier de données.",
        ),
        "native module" | "site" => (
            "portal.assets",
            "ressources du portail incomplètes",
            "Vérifiez l’image et les ressources du Portail.",
        ),
        "foreign database" | "incompatible database" | "schema" | "integrity" => (
            "storage.database",
            "base de données non conforme",
            "Vérifiez la compatibilité de la base sur une copie de sauvegarde.",
        ),
        "foreign mode" | "foreign output" | "unsafe target" => (
            "storage.target",
            "sortie non conforme",
            "Vérifiez le mode de démarrage et le dossier de sortie.",
        ),
        "storage" | "write" | "read" | "directory" | "private file" => (
            "storage.unavailable",
            "stockage inaccessible",
            "Vérifiez les montages, les droits et l’espace disponible.",
        ),
        "panic" => (
            "portal.panic",
            "Erreur interne du collecteur.",
            "Vérifiez si le collecteur poursuit ses relevés.",
        ),
        _ => (
            "portal.internal",
            "Erreur interne du collecteur.",
            "Consultez les événements précédents de cette version.",
        ),
    };
    // Une panique dans un lecteur peut être récupérée par l'ordonnanceur.
    let (operation, message) = match error {
        "panic" => ("panique", "Une tâche du collecteur s’est interrompue."),
        "settings" => ("arrêt", "Le service privé des Réglages est indisponible."),
        _ => ("arrêt", "Le collecteur s’est arrêté."),
    };
    entry(
        "error",
        "collecteur",
        operation,
        duration,
        result,
        next_id(),
        (code, message, hint),
    )
}

pub fn fatal(error: &str, duration: Duration) {
    emit(fatal_event(error, duration));
}

/// Une instance par tâche, libérée à son retrait. Aucun historique de valeurs.
#[derive(Default)]
pub struct Collection {
    incident: Option<Incident>,
}

#[derive(Clone, Copy)]
struct Incident {
    source: &'static str,
    reason: &'static str,
    has_data: bool,
    correlation: u64,
    repetitions: u64,
}

impl Collection {
    /// La couverture d'une source partagée peut compléter le signal du connecteur.
    /// Une erreur actuelle reste prioritaire sur les données du relevé précédent.
    pub(crate) fn record_result(
        &mut self,
        source: &str,
        duration: Duration,
        error: Option<&str>,
        fields: Option<&Value>,
        partial: bool,
    ) {
        let incomplete = fields.is_some_and(|value| {
            partial
                || (matches!(source, "additions" | "bookorbit") && value[source]["partial"] == true)
        });
        self.record(
            source,
            duration,
            error.or(incomplete.then_some("partial")),
            fields.is_some(),
        );
    }

    pub fn record(
        &mut self,
        source: &str,
        duration: Duration,
        error: Option<&str>,
        has_data: bool,
    ) {
        if let Some(event) = self.event(source, duration, error, has_data) {
            emit(event);
        }
    }

    fn event(
        &mut self,
        source: &str,
        duration: Duration,
        error: Option<&str>,
        has_data: bool,
    ) -> Option<Value> {
        if error.is_none() && self.incident.is_none() {
            return None;
        }
        let source = PLUGINS
            .iter()
            .flat_map(|p| p.sources)
            .map(|p| p.0)
            .chain(["monitoring"])
            .find(|s| *s == source)?;
        let prior = self.incident.filter(|i| i.source == source);
        let (level, result, reason, correlation) = if let Some(error) = error {
            let reason = match error {
                "timeout" => "délai dépassé",
                "connection" => "connexion impossible",
                "http" | "auth" => "échec de la requête",
                "catalog" => "inventaire incomplet",
                "unavailable" => "données absentes",
                "partial" => "données incomplètes",
                _ => "réponse non exploitable",
            };
            if let Some(mut current) = prior
                && current.has_data == has_data
                && current.reason == reason
            {
                current.repetitions = current.repetitions.saturating_add(1);
                self.incident = Some(current);
                return None;
            }
            let correlation = prior.map_or_else(next_id, |i| i.correlation);
            self.incident = Some(Incident {
                source,
                reason,
                has_data,
                correlation,
                repetitions: 0,
            });
            let result = if has_data && error == "partial" {
                "partielle"
            } else if has_data {
                "périmée"
            } else {
                "indisponible"
            };
            ("warn", result, Some(reason), correlation)
        } else {
            if !has_data {
                return None;
            }
            let previous = prior?;
            self.incident = None;
            ("info", "rétablie", None, previous.correlation)
        };
        let detail = match result {
            "partielle" => (
                "collection.partial",
                "Seule une partie des mesures est disponible.",
                "Vérifiez les sources manquantes du module.",
            ),
            "périmée" => (
                "collection.stale",
                "La collecte a échoué et le dernier relevé a vieilli.",
                "Contrôlez la source et la date du dernier relevé.",
            ),
            "rétablie" => (
                "collection.restored",
                "La collecte a repris.",
                "La corrélation permet de retrouver le début de l’incident.",
            ),
            _ => (
                "collection.unavailable",
                "Aucun relevé exploitable n’est disponible.",
                "Vérifiez la disponibilité et la configuration de la source.",
            ),
        };
        let mut event = entry(
            level,
            "collecteur",
            "collecte",
            duration,
            result,
            correlation,
            detail,
        );
        event["source"] = json!(source);
        event["reason"] = json!(reason);
        event["repetitions"] = json!(prior.map_or(0, |i| i.repetitions));
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ELAPSED: Duration = Duration::from_millis(32);

    #[test]
    fn frame_events_confirm_compatibility_and_recovery_without_logging_payloads() {
        let start = Instant::now();
        let mut channel = FrameChannel::default();
        let get = |slot: &mut FrameChannel, t, source, error, id| {
            slot.event(
                start + Duration::from_secs(t),
                false,
                source,
                ELAPSED,
                error,
                id,
            )
        };
        let request = 0x0011223344556677;
        let first = get(&mut channel, 0, "host_v2", None, Some(request)).unwrap();
        assert_eq!(first["code"], "sonde.frame.received");
        assert_eq!(first["frame_id"], "0011223344556677");
        assert_eq!(first["level"], "info");
        assert!(get(&mut channel, 1, "host_v2", None, Some(request)).is_none());
        let lost = get(&mut channel, 2, "host_v2", Some("auth"), Some(request)).unwrap();
        assert!(lost.get("frame_id").is_none());
        assert_eq!(lost["level"], "warn");
        assert_eq!(lost["reason"], "auth");
        for t in 3..103 {
            assert!(get(&mut channel, t, "host_v2", Some("auth"), None).is_none());
        }
        let back = get(&mut channel, 103, "host_v1", None, Some(request)).unwrap();
        assert_eq!(back["code"], "sonde.frame.restored");
        assert_eq!(back["source"], "host_v1");
        assert_eq!(back["correlation"], lost["correlation"]);
        assert_eq!(back["repetitions"], 100);
        assert!(back["hint"].as_str().unwrap().contains("v1"));
        assert!(get(&mut channel, 104, "host_v1", None, Some(request)).is_none());
        let upgraded = get(&mut channel, 105, "host_v2", None, Some(request)).unwrap();
        assert_eq!(upgraded["source"], "host_v2");
        assert!(get(&mut channel, 106, "host_v2", Some("peer"), None).is_some());
        assert!(get(&mut channel, 107, "host_v2", None, Some(request)).is_none());
        let restored = get(&mut channel, 163, "host_v2", None, Some(request)).unwrap();
        assert_eq!(restored["code"], "sonde.frame.restored");
        assert_eq!(restored["repetitions"], 1);
    }

    #[test]
    fn only_closed_causes_and_authenticated_frames_leave_the_receiver() {
        let start = Instant::now();
        let mut slot = FrameChannel::default();
        let id = Some(u64::MAX);
        assert!(
            slot.event(start, true, "sentinel-source", ELAPSED, None, id)
                .is_none()
        );
        let log = slot
            .event(start, true, "docker", ELAPSED, Some("sentinel\nsecret"), id)
            .unwrap();
        assert!(!format_line(&log).contains("sentinel"));
        assert!(log.get("frame_id").is_none());
        let invalid = slot
            .event(start, true, "docker", ELAPSED, Some("invalid"), id)
            .unwrap();
        assert_eq!(invalid["frame_id"], "ffffffffffffffff");
        assert_eq!(invalid["reason"], "invalid");
        assert_eq!(invalid["duration_ms"], 32);
        let back = slot
            .event(start, true, "docker", ELAPSED, None, id)
            .unwrap();
        assert_eq!(back["level"], "info");
        assert!(
            slot.event(start, true, "docker", ELAPSED, None, id)
                .is_none()
        );
        let tick = slot
            .event(
                start + Duration::from_secs(60),
                true,
                "docker",
                ELAPSED,
                None,
                id,
            )
            .unwrap();
        assert_eq!(tick["level"], "debug");
        assert!(format_line(&tick).len() <= 1024);
    }

    #[test]
    fn oversized_line_is_replaced_without_printing_a_fragment() {
        let line = format_line(&json!({"result": "é".repeat(512), "detail": "private-sentinel"}));
        assert!(line.len() <= 1024 && line.ends_with('\n'));
        assert!(!line.contains("private-sentinel"));
        let event: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(event["code"], "log.oversize");
    }

    #[test]
    fn build_requires_a_complete_hexadecimal_revision() {
        let revision = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(build(revision), Some(revision));
        for invalid in [
            "",
            "0123456",
            "0123456789abcdef0123456789abcdef0123456z",
            "0123456789abcdef0123456789abcdef01234567\n",
        ] {
            assert_eq!(build(invalid), None);
        }
    }

    #[test]
    fn settings_failure_and_known_yaml_fields_are_actionable() {
        let failure = fatal_event("settings", ELAPSED);
        assert_eq!(failure["code"], "settings.unavailable");
        assert_eq!(failure["operation"], "arrêt");
        assert!(failure["message"].as_str().unwrap().contains("Réglages"));
        assert!(!failure["result"].as_str().unwrap().contains("interne"));
        for field in [
            "volumes",
            "animation_fond",
            "couleur_lueur",
            "theme_decor",
            "positions",
            "libres",
            "matiere_fond",
            "image_fond",
            "afficher",
            "bandes_dessinees",
            "mangas",
        ] {
            let error = Diagnostic {
                field,
                code: "YAML invalide",
                line: Some(4),
            };
            let event = configuration_event(ELAPSED, Some(&error));
            assert_eq!(event["field"], field);
            assert_eq!(event["code"], "config.invalid");
        }
    }

    #[test]
    fn a_recovered_worker_panic_is_not_an_exit() {
        let event = fatal_event("panic", ELAPSED);
        assert_eq!(event["level"], "error");
        assert_eq!(event["operation"], "panique");
        assert_eq!(fatal_event("configuration", ELAPSED)["operation"], "arrêt");
    }

    #[test]
    fn a_partial_result_keeps_the_correlation_until_confirmation() {
        let mut job = Collection::default();
        let first = job
            .event("bookorbit", ELAPSED, Some("http"), false)
            .unwrap();
        let partial = job
            .event("bookorbit", ELAPSED, Some("partial"), true)
            .unwrap();
        assert_eq!(partial["result"], "partielle");
        assert_eq!(partial["level"], "warn");
        assert_eq!(partial["correlation"], first["correlation"]);
        assert!(
            job.event("bookorbit", ELAPSED, Some("partial"), true)
                .is_none()
        );
        let complete = job.event("bookorbit", ELAPSED, None, true).unwrap();
        assert_eq!(complete["result"], "rétablie");
        assert_eq!(complete["repetitions"], 1);
        assert_eq!(complete["correlation"], first["correlation"]);
    }

    #[test]
    fn a_shared_measurement_can_be_partial_even_without_a_gallery_flag() {
        let mut job = Collection::default();
        let fields = json!({"bookorbit":{"partial":true}, "services":{"partial":true}});
        // Seuls les connecteurs des galeries définissent un tel champ.
        job.record_result("services", ELAPSED, None, Some(&fields), false);
        assert!(job.incident.is_none());
        for (source, partial) in [("bookorbit", false), ("services", true)] {
            job.record_result(source, ELAPSED, None, Some(&fields), partial);
            assert!(job.event(source, ELAPSED, Some("partial"), true).is_none());
            job.record_result(source, ELAPSED, Some("http"), Some(&fields), partial);
            assert!(job.event(source, ELAPSED, Some("http"), true).is_none());
            job.record_result(source, ELAPSED, None, Some(&json!({})), false);
            assert!(job.incident.is_none());
        }
    }

    #[test]
    fn a_recovery_requires_data_and_ends_the_same_episode() {
        let mut job = Collection::default();
        assert!(job.event("weather", ELAPSED, None, true).is_none());
        let first = job
            .event("weather", ELAPSED, Some("timeout"), true)
            .unwrap();
        assert_eq!(first["result"], "périmée");
        assert_eq!(first["level"], "warn");
        assert_eq!(first["duration_ms"], 32);
        assert_eq!(first["source"], "weather");
        for _ in 0..1000 {
            assert!(
                job.event("weather", ELAPSED, Some("timeout"), true)
                    .is_none()
            );
        }
        let expired = job
            .event("weather", ELAPSED, Some("timeout"), false)
            .unwrap();
        assert_eq!(expired["result"], "indisponible");
        assert_eq!(expired["correlation"], first["correlation"]);
        assert_eq!(expired["repetitions"], 1000);
        assert!(job.event("weather", ELAPSED, None, false).is_none());
        let restored = job.event("weather", ELAPSED, None, true).unwrap();
        assert_eq!(restored["correlation"], first["correlation"]);
        assert_eq!(restored["result"], "rétablie");
        assert_eq!(restored["level"], "info");
        assert!(job.event("weather", ELAPSED, None, true).is_none());
        let next = job
            .event("weather", ELAPSED, Some("timeout"), false)
            .unwrap();
        assert_ne!(next["correlation"], first["correlation"]);
    }

    #[test]
    fn sources_are_independent_and_raw_values_are_never_formatted() {
        let secret = "private-sentinel-test\n\"forged\"";
        let mut a = Collection::default();
        let mut b = Collection::default();
        assert!(a.event(secret, ELAPSED, Some(secret), false).is_none());
        let first = a.event("system", ELAPSED, Some(secret), false).unwrap();
        let second = b.event("volumes", ELAPSED, Some(secret), false).unwrap();
        assert_ne!(first["correlation"], second["correlation"]);
        let forged = Diagnostic {
            field: secret,
            code: secret,
            line: Some(12),
        };
        for event in [
            first,
            second,
            configuration_event(ELAPSED, Some(&forged)),
            catalog_event(ELAPSED, secret),
            fatal_event(secret, Duration::MAX),
        ] {
            assert!(
                event["time"]
                    .as_str()
                    .unwrap()
                    .parse::<jiff::Timestamp>()
                    .is_ok()
            );
            for key in [
                "level",
                "component",
                "operation",
                "result",
                "code",
                "message",
                "hint",
            ] {
                assert!(event[key].is_string(), "{key}");
            }
            assert!(event.to_string().len() < 1024);
            assert!(event["duration_ms"].is_u64());
            assert!(event["correlation"].as_u64().unwrap() > 0);
            assert!(!event.to_string().contains("private-sentinel"));
            assert_eq!(event.to_string().lines().count(), 1);
        }
    }
}
