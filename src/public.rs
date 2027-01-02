//! L’index anonyme est construit à partir de zéro. Les champs privés du relevé
//! et ceux qu’ajouteront les connecteurs restent invisibles par défaut.
use crate::Context;
use serde_json::{Value, json};
use std::hash::{BuildHasher, Hash, RandomState};
use std::ops::RangeInclusive;
use std::sync::LazyLock;

/// Aucun tableau ou objet ne traverse un champ scalaire, même à la restauration.
pub(crate) fn fields(source: &Value, numbers: &[&str], flags: &[&str]) -> Value {
    let mut result = json!({});
    for &key in numbers {
        if let Some(value) = source.get(key).filter(|v| v.is_number() || v.is_null()) {
            result[key] = value.clone();
        }
    }
    for &key in flags {
        if let Some(value) = source.get(key).filter(|v| v.is_boolean() || v.is_null()) {
            result[key] = value.clone();
        }
    }
    result
}

fn choice(source: &Value, target: &mut Value, key: &str, allowed: &[&str]) {
    if let Some(text) = source[key].as_str().filter(|s| allowed.contains(s)) {
        target[key] = json!(text);
    }
}

fn window(frame: &Value, key: &str, seconds: i64) -> RangeInclusive<i64> {
    let now = frame["timestamp"].as_i64().unwrap_or_default();
    let end = frame["stale"][key]
        .as_i64()
        .or_else(|| frame["observed"][key].as_i64())
        .unwrap_or(now)
        .min(now);
    end.saturating_sub(seconds)..=end
}

fn chart(
    source: &Value,
    target: &mut Value,
    key: &str,
    visible: &[bool],
    times: &RangeInclusive<i64>,
) {
    let Some(rows) = source[key].as_array() else {
        return;
    };
    target[key] = Value::Array(
        rows.iter()
            .filter_map(|row| {
                let values = row.as_array()?;
                if values.len() != visible.len()
                    || !times.contains(&values.first()?.as_i64()?)
                    || !values.iter().all(Value::is_number)
                {
                    return None;
                }
                Some(Value::Array(
                    values
                        .iter()
                        .zip(visible)
                        .map(
                            |(value, show)| {
                                if *show { value.clone() } else { Value::Null }
                            },
                        )
                        .collect(),
                ))
            })
            .collect(),
    );
}

// Une colonne vide marque une période sans ce cadran. Conserver les indices
// CPU et RAM. Une rupture explicite n'a de sens qu'après un point autorisé.
pub(crate) fn system_history(
    ctx: &Context,
    history: &Value,
    times: RangeInclusive<i64>,
) -> Vec<Value> {
    let cpu = ctx.owns("system", "cpu");
    let ram = ctx.owns("system", "ram");
    let mut has_sample = false;
    history
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let [stamp, load, memory] = row.as_array()?.as_slice() else {
                return None;
            };
            if !times.contains(&stamp.as_i64()?)
                || ![load, memory].iter().all(|v| v.is_number() || v.is_null())
            {
                return None;
            }
            let point = match (cpu && load.is_number(), ram && memory.is_number()) {
                (true, true) => row.clone(),
                (true, false) => json!([stamp, load, null]),
                (false, true) => json!([stamp, null, memory]),
                (false, false) if has_sample && load.is_null() && memory.is_null() => {
                    has_sample = false;
                    return Some(row.clone());
                }
                (false, false) => return None,
            };
            has_sample = true;
            Some(point)
        })
        .collect()
}

fn system(ctx: &Context, frame: &Value, out: &mut Value) {
    let source = &frame["system"];
    let cpu = ctx.owns("system", "cpu");
    let ram = ctx.owns("system", "ram");
    if !source.is_object() {
        return;
    }
    let names: &[&str] = match (cpu, ram) {
        (true, true) => &["cpu", "temp", "hours", "ram", "total", "used", "free"],
        (true, false) => &["cpu", "temp", "hours"],
        (false, true) => &["ram", "total", "used", "free"],
        (false, false) => return,
    };
    let mut measures = fields(source, names, &[]);
    if let Some(t) = source.get("_sampleAt") {
        if let Some(end) =
            crate::monitoring::counters_until(t, frame["timestamp"].as_i64().unwrap_or_default())
        {
            measures["until"] = json!(end);
        } else if let Some(map) = measures.as_object_mut() {
            for field in ["cpu", "ram", "total", "used", "free"] {
                map.remove(field);
            }
        }
    }
    let times = window(frame, "system", 14_400);
    if cpu {
        chart(source, &mut measures, "temperatures", &[true, true], &times);
        if ctx.monitoring()
            && ctx.sonde_configured()
            && let Some(n) = measures["temp"].as_f64()
        {
            // Le renouvellement des compteurs CPU ne date pas le capteur.
            let now = frame["timestamp"].as_i64().unwrap_or_default();
            if let Some(at) = crate::comparisons::temperature_stamp(&measures, n)
                && (1..=now).contains(&at)
                && now - at < crate::smart_wire::HOST_AGE
            {
                measures["tempUntil"] = json!(at.saturating_add(crate::smart_wire::HOST_AGE));
            } else if let Some(fields) = measures.as_object_mut() {
                fields.remove("temp");
            }
        }
    }
    if source["history"].is_array() {
        measures["history"] = Value::Array(system_history(ctx, &source["history"], times));
    }
    if ctx.monitoring()
        && let Some(s) = ctx.settings.as_ref()
    {
        for key in ["cpu", "ram", "temp"] {
            if measures[key].is_number() {
                measures["tones"][key] = json!(crate::report::tone(s, key, &measures[key]));
            }
        }
    }
    out["system"] = measures;
}

pub(crate) fn host_volume_time(frame: &Value) -> Option<i64> {
    let now = frame["timestamp"].as_i64()?;
    frame["storage"]["_at"]
        .as_i64()
        .filter(|t| *t > 0 && *t <= now && now - *t < crate::smart_wire::HOST_AGE)
}

fn volumes(ctx: &Context, frame: &Value, out: &mut Value) {
    let storage = &frame["storage"];
    if ctx.owns("volumes", "storage") && storage.is_object() {
        let mut data = fields(storage, &[], &["shared"]);
        let settings = ctx.settings.as_ref().filter(|_| ctx.monitoring());
        let declared = settings.map(|s| &s.volumes).filter(|m| !m.is_empty());
        let at = host_volume_time(frame);
        if let Some(names) = declared {
            data["names"] = json!(names);
        }
        for key in crate::smart_wire::VOLUMES {
            if declared.is_some_and(|names| !names.contains_key(key) || at.is_none())
                || (declared.is_none() && storage.get("_at").is_some())
            {
                continue;
            }
            if storage[key].is_object() && !(key == "home" && storage["shared"] == true) {
                data[key] = fields(&storage[key], &["total", "used", "free", "percent"], &[]);
                if let Some(s) = settings {
                    data[key]["tone"] =
                        json!(crate::report::tone(s, "storage", &data[key]["percent"]));
                }
            }
        }
        out["storage"] = data;
    }
    if !ctx.owns("volumes", "raid") {
        return;
    }
    choice(
        frame,
        out,
        "raid",
        &[
            "healthy", "warning", "busy", "degraded", "offline", "unknown",
        ],
    );
    if out.get("raid").is_none() {
        return;
    }
    if let Some(t) = frame.get("raidAt") {
        if let Some(at) = frame["timestamp"]
            .as_i64()
            .and_then(|now| crate::monitoring::block_time(t, now))
        {
            out["raidUntil"] = json!(at.saturating_add(crate::monitoring::BLOCK_AGE));
        } else {
            out["raid"] = json!("unknown");
        }
    }
    let op = &frame["operation"];
    if out["raid"] != "unknown" && op["percent"].is_number() {
        let mut operation = fields(op, &["percent"], &[]);
        choice(
            op,
            &mut operation,
            "action",
            &["check", "recover", "repair", "resync", "reshape"],
        );
        out["operation"] = operation;
    }
    if ctx.monitoring() {
        // La grille garde uniquement le résultat global. Un échec confirmé
        // reste visible même quand la grappe est inconnue. Aucun inventaire.
        out["raidSmart"] = Value::Null;
        if frame["observed"]["raid"].is_i64()
            && frame["stale"]["raid"].is_null()
            && let Some(disks) = frame["disks"].as_array()
        {
            let members = || disks.iter().filter(|d| d["state"] != "other");
            let slots = || {
                members().filter(|d| {
                    d["slot"].as_u64().is_some_and(|n| (1..=1024).contains(&n))
                        && matches!(
                            d["state"].as_str(),
                            Some("sync" | "missing" | "fault" | "pending")
                        )
                })
            };
            let count = slots().count();
            if out["raid"] != "unknown"
                && count > 0
                && count <= 1024
                && slots()
                    .filter_map(|d| d["slot"].as_u64())
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == count
            {
                out["raidCount"] =
                    json!({"synced":slots().filter(|d|d["state"]=="sync").count(),"total":count});
            }
            let mut summary = crate::monitoring::SmartSummary::default();
            for disk in members() {
                summary.observe(disk, frame);
            }
            if let Some((ok, checked)) = summary.verdict() {
                out["raidSmart"] = Value::Bool(ok);
                let until = checked.saturating_add(crate::smart_wire::MAX_AGE);
                // Une seule échéance agrégée, seulement si le verdict expire
                // avant les 90 secondes de validité de l’index public.
                if frame["timestamp"]
                    .as_i64()
                    .is_some_and(|t| until < t.saturating_add(90))
                {
                    out["raidSmartUntil"] = json!(until);
                }
            }
        }
        return;
    }
    if let Some(disks) = frame["disks"].as_array() {
        out["disks"] = Value::Array(
            disks
                .iter()
                .filter(|disk| disk.is_object() && disk["state"] != "other")
                .map(|disk| {
                    let mut row = fields(disk, &["slot", "size", "temp"], &["ok"]);
                    choice(
                        disk,
                        &mut row,
                        "state",
                        &["missing", "fault", "pending", "sync", "spare", "unknown"],
                    );
                    choice(disk, &mut row, "model", &["SATA", "NVMe", "Disque"]);
                    row
                })
                .collect(),
        );
    }
}

fn place_name(value: &Value) -> Option<&str> {
    let text = value.as_str()?.trim();
    (text.chars().count() <= 80
        && text.chars().any(char::is_alphabetic)
        && text.chars().all(|c| {
            c.is_alphabetic()
                || matches!(
                    c,
                    ' ' | '-' | '.' | ',' | '\'' | '’' | '(' | ')' | '\u{0300}'..='\u{036f}'
                )
        }))
    .then_some(text)
}

fn services(ctx: &Context, frame: &Value, out: &mut Value) {
    if ctx.owns("services", "dockhand") && frame["maintenance"].is_object() {
        out["maintenance"] = fields(
            &frame["maintenance"],
            &["running", "total", "unhealthy"],
            &[],
        );
    }
    if ctx.owns("docker_updates", "dockhand") && frame["docker_updates"].is_u64() {
        out["docker_updates"] = frame["docker_updates"].clone();
    }
    if ctx.owns("services", "airvpn") {
        choice(
            frame,
            out,
            "vpn",
            &[
                "absent",
                "healthy",
                "starting",
                "stopped",
                "unhealthy",
                "unknown",
            ],
        );
    }
    let healthy = out["vpn"] == "healthy" && frame["stale"]["vpn"].is_null();
    let account = &frame["airvpn"];
    if ctx.owns("airvpn", "airvpn") && account.is_object() && frame["stale"]["airvpn"].is_null() {
        // Un ancien relevé reste borné à l'instant de lecture du compte.
        let current = account["since"]
            .as_u64()
            .zip(frame["timestamp"].as_u64())
            .is_some_and(|(since, now)| {
                let at = frame["observed"]["airvpn"].as_u64().unwrap_or(now);
                since <= at.min(now)
            });
        out["airvpn"] = if healthy && account["matched"] == true && current {
            let mut view = fields(account, &["days", "since"], &["matched"]);
            for (down, up) in [("received", "sent"), ("download", "upload")] {
                if account[down].is_u64() && account[up].is_u64() {
                    view[down] = account[down].clone();
                    view[up] = account[up].clone();
                }
            }
            view
        } else {
            fields(account, &["days"], &[])
        };
    }
    let place = &frame["location"];
    if healthy
        && ctx.owns("location", "airvpn")
        && frame["stale"]["location"].is_null()
        && let Some(country) = place_name(&place["country"])
    {
        let mut location = json!({"country":country});
        if let Some(city) = place_name(&place["city"]) {
            location["city"] = json!(city);
        }
        if let (Some(lat), Some(lon)) = (place["lat"].as_f64(), place["lon"].as_f64())
            && lat.abs() <= 85.0
            && lon.abs() <= 180.0
        {
            location["lat"] = json!((lat * 10.0).round() / 10.0);
            location["lon"] = json!((lon * 10.0).round() / 10.0);
        }
        out["location"] = location;
    }
}

// La reprise conserve les dernières mesures réseau. Seule une nouvelle
// lecture autorisée du journal peut établir le nombre d'appels non lus.
pub(crate) fn freebox(router: &Value, current: bool) -> Value {
    let mut data = json!({});
    for key in [
        "down",
        "up",
        "bandwidth_down",
        "bandwidth_up",
        "uptime",
        "missed",
    ] {
        if (key != "missed" || current)
            && let Some(n) = router[key].as_u64()
        {
            data[key] = json!(n);
        }
    }
    data
}

// Un index restauré peut provenir d'un ancien collecteur DSM.
pub(crate) fn valid_nas_load(value: &Value) -> bool {
    value.as_f64().is_some_and(|v| (0.0..=100.).contains(&v))
}

fn statistics(ctx: &Context, frame: &Value, out: &mut Value) {
    let nas = &frame["dsm"];
    if ctx.owns("dsm", "dsm") && nas.is_object() {
        let mut data = fields(nas, &["latency", "uptime"], &[]);
        for key in ["cpu", "ram"] {
            if valid_nas_load(&nas[key]) {
                data[key] = nas[key].clone();
            }
        }
        if nas["volume"].is_object() {
            data["volume"] = fields(&nas["volume"], &["total", "free"], &[]);
        }
        out["dsm"] = data;
    }
    let router = &frame["freebox"];
    if ctx.owns("freebox", "freebox-delta") && router.is_object() {
        let current = frame["observed"]["freebox"].is_i64()
            && frame["stale"]["freebox"].is_null()
            && frame["failures"]["freebox"].is_null();
        out["freebox"] = freebox(router, current);
    }
    let energy = &frame["myelectricaldata"];
    if ctx.owns("myelectricaldata", "myelectricaldata")
        && let Some(day) = energy["end"]
            .as_str()
            .filter(|s| crate::parse_day(s).is_ok())
        && let Some(days) = energy["days"].as_array()
        && days.len() == 7
        && days.iter().any(Value::is_u64)
        && days
            .iter()
            .chain([&energy["previous"]])
            .all(|v| v.is_u64() || (ctx.monitoring() && v.is_null()))
    {
        out["myelectricaldata"] = json!({"end":day,"days":days,"previous":energy["previous"]});
    }
    if ctx.owns("tautulli", "tautulli")
        && let Some(series) = frame["tautulli"].as_object()
    {
        // Le calendrier Tautulli commence le premier du mois, onze mois avant le dernier relevé.
        let days = series
            .iter()
            .filter_map(|(key, value)| {
                let day = crate::parse_day(key).ok()?;
                let month = i32::from(day.year()) * 12 + i32::from(day.month());
                Some((month, key, value.as_u64()?))
            })
            .collect::<Vec<_>>();
        if let Some(last) = days.iter().map(|(month, _, _)| *month).max() {
            let mut counts = json!({});
            for (_, key, n) in days.into_iter().filter(|(month, _, _)| *month > last - 12) {
                counts[key] = json!(n);
            }
            out["tautulli"] = counts;
        }
    }
}

// Les anciens relevés n'attestent pas une lecture par la seule absence de
// pause. Ne jamais transmettre de donnée de durée, de position ou d'identité.
pub(crate) fn plex_state(item: &Value) -> Value {
    let flags = (
        item["playing"].as_bool(),
        item["paused"].as_bool(),
        item["buffering"].as_bool(),
    );
    json!({
        "playing": flags == (Some(true), Some(false), Some(false)),
        "paused": flags == (Some(false), Some(true), Some(false)),
        "buffering": flags == (Some(false), Some(false), Some(true))
    })
}

// Reprise des anciens index et liste fermée de champs pour les nouveaux.
// Aucune fiche de transfert, même partiellement masquée, n’est publiée.
pub(crate) fn seedbox(frame: &Value) -> Option<Value> {
    let (down, up) = (&frame["downloads"], &frame["uploads"]);
    let waiting = frame["waiting"].as_u64()?;
    if let (Some(d), Some(u)) = (down.as_array(), up.as_array()) {
        let sum = |rows: &[Value]| {
            rows.iter()
                .try_fold(0_u64, |n, row| n.checked_add(row["speed"].as_u64()?))
        };
        let mut stalled = false;
        let mut eta = Some(0_u64);
        for row in d {
            stalled |= row["stalled"].as_bool()?;
            eta = eta.zip(row["eta"].as_u64()).map(|(a, b)| a.max(b));
        }
        let eta = eta.filter(|&s| !stalled && !d.is_empty() && s < 8_640_000);
        return Some(json!({
            "downloads":{"count":d.len(),"speed":sum(d)?,"stalled":stalled,"eta":eta,
                "sharing":null,"freeBytes":null},
            "uploads":{"count":u.len(),"speed":sum(u)?},"waiting":waiting
        }));
    }
    let count = down["count"].as_u64()?;
    let stalled = down["stalled"].as_bool()?;
    let eta = down["eta"]
        .as_u64()
        .filter(|&s| count > 0 && !stalled && s < 8_640_000);
    Some(json!({
        "downloads":{"count":count,"speed":down["speed"].as_u64()?,"stalled":stalled,"eta":eta,
            "sharing":down["sharing"].as_u64(),"freeBytes":down["freeBytes"].as_u64()},
        "uploads":{"count":up["count"].as_u64()?,"speed":up["speed"].as_u64()?},
        "waiting":waiting
    }))
}

fn media(ctx: &Context, frame: &Value, out: &mut Value) {
    if ctx.owns("downloads", "c411")
        && let Some(mut totals) = seedbox(frame)
    {
        for key in ["downloads", "uploads", "waiting"] {
            out[key] = totals[key].take();
        }
    }
    if ctx.owns("plex", "plex")
        && let Some(items) = frame["plex"].as_array()
    {
        out["plex"] = Value::Array(items.iter().map(plex_state).collect());
    }
    for (key, id) in [("requests", "seerr"), ("releases", "releases")] {
        if ctx.owns(key, id) && frame[key]["count"].is_u64() {
            out[key] = fields(&frame[key], &["count"], &[]);
            let denied = (key == "requests").then(|| &frame["_deniedPosters"]);
            out["catalogScopes"][key] = scope((key, &frame["catalogScopes"][key], denied));
        }
    }
}

// Le navigateur a uniquement besoin de tester l’égalité. Le jeton change au
// redémarrage et n’encode pas les autorisations en clair.
pub(crate) fn scope(value: impl Hash) -> Value {
    static LABELS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    json!(format!("{:016x}", LABELS.hash_one(value)))
}

pub(crate) fn gallery_groups(ctx: &Context) -> Vec<&'static str> {
    let mut names = Vec::new();
    if ctx.owns("additions", "additions") {
        for (id, name) in [
            ("radarr", "Films"),
            ("sonarr", "Séries"),
            ("deemix", "Albums"),
        ] {
            if ctx.enabled(id) {
                names.push(name);
            }
        }
    }
    if ctx.owns("bookorbit", "additions")
        && ctx.enabled("bookorbit")
        && let Some(books) = ctx.books()
    {
        names.extend(books.groups().map(|(name, _)| name));
    }
    names
}

fn gallery(ctx: &Context, frame: &Value, out: &mut Value) {
    let names = gallery_groups(ctx);
    let source = &frame["additions"];
    if names.is_empty() || !source.is_object() {
        return;
    }
    let mut data = json!({"counts":{}});
    if let Some(day) = source["day"]
        .as_str()
        .filter(|s| crate::parse_day(s).is_ok())
    {
        data["day"] = json!(day);
    }
    let mut limited = Vec::new();
    let mut sections = Vec::new();
    for &name in &names {
        let status = &frame["galleryStatus"][name];
        // Une révocation à la source peut laisser le YAML et la fiche Plex
        // inchangés. Invalider alors la lecture partagée avant son prochain accès.
        sections.push((
            status["at"].is_i64() && status["expired"] != true,
            status["sections"].as_u64(),
            status["sectionScope"].as_str(),
        ));
        if status.is_object() {
            out["galleryStatus"][name] = fields(status, &["at"], &["expired", "stale"]);
        }
        if status["expired"] == true {
            continue;
        }
        if let Some(n) = source["counts"][name].as_u64() {
            data["counts"][name] = json!(n);
        }
        if source["limitedGroups"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == name))
        {
            limited.push(name);
        }
    }
    if !limited.is_empty() {
        data["limitedGroups"] = json!(limited);
    }
    let books = ctx
        .books()
        .filter(|_| ctx.owns("bookorbit", "additions") && ctx.enabled("bookorbit"))
        .map(|books| books.libraries().collect::<Vec<_>>());
    // Les quatre cadrans lisent la même fiche, y compris si seul BookOrbit reste.
    let scopes = &frame["catalogScopes"];
    out["catalogScopes"]["additions"] = scope((
        names,
        books,
        sections,
        &scopes["additions"],
        &scopes["bookorbit"],
    ));
    out["additions"] = data;
}

fn revision(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        s.len() == 20
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

pub(crate) fn project(ctx: &Context, frame: &Value) -> Value {
    let mut out = json!({"timestamp":frame["timestamp"].as_i64(),"failures":{},"observed":{},"stale":{},"versions":{}});
    system(ctx, frame, &mut out);
    volumes(ctx, frame, &mut out);
    services(ctx, frame, &mut out);
    statistics(ctx, frame, &mut out);
    media(ctx, frame, &mut out);
    gallery(ctx, frame, &mut out);
    if ctx.owns("weather", "weather")
        && let Some(rev) = revision(&frame["weatherRevision"])
    {
        out["weatherRevision"] = json!(rev);
    }
    for key in ["additions", "plex", "releases", "requests"] {
        if out.get(key).is_some()
            && let Some(rev) = revision(&frame["versions"][key])
        {
            out["versions"][key] = json!(rev);
        }
    }
    for key in [
        "system",
        "storage",
        "raid",
        "vpn",
        "maintenance",
        "docker_updates",
        "airvpn",
        "location",
        "freebox",
        "dsm",
        "myelectricaldata",
        "tautulli",
        "downloads",
        "uploads",
        "plex",
        "requests",
        "releases",
        "additions",
        "weather",
    ] {
        if out.get(key).is_some() || (key == "weather" && out.get("weatherRevision").is_some()) {
            for group in ["observed", "stale"] {
                if let Some(at) = frame[group][key].as_i64() {
                    out[group][key] = json!(at);
                }
            }
        }
    }
    if out["storage"]["names"].is_object() {
        for group in ["observed", "stale"] {
            if let Some(map) = out[group].as_object_mut()
                && map.contains_key("storage")
            {
                if let Some(at) = host_volume_time(frame) {
                    map.insert("storage".into(), json!(at));
                } else {
                    map.remove("storage");
                }
            }
        }
    }
    if ctx.owns("airvpn", "airvpn")
        && let Some(at) = frame["stale"]["airvpn"].as_i64()
    {
        out["stale"]["airvpn"] = json!(at);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active(ids: &[&str]) -> Context {
        let mut ctx = Context::mock(100, |_, _| Err("offline"));
        ctx.active = Some(
            ids.iter()
                .map(|id| id.to_string())
                .collect::<std::collections::BTreeSet<_>>()
                .into(),
        );
        ctx
    }

    #[test]
    fn managed_energy_keeps_missing_days_without_exposing_other_fields() {
        let mut ctx = Context::network();
        ctx.appdata = Some(Default::default());
        ctx.active = active(&["myelectricaldata"]).active;
        let mut frame = json!({"timestamp":100,"myelectricaldata":{"end":"2026-12-24",
            "days":[1,2,0,null,5,6,null],"previous":null,"private":"meter"}});
        let id = "myelectricaldata";
        let data = project(&ctx, &frame);
        assert_eq!(
            data[id],
            json!({"end":"2026-12-24","days":[1,2,0,null,5,6,null],"previous":null})
        );
        assert!(crate::runtime::incomplete(id, &[id].into(), &data));
        for days in [
            json!([null, null, null, null, null, null, null]),
            json!([0, 2, 3, "meter", 5, 6, null]),
            json!([-1, 1, 2, 3, 4, 5, 6]),
        ] {
            frame[id]["days"] = days;
            assert!(project(&ctx, &frame)[id].is_null());
        }
    }

    #[test]
    fn monitoring_fuses_only_bounded_public_values_at_active_thresholds() {
        let mut ctx = Context::network();
        ctx.appdata = Some(Default::default());
        ctx.active = Some(
            ["cpu", "ram", "raid", "storage"]
                .map(str::to_owned)
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
                .into(),
        );
        let s=crate::settings::EXAMPLE.replace("collectes: {}", "volumes: {data: Images, home: Home}\ncollectes: {}")
            .replace("  seuils: []","  seuils: [{mesure: stockage, avertissement: 70, critique: 83}, {mesure: cpu, avertissement: 60, critique: 73}]");
        ctx.settings = Some(crate::appdata::validate(s.as_bytes()).unwrap().into());
        let mut frame = json!({"timestamp":3000,"observed":{"raid":2998,"storage":2998,"system":2998},
          "system":{"cpu":73,"ram":75,"temp":44,"host":"secret","network":120},
          "storage":{"_at":2977,"root":{"free":3},"data":{"total":100,"free":17,"used":83,"percent":83}},
          "raid":"degraded","disks":[{"slot":1,"state":"sync","ok":true,"smartAt":1,"device":"secret"},
             {"slot":2,"state":"fault","ok":false,"smartAt":2991,"model":"secret"}]});
        let v = project(&ctx, &frame);
        assert_eq!(
            v["system"]["tones"],
            json!({"cpu":"critical","ram":"warning","temp":"good"})
        );
        assert_eq!(v["storage"]["data"]["tone"], "critical");
        assert_eq!(
            v["storage"]["names"],
            json!({"data":"Images","home":"Home"})
        );
        assert_eq!(v["observed"]["storage"], 2977);
        assert!(v["storage"]["root"].is_null());
        assert_eq!(v["raidCount"], json!({"synced":1,"total":2}));
        assert_eq!(v["raidSmart"], false);
        for private in [
            "disks",
            "device",
            "secret",
            "network",
            "_at",
            "avertissement",
            "critique",
        ] {
            assert!(!v.to_string().contains(private));
        }
        frame["raid"] = json!("unknown");
        frame["timestamp"] = json!(3067);
        let v = project(&ctx, &frame);
        assert!(v.get("raidCount").is_none());
        assert_eq!(v["raidSmart"], false);
        assert!(v["storage"]["data"].is_null());
        assert!(v["observed"]["storage"].is_null());
    }

    #[test]
    fn system_history_only_shows_the_selected_measurements() {
        let frame = json!({"timestamp":100,"system":{"cpu":8,"temp":41,"hours":6,
            "temperatures":[[98,41]],"ram":38,"total":16,"used":6,"free":10,
            "history":[[95,4,36],[100,8,38]],"extra":"private"}});
        assert_eq!(
            project(&active(&["cpu"]), &frame)["system"],
            json!({
            "cpu":8,"temp":41,"hours":6,"temperatures":[[98,41]],
            "history":[[95,4,null],[100,8,null]]})
        );
        assert_eq!(
            project(&active(&["ram"]), &frame)["system"],
            json!({
            "ram":38,"total":16,"used":6,"free":10,"history":[[95,null,36],[100,null,38]]})
        );
        assert!(project(&active(&[]), &frame).get("system").is_none());
    }

    #[test]
    fn no_private_diagnostics_or_retired_sources_even_in_metadata() {
        let frame = json!({"timestamp":100,"versions":{"plex":"feed0123456789abcdef"},
            "observed":{"plex":80},"stale":{"system":65},"failures":{"plex":{"reason":"private"}},
            "weatherRevision":"feed0123456789abcdef","incidents":[{"kind":"private"}],
            "gallerySamples":{"bookorbit":95},"library_count":100,"debug":{"url":"private"},
            "catalogScopes":{"requests":[true,false]},"plex":[{"position":4}],"storage":{}});
        assert_eq!(
            project(&active(&["clock"]), &frame),
            json!({
            "timestamp":100,"versions":{},"observed":{},"stale":{},"failures":{}})
        );
    }

    #[test]
    fn airvpn_traffic_requires_a_session_at_the_observed_time() {
        let ctx = active(&["airvpn"]);
        let mut frame = json!({"timestamp":150,"observed":{"airvpn":100},"vpn":"healthy",
            "airvpn":{"days":30,"matched":true,"since":100,"sent":2,"received":3,"download":0,"upload":0}});
        assert_eq!(project(&ctx, &frame)["airvpn"], frame["airvpn"]);
        frame["airvpn"]["received"] = json!(-1);
        assert_eq!(
            project(&ctx, &frame)["airvpn"],
            json!({"days":30,"matched":true,"since":100,"download":0,"upload":0})
        );
        for since in [json!(101), json!(151), json!(-1), Value::Null] {
            frame["airvpn"]["since"] = since;
            let data = project(&ctx, &frame);
            assert_eq!(data["airvpn"], json!({"days":30}));
            assert_eq!(data["vpn"], "healthy");
        }
    }

    #[test]
    fn tunnel_and_docker_summary_belong_to_different_dials() {
        let mut frame = json!({"timestamp":100,"vpn":"healthy",
            "airvpn":{"days":30,"matched":true,"since":10,"received":2,"sent":3,"device":"private"},
            "location":{"country":"France","city":"Port Lumière","lat":48.5,"lon":-5.8,"ip":"private"},
            "maintenance":{"running":3,"total":4,"unhealthy":1,"problems":2,"weather_failed":true},
            "docker_updates":5,"observed":{"vpn":94,"location":95,"airvpn":96,"maintenance":94,"services":94},
            "stale":{"docker_updates":92}});
        let tunnel = project(&active(&["airvpn"]), &frame);
        assert_eq!(
            tunnel["observed"],
            json!({"vpn":94,"location":95,"airvpn":96})
        );
        assert_eq!(
            tunnel["location"],
            json!({"country":"France","city":"Port Lumière","lat":48.5,"lon":-5.8})
        );
        assert_eq!(
            tunnel["airvpn"],
            json!({"days":30,"matched":true,"since":10,"received":2,"sent":3})
        );
        assert!(tunnel.get("maintenance").is_none() && tunnel.get("docker_updates").is_none());
        let docker = project(&active(&["dockhand"]), &frame);
        assert_eq!(
            docker["maintenance"],
            json!({"running":3,"total":4,"unhealthy":1})
        );
        assert_eq!(docker["stale"], json!({"docker_updates":92}));
        assert_eq!(docker["observed"], json!({"maintenance":94}));
        assert!(
            docker.get("vpn").is_none()
                && docker.get("airvpn").is_none()
                && docker.get("location").is_none()
        );
        frame["vpn"] = json!("unknown");
        let unknown = project(&active(&["airvpn"]), &frame);
        assert!(unknown.get("location").is_none());
        assert_eq!(unknown["airvpn"], json!({"days":30}));
    }

    #[test]
    fn raid_omits_device_identifiers_and_storage_omits_raid() {
        let frame = json!({"timestamp":100,"raid":"busy",
            "disks":[{"slot":1,"device":"sda","label":"private","state":"sync","ok":true,"serial":"private",
                "model":"SATA","size":20,"temp":27},{"state":"other","temp":30}],
            "operation":{"action":"check","percent":31,"array":"private"},
            "storage":{"root":{"total":25,"free":5,"used":20,"percent":80,"mount":"private"},
                "shared":true,"home":{"total":18},"extra":"private"}});
        let raid = project(&active(&["raid"]), &frame);
        assert!(raid.get("storage").is_none());
        assert_eq!(raid["raid"], "busy");
        assert_eq!(
            raid["disks"],
            json!([{"slot":1,"state":"sync","ok":true,"model":"SATA","size":20,"temp":27}])
        );
        assert_eq!(raid["operation"], json!({"action":"check","percent":31}));
        let storage = project(&active(&["storage"]), &frame);
        assert_eq!(
            storage["storage"],
            json!({"shared":true,"root":{"total":25,"free":5,"used":20,"percent":80}})
        );
        assert!(
            storage.get("raid").is_none()
                && storage.get("disks").is_none()
                && storage.get("operation").is_none()
        );
    }

    #[test]
    fn seedbox_never_exposes_individual_transfers_or_private_fields() {
        let ctx = active(&["c411"]);
        let mut frame = json!({"timestamp":100, "observed":{"downloads":100},
            "downloads":{"count":2,"speed":7,"stalled":false,"eta":45,"sharing":12,
                "freeBytes":137_438_953_472u64,"path":"PRIVATE","list":[{"name":"PRIVATE"}]},
            "uploads":{"count":1,"speed":3,"files":["PRIVATE"]},"waiting":1,
            "versions":{"downloads":"abcdef0123456789abcd"}});
        let view = project(&ctx, &frame);
        assert_eq!(
            view["downloads"],
            json!({"count":2,"speed":7,"stalled":false,"eta":45,"sharing":12,"freeBytes":137_438_953_472u64})
        );
        assert_eq!(view["uploads"], json!({"count":1,"speed":3}));
        assert_eq!(view["waiting"], 1);
        assert!(view["versions"].get("downloads").is_none());
        assert!(!view.to_string().contains("PRIVATE"));
        for key in ["downloads", "uploads", "waiting"] {
            assert!(project(&active(&[]), &frame).get(key).is_none());
        }
        frame["downloads"]["freeBytes"] = json!({"file":"PRIVATE"});
        frame["downloads"]["sharing"] = json!(-1);
        frame["downloads"]["stalled"] = json!(true);
        let view = project(&ctx, &frame);
        for key in ["freeBytes", "sharing", "eta"] {
            assert!(view["downloads"][key].is_null());
        }
        assert!(!view.to_string().contains("PRIVATE"));
        frame["downloads"]["count"] = json!("PRIVATE");
        assert!(project(&ctx, &frame).get("downloads").is_none());
    }

    #[test]
    fn old_transfers_are_aggregated_and_sessions_are_anonymous() {
        let frame = json!({"timestamp":100,"downloads":[{"speed":7,"percent":60,"eta":null,"left":8,
            "stalled":false,"size":20,"name":"private"}],"uploads":[{"speed":4,"id":"private"}],"waiting":2,
            "speeds":[[98,7,4]],"plex":[{"position":7,"playing":true,"paused":false,"buffering":false,"id":"private"},
                {"position":8,"playing":false,"paused":true,"buffering":false}],
            "playback":123,"versions":{"plex":"0123456789abcdef0123","downloads":"abcdef0123456789abcd","debug":"private"}});
        let data = project(&active(&["plex", "c411"]), &frame);
        assert_eq!(
            data["downloads"],
            json!({"count":1,"speed":7,"eta":null,"stalled":false,"sharing":null,"freeBytes":null})
        );
        assert_eq!(data["uploads"], json!({"count":1,"speed":4}));
        assert_eq!(data["waiting"], 2);
        assert_eq!(
            data["plex"],
            json!([{"playing":true,"paused":false,"buffering":false},
                {"playing":false,"paused":true,"buffering":false}])
        );
        assert_eq!(data["versions"], json!({"plex":"0123456789abcdef0123"}));
        assert!(data.get("speeds").is_none() && data.get("playback").is_none());
    }

    #[test]
    fn plex_privacy_unknown_is_not_playing_and_absent_is_not_empty() {
        let ctx = active(&["plex"]);
        let source =
            json!({"timestamp":100,"versions":{"plex":"0123456789abcdef0123"},"playback":123});
        let absent = project(&ctx, &source);
        assert!(absent.get("plex").is_none() && absent["versions"].get("plex").is_none());
        let mut frame = source;
        frame["plex"] = json!([]);
        assert_eq!(project(&ctx, &frame)["plex"], json!([]));
        for item in [
            json!({"position":42,"paused":false,"title":"private"}),
            json!({"playing":true}),
            json!({"playing":"true","paused":false,"buffering":false}),
            json!({"playing":true,"paused":true,"buffering":false}),
            json!({"playing":true,"paused":false,"buffering":true}),
            json!({"playing":false,"paused":true,"buffering":true}),
            Value::Null,
        ] {
            frame["plex"] = json!([item]);
            let public = project(&ctx, &frame);
            assert_eq!(
                public["plex"],
                json!([{"playing":false,"paused":false,"buffering":false}])
            );
            assert!(public.get("playback").is_none());
        }
    }

    #[test]
    fn scope_tokens_change_on_provider_retirement_without_exposing_permissions() {
        let mut frame = json!({"timestamp":100,"releases":{"count":2,"items":["private"]},"requests":{"count":1},
            "catalogScopes":{"releases":[true,true],"requests":[true,true]},
            "weatherRevision":"abcdef0123456789abcd","observed":{"weather":90,"requests":95,"releases":80},
            "versions":{"requests":{"private":1},"releases":"private"}});
        let ctx = active(&["weather", "releases", "seerr"]);
        let first = project(&ctx, &frame);
        assert_eq!(first["weatherRevision"], "abcdef0123456789abcd");
        assert_eq!(first["versions"], json!({}));
        assert_eq!(first["releases"], json!({"count":2}));
        assert_eq!(first["requests"], json!({"count":1}));
        assert_eq!(
            first["observed"],
            json!({"weather":90,"requests":95,"releases":80})
        );
        frame["timestamp"] = json!(101);
        assert_eq!(
            project(&ctx, &frame)["catalogScopes"],
            first["catalogScopes"]
        );
        for key in ["releases", "requests"] {
            assert!(first["catalogScopes"][key].is_string());
            frame["catalogScopes"][key] = json!([false, true]);
            assert_ne!(
                project(&ctx, &frame)["catalogScopes"][key],
                first["catalogScopes"][key]
            );
        }
    }

    #[test]
    fn gallery_exposes_only_enabled_groups_and_rekeys_when_book_permissions_change() {
        let frame = json!({"timestamp":100,"versions":{"additions":"0123456789abcdef0123"},
            "catalogScopes":{"additions":[true,false,false,true],"bookorbit":[true,false,false,true]},
            "additions":{"day":"2026-01-02","counts":{"Films":2,"Séries":3,"BD":1,"Comics":2,
                "Livres":3,"Manga":4,"Livres audio":5,"private":13},"today":33,"partial":false,
                "limitedGroups":["Séries","Films","private"]},
            "galleryStatus":{"Films":{"at":99,"expired":false,"stale":true,"sections":18},
                "Séries":{"at":98},"Livres audio":{"at":27},"private":{"at":4}},
            "gallerySamples":{"bookorbit":77},"library_count":12});
        let mut ctx = active(&["radarr", "bookorbit", "additions"]);
        let mut settings = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        settings.bookorbit = Some(crate::settings::BookOrbit {
            bd: Some(71),
            comics: None,
            livres: Some(73),
            manga: Some(74),
            ..Default::default()
        });
        ctx.settings = Some(settings.clone().into());
        let data = project(&ctx, &frame);
        assert_eq!(
            data["additions"],
            json!({"day":"2026-01-02","counts":{"Films":2,"BD":1,"Livres":3,"Manga":4},
            "limitedGroups":["Films"]})
        );
        assert_eq!(
            data["galleryStatus"],
            json!({"Films":{"at":99,"expired":false,"stale":true}})
        );
        assert!(data.get("gallerySamples").is_none() && data.get("library_count").is_none());
        assert!(data["catalogScopes"]["additions"].is_string());
        assert!(data["catalogScopes"].get("bookorbit").is_none());
        settings.bookorbit.as_mut().unwrap().bd = Some(81);
        ctx.settings = Some(settings.into());
        assert_ne!(
            project(&ctx, &frame)["catalogScopes"]["additions"],
            data["catalogScopes"]["additions"]
        );
    }

    #[test]
    fn book_only_gallery_uses_the_common_scope_and_excludes_the_legacy_group() {
        let frame = json!({"timestamp":100,"versions":{"additions":"0123456789abcdef0123"},
            "catalogScopes":{"bookorbit":[false,false,false,true]},
            "additions":{"counts":{"Comics":2,"Livres":1,"Manga":3,"Mangas":12}},
            "galleryStatus":{"Manga":{"at":99,"expired":false,"stale":false},"Mangas":{"at":90}}});
        let ctx = active(&["bookorbit", "additions"]);
        let disabled = project(&ctx, &frame);
        assert!(disabled.get("additions").is_none());
        let ctx = ctx.with_books(crate::settings::BookOrbit {
            comics: Some(2),
            livres: Some(3),
            manga: Some(1),
            ..Default::default()
        });
        let data = project(&ctx, &frame);
        assert_eq!(data["versions"]["additions"], "0123456789abcdef0123");
        assert_eq!(
            data["additions"]["counts"],
            json!({"Comics":2,"Livres":1,"Manga":3})
        );
        assert_eq!(data["galleryStatus"]["Manga"]["at"], 99);
        assert!(data["galleryStatus"].get("Mangas").is_none());
        assert!(data["catalogScopes"]["additions"].is_string());
    }

    #[test]
    fn bookorbit_spelling_changes_the_public_scope_but_never_the_labels() {
        let frame = json!({"timestamp":100,"versions":{"additions":"0123456789abcdef0123"},
            "additions":{"counts":{"BD":2,"Manga":3,"Mangas":18,"Bandes dessinées":16}}});
        let view = |books| {
            let ctx = active(&["bookorbit", "additions"])
                .with_books(serde_json::from_value(books).unwrap());
            project(&ctx, &frame)
        };
        let a = view(json!({"bd":7,"manga":8}));
        let b = view(json!({"bandes_dessinees":7,"mangas":8}));
        assert_eq!(b["additions"]["counts"], json!({"BD":2,"Manga":3}));
        assert_eq!(a["additions"], b["additions"]);
        assert_ne!(
            a["catalogScopes"]["additions"],
            b["catalogScopes"]["additions"]
        );
        assert!(!b.to_string().contains("Mangas") && !b.to_string().contains("Bandes dessinées"));
    }

    #[test]
    fn configured_manga_does_not_restore_the_unscoped_legacy_group() {
        let mut ctx = active(&["bookorbit", "additions"]);
        let mut settings = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        settings.bookorbit = Some(crate::settings::BookOrbit {
            bd: None,
            comics: None,
            livres: None,
            manga: Some(8),
            ..Default::default()
        });
        ctx.settings = Some(settings.into());
        let data = project(
            &ctx,
            &json!({"timestamp":100,"additions":{"counts":{"Mangas":23,"Manga":4}}}),
        );
        assert_eq!(data["additions"]["counts"], json!({"Manga":4}));
    }

    #[test]
    fn plex_access_scope_tracks_the_selection_even_if_the_size_is_unchanged() {
        let ctx = active(&["additions", "radarr"]);
        let mut frame = json!({"timestamp":100,"additions":{"counts":{"Films":2}},
            "galleryStatus":{"Films":{"at":95,"sections":1,"sectionScope":"private-first"}}});
        let first = project(&ctx, &frame);
        frame["galleryStatus"]["Films"]["at"] = json!(99);
        frame["galleryStatus"]["Films"]["stale"] = json!(true);
        assert_eq!(
            project(&ctx, &frame)["catalogScopes"],
            first["catalogScopes"]
        );
        frame["galleryStatus"]["Films"]["sectionScope"] = json!("private-second");
        let next = project(&ctx, &frame);
        assert_ne!(
            next["catalogScopes"]["additions"],
            first["catalogScopes"]["additions"]
        );
        for public in [first, next] {
            assert!(public["catalogScopes"]["additions"].is_string());
            assert!(!public.to_string().contains("private-"));
            assert!(
                public["galleryStatus"]["Films"]
                    .get("sectionScope")
                    .is_none()
            );
        }
    }

    #[test]
    fn a_reduced_gallery_scope_invalidates_the_sheet_without_exposing_section_counts() {
        let ctx = active(&["additions", "radarr"]);
        let mut frame = json!({"timestamp":100,"catalogScopes":{"additions":[true,false,false,false]},
            "additions":{"counts":{"Films":2}},
            "galleryStatus":{"Films":{"at":95,"sections":3},"Livres audio":{"sections":2}}});
        let before = project(&ctx, &frame);
        assert!(before["galleryStatus"]["Films"].get("sections").is_none());
        frame["galleryStatus"]["Films"]["at"] = json!(99);
        frame["galleryStatus"]["Livres audio"]["sections"] = json!(1);
        assert_eq!(
            project(&ctx, &frame)["catalogScopes"],
            before["catalogScopes"]
        );
        frame["galleryStatus"]["Films"]["sections"] = json!(2);
        assert_ne!(
            project(&ctx, &frame)["catalogScopes"],
            before["catalogScopes"]
        );
    }

    #[test]
    fn no_orphaned_smart_details_or_unowned_sources() {
        let mut ctx = active(&["raid", "storage", "dockhand", "airvpn", "cpu", "ram"]);
        ctx.owners = Some(
            [
                ("volumes", "raid"),
                ("system", "ram"),
                ("services", "airvpn"),
            ]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into(),
        );
        let data = project(
            &ctx,
            &json!({"timestamp":100,"raid":null,"storage":{"shared":true},
            "disks":[{"temp":41}],"operation":{"action":"check","percent":31},"vpn":"healthy",
            "maintenance":{"running":4},"location":{"country":"France"},"system":{"cpu":25,"ram":42},
            "observed":{"raid":91,"storage":92,"maintenance":93,"vpn":94,"location":95,"system":96}}),
        );
        assert_eq!(
            data,
            json!({"timestamp":100,"vpn":"healthy","system":{"ram":42},
            "failures":{},"versions":{},"observed":{"vpn":94,"system":96},"stale":{}})
        );
    }

    #[test]
    fn unknown_raid_state_still_displays_confirmed_smart_readings() {
        let frame = json!({"timestamp":100,"raid":"unknown",
            "disks":[{"state":"unknown","ok":false,"temp":48,"device":"private"}]});
        let data = project(&active(&["raid"]), &frame);
        assert_eq!(data["raid"], "unknown");
        assert_eq!(
            data["disks"],
            json!([{"state":"unknown","ok":false,"temp":48}])
        );
    }

    #[test]
    fn a_tunnel_exit_must_not_serve_an_address_or_precise_coordinates() {
        let ctx = active(&["airvpn"]);
        let mut frame = json!({"timestamp":100,"vpn":"healthy","location":{
            "country":"Côte d’Ivoire","city":"203.0.113.7","lat":5.359951,"lon":-4.008256}});
        let data = project(&ctx, &frame);
        assert_eq!(
            data["location"],
            json!({"country":"Côte d’Ivoire","lat":5.4,"lon":-4.0})
        );
        frame["location"]["country"] = json!("https://example.invalid/private");
        assert!(project(&ctx, &frame).get("location").is_none());
    }

    #[test]
    fn restored_charts_keep_their_sample_window_and_drop_the_old_freebox_series() {
        let ctx = active(&["cpu", "freebox-delta"]);
        let data = project(
            &ctx,
            &json!({"timestamp":30100,"stale":{"system":30000,"freebox":30000},
            "system":{"history":[[15599,9,8],[15600,3,7],[30000,6,9],[30001,1,1]],
                "temperatures":[[15599,20],[15600,21],[30000,22]]},
            "freebox":{"history":[[29099,2,3],[29100,4,5],[30000,1,1],[30001,1,1]]}}),
        );
        assert_eq!(
            data["system"]["history"],
            json!([[15600, 3, null], [30000, 6, null]])
        );
        assert_eq!(
            data["system"]["temperatures"],
            json!([[15600, 21], [30000, 22]])
        );
        assert!(data["freebox"].get("history").is_none());
    }

    #[test]
    fn freebox_projects_only_current_measurements_and_never_restores_a_call_count() {
        let ctx = active(&["freebox-delta"]);
        let mut frame = json!({"timestamp":100,"observed":{"freebox":99},
            "freebox":{"down":0,"up":1,"bandwidth_down":8_000_000_000_u64,"bandwidth_up":700_000_000,
                "uptime":0,"missed":0,"history":[[98,1,2]],"online":true,"fiber":true,
                "temperature":35,"devices":3,"model":"private","calls":[{"number":"private"}]}});
        let mut expected = json!({"down":0,"up":1,"bandwidth_down":8_000_000_000_u64,
            "bandwidth_up":700_000_000,"uptime":0,"missed":0});
        assert_eq!(project(&ctx, &frame)["freebox"], expected);
        assert!(project(&active(&[]), &frame).get("freebox").is_none());
        expected.as_object_mut().unwrap().remove("missed");
        frame["observed"] = json!({});
        frame["stale"] = json!({"freebox":99});
        assert_eq!(project(&ctx, &frame)["freebox"], expected);
        frame["stale"] = json!({});
        assert_eq!(project(&ctx, &frame)["freebox"], expected);
        frame["observed"] = json!({"freebox":99});
        for invalid in [
            json!(-1),
            json!(1.5),
            json!("4"),
            json!(null),
            json!({"private":10}),
        ] {
            frame["freebox"]["missed"] = invalid;
            assert_eq!(project(&ctx, &frame)["freebox"], expected);
        }
    }

    #[test]
    fn nested_fields_and_chart_rows_cannot_smuggle_private_data() {
        let ctx = active(&[
            "dsm",
            "freebox-delta",
            "myelectricaldata",
            "tautulli",
            "cpu",
            "ram",
        ]);
        let data = project(
            &ctx,
            &json!({"timestamp":100,
            "dsm":{"uptime":20,"cpu":2,"ram":10,"latency":3,"volume":{"free":8,"total":20,"id":"private"}},
            "freebox":{"history":[[85,4,5,"private"],[90,1,2],[92,{"id":"private"},3]],
                "down":1,"up":2,"online":true,"fiber":false,"devices":3,"uptime":9,"token":"private"},
            "myelectricaldata":{"end":"2026-01-01","days":[1,2,3,4,5,6,7],"previous":43,"meter":"private"},
            "tautulli":{"private":7,"2026-01-01":2,"2025-01-01":8,"2026-01-03":{"id":"private"}},
            "system":{"cpu":{"id":"private"},"history":[[99,2,5],[100,"private",1]]}}),
        );
        assert_eq!(
            data["dsm"],
            json!({"uptime":20,"cpu":2,"ram":10,"latency":3,"volume":{"free":8,"total":20}})
        );
        assert_eq!(data["freebox"], json!({"down":1,"up":2,"uptime":9}));
        assert_eq!(
            data["myelectricaldata"],
            json!({"end":"2026-01-01","days":[1,2,3,4,5,6,7],"previous":43})
        );
        assert_eq!(data["tautulli"], json!({"2026-01-01":2}));
        assert_eq!(data["system"]["history"], json!([[99, 2, 5]]));
        assert!(!data.to_string().contains("private"));
    }
}

#[test]
fn an_expired_group_changes_the_permission_token_but_a_new_reading_does_not() {
    let ctx =
        Context::mock(210, |_, _| Err("unavailable")).with_books(crate::settings::BookOrbit {
            comics: Some(42),
            ..Default::default()
        });
    let mut frame = json!({"timestamp":210,"versions":{"additions":"0123456789abcdef0123"},
        "galleryStatus":{"Comics":{"at":190,"expired":false},"Films":{"at":201}},
        "additions":{"day":"1970-01-01","counts":{"Comics":2,"Films":3}}});
    let token = |value: &Value| project(&ctx, value)["catalogScopes"]["additions"].clone();
    let initial = token(&frame);
    assert!(initial.is_string());
    frame["galleryStatus"]["Comics"]["at"] = json!(208);
    frame["galleryStatus"]["Comics"]["stale"] = json!(true);
    assert_eq!(token(&frame), initial);
    frame["galleryStatus"]["Comics"]["expired"] = json!(true);
    assert_ne!(token(&frame), initial);
}
