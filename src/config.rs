use crate::{Context, Result};
use serde_json::{Value, json};
use std::env;

pub fn timezone() -> jiff::tz::TimeZone {
    static ZONE: std::sync::OnceLock<jiff::tz::TimeZone> = std::sync::OnceLock::new();
    ZONE.get_or_init(|| {
        let name = env::var("TZ").unwrap_or_else(|_| "Europe/Paris".into());
        jiff::tz::TimeZone::get(&name).unwrap_or(jiff::tz::TimeZone::UTC)
    })
    .clone()
}

fn selected(id: &str) -> bool {
    env::var("PORTAL_MODULES")
        .unwrap_or_else(|_| "clock".into())
        .split(',')
        .any(|s| s.trim() == id)
}

fn http(value: &str, query: bool) -> bool {
    url::Url::parse(value).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && (query || url.query().is_none())
    })
}

pub(crate) fn docker_relay(value: &str) -> bool {
    let Some(authority) = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
    else {
        return false;
    };
    let host = authority.strip_suffix('/').unwrap_or(authority);
    host == "proxy-portail"
        || host.strip_prefix("proxy-portail:").is_some_and(|port| {
            port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|v| v != 0)
        })
}

fn service_url(key: &str, value: &str) -> bool {
    if key == "NEXT_DOCKER_URL" {
        docker_relay(value)
    } else {
        http(value, key == "METEO_URL")
    }
}

pub fn ready(ctx: &Context, key: &str) -> bool {
    ctx.simulated()
        || ctx.env(key).is_ok_and(|v| {
            if key.ends_with("_URL") {
                service_url(key, &v)
            } else if key.ends_with("_PORT_API") {
                v.parse::<u16>().is_ok_and(|p| p > 0)
            } else if key.ends_with("_HOST_API") {
                url::Host::parse(&v).is_ok()
            } else {
                true
            }
        })
}

#[test]
fn docker_relay_only() {
    for url in [
        "http://proxy-portail",
        "http://proxy-portail:2375/",
        "https://proxy-portail:443",
    ] {
        assert!(service_url("NEXT_DOCKER_URL", url));
    }
    for url in [
        "http://127.0.0.1:2375",
        "http://docker:2375",
        "http://proxy-portail.example.org",
        "http://proxy-portail:0",
        "http://proxy-portail:65536",
        "http://user@proxy-portail",
        "http://proxy-portail@other",
        "http://proxy-portail/v1",
        "http://proxy-portail/path/..",
        "http://proxy-portail?all=1",
        "http://proxy-portail#fragment",
        "unix:///var/run/docker.sock",
    ] {
        assert!(!service_url("NEXT_DOCKER_URL", url), "{url}");
    }
    assert!(service_url("NEXT_PLEX_URL", "http://plex:32400"));
    assert!(service_url(
        "METEO_URL",
        "https://example.org/?forecast_days=2"
    ));
}

pub fn configure(ctx: &Context, id: &str, spec: &mut Value) -> Result<()> {
    if let Some(settings) = &ctx.settings {
        let item = settings.modules.iter().find(|module| module.id == id);
        let shared = spec["usedBy"].as_array().is_some_and(|ids| {
            ids.iter()
                .any(|name| settings.modules.iter().any(|module| name == &module.id))
        });
        if item.is_none() && !shared {
            return Err("disabled");
        }
        if let Some(module) = item {
            if spec["url"].is_string() {
                spec["url"] = json!(module.lien.as_deref().ok_or("link")?);
            }
            spec["category"] = json!(module.categorie);
            for (name, rank) in [
                ("order", module.ordre),
                ("portrait", module.portrait),
                ("short", module.compact),
            ] {
                if let Some(rank) = rank {
                    spec["placement"][name] = json!(rank);
                }
            }
            for (name, rank) in [
                ("order", module.ordre),
                ("portrait", module.portrait.or(module.ordre)),
                ("short", module.compact.or(module.ordre)),
            ] {
                if let Some(rank) = rank {
                    spec[name] = json!(rank)
                }
            }
            if let Some(size) = module.taille {
                spec["size"] = json!(size)
            }
            if let Some(color) = &module.couleur {
                spec["color"] = json!(color);
                if let Some(dial) = spec.get_mut("dial") {
                    let accent = dial.get_mut(2).ok_or("manifest")?;
                    *accent = json!(color);
                }
            }
            if id == "clock" {
                // Le nom source du fond reste dans la configuration privée.
                let a = &settings.apparence;
                let appearance = json!({
                    "titre":a.titre, "theme":a.theme, "fond":a.fond, "accent":a.accent,
                    "flou_px":a.flou_px, "espacement_px":a.espacement_px,
                    "animations":a.animations, "animation_fond":a.animation_fond,
                    "matiere_fond":a.matiere_fond, "couleur_lueur":a.couleur_lueur, "theme_decor":ctx.decor
                });
                spec["interface"] = json!({"apparence":appearance,
                    "categories":settings.categories,"raccourcis":settings.raccourcis});
                if ctx.simulated() {
                    spec["interface"]["apercu_matieres"] = json!(true);
                    spec["interface"]["apercu_lectures"] = json!(true);
                }
            }
        }
        if let Some(period) = settings.collectes.get(id) {
            spec["refreshSeconds"] = json!(period);
        }
        if id == "additions"
            && settings
                .bookorbit
                .as_ref()
                .is_none_or(|b| b.groups().next().is_none())
            && let Some(sources) = spec["sources"].as_array_mut()
        {
            sources.retain(|v| v != "bookorbit");
        }
        // En mode géré, conserver les sources candidates dans le catalogue.
        // Les accès par fichier peuvent changer entre deux lectures du YAML.
        return Ok(());
    }
    // Sans configuration gérée, il n’existe pas de rapport partagé. La
    // démonstration historique conserve ses 30 cadrans et son module commun.
    if id == "alerts" {
        return Err("disabled");
    }
    if ctx.simulated() {
        return Ok(());
    }
    if !selected(id)
        && !spec["usedBy"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|v| v.as_str().is_some_and(selected)))
    {
        return Err("disabled");
    }
    // Le mode réseau autonome n’assemble ni AppData ni la Sonde. Une liste
    // de prérequis vide dans ces manifestes ne fournit donc aucune source.
    if matches!(id, "cpu" | "ram" | "storage" | "raid") {
        return Err("unconfigured");
    }
    let suffix = id.to_ascii_uppercase().replace('-', "_");
    if spec["url"].is_string() {
        let key = format!("NEXT_LINK_{suffix}");
        if let Ok(url) = ctx.env(&key)
            && http(&url, false)
        {
            spec["url"] = json!(url);
        } else {
            return Err("link");
        }
    }
    if let Ok(value) = ctx.env(&format!("NEXT_REFRESH_{suffix}")) {
        let seconds = value
            .parse::<u64>()
            .ok()
            .filter(|v| (1..=1800).contains(v))
            .ok_or("refresh")?;
        spec["refreshSeconds"] = json!(seconds);
    }
    select_sources(ctx, spec)
}

fn select_sources(ctx: &Context, spec: &mut Value) -> Result<()> {
    if let Some(req) = spec.get("requires").cloned()
        && let Some(sources) = spec["sources"].as_array_mut()
    {
        sources.retain(|source| {
            req[source.as_str().unwrap_or_default()]
                .as_array()
                .is_some_and(|keys| {
                    keys.iter()
                        .all(|v| v.as_str().is_some_and(|key| ready(ctx, key)))
                })
        });
        if ctx.settings.is_none()
            && sources.is_empty()
            && !spec["url"].is_string()
            && !spec["usedBy"].is_array()
        {
            return Err("unconfigured");
        }
    }
    Ok(())
}

#[test]
fn rejects_private_values_in_links() {
    assert!(http("https://example.org/app/", false));
    for url in [
        "file:///etc/hosts",
        "https://user:test@example.org/",
        "https://example.org/?test=1",
        "https://example.org/#fragment",
    ] {
        assert!(!http(url, false));
    }
}

#[test]
fn material_previews_are_available_only_in_managed_demos() {
    let settings = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
    for mut ctx in [Context::network(), Context::offline()] {
        ctx.settings = Some(settings.clone().into());
        let mut clock = json!({});
        configure(&ctx, "clock", &mut clock).unwrap();
        assert_eq!(
            clock["interface"].get("apercu_matieres"),
            ctx.simulated().then_some(&Value::Bool(true))
        );
        assert_eq!(
            clock["interface"].get("apercu_lectures"),
            ctx.simulated().then_some(&Value::Bool(true))
        );
    }
}
