use super::{Critical, Level, Reading, Settings, Unknown, Value, Warning, resources};
use Level::Ok;

const DIALS: &[(&str, &str, &str)] = &[
    ("freebox-delta", "freebox", "Connexion Internet"),
    ("airvpn", "vpn", "Tunnel VPN"),
    ("raid", "raid", "Ensemble RAID"),
    ("storage", "storage", "Stockage"),
    ("cpu", "system", "Processeur"),
    ("ram", "system", "Mémoire"),
    ("dockhand", "maintenance", "Conteneurs"),
    ("plex", "plex", "Lectures Plex"),
    ("c411", "downloads", "Transferts"),
    ("dsm", "dsm", "Serveur de fichiers"),
    ("seerr", "requests", "Demandes"),
    ("releases", "releases", "Calendrier des sorties"),
    ("bookorbit", "additions", "Bibliothèque"),
    ("tautulli", "tautulli", "Historique de lecture"),
    ("myelectricaldata", "myelectricaldata", "Électricité"),
    ("weather", "weather", "Météo"),
];

pub(super) fn lifetime(settings: &Settings, id: &str) -> i64 {
    let (source, period) = match id {
        "radarr" | "sonarr" | "deemix" | "bookorbit" => ("additions", 300),
        "freebox-delta" => (id, 15),
        "weather" | "tautulli" => (id, 900),
        "myelectricaldata" | "releases" => (id, 1800),
        "seerr" => (id, 60),
        "raid" | "storage" | "dockhand" | "dsm" => (id, 30),
        "airvpn" => (id, 10),
        _ => (id, 5),
    };
    let configured = settings.collectes.get(source).copied().unwrap_or(period);
    let minimum = crate::modules::PLUGINS
        .iter()
        .find(|plugin| plugin.id == source)
        .and_then(|plugin| plugin.sources.first())
        .map_or(5, |(_, minimum)| *minimum);
    // Même marge que l’ordonnanceur. Au-delà, la source doit être relue.
    u64::from(configured).clamp(minimum, 1800) as i64 + 61
}

// L’intervalle entre deux collectes permises n’allonge pas la validité
// des valeurs d’un témoin relevé par la Sonde.
pub(super) fn valid_for(settings: &Settings, id: &str, interval: i64) -> i64 {
    if id == "storage" && !settings.volumes.is_empty() {
        interval.min(crate::smart_wire::HOST_AGE)
    } else {
        interval
    }
}

pub(super) fn enabled(public: &Value, s: &Settings, id: &str) -> bool {
    public["status"][id].is_object() && s.modules.iter().any(|m| m.id == id)
}

fn stamp(public: &Value, id: &str, key: &str) -> Option<i64> {
    let status = &public["status"][id];
    if !matches!(status["state"].as_str(), Some("fresh" | "partial")) {
        return None;
    }
    if key == "additions" {
        return status["lastSuccess"].as_i64();
    }
    if !public["stale"][key].is_null() {
        return None;
    }
    public["observed"][key].as_i64()
}

fn missing(id: &'static str, title: &'static str, state: &Value, now: i64) -> Reading {
    let at = state["lastSuccess"]
        .as_i64()
        .filter(|t| *t > 0 && *t <= now);
    let note = match state["state"].as_str() {
        Some("unconfigured") => "aucune source n’est configurée.",
        Some("waiting") => "le premier relevé est attendu.",
        Some("stale") => "le dernier relevé est ancien. L’état actuel reste inconnu.",
        Some("unavailable") => "la collecte est indisponible. Le fonctionnement reste à vérifier.",
        Some("partial") => "les mesures sont incomplètes.",
        _ => "aucune mesure récente ne permet de conclure.",
    };
    Reading::new(id, title, at, Unknown, format!("{title} · {note}"))
}

pub(super) fn collect(p: &Value, s: &Settings, now: i64) -> Vec<Reading> {
    let mut rows = Vec::new();
    for &(id, key, title) in DIALS {
        if !enabled(p, s, id) {
            continue;
        }
        let status = &p["status"][id];
        let valid = valid_for(s, id, lifetime(s, id));
        let Some(at) = stamp(p, id, key).filter(|t| *t > 0 && *t <= now && now - *t < valid) else {
            rows.push(missing(id, title, status, now));
            continue;
        };
        let start = rows.len();
        match id {
            "cpu" | "ram" | "storage" | "dsm" | "myelectricaldata" => {
                resources::read(&mut rows, id, p, s, at)
            }
            "raid" => raid(&mut rows, p, at),
            _ => rows.extend(service(id, title, p, at)),
        }
        if rows.len() == start {
            rows.push(missing(id, title, status, now));
        } else if status["state"] == "partial" && rows[start..].iter().all(|r| r.level == Ok) {
            rows.push(missing(id, title, status, now).code(match id {
                "airvpn" => "vpn_coverage",
                "dockhand" => "docker_coverage",
                _ => "coverage",
            }));
        }
    }
    galleries(&mut rows, p, s, now);
    rows
}

fn galleries(rows: &mut Vec<Reading>, p: &Value, s: &Settings, now: i64) {
    // Ces trois galeries ont une lecture commune. L’état des sessions Plex
    // est fourni par un autre relevé et reste indépendant.
    let mut missing = Vec::new();
    for (id, name) in [
        ("radarr", "Films"),
        ("sonarr", "Séries"),
        ("deemix", "Albums"),
    ] {
        if !enabled(p, s, id) {
            continue;
        }
        let status = &p["status"][id];
        let stamp =
            stamp(p, id, "additions").filter(|t| *t > 0 && *t <= now && now - *t < lifetime(s, id));
        if status["state"] == "fresh" && stamp.is_some() {
            rows.push(Reading::new(
                id,
                name,
                stamp,
                Ok,
                format!("Les nouveautés de la galerie {name} sont à jour."),
            ));
        } else {
            missing.push((id, name, status));
        }
    }
    let Some(&(id, _, _)) = missing.first() else {
        return;
    };
    let names = match missing.as_slice() {
        [(_, one, _), (_, two, _), (_, three, _)] => format!("{one}, {two} et {three}"),
        [(_, one, _), (_, two, _)] => format!("{one} et {two}"),
        _ => missing[0].1.to_string(),
    };
    let old = missing
        .iter()
        .filter_map(|(_, _, v)| v["lastSuccess"].as_i64())
        .filter(|t| *t > 0 && *t <= now)
        .min();
    let note = if missing.iter().all(|(_, _, v)| v["state"] == "stale") {
        "Les nouveautés affichées peuvent être anciennes."
    } else if missing.iter().all(|(_, _, v)| v["state"] == "unconfigured") {
        "La collecte des nouveautés n’est pas configurée."
    } else {
        "Les dernières nouveautés ne peuvent pas toutes être vérifiées."
    };
    let text = if missing.len() == 1 {
        format!("Galerie {names} · {note}")
    } else {
        format!("Les galeries {names} utilisent le même relevé Plex. {note}")
    };
    rows.push(Reading::new(id, "Nouveautés", old, Unknown, text).code("galleries"));
}

fn service(id: &'static str, title: &'static str, p: &Value, at: i64) -> Option<Reading> {
    let item = |level, text: &str| Reading::new(id, title, Some(at), level, text);
    let reading = match id {
        "airvpn" => match p["vpn"].as_str()? {
            "healthy" => item(Ok, "Le tunnel VPN est actif."),
            "stopped" => item(Critical, "Le tunnel VPN est arrêté. Les transferts qui en dépendent peuvent être interrompus.")
                .advice("Vérifiez le tunnel avant de reprendre les transferts qui l’exigent."),
            "unhealthy" => item(Critical, "Le tunnel VPN signale une erreur. La protection des transferts reste à vérifier."),
            "starting" => item(Unknown, "Le tunnel VPN démarre. La protection reste à confirmer."),
            "absent" => item(Unknown, "Le tunnel VPN ne figure pas dans le dernier inventaire. Son état reste inconnu."),
            _ => item(Unknown, "La santé du tunnel VPN reste inconnue."),
        },
        "freebox-delta" => {
            let router = &p["freebox"];
            if !router["online"].as_bool()? {
                return Some(
                    item(
                        Critical,
                        "La Freebox signale une coupure Internet. Les accès à distance peuvent être interrompus.",
                    )
                    .advice("Vérifiez la connexion de la box depuis le réseau local."),
                );
            }
            let mut r = item(Ok, "La Freebox signale une connexion Internet active.");
            if let (Some(down), Some(up)) = (router["down"].as_u64(), router["up"].as_u64()) {
                let speed = |v: u64| resources::decimal(v as f64 / 125_000.);
                r.detail = format!(
                    "Les débits mesurés sont de {} Mbit/s en réception et de {} Mbit/s en envoi.",
                    speed(down),
                    speed(up)
                );
            }
            r
        }
        "dockhand" => {
            let m = &p["maintenance"];
            let total = m["total"].as_u64()?;
            let running = m["running"].as_u64();
            let unhealthy = m["unhealthy"].as_u64()?;
            if total == 0 || running.is_some_and(|n| n > total) || unhealthy > running.unwrap_or(total) {
                return None;
            }
            if running == Some(total) && unhealthy == 0 {
                item(Ok, "Les conteneurs observés sont en cours d’exécution, sans erreur signalée.")
            } else if let Some(n) = running {
                item(
                    Warning,
                    "Certains conteneurs sont arrêtés ou signalent une erreur. Les services touchés restent à identifier.",
                )
                .detail(format!("Conteneurs en cours d’exécution, {n} sur {total}. Erreurs signalées, {unhealthy}."))
            } else if unhealthy > 0 {
                item(Warning, "Au moins un conteneur signale une erreur. Le reste de l’inventaire est incomplet.")
            } else if p["_dockerProblems"].as_u64().is_some_and(|n| n > 0 && n < total) {
                item(Warning, "Au moins un conteneur n’est pas en cours d’exécution. Le reste de l’inventaire est incomplet.")
            } else {
                return None;
            }
        }
        "plex" => {
            let list = p["plex"].as_array()?;
            if list.is_empty() {
                item(Ok, "Aucune lecture Plex n’est signalée en ce moment.")
            } else if list.iter().all(|row| row["paused"] == true) {
                item(Ok, "Toutes les lectures Plex signalées sont en pause.")
            } else if list.len() == 1 {
                item(Ok, "Plex signale une session ouverte.")
            } else {
                item(Ok, "Plex signale plusieurs sessions ouvertes.").detail(format!("Le relevé en compte {}.", list.len()))
            }
        }
        "c411" => {
            let transfers = &p["downloads"];
            if transfers["stalled"].as_bool()? {
                item(Warning, "Au moins un transfert attend des sources. Son heure de fin reste inconnue.")
            } else if transfers["count"].as_u64()? == 0 {
                if p["uploads"]["count"].as_u64()? > 0 {
                    item(Ok, "La Seedbox signale des envois en cours.")
                } else {
                    item(Ok, "La Seedbox ne signale aucun téléchargement actif.")
                }
            } else {
                let mut r = item(Ok, "La Seedbox signale des téléchargements actifs.");
                if let Some(seconds) = transfers["eta"].as_u64() {
                    let mins = seconds.div_ceil(60);
                    r.detail = match mins {
                        0 | 1 => "La fin des transferts est estimée dans moins d’une minute au moment du relevé.".to_owned(),
                        _ => format!("Au moment du relevé, la fin des transferts était estimée dans {mins} minutes."),
                    };
                }
                r
            }
        }
        "seerr" => item(Ok, "Le suivi des demandes est à jour.").detail(format!("Demandes en attente, {}.", p["requests"]["count"].as_u64()?)),
        "releases" => {
            item(Ok, "Le calendrier des sorties est à jour.").detail(format!("Sorties prévues sur sept jours, {}.", p["releases"]["count"].as_u64()?))
        }
        "bookorbit" => {
            if p["status"][id]["state"] == "fresh" {
                item(Ok, "Les nouveautés de la bibliothèque sont à jour.")
            } else {
                item(Unknown, "Une partie des nouveautés de la bibliothèque reste à vérifier.")
            }
        }
        "tautulli" if p["tautulli"].is_object() => item(Ok, "L’historique des lectures a été actualisé."),
        "weather" if p["weatherRevision"].is_string() => item(Ok, "Le bulletin météo a été actualisé."),
        _ => return None,
    };
    Some(reading)
}

fn raid(rows: &mut Vec<Reading>, p: &Value, at: i64) {
    let title = "Ensemble RAID";
    let disks = p["disks"].as_array().map(Vec::as_slice).unwrap_or_default();
    let members = disks
        .iter()
        .filter(|d| d["slot"].is_u64())
        .collect::<Vec<_>>();
    let synced = members.iter().filter(|d| d["state"] == "sync").count();
    let (level, text) = match p["raid"].as_str() {
        Some("healthy") if !members.is_empty() && synced == members.len() => {
            (Ok, "Tous les membres du RAID sont synchronisés.")
        }
        Some("healthy") => (Ok, "Le RAID est signalé comme fonctionnel."),
        Some("offline") => (
            Critical,
            "Le RAID est hors ligne. Les fichiers de ce volume peuvent être inaccessibles.",
        ),
        Some("degraded") => (
            Critical,
            "Le RAID est dégradé. La protection des données est réduite.",
        ),
        Some("busy") => (
            Warning,
            "Une opération RAID est en cours. Les accès au volume peuvent ralentir.",
        ),
        Some("warning") => (
            Warning,
            "Le RAID demande une vérification. La disponibilité des fichiers reste à contrôler.",
        ),
        Some("unknown") => (Unknown, "L’état du RAID reste inconnu."),
        _ => return,
    };
    let mut r = Reading::new("raid", title, p["_mdAt"].as_i64().or(Some(at)), level, text);
    if let Some(name) = match p["operation"]["action"].as_str() {
        Some("check") => Some("la vérification"),
        Some("recover") => Some("la reconstruction"),
        Some("repair") => Some("la réparation"),
        Some("resync") => Some("la resynchronisation"),
        Some("reshape") => Some("la réorganisation"),
        _ => None,
    } && let Some(progress) = p["operation"]["percent"]
        .as_f64()
        .filter(|v| (0.0..=100.0).contains(v))
    {
        r.detail = format!("Avancement de {name} à {} %.", resources::decimal(progress));
    }
    if level == Critical {
        r.advice = Some("Vérifiez les sauvegardes et l’état des disques avant toute intervention.");
    }
    rows.push(r);
    let (level, text) = if disks.iter().any(|d| d["ok"] == false) {
        (
            Critical,
            "Au moins un disque signale une erreur SMART. La synchronisation du RAID ne garantit pas la santé des disques.",
        )
    } else if disks.is_empty() || disks.iter().any(|d| d["ok"] != true) {
        (
            Unknown,
            "Les données SMART sont incomplètes. La santé de tous les disques reste à vérifier.",
        )
    } else {
        (
            Ok,
            "Les tests SMART disponibles ne signalent aucune erreur.",
        )
    };
    let mut reading =
        Reading::new("raid", "Santé des disques", Some(at), level, text).code("smart");
    if let Some(checked) = p["_smartAt"].as_i64() {
        reading.probe = true;
        reading.at = Some(checked);
        if checked > at || !crate::smart_wire::fresh(checked, p["timestamp"].as_i64().unwrap_or(at))
        {
            reading.level = Unknown;
            reading.fact = "La mesure SMART n’est plus disponible.".to_owned();
            reading.at = None;
        }
    }
    rows.push(reading);
}
