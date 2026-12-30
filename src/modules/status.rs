use crate::{Context, Result, rows, string};
use serde_json::{Value, json};

pub fn services(ctx: &Context) -> Result<Value> {
    let payload = ctx.api("docker", "/containers/json?all=1")?;
    let mut total = 0;
    let mut running = 0;
    let mut unhealthy = 0;
    let mut vpn = "unknown";
    let tunnel = if ctx.simulated() {
        None
    } else {
        ctx.env("GLUETUN_CONTAINER").ok()
    };
    for container in rows(&payload)? {
        let name = string(&container["Names"][0])?;
        let up = string(&container["State"])? == "running";
        let info = container["Status"].as_str().unwrap_or("");
        let failed = info.contains("(unhealthy)");
        total += 1;
        running += i32::from(up);
        unhealthy += i32::from(up && failed);
        if name.trim_start_matches('/') == tunnel.as_deref().unwrap_or("gluetun") {
            vpn = if !up || failed {
                "unhealthy"
            } else if info.contains("(healthy)") {
                "healthy"
            } else if info.contains("(health: starting)") {
                "starting"
            } else {
                "unknown"
            };
        }
    }
    if total == 0 {
        return Err("unavailable");
    }
    let mut fields = json!({"vpn":vpn,"maintenance":{"running":running,"total":total,"unhealthy":unhealthy,"problems":total-running+unhealthy}});
    super::export::retain_fields("services", ctx, &mut fields);
    Ok(fields)
}
#[test]
fn no_inventory() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"[{"Names":["/gluetun"],"State":"running","Status":"Up (unhealthy)"},{"Names":["/private"],"State":"exited"}]"#.to_vec())
    });
    let d = services(&ctx).unwrap();
    assert_eq!(d["vpn"], "unhealthy");
    assert_eq!(d["maintenance"]["problems"], 2);
    assert!(!d.to_string().contains("private"));
}

#[test]
fn dockhand_without_gluetun_preserves_totals() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"[{"Names":["/demo"],"State":"running"}]"#.to_vec())
    });
    let data = services(&ctx).unwrap();
    assert_eq!(data["maintenance"]["running"], 1);
    assert_eq!(data["vpn"], "unknown");
    assert!(!data.to_string().contains("demo"));
}
