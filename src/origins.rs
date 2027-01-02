//! Les lectures d’une génération utilisent les mêmes accès, y compris si un
//! fichier est remplacé pendant un appel. SQLite conserve un identifiant privé
//! par installation. Ni la graine ni ces identifiants ne sont des champs publics.
use crate::{
    Context, Result,
    catalog::Plan,
    modules::{PLUGINS, SOURCE_INPUTS},
    state::Metric,
};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Inputs = BTreeMap<&'static str, Result<String>>;
pub(crate) type Map = BTreeMap<&'static str, [u8; 32]>;
pub(crate) type Changes = BTreeSet<&'static str>;

const POSTERS: [(&str, [&str; 2]); 2] = [
    ("radarr", ["NEXT_RADARR_URL", "RADARR_API"]),
    ("sonarr", ["NEXT_SONARR_URL", "SONARR_API"]),
];

fn required(source: &str) -> Option<&'static [&'static str]> {
    SOURCE_INPUTS.iter().find(|r| r.0 == source).map(|r| r.1)
}

fn optional(source: &str) -> &'static [&'static str] {
    match source {
        "volumes" => &["BESZEL_SYSTEM_ID", "BESZEL_VOLUME"],
        "system" => &["BESZEL_SYSTEM_ID"],
        "services" => &["GLUETUN_CONTAINER"],
        "weather" => &["WEATHER_DAYS"],
        _ => &[],
    }
}

// L'accès à la Sonde ne change ni l'origine de Dockhand ni celle du tunnel.
pub(crate) fn container_probe(inputs: Option<&Inputs>) -> Option<&Result<String>> {
    let i = inputs?;
    if i.get("PORTAL_PROBE_DOCKER")?.as_deref() != Ok("1") {
        return None;
    }
    i.get("PORTAL_PROBE_KEY")
}

pub(crate) fn capture(ctx: &Context) -> Inputs {
    capture_with(ctx, |key| ctx.read_input(key))
}

fn capture_with(
    ctx: &Context,
    mut read: impl FnMut(&'static str) -> Result<crate::context::Input>,
) -> Inputs {
    let Some(settings) = &ctx.settings else {
        return Inputs::new();
    };
    let selected = |id: &str| settings.modules.iter().any(|m| m.id == id);
    let mut inputs = BTreeMap::new();
    if ctx.monitoring() {
        let n = read("PORTAL_SMART_COUNT");
        if !matches!(n, Err("unavailable")) {
            inputs.insert("PORTAL_SMART_COUNT", n);
            inputs.insert("PORTAL_PROBE_KEY", read("PORTAL_PROBE_KEY"));
            if selected("dockhand") {
                inputs.insert("PORTAL_PROBE_DOCKER", read("PORTAL_PROBE_DOCKER"));
            }
        }
    }
    let mut store = |key| {
        inputs.entry(key).or_insert_with(|| read(key));
    };
    for plugin in PLUGINS {
        for &(source, _) in plugin.sources {
            let needed = match source {
                "additions" => ["radarr", "sonarr", "deemix"].into_iter().any(selected),
                "bookorbit" => {
                    selected("bookorbit")
                        && ctx.books().is_some_and(|b| b.groups().next().is_some())
                }
                _ => selected(plugin.id),
            };
            if !ctx.simulated() && matches!(source, "system" | "volumes") {
                // Ne jamais capturer les accès historiques, même sans Sonde configurée.
                continue;
            }
            if needed {
                for &name in required(source)
                    .unwrap_or_default()
                    .iter()
                    .chain(optional(source))
                {
                    store(name);
                }
            }
        }
    }
    if selected("releases") || selected("seerr") {
        for (id, keys) in POSTERS {
            if selected(id) {
                for key in keys {
                    store(key);
                }
            }
        }
    }
    inputs
        .into_iter()
        .map(|(key, value)| {
            // Les intervalles entre les deux lectures de chaque fichier ont
            // tous un instant commun. La clé et l’adresse doivent y coexister.
            // Une rotation pendant l’inventaire bloque seulement ses lecteurs.
            if matches!(value, Ok((_, Some(_)))) && read(key) != value {
                (key, Err("invalid"))
            } else {
                (key, value.map(|v| v.0))
            }
        })
        .collect()
}

pub(crate) fn allowed(ctx: &Context, source: &str, owner: &str, spec: &Value) -> bool {
    let Some(keys) = required(source) else {
        return false;
    };
    let native = ctx.monitoring()
        && matches!(
            (source, owner),
            ("system", "cpu" | "ram") | ("volumes", "storage" | "raid")
        );
    if !native && !keys.iter().all(|key| crate::config::ready(ctx, key)) {
        return false;
    }
    // Une exigence supplémentaire du manifeste reste restrictive. Les noms
    // inconnus ne permettent pas de lire d’autres variables du processus.
    if let Some(req) = spec.get("requires")
        && !req[source].as_array().is_some_and(|list| {
            list.iter()
                .all(|v| v.as_str().is_some_and(|name| keys.contains(&name)))
        })
    {
        return false;
    }
    // Sans sélecteur explicite, conserver le choix par défaut. Un fichier
    // configuré mais absent n’autorise pas un repli vers une autre cible.
    native
        || optional(source).iter().all(|&name| {
            (name == "BESZEL_VOLUME" && owner != "storage")
                || (name == "GLUETUN_CONTAINER" && owner != "airvpn")
                || name == "WEATHER_DAYS"
                || matches!(ctx.env(name), Ok(_) | Err("unavailable"))
        })
}

fn token(ctx: &Context, seed: &[u8; 32], key: &str) -> Result<[u8; 32]> {
    let mut mac = Hmac::<Sha256>::new_from_slice(seed).map_err(|_| "origin")?;
    let mut part = |value: &[u8]| {
        mac.update(&(value.len() as u64).to_be_bytes());
        mac.update(value);
    };
    part(b"next-portail/source/v1");
    part(key.as_bytes());
    // Un sélecteur privé du cadran ne change pas l'identité de son voisin
    // lorsque les deux lectures utilisent le même compte.
    let source = key.split_once('.').map_or(key, |(s, _)| s);
    let host_storage = key == "volumes.storage"
        && ctx.monitoring()
        && ctx.settings.as_ref().is_some_and(|s| !s.volumes.is_empty());
    if host_storage {
        part(b"volumes/sonde/v1");
        for role in ctx
            .settings
            .as_ref()
            .into_iter()
            .flat_map(|s| s.volumes.keys())
        {
            part(role.as_bytes());
        }
    }
    let via_probe = !ctx.simulated() && matches!(source, "system" | "volumes");
    if via_probe {
        // Révoquer les mesures provenant autrefois du conteneur web ou de Beszel.
        part(b"monitoring/probe/v2");
        if !ctx.sonde_configured() {
            return Ok(mac.finalize().into_bytes().into());
        }
    }
    let mut names = required(source).ok_or("origin")?.to_vec();
    if via_probe {
        part(b"sonde/v1");
        names = vec!["PORTAL_SMART_COUNT", "PORTAL_PROBE_KEY"];
    } else {
        names.extend_from_slice(match key {
            "volumes" | "volumes.raid" => &["BESZEL_SYSTEM_ID"],
            "services" => &[],
            _ => optional(source),
        });
    }
    if matches!(key, "releases" | "requests") {
        for (id, keys) in POSTERS {
            if ctx.poster_available(id) {
                names.extend(keys);
            }
        }
    }
    for name in names {
        part(name.as_bytes());
        match ctx.inputs.as_deref().and_then(|v| v.get(name)) {
            Some(Ok(value)) => {
                part(b"present");
                part(value.as_bytes());
            }
            _ => part(b"absent"),
        }
    }
    if key == "bookorbit" {
        for (name, id) in ctx.books().ok_or("origin")?.libraries() {
            part(name.as_bytes());
            part(&id.to_be_bytes());
        }
    }
    Ok(mac.finalize().into_bytes().into())
}

pub(crate) fn scope(ctx: &Context, plan: &Plan, seed: &[u8; 32]) -> Result<(Map, Map)> {
    let mut sources = Map::new();
    for &source in plan.keys() {
        sources.insert(source, token(ctx, seed, source)?);
    }
    for (source, owner, label) in crate::runtime::SHARED {
        if let Some(origin) = sources.get(source).copied()
            && ctx.owns(source, owner)
        {
            let scoped = match label {
                "volumes.raid" | "volumes.storage" | "services.airvpn" => token(ctx, seed, label)?,
                _ => origin,
            };
            sources.insert(label, scoped);
        }
    }
    let mut metrics = Map::new();
    for (metric, source) in [
        (Metric::Cpu, "system.cpu"),
        (Metric::Ram, "system.ram"),
        (Metric::Temperature, "system.cpu"),
        (Metric::LocalFree, "volumes.storage"),
        (Metric::PortalFree, "volumes.storage"),
        (Metric::HostFree, "volumes.storage"),
        (Metric::Down, "freebox"),
        (Metric::Up, "freebox"),
        (Metric::Energy, "myelectricaldata"),
        (Metric::NasFree, "dsm"),
    ] {
        if let Some(&origin) = sources.get(source) {
            metrics.insert(metric.name(), origin);
        }
    }
    Ok((sources, metrics))
}

// À la reprise, exiger une preuve de l’accès actif avant de restaurer un seul
// champ. Une v3 n’en possède pas. La migration 0.1.0, limitée aux débuts des
// incidents à confirmer, n’a ni horodatage de collecte ni fiche à réutiliser.
pub(crate) fn differences(old: Option<&Map>, frame: &Value, new: &Map) -> Changes {
    if let Some(map) = old {
        return map
            .keys()
            .chain(new.keys())
            .copied()
            .filter(|key| map.get(key) != new.get(key))
            .collect();
    }
    if frame.get("timestamp").is_none() {
        return Changes::new();
    }
    let proof = &frame["_origins"];
    let mut changes = Changes::new();
    for key in SOURCE_INPUTS
        .iter()
        .map(|r| r.0)
        .chain(crate::runtime::SHARED.iter().map(|r| r.2))
    {
        match (proof.get(key), new.get(key)) {
            (Some(value), Some(expected)) if value == &json!(expected) => (),
            (None, None) if proof.is_object() => (),
            _ => {
                changes.insert(key);
            }
        }
    }
    changes
}

fn forget(node: &mut Value, fields: &[&str]) {
    if let Some(map) = node.as_object_mut() {
        for &key in fields {
            map.remove(key);
        }
    }
}

fn episodes(key: &str) -> &'static [&'static str] {
    match key {
        "services.airvpn" => &["airvpn", "collect_airvpn", "vpn_coverage"],
        "services.dockhand" => &["dockhand", "collect_dockhand", "docker_coverage"],
        "airvpn" | "location" => &["collect_airvpn", "vpn_coverage"],
        "docker_updates" => &["collect_dockhand", "docker_coverage"],
        "volumes.raid" => &["raid", "smart", "collect_raid"],
        "volumes.storage" => &[
            "storage",
            "portal_free",
            "local_free",
            "host_free",
            "collect_storage",
        ],
        "system.cpu" => &["cpu", "temperature", "collect_cpu"],
        "system.ram" => &["ram", "collect_ram"],
        "weather" => &["weather", "collect_weather"],
        "bookorbit" => &["bookorbit", "collect_bookorbit"],
        "additions" => &[
            "galleries",
            "radarr",
            "sonarr",
            "deemix",
            "collect_galleries",
        ],
        "downloads" => &["c411", "collect_c411"],
        "freebox" => &["freebox-delta", "collect_freebox-delta"],
        "dsm" => &["dsm", "nas_free", "collect_dsm"],
        "myelectricaldata" => &["myelectricaldata", "collect_myelectricaldata"],
        "tautulli" => &["tautulli", "collect_tautulli"],
        "requests" => &["seerr", "collect_seerr"],
        "releases" => &["releases", "collect_releases"],
        "plex" => &["plex", "collect_plex"],
        _ => &[],
    }
}

pub(crate) fn revoke(frame: &mut Value, changes: &Changes) {
    for &key in changes {
        let codes = episodes(key);
        for path in [
            "/_report/memory",
            "/_report/legacy",
            "/_report/postponed",
            "/_notifications/browser",
        ] {
            if let Some(map) = frame.pointer_mut(path) {
                forget(map, codes);
            }
        }
        if let Some(channels) = frame
            .pointer_mut("/_notifications/channels")
            .and_then(Value::as_object_mut)
        {
            for map in channels.values_mut() {
                forget(map, codes);
            }
        }
        let fields: &[&str] = match key {
            "services" => &["services", "vpn", "maintenance"],
            "services.airvpn" => &["vpn"],
            "services.dockhand" => &["maintenance"],
            "volumes" => &["volumes", "storage", "raid", "raidAt", "disks", "operation"],
            "volumes.raid" => &["raid", "raidAt", "disks", "operation"],
            "volumes.storage" => &["storage"],
            "system.ram" | "system.cpu" => continue,
            "downloads" => &["downloads", "uploads", "waiting", "speeds"],
            "system" => &["system", "_cpuHistoryFrom", "_systemHistory"],
            "plex" => &["plex", "playback"],
            "weather" => &["weather", "weatherRevision"],
            "additions" | "bookorbit" => &[],
            _ => &[key],
        };
        forget(frame, fields);
        for group in ["observed", "stale", "versions", "failures", "catalogScopes"] {
            if let Some(node) = frame.get_mut(group) {
                forget(node, fields);
            }
        }
        // La fiche des nouveautés peut encore servir à l’autre bibliothèque.
        if key == "bookorbit" {
            crate::runtime::reset_books(frame);
            forget(frame, &["_bookScope"]);
        } else if key == "additions" {
            if let Some(status) = frame.get_mut("galleryStatus") {
                forget(status, &["Films", "Séries", "Albums"]);
            }
            if let Some(samples) = frame.get_mut("gallerySamples") {
                forget(samples, &[key]);
            }
        }
    }
    if let Some(items) = frame.get_mut("incidents").and_then(Value::as_array_mut) {
        items.retain(|entry| {
            let kind = entry["kind"].as_str().unwrap_or_default();
            let source = match kind {
                "vpn" => "services.airvpn",
                "services" => "services.dockhand",
                "raid" | "smart" => "volumes.raid",
                "weather" => "weather",
                _ => kind.strip_prefix("api_").unwrap_or(kind),
            };
            !changes.contains(source)
        });
    }
}

pub(crate) fn invalidate(ctx: &Context, changes: &Changes, before: Option<&Inputs>) {
    // Révoquer les générations concernées avant d’effacer les caches communs.
    // Les lecteurs encore actifs ne peuvent pas repeupler un accès retiré.
    let changed = |keys: &[&str]| {
        before.is_none_or(|old| {
            keys.iter()
                .any(|key| old.get(key) != ctx.inputs.as_deref().and_then(|now| now.get(key)))
        })
    };
    if changes.contains("requests") || changes.contains("releases") {
        for (id, keys) in POSTERS {
            if changed(&keys) {
                ctx.cache.invalidate(&format!("media_poster:{id}:"));
            }
        }
    }
    if changes.contains("volumes.raid") || changed(&["PORTAL_SMART_COUNT", "PORTAL_PROBE_KEY"]) {
        ctx.cache.invalidate("monitoring.sonde");
        ctx.cache.invalidate("monitoring.nic");
        ctx.cache.invalidate("monitoring.ticks");
    }
    for &source in changes {
        let prefixes: &[&str] = match source {
            "system" | "volumes" if changed(required(source).unwrap_or_default()) => {
                &["system_sample", "beszel_token"]
            }
            "system" | "volumes" if changed(&["BESZEL_SYSTEM_ID"]) => &["system_sample"],
            "plex" | "additions" if changed(required(source).unwrap_or_default()) => {
                &["media_plex:", "plex_sections:"]
            }
            "requests" if changed(required(source).unwrap_or_default()) => &["seerr_"],
            "bookorbit" => &["bookorbit_"],
            "dsm" => &["dsm_"],
            _ => &[],
        };
        for prefix in prefixes {
            ctx.cache.invalidate(prefix);
        }
    }
}

pub(crate) fn retained(ctx: &Context, changes: &Changes) -> Context {
    let mut scoped = ctx.clone();
    if let Some(owners) = &mut scoped.owners {
        for (source, id, label) in crate::runtime::SHARED {
            if changes.contains(label) {
                std::sync::Arc::make_mut(owners).remove(&(source, id));
            }
        }
    }
    scoped
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn configured() -> Context {
        let yaml = crate::settings::EXAMPLE.replace("raccourcis: []",
            "  - {id: plex, categorie: accueil, lien: 'https://example.invalid/lectures/'}\nraccourcis: []");
        let mut ctx = Context::network();
        ctx.settings = Some(Arc::new(crate::appdata::validate(yaml.as_bytes()).unwrap()));
        ctx
    }

    #[test]
    fn containers_credentials_do_not_reset_the_service_inventory_or_vpn() {
        let mut ctx = configured();
        let data = tempfile::tempdir().unwrap();
        ctx.appdata = Some(data.path().into());
        Arc::make_mut(ctx.settings.as_mut().unwrap()).modules = ["dockhand", "airvpn"]
            .map(crate::settings::Module::new)
            .into();
        let plan = [(
            "services",
            crate::catalog::Task {
                read: |_, _| panic!("aucune collecte"),
                interval: 5,
                owners: Default::default(),
            },
        )]
        .into();
        let mut initial = None;
        for (flag, key) in [("0", "ac04"), ("1", "ac04"), ("1", "62da"), ("0", "62da")] {
            let private = capture_with(&ctx, |name| match name {
                "PORTAL_SMART_COUNT" => Ok(("0".to_owned(), None)),
                "PORTAL_PROBE_DOCKER" => Ok((flag.to_owned(), None)),
                "PORTAL_PROBE_KEY" => Ok((key.repeat(16), None)),
                "NEXT_DOCKER_URL" => Ok(("http://proxy-portail".to_owned(), None)),
                "GLUETUN_CONTAINER" => Ok(("vpn".to_owned(), None)),
                _ => Err("unavailable"),
            });
            ctx.inputs = Some(Arc::new(private));
            let (current, _) = scope(&ctx, &plan, &[1; 32]).unwrap();
            let original = initial.get_or_insert(current.clone());
            assert!(
                differences(Some(original), &Value::Null, &current).is_empty(),
                "révocation des services par les mesures seules"
            );
        }
    }

    #[test]
    fn sonde_late_key_is_recaptured_without_restarting() {
        let mut ctx = configured();
        let data = tempfile::tempdir().unwrap();
        ctx.appdata = Some(data.path().into());
        let capture = |ctx: &Context, ids: &[u64]| {
            let mut ids = ids.iter();
            capture_with(ctx, |name| match name {
                "PORTAL_SMART_COUNT" => Ok(("0".into(), None)),
                "PORTAL_PROBE_KEY" => {
                    let ino = *ids.next().ok_or("invalid")?;
                    Ok(("1bf4".repeat(16), Some((1, ino, 42, 0))))
                }
                _ => Err("unavailable"),
            })
        };
        ctx.inputs = Some(Arc::new(capture(&ctx, &[])));
        assert!(ctx.sonde_configured() && ctx.env("PORTAL_PROBE_KEY").is_err());
        let absent = token(&ctx, &[7; 32], "system").unwrap();
        ctx.inputs = Some(Arc::new(capture(&ctx, &[2, 2])));
        assert!(ctx.env("PORTAL_PROBE_KEY").is_ok());
        assert!(token(&ctx, &[7; 32], "system").unwrap() != absent);
        ctx.inputs = Some(Arc::new(capture(&ctx, &[2, 3])));
        assert!(ctx.env("PORTAL_PROBE_KEY").is_err());
        assert!(token(&ctx, &[7; 32], "system").unwrap() == absent);
    }

    #[test]
    fn sonde_scope_rotates_cpu_ram_and_configured_volumes() {
        let mut ctx = configured();
        let data = tempfile::tempdir().unwrap();
        ctx.appdata = Some(data.path().into());
        Arc::make_mut(ctx.settings.as_mut().unwrap()).modules = ["cpu", "ram", "raid", "storage"]
            .map(crate::settings::Module::new)
            .into();
        let inputs = |ctx: &Context, count: Option<&str>, key: &str| {
            capture_with(ctx, |name| match name {
                "PORTAL_SMART_COUNT" => count.map(|n| (n.to_owned(), None)).ok_or("unavailable"),
                "PORTAL_PROBE_KEY" => Ok((key.repeat(16), None)),
                _ => Err("unavailable"),
            })
        };
        let task = crate::catalog::Task {
            read: |_, _| panic!("aucune collecte"),
            interval: 5,
            owners: Default::default(),
        };
        let plan = [("system", task.clone()), ("volumes", task)].into();
        let legacy = inputs(&ctx, None, "b510");
        assert!(!legacy.contains_key("PORTAL_PROBE_KEY"));
        assert!(!legacy.keys().any(|k| k.contains("BESZEL")));
        let host = inputs(&ctx, Some("0"), "b510");
        assert!(
            host.contains_key("PORTAL_PROBE_KEY") && !host.keys().any(|k| k.contains("BESZEL"))
        );
        let old = inputs(&ctx, Some("2"), "b510");
        assert!(!old.keys().any(|k| k.contains("BESZEL")));
        ctx.inputs = Some(Arc::new(old.clone()));
        let (before, _) = scope(&ctx, &plan, &[7; 32]).unwrap();
        for name in [
            "monitoring.sonde",
            "monitoring.sonde.md",
            "monitoring.sonde.smart.1",
            "monitoring.nic",
            "monitoring.ticks",
            "other",
        ] {
            ctx.cache_put(name, json!(true), 90);
        }
        ctx.inputs = Some(Arc::new(inputs(&ctx, Some("2"), "32fe")));
        let (after, _) = scope(&ctx, &plan, &[7; 32]).unwrap();
        let changes = differences(Some(&before), &Value::Null, &after);
        assert_eq!(
            changes,
            [
                "system",
                "system.cpu",
                "system.ram",
                "volumes",
                "volumes.storage",
                "volumes.raid"
            ]
            .into()
        );
        invalidate(&ctx, &changes, Some(&old));
        assert!(ctx.cache_get("monitoring.sonde").is_none());
        assert!(ctx.cache_get("monitoring.sonde.md").is_none());
        assert!(ctx.cache_get("monitoring.sonde.smart.1").is_none());
        assert!(ctx.cache_get("monitoring.nic").is_none());
        assert!(ctx.cache_get("monitoring.ticks").is_none());
        assert_eq!(ctx.cache_get("other"), Some(json!(true)));
        let mut mounted = ctx.clone();
        let config = Arc::make_mut(mounted.settings.as_mut().unwrap());
        config.volumes.insert("root".into(), "Système".into());
        let attached = token(&mounted, &[7; 32], "volumes.storage").unwrap();
        assert_ne!(attached, token(&ctx, &[7; 32], "volumes.storage").unwrap());
        mounted.inputs = Some(Arc::new(old.clone()));
        assert_ne!(
            attached,
            token(&mounted, &[7; 32], "volumes.storage").unwrap()
        );
        // Un simple renommage ne change pas la provenance.
        let prior = token(&mounted, &[7; 32], "volumes.storage").unwrap();
        Arc::make_mut(mounted.settings.as_mut().unwrap())
            .volumes
            .insert("root".into(), "OS".into());
        assert_eq!(prior, token(&mounted, &[7; 32], "volumes.storage").unwrap());
        ctx.inputs = Some(Arc::new(host));
        assert!(ctx.sonde_configured() && !ctx.sonde_smart());
        ctx.inputs = Some(Arc::new(legacy));
        assert!(!ctx.sonde_configured() && !ctx.sonde_smart());
    }

    #[test]
    fn bookorbit_spelling_is_part_of_the_private_source() {
        let origin = |books| {
            let ctx = Context::offline().with_books(serde_json::from_value(books).unwrap());
            token(&ctx, &[8; 32], "bookorbit").unwrap()
        };
        assert_ne!(
            origin(serde_json::json!({"bd":4})),
            origin(serde_json::json!({"bandes_dessinees":4}))
        );
        assert_ne!(
            origin(serde_json::json!({"manga":4})),
            origin(serde_json::json!({"mangas":4}))
        );
    }

    #[test]
    fn concurrent_replacement_must_never_pair_the_next_key_with_an_earlier_host() {
        for same_address in [false, true] {
            let mut ctx = configured();
            let mut rotated = false;
            let access = capture_with(&ctx, |key| match key {
                "NEXT_PLEX_URL" => {
                    let host = if rotated && !same_address {
                        "second"
                    } else {
                        "first"
                    };
                    let ino = if rotated { 2 } else { 1 };
                    rotated = true;
                    Ok((
                        format!("https://{host}.example.invalid"),
                        Some((1, ino, 10, 0)),
                    ))
                }
                "PLEX_API" => {
                    assert!(rotated);
                    Ok(("fictif-b".into(), Some((1, 3, 10, 0))))
                }
                "METEO_URL" => Ok(("https://weather.example.invalid".into(), None)),
                _ => Err("unavailable"),
            });
            ctx.inputs = Some(Arc::new(access));
            assert!(
                !allowed(&ctx, "plex", "plex", &Value::Null),
                "paire non confirmée"
            );
            assert!(allowed(&ctx, "weather", "weather", &Value::Null));
        }
    }

    #[test]
    fn a_stable_pair_is_frozen_until_the_next_inventory() {
        let mut ctx = configured();
        let access = capture_with(&ctx, |key| match key {
            "NEXT_PLEX_URL" => Ok(("https://first.example.invalid".into(), Some((1, 1, 1, 1)))),
            "PLEX_API" => Ok(("fictif-a".into(), Some((1, 2, 1, 1)))),
            _ => Err("unavailable"),
        });
        ctx.inputs = Some(Arc::new(access));
        assert!(allowed(&ctx, "plex", "plex", &Value::Null));
        let worker = ctx.clone();
        let next = Arc::make_mut(ctx.inputs.as_mut().unwrap());
        next.insert("PLEX_API", Ok("fictif-b".into()));
        assert_eq!(worker.env("PLEX_API").unwrap(), "fictif-a");
        assert_eq!(ctx.env("PLEX_API").unwrap(), "fictif-b");
    }
}
