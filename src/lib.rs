use serde_json::Value;
pub mod appdata;
pub mod cache;
pub mod catalog;
mod comparisons;
pub mod config;
mod context;
mod dispatch;
pub mod engine;
mod files;
pub mod journal;
mod monitoring;
pub mod monitoring_history;
mod notifications;
mod origins;
mod personal_art;
mod providers;
mod public;
mod publish;
pub mod report;
mod runtime;
pub mod settings;
mod sheets;
mod smart_wire;
pub mod state;
pub use context::Context;
#[path = "modules/services.rs"]
mod services;
pub mod modules {
    use super::*;
    pub type Reader = fn(&Context, &str) -> Result<Value>;
    pub struct Plugin {
        pub id: &'static str,
        pub sources: &'static [(&'static str, u64)],
        pub read: Reader,
        pub active: fn(&Context, &str) -> bool,
    }
    pub mod art;
    pub(crate) mod export;
    mod incidents;
    #[cfg(test)]
    mod media_tests;
    mod metrics;
    mod status;
    mod volumes;
    include!(concat!(env!("OUT_DIR"), "/registry.rs"));
}
pub type Result<T> = std::result::Result<T, &'static str>;

pub fn number(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
        .ok_or("invalid")
}
pub fn int(value: &Value) -> Result<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .ok_or("invalid")
}
pub fn string(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("invalid")
}
pub fn rows(value: &Value) -> Result<&[Value]> {
    value.as_array().map(Vec::as_slice).ok_or("invalid")
}
pub fn date(stamp: i64) -> Result<jiff::civil::Date> {
    date_in(stamp, &config::timezone())
}

fn date_in(stamp: i64, zone: &jiff::tz::TimeZone) -> Result<jiff::civil::Date> {
    let timestamp = jiff::Timestamp::from_second(stamp).map_err(|_| "invalid")?;
    Ok(zone.to_datetime(timestamp).date())
}

fn day_start_in(day: jiff::civil::Date, zone: &jiff::tz::TimeZone) -> Result<i64> {
    let midnight = zone.to_ambiguous_timestamp(day.at(0, 0, 0, 0));
    // Un saut peut commencer la veille ou englober une date entière. La
    // transition suivante donne la première seconde réellement disponible.
    let early = midnight.earlier().map_err(|_| "invalid date")?;
    if matches!(midnight.offset(), jiff::tz::AmbiguousOffset::Gap { .. }) {
        return zone
            .following(early)
            .next()
            .map(|t| t.timestamp().as_second())
            .ok_or("invalid date");
    }
    Ok(early.as_second())
}

pub(crate) fn civil_day(
    stamp: i64,
    zone: &jiff::tz::TimeZone,
) -> Result<(jiff::civil::Date, i64, i64)> {
    let day = date_in(stamp, zone)?;
    let next = day.tomorrow().map_err(|_| "invalid date")?;
    Ok((day, day_start_in(day, zone)?, day_start_in(next, zone)?))
}

// Une date d’API doit désigner un seul jour, sans suffixe horaire ni zone.
pub(crate) fn parse_day(text: &str) -> Result<jiff::civil::Date> {
    let day = text
        .parse::<jiff::civil::Date>()
        .map_err(|_| "invalid date")?;
    (text.len() == 10 && day.to_string() == text)
        .then_some(day)
        .ok_or("invalid date")
}

#[test]
fn rejects_partial_days_and_out_of_range_times() {
    assert!(parse_day("2024-02-29").is_ok());
    for day in ["2025-02-29", "2024-02-29T10:00:00", "2024-02", "20240229"] {
        assert!(parse_day(day).is_err());
    }
    for stamp in [i64::MIN, i64::MAX] {
        assert!(date(stamp).is_err());
    }
}
