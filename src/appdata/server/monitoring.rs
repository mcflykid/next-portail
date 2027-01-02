//! Canal privé du monitoring. Aucun chemin d’asset ou de base ne vient du client.
use super::{
    Answer, Arc, Credentials, Handler, Message, Mutex, PathBuf, UnixStream, thread, transport,
};
use crate::{
    appdata::{reglages::api::Reply, session::Request},
    cache::Cache,
    monitoring::allowed,
    monitoring_history::{History, Point},
};
use serde_json::{Value, json};
use std::sync::mpsc::{self, SyncSender};

pub(super) type Queue = SyncSender<(UnixStream, Message)>;

pub(super) fn matches(path: &str) -> bool {
    path == "/monitoring"
        || path.starts_with("/monitoring/")
        || path.starts_with("/api/monitoring/")
}

// Une seule lecture en cours, hors du verrou de session et du fil de connexion.
// La déconnexion et les changements de configuration restent possibles.
pub(super) fn queue(state: Arc<Mutex<Handler>>, cache: Arc<Cache>) -> std::io::Result<Queue> {
    let (sender, receiver) = mpsc::sync_channel::<(UnixStream, Message)>(6);
    thread::Builder::new()
        .name("monitoring-http".into())
        .spawn(move || {
            for (stream, request) in receiver {
                let reply = serve(&state, &cache, &request, || {});
                let _ = transport::send(stream, &reply, false);
            }
        })?;
    Ok(sender)
}

#[derive(PartialEq)]
struct Scope {
    root: PathBuf,
    generation: u64,
    document: [u8; 32],
    revision: String,
    raid: bool,
    docker: bool,
    theme: Value,
    volumes: std::collections::BTreeMap<String, String>,
}

fn access(state: &Mutex<Handler>, message: &Message) -> Result<(Scope, u32), u16> {
    let mut handler = state.lock().map_err(|_| 503u16)?;
    let access = handler.access.as_mut().ok_or(404u16)?;
    let denied = |e| Reply::from(e).status;
    access
        .store
        .sync(Some(Credentials {
            user: &access.user,
            password: &access.password,
        }))
        .map_err(denied)?;
    let req = Request::from_headers(
        message
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str())),
    )
    .map_err(denied)?;
    let remaining = access.store.remaining_ms(req).map_err(denied)?;
    let published = handler.published.as_ref().ok_or(503u16)?;
    // Une lecture différée peut suivre la republication de la configuration.
    // Ne jamais renvoyer la courbe d’un nouveau rôle sous son ancien titre.
    let revision = published.view.revision();
    let mut guards = message
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("x-portal-revision"));
    if let Some((_, guard)) = guards.next()
        && (guard != revision || guards.next().is_some())
    {
        return Err(409);
    }
    let catalog = &published.catalog;
    if !["cpu", "ram", "storage"]
        .iter()
        .all(|id| catalog.active.contains(*id))
    {
        return Err(503);
    }
    Ok((
        Scope {
            root: handler.root.clone(),
            generation: catalog.generation,
            document: catalog.source.ok_or(503u16)?,
            revision: revision.to_owned(),
            raid: catalog.active.contains("raid"),
            docker: catalog.active.contains("dockhand"),
            theme: published.view.appearance()["theme"].clone(),
            volumes: published.view.volumes().clone(),
        },
        remaining,
    ))
}

fn asset(mime: &'static str, content: &[u8]) -> Answer {
    Answer {
        mime,
        body: content.to_owned(),
        ..Answer::empty(200)
    }
}

fn live(cache: &Cache, name: &str, now: i64) -> Option<Value> {
    cache.get(&format!("monitoring.live.{name}")).filter(|v| {
        v["at"].as_i64().is_some_and(|t| t > 0 && t <= now)
            && v["expires"].as_i64().is_some_and(|t| now < t)
    })
}

// Seules deux tendances manquent à l’index public. Une fenêtre ouverte,
// un emprunt du cache et un lecteur borné à l’heure écoulée.
fn summary(scope: &Scope, cache: &Cache, now: i64, remaining: u32) -> Value {
    let mut result = json!({"now":now,"reste_ms":remaining,"expires":now+60});
    if let Some(frame) = live(cache, "system", now) {
        let host = &frame["host"];
        let mut expires = frame["expires"].as_i64().unwrap_or(now);
        if host.is_object() {
            let at = host["at"]
                .as_i64()
                .filter(|at| *at > 0 && *at <= now)
                .unwrap_or_default();
            expires = expires.min(at.saturating_add(crate::smart_wire::HOST_AGE));
        }
        if expires > now {
            result["expires"] = json!(expires);
            result["rx"] = json!(frame["values"]["network.rx"].as_f64().filter(|n| *n >= 0.));
            result["uptime"] = json!(
                frame["values"]["cpu.uptime"]
                    .as_u64()
                    .filter(|n| *n <= now as u64)
            );
        }
    }
    if let Ok(history) = History::reader(&scope.root) {
        for (field, key) in [("network", "network.rx"), ("thermal", "cpu.temperature")] {
            if let Ok(points) = history.read(key, now, (now - 3599).max(0), now + 1) {
                result[field] = Value::Array(
                    points
                        .into_iter()
                        .filter(|v| v.width == 0 && v.samples == 1)
                        .take(60)
                        .map(|v| json!([v.at, v.mean()]))
                        .collect(),
                );
            }
        }
    }
    result
}

// Un numéro hwmon peut être réattribué après redémarrage. N'autoriser
// que les canaux thermiques connus de la trame courante, sur ce démarrage.
fn sensor_start(cache: &Cache, now: i64, key: &str) -> Option<i64> {
    let (chip, channel) = crate::monitoring::sensor(key)?;
    let frame = live(cache, "system", now)?;
    let h = &frame["host"];
    let at = h["at"].as_i64()?;
    if h["state"] != "current"
        || !(1..=now).contains(&at)
        || now - at >= crate::smart_wire::HOST_AGE
    {
        return None;
    }
    let active = h["sensors"]["Ok"]
        .as_array()?
        .iter()
        .any(|s| s["kind"] == "temperature" && s["chip"] == chip && s["channel"] == channel);
    let elapsed = h["uptime"]["Ok"].as_i64()?;
    (active && (0..=at).contains(&elapsed)).then(|| at - elapsed)
}

fn encode_value(value: &impl serde::Serialize) -> Result<Vec<u8>, u16> {
    serde_json::to_vec(value).map_err(|_| 503u16)
}

// Les six nombres de chaque relevé sont écrits sans tableau JSON intermédiaire.
fn rows<S: serde::Serializer>(points: &[Point], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
        points
            .iter()
            .map(|p| (p.at, p.width, p.mean(), p.minimum, p.maximum, p.samples)),
    )
}
#[derive(serde::Serialize)]
struct Series<'a> {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    coverage: Vec<[i64; 3]>,
    from: i64,
    #[serde(serialize_with = "rows")]
    points: &'a [Point],
    to: i64,
}
fn series(from: i64, to: i64, points: &[Point]) -> Series<'_> {
    // Deux mots de 30 bits restent exacts en JavaScript.
    let coverage = points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            p.minutes
                .map(|bits| [i as i64, bits & ((1 << 30) - 1), bits >> 30])
        })
        .collect();
    Series {
        coverage,
        from,
        points,
        to,
    }
}

fn seconds(period: &str) -> Result<i64, u16> {
    Ok(match period {
        "1m" => 60,
        "1h" => 3600,
        "12h" => 12 * 3600,
        "24h" => 86400,
        "7d" => 7 * 86400,
        "30d" => 30 * 86400,
        "60d" => crate::monitoring_history::RETENTION,
        _ => return Err(400),
    })
}

// Seul un inventaire effectivement consulté peut ouvrir des pages. La clé de
// lecture et les bornes meurent avec la trame d’origine, y compris au réveil.
fn remember(scope: &Scope, cache: &Cache, frame: &Value, cohort: &str, now: i64) {
    let key = format!("monitoring.live.services.page.{cohort}");
    if cache.get(&key).is_some() {
        return;
    }
    let Some((at, end)) = frame["at"].as_i64().zip(frame["expires"].as_i64()) else {
        return;
    };
    if !(1..=crate::smart_wire::containers::FRESH + 1).contains(&(end - at)) || now >= end {
        return;
    }
    let through = History::reader(&scope.root)
        .and_then(|db| db.container_end(at))
        .ok();
    let pin = json!({"at":at,"expires":end,"through":through,"_line":frame["_line"],
        "_scope":frame["_scope"],"count":frame["containers"].as_array().map(Vec::len)});
    cache.put(&key, pin, (end - now) as u64, None);
}

fn docker_revision(
    message: &Message,
    scope: &Scope,
    cache: &Cache,
    now: i64,
) -> Result<Option<Value>, u16> {
    let Some(suffix) = message.path.strip_prefix("/api/monitoring/docker") else {
        return Ok(None);
    };
    if !scope.docker || (!suffix.is_empty() && !suffix.starts_with('/')) {
        return Ok(None);
    }
    let current = live(cache, "services", now);
    if suffix.matches('/').count() != 3 {
        return Ok(current.and_then(|v| v.get("cohort").cloned()));
    }
    let mut guards = message
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("x-portal-cohort"));
    let (_, token) = guards.next().ok_or(412u16)?;
    if !message
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("x-portal-revision"))
        || guards.next().is_some()
        || !crate::smart_wire::containers::token(token)
    {
        return Err(412);
    }
    let live_line = current
        .as_ref()
        .and_then(|v| v["_line"].as_str())
        .ok_or(412u16)?;
    let pin = live(cache, &format!("services.page.{token}"), now)
        .filter(|p| p["_line"] == live_line)
        .ok_or(412u16)?;
    Ok(Some(pin))
}

fn docker_page(
    scope: &Scope,
    frame: &Value,
    now: i64,
    metric: &str,
    period: &str,
    offset: &str,
) -> Result<Vec<u8>, u16> {
    use crate::{
        monitoring::containers::Range,
        monitoring_history::{ContainerWindow, RETENTION},
    };
    let metric = match metric {
        "cpu" => 0,
        "memory" => 1,
        "network" => 2,
        "disk" => 3,
        _ => return Err(404),
    };
    let seconds = seconds(period)?;
    let start = offset
        .parse::<usize>()
        .ok()
        .filter(|n| n.to_string() == offset)
        .ok_or(400u16)?;
    let upper = frame["through"].as_i64().ok_or(503u16)?;
    let expiry = frame["expires"].as_i64().ok_or(503u16)?;
    let at = frame["at"].as_i64().ok_or(503u16)?;
    let rows: Vec<Option<Range>> =
        serde_json::from_value(frame["_scope"].clone()).map_err(|_| 503u16)?;
    if start >= rows.len()
        || rows.len() > crate::smart_wire::containers::ROWS
        || frame["count"].as_u64() != Some(rows.len() as u64)
    {
        return Err(400);
    }
    let to = at + 1;
    let from = (to - seconds).max(0);
    // Une borne constante qui restera conforme aux 60 jours jusqu’à l’expiration.
    let window = ContainerWindow {
        now,
        begin: from.max(expiry - 1 - RETENTION),
        end: to,
        hourly: seconds > 86400,
        metric,
    };
    let count = window.page_size();
    if count == 0 {
        return Err(400);
    }
    let end = (start + count).min(rows.len());
    let keys = rows[start..end]
        .iter()
        .map(|row| {
            let (key, since, network, disk) = (*row)?;
            let first = match metric {
                2 => network?,
                3 => disk?,
                _ => since,
            };
            Some((key, first))
        })
        .collect::<Vec<_>>();
    let sets = if upper <= window.begin {
        keys.iter().map(|_| Vec::new()).collect()
    } else {
        let history = History::reader(&scope.root).map_err(|_| 503u16)?;
        history
            .read_containers(
                ContainerWindow {
                    end: upper.min(to),
                    ..window
                },
                &keys,
            )
            .map_err(|_| 503u16)?
    };
    #[derive(serde::Serialize)]
    struct Page<'a> {
        start: usize,
        next: Option<usize>,
        items: Vec<Series<'a>>,
    }
    encode_value(&Page {
        start,
        next: (end < rows.len()).then_some(end),
        items: sets.iter().map(|points| series(from, to, points)).collect(),
    })
}

fn data(
    scope: &Scope,
    cache: &Cache,
    path: &str,
    now: i64,
    remaining: u32,
    anchor: Option<&Value>,
) -> Result<Vec<u8>, u16> {
    if path == "/api/monitoring/summary" {
        return encode_value(&summary(scope, cache, now, remaining));
    }
    let q = path
        .strip_prefix("/api/monitoring/")
        .ok_or(404u16)?
        .split('/')
        .collect::<Vec<_>>();
    let source = match q.first().copied() {
        Some("cpu" | "ram" | "network") => "system",
        Some("storage") => "volumes",
        Some("raid") if scope.raid => "volumes",
        Some("docker") if scope.docker => "services",
        _ => return Err(404),
    };
    let from_host = source == "volumes" && q[0] == "storage" && !scope.volumes.is_empty();
    let permitted = |key: &str| {
        if q[0] != "storage" {
            return true;
        }
        let role = key.split('_').next().unwrap_or_default();
        if from_host {
            scope.volumes.contains_key(role)
        } else {
            role != "data" && !crate::monitoring::volume_io(key)
        }
    };
    match q.as_slice() {
        [section] => {
            let mut view = json!({"at":null,"values":{},"now":now,"reste_ms":remaining,
                "theme":scope.theme,"raid_declare":scope.raid,"docker":scope.docker});
            if *section == "cpu" {
                view["revision"] = json!(scope.revision);
            }
            if from_host {
                view["volumes"] = json!(scope.volumes);
            }
            let primary = live(cache, source, now);
            let standalone = if *section == "storage" && !scope.raid {
                live(cache, "system", now).filter(|v| v["standalone"].is_array())
            } else {
                None
            };
            let Some(frame) = primary.as_ref().or(standalone.as_ref()) else {
                return encode_value(&view);
            };
            // La dernière lecture d’espace ou de SMART ne redonne pas vie à md ni aux E/S.
            let block_at = crate::monitoring::block_time(&frame["storage_at"], now);
            let block_expired = frame.get("storage_at").is_some() && block_at.is_none();
            let counters = matches!(*section, "cpu" | "ram") && frame.get("system_at").is_some();
            let until = crate::monitoring::counters_until(&frame["system_at"], now);
            let expired = counters && until.is_none();
            for (id, v) in frame["values"].as_object().into_iter().flatten() {
                if let Some((group, key)) = id.split_once('.')
                    && group == *section
                    && (!expired
                        || (group == "cpu"
                            && (matches!(key, "uptime" | "temperature")
                                || key.starts_with("sensor"))))
                    && !(block_expired
                        && (group == "raid"
                            || (group == "storage" && crate::monitoring::volume_io(key))))
                    && allowed(group, key)
                    && permitted(key)
                    && v.is_number()
                {
                    view["values"][key] = v.clone();
                }
            }
            let mut expires = frame["expires"].as_i64().unwrap_or(now);
            if counters && let Some(end) = until {
                expires = expires.min(end);
            }
            let mut volume_at = None;
            if *section == "storage" {
                if from_host {
                    use crate::smart_wire::HOST_AGE;
                    volume_at = frame["volume_at"]
                        .as_i64()
                        .filter(|t| *t > 0 && *t <= now && now - *t < HOST_AGE);
                    for key in scope.volumes.keys() {
                        if let Some(
                            s @ ("missing" | "denied" | "unsupported" | "unknown" | "stale"
                            | "unavailable"),
                        ) = frame["volume_status"][key].as_str()
                        {
                            view["issues"][key] = json!(s);
                        }
                    }
                    if let Some(at) = volume_at {
                        expires = expires.min(at.saturating_add(HOST_AGE));
                        // L'espace et les compteurs bloc ont des cadences indépendantes.
                        if let Some(io_at) = block_at
                            && view["values"].as_object().is_some_and(|values| {
                                values.keys().any(|key| crate::monitoring::volume_io(key))
                            })
                        {
                            view["ioAt"] = json!(io_at);
                            view["ioUntil"] = json!(
                                expires.min(io_at.saturating_add(crate::monitoring::BLOCK_AGE))
                            );
                        }
                        if scope.raid
                            && !block_expired
                            && let Some(role) = frame["volume_raid"].as_str()
                            && scope.volumes.contains_key(role)
                        {
                            view["volume_raid"] = json!(role);
                        }
                    } else {
                        view["values"] = json!({});
                    }
                } else if frame.get("volume_at").is_some() {
                    view["values"] = json!({});
                }
            }
            if matches!(*section, "cpu" | "network") && frame["host"].is_object() {
                use crate::smart_wire::HOST_AGE;
                let host = &frame["host"];
                if let Some(at) = host["at"]
                    .as_i64()
                    .filter(|t| *t > 0 && *t <= now && now - *t < HOST_AGE)
                {
                    expires = expires.min(at.saturating_add(HOST_AGE));
                    view["host"] = if *section == "cpu" {
                        json!({"state":"current","at":at,"uptime":host["uptime"],"sensors":host["sensors"]})
                    } else {
                        json!({"state":"current","at":at,"link":host["link"]})
                    };
                } else {
                    view["host"] = json!({"state":if host["state"]=="unavailable" {"unavailable"} else {"stale"}});
                    if *section == "network" {
                        view["values"] = json!({});
                    } else if let Some(fields) = view["values"].as_object_mut() {
                        fields.remove("temperature");
                        fields.retain(|name, _| !name.starts_with("sensor"));
                        fields.remove("uptime");
                    }
                }
            }
            if *section == "docker" {
                view["containers"] = frame["containers"].clone();
                if let Some(cohort) = frame["cohort"].as_str() {
                    remember(scope, cache, frame, cohort, now);
                    view["cohort"] = json!(cohort);
                }
            }
            if *section == "raid" {
                view["raid"] = if block_expired {
                    json!("unknown")
                } else {
                    frame["raid"].clone()
                };
                if let Some(at) = block_at {
                    view["raidUntil"] = json!(at.saturating_add(crate::monitoring::BLOCK_AGE));
                }
                if !block_expired && let Some(info) = frame.get("array") {
                    view["array"] = info.clone();
                }
                view["disks"] = frame["disks"].clone();
            } else if let Some(s) = &standalone {
                view["disks"] = s["standalone"].clone();
                expires = expires.min(s["expires"].as_i64().unwrap_or(now));
            }
            let mut last_smart = None;
            if let Some(disks) = view.get_mut("disks").and_then(Value::as_array_mut) {
                // Sans grappe, la sonde suit le cycle système, indépendant des volumes.
                let disk_at = standalone.as_ref().unwrap_or(frame)["at"].as_i64();
                for disk in disks {
                    if *section == "raid" && block_expired {
                        disk["state"] = json!("unknown");
                        if let Some(row) = disk.as_object_mut() {
                            row.remove("display");
                            if row.get("smartAt").is_none_or(|t| !t.is_i64()) {
                                row.remove("size");
                            }
                        }
                    }
                    let has_verdict = disk["ok"].is_boolean()
                        || matches!(disk["smart"].as_str(), Some("passed" | "failed"));
                    if disk["smartAt"].as_i64().map_or(has_verdict, |t| {
                        !crate::smart_wire::fresh(t, now) || disk_at.is_none_or(|at| t > at)
                    }) {
                        disk["smart"] = json!("stale");
                        disk["temp"] = Value::Null;
                        disk["size"] = Value::Null;
                        disk["ok"] = Value::Null;
                        disk["smartAt"] = Value::Null;
                        if let Some(obj) = disk.as_object_mut() {
                            obj.remove("power");
                        }
                    } else if let Some(at) = disk["smartAt"].as_i64() {
                        last_smart = last_smart.max(Some(at));
                        // L'échéance d'un disque n'invalide ni les autres ni l'état md.
                        let until = at.saturating_add(crate::smart_wire::MAX_AGE);
                        if until < expires {
                            disk["smartUntil"] = json!(until);
                        }
                    }
                }
            }
            // L’horodatage de la RAM ne prouve aucune observation CPU ou réseau.
            if view["values"].as_object().is_some_and(|v| !v.is_empty())
                || view["containers"].is_array()
                || view["raid"].as_str().is_some_and(|v| v != "unknown")
            {
                view["at"] = if let Some(stamp) = volume_at {
                    json!(stamp)
                } else if *section == "raid"
                    && let Some(at) = block_at
                {
                    json!(at)
                } else if (*section == "network" || expired) && view["host"]["at"].is_i64() {
                    view["host"]["at"].clone()
                } else {
                    frame["at"].clone()
                };
                view["expires"] = json!(expires);
            } else if view["host"]["at"].is_i64() {
                view["at"] = view["host"]["at"].clone();
                view["expires"] = json!(expires);
            } else if view["disks"].is_array() {
                // Une tentative ou une mise en veille ne date pas une mesure.
                view["at"] = json!(last_smart);
                view["expires"] = json!(expires);
            }
            encode_value(&view)
        }
        ["docker", metric, period, offset] => {
            docker_page(scope, anchor.ok_or(412u16)?, now, metric, period, offset)
        }
        [section, metric, period] if allowed(section, metric) && permitted(metric) => {
            if *section == "docker"
                && !live(cache, "services", now).is_some_and(|v| v["containers"].is_array())
            {
                return Err(503);
            }
            let seconds = seconds(period)?;
            let end = now + 1;
            let start = (end - seconds).max(0);
            let prefix = if from_host { "host." } else { "" };
            let name = format!("{prefix}{section}.{metric}");
            let lower = if *section == "cpu" && metric.starts_with("sensor") {
                start.max(sensor_start(cache, now, metric).ok_or(404u16)?)
            } else {
                start
            };
            let history = History::reader(&scope.root).map_err(|_| 503u16)?;
            let points = history.read(&name, now, lower, end).map_err(|_| 503u16)?;
            encode_value(&series(start, end, &points))
        }
        _ => Err(404),
    }
}

fn serve(state: &Mutex<Handler>, cache: &Cache, message: &Message, after: impl FnOnce()) -> Answer {
    const HTML: &str = "text/html; charset=utf-8";
    let run = || -> Result<Answer, u16> {
        if message.method != "GET" {
            return Err(405);
        }
        if !message.body.is_empty() {
            return Err(400);
        }
        let (scope, remaining) = access(state, message)?;
        let now = jiff::Timestamp::now().as_second();
        let cohort = docker_revision(message, &scope, cache, now)?;
        let answer = match message.path.as_str() {
            "/monitoring" => asset(HTML, include_bytes!("monitoring/index.html")),
            "/monitoring/app.js" => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("monitoring/app.js"),
            ),
            "/monitoring/inter.woff2" => {
                asset("font/woff2", include_bytes!("monitoring/inter.woff2"))
            }
            "/monitoring/app.css" => asset(
                "text/css; charset=utf-8",
                include_bytes!("monitoring/app.css"),
            ),
            path => Answer {
                body: data(&scope, cache, path, now, remaining, cohort.as_ref())?,
                ..Answer::empty(200)
            },
        };
        after();
        if access(state, message)?.0 != scope {
            return Err(409);
        }
        if cohort != docker_revision(message, &scope, cache, jiff::Timestamp::now().as_second())? {
            return Err(412);
        }
        Ok(answer)
    };
    match run(){
        Ok(reply)=>reply,
        Err(status @ (401|404)) if message.path=="/monitoring"=>Answer{
            status,mime:HTML,
            body:"<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Accès privé</title><p>Connectez-vous dans Réglages, puis rouvrez le monitoring.</p><a href=\"/\">Retour au portail</a></html>".as_bytes().to_vec(),
            ..Answer::empty(status)
        },
        Err(status)=>Answer::empty(status),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Access, Catalog, Collections, Published, SessionStore, View, exchange};
    use super::*;
    use crate::{
        monitoring_history::{FILE, Sample},
        settings::EXAMPLE,
    };
    use sha2::{Digest, Sha256};
    use std::{
        io::{Read, Write},
        time::Duration,
    };

    const ORIGIN: &str = "https://portail.invalid";
    fn request(method: &str, path: &str) -> Message {
        Message {
            method: method.into(),
            path: path.into(),
            headers: vec![
                ("Host".into(), "portail.invalid".into()),
                ("Sec-Fetch-Site".into(), "same-origin".into()),
            ],
            body: Vec::new(),
        }
    }
    fn fixture() -> (tempfile::TempDir, Arc<Mutex<Handler>>, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let packs = Collections::default();
        std::fs::write(dir.path().join("config.yaml"), EXAMPLE).unwrap();
        let mut catalog = Catalog::capture(
            ["cpu", "ram", "storage"].map(str::to_owned).into(),
            1,
            &packs,
        );
        catalog.source = Some(Sha256::digest(EXAMPLE.as_bytes()).into());
        let view = View::read(EXAMPLE.as_bytes(), &catalog, &[1; 32]).unwrap();
        let (user, password) = crate::appdata::session::tests::generate();
        let mut login = request("POST", "/api/reglages/login");
        login.headers.extend([
            ("Origin".into(), ORIGIN.into()),
            ("Content-Type".into(), "application/json".into()),
        ]);
        login.body = json!({"utilisateur":user,"mot_de_passe":password})
            .to_string()
            .into_bytes();
        let mut handler = Handler {
            root: dir.path().to_owned(),
            key: [1; 32],
            published: Some(Published::new(catalog, view, packs)),
            access: Some(Access {
                user,
                password,
                alerts: Arc::default(),
                store: SessionStore::new(ORIGIN).unwrap(),
            }),
            edits: 0,
        };
        let answer = handler.route(&login);
        assert_eq!(answer.status, 200);
        let cookie = answer.cookie.unwrap().split(';').next().unwrap().to_owned();
        let json: Value = serde_json::from_slice(&answer.body).unwrap();
        (
            dir,
            Arc::new(Mutex::new(handler)),
            cookie,
            json["csrf"].as_str().unwrap().to_owned(),
        )
    }
    #[test]
    fn private_alerts_require_current_policy_owner_and_real_occurrence() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, state, cookie, csrf) = fixture();
        let root = dir.path();
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut handler = state.lock().unwrap();
        let catalog = &mut handler.published.as_mut().unwrap().catalog;
        catalog.active.insert("alerts".into());
        let source = catalog.source;
        let now = jiff::Timestamp::now().as_second();
        let mut report = json!({"report":{"updatedAt":now,"validUntil":now+120,"incidents":[
            {"title":"Volume du NAS","level":"critical","at":now,"text":"Proche du seuil"}]},
            "memory":{"nas_free":{"policy":[60,60,85,95],"since":now-60,"active":"critical"}},
            "_incidentCodes":["nas_free"]});
        let shared = handler.access.as_ref().unwrap().alerts.clone();
        let mut display = crate::appdata::alertes::Display::open(root).unwrap();
        display.project(root, source, &mut report);
        *shared.lock().unwrap() = Some(display);
        let mut get = request("GET", "/api/alertes");
        get.headers.push(("Cookie".into(), cookie));
        let answer = handler.route(&get);
        assert_eq!(answer.status, 200);
        let mut raw = Vec::new();
        transport::send(&mut raw, &answer, false).unwrap();
        let public_headers = String::from_utf8(raw).unwrap().to_lowercase();
        assert!(public_headers.contains("cache-control: no-store"));
        let view: Value = serde_json::from_slice(&answer.body).unwrap();
        assert!(view["csrf"] == csrf && view["alertes"][0]["masquee"] == false);
        assert!(!view.to_string().contains("nas_free"));
        let mut patch = request("PATCH", "/api/alertes");
        patch.headers = get.headers.clone();
        patch.headers.extend([
            ("Origin".into(), ORIGIN.into()),
            ("Content-Type".into(), "application/json".into()),
            ("X-Csrf-Token".into(), csrf),
        ]);
        let payload = |id: &Value| json!({"id":id,"masquer":true}).to_string().into_bytes();
        patch.body = payload(&json!("obsolete"));
        assert_eq!(handler.route(&patch).status, 409);
        patch.body = payload(&view["alertes"][0]["id"]);
        let config = root.join("config.yaml");
        std::fs::write(&config, format!("{EXAMPLE}\n")).unwrap();
        assert_eq!(handler.route(&patch).status, 409);
        std::fs::write(&config, EXAMPLE).unwrap();
        let saved = handler.route(&patch);
        assert_eq!(saved.status, 200);
        assert!(
            serde_json::from_slice::<Value>(&saved.body).unwrap()["alertes"][0]["masquee"] == true
        );
        assert_eq!(handler.route(&patch).status, 409);
        assert_eq!(std::fs::read(config).unwrap(), EXAMPLE.as_bytes());
        assert_eq!(handler.edits, 0);
        let mut logout = request("POST", "/api/reglages/logout");
        logout.headers = patch.headers.clone();
        logout.body = b"{}".to_vec();
        assert_eq!(handler.route(&logout).status, 204);
        for request in [get, patch] {
            let answer = handler.route(&request);
            assert_eq!(answer.status, 401);
            assert!(answer.body.is_empty());
        }
    }

    #[test]
    fn private_monitoring_keeps_the_declared_volume_scope_between_requests() {
        let (root, state, cookie, _) = fixture();
        let cache = Cache::default();
        let now = jiff::Timestamp::now().as_second();
        let at = now - 60;
        let mut writer = History::open(&root.path().join(FILE)).unwrap();
        writer
            .record(
                now,
                &[
                    Sample {
                        series: "storage.root_used",
                        at,
                        value: 12.,
                    },
                    Sample {
                        series: "host.storage.root_used",
                        at,
                        value: 85.,
                    },
                ],
            )
            .unwrap();
        let mut get = request("GET", "/api/monitoring/cpu");
        get.headers.push(("Cookie".into(), cookie));
        let read = |q: &Message| {
            let ans = serve(&state, &cache, q, || {});
            assert_eq!(ans.status, 200);
            serde_json::from_slice::<Value>(&ans.body).unwrap()
        };
        let prior = read(&get)["revision"].as_str().unwrap().to_owned();
        assert_eq!(prior.len(), 43);
        get.headers
            .push(("X-Portal-Revision".into(), prior.clone()));
        get.path = "/api/monitoring/storage".into();
        assert!(read(&get)["volumes"].is_null());
        get.path = "/api/monitoring/storage/root_used/1h".into();
        assert_eq!(read(&get)["points"][0][2], 12.);
        // La grille contient les mêmes modules après la déclaration de la
        // racine hôte. Le nom de la série est inchangé, son origine diffère.
        {
            let mut s = state.lock().unwrap();
            let document =
                EXAMPLE.replacen("\nversion: 1", "\nversion: 1\nvolumes: {root: Système}", 1);
            let mut catalog = s.published.as_ref().unwrap().catalog.clone();
            catalog.source = Some(Sha256::digest(document.as_bytes()).into());
            let view = View::read(document.as_bytes(), &catalog, &s.key).unwrap();
            s.published = Some(Published::new(catalog, view, Collections::default()));
        }
        let mixed = serve(&state, &cache, &get, || {});
        assert_eq!(mixed.status, 409);
        assert!(mixed.body.is_empty());
        get.headers.pop();
        get.path = "/api/monitoring/cpu".into();
        let current = read(&get)["revision"].as_str().unwrap().to_owned();
        assert_ne!(current, prior);
        get.headers
            .push(("x-portal-revision".into(), current.clone()));
        get.path = "/api/monitoring/storage".into();
        assert_eq!(read(&get)["volumes"]["root"], "Système");
        get.path = "/api/monitoring/storage/root_used/1h".into();
        assert_eq!(read(&get)["points"][0][2], 85.);
        get.headers.push(("X-Portal-Revision".into(), current));
        assert_eq!(serve(&state, &cache, &get, || {}).status, 409);
    }

    #[test]
    fn private_monitoring_only_authorizes_the_declared_volumes() {
        let scope = Scope {
            root: PathBuf::new(),
            generation: 1,
            document: [0; 32],
            revision: "a".repeat(43),
            raid: false,
            docker: false,
            theme: Value::Null,
            volumes: [
                ("data".into(), "Images".into()),
                ("home".into(), "Home".into()),
            ]
            .into(),
        };
        let cache = Cache::default();
        cache.put(
            "monitoring.live.volumes",
            json!({"at":150,"expires":400,"volume_at":120,
            "volume_status":{"data":"denied","root":"missing","home":"/private/path"},
            "values":{"storage.root":70,"storage.home":0,"storage.home_read":2,"storage.root_read":8,"storage.home_bad":9,"storage.secret":4,"raid.synced":3}}),
            120,
            None,
        );
        let get = |q, now| {
            data(&scope, &cache, q, now, 120, None)
                .map(|body| serde_json::from_slice::<Value>(&body).unwrap())
        };
        let view = get("/api/monitoring/storage", 160).unwrap();
        assert_eq!(view["values"], json!({"home":0,"home_read":2}));
        assert_eq!(get("/api/monitoring/storage/root_read/1h", 160), Err(404));
        assert_eq!(get("/api/monitoring/storage/home_bad/1h", 160), Err(404));
        assert_eq!(view["volumes"]["data"], "Images");
        assert_eq!(view["issues"], json!({"data":"denied"}));
        assert_eq!(view["at"], 120);
        assert_eq!(view["expires"], 210);
        assert_eq!(
            get("/api/monitoring/storage", 210).unwrap()["values"],
            json!({})
        );
        assert_eq!(get("/api/monitoring/storage/root/1h", 160), Err(404));
    }

    #[test]
    fn private_monitoring_uses_a_local_authenticated_font() {
        let (_root, state, cookie, _) = fixture();
        let cache = Cache::default();
        let mut r = request("GET", "/monitoring/inter.woff2");
        assert_eq!(serve(&state, &cache, &r, || {}).status, 401);
        r.headers.push(("Cookie".into(), cookie));
        let res = serve(&state, &cache, &r, || {});
        assert_eq!(res.status, 200);
        assert_eq!(res.mime, "font/woff2");
        assert!(res.body.starts_with(b"wOF2"));
        assert_eq!(res.body.len(), 345588);
        let mut wire = Vec::new();
        transport::send(&mut wire, &res, false).unwrap();
        let boundary = wire.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let headers = std::str::from_utf8(&wire[..boundary]).unwrap();
        assert!(headers.starts_with("HTTP/1.1 200 "));
        assert!(headers.lines().any(|h| h == "Content-Type: font/woff2"));
        assert!(headers.lines().any(|h| h == "Cache-Control: no-store"));
        assert!(
            headers
                .lines()
                .any(|h| h == "X-Content-Type-Options: nosniff")
        );
        assert_eq!(&wire[boundary + 4..], &res.body);
        r.path = "/monitoring/other.woff2".into();
        assert_eq!(serve(&state, &cache, &r, || {}).status, 404);
    }

    #[test]
    fn private_monitoring_socket_routes_and_no_store() {
        let (root, state, cookie, _) = fixture();
        let cache = Arc::new(Cache::default());
        let now = jiff::Timestamp::now().as_second();
        cache.put(
            "monitoring.live.system",
            json!({"at":now-5,"expires":now+60,
            "values":{"cpu.busy":0,"ram.percent":88,"cpu.secret":19},"secret":true}),
            60,
            None,
        );
        let worker = queue(state.clone(), cache.clone()).unwrap();
        let get = |path: &str, headers: &str| {
            let (mut client, server) = UnixStream::pair().unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            write!(
                client,
                "GET {path} HTTP/1.1\r\nHost: portail.invalid\r\n{headers}\r\n"
            )
            .unwrap();
            exchange(server, &state, &worker).unwrap();
            let mut answer = String::new();
            client.read_to_string(&mut answer).unwrap();
            assert!(answer.contains("Cache-Control: no-store\r\n"));
            assert!(answer.contains("X-Content-Type-Options: nosniff\r\n"));
            assert!(!answer.contains(&cookie));
            let (head, body) = answer.split_once("\r\n\r\n").unwrap();
            (head.to_owned(), body.to_owned())
        };
        let auth = format!("Cookie: {cookie}\r\nSec-Fetch-Site: same-origin\r\n");
        for (path, mime) in [
            ("/monitoring", "text/html"),
            ("/monitoring/app.js", "text/javascript"),
            ("/monitoring/app.css", "text/css"),
            ("/api/monitoring/cpu", "application/json"),
        ] {
            let (head, body) = get(path, "");
            assert!(head.starts_with("HTTP/1.1 401"));
            assert!(!body.contains("cpu.busy"));
            let (head, body) = get(path, &auth);
            assert!(head.starts_with("HTTP/1.1 200"));
            assert!(head.contains(&format!("Content-Type: {mime}")));
            if path == "/api/monitoring/cpu" {
                let result: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(result["values"], json!({"busy":0}));
                assert_eq!(result["raid_declare"], false);
                assert!(result["reste_ms"].as_u64().unwrap() <= 300000);
            }
        }
        assert!(!root.path().join(FILE).exists());
        let (_, body) = get("/api/monitoring/network", &auth);
        let empty: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(empty["values"], json!({}));
        assert!(empty["at"].is_null());
        // Les emplacements explicitement suivis restent privés et ne déclarent pas de grappe.
        cache.put("monitoring.live.system",json!({"at":now-3,"expires":now+60,
            "standalone":[{"slot":1,"smart":"failed","ok":false,"smartAt":now-30,"temp":44,"size":128},
                {"slot":2,"smart":"passed","ok":true,"smartAt":now-4000,"temp":39,"size":64,"power":{"kind":"ata","cycles":0}},
                {"slot":3,"smart":"passed","ok":true,"temp":44},
                {"slot":4,"smart":"passed","ok":true,"smartAt":now-1}]}),60,None);
        let (_, body) = get("/api/monitoring/storage", &auth);
        let storage: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(storage["disks"][0]["ok"], false);
        assert_eq!(storage["at"], now - 30, "pas la date du cycle CPU");
        for disk in storage["disks"].as_array().unwrap().iter().skip(1) {
            assert_eq!(disk["smart"], "stale");
            for key in ["size", "ok", "temp", "smartAt", "power"] {
                assert!(disk[key].is_null());
            }
        }
        assert_eq!(storage["raid_declare"], false);
        assert!(storage.get("raid").is_none());

        // Sans RAID, les disques sont lus au cycle système, pas au cycle des volumes.
        for at in [now - 45, now] {
            cache.put(
                "monitoring.live.volumes",
                json!({"at":at,"expires":now+90,"values":{"storage.root":0}}),
                120,
                None,
            );
            let (_, body) = get("/api/monitoring/storage", &auth);
            let mixed: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(mixed["values"]["root"], 0);
            assert_eq!(mixed["at"], at);
            assert_eq!(mixed["expires"], now + 60);
            assert_eq!(mixed["disks"], storage["disks"]);
        }
        cache.invalidate("monitoring.live.volumes");
        cache.put(
            "monitoring.live.system",
            json!({"at":now-3,"expires":now+60,
            "standalone":[{"slot":1,"smart":"standby","ok":null}]}),
            60,
            None,
        );
        let (_, body) = get("/api/monitoring/storage", &auth);
        let skipped: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(skipped["disks"][0]["smart"], "standby");
        assert!(skipped["at"].is_null() && skipped["disks"][0]["smartAt"].is_null());
        assert!(
            get("/api/monitoring/raid", &auth)
                .0
                .starts_with("HTTP/1.1 404")
        );
        for other in ["cpu", "ram", "network"] {
            let (_, body) = get(&format!("/api/monitoring/{other}"), &auth);
            assert!(!body.contains("smart") && !body.contains("disks"));
        }
        cache.put("monitoring.live.system",json!({"at":now-5,"expires":now+60,
            "values":{"cpu.uptime":120,"network.rx":0,"network.tcp_established":0,"network.tcp_time_wait":15},"host":{"state":"current","at":now-20,
            "uptime":{"Ok":120},"link":{"Ok":"down"},"sensors":{"Err":"denied"},"private":"forbidden"}}),60,None);
        for section in ["cpu", "network", "ram"] {
            let (_, body) = get(&format!("/api/monitoring/{section}"), &auth);
            let v: Value = serde_json::from_str(&body).unwrap();
            assert!(!body.contains("forbidden"));
            assert_eq!(v["host"]["link"].is_object(), section == "network");
            if section == "network" {
                assert_eq!(v["values"]["tcp_established"], 0);
                assert_eq!(v["values"]["tcp_time_wait"], 15);
                assert_eq!(v["at"], now - 20);
            } else {
                assert!(v["values"]["tcp_established"].is_null());
            }
            assert_eq!(v["host"]["uptime"].is_object(), section == "cpu");
            if section == "ram" {
                assert!(v["host"].is_null());
            }
        }
        cache.put(
            "monitoring.live.system",
            json!({"at":now-5,"expires":now+60,
            "values":{"cpu.uptime":1,"cpu.busy":0,"cpu.temperature":45,"network.tx":4,"network.tcp_established":1},
            "host":{"state":"current","at":now-100}}),
            60,
            None,
        );
        let (_, body) = get("/api/monitoring/cpu", &auth);
        let snapshot: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(snapshot["values"], json!({"busy":0}));
        assert_eq!(snapshot["host"]["state"], "stale");
        let (_, body) = get("/api/monitoring/network", &auth);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["values"],
            json!({})
        );
        for path in [
            "/api/monitoring/raid",
            "/api/monitoring/raid/progress/1h",
            "/api/monitoring/cpu/percent/1h",
            "/api/monitoring/cpu/core32/1h",
            "/api/monitoring/network/token/60d",
            "/api/monitoring/network/tcp_connections/1h",
            "/api/monitoring/cpu/busy/61d",
            "/api/monitoring/cpu?debug",
            "/monitoring/../config.yaml",
            "/api/monitoring/docker",
        ] {
            let (head, body) = get(path, &auth);
            assert!(head.starts_with("HTTP/1.1 40"), "{path}");
            assert!(body.is_empty());
        }
        let (denied, body) = get(
            "/api/monitoring/cpu",
            &format!("Cookie: {cookie}\r\nSec-Fetch-Site: cross-site\r\n"),
        );
        assert!(denied.starts_with("HTTP/1.1 403") && body.is_empty());
        assert!(!root.path().join(FILE).exists());
        cache.put(
            "monitoring.live.system",
            json!({"at":now-500,"expires":now-30,"values":{"cpu.busy":91}}),
            60,
            None,
        );
        let (_, body) = get("/api/monitoring/cpu", &auth);
        let result: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(result["values"], json!({}));
        assert!(result["at"].is_null());
    }

    #[test]
    fn private_monitoring_counters_expire_before_host_sensors() {
        let (root, state, cookie, _) = fixture();
        let mut get = request("GET", "/api/monitoring/cpu");
        get.headers.push(("Cookie".into(), cookie));
        let (scope, _) = access(&state, &get).unwrap();
        let mut ctx = crate::Context::mock(102, |_, _| panic!("accès extérieur"));
        ctx.active = Some(Arc::new(["cpu".to_owned(), "ram".to_owned()].into()));
        let mut frame = json!({"system":{"_sampleAt":100,"cpu":100,"ram":25},
          "_monitoring":{"cpu.busy":100,"cpu.load5":1,"cpu.core1":50,"cpu.uptime":38,"cpu.temperature":42,
          "ram.percent":25,"ram.swap_out":0,"network.rx":0,
          "host":{"state":"current","at":95,"uptime":{"Ok":38}}}});
        let mut recorder = crate::monitoring::Recorder::start(root.path());
        recorder.observe(&ctx, "system", &mut frame, 100, 300);
        let read = |id: &str, now| -> Value {
            serde_json::from_slice(
                &data(
                    &scope,
                    &ctx.cache,
                    &format!("/api/monitoring/{id}"),
                    now,
                    30000,
                    None,
                )
                .unwrap(),
            )
            .unwrap()
        };
        assert_eq!(read("cpu", 114)["values"]["busy"], 100);
        assert_eq!(read("ram", 114)["values"]["swap_out"], 0);
        let cpu = read("cpu", 115);
        assert_eq!(cpu["values"], json!({"uptime":38,"temperature":42}));
        assert_eq!(cpu["at"], 95);
        assert_eq!(read("network", 115)["values"]["rx"], 0);
        let ram = read("ram", 115);
        assert!(ram["at"].is_null());
        assert_eq!(ram["values"], json!({}));
        assert_eq!(read("ram", 114)["expires"], 115);
        assert_eq!(read("cpu", 114)["expires"], 115);
        assert_eq!(read("cpu", 185)["values"], json!({}));
    }

    #[test]
    fn private_monitoring_md_expires_before_smart_and_space() {
        let (root, state, cookie, _) = fixture();
        let mut get = request("GET", "/api/monitoring/raid");
        get.headers.push(("Cookie".into(), cookie));
        state
            .lock()
            .unwrap()
            .published
            .as_mut()
            .unwrap()
            .catalog
            .active
            .insert("raid".into());
        let (mut scope, _) = access(&state, &get).unwrap();
        scope.volumes.insert("home".to_owned(), "Home".to_owned());
        let mut ctx = crate::Context::mock(141, |_, _| panic!("accès extérieur"));
        ctx.active = Some(Arc::new(["raid".to_owned(), "storage".to_owned()].into()));
        ctx.appdata = Some(Default::default());
        let s = crate::settings::EXAMPLE
            .replace("collectes: {}", "volumes: {home: Home}\ncollectes: {}");
        ctx.settings = Some(crate::appdata::validate(s.as_bytes()).unwrap().into());
        let mut frame = json!({"raid":"healthy","disks":[{"state":"sync","slot":1,"label":"Atlas A12","ok":false,"smartAt":141}],
          "_monitoring":{"storage_at":100,"volume_at":141,"raid.synced":1,"storage.home":32,"storage.home_read":2,
          "array":{"members":1,"condition":"clean"}}});
        let mut recorder = crate::monitoring::Recorder::start(root.path());
        recorder.observe(&ctx, "volumes", &mut frame, 141, 300);
        let read = |id: &str, now| -> Value {
            serde_json::from_slice(
                &data(
                    &scope,
                    &ctx.cache,
                    &format!("/api/monitoring/{id}"),
                    now,
                    30000,
                    None,
                )
                .unwrap(),
            )
            .unwrap()
        };
        let v = read("raid", 144);
        assert_eq!(v["at"], 100);
        assert_eq!(v["raidUntil"], 145);
        assert_eq!(v["raid"], "healthy");
        assert_eq!(v["values"]["synced"], 1);
        let volume = read("storage", 144);
        assert_eq!(volume["values"]["home_read"], 2);
        assert_eq!(volume["at"], 141);
        assert_eq!(volume["ioAt"], 100);
        assert_eq!(volume["ioUntil"], 145);
        assert!(v.get("ioAt").is_none());
        let v = read("raid", 145);
        assert_eq!(v["raid"], "unknown");
        assert_eq!(v["at"], 141);
        assert_eq!(v["values"], json!({}));
        assert!(v.get("array").is_none());
        assert_eq!(v["disks"][0]["ok"], false);
        assert_eq!(v["disks"][0]["state"], "unknown");
        assert!(v["disks"][0].get("display").is_none());
        let volume = read("storage", 145);
        assert_eq!(volume["values"], json!({"home":32}));
        assert_eq!(volume["at"], 141);
        assert!(volume.get("ioAt").is_none() && volume.get("ioUntil").is_none());
        // Une seule mesure ancienne ne doit pas faire expirer la grappe et les autres disques.
        let now = 3000;
        ctx.cache.put(
            "monitoring.live.volumes",
            json!({"at":now,"expires":now+90,"raid":"healthy",
            "storage_at":now,"values":{"raid.synced":2},"disks":[
            {"state":"sync","slot":1,"ok":true,"smartAt":now-crate::smart_wire::MAX_AGE+2},
            {"state":"sync","slot":2,"ok":false,"smartAt":now}]}),
            90,
            None,
        );
        let v = read("raid", now);
        assert_eq!(v["expires"], now + 90);
        assert_eq!(v["disks"][0]["smartUntil"], now + 2);
        assert_eq!(v["raidUntil"], now + 45);
        let v = read("raid", now + 2);
        assert_eq!(v["raid"], "healthy");
        assert!(v["disks"][0]["ok"].is_null());
        assert_eq!(v["disks"][1]["ok"], false);
    }

    #[test]
    fn private_monitoring_raid_names_require_a_session_and_never_enter_history() {
        let (root, state, cookie, _) = fixture();
        let now = jiff::Timestamp::now().as_second();
        // La démo simulée accepte des disques fictifs. Tester ici la projection
        // gérée, en soumettant directement la trame, sans appeler de collecteur.
        let mut ctx = crate::Context::network();
        ctx.active = Some(Arc::new(["raid".to_owned()].into()));
        ctx.appdata = Some(Default::default());
        let mut frame = json!({"raid":"healthy","disks":[
            {"state":"sync","slot":1,"label":"Atlas A12","device":"sda","serial":"secret","wwn":"secret","smart":"passed","ok":true,"smartAt":now,"power":{"kind":"ata","hours":0,"cycles":104}},
            {"state":"fault","slot":2,"label":"serial-1234"},
            {"state":"missing","slot":3,"label":"Ancien disque"},
            {"state":"pending","slot":4,"label":"/dev/sdx"},
            {"state":"sync","slot":5,"label":"5698cdef12344567"},
            {"state":"other","slot":6,"label":"Autre système"}],
            "_monitoring":{"raid.synced":1,"array":{"level":"raid6","members":5,"condition":"clean","action":"idle","degraded":0}}});
        let mut recorder = crate::monitoring::Recorder::start(root.path());
        recorder.observe(&ctx, "volumes", &mut frame, now, 30);
        drop(recorder);
        let public = crate::public::project(&ctx, &frame);
        assert!(public.get("disks").is_none());
        assert!(!public.to_string().contains("Atlas"));
        let db = std::fs::read(root.path().join(FILE)).unwrap();
        assert!(!db.windows(5).any(|s| s == b"Atlas"));
        let mut get = request("GET", "/api/monitoring/raid");
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 401);
        get.headers.push(("Cookie".into(), cookie));
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 404);
        state
            .lock()
            .unwrap()
            .published
            .as_mut()
            .unwrap()
            .catalog
            .active
            .insert("raid".into());
        let answer = serve(&state, &ctx.cache, &get, || {});
        assert_eq!(answer.status, 200);
        let body = String::from_utf8(answer.body).unwrap();
        let data: Value = serde_json::from_str(&body).unwrap();
        let disks = data["disks"].as_array().unwrap();
        assert_eq!(disks.len(), 5);
        assert_eq!(data["array"]["level"], "raid6");
        assert_eq!(
            disks[0]["power"],
            json!({"kind":"ata","hours":0,"cycles":104})
        );
        assert!(frame["disks"][0].get("power").is_none());
        assert_eq!(disks[0]["display"], "Atlas A12 · n° 1");
        assert!(disks[1..].iter().all(|d| d["display"].is_null()));
        for private in [
            "sda", "secret", "wwn", "serial", "Ancien", "Autre", "/dev/", "5698",
        ] {
            assert!(!body.contains(private));
        }
        get.path = "/api/monitoring/storage".into();
        let storage = serve(&state, &ctx.cache, &get, || {});
        assert!(!String::from_utf8(storage.body).unwrap().contains("Atlas"));
    }

    #[test]
    fn private_monitoring_containers_gate_each_page_and_hide_the_keys() {
        use crate::monitoring::{Recorder, containers::tests::sample};
        let (root, state, cookie, _) = fixture();
        let now = jiff::Timestamp::now().as_second();
        let mut ctx = crate::Context::mock(now, |_, _| panic!("pas de relais"));
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_DOCKER", Ok("1".to_owned())),
                ("PORTAL_PROBE_KEY", Ok("73ba".repeat(16))),
            ]
            .into(),
        ));
        let mut recorder = Recorder::start(root.path());
        let mut f = sample(now);
        // Une troisième ligne impose deux pages à 60 jours.
        f.total = 3;
        let mut stopped = f.rows[0].clone();
        stopped.0.name = Some("arrete".to_owned());
        stopped.0.state = Some("exited".to_owned());
        stopped.1 = None;
        f.rows.push(stopped);
        recorder.containers(&ctx, Some(f));
        drop(recorder);
        let mut get = request("GET", "/api/monitoring/docker");
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 401);
        get.headers.push(("Cookie".into(), cookie.clone()));
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 404);
        let revision = {
            let mut h = state.lock().unwrap();
            let p = h.published.as_mut().unwrap();
            p.catalog.active.insert("dockhand".into());
            p.view.revision().to_owned()
        };
        let res = serve(&state, &ctx.cache, &get, || {});
        assert_eq!(res.status, 200);
        let raw = String::from_utf8(res.body).unwrap();
        for word in [
            "generation",
            "_scope",
            "00000000000000000000000000000001",
            "network_age",
            "73ba73ba",
        ] {
            assert!(!raw.contains(word));
        }
        let view: Value = serde_json::from_str(&raw).unwrap();
        let cohort = view["cohort"].as_str().unwrap().to_owned();
        assert_eq!(view["values"]["total"], 3);
        assert!(view["containers"][1].get("network").is_none());
        get.path = "/api/monitoring/docker/network/60d/0".into();
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 412);
        get.headers
            .push(("X-Portal-Revision".into(), revision.clone()));
        get.headers.push(("X-Portal-Cohort".into(), "f".repeat(32)));
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 412);
        get.headers.last_mut().unwrap().1 = cohort.clone();
        let page = serve(&state, &ctx.cache, &get, || {});
        assert_eq!(page.status, 200);
        let doc: Value = serde_json::from_slice(&page.body).unwrap();
        assert_eq!(doc["items"][0]["points"][0][2], 76.);
        assert_eq!(doc["items"][1]["points"], json!([]));
        assert_eq!(doc["next"], 2);
        let endpoint = queue(state.clone(), ctx.cache.clone()).unwrap();
        let (mut client, socket) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(client,"GET /api/monitoring/docker/cpu/60d/2 HTTP/1.1\r\nHost: portail.invalid\r\nCookie: {cookie}\r\nSec-Fetch-Site: same-origin\r\nX-Portal-Revision: {revision}\r\nX-Portal-Cohort: {cohort}\r\n\r\n").unwrap();
        exchange(socket, &state, &endpoint).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(
            response.starts_with("HTTP/1.1 200") && response.contains("Cache-Control: no-store")
        );
        let page: Value = serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(page["start"], 2);
        assert!(page["next"].is_null());
        assert_eq!(page["items"][0]["points"], json!([]));
        for (path, status) in [
            ("cpu/1h/3", 400),
            ("cpu/1h/01", 400),
            ("cpu/61d/0", 400),
            ("raw/1h/0", 404),
        ] {
            get.path = format!("/api/monitoring/docker/{path}");
            assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, status);
        }
        get.path = "/api/monitoring/docker/disk/1h/0".into();
        get.headers.push(("x-portal-cohort".to_owned(), cohort));
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 412);
        get.headers.pop();
        let revoke = serve(&state, &ctx.cache, &get, || {
            ctx.cache.invalidate("monitoring.live.services")
        });
        assert!(revoke.body.is_empty());
        assert_eq!(revoke.status, 412);
    }

    #[test]
    fn private_monitoring_containers_keep_the_original_bounds_during_refresh() {
        use crate::monitoring::{Recorder, containers::tests::sample};
        let (root, state, cookie, _) = fixture();
        let now = jiff::Timestamp::now().as_second();
        let revision = {
            let mut h = state.lock().unwrap();
            let p = h.published.as_mut().unwrap();
            p.catalog.active.insert("dockhand".into());
            p.view.revision().to_owned()
        };
        let mut ctx = crate::Context::mock(now, |_, _| panic!("relais inutile"));
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_DOCKER", Ok("1".to_owned())),
                ("PORTAL_PROBE_KEY", Ok("73ba".repeat(16))),
            ]
            .into(),
        ));
        let mut poll = Recorder::start(root.path());
        let frame = |at: i64| {
            let mut f = sample(at);
            for row in &mut f.rows {
                let m = row.1.as_mut().unwrap();
                let elapsed = (now - at) as u32;
                m.age -= elapsed;
                if let Some(age) = m.network_age.as_mut() {
                    *age -= elapsed;
                }
                if let Some(age) = m.io_age.as_mut() {
                    *age -= elapsed;
                }
                m.memory = Some(234 + u64::from(elapsed));
            }
            f.total = 3;
            let mut stopped = f.rows[0].clone();
            stopped.0.name = Some("arrete".into());
            stopped.0.state = Some("exited".into());
            stopped.1 = None;
            f.rows.push(stopped);
            assert!(f.valid(now));
            f
        };
        let mut read = request("GET", "/api/monitoring/docker");
        read.headers.push(("Cookie".into(), cookie));
        read.headers.push(("X-Portal-Revision".into(), revision));
        let at = now - 20;
        poll.containers(&ctx, Some(frame(at)));
        drop(poll);
        // Une autre mesure pendant la première page, puis lecture différée de la seconde.
        let current = serve(&state, &ctx.cache, &read, || {});
        assert_eq!(current.status, 200);
        let roster: Value = serde_json::from_slice(&current.body).unwrap();
        let mut poll = Recorder::start(root.path());
        read.headers.push((
            "X-Portal-Cohort".into(),
            roster["cohort"].as_str().unwrap().into(),
        ));
        read.path = "/api/monitoring/docker/memory/60d/0".into();
        let page = serve(&state, &ctx.cache, &read, || {
            poll.containers(&ctx, Some(frame(now - 10)))
        });
        assert_eq!(page.status, 200);
        let first: Value = serde_json::from_slice(&page.body).unwrap();
        assert_eq!(first["items"][0]["points"][0][2], 254.);
        assert_eq!(first["next"], 2);
        read.path = "/api/monitoring/docker/memory/60d/2".into();
        let page = serve(&state, &ctx.cache, &read, || {});
        assert_eq!(page.status, 200);
        let second: Value = serde_json::from_slice(&page.body).unwrap();
        assert_eq!(second["items"][0]["to"], at + 1);
        assert_eq!(second["items"][0]["from"], at + 1 - 60 * 86400);
        assert_eq!(second["items"][0]["points"], json!([]));
        assert!(second["next"].is_null());
        let mut changed = frame(now - 5);
        changed.rows[0].1.as_mut().unwrap().generation = "c".repeat(32);
        let revoked = serve(&state, &ctx.cache, &read, || {
            poll.containers(&ctx, Some(changed))
        });
        assert_eq!(revoked.status, 412);
        assert!(revoked.body.is_empty());
        // Un retour à la même composition ne réautorise pas les pages révoquées.
        poll.containers(&ctx, Some(frame(now)));
        assert_eq!(serve(&state, &ctx.cache, &read, || {}).status, 412);
    }

    #[test]
    fn private_monitoring_container_cutoff_does_not_move_with_sqlite_or_the_clock() {
        use crate::monitoring_history::ContainerBatch;
        let (root, state, cookie, _) = fixture();
        let now = jiff::Timestamp::now().as_second();
        let mut query = request("GET", "/api/monitoring/docker");
        query.headers.push(("Cookie".into(), cookie));
        state
            .lock()
            .unwrap()
            .published
            .as_mut()
            .unwrap()
            .catalog
            .active
            .insert("dockhand".into());
        let scope = access(&state, &query).unwrap().0;
        let mut db = History::open(&root.path().join(FILE)).unwrap();
        let cache = Cache::default();
        let id = [7u8; 16];
        let first = now - 80;
        // L'écriture du point à now est encore dans la file quand le lecteur ouvre sa vue.
        let item = [(id, [None, Some(12.), None, None])];
        db.record_with_containers(
            first,
            &[],
            Some(&ContainerBatch {
                at: first,
                rows: &item,
            }),
        )
        .unwrap();
        let token = "d".repeat(32);
        let line = "e".repeat(32);
        let frame = json!({"at":now,"expires":now+31,"_scope":[[id,0,null,null]],"_line":line,"containers":[{}]});
        cache.put("monitoring.live.services", frame.clone(), 31, None);
        remember(&scope, &cache, &frame, &token, now);
        query
            .headers
            .push(("X-Portal-Revision".into(), scope.revision.clone()));
        query
            .headers
            .push(("X-Portal-Cohort".into(), token.clone()));
        query.path = "/api/monitoring/docker/memory/60d/0".into();
        let frozen = docker_revision(&query, &scope, &cache, now)
            .unwrap()
            .unwrap();
        let page = |t| docker_page(&scope, &frozen, t, "memory", "60d", "0").unwrap();
        let a = page(now);
        let item = [(id, [None, Some(17.), None, None])];
        db.record_with_containers(
            now,
            &[],
            Some(&ContainerBatch {
                at: now,
                rows: &item,
            }),
        )
        .unwrap();
        remember(&scope, &cache, &frame, &token, now + 1);
        assert_eq!(
            docker_revision(&query, &scope, &cache, now + 1)
                .unwrap()
                .unwrap(),
            frozen
        );
        assert_eq!(page(now + 29), a);
        let doc: Value = serde_json::from_slice(&a).unwrap();
        assert_eq!(doc["items"][0]["points"][0][2], 12.);
        assert_eq!(db.container_end(now).unwrap(), now + 1);
        let mut next = frame;
        next["at"] = json!(now + 15);
        next["expires"] = json!(now + 46);
        cache.put("monitoring.live.services", next, 31, None);
        assert!(docker_revision(&query, &scope, &cache, now + 30).is_ok());
        assert_eq!(docker_revision(&query, &scope, &cache, now + 31), Err(412));
    }

    #[test]
    fn private_monitoring_containers_survive_a_gap_only_under_the_same_identity() {
        use crate::monitoring::{Recorder, containers::tests::sample};
        let (root, state, cookie, _) = fixture();
        let now = jiff::Timestamp::now().as_second();
        let revision = {
            let mut h = state.lock().unwrap();
            let p = h.published.as_mut().unwrap();
            p.catalog.active.insert("dockhand".into());
            p.view.revision().to_owned()
        };
        let collect = |at| {
            let mut ctx = crate::Context::mock(at, |_, _| panic!("relais inutile"));
            ctx.inputs = Some(Arc::new(
                [
                    ("PORTAL_PROBE_DOCKER", Ok("1".to_owned())),
                    ("PORTAL_PROBE_KEY", Ok("73ba".repeat(16))),
                ]
                .into(),
            ));
            let mut frame = sample(at);
            if at == now {
                for row in &mut frame.rows {
                    let m = row.1.as_mut().unwrap();
                    m.age = 15;
                    m.network_age = m.network.map(|_| 0);
                    m.io_age = Some(0);
                }
                // Le nom de la seconde ligne est identique après remplacement.
                frame.rows[1].1.as_mut().unwrap().generation = "e".repeat(32);
            }
            assert!(frame.valid(at));
            let mut recorder = Recorder::start(root.path());
            recorder.containers(&ctx, Some(frame));
            ctx
        };
        drop(collect(now - 180));
        let ctx = collect(now);
        let mut get = request("GET", "/api/monitoring/docker");
        get.headers.push(("Cookie".into(), cookie));
        let view: Value =
            serde_json::from_slice(&serve(&state, &ctx.cache, &get, || {}).body).unwrap();
        get.headers.push(("X-Portal-Revision".into(), revision));
        get.headers.push((
            "X-Portal-Cohort".into(),
            view["cohort"].as_str().unwrap().into(),
        ));
        for name in ["cpu", "memory", "network", "disk"] {
            get.path = format!("/api/monitoring/docker/{name}/1h/0");
            let reply = serve(&state, &ctx.cache, &get, || {});
            assert_eq!(reply.status, 200);
            let result: Value = serde_json::from_slice(&reply.body).unwrap();
            let dates = |i: usize| {
                result["items"][i]["points"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p[0].as_i64().unwrap())
                    .collect::<Vec<_>>()
            };
            match name {
                "cpu" | "memory" => assert_eq!(dates(0), [now - 180, now], "{name}"),
                _ => assert_eq!(dates(0), [now], "{name}"),
            }
            if name == "network" {
                assert!(dates(1).is_empty());
            } else {
                assert_eq!(dates(1), [now], "{name}");
            }
        }
    }

    #[test]
    fn private_monitoring_inventory_is_ephemeral_and_scoped_to_dockhand() {
        use crate::monitoring::Recorder;
        let (root, state, cookie, _) = fixture();
        let now = jiff::Timestamp::now().as_second();
        let ctx = crate::Context::mock(now, |_, _| panic!("second appel"));
        let mut frame = json!({"maintenance":{"running":1,"total":1},"_monitoring":{
            "docker.running":1,"docker.total":1,"containers":[{"name":"only-private","state":"running"}]}});
        let mut recorder = Recorder::start(root.path());
        recorder.observe(&ctx, "services", &mut frame, now, 5);
        drop(recorder);
        assert!(frame.get("_monitoring").is_none());
        assert!(
            !crate::public::project(&ctx, &frame)
                .to_string()
                .contains("only-private")
        );
        let disk = std::fs::read(root.path().join(FILE)).unwrap();
        assert!(
            !disk
                .windows(b"only-private".len())
                .any(|w| w == b"only-private")
        );
        let mut get = request("GET", "/api/monitoring/docker");
        get.headers.push(("Cookie".into(), cookie));
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 404);
        state
            .lock()
            .unwrap()
            .published
            .as_mut()
            .unwrap()
            .catalog
            .active
            .insert("dockhand".into());
        let reply = serve(&state, &ctx.cache, &get, || {});
        assert_eq!(reply.status, 200);
        let data: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(data["containers"][0]["name"], "only-private");
        get.path = "/api/monitoring/docker/total/1h".into();
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 200);
        ctx.cache.put(
            "monitoring.live.services",
            json!({"at":now+120,"expires":now+240,"containers":[]}),
            60,
            None,
        );
        assert_eq!(serve(&state, &ctx.cache, &get, || {}).status, 503);
        ctx.cache.invalidate("monitoring.live.services");
        let revoked = serve(&state, &ctx.cache, &get, || {});
        assert_eq!(revoked.status, 503);
        assert!(revoked.body.is_empty());
    }
    #[test]
    fn private_monitoring_summary_filters_scope_deadlines_and_rechecks_access() {
        let (root, state, cookie, _) = fixture();
        let cache = Cache::default();
        let now = jiff::Timestamp::now().as_second();
        let mut get = request("GET", "/api/monitoring/summary");
        assert_eq!(serve(&state, &cache, &get, || {}).status, 401);
        get.headers.push(("Cookie".into(), cookie));
        let mut history = History::open(&root.path().join(FILE)).unwrap();
        history
            .record(
                now,
                &[
                    Sample {
                        series: "network.rx",
                        at: now - 4200,
                        value: 1000.,
                    },
                    Sample {
                        series: "network.rx",
                        at: now - 61,
                        value: 300.,
                    },
                    Sample {
                        series: "cpu.temperature",
                        at: now - 50,
                        value: 0.,
                    },
                ],
            )
            .unwrap();
        cache.put(
            "monitoring.live.system",
            json!({"at":now-2,"expires":now+60,
            "values":{"network.rx":0,"cpu.uptime":440,"network.tx":999,"cpu.secret":19},
            "host":{"at":now-60,"name":"private"}}),
            60,
            None,
        );
        let got = || {
            let reply = serve(&state, &cache, &get, || {});
            assert_eq!(reply.status, 200);
            serde_json::from_slice::<Value>(&reply.body).unwrap()
        };
        let v = got();
        assert_eq!(v["rx"], 0.);
        assert_eq!(v["uptime"], 440);
        assert_eq!(v["expires"], now + 30);
        assert_eq!(v["network"], json!([[now - 61, 300.]]));
        assert_eq!(v["thermal"], json!([[now - 50, 0.]]));
        assert!(
            v.get("host").is_none() && v.get("network.tx").is_none() && v.get("values").is_none()
        );
        cache.invalidate("monitoring.live.system");
        assert!(got()["rx"].is_null());
        let reply = serve(&state, &cache, &get, || {
            state.lock().unwrap().published = None;
        });
        assert!(reply.status != 200 && reply.body.is_empty());
    }

    #[test]
    fn private_monitoring_sensors_stop_at_boot_and_require_a_live_channel() {
        let (root, state, cookie, _) = fixture();
        let cache = Cache::default();
        let now = jiff::Timestamp::now().as_second();
        let mut writer = History::open(&root.path().join(FILE)).unwrap();
        for at in [now - 120, now - 30] {
            writer
                .record(
                    now,
                    &[Sample {
                        series: "cpu.sensor8_3",
                        at,
                        value: -1.25,
                    }],
                )
                .unwrap();
        }
        let query = |name: &str| {
            let mut r = request("GET", &format!("/api/monitoring/cpu/{name}/1h"));
            r.headers.push(("Cookie".into(), cookie.clone()));
            serve(&state, &cache, &r, || {})
        };
        let frame = |at| {
            cache.put(
                "monitoring.live.system",
                json!({"at":now,"expires":now+120,"values":{"cpu.sensor8_3":-1.25},
                "host":{"state":"current","at":at,"uptime":{"Ok":65},"sensors":{"Ok":[
                    {"chip":8,"channel":3,"kind":"temperature","value":{"Ok":-1250}},
                    {"chip":8,"channel":2,"kind":"fan","value":{"Ok":800}}
                ]}}}),
                120,
                None,
            )
        };
        frame(now - 2);
        let reply = query("sensor8_3");
        assert_eq!(reply.status, 200);
        let v: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(v["points"], json!([[now - 30, 0, -1.25, -1.25, -1.25, 1]]));
        for id in [
            "sensor8_2",
            "sensor08_3",
            "sensor8_4",
            "sensor8_65",
            "sensor0_0",
            "sensor256_1",
        ] {
            assert_eq!(query(id).status, 404, "{id}");
        }
        frame(now - 100);
        assert!(query("sensor8_3").status != 200);
    }

    #[test]
    fn private_monitoring_coverage_survives_compaction_without_reviving_old_rows() {
        let (root, state, cookie, _) = fixture();
        let cache = Cache::default();
        let now = jiff::Timestamp::now().as_second();
        let base = (now / 3600 - 51) * 3600;
        let mut writer = History::open(&root.path().join(FILE)).unwrap();
        let point = |series, minute: i64| Sample {
            series,
            at: base + minute * 60,
            value: 4.,
        };
        writer
            .record(
                base + 3540,
                &[
                    point("network.rx", 0),
                    point("network.tx", 1),
                    point("network.rx", 59),
                    point("network.tx", 59),
                ],
            )
            .unwrap();
        writer.record(now, &[]).unwrap();
        let read = |metric| {
            let mut r = request("GET", &format!("/api/monitoring/network/{metric}/60d"));
            assert_eq!(serve(&state, &cache, &r, || {}).status, 401);
            r.headers.push(("Cookie".into(), cookie.clone()));
            let response = serve(&state, &cache, &r, || {});
            assert_eq!(response.status, 200);
            serde_json::from_slice::<Value>(&response.body).unwrap()
        };
        let rx = read("rx");
        let tx = read("tx");
        assert_eq!(rx["points"], json!([[base, 3600, 4., 4., 4., 2]]));
        assert_eq!(rx["points"], tx["points"]);
        assert_eq!(rx["coverage"], json!([[0, 1, 536870912]]));
        assert_eq!(tx["coverage"], json!([[0, 2, 536870912]]));
        drop(writer);
        // Une base antérieure reste lisible sans migration ni couverture inventée.
        let db = rusqlite::Connection::open(root.path().join(FILE)).unwrap();
        db.execute_batch("DROP TABLE hour_minutes").unwrap();
        drop(db);
        let old = read("rx");
        assert_eq!(old["points"], rx["points"]);
        assert!(old.get("coverage").is_none());
        let mut writer = History::open(&root.path().join(FILE)).unwrap();
        writer.record(now, &[]).unwrap();
        let upgraded = read("rx");
        assert_eq!(upgraded["points"], old["points"]);
        assert!(upgraded.get("coverage").is_none());
    }

    #[test]
    fn private_monitoring_rechecks_session_after_history_read() {
        let (root, state, cookie, csrf) = fixture();
        let cache = Cache::default();
        let now = jiff::Timestamp::now().as_second();
        let mut writer = History::open(&root.path().join(FILE)).unwrap();
        writer
            .record(
                now,
                &[
                    Sample {
                        series: "cpu.busy",
                        at: now - 120,
                        value: 0.,
                    },
                    Sample {
                        series: "ram.percent",
                        at: now - 60,
                        value: 72.,
                    },
                ],
            )
            .unwrap();
        let mut get = request("GET", "/api/monitoring/cpu/busy/1h");
        get.headers.push(("Cookie".into(), cookie.clone()));
        get.path = "/api/monitoring/cpu/busy/1m".into();
        let minute = serve(&state, &cache, &get, || {});
        assert_eq!(minute.status, 200);
        let fresh: Value = serde_json::from_slice(&minute.body).unwrap();
        assert_eq!(fresh["points"], json!([]));
        assert_eq!(
            fresh["to"].as_i64().unwrap() - fresh["from"].as_i64().unwrap(),
            60
        );
        for period in ["1h", "12h", "24h", "7d", "30d", "60d"] {
            get.path = format!("/api/monitoring/cpu/busy/{period}");
            let answer = serve(&state, &cache, &get, || {});
            assert_eq!(answer.status, 200);
            let result: Value = serde_json::from_slice(&answer.body).unwrap();
            assert_eq!(result["points"], json!([[now - 120, 0, 0., 0., 0., 1]]));
            if period == "12h" {
                assert_eq!(
                    result["to"].as_i64().unwrap() - result["from"].as_i64().unwrap(),
                    43200
                );
            }
        }
        get.method = "POST".into();
        assert_eq!(serve(&state, &cache, &get, || {}).status, 405);
        get.method = "GET".into();
        get.body = vec![0];
        assert_eq!(serve(&state, &cache, &get, || {}).status, 400);
        get.body.clear();
        let changed = serve(&state, &cache, &get, || {
            state
                .lock()
                .unwrap()
                .published
                .as_mut()
                .unwrap()
                .catalog
                .generation += 1;
        });
        assert!(changed.status == 409 && changed.body.is_empty());
        let revoked = serve(&state, &cache, &get, || {
            let mut logout = request("POST", "/api/reglages/logout");
            logout.headers.extend([
                ("Cookie".into(), cookie),
                ("Content-Type".into(), "application/json".into()),
                ("Origin".into(), ORIGIN.into()),
                ("X-CSRF-Token".into(), csrf),
            ]);
            logout.body = b"{}".to_vec();
            assert_eq!(state.lock().unwrap().route(&logout).status, 204);
        });
        assert!(revoked.status == 401 && revoked.body.is_empty());
        assert_eq!(
            serve(&state, &cache, &get, || panic!("lecture après révocation")).status,
            401
        );
    }
}
