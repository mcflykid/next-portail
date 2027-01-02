use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("dsm", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("dsm")
}

use crate::{int, number, rows, string};
fn call(
    ctx: &Context,
    apis: &Value,
    api: &str,
    method: &str,
    params: &[(&str, &str)],
) -> Result<Value> {
    let meta = &apis[api];
    let path = meta["path"].as_str().unwrap_or("query.cgi");
    if !path.ends_with(".cgi")
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("invalid");
    }
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("api", api)
        .append_pair(
            "version",
            &int(&meta["maxVersion"]).unwrap_or(1).to_string(),
        )
        .append_pair("method", method)
        .extend_pairs(params.iter().copied())
        .finish();
    let raw = ctx
        .request(
            &ctx.agent,
            "dsm",
            &format!("/webapi/{path}"),
            &[],
            Some(("application/x-www-form-urlencoded", &body)),
        )
        .inspect_err(|reason| {
            // Un refus sur le volume facultatif ne doit pas provoquer une boucle de connexion.
            if *reason == "auth" && matches!(params, [("_sid", _)]) {
                ctx.cache_put("dsm_sid", Value::Null, 0);
            }
        })?;
    let mut reply: Value = serde_json::from_slice(&raw).map_err(|_| "invalid")?;
    if reply["success"] != true {
        if matches!(int(&reply["error"]["code"]), Ok(106 | 107 | 119)) {
            ctx.cache_put("dsm_sid", Value::Null, 0)
        }
        return Err("http");
    }
    Ok(reply["data"].take())
}
pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    let apis = match ctx.cache_get("dsm_info") {
        Some(v) => v,
        None => {
            let v = call(
                ctx,
                &Value::Null,
                "SYNO.API.Info",
                "query",
                &[(
                    "query",
                    "SYNO.API.Auth,SYNO.Core.System,SYNO.Core.System.Utilization",
                )],
            )?;
            ctx.cache_put("dsm_info", v.clone(), 3600);
            v
        }
    };
    let sid = match ctx.cache_get("dsm_sid") {
        Some(v) => v,
        None => {
            let v = call(
                ctx,
                &apis,
                "SYNO.API.Auth",
                "login",
                &[
                    ("account", &ctx.env("DSM_USER_API")?),
                    ("passwd", &ctx.env("DSM_PASSWORD_API")?),
                    ("session", "NextPortal"),
                    ("format", "sid"),
                ],
            )?;
            let sid = json!(string(&v["sid"])?);
            ctx.cache_put("dsm_sid", sid.clone(), 1800);
            sid
        }
    };
    let auth = ("_sid", string(&sid)?);
    let start = std::time::Instant::now();
    let info = call(ctx, &apis, "SYNO.Core.System", "info", &[auth])?;
    let latency = start.elapsed().as_millis() as u64;
    let usage = call(ctx, &apis, "SYNO.Core.System.Utilization", "get", &[auth])?;
    let parts = string(&info["up_time"])?
        .split(':')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| "invalid")?;
    let [h, m, s] = parts.as_slice() else {
        return Err("invalid");
    };
    let uptime = u64::from(*h) * 3600 + u64::from(*m) * 60 + u64::from(*s);
    // Valider chaque charge avant arrondi. Une donnée invalide ne doit pas
    // devenir un zéro, ni masquer l'autre charge ou le volume du NAS.
    let percent = |v: f64| {
        (0.0..=100.0)
            .contains(&v)
            .then(|| v.round_ties_even() as u8)
    };
    let load = |v: &Value| number(v).ok().filter(|n| *n >= 0.);
    let cpu = load(&usage["cpu"]["user_load"])
        .zip(load(&usage["cpu"]["system_load"]))
        .and_then(|(user, system)| percent(user + system));
    let mem = &usage["memory"];
    let ram = if mem["real_usage"].is_null() {
        load(&mem["total_real"])
            .zip(load(&mem["avail_real"]))
            .zip(load(&mem["cached"]))
            .filter(|((total, available), cached)| *total > 0. && available + cached <= *total)
            .and_then(|((total, available), cached)| {
                percent(100. - 100. * (available + cached) / total)
            })
    } else {
        load(&mem["real_usage"]).and_then(percent)
    };
    let mut result = json!({"cpu":cpu,"ram":ram,"latency":latency,"uptime":uptime});
    if let Ok(storage) = call(
        ctx,
        &apis,
        "SYNO.Core.System",
        "info",
        &[auth, ("type", "\"storage\"")],
    ) && let Ok([v]) = rows(&storage["vol_info"])
        && let (Ok(used), Ok(total)) = (int(&v["used_size"]), int(&v["total_size"]))
        && total > 0
        && (0..=total).contains(&used)
    {
        result["volume"] = json!({"free":total-used,"total":total});
    }
    Ok(json!({"dsm":result}))
}
#[test]
fn nas_inconsistent_load_preserves_the_other_readings() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let frame = |cpu: Value, memory: Value| {
        let i = AtomicUsize::new(0);
        let ctx = Context::mock(100, move |_, _| {
            let data = match i.fetch_add(1, Ordering::SeqCst) {
                0 => json!({"up_time":"240:00:00"}),
                1 => json!({"cpu":cpu,"memory":memory}),
                2 => json!({"vol_info":[{"total_size":1000,"used_size":980}]}),
                _ => panic!("lecture inattendue"),
            };
            Ok(json!({"success":true,"data":data}).to_string().into_bytes())
        });
        ctx.cache_put("dsm_info", json!({}), 3600);
        ctx.cache_put("dsm_sid", json!("fixture"), 1800);
        read(&ctx, "dsm").unwrap()["dsm"].clone()
    };
    let high = json!({"user_load":89,"system_load":2});
    for bad in [
        json!({"real_usage":-0.1}),
        json!({"real_usage":100.1}),
        json!({"total_real":100,"avail_real":101,"cached":1}),
        json!({"total_real":100,"avail_real":-5,"cached":20}),
    ] {
        let row = frame(high.clone(), bad);
        assert!(row["ram"].is_null(), "{row}");
        assert_eq!(row["cpu"], 91);
        assert_eq!(row["volume"]["free"], 20);
    }
    for bad in [
        json!({"user_load":-1,"system_load":2}),
        json!({"user_load":91,"system_load":10}),
    ] {
        let row = frame(bad, json!({"real_usage":"93"}));
        assert!(row["cpu"].is_null());
        assert_eq!(row["ram"], 93);
    }
    let valid = frame(
        json!({"user_load":0,"system_load":0}),
        json!({"total_real":100,"avail_real":0,"cached":0}),
    );
    assert_eq!(valid["cpu"], 0);
    assert_eq!(valid["ram"], 100);
}
#[test]
fn http_denial_renews_on_next_poll() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let count = AtomicUsize::new(0);
    let ctx = Context::mock(1, move |_, _| {
        let data = match count.fetch_add(1, Ordering::SeqCst) {
            0 => return Err("auth"),
            1 => json!({"sid":"fresh"}),
            2 => json!({"up_time":"1:00:00"}),
            3 => json!({"cpu":{"user_load":2,"system_load":1},"memory":{"real_usage":10}}),
            _ => json!({}),
        };
        Ok(json!({"success":true,"data":data}).to_string().into_bytes())
    });
    ctx.cache_put("dsm_info", json!({}), 3600);
    ctx.cache_put("dsm_sid", json!("old"), 1800);
    assert_eq!(read(&ctx, ""), Err("auth"));
    assert!(ctx.cache_get("dsm_sid").is_none());
    assert_eq!(read(&ctx, "").unwrap()["dsm"]["cpu"], 3);
    assert_eq!(ctx.cache_get("dsm_sid"), Some(json!("fresh")));
}
#[test]
fn expired_session() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"{"success":false,"error":{"code":119}}"#.to_vec())
    });
    ctx.cache_put("dsm_sid", json!("test"), 30);
    assert!(read(&ctx, "").is_err());
    assert!(ctx.cache_get("dsm_sid").is_none());
}
