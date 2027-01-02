use super::{Critical, Level, Reading, Settings, Value, Warning};
use crate::settings::Metric;

pub(super) fn decimal(n: f64) -> String {
    if n > 0. && n < 0.1 {
        return "moins de 0,1".to_owned();
    }
    format!("{n:.1}").trim_end_matches(".0").replace('.', ",")
}

// Seuls les rôles publics sont connus des messages. Le nom choisi par
// l’utilisateur ne fait jamais partie d’une notification sortante.
pub(crate) fn volume_title(s: &Settings, code: &str, fallback: &'static str) -> &'static str {
    match code {
        "local_free" if s.volumes.contains_key("root") => "Volume système de l’hôte",
        "portal_free" if s.volumes.contains_key("home") => "Volume Home de l’hôte",
        "host_free" if s.volumes.contains_key("data") => "Volume Data de l’hôte",
        _ => fallback,
    }
}

pub(super) fn read(rows: &mut Vec<Reading>, id: &'static str, p: &Value, s: &Settings, at: i64) {
    match id {
        "cpu" | "ram" => system(rows, id, p, s, at),
        "storage" => {
            let shared = p["storage"]["shared"] == true;
            for (key, code, title) in [
                (
                    "root",
                    "local_free",
                    if shared {
                        "Volume commun au conteneur et au portail"
                    } else {
                        "Volume du conteneur"
                    },
                ),
                ("home", "portal_free", "Volume du portail"),
                ("data", "host_free", "Volume de l’hôte"),
            ] {
                if key == "home" && shared {
                    continue;
                }
                if !s.volumes.is_empty() && !s.volumes.contains_key(key) {
                    continue;
                }
                let title = volume_title(s, code, title);
                let v = &p["storage"][key];
                if let (Some(pct), Some(free), Some(total), Some(used)) = (
                    number(&v["percent"], 100.),
                    number(&v["free"], 1e12),
                    number(&v["total"], 1e12),
                    number(&v["used"], 1e12),
                ) && total > 0.
                    && free <= total
                    && used <= total
                    && used + free <= total + 0.02
                {
                    rows.push(volume(
                        p,
                        s,
                        at,
                        Volume {
                            id,
                            code,
                            title,
                            pct,
                            free,
                            unit: 1.,
                        },
                    ));
                } else if v.is_object() || s.volumes.contains_key(key) {
                    rows.push(
                        Reading::new(
                            id,
                            title,
                            Some(at),
                            Level::Unknown,
                            format!("{title} · La capacité disponible ne peut pas être vérifiée."),
                        )
                        .code(code),
                    );
                }
            }
        }
        "dsm" => {
            let v = &p["dsm"]["volume"];
            if let (Some(free), Some(total)) = (number(&v["free"], 1e20), number(&v["total"], 1e20))
                && total > 0.
                && free <= total
            {
                rows.push(volume(
                    p,
                    s,
                    at,
                    Volume {
                        id,
                        code: "nas_free",
                        title: "Volume du NAS",
                        pct: 100. * (1. - free / total),
                        free,
                        unit: 1073741824.,
                    },
                ));
            }
            let cpu = number(&p["dsm"]["cpu"], 100.);
            let ram = number(&p["dsm"]["ram"], 100.);
            let high = cpu.is_some_and(|v| v >= 90.) || ram.is_some_and(|v| v >= 90.);
            if high || (cpu.is_some() && ram.is_some()) {
                let (level, text) = if high {
                    (
                        Warning,
                        "Le NAS signale une forte utilisation de ses ressources.",
                    )
                } else {
                    (Level::Ok, "Le NAS a transmis ses mesures de charge.")
                };
                let charge = |n: Option<f64>| {
                    n.map_or_else(
                        || "indisponible".to_owned(),
                        |v| format!("à {} %", decimal(v)),
                    )
                };
                let mut row = Reading::new(id, "Ressources du NAS", Some(at), level, text).detail(
                    format!("Processeur {}, mémoire {}.", charge(cpu), charge(ram)),
                );
                row.resource = true;
                rows.push(row);
            } else {
                // Le volume a son propre incident. Une mesure de charge
                // manquante doit suspendre, sans oublier, celui du NAS.
                rows.push(Reading::new(
                    id,
                    "Ressources du NAS",
                    None,
                    Level::Unknown,
                    "Les mesures de charge du NAS sont incomplètes.",
                ));
            }
        }
        "myelectricaldata" => {
            if let (Some(days), Some(previous)) =
                (p[id]["days"].as_array(), p[id]["previous"].as_u64())
                && days.len() == 7
                && let Some(sum) = days
                    .iter()
                    .try_fold(0_u64, |acc, v| acc.checked_add(v.as_u64()?))
            {
                let comparison = match sum.cmp(&previous) {
                    std::cmp::Ordering::Less => {
                        "La consommation électrique a baissé par rapport aux sept jours précédents."
                    }
                    std::cmp::Ordering::Greater => {
                        "La consommation électrique a augmenté par rapport aux sept jours précédents."
                    }
                    std::cmp::Ordering::Equal => {
                        "Les deux dernières semaines mesurées présentent la même consommation électrique."
                    }
                };
                let mut r = Reading::new(id, "Électricité", Some(at), Level::Ok, comparison)
                    .detail(format!(
                        "Sur les sept derniers jours mesurés, {} kWh contre {} kWh auparavant.",
                        decimal(sum as f64 / 1000.),
                        decimal(previous as f64 / 1000.)
                    ));
                r.resource = true;
                rows.push(r);
            }
        }
        _ => {}
    }
}

fn number(value: &Value, maximum: f64) -> Option<f64> {
    value.as_f64().filter(|v| (0.0..=maximum).contains(v))
}
pub(super) fn limits(s: &Settings, m: Metric) -> (f64, f64) {
    s.alertes
        .seuils
        .iter()
        .find(|row| row.mesure == m)
        .map(|r| (f64::from(r.avertissement), f64::from(r.critique)))
        .unwrap_or(match m {
            Metric::Cpu => (75., 95.),
            Metric::Ram => (75., 90.),
            Metric::Stockage => (85., 95.),
        })
}
const THERMAL: (f64, f64) = (75., 85.);

/// La tuile reçoit uniquement le niveau courant, pas la politique privée.
pub(crate) fn tone(s: &Settings, key: &str, v: &Value) -> &'static str {
    let (max, thresholds) = match key {
        "cpu" => (100., limits(s, Metric::Cpu)),
        "ram" => (100., limits(s, Metric::Ram)),
        "storage" => (100., limits(s, Metric::Stockage)),
        "temp" => (130., THERMAL),
        _ => return "unknown",
    };
    match number(v, max).map(|n| level(n, thresholds)) {
        Some(Critical) => "critical",
        Some(Warning) => "warning",
        Some(Level::Ok) => "good",
        _ => "unknown",
    }
}

fn level(v: f64, (warn, critical): (f64, f64)) -> Level {
    if v >= critical {
        Critical
    } else if v >= warn {
        Warning
    } else {
        Level::Ok
    }
}

const DAY: i64 = 86400;
fn history(p: &Value, key: &str, at: i64, max: f64) -> Vec<(i64, f64)> {
    let mut list = p["history"][key]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .take(366)
        .filter_map(|row| {
            let t = row[0].as_i64()?;
            (t > 0 && t < at).then_some((t, number(&row[1], max)?))
        })
        .collect::<Vec<_>>();
    list.sort_by_key(|r| r.0);
    list.dedup_by_key(|r| r.0);
    list
}

struct Volume {
    id: &'static str,
    code: &'static str,
    title: &'static str,
    pct: f64,
    free: f64,
    unit: f64,
}
fn volume(p: &Value, s: &Settings, at: i64, v: Volume) -> Reading {
    let state = level(v.pct, limits(s, Metric::Stockage));
    let fact = match state {
        Critical => format!(
            "{} · L’occupation atteint le seuil critique. Il reste peu de marge pour de nouveaux fichiers.",
            v.title
        ),
        Warning => format!("{} · L’occupation atteint le seuil d’alerte.", v.title),
        _ => format!("{} · L’occupation reste sous le seuil d’alerte.", v.title),
    };
    let history = history(p, v.code, at, 1e20);
    let comparison = history
        .iter()
        .min_by_key(|(t, _)| (at - *t).abs_diff(7 * DAY))
        .filter(|(t, _)| (at - *t).abs_diff(7 * DAY) <= DAY as u64 / 2);
    let trend = if let Some((_, prior)) = comparison {
        let diff = (v.free - prior) / v.unit;
        if diff.abs() < 0.05 {
            "L’espace libre est comparable à celui mesuré il y a sept jours.".to_owned()
        } else {
            format!(
                "Il reste {} Gio de {} qu’il y a sept jours.",
                decimal(diff.abs()),
                if diff > 0. { "plus" } else { "moins" }
            )
        }
    } else {
        "Un historique insuffisant empêche la comparaison sur sept jours.".to_owned()
    };
    let mut r = Reading::new(v.id, v.title, Some(at), state, fact)
        .code(v.code)
        .detail(format!(
            "{} Gio disponibles, {} % utilisés. {trend}",
            decimal(v.free / v.unit),
            decimal(v.pct)
        ));
    r.resource = true;
    if state >= Warning {
        r.advice = Some("Vérifiez l’espace disponible avant un ajout volumineux.");
    }
    r
}

fn memory_trend(p: &Value, at: i64, now: f64) -> &'static str {
    let points = history(p, "ram", at, 100.);
    let mut recent = points
        .iter()
        .filter(|(t, _)| (DAY / 2..=7 * DAY + DAY / 2).contains(&(at - *t)))
        .copied()
        .collect::<Vec<_>>();
    recent.push((at, now));
    if recent.len() < 4 || at - recent[0].0 < 2 * DAY {
        // Sans série quotidienne suffisante, borner la comparaison à la
        // courbe mémoire affichée. Ne jamais utiliser la colonne du CPU.
        recent = p["system"]["history"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .take(480)
            .filter_map(|row| {
                let t = row[0].as_i64()?;
                (t > 0 && t < at && at - t <= 3600).then_some((t, number(&row[2], 100.)?))
            })
            .collect();
        recent.reverse();
        recent.dedup_by_key(|r| r.0);
        recent.push((at, now));
        if recent.len() < 4 || at - recent[0].0 < 300 {
            return "Le recul manque pour dégager une tendance.";
        }
    }
    let min = recent.iter().map(|(_, n)| *n).fold(100., f64::min);
    let max = recent.iter().map(|(_, n)| *n).fold(0., f64::max);
    if max - min <= 3. {
        "Les derniers relevés indiquent une utilisation stable."
    } else if now - recent[0].1 >= 5. && recent.windows(2).all(|pair| pair[0].1 <= pair[1].1) {
        "Les derniers relevés montrent une hausse de la mémoire utilisée."
    } else {
        "La mémoire utilisée varie entre les relevés."
    }
}

fn system(rows: &mut Vec<Reading>, id: &'static str, p: &Value, s: &Settings, at: i64) {
    let system = &p["system"];
    let Some(value) = number(&system[id], 100.) else {
        return;
    };
    let cpu = id == "cpu";
    let column = if cpu { 1 } else { 2 };
    let bounds = limits(s, if cpu { Metric::Cpu } else { Metric::Ram });
    let state = level(value, bounds);
    let mut start = at;
    let mut spike = false;
    for row in system["history"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .take(480)
    {
        let (Some(t), Some(v)) = (row[0].as_i64(), number(&row[column], 100.)) else {
            break;
        };
        if t <= 0 || t > start || start - t > 75 || at - t > 14_400 {
            break;
        }
        if state == Level::Ok && v >= bounds.1 && at - t <= 900 {
            spike = true;
            break;
        }
        if state != Level::Ok && level(v, bounds) != state {
            break;
        }
        start = t;
    }
    let long = at - start >= i64::from(s.alertes.confirmation_s);
    let fact = match (cpu, state) {
        (true, Critical) if long => {
            "La charge du processeur reste au niveau critique. Les réponses peuvent ralentir."
        }
        (true, Critical | Warning) => "La charge du processeur est élevée.",
        (true, _) if spike => "La pointe de charge du processeur est terminée.",
        (true, _) => "La charge du processeur reste sous le seuil d’alerte.",
        (false, Critical | Warning) => {
            "La mémoire disponible est limitée. Les applications peuvent ralentir."
        }
        (false, _) => "L’utilisation de la mémoire reste sous le seuil d’alerte.",
    };
    let detail = if cpu {
        format!("Charge actuelle de {} %.", decimal(value))
    } else {
        format!("{} % de la mémoire sont utilisés.", decimal(value))
    };
    let mut r = Reading::new(
        id,
        if cpu { "Processeur" } else { "Mémoire" },
        Some(at),
        state,
        fact,
    )
    .detail(detail);
    if !cpu {
        r.fact.push(' ');
        r.fact.push_str(memory_trend(p, at, value));
    }
    r.resource = true;
    if state >= Warning {
        r.since = Some(start);
    }
    rows.push(r);
    if cpu && let Some(temp) = number(&system["temp"], 130.) {
        let measured = crate::comparisons::temperature_stamp(system, temp).unwrap_or_default();
        let now = p["timestamp"].as_i64().unwrap_or(at);
        let probe = system["tempUntil"].is_i64();
        let age = if probe {
            crate::smart_wire::HOST_AGE
        } else {
            181
        };
        if measured <= 0 || measured > now || now - measured >= age {
            let last = (measured > 0 && measured <= now).then_some(measured);
            rows.push(
                Reading::new(
                    id,
                    "Température",
                    last,
                    Level::Unknown,
                    "La température du processeur n’a pas été mesurée récemment.",
                )
                .code("temperature"),
            );
            return;
        }
        let level = level(temp, THERMAL);
        let fact = if level >= Warning {
            "Le processeur signale une température élevée."
        } else {
            "La température du processeur reste sous le seuil d’alerte."
        };
        let mut r = Reading::new(id, "Température", Some(measured), level, fact)
            .code("temperature")
            .detail(format!("Température mesurée de {} °C.", decimal(temp)));
        r.probe = probe;
        r.resource = true;
        rows.push(r);
    }
}
