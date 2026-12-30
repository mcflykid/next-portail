use super::Env;
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, time::Duration};
use url::{Host, Url};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Id {
    DeepSeek,
    OpenRouter,
    OpenAI,
    Anthropic,
    Local,
}

#[derive(Clone)]
pub(super) struct Provider {
    pub id: Id,
    pub model: String,
    pub key: String,
    pub url: String,
    pub monthly: u64,
    pub maximum: u64,
}

pub(super) struct Config {
    pub order: Vec<Provider>,
    pub monthly: u64,
    pub daily: u64,
    pub interval: i64,
    pub timeout: Duration,
    pub balance: bool,
}

pub(super) fn private_ip(addr: IpAddr) -> bool {
    match addr.to_canonical() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
    }
}

fn local_url(raw: &str) -> Option<String> {
    if raw.len() > 512
        || raw.contains(['@', '\\', '%', '?', '#'])
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(url.path(), "/v1/chat/completions" | "/chat/completions")
        || url.port() == Some(0)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let local = match url.host()? {
        Host::Ipv4(ip) => private_ip(ip.into()),
        Host::Ipv6(ip) => private_ip(ip.into()),
        Host::Domain(host) => {
            !host.contains('.')
                || [".internal", ".lan", ".local"]
                    .iter()
                    .any(|suffix| host.ends_with(suffix))
        }
    };
    local.then(|| url.to_string())
}

impl Config {
    pub fn read(env: &Env) -> Option<Self> {
        let read = |key: &str| env(&format!("PORTAL_AI_{key}")).filter(|v| !v.is_empty());
        if read("ALERTS").as_deref() != Some("1") {
            return None;
        }
        let flag = |name| match read(name).as_deref() {
            None | Some("0") => Some(false),
            Some("1") => Some(true),
            _ => None,
        };
        let number = |name: &str, default, min, max| {
            let n = match read(name) {
                Some(value) if value.bytes().all(|b| b.is_ascii_digit()) => {
                    value.parse::<u64>().ok()?
                }
                None => default,
                _ => return None,
            };
            (min..=max).contains(&n).then_some(n)
        };
        let budget = |name: &str| number(name, 0, 1, 1_000_000_000_000);
        let free = flag("LOCAL_FREE")?;
        let list = read("ORDER")?;
        // Aucune facturation implicite en cas de panne du service local gratuit.
        if list.len() > 96 || (free && list != "local") {
            return None;
        }
        let mut order = Vec::new();
        for name in list.split(',').map(str::trim) {
            let (id, url) = match name {
                "openai" => (
                    Id::OpenAI,
                    "https://api.openai.com/v1/chat/completions".to_owned(),
                ),
                "openrouter" => (
                    Id::OpenRouter,
                    "https://openrouter.ai/api/v1/chat/completions".to_owned(),
                ),
                "deepseek" => (
                    Id::DeepSeek,
                    "https://api.deepseek.com/chat/completions".to_owned(),
                ),
                "anthropic" => (
                    Id::Anthropic,
                    "https://api.anthropic.com/v1/messages".to_owned(),
                ),
                "local" => (Id::Local, local_url(&read("LOCAL_URL")?)?),
                _ => return None,
            };
            if order.iter().any(|p: &Provider| p.id == id) {
                return None;
            }
            let prefix = name.to_ascii_uppercase();
            let key = read(&format!("{prefix}_KEY")).unwrap_or_default();
            let model = read(&format!("{prefix}_MODEL"))?;
            if id == Id::Local && !key.is_empty() && url.starts_with("http://") {
                let parsed = Url::parse(&url).ok()?;
                let loopback = match parsed.host()? {
                    Host::Ipv4(ip) => ip.is_loopback(),
                    Host::Ipv6(ip) => ip.is_loopback(),
                    _ => false,
                };
                if !loopback {
                    return None;
                }
            }
            if (id != Id::Local && key.is_empty())
                || key.len() > 4096
                || !key.bytes().all(|b| b.is_ascii_graphic())
                || model.len() > 128
                || !model
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-:+".contains(&b))
                || (id == Id::OpenRouter
                    && (model.starts_with("openrouter/") || model.ends_with(":online")))
                || (id != Id::Local && model.to_ascii_lowercase().contains("search"))
            {
                return None;
            }
            order.push(Provider {
                id,
                model,
                key,
                url,
                monthly: if free {
                    0
                } else {
                    budget(&format!("{prefix}_MONTHLY_MICRO_USD"))?
                },
                maximum: if free {
                    0
                } else {
                    budget(&format!("{prefix}_MAX_MICRO_USD"))?
                },
            });
        }
        Some(Self {
            order,
            monthly: if free {
                0
            } else {
                budget("MONTHLY_MICRO_USD")?
            },
            daily: number("DAILY_REQUESTS", 10, 1, 10_000)?,
            interval: number("MIN_INTERVAL_SECONDS", 900, 60, 86_400)? as i64,
            timeout: Duration::from_secs(number("TIMEOUT_SECONDS", 12, 1, 30)?),
            balance: flag("DEEPSEEK_BALANCE")?,
        })
    }
}
