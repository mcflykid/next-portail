use crate::{Context, Result, number, rows, string};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct InventoryPage {
    page: usize,
    per_page: usize,
    total_items: usize,
    total_pages: usize,
    items: Vec<Value>,
}

// Une page partielle ne permet ni de choisir un système unique ni de conclure
// à l'absence de panne SMART. Rejeter l'inventaire entier au premier écart.
pub fn inventory(ctx: &Context, table: &str, filter: &str) -> Result<Vec<Value>> {
    const MAX_PAGES: usize = 100;
    const PAGE_SIZE: usize = 100;
    let mut remaining = 32 * 1024 * 1024usize;
    let mut ids = BTreeSet::new();
    let mut records = Vec::new();
    let mut expected = None;
    for index in 1..=MAX_PAGES {
        let url = format!(
            "/api/collections/{table}/records?perPage={PAGE_SIZE}&page={index}&sort=id{filter}"
        );
        let bytes = ctx.bytes("beszel", &url)?;
        remaining = remaining.checked_sub(bytes.len()).ok_or("invalid")?;
        let chunk: InventoryPage = serde_json::from_slice(&bytes).map_err(|_| "invalid")?;
        let counts = (chunk.per_page, chunk.total_items);
        if chunk.page != index
            || !(1..=PAGE_SIZE).contains(&chunk.per_page)
            || chunk.total_pages > MAX_PAGES
            || chunk.total_pages != chunk.total_items.div_ceil(chunk.per_page)
            || expected.is_some_and(|prior| prior != counts)
            || chunk.items.len() != (chunk.total_items - records.len()).min(chunk.per_page)
        {
            return Err("invalid");
        }
        expected = Some(counts);
        for item in chunk.items {
            let id = string(&item["id"])?;
            if !ids.insert(id.to_owned()) {
                return Err("invalid");
            }
            records.push(item);
        }
        if records.len() == chunk.total_items {
            return Ok(records);
        }
    }
    Err("invalid")
}

// Les statistiques sont une fenêtre triée, jamais un inventaire exhaustif.
fn stats_window(ctx: &Context, query: &str) -> Result<Vec<Value>> {
    let mut payload = ctx.api(
        "beszel",
        &format!("/api/collections/system_stats/records?{query}"),
    )?;
    payload["items"]
        .as_array_mut()
        .map(std::mem::take)
        .ok_or("invalid")
}
pub fn parse(v: &Value) -> Result<Value> {
    match v.as_str() {
        Some(s) => serde_json::from_str(s).map_err(|_| "invalid"),
        None => Ok(v.clone()),
    }
}
fn temperature(stats: &Value) -> Option<f64> {
    stats["t"]["coretemp_package_id_0"]
        .as_f64()
        .filter(|n| *n > 0. && *n < 130.)
}
pub fn current(ctx: &Context) -> Result<Value> {
    let _guard = ctx.samples.lock().map_err(|_| "unavailable")?;
    // Un lecteur de volumes peut avoir alimenté le cache avant l’ajout d’un cadran.
    let owners = [ctx.owns("system", "cpu"), ctx.owns("system", "ram")];
    if let Some(v) = ctx.cache_get("system_sample")
        && v.get("owners").is_none_or(|scope| scope == &json!(owners))
    {
        return Ok(v);
    }
    // Une panne doit être mutualisée au même titre que le relevé, sans le remplacer.
    if let Some(reason) = ctx.cache_get("system_sample:failure") {
        return Err(match reason.as_str() {
            Some("timeout") => "timeout",
            Some("connection") => "connection",
            Some("auth") => "auth",
            Some("http") => "http",
            Some("invalid") => "invalid",
            _ => "unavailable",
        });
    }
    let result = fetch_current(ctx, owners);
    if let Err(reason) = result {
        ctx.cache_put("system_sample:failure", json!(reason), 2);
    }
    result
}
fn fetch_current(ctx: &Context, owners: [bool; 2]) -> Result<Value> {
    let mut systems = inventory(ctx, "systems", "")?;
    match ctx.env("BESZEL_SYSTEM_ID") {
        Ok(id) => systems.retain(|v| v["id"] == id),
        Err("unavailable") => {}
        Err(reason) => return Err(reason),
    }
    let [system] = systems.as_slice() else {
        return Err("invalid");
    };
    if system["status"] != "up" {
        return Err("unavailable");
    }
    let id = string(&system["id"])?;
    if !id
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return Err("invalid");
    }
    let query = format!("filter=system%3D%22{id}%22");
    let stats_query = format!("{query}%20%26%26%20type%3D%221m%22&sort=-created&perPage=");
    let latest = stats_window(ctx, &format!("{stats_query}1"))?
        .into_iter()
        .next()
        .ok_or("invalid")?;
    // Une réponse HTTP récente peut contenir un échantillon d'une minute figé.
    let created = string(&latest["created"])?
        .parse::<jiff::Timestamp>()
        .map_err(|_| "invalid")?
        .as_second();
    if !(-30..=180).contains(&ctx.now().saturating_sub(created)) {
        return Err("unavailable");
    }
    let stats = parse(&latest["stats"])?;
    let [cpu, ram] = owners;
    let mut data = json!({});
    if cpu || ram {
        let info = parse(&system["info"])?;
        if cpu {
            data["cpu"] = json!(number(&info["cpu"])?.round_ties_even() as i64);
            if let Some(t) = temperature(&stats) {
                data["temp"] = json!(t.round_ties_even() as i64);
                data["_tempAt"] = json!(created);
            }
        }
        if ram {
            let total = number(&stats["m"])?;
            let used = number(&stats["mu"])?;
            data["ram"] = json!(number(&info["mp"])?.round_ties_even() as i64);
            data["total"] = json!(total);
            data["used"] = json!(used);
            data["free"] = json!((total - used).max(0.));
        }
    }
    let result =
        json!({"system":data,"owners":owners,"query":query,"stats":stats,"created":created});
    ctx.cache_put("system_sample", result.clone(), 2);
    Ok(result)
}

pub(super) fn system(ctx: &Context) -> Result<Value> {
    if ctx.monitoring() {
        // Hors Linux, pas de source procfs. Le moteur marque les deux cadrans
        // indisponibles, sans simuler une panne HTTP ni produire de mesure.
        if !cfg!(target_os = "linux") {
            return Ok(json!({"system":{}}));
        }
        return crate::monitoring::linux::system(ctx, std::path::Path::new("/"), ctx.now());
    }
    Ok(json!({"system":sample(ctx)?["system"]}))
}

pub fn sample(ctx: &Context) -> Result<Value> {
    if !ctx.owns("system", "cpu") {
        return current(ctx);
    }
    // L'historique thermique est facultatif et indépendant du relevé de stockage.
    let _guard = ctx.thermal.lock().map_err(|_| "unavailable")?;
    let mut result = current(ctx)?;
    let created = result["created"].as_i64().ok_or("invalid")?;
    let query = string(&result["query"])?;
    let key = format!("system_sample:history:{query}:{created}");
    if let Some(points) = ctx.cache_get(&key) {
        result["system"]["temperatures"] = points;
        return Ok(result);
    }
    let now = ctx.now();
    let mut points = BTreeMap::new();
    if let Some(prior) = ctx.previous("cadrans.json")
        && let Ok(old) = rows(&prior["system"]["temperatures"])
    {
        for row in old {
            if let (Some(t), Some(v)) = (row[0].as_i64(), row[1].as_f64())
                && v > 0.
                && v < 130.
                && (now - 14400..=now).contains(&t)
            {
                points.insert(t, v);
            }
        }
    }
    let history = if points.keys().next_back().is_none_or(|t| *t < created - 75) {
        stats_window(
            ctx,
            &format!("{query}%20%26%26%20type%3D%221m%22&sort=-created&perPage=240&fields=created,stats.t.coretemp_package_id_0"),
        )
        .unwrap_or_default()
    } else {
        Vec::new()
    };
    for row in history {
        if let Some(time) = row["created"]
            .as_str()
            .and_then(|s| s.parse::<jiff::Timestamp>().ok())
            && (now - 14400..=now).contains(&time.as_second())
            && let Ok(v) = parse(&row["stats"])
            && let Some(temp) = temperature(&v)
        {
            points.insert(time.as_second(), (temp * 10.).round() / 10.);
        }
    }
    if created <= now
        && let Some(temp) = temperature(&result["stats"])
    {
        points.insert(created, (temp * 10.).round() / 10.);
    }
    let series = json!(points.into_iter().collect::<Vec<_>>());
    ctx.cache_put(&key, series.clone(), 2);
    result["system"]["temperatures"] = series;
    Ok(result)
}
#[test]
fn volumes_do_not_wait_for_thermal_history() {
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;
    let (started, waiting) = mpsc::channel();
    let (resume, stop) = mpsc::channel();
    let stop = Mutex::new(stop);
    let mut ctx = Context::mock(1, move |_, path| {
        let data = if path.contains("auth-with") {
            json!({"token":"test"})
        } else if path.contains("systems/") {
            json!({"page":1,"perPage":100,"totalPages":1,"totalItems":1,
                "items":[{"id":"test","status":"up","info":{"cpu":25,"mp":45}}]})
        } else if path.contains("perPage=240") {
            started.send(()).unwrap();
            stop.lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            return Err("timeout");
        } else {
            json!({"items":[{"created":"1970-01-01T00:00:01Z","stats":{"m":16,"mu":6,"efs":{"RAID6":{"du":3,"d":16}}}}]})
        };
        Ok(data.to_string().into_bytes())
    });
    ctx.active = Some(std::sync::Arc::new(
        ["storage".to_string(), "cpu".to_string()].into(),
    ));
    std::thread::scope(|s| {
        let system = s.spawn(|| sample(&ctx));
        waiting.recv_timeout(Duration::from_secs(1)).unwrap();
        let (done, storage) = mpsc::channel();
        let shared = &ctx;
        s.spawn(move || {
            let _ = done.send(super::volumes::read(shared));
        });
        let v = storage.recv_timeout(Duration::from_secs(1));
        resume.send(()).unwrap();
        assert_eq!(v.unwrap().unwrap()["storage"]["data"]["free"], 13.0);
        assert_eq!(system.join().unwrap().unwrap()["system"]["cpu"], 25);
    });
}

#[test]
fn shared_sample() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let ctx = Context::mock(1, move |_, path| {
        counter.fetch_add(1, Ordering::Relaxed);
        let d = if path.contains("auth-with") {
            json!({"token":"test"})
        } else if path.contains("systems/") {
            json!({"page":1,"perPage":100,"totalPages":1,"totalItems":1,
                "items":[{"id":"test","status":"up","info":{"cpu":25,"mp":45}}]})
        } else {
            json!({"items":[{"stats":{"m":16,"mu":6,"t":{"coretemp_package_id_0":36}},"created":"1970-01-01T00:00:01Z"}]})
        };
        Ok(d.to_string().into_bytes())
    });
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| assert_eq!(sample(&ctx).unwrap()["system"]["temp"], 36));
        }
    });
    assert_eq!(calls.load(Ordering::Relaxed), 4);
}

#[test]
fn stale_sample_is_not_published_as_live() {
    let ctx = Context::mock(4000, |_, path| {
        let data = if path.contains("auth-with") {
            json!({"token":"test"})
        } else if path.contains("systems/") {
            json!({"page":1,"perPage":100,"totalPages":1,"totalItems":1,
                "items":[{"id":"test","status":"up","info":{"cpu":25,"mp":45}}]})
        } else {
            json!({"items":[{"created":"1970-01-01T00:00:01Z","stats":{"m":16,"mu":6}}]})
        };
        Ok(data.to_string().into_bytes())
    });
    assert_eq!(sample(&ctx), Err("unavailable"));
    assert!(ctx.cache_get("system_sample").is_none());
}

#[test]
fn shared_failure_does_not_repeat_network_deadline() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let ctx = Context::mock(100, move |_, path| {
        if path.contains("auth-with") {
            return Ok(br#"{"token":"test"}"#.to_vec());
        }
        count.fetch_add(1, Ordering::Relaxed);
        Err("timeout")
    });
    std::thread::scope(|s| {
        s.spawn(|| assert!(current(&ctx).is_err()));
        s.spawn(|| assert!(current(&ctx).is_err()));
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(ctx.cache_get("system_sample").is_none());
}
#[test]
fn thermal_history_matches_chart_gaps() {
    for gap in [5, 15, 30, 60, 75, 76, 119, 120, 121, 300, 900, 1800] {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Context::mock(4000, |_, path| {
            if path.contains("auth-with") {
                return Ok(br#"{"token":"test"}"#.to_vec());
            }
            assert!(path.contains("perPage=240"));
            Ok(br#"{"items":[{"created":"1970-01-01T01:05:40Z","stats":{"t":{"coretemp_package_id_0":35}}}]}"#.to_vec())
        });
        ctx.output = dir.path().to_owned();
        std::fs::write(
            dir.path().join("cadrans.json"),
            json!({"system":{"temperatures":[[4000-gap,30]]}}).to_string(),
        )
        .unwrap();
        ctx.cache_put("system_sample",json!({"created":4000,"query":"test","system":{},"stats":{"t":{"coretemp_package_id_0":36}}}),2);
        let sample = sample(&ctx).unwrap();
        assert_eq!(
            sample["system"]["temperatures"].as_array().unwrap().len(),
            if gap > 75 { 3 } else { 2 },
            "intervalle {gap}"
        );
    }
}
