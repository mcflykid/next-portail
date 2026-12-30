use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("freebox", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("freebox-delta")
}

use crate::string;
use base64::{Engine, engine::general_purpose::STANDARD};
use hmac::{Hmac, Mac};
use rustls::pki_types::{CertificateDer, pem::PemObject};
use sha1::Sha1;

fn authorities(pem: &[u8]) -> Result<rustls::RootCertStore> {
    let mut roots = rustls::RootCertStore::empty();
    for cert in CertificateDer::pem_slice_iter(pem) {
        roots
            .add(cert.map_err(|_| "invalid")?)
            .map_err(|_| "invalid")?;
    }
    if roots.is_empty() {
        return Err("invalid");
    }
    Ok(roots)
}

#[test]
fn malformed_or_absent_authority_is_never_a_fallback_to_public_roots() {
    for pem in [
        "".as_bytes(),
        b"-----BEGIN CERTIFICATE-----\nAQID\n-----END CERTIFICATE-----",
        b"-----BEGIN CERTIFICATE-----\n??\n",
    ] {
        assert!(authorities(pem).is_err());
    }
}

fn agent(ctx: &Context) -> Result<ureq::Agent> {
    if ctx.simulated() {
        return Ok(ctx.agent.clone());
    }
    let pem = STANDARD
        .decode(ctx.env("FREEBOX_CA_API")?)
        .map_err(|_| "invalid")?;
    let roots = authorities(&pem)?;
    #[expect(deprecated, reason = "Même fournisseur TLS que le client ureq 2")]
    let config = rustls::ClientConfig::builder_with_provider(
        rustls::crypto::ring::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .map_err(|_| "invalid")?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Context::builder()
        .tls_config(std::sync::Arc::new(config))
        .build())
}

// Ne désérialiser ni les coordonnées ni les dates. Toute ligne incomplète
// rend le compteur indisponible, même après des lignes valides.
fn missed_calls(ctx: &Context, agent: &ureq::Agent, sid: &str) -> Option<usize> {
    // Serde accepte aussi un tableau positionnel pour une structure.
    // Exiger un objet nommé, pour la réponse comme pour chaque appel.
    fn object<'a, T: serde::Deserialize<'a>>(text: &'a str) -> Option<T> {
        if !text.trim_start().starts_with('{') {
            return None;
        }
        serde_json::from_str(text).ok()
    }

    #[derive(serde::Deserialize)]
    struct Entry<'a> {
        #[serde(rename = "type")]
        kind: &'a str,
        new: bool,
    }
    #[derive(serde::Deserialize)]
    struct Log<'a> {
        success: bool,
        #[serde(borrow)]
        result: Vec<&'a serde_json::value::RawValue>,
    }
    let bytes = ctx
        .request(
            agent,
            "freebox",
            "/api/v8/call/log/",
            &[("X-Fbx-App-Auth", sid)],
            None,
        )
        .ok()?;
    let log: Log = object(std::str::from_utf8(&bytes).ok()?)?;
    if !log.success {
        return None;
    }
    let mut count = 0;
    for row in log.result {
        let Entry { kind, new } = object(row.get())?;
        match kind {
            "missed" => count += usize::from(new),
            "accepted" | "outgoing" => (),
            _ => return None,
        }
    }
    Some(count)
}

pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    let agent = agent(ctx)?;
    let call = |path: &str, body: Option<Value>, sid: Option<&str>| -> Result<Value> {
        // Seule la fermeture de la session déjà ouverte survit au retrait.
        let mut cleanup;
        let ctx = if path == "login/logout" {
            cleanup = ctx.budget(2);
            cleanup.alive = None;
            &cleanup
        } else {
            ctx
        };
        let auth: Vec<_> = sid.map(|v| ("X-Fbx-App-Auth", v)).into_iter().collect();
        let payload = body.map(|v| v.to_string());
        let bytes = ctx.request(
            &agent,
            "freebox",
            &format!("/api/v8/{path}/"),
            &auth,
            payload.as_deref().map(|v| ("application/json", v)),
        )?;
        let mut reply: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid")?;
        if reply["success"] != true {
            return Err("http");
        }
        Ok(reply["result"].take())
    };
    let challenge = call("login", None, None)?;
    let mut mac = Hmac::<Sha1>::new_from_slice(ctx.env("FREEBOX_TOKEN_API")?.as_bytes())
        .map_err(|_| "invalid")?;
    mac.update(string(&challenge["challenge"])?.as_bytes());
    let password = format!("{:x}", mac.finalize().into_bytes());
    let session = call(
        "login/session",
        Some(json!({"app_id":ctx.env("FREEBOX_ID_API")?,"password":password})),
        None,
    )?;
    let sid = string(&session["session_token"])?;
    let auth = Some(sid);
    let result = (|| {
        let link = call("connection", None, auth)?;
        let mut d = match link["state"].as_str() {
            Some("up") => json!({"online":true}),
            Some("down") => json!({"online":false}),
            Some("going_up" | "going_down") => json!({}),
            _ => return Err("invalid"),
        };
        // Freebox OS fournit les débits en octets/s et les capacités en bits/s.
        for (source, key) in [
            ("rate_down", "down"),
            ("rate_up", "up"),
            ("bandwidth_down", "bandwidth_down"),
            ("bandwidth_up", "bandwidth_up"),
        ] {
            if let Some(value) = link[source].as_u64() {
                d[key] = json!(value);
            }
        }
        if let Ok(sys) = call("system", None, auth)
            && let Some(seconds) = sys["uptime_val"].as_u64()
        {
            d["uptime"] = json!(seconds);
        }
        if session["permissions"]["calls"].as_bool() == Some(true)
            && let Some(count) = missed_calls(ctx, &agent, sid)
        {
            d["missed"] = json!(count);
        }
        Ok(json!({"freebox":d}))
    })();
    let _ = call("login/logout", Some(json!({})), auth);
    result
}
#[test]
fn logout_even_on_error() {
    let logout = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let signal = logout.clone();
    let ctx = Context::mock(1, move |_, path| {
        if path.ends_with("logout/") {
            signal.store(true, std::sync::atomic::Ordering::SeqCst)
        }
        if path.ends_with("connection/") {
            return Err("http");
        }
        Ok(br#"{"success":true,"result":{"challenge":"mock","session_token":"test"}}"#.to_vec())
    });
    assert!(read(&ctx, "").is_err());
    assert!(logout.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn logout_after_retirement() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let active = Arc::new(AtomicBool::new(true));
    let flag = active.clone();
    let closed = Arc::new(AtomicBool::new(false));
    let logout = closed.clone();
    let mut ctx = Context::mock(1, move |_, path| {
        if path.ends_with("login/session/") {
            flag.store(false, Ordering::Release);
        } else if path.ends_with("login/logout/") {
            logout.store(true, Ordering::Release);
        } else {
            assert!(path.ends_with("login/"));
        }
        Ok(br#"{"success":true,"result":{"challenge":"mock","session_token":"test"}}"#.to_vec())
    });
    ctx.alive = Some(active);
    assert_eq!(read(&ctx, ""), Err("unavailable"));
    assert!(closed.load(Ordering::Acquire));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn link() -> Value {
        json!({"state":"up","media":"ftth","rate_down":80000,"rate_up":600,
            "bandwidth_down":8_000_000_000_u64,"bandwidth_up":700_000_000,
            "bytes_down":1234567,"ipv4":"private-link"})
    }

    fn poll(permissions: Value, link: Value, calls: Result<Value>) -> (Result<Value>, Vec<String>) {
        let paths = Arc::new(Mutex::new(Vec::new()));
        let trace = paths.clone();
        let ctx = Context::mock(120, move |service, path| {
            assert_eq!(service, "freebox");
            trace.lock().unwrap().push(path.to_owned());
            let result = match path {
                "/api/v8/login/" => json!({"challenge":"mock"}),
                "/api/v8/login/session/" => {
                    json!({"session_token":"test","permissions":permissions})
                }
                "/api/v8/connection/" => link.clone(),
                "/api/v8/system/" => json!({"uptime_val":200000,"model":"private-system",
                    "sensors":[{"id":"temp1","value":35}],"temp_cpum":46}),
                "/api/v8/call/log/" => return Ok(calls.clone()?.to_string().into_bytes()),
                "/api/v8/login/logout/" => Value::Null,
                _ => return Err("unavailable"),
            };
            Ok(json!({"success":true,"result":result})
                .to_string()
                .into_bytes())
        });
        let value = read(&ctx, "freebox");
        let log = paths.lock().unwrap().clone();
        assert_eq!(log.last().unwrap(), "/api/v8/login/logout/");
        (value, log)
    }

    fn reading() -> Value {
        json!({"freebox":{"online":true,"down":80000,"up":600,"uptime":200000,
            "bandwidth_down":8_000_000_000_u64,"bandwidth_up":700_000_000}})
    }

    #[test]
    fn freebox_requires_explicit_call_permission_and_never_reads_lan() {
        for permission in [
            Value::Null,
            json!({}),
            json!({"calls":false}),
            json!({"calls":"true"}),
            json!({"calls":1}),
            json!({"contacts":true}),
        ] {
            let (value, paths) = poll(permission, link(), Err("auth"));
            assert_eq!(
                paths,
                [
                    "/api/v8/login/",
                    "/api/v8/login/session/",
                    "/api/v8/connection/",
                    "/api/v8/system/",
                    "/api/v8/login/logout/"
                ]
            );
            assert_eq!(value.unwrap(), reading());
        }
    }

    #[test]
    fn freebox_only_counts_new_missed_calls_and_proves_zero() {
        for (entries, count) in [
            (json!([]), 0),
            (
                json!([{"type":"missed","new":false},{"type":"accepted","new":true},
                {"type":"outgoing","new":true}]),
                0,
            ),
            (
                json!([{"type":"missed","new":true,"name":"private-name","number":"private-number",
                "contact_id":9999,"datetime":42424242},{"type":"accepted","new":true},
                {"type":"outgoing","new":true},{"type":"missed","new":false},
                {"type":"missed","new":true}]),
                2,
            ),
        ] {
            let (value, paths) = poll(
                json!({"calls":true}),
                link(),
                Ok(json!({"success":true,"result":entries})),
            );
            assert_eq!(
                paths,
                [
                    "/api/v8/login/",
                    "/api/v8/login/session/",
                    "/api/v8/connection/",
                    "/api/v8/system/",
                    "/api/v8/call/log/",
                    "/api/v8/login/logout/"
                ]
            );
            let mut expected = reading();
            expected["freebox"]["missed"] = json!(count);
            assert_eq!(value.unwrap(), expected);
        }
    }

    #[test]
    fn freebox_refusal_or_incomplete_log_is_never_zero_or_a_partial_count() {
        for calls in [
            Err("auth"),
            Err("connection"),
            Ok(json!([true, []])),
            Ok(json!({"success":true,"result":[["missed",true]]})),
            Ok(json!({"success":true,"result":[{"type":{"missed":null},"new":true}]})),
            Ok(json!({"success":false,"message":"private-error","result":[]})),
            Ok(json!({"success":true,"result":{}})),
            Ok(json!({"result":[]})),
            Ok(json!({"success":true,"result":[null]})),
            Ok(json!({"success":true,"result":[{"type":"missed","new":true},{"type":"missed"}]})),
            Ok(json!({"success":true,"result":[{"type":"missed","new":"true"}]})),
            Ok(json!({"success":true,"result":[{"type":"other","new":true}]})),
            Ok(json!({"success":true,"result":[{"new":true}]})),
        ] {
            let (value, paths) = poll(json!({"calls":true}), link(), calls);
            assert_eq!(
                paths.iter().filter(|p| p.ends_with("/call/log/")).count(),
                1
            );
            assert_eq!(value.unwrap(), reading());
        }
    }

    #[test]
    fn freebox_does_not_infer_an_outage_or_rates_from_missing_fields() {
        for state in ["going_up", "going_down"] {
            let (result, _) = poll(
                Value::Null,
                json!({"state":state,"rate_down":0,"rate_up":0}),
                Err("auth"),
            );
            assert_eq!(
                result.unwrap()["freebox"],
                json!({"down":0,"up":0,"uptime":200000})
            );
        }
        let (result, _) = poll(
            Value::Null,
            json!({"state":"down","bandwidth_down":-1,"bandwidth_up":"1"}),
            Err("auth"),
        );
        assert_eq!(
            result.unwrap()["freebox"],
            json!({"online":false,"uptime":200000})
        );
        for state in [Value::Null, json!("private-state")] {
            let (result, paths) = poll(
                json!({"calls":true}),
                json!({"state":state,"rate_down":0,"rate_up":0}),
                Err("auth"),
            );
            assert_eq!(result, Err("invalid"));
            assert!(!paths.iter().any(|p| p.ends_with("/call/log/")));
        }
    }
}
