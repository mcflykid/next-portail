use next_portal::{
    Context, Result,
    modules::{cpu, dockhand, raid},
};
use serde_json::{Value, json};

fn page(index: usize, total: usize, items: Vec<Value>) -> Value {
    json!({"page":index,"perPage":100,"totalPages":total.div_ceil(100),"totalItems":total,"items":items})
}

fn system(id: &str) -> Value {
    json!({"id":id,"status":"up","info":{"cpu":25,"mp":45}})
}

fn beszel(inventory: impl Fn(&str, usize) -> Result<Value> + Send + Sync + 'static) -> Context {
    Context::mock(120, move |service, path| {
        assert_eq!(service, "beszel");
        let url = url::Url::parse(&format!("https://example.invalid{path}")).unwrap();
        let parameter = |key| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        let index = parameter("page").map_or(1, |s| s.parse().unwrap());
        let value = match url.path() {
            "/api/collections/users/auth-with-password" => json!({"token":"test"}),
            "/api/collections/systems/records" => inventory("systems", index)?,
            "/api/collections/smart_devices/records" => {
                assert_eq!(parameter("filter").as_deref(), Some("system=\"test\""));
                inventory("smart", index)?
            }
            "/api/collections/system_stats/records" => {
                // Le dernier relevé et la fenêtre thermique restent deux lectures bornées.
                assert_eq!(index, 1);
                assert_eq!(
                    parameter("filter").as_deref(),
                    Some("system=\"test\" && type=\"1m\"")
                );
                assert_eq!(parameter("sort").as_deref(), Some("-created"));
                let size = parameter("perPage").unwrap().parse::<usize>().unwrap();
                assert!(matches!(size, 1 | 240));
                let row = json!({"created":"1970-01-01T00:02:00Z","stats":{"m":16,"mu":6,"t":{"coretemp_package_id_0":41}}});
                json!({"page":1,"perPage":size,"totalPages":1200/size,"totalItems":1200,"items":vec![row;size]})
            }
            _ => panic!("Route Beszel inattendue"),
        };
        Ok(value.to_string().into_bytes())
    })
}

#[test]
fn selected_system_can_be_on_page_two_without_loading_all_stats() {
    // Dans le transport synthétique, les paramètres demandés à Context valent « test ».
    let ctx = beszel(|table, index| {
        assert_eq!(table, "systems");
        Ok(match index {
            1 => page(
                1,
                101,
                (0..100).map(|i| system(&format!("node{i:03}"))).collect(),
            ),
            2 => page(2, 101, vec![system("test")]),
            _ => panic!("Page superflue"),
        })
    });
    let data = cpu::read(&ctx, "system").unwrap();
    assert_eq!(data["system"]["cpu"], 25);
    assert_eq!(data["system"]["temperatures"], json!([[120, 41.0]]));
    assert!(!data.to_string().contains("node"));
}

fn array(id: &str, state: &str) -> Value {
    json!({"id":id,"type":"mdraid","state":state,"attributes":[{"n":"ArrayState","rs":"clean"}]})
}

fn smart_pages(last: impl Fn() -> Result<Value> + Send + Sync + 'static) -> Context {
    beszel(move |table, index| match (table, index) {
        ("systems", 1) => Ok(page(1, 1, vec![system("test")])),
        ("smart", 1) => Ok(page(
            1,
            101,
            (0..100)
                .map(|i| array(&format!("md{i:03}"), "PASSED"))
                .collect(),
        )),
        ("smart", 2) => last(),
        _ => panic!("Page superflue"),
    })
}

#[test]
fn second_page_contributes_disk_and_worst_array_state() {
    let ctx = smart_pages(|| {
        Ok(page(
            2,
            101,
            vec![json!({
                "id":"record-private","name":"/dev/nvme0n1","type":"nvme","model":"Disque   test",
                "state":"FAILED","serial":"serial-private","capacity":1073741824u64
            })],
        ))
    });
    let data = raid::read(&ctx, "volumes").unwrap();
    assert_eq!(data["disks"][0]["device"], "nvme0n1");
    assert_eq!(data["disks"][0]["label"], "Disque test");
    assert_eq!(data["disks"][0]["ok"], false);
    assert!(!data.to_string().contains("private"));
    let ctx = smart_pages(|| Ok(page(2, 101, vec![array("md100", "FAILED")])));
    assert_eq!(raid::read(&ctx, "volumes").unwrap()["raid"], "degraded");
}

#[test]
fn partial_or_incoherent_inventories_never_confirm_health() {
    for last in [
        Err("http"),
        Ok(page(1, 101, vec![array("md100", "PASSED")])),
        Ok(page(2, 101, vec![array("md003", "PASSED")])),
        Ok(page(2, 102, vec![array("md100", "PASSED")])),
        Ok(page(2, 101, vec![])),
        Ok(json!({"items":[array("md100", "PASSED")]})),
    ] {
        let ctx = smart_pages(move || last.clone());
        assert!(raid::read(&ctx, "volumes").is_err());
    }
}

#[test]
fn reject_missing_inconsistent_or_unbounded_inventory_metadata() {
    for mut bad in [
        json!({}),
        json!({"page":1,"perPage":100,"totalItems":1,"totalPages":2}),
        json!({"page":1,"perPage":0,"totalItems":1,"totalPages":1}),
        json!({"page":1,"perPage":100,"totalItems":101,"totalPages":2}),
        json!({"page":1,"perPage":1,"totalItems":1000000,"totalPages":1000000}),
    ] {
        bad["items"] = json!([system("test")]);
        let ctx = beszel(move |_, index| {
            assert_eq!(index, 1);
            Ok(bad.clone())
        });
        assert!(cpu::read(&ctx, "system").is_err());
    }
}

#[test]
fn dockhand_sums_only_nonnegative_exact_counts_from_every_environment() {
    for invalid in [
        json!("2"),
        json!(-1),
        json!(1.5),
        Value::Null,
        json!(9007199254740991u64),
    ] {
        let ctx = Context::mock(1, move |_, _| {
            Ok(json!([
                {"containers":{"pendingUpdates":2}},{"containers":{"pendingUpdates":invalid}}
            ])
            .to_string()
            .into_bytes())
        });
        assert!(dockhand::read(&ctx, "docker_updates").is_err());
    }
    let ctx = Context::mock(1, |_, _| {
        Ok(
            br#"[{"containers":{"pendingUpdates":2}},{"containers":{"pendingUpdates":5}}]"#
                .to_vec(),
        )
    });
    assert_eq!(
        dockhand::read(&ctx, "docker_updates").unwrap(),
        json!({"docker_updates":7})
    );
}

#[test]
fn tunnel_startup_requires_a_reported_docker_health_state() {
    for (status, expected) in [
        ("Up", "unknown"),
        ("Up (health: starting)", "starting"),
        ("Up (healthy)", "healthy"),
        ("Up (unhealthy)", "unhealthy"),
    ] {
        let ctx = Context::mock(1, move |_, _| {
            Ok(
                json!([{"Names":["/gluetun"],"State":"running","Status":status}])
                    .to_string()
                    .into_bytes(),
            )
        });
        assert_eq!(dockhand::read(&ctx, "services").unwrap()["vpn"], expected);
    }
}

#[test]
fn incomplete_proxy_inventory_is_not_a_healthy_total() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"[{"Names":["/example"],"State":"running"},{"State":"exited"}]"#.to_vec())
    });
    assert!(dockhand::read(&ctx, "services").is_err());
}
