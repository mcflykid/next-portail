use crate::{Context, Result, date, files::Output, rows};
use serde_json::{Value, json};

fn calendar_scope(ctx: &Context) -> Value {
    let providers = ["radarr", "sonarr"];
    json!(providers.map(|id| ctx.poster_available(id)))
}
fn book_scope(ctx: &Context) -> Option<String> {
    use sha2::{Digest, Sha256};
    let groups = ctx.books()?.libraries().collect::<Vec<_>>();
    if groups.is_empty() {
        return None;
    }
    let bytes = serde_json::to_vec(&groups).ok()?;
    // Le premier classement par nom acceptait les bibliothèques inconnues.
    // Son empreinte du seul YAML ne permet pas de reprendre leurs fiches.
    Some(format!("strict-v1:{:x}", Sha256::digest(bytes)))
}

pub fn invalidated_by(
    key: &str,
    old: Option<&Value>,
    new: &Value,
    gap: bool,
) -> &'static [&'static str] {
    if key == "services"
        && new["vpn"] == "healthy"
        && (gap || old.is_some_and(|s| s["vpn"].is_string() && s["vpn"] != "healthy"))
    {
        &["airvpn", "location"]
    } else {
        &[]
    }
}
pub fn affected(key: &str, old: &std::collections::BTreeSet<String>, ctx: &Context) -> bool {
    let dependencies: &[&str] = match key {
        "additions" => &["radarr", "sonarr", "deemix"],
        "releases" | "requests" => &["radarr", "sonarr"],
        "volumes" => &["raid", "storage"],
        "services" => &["dockhand", "airvpn"],
        _ => &[],
    };
    dependencies
        .iter()
        .any(|&id| old.contains(id) != ctx.enabled(id))
}
pub fn projection_only(key: &str, old: &std::collections::BTreeSet<String>, ctx: &Context) -> bool {
    let ids = match key {
        "services" => ["dockhand", "airvpn"],
        "volumes" => ["raid", "storage"],
        "system" => ["cpu", "ram"],
        _ => return false,
    };
    ids.iter().all(|id| !ctx.enabled(id) || old.contains(*id))
}
pub fn release_posters(ctx: &Context, old: &std::collections::BTreeSet<String>) {
    // Invalider après l'arrêt des lecteurs, même si les galeries ont été retirées avant eux.
    for app in ["radarr", "sonarr"] {
        if old.contains(app) != ctx.poster_available(app) {
            ctx.cache.invalidate(&format!("media_poster:{app}:"));
        }
    }
}

#[test]
fn poster_retirement_only_clears_the_removed_app() {
    let mut ctx = Context::mock(0, |_, _| Err("unavailable"));
    let old = ["radarr".to_owned(), "sonarr".to_owned()].into();
    ctx.active = Some(std::sync::Arc::new(["sonarr".to_owned()].into()));
    ctx.cache_put("media_poster:radarr:1", json!("a"), 600);
    ctx.cache_put("media_poster:sonarr:1", json!("b"), 600);
    release_posters(&ctx, &old);
    assert!(ctx.cache_get("media_poster:radarr:1").is_none());
    assert_eq!(ctx.cache_get("media_poster:sonarr:1"), Some(json!("b")));
}

pub fn release(ctx: &Context, key: &str, plan: &crate::catalog::Plan) {
    if matches!(key, "releases" | "requests")
        && !plan.contains_key("releases")
        && !plan.contains_key("requests")
    {
        ctx.cache.invalidate("media_poster:");
    }
    let prefixes: &[&str] = match key {
        "system" | "volumes" if !plan.contains_key("system") && !plan.contains_key("volumes") => {
            &["system_sample", "beszel_token"]
        }
        "system" => &["system_sample"],
        "requests" if !plan.contains_key("requests") => &["seerr_"],
        "bookorbit" => &["bookorbit_"],
        "dsm" => &["dsm_"],
        "plex" | "additions" if !plan.contains_key("plex") && !plan.contains_key("additions") => {
            &["media_plex:"]
        }
        _ => &[],
    };
    if key == "additions" {
        for (app, kind) in [
            ("radarr", "movie"),
            ("sonarr", "show"),
            ("deemix", "artist"),
        ] {
            if !ctx.enabled(app) || !plan.contains_key(key) {
                ctx.cache.invalidate(&format!("plex_sections:{kind}"));
            }
        }
    }
    for prefix in prefixes {
        ctx.cache.invalidate(prefix)
    }
}
fn depends_on_catalog(key: &str) -> bool {
    matches!(key, "additions" | "bookorbit" | "releases")
}
pub fn delay(key: &str, start: i64, now: i64, interval: u64) -> u64 {
    if !depends_on_catalog(key) {
        return interval;
    }
    calendar_delay(start, now, interval, &crate::config::timezone())
}

fn calendar_delay(start: i64, now: i64, interval: u64, zone: &jiff::tz::TimeZone) -> u64 {
    if let Ok((_, _, next)) = crate::civil_day(start, zone) {
        if now >= next {
            return 0;
        }
        return interval.min((next - start).max(1) as u64);
    }
    interval
}

#[test]
fn calendar_uses_first_real_instant_of_each_civil_day() {
    // Les dates UTC attendues sont indépendantes du fuseau du processus de test.
    let cases = [
        (
            "America/Sao_Paulo",
            "2018-11-04",
            "2018-11-04T03:00:00Z",
            23,
        ),
        ("Pacific/Apia", "2011-12-29", "2011-12-29T10:00:00Z", 24),
        ("Europe/Paris", "2026-03-29", "2026-03-28T23:00:00Z", 23),
        ("Europe/Paris", "2026-10-25", "2026-10-24T22:00:00Z", 25),
        ("America/Havana", "2020-11-01", "2020-11-01T04:00:00Z", 25),
    ];
    for (name, day, start, hours) in cases {
        let zone = &jiff::tz::TimeZone::get(name).unwrap();
        let first = start.parse::<jiff::Timestamp>().unwrap().as_second();
        let next = first + hours * 3600;
        for stamp in [first, next - 1] {
            let (date, from, until) = crate::civil_day(stamp, zone).unwrap();
            assert_eq!(date.to_string(), day, "{name}");
            assert_eq!((from, until), (first, next), "{name}");
        }
        for boundary in [first, next] {
            assert_eq!(
                calendar_delay(boundary - 3, boundary - 1, 300, zone),
                3,
                "{name}"
            );
            assert_eq!(
                calendar_delay(boundary - 3, boundary, 300, zone),
                0,
                "{name}"
            );
            assert_eq!(
                crate::civil_day(boundary, zone).unwrap().1,
                boundary,
                "{name}"
            );
        }
    }
}

#[test]
fn schedule_from_start_and_retry_after_paris_midnight() {
    let midnight = crate::config::timezone()
        .to_timestamp(jiff::civil::date(2026, 12, 30).at(0, 0, 0, 0))
        .unwrap()
        .as_second();
    for key in ["additions", "bookorbit", "releases"] {
        assert_eq!(delay(key, midnight - 20, midnight - 15, 300), 20);
        assert_eq!(delay(key, midnight - 5, midnight, 300), 0);
    }
    assert_eq!(delay("plex", midnight - 1, midnight, 5), 5);
}

#[derive(Default)]
pub struct Assets {
    groups: serde_json::Map<String, Value>,
    revision: Option<String>,
}
fn gallery_owner(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "Films" => Some(("additions", "radarr")),
        "Séries" => Some(("additions", "sonarr")),
        "Albums" => Some(("additions", "deemix")),
        "BD" | "Comics" | "Livres" | "Manga" => Some(("bookorbit", "bookorbit")),
        _ => None,
    }
}

fn retain_plex_groups(fields: &mut Value, keep: impl Fn(&str) -> bool + Copy) -> bool {
    let data = &mut fields["additions"];
    for field in ["groups", "counts", "sections", "sectionScopes"] {
        if let Some(map) = data[field].as_object_mut() {
            map.retain(|name, _| keep(name));
        }
    }
    for field in ["failedGroups", "limitedGroups", "revokedGroups"] {
        if let Some(list) = data[field].as_array_mut() {
            list.retain(|v| v.as_str().is_some_and(keep));
        }
    }
    data["groups"].as_object().is_some_and(|g| !g.is_empty())
}

// Un changement de génération annule la collecte sans effacer les autres propriétaires.
pub fn retain_fields(key: &str, ctx: &Context, fields: &mut Value) -> bool {
    match key {
        "system" => {
            let Some(map) = fields.get_mut(key).and_then(Value::as_object_mut) else {
                return false;
            };
            // La courbe commune est reconstruite par finish_system à chaque publication.
            map.retain(|name, _| match name.as_str() {
                "cpu" | "temp" | "_tempAt" | "temperatures" | "hours" => ctx.owns("system", "cpu"),
                "ram" | "total" | "used" | "free" => ctx.owns("system", "ram"),
                "_sampleAt" => ctx.owns("system", "cpu") || ctx.owns("system", "ram"),
                _ => false,
            });
            map.get("cpu").is_some_and(Value::is_number)
                || map.get("ram").is_some_and(Value::is_number)
                || (ctx.monitoring()
                    && ctx.sonde_configured()
                    && map.get("temp").is_some_and(Value::is_number)
                    && map.get("_tempAt").is_some_and(Value::is_i64))
        }
        "additions" => retain_plex_groups(fields, |s| {
            gallery_owner(s).is_some_and(|(source, id)| source == key && ctx.enabled(id))
        }),
        "services" => {
            if let Some(map) = fields.as_object_mut() {
                map.retain(|name, _| {
                    ctx.owns(
                        "services",
                        if name == "vpn" { "airvpn" } else { "dockhand" },
                    )
                });
                return !map.is_empty();
            }
            false
        }
        "volumes" => {
            if let Some(map) = fields.as_object_mut() {
                map.retain(|name, _| {
                    ctx.owns(
                        "volumes",
                        if name == "storage" { "storage" } else { "raid" },
                    )
                });
                return !map.is_empty();
            }
            false
        }
        _ => false,
    }
}

impl Assets {
    pub fn revoke_plex_groups(
        &mut self,
        revoked: &[Value],
        fields: &mut Value,
        old: &mut Value,
    ) -> bool {
        let keep = |name: &str| {
            !matches!(gallery_owner(name), Some(("additions", _)))
                || !revoked.iter().any(|group| group == name)
        };
        // La fiche peut déjà être séparée du relevé. Une nouvelle panne avant
        // publication ne doit pas non plus reprendre la dernière date du groupe.
        self.groups.retain(|name, _| keep(name));
        self.revision = None;
        if let Some(statuses) = old.get_mut("galleryStatus").and_then(Value::as_object_mut) {
            statuses.retain(|name, _| keep(name));
        }
        fields["additions"]["partial"] = json!(true);
        retain_plex_groups(fields, keep)
    }

    pub fn prune(&mut self, key: &str, ctx: &Context, active: bool) {
        let size = self.groups.len();
        self.groups.retain(|name, _| {
            gallery_owner(name)
                .is_some_and(|(source, id)| source != key || (active && ctx.enabled(id)))
        });
        if size != self.groups.len() {
            self.revision = None;
        }
    }
    fn split(&mut self, key: &str, v: &mut Value) {
        if matches!(key, "additions" | "bookorbit")
            && let Some(groups) = v[key]["groups"].as_object_mut()
        {
            let mut failed = Vec::new();
            for (name, items) in groups {
                if items.is_null() {
                    failed.push(name.clone());
                    self.groups.entry(name.clone()).or_insert(Value::Null);
                } else {
                    self.groups.insert(name.clone(), items.take());
                }
            }
            if !failed.is_empty() {
                v[key]["failedGroups"] = json!(failed);
            }
            self.revision = None;
        }
    }
    // La fiche est commune, mais chaque catégorie a sa propre durée de vie.
    fn gallery_status(&mut self, data: &mut Value, old: &Value, now: i64) {
        for key in ["additions", "bookorbit"] {
            let Some(names) = data[key]["groups"]
                .as_object()
                .map(|g| g.keys().cloned().collect::<Vec<_>>())
            else {
                continue;
            };
            let source_stamp = data["stale"][key]
                .as_i64()
                .or_else(|| data["observed"][key].as_i64());
            for name in names {
                let revoked = data[key]["revokedGroups"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|group| group == &name));
                let failed = data[key]["failedGroups"]
                    .as_array()
                    .is_some_and(|v| v.contains(&json!(name)));
                let stale = failed || data["stale"][key].is_number();
                let previous = &old["galleryStatus"][&name];
                let stamp = if revoked {
                    None
                } else if failed
                    || (stale
                        && previous.is_object()
                        && old["gallerySamples"][key].as_i64() == source_stamp)
                {
                    previous["at"].as_i64().or_else(|| {
                        // Première publication après mise à niveau de l’ancien index.
                        if old.get("galleryStatus").is_none()
                            && self.groups.get(&name).is_some_and(Value::is_array)
                        {
                            old["gallerySamples"][key].as_i64()
                        } else {
                            None
                        }
                    })
                } else {
                    source_stamp
                };
                let expired = stamp.is_some_and(|t| t > now || now - t >= 3600);
                if failed && data["failures"][key].is_null() {
                    data["failures"][key] =
                        json!({"source":key,"at":source_stamp,"reason":"partial"});
                }
                if expired || stamp.is_none() {
                    if self.groups.get(&name).is_some_and(Value::is_array) {
                        self.groups.insert(name.clone(), Value::Null);
                        self.revision = None;
                    }
                    if let Some(counts) = data[key]["counts"].as_object_mut() {
                        counts.remove(&name);
                    }
                } else if failed
                    && old["additions"]["day"] == data[key]["day"]
                    && self.groups.get(&name).is_some_and(Value::is_array)
                {
                    data[key]["counts"][&name] = old["additions"]["counts"][&name].clone();
                    if old["additions"]["limitedGroups"]
                        .as_array()
                        .is_some_and(|v| v.contains(&json!(name)))
                    {
                        let mut limited = data[key]["limitedGroups"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        limited.push(json!(name));
                        data[key]["limitedGroups"] = json!(limited);
                    }
                }
                data["galleryStatus"][&name] = json!({"at":stamp,"stale":stale,"expired":expired});
                // Ne conserver aucun repère d’une catégorie dont l’accès est retiré.
                if key == "additions" && !revoked {
                    if let Some(n) = data[key]["sections"][&name]
                        .as_u64()
                        .or_else(|| previous["sections"].as_u64())
                    {
                        data["galleryStatus"][&name]["sections"] = json!(n);
                    }
                    if let Some(scope) = data[key]["sectionScopes"][&name]
                        .as_str()
                        .or_else(|| previous["sectionScope"].as_str())
                    {
                        data["galleryStatus"][&name]["sectionScope"] = json!(scope);
                    }
                }
            }
        }
    }
    fn version(&mut self, out: &mut Output, keys: &Value) -> Result<String> {
        let before = self.groups.len();
        self.groups.retain(|name, _| keys.get(name).is_some());
        if self.groups.len() != before {
            self.revision = None
        }
        if let Some(ref revision) = self.revision
            && out.unchanged(&out.root.join("nouveautes.json"))
        {
            return Ok(revision.clone());
        }
        let bytes = serde_json::to_vec(&self.groups).map_err(|_| "invalid")?;
        let revision = out.write("nouveautes.json", &bytes)?;
        self.revision = Some(revision.clone());
        Ok(revision)
    }
    pub fn restore(&mut self, ctx: &Context, key: &str, old: &Value) -> Option<(i64, Value)> {
        // Les anciens instantanés mélangeaient les deux titulaires sans trace du retrait.
        if key == "system" && old.get("_cpuHistoryFrom").is_none() {
            return None;
        }
        if key == "bookorbit" && old["_bookScope"].as_str()? != book_scope(ctx)? {
            return None;
        }
        // Une fiche valide peut encore contenir les sorties ou les affiches
        // d'une application retirée pendant l'arrêt du collecteur.
        if matches!(key, "releases" | "requests")
            && old["catalogScopes"][key] != calendar_scope(ctx)
        {
            return None;
        }
        let stamp = if matches!(key, "additions" | "bookorbit") && old["gallerySamples"].is_object()
        {
            old["gallerySamples"][key].as_i64()?
        } else {
            old["stale"][key]
                .as_i64()
                .or_else(|| old["observed"][key].as_i64())?
        };
        let now = ctx.now();
        if !(now - 3600..=now).contains(&stamp)
            || (key == "releases" && date(stamp).ok()? != date(now).ok()?)
        {
            return None;
        }
        let mut v = json!({});
        let checked = |name: &str, version: &str| checked_sheet(ctx, name, version);
        match key {
            "downloads" if ctx.owns("downloads", "c411") => v = crate::public::seedbox(old)?,
            "downloads" => return None,
            "freebox" => {
                let router = crate::public::freebox(&old[key], false);
                if !ctx.owns("freebox", "freebox-delta") || router.as_object()?.is_empty() {
                    return None;
                }
                v[key] = router;
            }
            "additions" | "bookorbit" => {
                let gallery = checked("nouveautes.json", old["versions"]["additions"].as_str()?)?;
                let mut groups = json!({});
                let mut counts = json!({});
                for (name, value) in gallery.as_object()? {
                    if gallery_owner(name)
                        .is_some_and(|(source, id)| source == key && ctx.enabled(id))
                        && (key != "bookorbit"
                            || ctx.books()?.groups().any(|(group, _)| group == name))
                        && (value.is_array() || value.is_null())
                    {
                        groups[name] = value.clone();
                        if let Some(n) = old["additions"]["counts"][name].as_u64() {
                            counts[name] = json!(n)
                        }
                    }
                }
                if !groups.as_object()?.values().any(Value::is_array) {
                    return None;
                }
                v[key] = json!({"groups":groups,"counts":counts,"day":old["additions"]["day"],"libraryCount":old["library_count"]});
                if key == "additions" {
                    let limited = old["additions"]["limitedGroups"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .filter(|name| groups[*name].is_array())
                        .collect::<Vec<_>>();
                    v[key]["partial"] = json!(
                        !limited.is_empty() || groups.as_object()?.values().any(Value::is_null)
                    );
                    v[key]["limitedGroups"] = json!(limited);
                }
                self.split(key, &mut v);
            }
            "weather" => {
                let version = old["weatherRevision"].as_str()?;
                let w = checked("meteo.json", version)?;
                v["_revision"] = json!(version);
                if w["hours"].as_array()?.len() != 24
                    || !(ctx.now() - 3600..=ctx.now()).contains(&w["updated"].as_i64()?)
                {
                    return None;
                }
            }
            "plex" => {
                let sessions = old[key].as_array()?;
                let mut live = Vec::with_capacity(sessions.len());
                if !sessions.is_empty() || old["versions"].get(key).is_some() {
                    let version = old["versions"][key].as_str()?;
                    let sheet = checked("details-plex.json", version)?;
                    let details = sheet.as_array()?;
                    if details.len() != sessions.len() {
                        return None;
                    }
                    for (item, detail) in sessions.iter().zip(details) {
                        // L'ancien index attestait la pause et la fiche associée
                        // le chargement. Aucun des deux ne prouvait la lecture.
                        let state =
                            if item.get("playing").is_none() && item.get("buffering").is_none() {
                                crate::public::plex_state(&json!({
                                    "playing":false, "paused":item["paused"].as_bool(),
                                    "buffering":detail["buffering"].as_bool()
                                }))
                            } else {
                                crate::public::plex_state(item)
                            };
                        live.push(state);
                    }
                    v["_revision"] = json!(version);
                }
                v[key] = Value::Array(live);
                v["_restorePlex"] = json!(true);
            }
            _ => {
                let fields: &[&str] = match key {
                    "services" => &["vpn", "maintenance"],
                    "volumes" => &["raid", "raidAt", "storage", "operation", "disks"],
                    _ => &[key],
                };
                for &field in fields {
                    if let Some(value) = old.get(field) {
                        v[field] = value.clone()
                    }
                }
                if v.as_object()?.is_empty()
                    || (matches!(key, "volumes" | "services" | "system")
                        && !retain_fields(key, ctx, &mut v))
                {
                    return None;
                }
                if let Some(version) = old["versions"][key].as_str() {
                    checked(&format!("details-{key}.json"), version)?.as_array()?;
                    v["_revision"] = json!(version);
                }
            }
        }
        Some((stamp, v))
    }
}
fn checked_sheet(ctx: &Context, name: &str, version: &str) -> Option<Value> {
    use sha2::{Digest, Sha256};
    let bytes = crate::files::read(&ctx.output.join(name), 64 * 1024 * 1024).ok()?;
    if &format!("{:x}", Sha256::digest(&bytes))[..20] != version {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

#[test]
fn seedbox_restore_reduces_the_old_index_without_republishing_its_detail_sheet() {
    let ctx = Context::mock(120, |_, _| Err("unavailable"));
    let mut old = json!({"observed":{"downloads":100},"versions":{"downloads":"abcdef0123456789abcd"},
        "downloads":[{"speed":7,"stalled":false,"eta":10,"name":"PRIVATE","left":79},
            {"speed":18,"stalled":false,"eta":45,"percent":7}],
        "uploads":[{"speed":6,"file":"PRIVATE"},{"speed":4}],"waiting":2});
    let mut assets = Assets::default();
    let (stamp, summary) = assets.restore(&ctx, "downloads", &old).unwrap();
    assert_eq!(stamp, 100);
    assert_eq!(
        summary,
        json!({"downloads":{"count":2,"speed":25,"stalled":false,"eta":45,"sharing":null,"freeBytes":null},
        "uploads":{"count":2,"speed":10},"waiting":2})
    );
    old["downloads"][0]["eta"] = Value::Null;
    assert!(assets.restore(&ctx, "downloads", &old).unwrap().1["downloads"]["eta"].is_null());
    old["uploads"][0]["speed"] = json!(u64::MAX);
    assert!(assets.restore(&ctx, "downloads", &old).is_none());
}

#[test]
fn freebox_restore_discards_private_legacy_fields_even_without_a_new_reading() {
    let ctx = Context::mock(120, |_, _| Err("unavailable"));
    let mut old = json!({"observed":{"freebox":100},"freebox":{"down":80,"up":12,"uptime":9,
        "online":true,"fiber":true,"devices":3,"temperature":35,"model":"private",
        "history":[[100,80,12]],"calls":[{"number":"private"}],"missed":5}});
    let mut assets = Assets::default();
    assert_eq!(
        assets.restore(&ctx, "freebox", &old),
        Some((100, json!({"freebox":{"down":80,"up":12,"uptime":9}})))
    );
    old["freebox"] = json!({"online":false,"history":[[99,1,2]],"missed":3});
    assert!(assets.restore(&ctx, "freebox", &old).is_none());
}

// Une demande appartient à Seerr, son affiche à Radarr ou Sonarr.
// Conserver la date du relevé même si la fiche doit être réécrite.
pub fn restrict_posters(ctx: &Context, fields: &mut Value, denied: [bool; 2]) -> Option<bool> {
    if let Some(revision) = fields["_revision"].as_str() {
        let rows = checked_sheet(ctx, "details-requests.json", revision)?;
        let count = fields["requests"]["count"].as_u64()?;
        *fields = json!({"requests":[count,rows]});
    } else if fields["requests"]["count"] == 0 {
        // Aucune fiche à réécrire pour une liste déjà publiée sans entrée.
        return Some(false);
    }
    for row in fields.get_mut("requests")?.get_mut(1)?.as_array_mut()? {
        if denied[usize::from(row["series"].as_bool()?)] {
            row["cover"] = Value::Null;
        }
    }
    Some(true)
}

pub fn intact(out: &mut Output, key: &str, v: &mut Value) -> bool {
    if !intact_source(out, key, v) {
        return false;
    }
    // L'ancienne fiche vérifiée doit aussi disparaître de la sortie historique.
    // Remplacer sa révision dans le travail en mémoire avant la publication.
    if key == "plex" && v["_restorePlex"] == true {
        return prepare_plex(out, v).is_ok();
    }
    true
}

fn intact_source(out: &mut Output, key: &str, v: &Value) -> bool {
    use sha2::{Digest, Sha256};
    let Some(revision) = v["_revision"].as_str() else {
        return true;
    };
    let name = if key == "weather" {
        "meteo.json".to_owned()
    } else {
        format!("details-{key}.json")
    };
    let path = out.root.join(&name);
    if out.unchanged(&path) {
        return true;
    }
    // À la reprise ou après remplacement, rétablir l’identité uniquement sur empreinte conforme.
    let Ok(bytes) = crate::files::read(&path, 64 * 1024 * 1024) else {
        return false;
    };
    &format!("{:x}", Sha256::digest(&bytes))[..20] == revision && out.write(&name, &bytes).is_ok()
}

fn prepare_plex(out: &mut Output, v: &mut Value) -> Result<()> {
    let sessions = rows(&v["plex"])?;
    let sheet = crate::sheets::plex(sessions.len());
    let revision = out.write("details-plex.json", sheet.to_string().as_bytes())?;
    let mut fields = json!({});
    if !sessions.is_empty() {
        fields["_revision"] = json!(revision);
    }
    fields["plex"] = Value::Array(sessions.iter().map(crate::public::plex_state).collect());
    *v = fields;
    Ok(())
}

pub fn prepare(assets: &mut Assets, out: &mut Output, key: &str, v: &mut Value) -> Result<()> {
    assets.split(key, v);
    let details = match key {
        "weather" => {
            let revision = out.write("meteo.json", v["weather"].to_string().as_bytes())?;
            *v = json!({"_revision":revision});
            return Ok(());
        }
        "requests" => {
            let entries = v[key][1].take();
            v[key] = json!({"count":v[key][0]});
            entries
        }
        "releases" => {
            let entries = v[key].take();
            v[key] = json!({"count":rows(&entries)?.len()});
            entries
        }
        "plex" => return prepare_plex(out, v),
        "downloads" => {
            *v = crate::public::seedbox(v).ok_or("invalid")?;
            return Ok(());
        }
        _ => return Ok(()),
    };
    let revision = out.write(
        &format!("details-{key}.json"),
        details.to_string().as_bytes(),
    )?;
    if !rows(&details)?.is_empty() {
        v["_revision"] = json!(revision)
    }
    Ok(())
}
fn points(
    old: &Value,
    stamp: i64,
    window: i64,
    max: usize,
    bucket: i64,
    a: &Value,
    b: &Value,
) -> Value {
    let mut points: Vec<_> = old
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter(|v| {
            v.as_array()
                .is_some_and(|p| p.len() == 3 && p.iter().all(Value::is_number))
                && v[0]
                    .as_i64()
                    .is_some_and(|t| t >= stamp - window && t / bucket < stamp / bucket)
        })
        .take(max - 1)
        .cloned()
        .collect();
    points.reverse();
    points.push(json!([stamp, a, b]));
    Value::Array(points)
}
fn hide(data: &mut Value, fields: &[&str]) {
    for &field in fields {
        data.as_object_mut().unwrap().remove(field);
        for group in ["stale", "observed", "versions"] {
            data[group].as_object_mut().unwrap().remove(field);
        }
    }
}
// Sans compteurs actuels, la tendance reste privée jusqu'à la reprise.
fn prior_system_history(old: &Value) -> &Value {
    old["system"]
        .get("history")
        .unwrap_or(&old["_systemHistory"])
}

// Deux changements de configuration peuvent précéder une seule publication.
// Dès le retrait, restreindre aussi la copie lue par les collecteurs et la reprise.
pub fn restrict_system(ctx: &Context, out: &mut Output, old: &mut Value) -> Result<()> {
    let cpu = ctx.owns("system", "cpu");
    let ram = ctx.owns("system", "ram");
    let scoped = old.get("_cpuHistoryFrom").is_some();
    let contains = |fields: &[&str], column: usize| {
        fields
            .iter()
            .any(|&field| old["system"].get(field).is_some())
            || prior_system_history(old)
                .as_array()
                .is_some_and(|rows| rows.iter().any(|row| row[column].is_number()))
    };
    let revoke_cpu = !cpu
        && (old["_cpuHistoryFrom"].is_number()
            || contains(&["cpu", "temp", "_tempAt", "temperatures", "hours"], 1));
    let revoke_ram = !ram && contains(&["ram", "total", "used", "free"], 2);
    if !revoke_cpu
        && !revoke_ram
        && (scoped || (!old["system"].is_object() && !old["_systemHistory"].is_array()))
    {
        return Ok(());
    }
    if revoke_cpu && scoped {
        old["_cpuHistoryFrom"] = Value::Null;
    }
    let history =
        crate::public::system_history(ctx, prior_system_history(old), i64::MIN..=i64::MAX);
    old.as_object_mut()
        .ok_or("invalid")?
        .remove("_systemHistory");
    if scoped && retain_fields("system", ctx, old) {
        old["system"]["history"] = Value::Array(history);
    } else {
        old.as_object_mut().ok_or("invalid")?.remove("system");
        if scoped && !history.is_empty() {
            old["_systemHistory"] = Value::Array(history);
        }
        for key in ["observed", "stale", "versions"] {
            if let Some(group) = old.get_mut(key).and_then(Value::as_object_mut) {
                group.remove("system");
            }
        }
    }
    out.write("cadrans.json", old.to_string().as_bytes())?;
    Ok(())
}

fn finish_system(ctx: &Context, data: &mut Value, old: &Value, now: i64) {
    let observed = data["observed"]["system"].as_i64();
    let at = observed
        .or_else(|| data["stale"]["system"].as_i64())
        .unwrap_or(now);
    // Beszel peut renvoyer quatre heures de températures à chaque interruption.
    // La borne privée reste active après reprise et ne suit pas les pannes.
    // Un premier démarrage sans instantané accepte la fenêtre initiale.
    let previous = old.get("_cpuHistoryFrom");
    let from = previous.and_then(Value::as_i64).unwrap_or_else(|| {
        let resumed = observed.unwrap_or(now);
        match old["timestamp"].as_i64() {
            // Une mesure de la seconde du retrait ne prouve pas sa postériorité.
            Some(t) if t == resumed => resumed.saturating_add(1),
            Some(_) => resumed,
            None => 0,
        }
    });
    if ctx.owns("system", "cpu") {
        data["_cpuHistoryFrom"] = json!(from);
    } else if ctx.owns("system", "ram") || previous.is_some() {
        data["_cpuHistoryFrom"] = Value::Null;
    }
    let visible = retain_fields("system", ctx, data);
    // L'âge d'une sonde de température seule ne date pas la courbe des compteurs.
    let sampled =
        visible && (data["system"]["cpu"].is_number() || data["system"]["ram"].is_number());
    let end = if sampled { at } else { now };
    let mut history = if previous.is_some() {
        crate::public::system_history(
            ctx,
            prior_system_history(old),
            end.saturating_sub(14_400)..=end,
        )
    } else {
        Vec::new()
    };
    // Une coupure, même inférieure à 30 s, sépare les deux tracés. Garder
    // son premier instant sans prolonger ni multiplier les points vides.
    if !sampled
        && history.last().is_some_and(|last| {
            last[0].as_i64().is_some_and(|s| s < now)
                && (last[1].is_number() || last[2].is_number())
        })
    {
        history.push(json!([now, null, null]));
    }
    if !visible {
        if data.get("system").is_some() {
            hide(data, &["system"]);
        }
        if !history.is_empty() {
            history.drain(..history.len().saturating_sub(480));
            data["_systemHistory"] = Value::Array(history);
        }
        return;
    }
    let system = &mut data["system"];
    if let Some(points) = system.get_mut("temperatures").and_then(Value::as_array_mut) {
        points.retain(|row| row[0].as_i64().is_some_and(|t| (from..=at).contains(&t)));
    }
    let measured = system["temp"]
        .as_f64()
        .and_then(|temp| crate::comparisons::temperature_stamp(system, temp))
        // La mesure peut avoir vieilli pendant la lecture de la courbe.
        .filter(|t| observed.is_none() || (now.saturating_sub(180)..=now).contains(t));
    if measured.is_none()
        || system
            .get("_tempAt")
            .is_some_and(|at| at.as_i64() != measured)
    {
        let fields = system.as_object_mut().unwrap();
        fields.remove("temp");
        fields.remove("_tempAt");
    }
    if let Some(t) = observed.filter(|_| sampled) {
        // Un changement de disponibilité est une frontière de série à part
        // entière. Compacter seulement deux états consécutifs de même nature.
        if history.last().is_some_and(|last| {
            last[0].as_i64().is_some_and(|s| {
                s == t
                    || (s / 30 == t / 30
                        && last[1].is_number() == system["cpu"].is_number()
                        && last[2].is_number() == system["ram"].is_number())
            })
        }) {
            history.pop();
        }
        history.push(json!([t, system["cpu"], system["ram"]]));
    }
    history.drain(..history.len().saturating_sub(480));
    system["history"] = Value::Array(history);
}

#[test]
fn monitoring_summary_resumes_only_the_allowed_samples_after_an_outage() {
    fn context(ids: &[&str]) -> Context {
        let mut ctx = Context::network();
        ctx.appdata = Some(Default::default());
        ctx.inputs = Some(std::sync::Arc::new(
            [("PORTAL_SMART_COUNT", Ok("0".to_owned()))].into(),
        ));
        ctx.active = Some(std::sync::Arc::new(
            ids.iter().map(|s| s.to_string()).collect(),
        ));
        ctx
    }
    let ctx = context(&["cpu", "ram"]);
    let publish = |now: i64, t: i64, fields: Value, old: &Value| {
        let mut data = json!({"timestamp":now,"observed":{"system":t},"stale":{},"versions":{}});
        if !fields.is_null() {
            data["system"] = fields;
        } else {
            data["observed"] = json!({});
        }
        finish_system(&ctx, &mut data, old, now);
        data
    };
    let first = publish(120, 120, json!({"cpu":0,"ram":61}), &json!({}));
    let read = |old: &Value, now| {
        let after = publish(now, now, json!({"cpu":14,"ram":64}), old);
        crate::public::project(&ctx, &after)["system"]["history"].clone()
    };
    // Une coupure plus courte que le pas d'affichage doit séparer les deux tracés.
    let before = publish(145, 145, json!({"cpu":40,"ram":60}), &json!({}));
    let cut = publish(150, 150, Value::Null, &before);
    let still_down = publish(159, 159, Value::Null, &cut);
    let expected = json!([[145, 40, 60], [150, null, null], [170, 14, 64]]);
    assert_eq!(read(&still_down, 170), expected);
    let partial = publish(165, 165, json!({"ram":61}), &before);
    assert_eq!(
        read(&partial, 170),
        json!([[145, 40, 60], [165, null, 61], [170, 14, 64]])
    );
    let back = publish(170, 170, json!({"cpu":30,"ram":62}), &partial);
    assert_eq!(
        read(&back, 175),
        json!([[145, 40, 60], [165, null, 61], [175, 14, 64]])
    );
    assert_eq!(
        read(&back, 170),
        json!([[145, 40, 60], [165, null, 61], [170, 14, 64]])
    );
    let lost = publish(150, 150, json!({}), &first);
    assert!(lost.get("system").is_none() && lost["observed"].get("system").is_none());
    let absent = publish(160, 160, Value::Null, &lost);
    let public = crate::public::project(&ctx, &absent);
    assert!(public.get("system").is_none() && public.get("_systemHistory").is_none());
    assert_eq!(
        read(&absent, 180),
        json!([[120, 0, 61], [150, null, null], [180, 14, 64]])
    );
    assert_eq!(read(&absent, 14600), json!([[14600, 14, 64]]));
    let thermal = publish(
        150,
        105,
        json!({"temp":49,"_tempAt":105,"temperatures":[[105,49]]}),
        &first,
    );
    assert_eq!(
        read(&thermal, 180),
        json!([[120, 0, 61], [150, null, null], [180, 14, 64]])
    );
    for (ids, expected) in [
        (
            vec!["cpu"],
            json!([[120, 0, null], [150, null, null], [180, 14, 64]]),
        ),
        (
            vec!["ram"],
            json!([[120, null, 61], [150, null, null], [180, 14, 64]]),
        ),
        (vec![], json!([[180, 14, 64]])),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut out = Output::open(dir.path(), true).unwrap();
        let mut previous = absent.clone();
        restrict_system(&context(&ids), &mut out, &mut previous).unwrap();
        assert_eq!(read(&previous, 180), expected);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("cadrans.json")).unwrap())
                .unwrap();
        assert_eq!(read(&saved, 180), expected);
    }
}

#[test]
fn monitoring_temperature_alone_survives_publication_for_its_owner() {
    let mut ctx = Context::network();
    ctx.appdata = Some(Default::default());
    ctx.inputs = Some(std::sync::Arc::new(
        [("PORTAL_SMART_COUNT", Ok("0".to_owned()))].into(),
    ));
    let mut publish = |id: &str, now, t| {
        ctx.active = Some(std::sync::Arc::new([id.to_owned()].into()));
        let mut frame = json!({"timestamp":now,"observed":{"system":100},"stale":{},"versions":{},
            "system":{"temp":39,"_tempAt":t,"temperatures":[[100,39]]}});
        finish_system(&ctx, &mut frame, &json!({}), now);
        crate::public::project(&ctx, &frame)
    };
    let cpu = publish("cpu", 189, 100);
    assert_eq!(cpu["system"]["temp"], 39);
    assert!(cpu["system"]["cpu"].is_null() && cpu["system"]["ram"].is_null());
    assert!(publish("cpu", 190, 100)["system"]["temp"].is_null());
    assert!(publish("cpu", 101, 99)["system"]["temp"].is_null());
    assert!(publish("ram", 101, 100)["system"].is_null());
}

#[test]
fn fresh_publication_rechecks_temperature_age_without_another_collection() {
    let ctx = Context::mock(1179, |_, _| panic!("aucune nouvelle collecte"));
    // À la lecture, la température a 179 s. Le même résultat alimente plusieurs publications.
    let good = json!({"cpu":27,"temp":41,"_tempAt":1000,"temperatures":[[1000,41.0]]});
    let publish = |now, section: &str, old: &Value| {
        let mut frame = json!({"timestamp":now,(section):{"system":1179},"system":good});
        finish_system(&ctx, &mut frame, old, now);
        frame
    };
    let first = publish(1180, "observed", &json!({}));
    let later = publish(1181, "observed", &first);
    let stale = publish(1181, "stale", &first);
    for (frame, expected) in [(&first, Some(41)), (&later, None), (&stale, Some(41))] {
        let public = crate::public::project(&ctx, frame);
        for system in [&frame["system"], &public["system"]] {
            assert_eq!(system["temp"].as_i64(), expected);
            assert_eq!(system["temperatures"], good["temperatures"]);
            assert_eq!(system["history"], json!([[1179, 27, null]]));
            assert_eq!(system["cpu"], 27);
        }
    }
    assert!(later["system"].get("_tempAt").is_none());
}

pub fn finish(
    assets: &mut Assets,
    ctx: &Context,
    out: &mut Output,
    data: &mut Value,
    old: &Value,
    active: impl Fn(&str) -> bool,
) -> Result<()> {
    let now = crate::int(&data["timestamp"])?;
    if active("bookorbit")
        && let Some(scope) = book_scope(ctx)
    {
        data["_bookScope"] = json!(scope);
    }
    for key in ["releases", "requests", "additions", "bookorbit"] {
        if active(key) {
            data["catalogScopes"][key] = if matches!(key, "releases" | "requests") {
                calendar_scope(ctx)
            } else {
                json!([
                    ctx.enabled("radarr"),
                    ctx.enabled("sonarr"),
                    ctx.enabled("deemix"),
                    ctx.enabled("bookorbit")
                ])
            };
        }
    }
    if !ctx.owns("services", "airvpn") {
        hide(data, &["vpn"])
    }
    if !ctx.owns("services", "dockhand") {
        hide(data, &["maintenance"])
    }
    if !ctx.owns("volumes", "raid") {
        hide(data, &["disks", "raid", "raidAt", "operation"])
    }
    if !ctx.owns("volumes", "storage") {
        hide(data, &["storage"])
    }
    finish_system(ctx, data, old, now);
    if let Some(t) = data["observed"]["downloads"].as_i64() {
        data["speeds"] = points(
            &old["speeds"],
            t,
            1800,
            60,
            30,
            &data["downloads"]["speed"],
            &data["uploads"]["speed"],
        );
    } else if !data["downloads"].is_null() {
        data["speeds"] = old["speeds"].clone()
    }
    // Retirer la fiche obsolète à la première publication, y compris après reprise.
    out.remove("details-downloads.json")?;
    if data["stale"]["freebox"].is_number()
        && let Some(router) = data.get_mut("freebox")
    {
        *router = crate::public::freebox(router, false);
    }
    for key in ["requests", "releases", "plex"] {
        if data[key].is_null() {
            out.remove(&format!("details-{key}.json"))?
        }
    }
    // Le navigateur réserve versions aux fiches et à la galerie.
    if let Some(revision) = data["versions"]
        .as_object_mut()
        .and_then(|m| m.remove("weather"))
    {
        data["weatherRevision"] = revision;
    }
    if data["observed"]["weather"].is_null() && data["stale"]["weather"].is_null() {
        out.remove("meteo.json")?
    }
    if active("weather") && data["maintenance"].is_object() {
        data["maintenance"]["weather_failed"] = json!(
            data["failures"]["weather"].is_object()
                && data["observed"]["weather"].is_null()
                && data["stale"]["weather"].is_null()
        );
    }
    assets.gallery_status(data, old, now);
    // Les incidents dépendent des relevés individuels, avant la fusion des galeries.
    super::incidents::update(
        data,
        old,
        now,
        |kind| match kind {
            "raid" | "smart" => ctx.owns("volumes", "raid") && active("volumes"),
            "vpn" => ctx.owns("services", "airvpn") && active("services"),
            "services" => ctx.owns("services", "dockhand") && active("services"),
            "weather" => {
                ctx.owns("services", "dockhand") && active("services") && active("weather")
            }
            _ => false,
        },
        &active,
    );
    let has_gallery = data["additions"].is_object() || data["bookorbit"].is_object();
    if has_gallery {
        for key in ["additions", "bookorbit"] {
            if !active(key) {
                data[key] = json!({"day":date(now)?.to_string(),"counts":{},"groups":{}});
            }
        }
    }
    for &(id, finish) in super::FINISHERS {
        if ctx.enabled(id)
            && let Some(plugin) = super::PLUGINS.iter().find(|p| p.id == id)
            && plugin.sources.iter().any(|&(key, _)| !data[key].is_null())
        {
            finish(data, now);
        }
    }
    if has_gallery {
        let sources = ["additions", "bookorbit"];
        // Conserver les dates natives avant de produire le relevé commun.
        for key in sources {
            data["gallerySamples"][key] = json!(
                data["observed"][key]
                    .as_i64()
                    .or_else(|| data["stale"][key].as_i64())
            );
        }
        let stamp = sources
            .iter()
            .filter_map(|&key| {
                data["observed"][key]
                    .as_i64()
                    .or_else(|| data["stale"][key].as_i64())
            })
            .min();
        let stale = sources.iter().any(|&key| !data["stale"][key].is_null());
        if stale {
            data["additions"]["partial"] = json!(true);
            data["additions"]["today"] = Value::Null;
        }
        if let Some(other) = data[if stale { "observed" } else { "stale" }].as_object_mut() {
            other.remove("additions");
        }
        data[if stale { "stale" } else { "observed" }]["additions"] = json!(stamp);
        let gallery = data["additions"]
            .as_object_mut()
            .and_then(|m| m.remove("_gallery"))
            .ok_or("invalid")?;
        data["versions"]["additions"] = json!(assets.version(out, &gallery)?);
    } else {
        *assets = Assets::default();
        out.remove("nouveautes.json")?
    }
    Ok(())
}

#[test]
fn cached_gallery_repairs_alteration() {
    let dir = tempfile::tempdir().unwrap();
    let mut out = Output::open(dir.path(), true).unwrap();
    let mut assets = Assets::default();
    let keys = json!({"Films":[]});
    assets.split("additions", &mut json!({"additions":{"groups":keys}}));
    let version = assets.version(&mut out, &keys).unwrap();
    let file = dir.path().join("nouveautes.json");
    std::fs::write(&file, b"{\"Films\":{}}").unwrap();
    assert_eq!(assets.version(&mut out, &keys).unwrap(), version);
    assert_eq!(std::fs::read(&file).unwrap(), keys.to_string().as_bytes());
}

#[test]
fn plex_privacy_from_real_connector_to_both_indexes_and_sheets() {
    use std::sync::{Arc, Mutex};

    let modules = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let dir = modules.path().join("plex");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("module.json"), r#"{"sources":["plex"]}"#).unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let calls = requests.clone();
    let ctx = Context::mock(100, move |service, path| {
        assert_eq!(service, "plex");
        calls.lock().unwrap().push(path.to_owned());
        // Une piste incomplète permettrait de charger des détails et une jaquette.
        if path == "/library/metadata/17" {
            return Ok(br#"<MediaContainer><Track ratingKey="17" parentThumb="/library/metadata/99/thumb"/></MediaContainer>"#.to_vec());
        }
        if path.starts_with("/photo/:/transcode?") {
            return Ok(vec![255, 216, 255, 1]);
        }
        assert_eq!(path, "/status/sessions");
        Ok(br#"<MediaContainer size="7">
            <Video type="movie" title="private-film" year="2026" viewOffset="12000" duration="60000">
              <Session id="private-id"/><User title="private-user"/><Player state="playing" address="private-ip"/>
            </Video>
            <Track type="track" title="private-track" grandparentTitle="private-artist" ratingKey="17" parentRatingKey="99"><Player state="paused"/></Track>
            <Video type="episode" title="private-episode" grandparentTitle="private-series"><Player state="buffering"/></Video>
            <Video><Player state="stopped"/></Video>
            <Video/>
            <Video><Player state="playing"/><Player state="paused"/></Video>
            <Photo><Player state="playing"/><Player state="playing"/></Photo>
        </MediaContainer>"#.to_vec())
    });
    let mut engine = crate::engine::Engine::open(ctx.clone(), output.path()).unwrap();
    let raw = engine.once(modules.path()).unwrap();
    let public = crate::public::project(&ctx, raw);
    let unknown = json!({"playing":false,"paused":false,"buffering":false});
    let expected = json!([
        {"playing":true,"paused":false,"buffering":false},
        {"playing":false,"paused":true,"buffering":false},
        {"playing":false,"paused":false,"buffering":true},
        unknown, unknown, unknown, unknown
    ]);
    let bytes = std::fs::read(output.path().join("details-plex.json")).unwrap();
    let sheet: Value = serde_json::from_slice(&bytes).unwrap();
    let anonymous = json!(vec![json!({"title":"Session Plex"}); 7]);
    for frame in [raw, &public] {
        assert_eq!(frame["plex"], expected);
        assert_eq!(frame["observed"]["plex"], 100);
        assert!(frame.get("playback").is_none());
        assert!(!frame.to_string().contains("private-"));
        assert_eq!(frame["versions"]["plex"], raw["versions"]["plex"]);
    }
    assert!(raw["versions"]["plex"].is_string());
    assert_eq!(sheet, anonymous);
    assert_eq!(
        crate::sheets::project(&ctx, "plex", &sheet).unwrap(),
        anonymous
    );
    assert_eq!(requests.lock().unwrap().as_slice(), ["/status/sessions"]);
}

#[test]
fn plex_privacy_legacy_restart_rewrites_both_files_after_integrity_check() {
    for corrupt in [false, true] {
        let modules = tempfile::tempdir().unwrap();
        let output = tempfile::tempdir().unwrap();
        let dir = modules.path().join("plex");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("module.json"), r#"{"sources":["plex"]}"#).unwrap();
        let mut out = Output::open(output.path(), true).unwrap();
        let file = "details-plex.json";
        let old = json!([
            {"title":"private-film","buffering":false,"duration":600,"streamRef":"0123456789abcdef"},
            {"title":"private-track","buffering":true,"artist":"private-artist"},
            {"title":"private-other","buffering":false,"cover":"private-image"}
        ]);
        let rev = out.write(file, old.to_string().as_bytes()).unwrap();
        let before = json!({"timestamp":95,"observed":{"plex":95,"playback":95},
        "versions":{"plex":rev},"playback":600,"plex":[
            {"paused":false,"position":1},{"paused":false,"position":15},{"paused":true,"position":30}
        ]});
        out.write("cadrans.json", before.to_string().as_bytes())
            .unwrap();
        drop(out);
        if corrupt {
            std::fs::write(output.path().join(file), b"[{},{},{}]").unwrap();
        }
        let ctx = Context::mock(100, |_, _| panic!("aucune collecte au redémarrage"));
        let mut engine = crate::engine::Engine::open(ctx.clone(), output.path()).unwrap();
        engine.scan(modules.path()).unwrap();
        let raw = engine.publish().unwrap();
        let public = crate::public::project(&ctx, raw);
        if corrupt {
            assert!(raw.get("plex").is_none() && public.get("plex").is_none());
            assert!(!output.path().join(file).exists());
            continue;
        }
        for frame in [raw, &public] {
            assert_eq!(
                frame["plex"],
                json!([
                    {"playing":false,"paused":false,"buffering":false},
                    {"playing":false,"paused":false,"buffering":true},
                    {"playing":false,"paused":true,"buffering":false}
                ])
            );
            assert_eq!(frame["stale"]["plex"], 95);
            assert!(frame.get("playback").is_none());
            assert!(frame["stale"].get("playback").is_none());
            assert!(!frame.to_string().contains("private-"));
        }
        let sanitized = json!(vec![json!({"title":"Session Plex"}); 3]);
        let bytes = std::fs::read(output.path().join(file)).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), sanitized);
        let version = raw["versions"]["plex"].clone();
        assert_ne!(version, rev);
        assert_eq!(engine.publish().unwrap()["versions"]["plex"], version);
    }
}

#[test]
fn pending_weather_is_not_a_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let mut out = Output::open(tmp.path(), true).unwrap();
    let ctx = Context::mock(10, |_, _| Err("unavailable"));
    for failed in [false, true] {
        let mut d = json!({"timestamp":10,"observed":{"services":10},"maintenance":{"problems":0},"stale":{},"versions":{},"failures":{}});
        if failed {
            d["failures"]["weather"] = json!({"at":10,"reason":"timeout"});
        }
        finish(
            &mut Assets::default(),
            &ctx,
            &mut out,
            &mut d,
            &json!({}),
            |k| matches!(k, "weather" | "services"),
        )
        .unwrap();
        assert_eq!(
            d["incidents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["kind"] == "weather"),
            failed
        );
    }
}
#[test]
fn restoring_a_book_needs_a_matching_explicit_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let mut out = Output::open(tmp.path(), true).unwrap();
    let context = |id| {
        let mut ctx =
            Context::mock(200, |_, _| Err("unavailable")).with_books(crate::settings::BookOrbit {
                livres: Some(id),
                ..Default::default()
            });
        ctx.output = tmp.path().into();
        ctx
    };
    let ctx = context(13);
    let mut assets = Assets::default();
    let mut data = json!({"timestamp":200,"observed":{"bookorbit":190},"stale":{},"versions":{},
       "bookorbit":{"day":"1970-01-01","groups":{"Livres":[{"title":"Livre"}]},"counts":{"Livres":1}}});
    assets.split("bookorbit", &mut data);
    finish(&mut assets, &ctx, &mut out, &mut data, &json!({}), |k| {
        k == "bookorbit"
    })
    .unwrap();
    assert!(
        Assets::default()
            .restore(&ctx, "bookorbit", &data)
            .is_some()
    );
    assert!(
        Assets::default()
            .restore(&context(14), "bookorbit", &data)
            .is_none()
    );
    data.as_object_mut().unwrap().remove("_bookScope");
    assert!(
        Assets::default()
            .restore(&ctx, "bookorbit", &data)
            .is_none()
    );
}

#[test]
fn plex_access_revocation_removes_only_the_denied_group_even_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut out = Output::open(dir.path(), true).unwrap();
    let mut assets = Assets::default();
    let mut old = json!({});
    for (now, error) in [
        (100, None),
        (120, Some("timeout")),
        (140, Some("auth")),
        (160, None),
    ] {
        let mut ctx = Context::mock(now, move |_, path| {
            if path == "/library/sections" {
                Ok(br#"<MediaContainer size="2"><Directory key="1" type="movie"/><Directory key="2" type="show"/></MediaContainer>"#.to_vec())
            } else if path.contains("/1/all?") {
                if let Some(reason) = error {
                    return Err(reason);
                }
                Ok(br#"<MediaContainer><Video type="movie" title="Film retire" ratingKey="1" addedAt="99" thumb="/library/metadata/1/thumb"/></MediaContainer>"#.to_vec())
            } else if path.contains("/2/all?") {
                Ok(br#"<MediaContainer><Video type="episode" ratingKey="2" grandparentRatingKey="3" grandparentTitle="Saison" addedAt="99"/></MediaContainer>"#.to_vec())
            } else {
                assert!(path.starts_with("/photo/:/transcode?"));
                Ok(include_bytes!("../demo-art/101.jpg").to_vec())
            }
        }).with_books(crate::settings::BookOrbit {livres:Some(8), ..Default::default()});
        ctx.active = Some(std::sync::Arc::new(
            ["additions", "radarr", "sonarr", "bookorbit"]
                .map(str::to_owned)
                .into(),
        ));
        ctx.output = dir.path().into();
        let mut data = json!({"timestamp":now,"observed":{"additions":now,"bookorbit":now},"stale":{},"versions":{}});
        data["additions"] = super::additions::read(&ctx, "additions").unwrap()["additions"].take();
        data["bookorbit"] = json!({"day":"1970-01-01","groups":{"Livres":[{"title":"Roman"}]},"counts":{"Livres":1}});
        for key in ["additions", "bookorbit"] {
            assets.split(key, &mut data);
        }
        finish(&mut assets, &ctx, &mut out, &mut data, &old, |k| {
            matches!(k, "additions" | "bookorbit")
        })
        .unwrap();
        out.write("cadrans.json", data.to_string().as_bytes())
            .unwrap();
        let check = |frame: &Value| {
            let public = crate::public::project(&ctx, frame);
            let private = ctx.previous("nouveautes.json").unwrap();
            let sheet = crate::sheets::project(&ctx, "additions", &private).unwrap();
            assert_eq!(sheet["Séries"][0]["title"], "Saison");
            assert_eq!(sheet["Livres"][0]["title"], "Roman");
            for name in ["Séries", "Livres"] {
                assert_eq!(public["additions"]["counts"][name], 1);
            }
            if error == Some("auth") {
                assert!(public["additions"]["counts"].get("Films").is_none());
                assert!(public["galleryStatus"]["Films"]["at"].is_null());
                assert!(private["Films"].is_null() && sheet["Films"].is_null());
            } else {
                assert_eq!(public["additions"]["counts"]["Films"], 1);
                assert_eq!(sheet["Films"][0]["title"], "Film retire");
                assert!(sheet["Films"][0]["cover"].is_string());
            }
            public["catalogScopes"]["additions"].clone()
        };
        let token = check(&data);
        if now > 100 {
            assert_eq!(
                crate::public::project(&ctx, &old)["catalogScopes"]["additions"] == token,
                now == 120
            );
        }
        if error == Some("auth") {
            assets = Assets::default();
            let mut offline = json!({"timestamp":150,"observed":{},"stale":{},"versions":{}});
            for key in ["additions", "bookorbit"] {
                let (at, fields) = assets.restore(&ctx, key, &data).unwrap();
                offline["stale"][key] = json!(at);
                offline[key] = fields[key].clone();
            }
            finish(&mut assets, &ctx, &mut out, &mut offline, &data, |k| {
                matches!(k, "additions" | "bookorbit")
            })
            .unwrap();
            assert_eq!(check(&offline), token);
            data = offline;
        }
        old = data;
    }
}

#[test]
fn plex_access_replacement_is_confirmed_and_rekeys_an_identical_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let mut out = Output::open(dir.path(), true).unwrap();
    let context = |key| {
        let mut ctx = Context::mock(180_000, move |_, path| {
            if path == "/library/sections" {
                Ok(format!(r#"<MediaContainer size="1"><Directory key="{key}" type="movie"/></MediaContainer>"#).into_bytes())
            } else {
                Ok(b"<MediaContainer/>".to_vec())
            }
        });
        ctx.active = Some(std::sync::Arc::new(
            ["additions", "radarr"].map(str::to_owned).into(),
        ));
        ctx.output = dir.path().into();
        ctx
    };
    let mut old = json!({});
    let mut publish = |ctx: &Context| {
        let mut assets = Assets::default();
        let mut data = json!({"timestamp":ctx.now(),"observed":{"additions":ctx.now()},"stale":{},"versions":{}});
        data["additions"] = super::additions::read(ctx, "additions").unwrap()["additions"].take();
        assets.split("additions", &mut data);
        finish(&mut assets, ctx, &mut out, &mut data, &old, |k| {
            k == "additions"
        })
        .unwrap();
        out.write("cadrans.json", data.to_string().as_bytes())
            .unwrap();
        let public = crate::public::project(ctx, &data);
        old = data;
        public
    };
    let before = publish(&context("92735131"));
    let same = publish(&context("92735131"));
    assert_eq!(before["catalogScopes"], same["catalogScopes"]);
    let replacement = context("92735132");
    assert!(super::additions::read(&replacement, "additions").is_err());
    let after = publish(&replacement);
    assert_ne!(before["catalogScopes"], after["catalogScopes"]);
    assert_eq!(before["versions"], after["versions"]);
    assert_eq!(
        publish(&replacement)["catalogScopes"],
        after["catalogScopes"]
    );
    assert!(!after.to_string().contains("92735132"));
    assert!(!after.to_string().contains("sectionScope"));
}

#[test]
fn separate_gallery_freshness_on_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let mut out = Output::open(tmp.path(), true).unwrap();
    let mut ctx = Context::mock(3675, |_, _| Err("unavailable"));
    ctx.output = tmp.path().into();
    let mut d = json!({"timestamp":3675,"observed":{"additions":3670},"stale":{"bookorbit":100},"versions":{},
 "additions":{"day":"1970-01-01","groups":{"Films":[],"Séries":[{}],"Albums":null},"limitedGroups":["Séries"],"partial":true,"counts":{"Films":0,"Séries":0}},
 "bookorbit":{"day":"1970-01-01","groups":{"Livres":[]},"counts":{"Livres":0}}});
    let mut assets = Assets::default();
    for key in ["additions", "bookorbit"] {
        assets.split(key, &mut d);
    }
    finish(&mut assets, &ctx, &mut out, &mut d, &json!({}), |k| {
        matches!(k, "additions" | "bookorbit")
    })
    .unwrap();
    assert!(d["observed"]["additions"].is_null());
    assert_eq!(d["stale"]["additions"], 100);
    let mut restart = Context::mock(3710, |_, _| Err("unavailable"));
    restart.output = tmp.path().into();
    assert_eq!(
        Assets::default()
            .restore(&restart, "additions", &d)
            .map(|p| p.0),
        Some(3670)
    );
    let (_, v) = Assets::default()
        .restore(&restart, "additions", &d)
        .unwrap();
    assert_eq!(v["additions"]["limitedGroups"], json!(["Séries"]));
    assert_eq!(v["additions"]["partial"], true);
    assert!(v["additions"]["groups"].get("Albums").is_some());
    assert!(
        Assets::default()
            .restore(&restart, "bookorbit", &d)
            .is_none()
    );
}
#[test]
fn books_do_not_resolve_a_pending_plex_gallery_incident() {
    let tmp = tempfile::tempdir().unwrap();
    let mut out = Output::open(tmp.path(), true).unwrap();
    let ctx = Context::mock(30, |_, _| Err("unavailable"));
    let old = json!({"incidents":[{"kind":"api_additions","start":10,"end":null}]});
    let mut d = json!({"timestamp":30,"bookorbit":{"day":"1970-01-01","groups":{},"counts":{}},
      "observed":{"bookorbit":30},"stale":{},"versions":{}});
    finish(&mut Assets::default(), &ctx, &mut out, &mut d, &old, |k| {
        matches!(k, "bookorbit" | "additions")
    })
    .unwrap();
    assert_eq!(d["observed"]["additions"], 30);
    assert_eq!(d["incidents"][0]["kind"], "api_additions");
    assert!(d["incidents"][0]["end"].is_null());
}

#[test]
fn gallery_failure_keeps_only_valid_siblings_and_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let mut out = Output::open(dir.path(), true).unwrap();
    let mut assets = Assets::default();
    let mut ctx = Context::mock(120, |_, _| Err("unavailable"));
    ctx.output = dir.path().into();
    let mut old = json!({});
    for (now, ok) in [
        (100, true),
        (120, false),
        (125, false),
        (3701, false),
        (3710, true),
    ] {
        let series = if ok {
            json!([{"title":"Test"}])
        } else {
            Value::Null
        };
        let mut d = json!({"timestamp":now,"observed":{"additions":now},"stale":{},"versions":{},"failures":{},
            "additions":{"day":"1970-01-01","groups":{"Films":[],"Séries":series},"counts":{"Films":0},"partial":!ok}});
        if ok {
            d["additions"]["counts"]["Séries"] = json!(1)
        }
        assets.split("additions", &mut d);
        finish(&mut assets, &ctx, &mut out, &mut d, &old, |k| {
            k == "additions"
        })
        .unwrap();
        assert_eq!(assets.groups["Films"], json!([]));
        assert_eq!(assets.groups["Séries"].is_array(), now != 3701);
        assert_eq!(d["failures"]["additions"].is_object(), !ok);
        assert_eq!(d["galleryStatus"]["Films"]["at"], now);
        assert_eq!(
            d["galleryStatus"]["Séries"]["at"],
            if ok { now } else { 100 }
        );
        assert_eq!(d["galleryStatus"]["Séries"]["stale"], !ok);
        if now == 120 {
            assets = Assets::default();
            assets.restore(&ctx, "additions", &d).unwrap();
        }
        old = d;
    }
}

#[test]
fn upgrade_preserves_gallery_across_paris_midnight() {
    let dir = tempfile::tempdir().unwrap();
    let mut out = Output::open(dir.path(), true).unwrap();
    let mut ctx = Context::mock(82805, |_, _| Err("unavailable"));
    ctx.output = dir.path().into();
    let rev = out.write("nouveautes.json", br#"{"Films":[{}]}"#).unwrap();
    let old = json!({"versions":{"additions":rev},"gallerySamples":{"additions":82790},
        "additions":{"day":"1970-01-01","counts":{"Films":1}}});
    for partial in [true, false] {
        let mut assets = Assets::default();
        let (_, mut d) = assets.restore(&ctx, "additions", &old).unwrap();
        if partial {
            d = json!({"additions":{"day":"1970-01-02","groups":{"Films":null,"Albums":[]},"partial":true,"counts":{"Albums":0}}});
            assets.split("additions", &mut d);
            d["observed"] = json!({"additions":82805});
        } else {
            d["stale"] = json!({"additions":82790});
        }
        for field in ["stale", "observed", "versions", "failures"] {
            if d[field].is_null() {
                d[field] = json!({});
            }
        }
        d["timestamp"] = json!(82805);
        finish(&mut assets, &ctx, &mut out, &mut d, &old, |k| {
            k == "additions"
        })
        .unwrap();
        assert_eq!(d["galleryStatus"]["Films"]["at"], 82790);
        assert!(d["additions"]["counts"]["Films"].is_null());
        assert_eq!(assets.groups.get("Films"), Some(&json!([{}])));
        out.write("nouveautes.json", br#"{"Films":[{}]}"#).unwrap();
    }
}

#[test]
fn restored_shared_fields_cannot_reappear_on_reentry() {
    let old = json!({"observed":{"volumes":90,"services":90},"storage":{"free":1},"raid":"healthy","operation":1,"disks":[],"vpn":"healthy","maintenance":{"total":1}});
    for (key, owner, kept, omitted) in [
        ("volumes", "raid", "raid", "storage"),
        ("volumes", "storage", "storage", "disks"),
        ("services", "airvpn", "vpn", "maintenance"),
        ("services", "dockhand", "maintenance", "vpn"),
    ] {
        let mut ctx = Context::mock(100, |_, _| Err("offline"));
        ctx.active = Some(std::sync::Arc::new([owner.to_owned()].into()));
        let (_, mut fields) = Assets::default().restore(&ctx, key, &old).unwrap();
        assert_eq!(fields[kept], old[kept]);
        assert!(fields.get(omitted).is_none());
        ctx.active = None;
        assert!(retain_fields(key, &ctx, &mut fields));
        assert!(fields.get(omitted).is_none());
    }
}

#[test]
fn legacy_book_scope_cannot_prove_the_source_of_an_old_combined_sheet() {
    use sha2::{Digest, Sha256};
    let tmp = tempfile::tempdir().unwrap();
    let mut out = Output::open(tmp.path(), true).unwrap();
    let mut ctx =
        Context::mock(200, |_, _| Err("unavailable")).with_books(crate::settings::BookOrbit {
            livres: Some(13),
            ..Default::default()
        });
    ctx.output = tmp.path().into();
    let old_groups = ctx.books().unwrap().groups().collect::<Vec<_>>();
    let old_scope = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&old_groups).unwrap())
    );
    let gallery = json!({"Films":[{"title":"Cinéma"}],"Livres":[{"title":"Livre audio exclu","cover":"ancienne couverture"}]});
    let revision = out
        .write("nouveautes.json", &serde_json::to_vec(&gallery).unwrap())
        .unwrap();
    let old = json!({"timestamp":195,"versions":{"additions":revision},"_bookScope":old_scope,
        "gallerySamples":{"additions":190,"bookorbit":190},
        "additions":{"day":"1970-01-01","counts":{"Films":1,"Livres":27}}});
    let mut assets = Assets::default();
    assert!(assets.restore(&ctx, "additions", &old).is_some());
    assert!(assets.restore(&ctx, "bookorbit", &old).is_none());
    assert!(!assets.groups.contains_key("Livres"));
    assert_eq!(assets.groups["Films"][0]["title"], "Cinéma");
}
