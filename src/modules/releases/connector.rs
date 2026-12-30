use chrono::{NaiveDate, TimeZone};

use serde_json::{Value, json};

use super::art;
use crate::{Context, Result};

pub const SOURCES: &[(&str, u64)] = &[("releases", 60)];

pub fn active(ctx: &Context, _source: &str) -> bool {
    ctx.enabled("releases") && ["radarr", "sonarr"].iter().any(|id| available(ctx, id))
}
pub(super) fn available(ctx: &Context, id: &str) -> bool {
    let name = id.to_ascii_uppercase();
    ctx.enabled(id)
        && crate::config::ready(ctx, &format!("NEXT_{name}_URL"))
        && crate::config::ready(ctx, &format!("{name}_API"))
}

fn iso_date(value: &Value) -> Option<String> {
    value
        .as_str()?
        .get(..10)
        .filter(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok())
        .map(str::to_owned)
}

pub fn read(ctx: &Context, _source: &str) -> Result<Value> {
    let today = crate::config::timezone()
        .timestamp_opt(ctx.now(), 0)
        .single()
        .ok_or("invalid clock")?
        .date_naive();
    let end = today + chrono::Duration::days(7);
    let mut items = Vec::new();
    for (app, series) in [("sonarr", true), ("radarr", false)] {
        if !available(ctx, app) {
            continue;
        }
        let response = ctx.api(
            app,
            &format!("/api/v3/calendar?start={today}&end={end}&includeSeries=true"),
        )?;
        let rows = response.as_array().ok_or("invalid calendar response")?;
        for item in rows {
            let keys = if series {
                vec!["airDate"]
            } else {
                vec!["inCinemas", "digitalRelease", "physicalRelease"]
            };
            let date = keys
                .iter()
                .filter_map(|key| iso_date(&item[*key]))
                .filter(|date| {
                    date.as_str() >= today.to_string().as_str()
                        && date.as_str() < end.to_string().as_str()
                })
                .min();
            let Some(date) = date else { continue };
            let title = if series {
                item["series"]["title"].as_str().or(item["title"].as_str())
            } else {
                item["title"].as_str()
            }
            .unwrap_or("");
            let id = if series {
                item["seriesId"].as_i64()
            } else {
                item["id"].as_i64()
            };
            let cover = id.and_then(|id| art::poster(ctx, app, &id.to_string()));
            items.push(json!([
                date,
                if series { "Épisode" } else { "Film" },
                title.chars().take(120).collect::<String>(),
                cover
            ]));
        }
    }
    items.sort_by(|a, b| {
        a[0].as_str()
            .cmp(&b[0].as_str())
            .then(a[1].as_str().cmp(&b[1].as_str()))
            .then(a[2].as_str().cmp(&b[2].as_str()))
    });
    Ok(json!({"releases":items}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_valid_iso_day_prefix() {
        assert_eq!(
            iso_date(&json!("2026-12-29T13:00:00Z")),
            Some("2026-12-29".into())
        );
        assert_eq!(iso_date(&json!("2026-99-29")), None);
        assert_eq!(iso_date(&json!(null)), None);
    }
}
