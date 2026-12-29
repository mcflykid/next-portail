use chrono::{DateTime, TimeZone};

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

use super::art;
use crate::{Context, Result};

pub const SOURCES: &[(&str, u64)] = &[("additions", 60), ("bookorbit", 60)];

pub fn active(ctx: &Context, source: &str) -> bool {
    match source {
        "additions" => ["radarr", "sonarr", "deemix"]
            .iter()
            .any(|id| ctx.enabled(id)),
        "bookorbit" => ctx.enabled("bookorbit"),
        _ => false,
    }
}

fn stamp(value: &Value) -> Option<i64> {
    if let Some(n) = value.as_i64() {
        return Some(n);
    }
    let raw = value.as_str()?;
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|d| d.timestamp())
}

fn day_info(now: i64) -> Result<(String, i64, i64)> {
    let local = crate::config::timezone()
        .timestamp_opt(now, 0)
        .single()
        .ok_or("invalid clock")?;
    let day = local.date_naive();
    let midnight = crate::config::timezone()
        .from_local_datetime(&day.and_hms_opt(0, 0, 0).ok_or("invalid date")?)
        .single()
        .ok_or("invalid date")?
        .timestamp();
    let next = crate::config::timezone()
        .from_local_datetime(
            &(day + chrono::Duration::days(1))
                .and_hms_opt(0, 0, 0)
                .ok_or("invalid date")?,
        )
        .single()
        .ok_or("invalid date")?
        .timestamp();
    Ok((day.to_string(), midnight, next))
}

fn xml_text(ctx: &Context, path: &str) -> Result<String> {
    let bytes = ctx.bytes("plex", path)?;
    String::from_utf8(bytes).map_err(|_| "invalid Plex XML")
}

fn attr<'a>(node: &roxmltree::Node<'a, '_>, key: &str) -> &'a str {
    node.attribute(key).unwrap_or("")
}

fn plex_source(ctx: &Context, now: i64) -> Result<Value> {
    let (day, midnight, _) = day_info(now)?;
    let categories = [
        ("Films", "movie", 1, "radarr"),
        ("Séries", "show", 4, "sonarr"),
        ("Albums", "artist", 9, "deemix"),
    ]
    .into_iter()
    .filter(|(_, _, _, module)| ctx.enabled(module))
    .collect::<Vec<_>>();
    let mut groups = Map::new();
    let mut counts = Map::new();
    if categories.is_empty() {
        return Ok(json!({"additions":{"day":day,"groups":groups,"counts":counts}}));
    }
    let sections_text = xml_text(ctx, "/library/sections")?;
    let sections_doc =
        roxmltree::Document::parse(&sections_text).map_err(|_| "invalid Plex XML")?;
    let root = sections_doc.root_element();
    if !root.has_tag_name("MediaContainer") || root.attribute("error").is_some() {
        return Err("invalid Plex sections");
    }
    let sections = sections_doc
        .root_element()
        .children()
        .filter(|n| n.is_element())
        .map(|n| (attr(&n, "type").to_owned(), attr(&n, "key").to_owned()))
        .collect::<Vec<_>>();
    let mut ids = BTreeSet::new();
    if ["size", "totalSize"].iter().any(|name| {
        root.attribute(*name)
            .is_some_and(|v| v.parse::<usize>() != Ok(sections.len()))
    }) || sections
        .iter()
        .any(|(kind, id)| kind.is_empty() || id.parse::<u64>().map_or(true, |id| !ids.insert(id)))
        || root.children().any(|node| node.has_tag_name("Error"))
    {
        return Err("catalog");
    }
    let mut partial = false;
    let mut limited_groups = Vec::new();
    let mut sizes = Map::new();
    let previous = std::cell::OnceCell::new();
    for (group, library_type, kind, _) in categories {
        let keys = sections
            .iter()
            .filter(|(t, _)| t == library_type)
            .map(|(_, key)| key.as_str())
            .collect::<BTreeSet<_>>();
        // Une catégorie lente ne doit pas épuiser le budget des suivantes.
        match plex_category(
            &ctx.budget(12),
            keys.iter().copied(),
            group,
            kind,
            midnight,
            now,
        ) {
            Ok((gallery, count, limited)) => {
                let name = format!("plex_sections:{library_type}");
                let reduced = match ctx.cache_get(&name) {
                    Some(v)=>v.as_array().is_some_and(|old| old.iter()
                            .filter_map(Value::as_str)
                            .any(|s| !keys.contains(s))),
                    None=>previous.get_or_init(||ctx.previous("cadrans.json").unwrap_or_default())
                        ["galleryStatus"][group]["sections"].as_u64().is_some_and(|n|n>keys.len() as u64),
                };
                let pending = format!("{name}:pending");
                if reduced && ctx.cache_get(&pending) != Some(json!(keys)) {
                    ctx.cache_put(&pending, json!(keys), 3600);
                    groups.insert(group.to_owned(), Value::Null);
                    partial = true;
                    continue;
                }
                ctx.cache_put(&pending, Value::Null, 1);
                ctx.cache_put(&name, json!(keys), 86400);
                sizes.insert(group.to_owned(), json!(keys.len()));
                if limited {
                    partial = true;
                    limited_groups.push(group);
                }
                groups.insert(group.to_owned(), Value::Array(gallery));
                counts.insert(group.to_owned(), json!(count));
            }
            Err(_) => {
                partial = true;
                groups.insert(group.to_owned(), Value::Null);
            }
        }
    }
    if groups.values().all(Value::is_null) {
        return Err("Plex library unavailable");
    }
    Ok(
        json!({"additions":{"day":day,"groups":groups,"counts":counts,"partial":partial,"limitedGroups":limited_groups,"sections":sizes}}),
    )
}

fn plex_category<'a>(
    ctx: &Context,
    keys: impl Iterator<Item = &'a str>,
    group: &str,
    kind: u8,
    midnight: i64,
    now: i64,
) -> Result<(Vec<Value>, usize, bool)> {
    let expected_type = match kind {
        1 => "movie",
        4 => "episode",
        9 => "album",
        _ => return Err("catalog"),
    };
    let mut entries = Vec::new();
    let mut unique_today = BTreeSet::new();
    let mut limited = false;
    let mut matching = keys.peekable();
    if matching.peek().is_none() {
        return Err("missing section");
    }
    for section_key in matching {
        let key = section_key
            .parse::<u64>()
            .map_err(|_| "invalid Plex section")?;
        let section = ctx.budget(5);
        let size = if kind == 4 { 100 } else { 6 };
        let mut offset = 0usize;
        let mut expected = None;
        let mut shows = BTreeSet::new();
        let mut optional = false;
        let mut previous_date = i64::MAX;
        let mut seen_items = BTreeSet::new();
        loop {
            let path = format!(
                "/library/sections/{key}/all?type={kind}&sort=addedAt:desc&X-Plex-Container-Start={offset}&X-Plex-Container-Size={size}"
            );
            let checkpoint = entries.len();
            let page = (|| -> Result<bool> {
                let xml = xml_text(&section, &path)?;
                let doc = roxmltree::Document::parse(&xml).map_err(|_| "invalid Plex XML")?;
                let root = doc.root_element();
                if !root.has_tag_name("MediaContainer")
                    || root.attribute("error").is_some()
                    || root.children().any(|n| n.has_tag_name("Error"))
                {
                    return Err("invalid Plex page");
                }
                let batch = root
                    .children()
                    .filter(|n| n.is_element())
                    .collect::<Vec<_>>();
                let number = |key| {
                    root.attribute(key)
                        .map(|v| v.parse::<usize>().map_err(|_| "invalid page"))
                        .transpose()
                };
                let total = number("totalSize")?;
                if (offset > 0
                    && expected.is_none()
                    && !batch.is_empty()
                    && number("offset")?.is_none())
                    || number("offset")?.is_some_and(|o| o != offset)
                    || number("size")?.is_some_and(|n| n != batch.len())
                    || total.zip(expected).is_some_and(|(a, b)| a != b)
                {
                    return Err("catalog");
                }
                expected = total.or(expected);
                offset += batch.len();
                if expected.is_some_and(|n| offset > n || (batch.is_empty() && offset < n)) {
                    return Err("catalog");
                }
                if batch.is_empty() {
                    return Ok(true);
                }
                let mut last = i64::MAX;
                for item in &batch {
                    if attr(item, "type") != expected_type {
                        return Err("catalog");
                    }
                    last = attr(item, "addedAt")
                        .parse::<i64>()
                        .map_err(|_| "invalid date")?;
                    // Deux épisodes d’une série ont la même clé parente.
                    let id = attr(item, "ratingKey");
                    if last > previous_date || (!id.is_empty() && !seen_items.insert(id.to_owned()))
                    {
                        return Err("catalog");
                    }
                    previous_date = last;
                    let identity = attr(
                        item,
                        if kind == 4 {
                            "grandparentRatingKey"
                        } else {
                            "ratingKey"
                        },
                    );
                    if !optional && (midnight..=now).contains(&last) {
                        if id.trim().is_empty() || identity.trim().is_empty() {
                            return Err("catalog");
                        }
                        unique_today.insert(identity.to_owned());
                    }
                    if kind == 4 && identity.trim().is_empty() {
                        limited = true;
                        continue;
                    }
                    if shows.len() < 6 {
                        let entry = item_to_gallery(item, group);
                        if shows.insert(entry["_identity"].as_str().unwrap_or("").to_owned()) {
                            entries.push(entry);
                        }
                    }
                }
                if expected.map_or(batch.len() < size, |n| offset == n) {
                    return Ok(true);
                }
                // Une seule page de complément, même si le classement change entre les appels.
                if optional {
                    limited |= shows.len() < 6;
                    return Ok(true);
                }
                if last < midnight {
                    if shows.len() >= 6 || kind != 4 {
                        return Ok(true);
                    }
                    optional = true;
                }
                Ok(false)
            })();
            match page {
                Ok(true) => break,
                Ok(false) => {}
                Err(_) if optional => {
                    entries.truncate(checkpoint);
                    limited = true;
                    break;
                }
                Err(e) => return Err(e),
            }
        }
    }
    entries.sort_by(|a, b| b["stamp"].as_i64().cmp(&a["stamp"].as_i64()));
    let mut seen = BTreeSet::new();
    let mut gallery = Vec::new();
    for mut item in entries {
        let identity = item["_identity"].as_str().unwrap_or("");
        if seen.insert(identity.to_owned()) {
            if let Some(obj) = item.as_object_mut() {
                if let Some(path) = obj
                    .remove("_coverPath")
                    .and_then(|v| v.as_str().map(str::to_owned))
                {
                    obj.insert(
                        "cover".into(),
                        art::plex_image(ctx, &path, false).map_or(Value::Null, |v| json!(v)),
                    );
                } else {
                    obj.insert("cover".into(), Value::Null);
                }
                obj.remove("_identity");
            }
            gallery.push(item);
        }
        if gallery.len() == 6 {
            break;
        }
    }

    Ok((gallery, unique_today.len(), limited))
}

fn item_to_gallery(item: &roxmltree::Node<'_, '_>, group: &str) -> Value {
    let kind = attr(item, "type");
    let stamp = attr(item, "addedAt").parse::<i64>().unwrap_or(0);
    let mut title = attr(item, "title").to_owned();
    let mut subtitle = if group == "Albums" {
        attr(item, "parentTitle").to_owned()
    } else {
        "Film".to_owned()
    };
    if kind == "episode" {
        let season = attr(item, "parentIndex").parse::<u32>().unwrap_or(0);
        let episode = attr(item, "index").parse::<u32>().unwrap_or(0);
        subtitle = format!("S{season:02} E{episode:02} · {}", title);
        title = if attr(item, "grandparentTitle").is_empty() {
            title
        } else {
            attr(item, "grandparentTitle").to_owned()
        };
    }
    let rating = if kind == "episode" {
        attr(item, "grandparentRatingKey")
    } else {
        attr(item, "ratingKey")
    };
    let identity = if rating.is_empty() {
        format!("{}:{stamp}:{title}", kind)
    } else {
        format!("{kind}:{rating}")
    };
    let cover_path = match kind {
        "track" => attr(item, "parentThumb"),
        "episode" => attr(item, "grandparentThumb"),
        _ => attr(item, "thumb"),
    };
    let year = if attr(item, "year").is_empty() {
        attr(item, "parentYear").parse::<i64>().ok()
    } else {
        attr(item, "year").parse::<i64>().ok()
    };
    json!({"title":title.chars().take(150).collect::<String>(),"subtitle":subtitle.chars().take(150).collect::<String>(),"stamp":stamp,"year":year,"_identity":identity,"_coverPath":cover_path})
}

fn book_page(
    ctx: &Context,
    id: i64,
    page: u64,
    total: Option<u64>,
) -> Result<(u64, Vec<Value>, Vec<i64>)> {
    let cache_key = format!("bookorbit_page:{id}:{page}:{}", ctx.now() / 60);
    if let Some(value) = ctx.cache_get(&cache_key)
        && let (Some(cached_total), Some(rows), Some(dates)) = (
            value["total"].as_u64(),
            value["rows"].as_array(),
            value["dates"].as_array(),
        )
    {
        let stamps = dates.iter().filter_map(Value::as_i64).collect::<Vec<_>>();
        if total.is_none_or(|expected| expected == cached_total) && stamps.len() == rows.len() {
            return Ok((cached_total, rows.clone(), stamps));
        }
    }
    let query = json!({"sort":[{"field":"addedAt","dir":"desc"}],"pagination":{"page":page,"size":50},"collapseSeries":false});
    let result = ctx.post("bookorbit", &format!("/api/v1/libraries/{id}/books"), query)?;
    let got_total = result["total"]
        .as_u64()
        .filter(|n| *n <= i64::MAX as u64)
        .ok_or("catalog")?;
    if result["page"].as_u64() != Some(page)
        || result["size"].as_u64() != Some(50)
        || total.is_some_and(|expected| expected != got_total)
    {
        return Err("catalog");
    }
    let rows = result["items"]
        .as_array()
        .cloned()
        .ok_or("invalid BookOrbit page")?;
    let expected = 50u64.min(got_total.saturating_sub(page * 50)) as usize;
    if rows.len() != expected {
        return Err("catalog");
    }
    let dates = rows
        .iter()
        .map(|row| stamp(&row["addedAt"]).ok_or("invalid BookOrbit timestamp"))
        .collect::<Result<Vec<_>>>()?;
    if dates.windows(2).any(|pair| pair[0] < pair[1]) {
        return Err("catalog");
    }
    ctx.cache_put(
        &cache_key,
        json!({"total":got_total,"rows":rows,"dates":dates}),
        60,
    );
    Ok((got_total, rows, dates))
}

// Valider uniquement les pages consultées, même si la dichotomie les lit dans le désordre.
#[derive(Default)]
struct BookPages {
    ids: BTreeMap<i64, u64>,
    bounds: BTreeMap<u64, (i64, i64)>,
}
impl BookPages {
    fn read(
        &mut self,
        ctx: &Context,
        id: i64,
        page: u64,
        total: Option<u64>,
    ) -> Result<(u64, Vec<Value>, Vec<i64>)> {
        let result = book_page(ctx, id, page, total)?;
        let (_, items, dates) = &result;
        if let (Some(&first), Some(&last)) = (dates.first(), dates.last()) {
            let mut local = BTreeSet::new();
            for row in items {
                let key = row["id"].as_i64().ok_or("catalog")?;
                if !local.insert(key) || self.ids.insert(key, page).is_some_and(|old| old != page) {
                    return Err("catalog");
                }
            }
            if self
                .bounds
                .range(..page)
                .next_back()
                .is_some_and(|(_, (_, end))| *end < first)
                || self
                    .bounds
                    .range(page + 1..)
                    .next()
                    .is_some_and(|(_, (start, _))| last < *start)
                || self
                    .bounds
                    .insert(page, (first, last))
                    .is_some_and(|prior| prior != (first, last))
            {
                return Err("catalog");
            }
        }
        Ok(result)
    }
}
fn since_count(
    visited: &mut BookPages,
    ctx: &Context,
    id: i64,
    total: u64,
    first_dates: &[i64],
    start: i64,
) -> Result<u64> {
    if first_dates.is_empty() || first_dates[0] < start {
        return Ok(0);
    }
    if *first_dates.last().unwrap() < start {
        return Ok(first_dates.iter().filter(|stamp| **stamp >= start).count() as u64);
    }
    let pages = total.div_ceil(50);
    let (mut low, mut high) = (1u64, pages);
    while low < high {
        let mid = low + (high - low) / 2;
        let (_, _, dates) = visited.read(ctx, id, mid, Some(total))?;
        let first = *dates.first().ok_or("empty BookOrbit page")?;
        let last = *dates.last().ok_or("empty BookOrbit page")?;
        if last >= start {
            low = mid + 1;
        } else if first < start {
            high = mid;
        } else {
            return Ok(mid * 50 + dates.iter().filter(|stamp| **stamp >= start).count() as u64);
        }
    }
    Ok(total.min(low * 50))
}

fn book_group(library: &Value) -> Result<&'static str> {
    let label = library["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("invalid BookOrbit library name")?
        .to_lowercase();
    Ok(if label.contains("manga") {
        "Mangas"
    } else if label.contains("comic") || label.contains("bd") {
        "Comics"
    } else {
        "Livres"
    })
}

fn book_source(ctx: &Context, now: i64) -> Result<Value> {
    let ctx = &ctx.budget(45);
    let (day, midnight, _) = day_info(now)?;
    let libraries = ctx.api("bookorbit", "/api/v1/libraries")?;
    let libraries = libraries.as_array().ok_or("invalid BookOrbit libraries")?;
    let ids = libraries
        .iter()
        .map(|library| library["id"].as_i64().ok_or("invalid BookOrbit library"))
        .collect::<Result<BTreeSet<_>>>()?;
    if ids.len() != libraries.len() {
        return Err("duplicate BookOrbit library");
    }
    let reduced = if let Some(previous_ids) = ctx
        .cache_get("bookorbit_library_ids")
        .and_then(|v| v.as_array().cloned())
    {
        previous_ids
            .iter()
            .filter_map(Value::as_i64)
            .any(|id| !ids.contains(&id))
    } else {
        ctx.previous("cadrans.json")
            .and_then(|v| v["library_count"].as_u64())
            .map_or(ids.is_empty(), |expected| (ids.len() as u64) < expected)
    };
    let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut daily_ids = BTreeSet::new();
    let mut libraries_per_group = BTreeMap::new();
    for library in libraries {
        *libraries_per_group.entry(book_group(library)?).or_insert(0) += 1;
    }
    for library in libraries {
        let id = library["id"].as_i64().ok_or("invalid BookOrbit library")?;
        let group = book_group(library)?;
        let mut visited = BookPages::default();
        let (total, rows, dates) = visited.read(ctx, id, 0, None)?;
        if total == 0 && library["bookCount"].as_u64().is_some_and(|n| n > 0) {
            return Err("catalog");
        }
        let daily = if libraries_per_group[group] == 1 {
            since_count(&mut visited, ctx, id, total, &dates, midnight)?.saturating_sub(
                since_count(&mut visited, ctx, id, total, &dates, now.saturating_add(1))?,
            )
        } else {
            // Seules les rubriques partagées nécessitent les identifiants du jour.
            let mut unique = 0;
            let mut count_page = |items: &[Value], dates: &[i64]| {
                for (row, &stamp) in items.iter().zip(dates) {
                    if (midnight..=now).contains(&stamp)
                        && row["id"]
                            .as_i64()
                            .is_none_or(|key| daily_ids.insert((group, key)))
                    {
                        unique += 1;
                    }
                }
                dates.last().is_some_and(|&stamp| stamp >= midnight)
            };
            let mut more = count_page(&rows, &dates);
            for page in 1..total.div_ceil(50) {
                if !more {
                    break;
                }
                let (_, items, stamps) = visited.read(ctx, id, page, Some(total))?;
                more = count_page(&items, &stamps);
            }
            unique
        };
        let count = counts.entry(group.to_owned()).or_default();
        *count = count.checked_add(daily).ok_or("catalog")?;
        let newest = rows.iter().zip(dates.iter()).take(6).map(|(row,stamp)| {
            let book_id = row["id"].as_i64();
            json!({"_bookId":book_id,"title":row["title"].as_str().unwrap_or("Livre").chars().take(150).collect::<String>(),"subtitle":row["seriesName"].as_str().or(row["series"].as_str()).unwrap_or("").chars().take(120).collect::<String>(),"stamp":stamp,"year":row["publishedYear"].as_i64().or(row["year"].as_i64()),"pages":row["pageCount"].as_i64()})
        }).collect::<Vec<_>>();
        groups.entry(group.to_owned()).or_default().extend(newest);
    }
    // Une disparition doit être confirmée par deux lectures complètes.
    let candidate = "bookorbit_pending_ids";
    if reduced && ctx.cache_get(candidate) != Some(json!(ids)) {
        ctx.cache_put(candidate, json!(ids), 3600);
        return Err("BookOrbit library missing");
    }
    ctx.cache_put(candidate, Value::Null, 1);
    if ids.is_empty() {
        for name in ["Comics", "Livres", "Mangas"] {
            groups.insert(name.into(), Vec::new());
            counts.insert(name.into(), 0);
        }
    }
    for rows in groups.values_mut() {
        rows.sort_by(|a, b| b["stamp"].as_i64().cmp(&a["stamp"].as_i64()));
        // Deux bibliothèques d'une même rubrique peuvent référencer le même livre.
        let mut seen = BTreeSet::new();
        rows.retain(|row| row["_bookId"].as_i64().is_none_or(|id| seen.insert(id)));
        rows.truncate(6);
        for row in rows {
            let cover = row["_bookId"]
                .as_i64()
                .and_then(|id| art::book_cover(ctx, &id.to_string()));
            if let Some(o) = row.as_object_mut() {
                // La vue conserve l’édition sans publier la clé interne de la bibliothèque.
                if let Some(id) = o.remove("_bookId").and_then(|v| v.as_i64()) {
                    use sha2::{Digest, Sha256};
                    let key = Sha256::digest(format!("book:{id}"));
                    o.insert("ref".into(), json!(&format!("{key:x}")[..20]));
                }
                o.insert("cover".into(), cover.map_or(Value::Null, |v| json!(v)));
            }
        }
    }
    ctx.cache_put("bookorbit_library_ids", json!(ids.clone()), 86_400);
    Ok(json!({"bookorbit":{"day":day,"groups":groups,"counts":counts,"libraryCount":ids.len()}}))
}

pub fn read(ctx: &Context, source: &str) -> Result<Value> {
    match source {
        "additions" => plex_source(ctx, ctx.now()),
        "bookorbit" => book_source(ctx, ctx.now()),
        _ => Err("unknown additions source"),
    }
}

mod finish;
pub use finish::finish;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_section_is_not_an_empty_library() {
        let ctx = Context::mock(180_000, |_, path| {
            if path == "/library/sections" {
                Ok(
                    br#"<MediaContainer><Directory key="1" type="movie"/></MediaContainer>"#
                        .to_vec(),
                )
            } else {
                Ok(b"<MediaContainer/>".to_vec())
            }
        });
        let data = plex_source(&ctx, ctx.now()).unwrap();
        assert_eq!(data["additions"]["groups"]["Films"], json!([]));
        assert_eq!(data["additions"]["counts"]["Films"], 0);
        assert!(data["additions"]["groups"]["Séries"].is_null());
        assert!(data["additions"]["counts"].get("Séries").is_none());
    }

    #[test]
    fn bounded_show_history_keeps_daily_count() {
        let ctx = Context::mock(180_000, |_, path| {
            if path == "/library/sections" {
                return Ok(
                    br#"<MediaContainer><Directory key="1" type="show"/></MediaContainer>"#
                        .to_vec(),
                );
            }
            assert!(
                path.contains("Start=0&") || path.contains("Start=100&"),
                "parcours historique excessif"
            );
            let page =
                r#"<Video type="episode" addedAt="100" grandparentRatingKey="1"/>"#.repeat(100);
            Ok(format!(r#"<MediaContainer totalSize="1500">{page}</MediaContainer>"#).into_bytes())
        });
        let mut d = plex_source(&ctx, 180_000).unwrap();
        assert_eq!(d["additions"]["counts"]["Séries"], 0);
        assert_eq!(
            d["additions"]["groups"]["Séries"].as_array().unwrap().len(),
            1
        );
        d["bookorbit"] = json!({"day":d["additions"]["day"],"groups":{},"counts":{}});
        finish(&mut d, 180_000);
        assert_eq!(d["additions"]["partial"], true);
        assert_eq!(d["additions"]["limitedGroups"], json!(["Séries"]));
    }
    #[test]
    fn invalid_pages_are_isolated_by_category() {
        for failed in [false, true] {
            let ctx = Context::mock(180_000, move |_, path| {
                match path {
                "/library/sections"=>Ok(br#"<MediaContainer><Directory key="1" type="movie"/><Directory key="2" type="show"/></MediaContainer>"#.to_vec()),
                p if p.contains("/1/")=>Ok(b"<MediaContainer/>".to_vec()),
                _ if failed=>Err("timeout"),
                _=>Ok(br#"<MediaContainer totalSize="250"/>"#.to_vec())
            }
            });
            let d = plex_source(&ctx, 180_000).unwrap();
            assert_eq!(d["additions"]["counts"]["Films"], 0);
            assert!(d["additions"]["counts"].get("Séries").is_none());
            assert!(d["additions"]["groups"]["Séries"].is_null());
        }
    }
    #[test]
    fn unidentified_history_does_not_duplicate_a_series() {
        let ctx = Context::mock(180_000, |_, path| {
            Ok(if path == "/library/sections" {
                br#"<MediaContainer><Directory key="1" type="show"/></MediaContainer>"#.to_vec()
            } else {
                br#"<MediaContainer totalSize="3"><Video type="episode" grandparentTitle="Example" addedAt="300"/><Video type="episode" grandparentTitle="Example" addedAt="200"/><Video type="episode" grandparentRatingKey="2" addedAt="100"/></MediaContainer>"#.to_vec()
            })
        });
        let data = plex_source(&ctx, ctx.now()).unwrap();
        assert_eq!(
            data["additions"]["groups"]["Séries"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(data["additions"]["limitedGroups"], json!(["Séries"]));
    }

    #[test]
    fn fill_six_shows_even_after_reaching_yesterday() {
        let ctx = Context::mock(180_000, |_, path| {
            if path == "/library/sections" {
                return Ok(
                    br#"<MediaContainer><Directory key="1" type="show"/></MediaContainer>"#
                        .to_vec(),
                );
            }
            let ids = if path.contains("Container-Start=0&") {
                vec![1; 100]
            } else {
                (2..=6).collect()
            };
            let items = ids
                .into_iter()
                .map(|id| {
                    format!(r#"<Video type="episode" addedAt="100" grandparentRatingKey="{id}"/>"#)
                })
                .collect::<String>();
            Ok(format!(r#"<MediaContainer totalSize="105">{items}</MediaContainer>"#).into_bytes())
        });
        let data = plex_source(&ctx, ctx.now()).unwrap();
        assert_eq!(
            data["additions"]["groups"]["Séries"]
                .as_array()
                .unwrap()
                .len(),
            6
        );
        assert_eq!(data["additions"]["counts"]["Séries"], 0);
    }

    #[test]
    fn shared_books_only_take_one_place_in_the_gallery() {
        let ctx = Context::mock(100, |_, path| {
            let data = if path.ends_with("/libraries") {
                json!([{"id":1,"name":"Comics"},{"id":2,"name":"BD"}])
            } else if path.ends_with("/books") {
                json!({"page":0,"size":50,"total":2,"items":[
                    {"id":12,"title":"A","addedAt":91},{"id":13,"title":"B","addedAt":90}
                ]})
            } else {
                return Err("unavailable");
            };
            Ok(data.to_string().into_bytes())
        });
        let data = read(&ctx, "bookorbit").unwrap();
        let cards = data["bookorbit"]["groups"]["Comics"].as_array().unwrap();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[1]["title"], "B");
        assert_eq!(data["bookorbit"]["counts"]["Comics"], 2);
    }

    #[test]
    fn distinct_books_with_identical_titles_keep_their_own_covers() {
        let ctx = Context::mock(100, |_, path| {
            if path.ends_with("/libraries") {
                return Ok(json!([{"id":1,"name":"Comics"}]).to_string().into_bytes());
            }
            if path.ends_with("/books") {
                return Ok(json!({"page":0,"size":50,"total":2,"items":[
                    {"id":12,"title":"A","addedAt":91},{"id":13,"title":"A","addedAt":91}
                ]})
                .to_string()
                .into_bytes());
            }
            Ok([b"RIFF".as_slice(), path.as_bytes()].concat())
        });
        let data = read(&ctx, "bookorbit").unwrap();
        let cards = &data["bookorbit"]["groups"]["Comics"];
        assert_ne!(cards[0]["cover"], cards[1]["cover"]);
        assert_eq!(
            ctx.cache_get("bookorbit_cover:12").unwrap(),
            cards[0]["cover"]
        );
        assert_ne!(cards[0]["ref"], cards[1]["ref"]);
        assert!(cards[0].get("_bookId").is_none());
    }

    #[test]
    fn failed_catalogue_does_not_commit_new_ids() {
        let ctx = Context::mock(100, |_, path| {
            if path.ends_with("/libraries") {
                return Ok(br#"[{"id":1,"name":"BD"},{"id":2,"name":"Livres"}]"#.to_vec());
            }
            if path.contains("/2/") {
                return Err("catalog");
            }
            Ok(br#"{"page":0,"size":50,"total":0,"items":[]}"#.to_vec())
        });
        ctx.cache_put("bookorbit_library_ids", json!([1]), 86400);
        assert!(book_source(&ctx, 100).is_err());
        assert_eq!(ctx.cache_get("bookorbit_library_ids"), Some(json!([1])));
    }
    #[test]
    fn refuses_empty_page_when_library_is_not_empty() {
        let ctx = Context::mock(100, |_, path| {
            let d = if path.ends_with("/libraries") {
                json!([{"id":1,"name":"Comics","bookCount":12}])
            } else {
                json!({"page":0,"size":50,"total":0,"items":[]})
            };
            Ok(d.to_string().into_bytes())
        });
        assert_eq!(read(&ctx, "bookorbit"), Err("catalog"));
    }

    #[test]
    fn dates_use_paris_midnight_and_finish_marks_missing_source_partial() {
        let (day, start, end) = day_info(1_798_500_000).unwrap();
        assert_eq!(end - start, 86_400);
        let mut data = json!({"additions":{"day":day,"groups":{"Films":[]},"counts":{"Films":2}}});
        finish(&mut data, 1_798_500_000);
        assert_eq!(data["additions"]["partial"], true);
        assert!(data.get("bookorbit").is_none());
    }

    #[test]
    fn invalid_timestamps_do_not_parse_as_dates() {
        assert_eq!(stamp(&json!("bad")), None);
        assert!(chrono::NaiveDate::parse_from_str("2026-99-99", "%Y-%m-%d").is_err());
    }
}

#[test]
fn confirms_empty_library_list_before_publishing_zero() {
    let mut ctx = Context::mock(180000, |_, _| Ok(b"[]".to_vec()));
    let tmp = tempfile::tempdir().unwrap();
    ctx.output = tmp.path().into();
    let index = tmp.path().join("cadrans.json");
    std::fs::write(&index, br#"{"library_count":2}"#).unwrap();
    assert!(book_source(&ctx, 180000).is_err());
    let mut data = book_source(&ctx, 180300).unwrap();
    assert_eq!(
        data["bookorbit"]["counts"],
        json!({"Comics":0,"Livres":0,"Mangas":0})
    );
    assert_eq!(
        data["bookorbit"]["groups"],
        json!({"Comics":[],"Livres":[],"Mangas":[]})
    );
    finish(&mut data, 180300);
    assert_eq!(data["library_count"], 0);
    std::fs::write(index, data.to_string()).unwrap();
    let mut fresh = Context::mock(180600, |_, _| Ok(b"[]".to_vec()));
    fresh.output = tmp.path().into();
    assert!(book_source(&fresh, 180600).is_ok());
}

#[test]
fn accepts_confirmed_library_removal_only() {
    let ctx = Context::mock(180000, |_, path| {
        Ok(if path.ends_with("/libraries") {
            br#"[{"id":2,"name":"Livres","bookCount":0}]"#.to_vec()
        } else {
            br#"{"page":0,"size":50,"total":0,"items":[]}"#.to_vec()
        })
    });
    ctx.cache_put("bookorbit_library_ids", json!([1, 2]), 86400);
    assert!(book_source(&ctx, 180000).is_err());
    assert_eq!(ctx.cache_get("bookorbit_library_ids"), Some(json!([1, 2])));
    assert_eq!(
        book_source(&ctx, 180030).unwrap()["bookorbit"]["libraryCount"],
        1
    );
    assert_eq!(ctx.cache_get("bookorbit_library_ids"), Some(json!([2])));
}
#[test]
fn plex_reduction_requires_two_complete_scans() {
    let mut ctx = Context::mock(180000, |_, path| {
        Ok(if path == "/library/sections" {
            br#"<MediaContainer size="2"><Directory key="1" type="movie"/><Directory key="3" type="photo"/></MediaContainer>"#
                .to_vec()
        } else {
            b"<MediaContainer/>".to_vec()
        })
    });
    let tmp = tempfile::tempdir().unwrap();
    ctx.output = tmp.path().into();
    std::fs::write(
        tmp.path().join("cadrans.json"),
        br#"{"galleryStatus":{"Films":{"sections":2}}}"#,
    )
    .unwrap();
    assert!(plex_source(&ctx, ctx.now()).is_err());
    let expiry = ctx.cache.expiry("plex_sections:movie:pending").unwrap();
    assert!(
        expiry
            .saturating_duration_since(std::time::Instant::now())
            .as_secs()
            >= 3590
    );
    assert_eq!(
        plex_source(&ctx, ctx.now()).unwrap()["additions"]["sections"]["Films"],
        1
    );
    ctx.cache_put("plex_sections:movie", json!(["1", "2"]), 600);
    assert!(plex_source(&ctx, ctx.now()).is_err());
    assert_eq!(
        plex_source(&ctx, ctx.now()).unwrap()["additions"]["groups"]["Films"],
        json!([])
    );
}

#[test]
fn incomplete_section_listing_never_publishes() {
    for xml in [
        r#"<MediaContainer size="2"><Directory key="1" type="movie"/></MediaContainer>"#,
        r#"<MediaContainer totalSize="2"><Directory key="1" type="movie"/></MediaContainer>"#,
        r#"<MediaContainer><Directory key="1" type="movie"/><Error/></MediaContainer>"#,
        r#"<MediaContainer><Directory key="1" type="movie"/><Directory key="1" type="movie"/></MediaContainer>"#,
    ] {
        let ctx = Context::mock(180000, move |_, path| {
            Ok(if path == "/library/sections" {
                xml
            } else {
                "<MediaContainer/>"
            }
            .as_bytes()
            .to_vec())
        });
        assert!(plex_source(&ctx, ctx.now()).is_err());
    }
}

#[test]
fn episode_identity_is_required_for_daily_counts() {
    let ctx = Context::mock(180000, |_, _| {
        Ok(br#"<MediaContainer totalSize="2"><Video type="episode" grandparentRatingKey="8" addedAt="179999"/></MediaContainer>"#.to_vec())
    });
    assert!(plex_category(&ctx, ["1"].into_iter(), "Séries", 4, 170000, 180000).is_err());
}

#[test]
fn rejects_book_page_repeated_under_another_index() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let index = AtomicU64::new(0);
    let ctx = Context::mock(180000, move |_, path| {
        if path.ends_with("/libraries") {
            return Ok(br#"[{"id":1,"name":"BD"}]"#.to_vec());
        }
        let page = index.fetch_add(1, Ordering::Relaxed);
        let items = (0..50)
            .map(|id| json!({"id":id,"addedAt":179999}))
            .collect::<Vec<_>>();
        Ok(json!({"total":100,"page":page,"size":50,"items":items})
            .to_string()
            .into_bytes())
    });
    assert!(book_source(&ctx, ctx.now()).is_err());
}

#[test]
fn rejects_repeated_plex_page_with_total() {
    let ctx = Context::mock(180000, |_, _| {
        let rows = (0..6)
            .map(|i| format!(r#"<Video ratingKey="{i}" addedAt="179999" type="movie"/>"#))
            .collect::<String>();
        Ok(
            format!(r#"<MediaContainer totalSize="12" size="6">{rows}</MediaContainer>"#)
                .into_bytes(),
        )
    });
    assert!(plex_category(&ctx, ["1"].into_iter(), "Films", 1, 170000, 180000).is_err());
}

#[test]
fn midnight_preserves_library_reference_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _, end) = day_info(180000).unwrap();
    let make = |now, n| {
        let mut ctx = Context::mock(now, move |_, path| {
            if n == 0 {
                return Err("offline");
            }
            let value = if path.ends_with("/libraries") {
                json!(
                    (1..=n)
                        .map(|i| json!({"id":i,"name":"BD","bookCount":0}))
                        .collect::<Vec<_>>()
                )
            } else {
                json!({"page":0,"size":50,"total":0,"items":[]})
            };
            Ok(value.to_string().into_bytes())
        });
        ctx.output = dir.path().into();
        ctx
    };
    let mut previous = book_source(&make(end - 10, 2), end - 10).unwrap();
    assert!(book_source(&make(end + 1, 0), end + 1).is_err());
    finish(&mut previous, end + 1);
    assert_eq!(previous["additions"]["counts"], json!({}));
    std::fs::write(dir.path().join("cadrans.json"), previous.to_string()).unwrap();
    let mut ctx = make(end + 3, 1);
    assert_eq!(book_source(&ctx, end + 3), Err("BookOrbit library missing"));
    let mut full = make(end + 63, 2);
    full.cache = ctx.cache.clone();
    assert_eq!(
        book_source(&full, end + 63).unwrap()["bookorbit"]["libraryCount"],
        2
    );
    ctx.cache = full.cache.clone();
    assert!(book_source(&ctx, end + 123).is_err());
    assert_eq!(
        book_source(&ctx, end + 183).unwrap()["bookorbit"]["libraryCount"],
        1
    );
}

#[test]
fn episodes_require_consistent_type_before_counting() {
    for kind in ["", "movie", "episode"] {
        let ctx = Context::mock(180000, move |_, _| {
            let attr = if kind.is_empty() {
                String::new()
            } else {
                format!(r#"type="{kind}""#)
            };
            Ok(format!(r#"<MediaContainer totalSize="2"><Video {attr} ratingKey="1" grandparentRatingKey="8" addedAt="179999"/><Video {attr} ratingKey="2" grandparentRatingKey="8" addedAt="179998"/></MediaContainer>"#).into_bytes())
        });
        let result = plex_category(&ctx, ["1"].into_iter(), "Séries", 4, 170000, 180000);
        if kind == "episode" {
            let (cards, count, _) = result.unwrap();
            assert_eq!((cards.len(), count), (1, 1));
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn book_group_rejects_missing_names_but_accepts_renames() {
    for (name, expected) in [
        (Value::Null, None),
        (json!(2), None),
        (json!("  "), None),
        (json!("Comics"), Some("Comics")),
        (json!("Mangas"), Some("Mangas")),
        (json!("Romans"), Some("Livres")),
    ] {
        let ctx = Context::mock(180000, move |_, path| {
            let value = if path.ends_with("/libraries") {
                json!([{"id":1,"name":name}])
            } else {
                json!({"page":0,"size":50,"total":0,"items":[]})
            };
            Ok(value.to_string().into_bytes())
        });
        let result = book_source(&ctx, 180000);
        if let Some(group) = expected {
            assert_eq!(result.unwrap()["bookorbit"]["counts"][group], 0);
        } else {
            assert!(result.is_err());
        }
    }
}
