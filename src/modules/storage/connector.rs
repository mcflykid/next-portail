use crate::{Context, Result};
use serde_json::Value;
pub const SOURCES: &[(&str, u64)] = &[("volumes", 15)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("storage")
}
pub fn read(ctx: &Context, _: &str) -> Result<Value> {
    super::volumes::read(ctx)
}
