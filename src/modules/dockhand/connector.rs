use crate::{Context, Result};
use serde_json::{Value, json};
pub const SOURCES: &[(&str, u64)] = &[("services", 5), ("docker_updates", 900)];
pub fn active(ctx: &Context, _: &str) -> bool {
    ctx.enabled("dockhand")
}

pub fn read(ctx: &Context, source: &str) -> Result<Value> {
    if source == "services" {
        return super::status::services(ctx);
    }
    let stats = ctx.api("dockhand", "/api/dashboard/stats")?;
    let stats = crate::rows(&stats)?;
    if stats.is_empty() {
        return Err("invalid");
    }
    let mut count = 0u64;
    for entry in stats {
        count = count
            .checked_add(
                crate::int(&entry["containers"]["pendingUpdates"])?
                    .try_into()
                    .map_err(|_| "invalid")?,
            )
            .ok_or("invalid")?;
    }
    Ok(json!({"docker_updates":count}))
}
#[test]
fn pending() {
    let ctx = Context::mock(1, |_, _| {
        Ok(
            br#"[{"containers":{"pendingUpdates":2}},{"containers":{"pendingUpdates":1}}]"#
                .to_vec(),
        )
    });
    assert_eq!(read(&ctx, "docker_updates").unwrap()["docker_updates"], 3);
}
