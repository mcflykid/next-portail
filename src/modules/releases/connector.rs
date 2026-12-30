use jiff::ToSpan;

use serde_json::{Value, json};

use super::art;
use crate::{Context, Result};

pub const SOURCES: &[(&str, u64)] = &[("releases", 60)];

pub fn active(ctx: &Context, _source: &str) -> bool {
    ctx.enabled("releases")
        && ["radarr", "sonarr"]
            .iter()
            .any(|id| ctx.poster_available(id))
}

fn iso_date(value: &Value) -> Option<String> {
    value
        .as_str()?
        .get(..10)
        .filter(|s| crate::parse_day(s).is_ok())
        .map(str::to_owned)
}

// Le calendrier et les demandes lisent les mêmes affiches. Un délai dépassé
// chez l’un ne doit pas masquer un refus explicite chez l’autre.
pub(crate) const PROVIDERS: [&str; 2] = ["radarr", "sonarr"];

/// Par fournisseur, vrai pour un refus, faux pour une réponse vérifiée.
/// Une panne ne permet ni de lever un refus ni d’en conclure un nouveau.
pub(crate) type Denials = [Option<bool>; 2];

pub fn read(ctx: &Context, _source: &str) -> Result<Value> {
    let today = crate::date(ctx.now())?;
    let end = today.checked_add(7.days()).map_err(|_| "invalid clock")?;
    let path = format!("/api/v3/calendar?start={today}&end={end}&includeSeries=true");
    let responses = PROVIDERS.map(|app| {
        ctx.poster_available(app)
            .then(|| ctx.api(app, &path))
            .transpose()
    });
    let denied = responses.each_ref().map(|r| match r {
        Err("auth") => Some(true),
        Ok(Some(rows)) if rows.is_array() => Some(false),
        _ => None,
    });
    let _ = ctx.calendar_denials.set(denied);
    if denied.contains(&Some(true)) {
        return Err("auth");
    }
    let mut items = Vec::new();
    for (app, response) in PROVIDERS.into_iter().zip(responses) {
        let Some(response) = response? else { continue };
        let series = app == "sonarr";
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
