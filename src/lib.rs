use serde_json::Value;
pub mod cache;
pub mod catalog;
pub mod config;
mod context;
pub mod engine;
mod files;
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
pub fn date(stamp: i64) -> Result<chrono::NaiveDate> {
    chrono::DateTime::from_timestamp(stamp, 0)
        .map(|d| d.with_timezone(&config::timezone()).date_naive())
        .ok_or("invalid")
}
