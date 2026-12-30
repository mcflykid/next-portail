use super::*;
use Channel::*;
use serde_json::{Value, json};

fn settings(key: &str) -> Option<String> {
    Some(
        match key {
            "NEXT_NOTIFY_TELEGRAM"
            | "NEXT_NOTIFY_DISCORD"
            | "NEXT_NOTIFY_NTFY"
            | "NEXT_NOTIFY_WEBHOOK"
            | "NEXT_NOTIFY_SMTP" => "1",
            "NEXT_NOTIFY_TELEGRAM_TOKEN" => "7:synthetic",
            "NEXT_NOTIFY_TELEGRAM_CHAT_ID" => "-42",
            "NEXT_NOTIFY_DISCORD_URL" => "https://discord.com/api/webhooks/7/synthetic",
            "NEXT_NOTIFY_NTFY_URL" => "https://notify.example.invalid/synthetic",
            "NEXT_NOTIFY_NTFY_TOKEN" => "synthetic-ntfy",
            "NEXT_NOTIFY_WEBHOOK_URL" => "https://hooks.example.invalid/post",
            "NEXT_NOTIFY_WEBHOOK_TOKEN" => "synthetic-hook",
            "NEXT_NOTIFY_SMTP_HOST" => "mail.example.invalid",
            "NEXT_NOTIFY_SMTP_FROM" => "from@example.invalid",
            "NEXT_NOTIFY_SMTP_TO" => "to@example.invalid",
            _ => return None,
        }
        .to_owned(),
    )
}

#[test]
fn each_protocol_receives_only_its_destination_and_a_safe_payload() {
    let text = "Next Portail\nTunnel VPN · incident critique confirmé.";
    for (channel, url, auth, payload) in [
        (
            Telegram,
            "https://api.telegram.org/bot7:synthetic/sendMessage",
            None,
            json!({"chat_id":-42,"text":text}),
        ),
        (
            Discord,
            "https://discord.com/api/webhooks/7/synthetic",
            None,
            json!({"content":text,"allowed_mentions":{"parse":[]}}),
        ),
        (
            Ntfy,
            "https://notify.example.invalid/synthetic",
            Some("Bearer synthetic-ntfy"),
            Value::Null,
        ),
        (
            Webhook,
            "https://hooks.example.invalid/post",
            Some("Bearer synthetic-hook"),
            json!({"message":text}),
        ),
    ] {
        let destination = Destination::read(channel, settings).expect("configuration simulée");
        let Packet::Https(request, body) = destination.packet(text).unwrap() else {
            panic!("HTTP attendu")
        };
        assert_eq!(request.url(), url);
        assert_eq!(request.method(), "POST");
        assert_eq!(request.header("Authorization"), auth);
        if channel == Ntfy {
            assert_eq!(
                request.header("Content-Type"),
                Some("text/plain; charset=utf-8")
            );
            assert_eq!(body, text.as_bytes());
        } else {
            assert_eq!(request.header("Content-Type"), Some("application/json"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), payload);
        }
    }
}

#[test]
fn smtp_has_one_envelope_recipient_and_never_uses_the_login_in_the_message() {
    let destination = Destination::read(Smtp, |key| match key {
        "NEXT_NOTIFY_SMTP_USER" => Some("synthetic-login".into()),
        "NEXT_NOTIFY_SMTP_PASSWORD" => Some("synthetic-password".into()),
        _ => settings(key),
    })
    .unwrap();
    let Packet::Smtp(_, mail) = destination.packet("Avis du portail").unwrap() else {
        panic!("courrier attendu")
    };
    let wire = String::from_utf8(mail.formatted()).unwrap();
    assert_eq!(mail.envelope().to().len(), 1);
    assert_eq!(mail.envelope().to()[0].to_string(), "to@example.invalid");
    assert!(wire.contains("Avis du portail"));
    assert!(!wire.contains("synthetic-"));
}

#[test]
fn incomplete_ambiguous_or_insecure_private_configuration_is_inert() {
    assert!(Destination::read(Webhook, settings).is_some());
    for (channel, key, value) in [
        (Telegram, "TELEGRAM", "true"),
        (Discord, "DISCORD", "0"),
        (Ntfy, "NTFY", ""),
        (Smtp, "SMTP", " 1"),
        (Webhook, "WEBHOOK", "yes"),
        (Telegram, "TELEGRAM_TOKEN", "7:bad/path"),
        (Telegram, "TELEGRAM_CHAT_ID", "0"),
        (Telegram, "TELEGRAM_CHAT_ID", "-42\r\nX-Header: extra"),
        (
            Discord,
            "DISCORD_URL",
            "https://discord.com.example.invalid/api/webhooks/7/test",
        ),
        (Discord, "DISCORD_URL", "https://discord.com/elsewhere"),
        (Ntfy, "NTFY_URL", "https://notify.example.invalid/"),
        (
            Ntfy,
            "NTFY_URL",
            "https://notify.example.invalid/demo?email=other",
        ),
        (Ntfy, "NTFY_TOKEN", "other\r\nX-Header: extra"),
        (Webhook, "WEBHOOK_URL", "http://hooks.example.invalid/post"),
        (
            Webhook,
            "WEBHOOK_URL",
            "https://user:pass@hooks.example.invalid/post",
        ),
        (
            Webhook,
            "WEBHOOK_URL",
            "https://hooks.example.invalid/post#fragment",
        ),
        (
            Webhook,
            "WEBHOOK_URL",
            "https://hooks.example.invalid/\npost",
        ),
        (Webhook, "WEBHOOK_TOKEN", "other\nX-Header: extra"),
        (Smtp, "SMTP_HOST", "smtp://mail.example.invalid"),
        (Smtp, "SMTP_PORT", "0"),
        (Smtp, "SMTP_PORT", "invalid"),
        (Smtp, "SMTP_USER", "login"),
        (Smtp, "SMTP_PASSWORD", "secret"),
        (Smtp, "SMTP_TO", "to@example.invalid,other@example.invalid"),
        (
            Smtp,
            "SMTP_FROM",
            "a@example.invalid\r\nBcc: other@example.invalid",
        ),
    ] {
        let result = Destination::read(channel, |name| {
            if name == format!("NEXT_NOTIFY_{key}") {
                Some(value.to_owned())
            } else {
                settings(name)
            }
        });
        assert!(result.is_none(), "{key}");
    }
}
