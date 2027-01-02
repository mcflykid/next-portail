use crate::{Context, Result, rows, string};
use serde_json::{Value, json};

// Colonnes affichables de l’inventaire existant, uniquement pour une
// session privée. Seul le nom de projet Compose validé est lu parmi les labels.
fn summary(container: &Value) -> Value {
    let token = |s: &str| {
        !s.is_empty()
            && s.len() <= 96
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    let name = container["Names"][0]
        .as_str()
        .map(|n| n.trim_start_matches('/'))
        .filter(|n| token(n));
    let image = container["Image"]
        .as_str()
        .filter(|s| !s.contains("://"))
        .and_then(|s| s.rsplit('/').next())
        .and_then(|s| s.split('@').next())
        .filter(|s| {
            let mut pieces = s.split(':');
            pieces.next().is_some_and(|n| token(n) && n != "sha256")
                && pieces.next().is_none_or(token)
                && pieces.next().is_none()
        });
    let state = container["State"].as_str().filter(|s| {
        matches!(
            *s,
            "running" | "created" | "restarting" | "removing" | "paused" | "exited" | "dead"
        )
    });
    let health = if state == Some("running") {
        container["Status"].as_str().and_then(|info| {
            if info.ends_with("(unhealthy)") {
                Some(false)
            } else if info.ends_with("(healthy)") {
                Some(true)
            } else {
                None
            }
        })
    } else {
        None
    };
    let ports = container["Ports"].as_array().map(|list| {
        list.iter()
            .take(32)
            .filter_map(|p| {
                let port = p["PrivatePort"]
                    .as_u64()
                    .filter(|n| (1..=65535).contains(n))?;
                let kind = p["Type"]
                    .as_str()
                    .filter(|t| matches!(*t, "tcp" | "udp" | "sctp"))?;
                Some(format!("{port}/{kind}"))
            })
            .collect::<std::collections::BTreeSet<_>>()
    });
    let mut row = json!({"name":name,"image":image,"state":state,"health":health,"ports":ports});
    if let Some(project) = container["Labels"]["com.docker.compose.project"]
        .as_str()
        .filter(|s| {
            s.len() <= 96
                && s.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && s.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_')
                })
        })
    {
        row["stack"] = json!(project);
    }
    row
}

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
    if ctx.monitoring() && ctx.owns("services", "dockhand") && !ctx.sonde_docker() {
        fields["_monitoring"] = json!({"docker.total":total,"docker.running":fields["maintenance"]["running"],
            "containers":containers.iter().take(128).map(summary).collect::<Vec<_>>()});
    }
    Ok(fields)
}
#[test]
fn monitoring_filtered_inventory_never_copies_registry_or_connection_fields() {
    let raw = json!({"Names":["/unit-1","/private"],"State":"running","Status":"Up (healthy)",
        "Image":"private/org/tool:1","Labels":{"private":"x"},"Command":"private",
        "HostConfig":{"NetworkMode":"container:private"},
        "NetworkSettings":{"Networks":{"private":{"IPAddress":"private"}}},
        "cpu":0,"memory":0,"network":0,"read":0,"write":0,"series":{"cpu":"private"},
        "Ports":[{"PrivatePort":8000,"Type":"tcp","IP":"private","PublicPort":42},
            {"PrivatePort":8000,"Type":"tcp"},{"PrivatePort":100000,"Type":"tcp"}]});
    let row = summary(&raw);
    let mut group = raw.clone();
    for (name, expected) in [
        ("pile-media.1", None),
        ("../service", None),
        ("bad/path", None),
        ("MotDePasse", None),
        ("_abcd", None),
        ("pile-media_1", Some("pile-media_1")),
    ] {
        group["Labels"]["com.docker.compose.project"] = json!(name);
        group["Labels"]["com.docker.compose.project.working_dir"] = json!("/private");
        let s = summary(&group);
        assert_eq!(s["stack"].as_str(), expected);
        assert!(!s.to_string().contains("private"));
    }
    assert_eq!(
        row,
        json!({"name":"unit-1","state":"running","image":"tool:1","health":true,"ports":["8000/tcp"]})
    );
    let absent = summary(
        &json!({"Names":["/bad name"],"Image":"https://private/api","Status":"Up",
        "State":"unknown","Ports":null}),
    );
    assert_eq!(
        absent,
        json!({"name":null,"state":null,"image":null,"health":null,"ports":null})
    );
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
