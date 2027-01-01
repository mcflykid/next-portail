use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("myelectricaldata", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("myelectricaldata")
}

use crate::{date, int, rows, string};
use jiff::ToSpan;
use std::collections::BTreeMap;

fn fetch(ctx: &Context, path: &str) -> Result<Value> {
    let mut d = ctx.api("myelectricaldata", &format!("/api/{path}"))?;
    if d["success"] != true {
        return Err("unavailable");
    }
    Ok(d["data"].take())
}
pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    let data = fetch(ctx, "pdl")?;
    let active: Vec<_> = rows(&data)?
        .iter()
        .filter(|p| p["is_active"] == true && p["has_consumption"] == true)
        .collect();
    let [point] = active.as_slice() else {
        return Err("invalid");
    };
    let id = string(&point["usage_point_id"])?;
    if !id.bytes().all(|c| c.is_ascii_digit()) {
        return Err("invalid");
    }
    let today = date(ctx.now())?;
    let start = today.checked_sub(24.days()).map_err(|_| "invalid")?;
    let d = fetch(
        ctx,
        &format!("enedis/consumption/daily/{id}?start={start}&end={today}&use_cache=true"),
    )?;
    let series = &d["grandeur"][0];
    if series["unite"] != "Wh" {
        return Err("invalid");
    }
    let mut points = BTreeMap::new();
    for p in rows(&series["points"])? {
        let day = crate::parse_day(string(&p["d"])?).map_err(|_| "invalid")?;
        if (start..today).contains(&day) && points.insert(day, int(&p["v"])?).is_some() {
            return Err("invalid");
        }
    }
    let end = *points.keys().next_back().ok_or("invalid")?;
    let mut days = Vec::new();
    for i in (0..14).rev() {
        let day = end.checked_sub(i.days()).map_err(|_| "invalid")?;
        days.push(*points.get(&day).filter(|n| **n >= 0).ok_or("invalid")?);
    }
    let previous = days[..7]
        .iter()
        .copied()
        .try_fold(0i64, i64::checked_add)
        .ok_or("invalid")?;
    Ok(json!({"myelectricaldata":{"days":&days[7..],"previous":previous,"end":end.to_string()}}))
}
#[cfg(test)]
fn december_25() -> i64 {
    crate::config::timezone()
        .to_timestamp(jiff::civil::date(2026, 12, 25).at(12, 0, 0, 0))
        .unwrap()
        .as_second()
}

#[test]
fn duplicate_day_is_not_a_valid_week() {
    for duplicate in [1, 999] {
        let ctx = Context::mock(december_25(), move |_, path| {
            let mut points = (1..=14)
                .map(|i| json!({"d":format!("2026-12-{i:02}"),"v":i}))
                .collect::<Vec<_>>();
            points.push(json!({"d":"2026-12-01","v":duplicate}));
            let data = if path == "/api/pdl" {
                json!([{"is_active":true,"has_consumption":true,"usage_point_id":"123"}])
            } else {
                json!({"grandeur":[{"unite":"Wh","points":points}]})
            };
            Ok(json!({"success":true,"data":data}).to_string().into_bytes())
        });
        assert!(read(&ctx, "").is_err());
    }
}

#[test]
fn two_weeks() {
    for n in [13, 14] {
        let ctx = Context::mock(december_25(), move |_, path| {
            let d = if path == "/api/pdl" {
                json!([{"is_active":true,"has_consumption":true,"usage_point_id":"123"}])
            } else {
                json!({"grandeur":[{"unite":"Wh","points":(1..=n).map(|i|json!({"d":format!("2026-12-{i:02}"),"v":i})).collect::<Vec<_>>()}]})
            };
            Ok(json!({"success":true,"data":d}).to_string().into_bytes())
        });
        let d = read(&ctx, "");
        if n == 13 {
            assert!(d.is_err())
        } else {
            assert_eq!(d.unwrap()["myelectricaldata"]["previous"], 28)
        }
    }
}

#[test]
fn fourteen_complete_days_must_all_belong_to_the_requested_interval() {
    // Le 25 décembre à midi local. La première date admise est le 1er.
    for (oldest, accepted) in [
        ("2026-11-30", false),
        ("2026-12-01", true),
        ("2026-12-11", true),
    ] {
        let start = crate::parse_day(oldest).unwrap();
        let ctx = Context::mock(december_25(), move |_, path| {
            let data = if path == "/api/pdl" {
                json!([{"is_active":true,"has_consumption":true,"usage_point_id":"123"}])
            } else {
                assert!(path.contains("start=2026-12-01&end=2026-12-25"));
                let mut points = (0..14)
                    .map(|i| json!({"d":start.checked_add(i.days()).unwrap().to_string(),"v":i}))
                    .collect::<Vec<_>>();
                for day in ["2026-12-25", "2026-12-26"] {
                    points.push(json!({"d":day,"v":9999}));
                }
                json!({"grandeur":[{"unite":"Wh","points":points}]})
            };
            Ok(json!({"success":true,"data":data}).to_string().into_bytes())
        });
        let result = read(&ctx, "");
        assert_eq!(result.is_ok(), accepted, "{oldest}");
        if accepted {
            let data = &result.unwrap()["myelectricaldata"];
            assert_eq!(data["previous"], 21);
            assert_eq!(data["days"], json!([7, 8, 9, 10, 11, 12, 13]));
        }
    }
}
