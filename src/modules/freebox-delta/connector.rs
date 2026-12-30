use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("freebox", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("freebox-delta")
}

use crate::{int, string};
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
    let auth = Some(string(&session["session_token"])?);
    let result = (|| {
        let link = call("connection", None, auth)?;
        let (down, up) = (int(&link["rate_down"])?, int(&link["rate_up"])?);
        let mut d = json!({"online":string(&link["state"])?=="up","fiber":link["media"]=="ftth","down":down,"up":up});
        if let Ok(sys) = call("system", None, auth) {
            if let Ok(t) = int(&sys["uptime_val"]) {
                d["uptime"] = json!(t)
            }
            if let Some(t) = sys["sensors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| s["id"].as_str().is_some_and(|id| id.starts_with("temp")))
                .filter_map(|s| s["value"].as_f64())
                .max_by(f64::total_cmp)
                .or_else(|| sys["temp_cpum"].as_f64())
            {
                d["temperature"] = json!(t)
            }
        }
        if let Ok(lan) = call("lan/browser/pub", None, auth)
            && let Some(devices) = lan.as_array()
        {
            d["devices"] = json!(devices.iter().filter(|v| v["active"] == true).count());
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
