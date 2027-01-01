use crate::{Context, Result};
use serde_json::Value;
pub const SOURCES: &[(&str, u64)] = &[("system", 5)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("cpu")
}
pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    super::metrics::system(ctx)
}
