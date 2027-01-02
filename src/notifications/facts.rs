//! Ne lire aucune phrase du rapport, des fournisseurs ou de l’ancien état.
//! Les avis sont reconstruits à partir des seuls faits encore vérifiables.
use super::{BTreeMap, Kind, Mark, Settings, TimeZone, Timestamp, Value};
use serde::Deserialize;

pub(super) enum Origin {
    Awaiting,
    Opening(bool),
    Recovery(Option<i64>),
    Private,
}

pub(super) struct Cause {
    pub key: String,
    pub mark: Mark,
    pub origin: Origin,
    pub current: bool,
    pub line: String,
}

const SOURCES: &[(&str, &str, &str)] = &[
    ("airvpn", "airvpn", "Tunnel VPN"),
    ("freebox-delta", "freebox-delta", "Connexion Internet"),
    ("raid", "raid", "Ensemble RAID"),
    ("smart", "raid", "Santé des disques"),
    ("dockhand", "dockhand", "Conteneurs"),
    ("c411", "c411", "Transferts"),
    ("cpu", "cpu", "Charge du processeur"),
    ("temperature", "cpu", "Température du processeur"),
    ("ram", "ram", "Utilisation de la mémoire"),
    ("dsm", "dsm", "Ressources du NAS"),
    ("nas_free", "dsm", "Stockage du NAS"),
    ("host_free", "storage", "Stockage de l’hôte"),
    ("local_free", "storage", "Stockage du conteneur"),
    ("portal_free", "storage", "Stockage du portail"),
];

pub(super) fn sources() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    SOURCES
        .iter()
        .copied()
        .chain(crate::report::collection::sources())
}

pub(super) fn public(now: i64, result: &Value, settings: &Settings) -> Vec<Cause> {
    if result["report"]["updatedAt"] != now
        || !result["report"]["validUntil"]
            .as_i64()
            .is_some_and(|t| t > now)
    {
        return vec![];
    }
    let events = result["events"].as_array().map_or(&[][..], Vec::as_slice);
    let mut causes = Vec::new();
    for (key, module, label) in sources() {
        if !settings.modules.iter().any(|m| {
            if module == "galleries" {
                matches!(m.id.as_str(), "radarr" | "sonarr" | "deemix")
            } else {
                m.id == module
            }
        }) {
            continue;
        }
        let trace = &result["memory"][key];
        let origin = trace["continuity"]["origin"].as_i64().filter(|v| *v > 0);
        if origin.is_some_and(|t| t > now || trace["active"] == "ok")
            || (trace["attempt"].as_i64().is_some_and(|at| at > now)
                && trace["active"] == "warning"
                && trace["candidate"] == "unknown")
        {
            // Conserver l’association avec l’ouverture déjà envoyée, sans
            // autoriser de départ à partir d'une mesure encore à revérifier.
            causes.push(Cause {
                key: key.to_owned(),
                mark: Mark {
                    kind: Kind::Info,
                    since: now,
                },
                origin: Origin::Awaiting,
                current: false,
                line: String::new(),
            });
            continue;
        }
        let Some(last) = trace["last"].as_i64().filter(|at| (1..=now).contains(at)) else {
            continue;
        };
        let date = |key: &str| trace[key].as_i64().filter(|t| (1..=last).contains(t));
        let first = origin
            .or_else(|| date("episode_since"))
            .or_else(|| date("since"));
        let (kind, since, text) = match (trace["active"].as_str(), first, date("recovered")) {
            (Some("critical"), Some(since), None) => {
                (Kind::Critical, since, "incident critique confirmé")
            }
            (Some("warning"), Some(since), None) => (Kind::Warning, since, "dégradation confirmée"),
            (Some("ok"), None, Some(at)) if now - at < 86_400 => {
                (Kind::Recovery, at, "rétablissement confirmé")
            }
            (Some("ok"), None, None)
                if matches!(trace["candidate"].as_str(), Some("warning" | "critical")) =>
            {
                // La confirmation d’un nouvel épisode ne doit pas effacer
                // le silence appliqué au dernier avis du même type.
                causes.push(Cause {
                    key: key.to_owned(),
                    mark: Mark {
                        kind: Kind::Info,
                        since: last,
                    },
                    origin: Origin::Awaiting,
                    current: false,
                    line: String::new(),
                });
                continue;
            }
            _ => continue,
        };
        let transition = events
            .iter()
            .find(|e| e["code"] == key && e["level"] == trace["active"] && e["at"] == last);
        // Après --once, accepter uniquement une transition du même épisode
        // et de la même gravité, attesté à nouveau par la mémoire courante.
        let prior = &result["postponed"][key];
        let pending = prior["origin"]
            .as_i64()
            .filter(|t| (1..=since).contains(t))
            .filter(|_| Mark::deserialize(&prior["mark"]).ok() == Some(Mark { kind, since }));
        let origin = if kind == Kind::Recovery {
            Origin::Recovery(
                transition
                    .filter(|e| e["kind"] == "recovery" && since == last)
                    .and_then(|e| e["since"].as_i64())
                    .or(pending)
                    .filter(|t| (1..since).contains(t)),
            )
        } else {
            Origin::Opening(
                transition.is_some_and(|e| e["kind"] == "open" && e["since"] == since)
                    || pending == Some(since),
            )
        };
        let label = crate::report::volume_title(settings, key, label);
        causes.push(Cause {
            key: key.to_owned(),
            mark: Mark { kind, since },
            origin,
            current: date("started").is_some()
                && trace["candidate"] == trace["active"]
                && trace["raid_signal"] == trace["confirmed_raid"],
            line: format!("{label} · {text}."),
        });
    }
    causes
}

fn dollars(amount: u64) -> String {
    format!("{},{:06}", amount / 1_000_000, amount % 1_000_000)
        .trim_end_matches('0')
        .trim_end_matches(',')
        .to_owned()
}

fn decimal(value: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    value.len() <= 32
        && unsigned.split_once('.').map_or_else(
            || digits(unsigned),
            |(integer, fraction)| digits(integer) && digits(fraction),
        )
}

fn private_cause(now: Timestamp, notice: &Value) -> Option<Cause> {
    let provider = notice["provider"].as_str()?;
    let name = match provider {
        "global" => "global",
        "openai" => "OpenAI",
        "anthropic" => "Anthropic",
        "deepseek" => "DeepSeek",
        "openrouter" => "OpenRouter",
        "local" => "local",
        _ => return None,
    };
    let kind = match notice["level"].as_str()? {
        "warning" => Kind::Warning,
        "critical" => Kind::Critical,
        "info" => Kind::Info,
        _ => return None,
    };
    let category = notice["kind"].as_str()?;
    let (since, line) = if category == "balance" {
        let at = notice["at"].as_i64()?;
        let currency = notice["currency"].as_str()?;
        let amount = notice["amount"].as_str()?;
        if provider != "deepseek"
            || kind == Kind::Critical
            || !decimal(amount)
            || !matches!(currency, "USD" | "CNY")
            || at < 1
            || at > now.as_second()
            || now.as_second() - at >= 86_400
        {
            return None;
        }
        let status = if kind == Kind::Warning {
            " · service indisponible"
        } else {
            ""
        };
        (
            at,
            format!(
                "Solde DeepSeek · {} {currency}{status}.",
                amount.replace('.', ",")
            ),
        )
    } else {
        let status = match kind {
            Kind::Critical => "appels suspendus",
            Kind::Warning => "seuil d’alerte atteint",
            Kind::Info | Kind::Recovery => return None,
        };
        let spent = notice["spent"].as_u64()?;
        let limit = notice["limit"].as_u64()?;
        if limit == 0
            || (kind == Kind::Warning
                && (spent >= limit || u128::from(spent) * 5 < u128::from(limit) * 4))
        {
            return None;
        }
        let day = now.as_second() / 86_400 * 86_400;
        let utc = now.to_zoned_datetime(TimeZone::UTC);
        let period = notice["period"].as_str()?;
        match category {
            "quota"
                if provider == "global"
                    && (kind != Kind::Critical || spent >= limit)
                    && notice["unit"] == "requests"
                    && period == utc.date().to_string() =>
            {
                (
                    day,
                    format!("Quota journalier · {spent}/{limit} requêtes engagées, {status}."),
                )
            }
            "budget"
                if notice["unit"] == "microUSD"
                    && period == format!("{:04}-{:02}", utc.year(), utc.month()) =>
            {
                let measured = notice["measured"].as_u64()?;
                let estimated = notice["estimated"].as_u64()?;
                if measured.saturating_add(estimated) != spent {
                    return None;
                }
                (
                    day - i64::from(utc.day() - 1) * 86_400,
                    format!(
                        "Budget {name} · {} USD mesurés et {} USD estimés sur {} USD, {status}.",
                        dollars(measured),
                        dollars(estimated),
                        dollars(limit)
                    ),
                )
            }
            _ => return None,
        }
    };
    Some(Cause {
        key: format!("{category}-{provider}"),
        mark: Mark { kind, since },
        origin: Origin::Private,
        current: true,
        line,
    })
}

pub(super) fn private(now: Timestamp, notices: &Value) -> impl Iterator<Item = Cause> {
    let mut selected = BTreeMap::<String, Cause>::new();
    for item in notices.as_array().into_iter().flatten().take(32) {
        if let Some(cause) = private_cause(now, item)
            && selected.get(&cause.key).is_none_or(|old| {
                (old.mark.since, old.mark.kind) < (cause.mark.since, cause.mark.kind)
            })
        {
            selected.insert(cause.key.clone(), cause);
        }
    }
    selected.into_values()
}
