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
    let now = ctx.now();
    let sessions = rows(&payload["sessions"]).ok();
    let session = sessions
        .unwrap_or_default()
        .iter()
        .filter(|s| {
            s["device_name"]
                .as_str()
                .is_some_and(|d| d.eq_ignore_ascii_case(&device))
        })
        .filter_map(|s| {
            let since = int(&s["connected_since_unix"]).ok()?;
            (0..=now).contains(&since).then_some((since, s))
        })
        .max_by_key(|(since, _)| *since);
    let days = int(&payload["user"]["expiration_days"]).ok();
    if days.is_none() && session.is_none() {
        return Err("unavailable");
    }
    let mut res = json!({"days":days,"matched":sessions.map(|_| session.is_some())});
    if let Some((since, s)) = session {
        res["since"] = json!(since);
        if let (Ok(received), Ok(sent)) = (int(&s["bytes_write"]), int(&s["bytes_read"]))
            && received >= 0
            && sent >= 0
        {
            res["received"] = json!(received);
            res["sent"] = json!(sent);
        }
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
fn latest_session_cannot_begin_after_the_account_reading() {
    let account = |sessions: Value| {
        let ctx = Context::mock(120, move |_, _| {
            Ok(
                json!({"result":"ok","user":{"expiration_days":30},"sessions":sessions})
                    .to_string()
                    .into_bytes(),
            )
        });
        read(&ctx, "airvpn").unwrap()["airvpn"].clone()
    };
    let valid =
        json!({"device_name":"TEST","connected_since_unix":"112","bytes_read":7,"bytes_write":8});
    for since in [json!(121), json!(-1), Value::Null, json!("bad")] {
        let bad = json!({"device_name":"test","connected_since_unix":since,"bytes_read":99,"bytes_write":98});
        assert_eq!(account(json!([bad])), json!({"days":30,"matched":false}));
        let row = account(json!([valid, bad]));
        assert_eq!(row["since"], 112);
        assert_eq!(row["received"], 8);
    }
}

#[test]
fn incomplete_session_does_not_discard_independent_account_fields() {
    let account = |days: Value, sessions: Value| {
        let ctx = Context::mock(120, move |_, _| {
            Ok(
                json!({"result":"ok","user":{"expiration_days":days},"sessions":sessions})
                    .to_string()
                    .into_bytes(),
            )
        });
        read(&ctx, "airvpn")
    };
    let mut row = json!({"device_name":"TEST","connected_since_unix":100,"bytes_write":"0","speed_read":1,"speed_write":0});
    for bad in [Value::Null, json!(-1), json!("invalid")] {
        row["bytes_read"] = bad;
        let v = account(json!(2), json!([row])).unwrap();
        let data = &v["airvpn"];
        assert_eq!(data["days"], 2);
        assert_eq!(data["since"], 100);
        assert_eq!(data["download"], 0);
        assert_eq!(data["upload"], 1);
        assert!(data["sent"].is_null());
        assert!(data["received"].is_null());
    }
    row["bytes_read"] = json!(0);
    let v = account(Value::Null, json!([row])).unwrap();
    assert!(v["airvpn"]["days"].is_null());
    assert_eq!(v["airvpn"]["sent"], 0);
    assert_eq!(v["airvpn"]["received"], 0);
    assert_eq!(account(json!(2), Value::Null).unwrap()["airvpn"]["days"], 2);
    assert!(account(Value::Null, json!([])).is_err());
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
