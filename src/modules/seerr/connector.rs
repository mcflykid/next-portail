use serde_json::{Value, json};

use super::art;
use crate::{Context, Result};

pub const SOURCES: &[(&str, u64)] = &[("requests", 15)];

pub fn active(ctx: &Context, _source: &str) -> bool {
    ctx.enabled("seerr")
}

fn media_state(row: &Value) -> Option<i64> {
    let media = row.get("media")?;
    let key = if row.get("is4k").and_then(Value::as_bool) == Some(true) {
        "status4k"
    } else {
        "status"
    };
    media.get(key).and_then(Value::as_i64)
}

fn details(ctx: &Context, row: &Value, cover_budget: &mut usize, cycle: u64) -> Value {
    let media = &row["media"];
    let series = media["mediaType"].as_str() == Some("tv");
    let fallback = if series { "Série" } else { "Film" };
    let title_key = media["tmdbId"]
        .as_i64()
        .map(|id| format!("seerr_title:{}:{id}", if series { "tv" } else { "movie" }));
    let title = title_key
        .as_ref()
        .and_then(|key| ctx.cache_get(key))
        .and_then(|v| v.as_str().map(str::to_owned))
        .or_else(|| {
            media["tmdbId"]
                .as_i64()
                .and_then(|id| {
                    let kind = if series { "tv" } else { "movie" };
                    ctx.api("seerr", &format!("/api/v1/{kind}/{id}"))
                        .ok()
                        .and_then(|v| {
                            v.get(if series { "name" } else { "title" })
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        })
                })
                .inspect(|title| {
                    if title != fallback
                        && let Some(key) = &title_key
                    {
                        ctx.cache_put(key, json!(title), 86_400);
                    }
                })
        })
        .unwrap_or_else(|| fallback.to_owned());
    let status = match media_state(row).unwrap_or_default() {
        5 => "available",
        _ if row["status"].as_i64() == Some(1) => "pending",
        4 => "partial",
        _ => "processing",
    };
    let suffix = if row["is4k"].as_bool() == Some(true) {
        "4k"
    } else {
        ""
    };
    let external = media
        .get(format!("externalServiceId{suffix}"))
        .and_then(Value::as_i64);
    let app = if series { "sonarr" } else { "radarr" };
    let cover = external
        .filter(|_| *cover_budget < 6 * 1024 * 1024)
        .and_then(|id| art::poster(ctx, app, &id.to_string()))
        .filter(|image| {
            *cover_budget += image.len();
            *cover_budget <= 6 * 1024 * 1024
        });
    let transfers = media
        .get(format!("downloadStatus{suffix}"))
        .and_then(Value::as_array);
    let mut sizes = transfers
        .into_iter()
        .flatten()
        .map(|t| Some((t["size"].as_f64()?, t["sizeleft"].as_f64()?)))
        .collect::<Option<Vec<_>>>();
    if let Some(list) = &mut sizes {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
    }
    let percent = if let Some(sizes) = sizes.as_ref().filter(|v| {
        !v.is_empty()
            && v.iter()
                .all(|(size, left)| *size > 0.0 && *left >= 0.0 && *left <= *size)
    }) {
        let total: f64 = sizes.iter().map(|(size, _)| size).sum();
        let left: f64 = sizes.iter().map(|(_, left)| left).sum();
        let percent = (100.0 * (1.0 - left / total)).round() as i64;
        Some(if left > 0.0 { percent.min(99) } else { percent })
    } else {
        None
    };
    let stalled = if status != "available" && percent.is_some_and(|p| p < 100) {
        row["id"]
            .as_i64()
            .map(|id| {
                let key = format!("seerr_progress:{id}");
                let signature = json!(sizes);
                let previous = ctx.cache_get(&key);
                let since = previous
                    .as_ref()
                    .filter(|v| {
                        v["cycle"].as_u64().and_then(|n| n.checked_add(1)) == Some(cycle)
                            && v["signature"] == signature
                    })
                    .and_then(|v| v["since"].as_i64())
                    .unwrap_or_else(|| ctx.now());
                ctx.cache_put(
                    &key,
                    json!({"signature":signature,"since":since,"cycle":cycle}),
                    86_400,
                );
                ctx.now().saturating_sub(since) >= 3600
            })
            .unwrap_or(false)
    } else {
        false
    };
    json!({"title":title.chars().take(140).collect::<String>(),"series":series,"status":status,"cover":cover,"percent":percent,"stalled":stalled})
}

pub fn read(ctx: &Context, _source: &str) -> Result<Value> {
    let mut rows = Vec::new();
    const MAX_PAGES: u32 = 100;
    let mut seen = std::collections::BTreeMap::new();
    let mut expected_pages = None;
    let mut total = None;
    for page in 0..MAX_PAGES {
        let response = ctx.api(
            "seerr",
            &format!("/api/v1/request?take=100&skip={}&sort=added", page * 100),
        )?;
        let batch = response["results"]
            .as_array()
            .ok_or("invalid Seerr response")?;
        let before = seen.len();
        for row in batch {
            let id = row["id"].as_u64().ok_or("catalog")?;
            let status = row["status"]
                .as_u64()
                .filter(|n| (1..=5).contains(n))
                .ok_or("catalog")?;
            let state = (status, media_state(row));
            if let Some(old) = seen.insert(id, state) {
                if old != state {
                    return Err("catalog");
                }
                continue;
            }
            if matches!(status, 1 | 2) {
                rows.push(row.clone());
            }
        }
        let pages = response["pageInfo"]["pages"]
            .as_u64()
            .ok_or("invalid Seerr response")?;
        // Un relevé tronqué ne doit pas écraser le dernier compteur valide.
        let count = response["pageInfo"]
            .get("results")
            .map(|n| n.as_u64().ok_or("catalog"))
            .transpose()?;
        if (page > 0 && seen.len() == before)
            || pages > u64::from(MAX_PAGES)
            || expected_pages.replace(pages).is_some_and(|n| n != pages)
            || total.zip(count).is_some_and(|(a, b)| a != b)
            || (batch.is_empty() && (page > 0 || pages > 1))
            || (pages == 0 && !batch.is_empty())
            || (u64::from(page) + 1 < pages && batch.len() != 100)
            || batch.len() > 100
        {
            return Err("catalog");
        }
        total = count.or(total);
        if u64::from(page) + 1 >= pages && total.is_some_and(|n| n != seen.len() as u64) {
            return Err("catalog");
        }
        if page as u64 + 1 >= pages {
            break;
        }
    }
    let pending = rows
        .iter()
        .filter(|r| media_state(r) != Some(5))
        .collect::<Vec<_>>();
    let mut shown = pending.clone();
    let recent_limit = 8usize.saturating_sub(shown.len());
    shown.extend(
        rows.iter()
            .filter(|r| media_state(r) == Some(5))
            .take(recent_limit),
    );
    let ctx = &ctx.budget(6);
    let mut budget = 0usize;
    // Seul le catalogue complet précédent atteste la continuité d'un
    // transfert. Une demande peut revenir au même pourcentage après une reprise.
    const CYCLE: &str = "seerr_progress:cycle";
    let cycle = ctx
        .cache_get(CYCLE)
        .and_then(|v| v.as_u64()?.checked_add(1))
        .unwrap_or(0);
    let details = shown
        .into_iter()
        .map(|row| details(ctx, row, &mut budget, cycle))
        .collect::<Vec<_>>();
    ctx.cache_put(CYCLE, json!(cycle), 86_400);
    Ok(json!({"requests":[pending.len(),details]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_cover_does_not_override_a_revoked_provider() {
        let mut ctx = Context::mock(1, |_, _| panic!("aucun accès attendu"));
        ctx.poster_ready = |_, key| key != "RADARR_API";
        ctx.capture_poster_scope();
        ctx.poster_ready = |_, _| panic!("inventaire déjà effectué");
        ctx.cache_put("media_poster:radarr:7", json!("retired"), 600);
        ctx.cache_put("media_poster:sonarr:8", json!("current"), 600);
        let mut budget = 0;
        let movie = json!({"media":{"externalServiceId":7}});
        let show = json!({"media":{"externalServiceId":8,"mediaType":"tv"}});
        assert!(details(&ctx, &movie, &mut budget, 0)["cover"].is_null());
        assert_eq!(details(&ctx, &show, &mut budget, 0)["cover"], "current");
    }
    #[test]
    fn rejects_short_page_without_total_before_tail() {
        let ctx = Context::mock(1, |_, path| {
            let start = if path.contains("skip=0&") { 0 } else { 100 };
            let rows = (start..start + 50)
                .map(|id| json!({"id":id,"status":3}))
                .collect::<Vec<_>>();
            Ok(json!({"results":rows,"pageInfo":{"pages":2}})
                .to_string()
                .into_bytes())
        });
        assert_eq!(read(&ctx, "requests"), Err("catalog"));
    }
    #[test]
    fn overlapping_pages_count_each_request_once() {
        let ctx = Context::mock(1, |_, path| {
            let mut rows = vec![json!({"id":11,"status":1,"media":{"status":2}})];
            if path.contains("skip=0&") {
                rows.extend((100..199).map(|id| json!({"id":id,"status":3})));
            } else {
                rows.push(json!({"id":12,"status":3}));
            }
            Ok(json!({"results":rows,"pageInfo":{"pages":2}})
                .to_string()
                .into_bytes())
        });
        let requests = read(&ctx, "requests").unwrap();
        assert_eq!(requests["requests"][0], 1);
        assert_eq!(requests["requests"][1].as_array().unwrap().len(), 1);
    }
    #[test]
    fn incomplete_catalogue_does_not_replace_valid_counts() {
        let ctx = Context::mock(1, |_, _| {
            Ok(br#"{"results":[],"pageInfo":{"pages":101}}"#.to_vec())
        });
        assert_eq!(read(&ctx, "requests"), Err("catalog"));
    }
    #[test]
    fn cached_title_does_not_extend_expiry() {
        let ctx = Context::mock(1, |_, _| Ok(br#"{"title":"Test"}"#.to_vec()));
        let row = json!({"media":{"tmdbId":1}});
        let key = "seerr_title:movie:1";
        assert_eq!(details(&ctx, &row, &mut 0, 0)["title"], "Test");
        let expiry = ctx.cache.expiry(key).unwrap();
        assert_eq!(details(&ctx, &row, &mut 0, 0)["title"], "Test");
        assert_eq!(ctx.cache.expiry(key), Some(expiry));
    }

    #[test]
    fn picks_4k_status_only_for_4k_requests() {
        let row = json!({"is4k":true,"media":{"status":5,"status4k":4}});
        assert_eq!(media_state(&row), Some(4));
        let row = json!({"is4k":false,"media":{"status":5,"status4k":4}});
        assert_eq!(media_state(&row), Some(5));
    }

    #[test]
    fn ignores_rows_without_media_state() {
        assert_eq!(media_state(&json!({"media":{}})), None);
    }

    #[test]
    fn caps_rounded_progress_while_bytes_remain() {
        let ctx = Context::mock(1, |_, _| Err("unexpected"));
        let mut budget = 0;
        let row = json!({
            "media": {"status": 4, "downloadStatus": [{"size": 200, "sizeleft": 1}]}
        });
        assert_eq!(details(&ctx, &row, &mut budget, 0)["percent"], 99);
        let complete = json!({
            "media": {"status": 4, "downloadStatus": [{"size": 200, "sizeleft": 0}]}
        });
        assert_eq!(details(&ctx, &complete, &mut budget, 0)["percent"], 100);
    }
}

#[test]
fn invalid_requests_are_not_zero_counts() {
    for payload in [
        json!({"pageInfo":{"pages":1,"results":"2"},"results":[]}),
        json!({"pageInfo":{"pages":1},"results":[{"id":7}]}),
        json!({"pageInfo":{"pages":1},"results":[{"id":7,"status":"1"}]}),
        json!({"pageInfo":{"pages":1},"results":[{"id":7,"status":99}]}),
        json!({"pageInfo":{"pages":1},"results":[{"id":7,"status":1},{"id":7,"status":3}]}),
    ] {
        let ctx = Context::mock(1, move |_, _| Ok(payload.to_string().into_bytes()));
        assert_eq!(read(&ctx, "requests"), Err("catalog"));
    }
}

#[test]
fn rejects_empty_or_changed_seerr_tail() {
    for tail in [
        r#"{"pageInfo":{"pages":2},"results":[]}"#,
        r#"{"pageInfo":{"pages":1},"results":[{"id":2,"status":3}]}"#,
    ] {
        let ctx = Context::mock(1, move |_, path| {
            Ok(if path.contains("skip=0&") {
                let rows = (1..=100)
                    .map(|id| json!({"id":id,"status":3}))
                    .collect::<Vec<_>>();
                json!({"pageInfo":{"pages":2},"results":rows})
                    .to_string()
                    .into_bytes()
            } else {
                tail.as_bytes().to_vec()
            })
        });
        assert_eq!(read(&ctx, "requests"), Err("catalog"));
    }
}

#[test]
fn rejects_stalled_page_without_declared_total() {
    let ctx = Context::mock(1, |_, _| {
        let rows = (1..=100)
            .map(|id| json!({"id":id,"status":3}))
            .collect::<Vec<_>>();
        Ok(json!({"results":rows,"pageInfo":{"pages":2}})
            .to_string()
            .into_bytes())
    });
    assert_eq!(read(&ctx, "requests"), Err("catalog"));
}

#[test]
fn unchanged_transfers_have_to_remain_under_observation() {
    let transfer = |id| json!({"id":id,"status":2,"media":{"status":3,"downloadStatus":[{"size":100,"sizeleft":40}]}});
    let active = transfer(8);
    let mut finished = active.clone();
    finished["media"]["downloadStatus"][0]["sizeleft"] = json!(0);
    for transition in [
        Some(finished),
        Some(json!({"id":8,"status":2,"media":{"status":3}})),
        None,
    ] {
        let base = Context::mock(1, |_, _| panic!("hors banc"));
        let capture = |now, row: Option<Value>| {
            let entries: Vec<_> = row.into_iter().chain([transfer(80)]).collect();
            let mut ctx = Context::mock(now, move |service, path| {
                assert_eq!(service, "seerr");
                assert!(path.starts_with("/api/v1/request?"));
                Ok(
                    json!({"results":entries,"pageInfo":{"pages":1,"results":entries.len()}})
                        .to_string()
                        .into_bytes(),
                )
            });
            ctx.cache = base.cache.clone();
            read(&ctx, "requests").unwrap()["requests"][1].clone()
        };
        assert_eq!(capture(10, Some(active.clone()))[0]["stalled"], false);
        capture(3500, transition);
        let resumed = capture(3650, Some(active.clone()));
        assert_eq!(resumed[0]["percent"], 60);
        assert_eq!(
            resumed[0]["stalled"], false,
            "la reprise démarre sa propre observation"
        );
        assert_eq!(resumed[1]["stalled"], true, "la demande 80 reste bloquée");
        assert_eq!(capture(7250, Some(active.clone()))[0]["stalled"], true);
    }
}

#[test]
fn stalled_progress_recovers_with_cached_cover() {
    let first = Context::mock(10, |_, _| Ok(vec![255, 216, 255, 1]));
    let mut row = json!({"id":8,"media":{"status":3,"externalServiceId":9,"downloadStatus":[{"size":100,"sizeleft":40}]}});
    let d = details(&first, &row, &mut 0, 0);
    assert!(d["cover"].is_string());
    assert_eq!(d["stalled"], false);
    let mut next = Context::mock(3610, |_, _| Err("offline"));
    next.cache = first.cache.clone();
    let stalled = details(&next, &row, &mut 0, 1);
    assert_eq!(stalled["cover"], d["cover"]);
    assert_eq!(stalled["stalled"], true);
    row["media"]["downloadStatus"][0]["sizeleft"] = json!(39);
    assert_eq!(details(&next, &row, &mut 0, 2)["stalled"], false);
}
