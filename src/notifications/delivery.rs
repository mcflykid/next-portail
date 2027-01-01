//! Aucune destination ni permission dans le YAML ou le relevé. Les erreurs
//! des bibliothèques peuvent contenir des URL privées, ne pas les journaliser.
use super::Channel;
use lettre::{
    Address, Message, SmtpTransport, Transport, message::Mailbox,
    transport::smtp::authentication::Credentials,
};
use serde_json::json;
use std::time::Duration;
use url::Url;

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_secs(8);

pub(super) enum Destination {
    Telegram(Url, i64),
    Discord(Url),
    Ntfy(Url, Option<String>),
    Webhook(Url, Option<String>),
    Smtp {
        host: String,
        port: u16,
        from: Address,
        to: Address,
        login: Option<Credentials>,
    },
}

enum Packet {
    Https(ureq::Request, Vec<u8>),
    Smtp(Box<SmtpTransport>, Box<Message>),
}

fn https(raw: &str) -> Option<Url> {
    let authority = raw
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    if authority.is_empty()
        || authority.contains('@')
        || raw.contains('\\')
        || !raw.bytes().all(|c| c.is_ascii_graphic())
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.port() != Some(0))
    .then_some(url)
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn slug(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn host_name(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl Destination {
    pub(super) fn read(channel: Channel, read: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let name = match channel {
            Channel::Telegram => "TELEGRAM",
            Channel::Discord => "DISCORD",
            Channel::Ntfy => "NTFY",
            Channel::Webhook => "WEBHOOK",
            Channel::Smtp => "SMTP",
        };
        let prefix = format!("NEXT_NOTIFY_{name}");
        if read(&prefix).as_deref() != Some("1") {
            return None;
        }
        let get = |suffix: &str| read(&format!("{prefix}_{suffix}")).filter(|v| !v.is_empty());
        match channel {
            Channel::Telegram => {
                let token = get("TOKEN")?;
                let (bot, secret) = token.split_once(':')?;
                let chat = get("CHAT_ID")?.parse::<i64>().ok()?;
                if chat == 0 || !digits(bot) || !slug(secret) || token.len() > 256 {
                    return None;
                }
                let url = https(&format!("https://api.telegram.org/bot{token}/sendMessage"))?;
                Some(Self::Telegram(url, chat))
            }
            Channel::Discord => {
                let url = https(&get("URL")?)?;
                let (id, token) = url.path().strip_prefix("/api/webhooks/")?.split_once('/')?;
                (url.host_str() == Some("discord.com")
                    && url.port().is_none()
                    && url.query().is_none()
                    && digits(id)
                    && slug(token))
                .then_some(Self::Discord(url))
            }
            Channel::Ntfy | Channel::Webhook => {
                let url = https(&get("URL")?)?;
                let token = get("TOKEN");
                if token
                    .as_ref()
                    .is_some_and(|s| !s.bytes().all(|c| c.is_ascii_graphic()))
                {
                    return None;
                }
                if channel == Channel::Ntfy {
                    // Pas de paramètres de relais, par exemple vers un courriel.
                    let topic = url.path_segments()?.next_back()?;
                    (url.query().is_none() && slug(topic)).then_some(Self::Ntfy(url, token))
                } else {
                    Some(Self::Webhook(url, token))
                }
            }
            Channel::Smtp => {
                let host = get("HOST")?;
                let port = get("PORT").unwrap_or_else(|| "465".into()).parse().ok()?;
                if !host_name(&host) || port == 0 {
                    return None;
                }
                let login = match (get("USER"), get("PASSWORD")) {
                    (Some(user), Some(pass)) => Some(Credentials::new(user, pass)),
                    (None, None) => None,
                    _ => return None,
                };
                let address = |name| {
                    let value = get(name)?;
                    if value.chars().any(char::is_control) {
                        return None;
                    }
                    value.parse::<Address>().ok()
                };
                Some(Self::Smtp {
                    host,
                    port,
                    from: address("FROM")?,
                    to: address("TO")?,
                    login,
                })
            }
        }
    }

    fn packet(self, text: &str) -> Option<Packet> {
        let json = "application/json";
        let (url, token, mime, body) = match self {
            Self::Telegram(url, chat) => (
                url,
                None,
                json,
                json!({"chat_id":chat,"text":text}).to_string(),
            ),
            Self::Discord(url) => (
                url,
                None,
                json,
                json!({"content":text,"allowed_mentions":{"parse":[]}}).to_string(),
            ),
            Self::Ntfy(url, token) => (url, token, "text/plain; charset=utf-8", text.to_owned()),
            Self::Webhook(url, token) => (url, token, json, json!({"message":text}).to_string()),
            Self::Smtp {
                host,
                port,
                from,
                to,
                login,
            } => {
                // relay impose TLS dès l’ouverture et vérifie le certificat du
                // serveur, y compris si l’opérateur choisit un autre port.
                let mut builder = SmtpTransport::relay(&host)
                    .ok()?
                    .port(port)
                    .timeout(Some(TIMEOUT));
                if let Some(credentials) = login {
                    builder = builder.credentials(credentials);
                }
                let mail = Message::builder()
                    .from(Mailbox::new(None, from))
                    .to(Mailbox::new(None, to))
                    .subject("Next Portail")
                    .body(text.to_owned())
                    .ok()?;
                return Some(Packet::Smtp(Box::new(builder.build()), Box::new(mail)));
            }
        };
        let mut request = ureq::AgentBuilder::new()
            .try_proxy_from_env(false)
            .https_only(true)
            .redirects(0)
            .timeout_connect(Duration::from_secs(3))
            .timeout(TIMEOUT)
            .build()
            .post(url.as_str())
            .set("Content-Type", mime);
        if let Some(token) = token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        Some(Packet::Https(request, body.into_bytes()))
    }

    pub(super) fn send(self, text: &str, permit: &super::Permit) -> bool {
        match self.packet(text) {
            Some(Packet::Https(request, body)) if permit.active() => {
                let _ = request.send_bytes(&body);
            }
            Some(Packet::Smtp(transport, mail)) if permit.active() => {
                let _ = transport.send(&mail);
            }
            _ => return false,
        }
        true
    }
}
