//! Une ligne JSON par événement. Seuls des libellés contrôlés quittent le collecteur.
use crate::{modules::PLUGINS, settings::Diagnostic};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn entry(
    level: &'static str,
    component: &'static str,
    operation: &'static str,
    duration: Duration,
    result: &'static str,
    correlation: u64,
) -> Value {
    json!({
        "time": jiff::Timestamp::now().to_string(),
        "level": level, "component": component, "operation": operation,
        "duration_ms": u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        "result": result, "correlation": correlation,
    })
}

fn emit(event: Value) {
    // Préparer la ligne entière avant d'écrire sur le flux partagé du conteneur.
    let mut line = event.to_string();
    line.push('\n');
    // Une sortie fermée ne doit pas faire échouer une collecte ni relancer une panique.
    let _ = io::stderr().lock().write_all(line.as_bytes());
}

fn configuration_event(duration: Duration, error: Option<&Diagnostic>) -> Value {
    // Un diagnostic YAML ne doit jamais pouvoir reproduire une clé inconnue.
    let field = error.map(|e| match e.field {
        known @ ("version"
        | "apparence"
        | "titre"
        | "theme"
        | "fond"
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
        | "ordre"
        | "portrait"
        | "compact"
        | "taille"
        | "couleur"
        | "lien"
        | "url"
        | "bd"
        | "comics"
        | "livres"
        | "manga"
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
    );
    event["field"] = json!(field);
    event["line"] = json!(error.and_then(|e| e.line));
    event
}

pub(crate) fn configuration(duration: Duration, error: Option<&Diagnostic>) {
    emit(configuration_event(duration, error));
}

fn catalog_event(duration: Duration, reason: &str) -> Value {
    let result = match reason {
        "manifest" => "Module ignoré, fichier module.json absent ou non conforme.",
        "link" => "Module ignoré, vérifier le lien public.",
        "refresh" => "Module ignoré, vérifier la fréquence de collecte.",
        "unconfigured" => "Module ignoré, paramètres de connexion incomplets.",
        _ => "Module ignoré, vérifier ses paramètres.",
    };
    entry(
        "warn",
        "catalogue",
        "inventaire",
        duration,
        result,
        next_id(),
    )
}

pub(crate) fn catalog(duration: Duration, reason: &str) {
    emit(catalog_event(duration, reason));
}

fn fatal_event(error: &str, duration: Duration) -> Value {
    let result = match error {
        "usage" => {
            "next-portal (--demo | --network) SITE SORTIE [--once]\nnext-portal --check-config FICHIER"
        }
        "TZ invalide" => "TZ invalide",
        "configuration" => "configuration invalide ou inaccessible",
        "collection" => "collecte incomplète",
        "busy" | "lock" => "espace de travail verrouillé",
        "native module" | "site" => "ressources du portail incomplètes",
        "foreign database" | "incompatible database" | "schema" | "integrity" => {
            "base de données non conforme"
        }
        "foreign mode" | "foreign output" | "unsafe target" => "sortie non conforme",
        "storage" | "write" | "read" | "directory" | "private file" => "stockage inaccessible",
        _ => "Erreur interne du collecteur.",
    };
    // Une panique dans un lecteur peut être récupérée par l'ordonnanceur.
    let operation = if error == "panic" {
        "panique"
    } else {
        "arrêt"
    };
    entry(
        "error",
        "collecteur",
        operation,
        duration,
        result,
        next_id(),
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
        let mut event = entry(
            level,
            "collecteur",
            "collecte",
            duration,
            result,
            correlation,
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
            for key in ["level", "component", "operation", "result"] {
                assert!(event[key].is_string(), "{key}");
            }
            assert!(event["duration_ms"].is_u64());
            assert!(event["correlation"].as_u64().unwrap() > 0);
            assert!(!event.to_string().contains("private-sentinel"));
            assert_eq!(event.to_string().lines().count(), 1);
        }
    }
}
