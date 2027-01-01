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
    week(&points, today, ctx.monitoring())
}

fn week(points: &BTreeMap<jiff::civil::Date,i64>, today:jiff::civil::Date, managed:bool) -> Result<Value> {
    // Une absence hier ne doit pas décaler toute la semaine vers le passé.
    let end = if managed {
        today.checked_sub(1.days()).map_err(|_| "invalid")?
    } else {
        *points.keys().next_back().ok_or("invalid")?
    };
    let mut days = Vec::with_capacity(14);
    for i in (0..14).rev() {
        let day = end.checked_sub(i.days()).map_err(|_| "invalid")?;
        let value=points.get(&day).copied();
        if value.is_some_and(|n| n<0) || (!managed && value.is_none()) {
            return Err("invalid");
        }
        days.push(value);
    }
    let sum=|week:&[Option<i64>]| -> Result<Option<i64>> {
        let mut total=0_i64;
        for value in week.iter().flatten() {
            total=total.checked_add(*value).filter(|n| *n <= 9_007_199_254_740_991).ok_or("invalid")?;
        }
        Ok(week.iter().all(Option::is_some).then_some(total))
    };
    let current=&days[7..];
    if current.iter().all(Option::is_none) {return Err("invalid");}
    sum(current)?;
    let previous=sum(&days[..7])?;
    Ok(json!({"myelectricaldata":{"days":current,"previous":previous,"end":end.to_string()}}))
}
#[test]
fn managed_calendar_week_never_shifts_or_fills_a_gap() {
    let today = date(december_25()).unwrap();
    let mut points=BTreeMap::new();
    for i in 0..=14 {
        points.insert(today.checked_sub(i.days()).unwrap(),i as i64);
    }
    let yesterday=today.checked_sub(1.days()).unwrap();
    let fourth=today.checked_sub(4.days()).unwrap();
    points.remove(&yesterday);
    points.remove(&fourth);
    let sample=week(&points,today,true).unwrap();
    assert_eq!(sample["myelectricaldata"],json!({"days":[7,6,5,null,3,2,null],"end":"2026-12-24","previous":77}));
    points.insert(yesterday,0);
    points.insert(fourth,0);
    points.remove(&today.checked_sub(8.days()).unwrap());
    assert_eq!(week(&points,today,true).unwrap()["myelectricaldata"],
        json!({"days":[7,6,5,0,3,2,0],"end":"2026-12-24","previous":null}));
    for invalid in [-1,9_007_199_254_740_990,i64::MAX] {
        points.insert(yesterday,invalid);
        assert!(week(&points,today,true).is_err());
    }
    points.retain(|d,_|*d <= today.checked_sub(8.days()).unwrap());
    assert!(week(&points,today,true).is_err());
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
