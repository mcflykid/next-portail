use crate::{Context, Result, rows, string};
use serde_json::{Value, json};

pub fn services(ctx: &Context) -> Result<Value> {
    let payload = ctx.api("docker", "/containers/json?all=1")?;
    let containers = rows(&payload)?;
    let total = containers.len();
    let mut running = 0;
    let mut unhealthy = 0;
    let mut unknown = 0;
    let mut vpn = "absent";
    let tunnel = if ctx.simulated() {
        None
    } else {
        ctx.env("GLUETUN_CONTAINER").ok()
    };
    let tunnel = tunnel.as_deref().unwrap_or("gluetun");
    for container in containers {
        let names = rows(&container["Names"])?;
        if names.is_empty() {
            return Err("invalid");
        }
        let mut is_tunnel = false;
        for value in names {
            let name = string(value)?.trim_start_matches('/');
            if name.is_empty() {
                return Err("invalid");
            }
            is_tunnel |= name == tunnel;
        }
        let state = string(&container["State"])?;
        let info = container["Status"].as_str().unwrap_or("");
        let failed = info.contains("(unhealthy)");
        match state {
            "running" => {
                running += 1;
                unhealthy += usize::from(failed);
            }
            "created" | "restarting" | "removing" | "paused" | "exited" | "dead" => {}
            _ => unknown += 1,
        }
        if is_tunnel {
            vpn = match state {
                "exited" | "dead" => "stopped",
                "restarting" => "starting",
                "running" if failed => "unhealthy",
                "running" if info.contains("(health: starting)") => "starting",
                "running" if info.contains("(healthy)") => "healthy",
                _ => "unknown",
            };
        }
    }
    // Un état inédit rend le ratio indécidable. Conserver les anomalies avérées
    // des autres conteneurs, sans déduire un retour à la normale par défaut.
    let problems = total - running - unknown + unhealthy;
    let mut fields = json!({"vpn":vpn,"maintenance":{
        "running":(unknown==0).then_some(running),
        "total":total,
        "unhealthy":unhealthy,
        "problems":(unknown==0 || problems>0).then_some(problems)
    }});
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
    assert_eq!(data["maintenance"]["total"], 1);
    assert_eq!(data["maintenance"]["problems"], 0);
    assert_eq!(data["vpn"], "absent");
    assert!(!data.to_string().contains("demo"));
}

#[test]
fn empty_inventory_differs_from_an_unavailable_relay() {
    let empty = Context::mock(1, |_, _| Ok(b"[]".to_vec()));
    assert_eq!(services(&empty).unwrap()["vpn"], "absent");
    let failed = Context::mock(1, |_, _| Err("timeout"));
    assert_eq!(services(&failed), Err("timeout"));
}

#[test]
fn tunnel_absence_requires_all_container_names_to_be_known() {
    let alias = Context::mock(1, |_, _| {
        Ok(br#"[{"Names":["/alias","/gluetun"],"State":"running","Status":"Up"}]"#.to_vec())
    });
    assert_eq!(services(&alias).unwrap()["vpn"], "unknown");
    let incomplete = Context::mock(1, |_, _| {
        Ok(br#"[{"Names":["/other",null],"State":"running"}]"#.to_vec())
    });
    assert!(services(&incomplete).is_err());
}

#[test]
fn tunnel_lifecycle_and_health_are_distinct() {
    for (state, status, expected) in [
        ("running", "Up", "unknown"),
        ("running", "Up (health: starting)", "starting"),
        ("restarting", "Restarting", "starting"),
        ("running", "Up (healthy)", "healthy"),
        ("running", "Up (unhealthy)", "unhealthy"),
        ("exited", "Exited", "stopped"),
        ("dead", "Dead", "stopped"),
    ] {
        let ctx = Context::mock(1, move |_, _| {
            Ok(
                json!([{"Names":["/gluetun"],"State":state,"Status":status}])
                    .to_string()
                    .into_bytes(),
            )
        });
        assert_eq!(services(&ctx).unwrap()["vpn"], expected, "{state} {status}");
    }
}

#[test]
fn unrecognised_state_cannot_prove_health_or_failure() {
    for status in ["Up (healthy)", "Up (unhealthy)", "Exited", "Up"] {
        let ctx = Context::mock(1, move |_, _| {
            Ok(json!([
                {"Names":["/gluetun"],"State":"future-state","Status":status},
                {"Names":["/other"],"State":"running","Status":"Up (healthy)"}
            ])
            .to_string()
            .into_bytes())
        });
        let data = services(&ctx).unwrap();
        assert_eq!(data["vpn"], "unknown");
        assert_eq!(data["maintenance"]["total"], 2);
        assert!(data["maintenance"]["running"].is_null());
        assert!(data["maintenance"]["problems"].is_null());
        assert!(!data.to_string().contains("future-state"));
    }
}

#[test]
fn one_unknown_state_preserves_other_confirmed_signals() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"[{"Names":["/other"],"State":"future-state"},
                {"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"},
                {"Names":["/stopped"],"State":"exited"}]"#
            .to_vec())
    });
    let data = services(&ctx).unwrap();
    assert_eq!(data["vpn"], "healthy");
    assert_eq!(data["maintenance"]["total"], 3);
    assert!(data["maintenance"]["running"].is_null());
    assert_eq!(data["maintenance"]["problems"], 1);
}
