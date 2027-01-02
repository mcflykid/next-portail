use serde_json::{Map, Value, json};

use crate::{Context, Result};

pub const SOURCES: &[(&str, u64)] = &[("tautulli", 300)];

pub fn active(ctx: &Context, _source: &str) -> bool {
    ctx.enabled("tautulli")
}

fn daily_counts(data: &Value) -> Result<Map<String, Value>> {
    let dates = data["categories"]
        .as_array()
        .ok_or("invalid Tautulli dates")?;
    let series = data["series"].as_array().ok_or("invalid Tautulli series")?;
    if series.is_empty() {
        return Err("Tautulli history unavailable");
    }
    if dates.is_empty() || dates.len() > 366 {
        return Err("invalid Tautulli dates");
    }
    // Les versions récentes ajoutent la somme des catégories à ces mêmes catégories.
    let mut declared = None;
    let mut rows = Vec::with_capacity(series.len());
    for item in series {
        let row = item["data"].as_array().ok_or("invalid Tautulli values")?;
        if row.len() != dates.len() {
            return Err("invalid Tautulli values");
        }
        if item["name"] == "Total" {
            if declared.replace(row).is_some() {
                return Err("duplicate Tautulli total");
            }
        } else {
            rows.push(row);
        }
    }
    let mut totals = Map::new();
    for (index, date) in dates.iter().enumerate() {
        let day = date.as_str().ok_or("invalid Tautulli date")?;
        let parsed = crate::parse_day(day).map_err(|_| "invalid Tautulli date")?;
        let mut total = 0u64;
        for row in &rows {
            let count = row[index].as_u64().ok_or("invalid Tautulli count")?;
            total = total.checked_add(count).ok_or("Tautulli count overflow")?;
        }
        if let Some(row) = declared {
            let count = row[index].as_u64().ok_or("invalid Tautulli count")?;
            if !rows.is_empty() && count != total {
                return Err("inconsistent Tautulli total");
            }
            total = count;
        }
        if totals.insert(parsed.to_string(), json!(total)).is_some() {
            return Err("duplicate Tautulli date");
        }
    }
    Ok(totals)
}

pub fn read(ctx: &Context, _source: &str) -> Result<Value> {
    let data = ctx.api(
        "tautulli",
        "/api/v2?cmd=get_plays_by_date&time_range=366&y_axis=plays",
    )?;
    if data["response"]["result"].as_str() != Some("success") {
        return Err("Tautulli history unavailable");
    }
    Ok(json!({"tautulli":daily_counts(&data["response"]["data"])?}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plays_once_with_or_without_the_total_series() {
        for series in [
            json!([{"name":"TV","data":[2,0]}, {"name":"Movies","data":[3,0]},
                   {"name":"Total","data":[5,0]}]),
            json!([{"name":"Movies","data":[3,0]}, {"name":"TV","data":[2,0]}]),
            json!([{"name":"Total","data":[5,0]}]),
        ] {
            let ctx = Context::mock(1, move |service, path| {
                assert_eq!(service, "tautulli");
                assert_eq!(
                    path,
                    "/api/v2?cmd=get_plays_by_date&time_range=366&y_axis=plays"
                );
                Ok(json!({"response":{"result":"success","data":{
                    "categories":["2026-12-30","2026-12-31"],"series":series
                }}})
                .to_string()
                .into_bytes())
            });
            assert_eq!(
                read(&ctx, "tautulli").unwrap(),
                json!({"tautulli":{"2026-12-30":5,"2026-12-31":0}})
            );
        }
    }

    #[test]
    fn a_calendar_without_series_has_no_measured_day() {
        let ctx = Context::mock(1, |_, _| {
            Ok(json!({"response":{"result":"success","data":{
                "categories":["2026-12-30","2026-12-31"],"series":[]
            }}})
            .to_string()
            .into_bytes())
        });
        assert!(read(&ctx, "tautulli").is_err());
    }

    #[test]
    fn rejects_inconsistent_and_repeated_totals() {
        for series in [
            json!([{"name":"Total","data":[5]}, {"name":"Movies","data":[3]}]),
            json!([{"name":"Total","data":[0]}, {"name":"Total","data":[0]}]),
            json!([{"name":"Total","data":[-1]}]),
            json!([{"name":"Total","data":[4]}, {"name":"TV","data":[-3]}]),
        ] {
            assert!(daily_counts(&json!({"categories":["2026-12-30"],"series":series})).is_err());
        }
    }

    #[test]
    fn sums_series_per_day_and_normalizes_dates() {
        let data = json!({"categories":["2026-01-02","2026-01-03"],"series":[{"data":[2,1]},{"data":[3,4]}]});
        let totals = daily_counts(&data).unwrap();
        assert_eq!(totals["2026-01-02"], 5);
        assert_eq!(totals["2026-01-03"], 5);
    }

    #[test]
    fn rejects_mismatched_series_length_and_negative_values() {
        assert!(
            daily_counts(&json!({"categories":["2026-01-02"],"series":[{"data":[]}]})).is_err()
        );
        assert!(
            daily_counts(&json!({"categories":["2026-01-02"],"series":[{"data":[-1]}]})).is_err()
        );
    }
}

#[test]
fn rejects_duplicate_normalized_dates() {
    assert!(
        daily_counts(&json!({"categories":["2026-01-02","2026-1-2"],"series":[{"data":[1,2]}]}))
            .is_err()
    );
}
