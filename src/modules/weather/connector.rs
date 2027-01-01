use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("weather", 900)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("weather")
}

use crate::{date, int, rows};
fn measure(v: &Value, min: f64, max: f64) -> Result<i64> {
    v.as_f64()
        .filter(|n| (min..=max).contains(n))
        .map(|n| n.round_ties_even() as i64)
        .ok_or("invalid")
}
pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    let d = ctx.api("weather", "/")?;
    let now = ctx.now();
    let c = &d["current"];
    let t = int(&c["time"])?;
    if !(now - 3600..=now + 900).contains(&t) {
        return Err("invalid");
    }
    let daily = &d["daily"];
    let today = date(now)?;
    let i = rows(&daily["time"])?
        .iter()
        .position(|v| int(v).and_then(date) == Ok(today))
        .ok_or("invalid")?;
    let mut sun = serde_json::Map::new();
    for (j, stamp) in rows(&daily["time"])?.iter().enumerate() {
        if let (Ok(day), Some(rise), Some(set)) = (
            int(stamp).and_then(date),
            daily["sunrise"][j].as_i64(),
            daily["sunset"][j].as_i64(),
        ) && rise < set
            && date(rise) == Ok(day)
            && date(set) == Ok(day)
        {
            sun.insert(day.to_string(), json!([rise, set]));
        }
    }
    let celebration = (!ctx.simulated())
        .then(|| ctx.env("WEATHER_DAYS").ok())
        .flatten()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|m| {
            m[today.strftime("%m-%d").to_string()]
                .as_str()
                .filter(|s| s.chars().count() <= 64)
                .map(str::to_owned)
        });
    let h = &d["hourly"];
    let mut hours = Vec::new();
    let mut previous = None;
    for (j, time) in rows(&h["time"])?.iter().enumerate() {
        let time = int(time)?;
        if previous.replace(time).is_some_and(|last| last >= time) {
            return Err("invalid");
        }
        if time <= now {
            continue;
        }
        hours.push(
            json!({"time":time,"temp":measure(&h["temperature_2m"][j],-80.,65.)?,
    "code":measure(&h["weather_code"][j],0.,99.)?,"day":measure(&h["is_day"][j],0.,1.)?==1,
    "rain":measure(&h["precipitation_probability"][j],0.,100.)?}),
        );
        if hours.len() == 24 {
            break;
        }
    }
    if hours.len() != 24 {
        return Err("invalid");
    }
    Ok(
        json!({"weather":{"celebration":celebration,"date":today.to_string(),"sun":sun,"temp":measure(&c["temperature_2m"],-80.,65.)?,
    "code":measure(&c["weather_code"],0.,99.)?,"day":measure(&c["is_day"],0.,1.)?==1,
    "feels":measure(&c["apparent_temperature"],-100.,90.)?,"time":t,"updated":now,
    "high":measure(&daily["temperature_2m_max"][i],-80.,65.)?,
    "low":measure(&daily["temperature_2m_min"][i],-80.,65.)?,"hours":hours}}),
    )
}
#[test]
fn old_weather() {
    let ctx = Context::mock(4000, |_, _| Ok(br#"{"current":{"time":100}}"#.to_vec()));
    assert!(read(&ctx, "").is_err());
}

#[test]
fn hourly_unix_order_across_paris_clock_changes() {
    for date in ["2026-03-28T22:00:00Z", "2026-10-24T22:00:00Z"] {
        let now = date.parse::<jiff::Timestamp>().unwrap().as_second();
        for change in [0, 1, 2] {
            let mut times = (1..=24).map(|h| now + h * 3600).collect::<Vec<_>>();
            if change == 1 {
                times[2] = times[1];
            }
            if change == 2 {
                times.swap(1, 2);
            }
            let ctx = Context::mock(now, move |_, _| {
                let values = vec![1; 24];
                Ok(json!({"current":{"time":now,"temperature_2m":1,"weather_code":1,"is_day":1,"apparent_temperature":1},
                "daily":{"time":[now],"temperature_2m_max":[2],"temperature_2m_min":[0]},
                "hourly":{"time":times,"temperature_2m":values,"weather_code":values,"is_day":values,"precipitation_probability":values}}).to_string().into_bytes())
            });
            assert_eq!(read(&ctx, "weather").is_ok(), change == 0);
        }
    }
}
