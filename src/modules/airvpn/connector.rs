use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("services", 5), ("location", 30), ("airvpn", 300)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("airvpn")
}

use crate::{int, rows, string};
pub fn read(ctx: &Context, source: &str) -> Result<Value> {
    if source == "services" {
        return super::status::services(ctx);
    }
    if source == "location" {
        let d = ctx.api("gluetun", "/v1/publicip/ip")?;
        let mut place = json!({"country":string(&d["country"])?.trim().chars().take(80).collect::<String>(),
                 "city":d["city"].as_str().unwrap_or("").trim().chars().take(80).collect::<String>()});
        if let Some((a, b)) = d["location"].as_str().and_then(|v| v.split_once(','))
            && let (Ok(lat), Ok(lon)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>())
            && lat.abs() <= 85.0
            && lon.abs() <= 180.0
            && (lat != 0.0 || lon != 0.0)
        {
            place["lat"] = json!((lat * 10.0).round() / 10.0);
            place["lon"] = json!((lon * 10.0).round() / 10.0);
        }
        return Ok(json!({"location":place}));
    }
    let payload = ctx.post(
        "airvpn",
        "/api/userinfo/",
        json!({"key":ctx.env("AIRVPN_API")?,"format":"json"}),
    )?;
    if payload["result"] != "ok" {
        return Err("unavailable");
    }
    let device = ctx.env("AIRVPN_DEVICE_API")?;
    let session = rows(&payload["sessions"])?
        .iter()
        .filter(|s| {
            s["device_name"]
                .as_str()
                .is_some_and(|d| d.eq_ignore_ascii_case(&device))
        })
        .max_by_key(|s| int(&s["connected_since_unix"]).unwrap_or_default());
    let mut res =
        json!({"days":int(&payload["user"]["expiration_days"])?,"matched":session.is_some()});
    if let Some(s) = session {
        res["since"] = json!(int(&s["connected_since_unix"])?);
        res["received"] = json!(int(&s["bytes_write"])?);
        res["sent"] = json!(int(&s["bytes_read"])?);
        if let (Some(d), Some(u)) = (s["speed_write"].as_u64(), s["speed_read"].as_u64()) {
            res["download"] = json!(d);
            res["upload"] = json!(u);
        }
    }
    Ok(json!({"airvpn":res}))
}
#[test]
fn device_only() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"{"result":"ok","user":{"expiration_days":30},"sessions":[{"device_name":"TEST","bytes_write":8,"bytes_read":2,"speed_write":60,"speed_read":1,"connected_since_unix":1},{"device_name":"other","connected_since_unix":2}]}"#.to_vec())
    });
    let d = read(&ctx, "airvpn").unwrap();
    assert_eq!(d["airvpn"]["download"], 60);
    assert!(d["vpn"].is_null());
    assert!(!d.to_string().contains("TEST"));
}

#[test]
fn location_is_approximate_and_requires_country() {
    let ctx = Context::mock(1, |service, path| {
        assert_eq!((service, path), ("gluetun", "/v1/publicip/ip"));
        Ok(br#"{"country":"Test","location":"45.123,3.456"}"#.to_vec())
    });
    let d = read(&ctx, "location").unwrap();
    assert_eq!(
        d["location"],
        json!({"country":"Test","city":"","lat":45.1,"lon":3.5})
    );
    let ctx = Context::mock(1, |_, _| Ok(b"{}".to_vec()));
    assert!(read(&ctx, "location").is_err());
}
