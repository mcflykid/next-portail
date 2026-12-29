use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("downloads", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("c411")
}

pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    let mut payload = ctx.api("seedbox", "/api/v2/torrents/info")?;
    let torrents = payload.as_array_mut().ok_or("invalid")?;
    torrents.sort_by_key(|t| t["added_on"].as_i64().unwrap_or_default());
    let mut waiting = 0;
    let mut outgoing = 0u64;
    let mut downloads = Vec::new();
    let mut uploads = Vec::new();
    for row in torrents {
        if let Some(speed) = row["upspeed"].as_u64().filter(|v| *v > 0) {
            outgoing = outgoing.checked_add(speed).ok_or("invalid")?;
            uploads.push(json!({"speed":speed}));
        }
        let state = crate::string(&row["state"])?;
        match state {
            "queuedDL" => {
                waiting += 1;
                continue;
            }
            "downloading" | "forcedDL" | "metaDL" | "forcedMetaDL" | "stalledDL" => {}
            _ => continue,
        }
        let progress = row["progress"].as_f64().filter(|n| (0.0..=1.0).contains(n));
        let amount_left = row["amount_left"].as_u64();
        let percent = progress.map(|n| {
            let rounded = (100.0 * n).round() as u8;
            if amount_left.is_some_and(|left| left > 0) || n < 1.0 {
                rounded.min(99)
            } else {
                rounded
            }
        });
        downloads.push(json!({
            "left": amount_left,
            "size": row["size"].as_u64(),
            "stalled": state == "stalledDL",
            "percent": percent,
            "speed": row["dlspeed"].as_u64().unwrap_or_default(),
            "eta": row["eta"].as_u64().filter(|t| *t < 8640000)
        }));
    }
    Ok(json!({"outgoing":outgoing,"downloads":downloads,"uploads":uploads,"waiting":waiting}))
}
#[test]
fn transfer_order_and_privacy() {
    let ctx = Context::mock(1, |_, _| {
        Ok(br#"[
            {"state":"downloading","added_on":2,"progress":0.29,"upspeed":8,"name":"private"},
            {"state":"queuedDL"},
            {"state":"uploading","upspeed":5,"name":"private"},
            {"state":"downloading","added_on":3,"progress":0.995,"amount_left":1},
            {"state":"downloading","added_on":4,"progress":1.0,"amount_left":1},
            {"state":"downloading","added_on":5,"progress":1.0,"amount_left":0},
            {"state":"stalledDL","eta":8640000}
        ]"#
        .to_vec())
    });
    let d = read(&ctx, "downloads").unwrap();
    assert_eq!(d["waiting"], 1);
    assert_eq!(d["outgoing"], 13);
    assert_eq!(d["uploads"].as_array().unwrap().len(), 2);
    assert_eq!(d["downloads"][0]["stalled"], true);
    assert!(d["downloads"][0]["eta"].is_null());
    assert_eq!(d["downloads"][1]["percent"], 29);
    assert_eq!(d["downloads"][2]["percent"], 99);
    assert_eq!(d["downloads"][3]["percent"], 99);
    assert_eq!(d["downloads"][4]["percent"], 100);
    assert!(!d.to_string().contains("private"));
}
