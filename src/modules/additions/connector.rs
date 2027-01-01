use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

use super::art;
use crate::{Context, Result, settings::BookOrbit};

pub const SOURCES: &[(&str, u64)] = &[("additions", 60), ("bookorbit", 60)];

pub fn active(ctx: &Context, source: &str) -> bool {
    match source {
        "additions" => ["radarr", "sonarr", "deemix"]
            .iter()
            .any(|id| ctx.enabled(id)),
        "bookorbit" => book_permissions(ctx).is_some(),
        _ => false,
    }
}

fn book_permissions(ctx: &Context) -> Option<&BookOrbit> {
    let books = ctx.books()?;
    let mut ids = BTreeSet::new();
    let mut groups = BTreeSet::new();
    (ctx.enabled("bookorbit")
        && books
            .groups()
            .all(|(name, id)| id > 0 && ids.insert(id) && groups.insert(name))
        && !ids.is_empty())
    .then_some(books)
}

fn gallery_ref(identity: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(identity);
    format!("{digest:x}")[..20].to_owned()
}

fn stamp(value: &Value) -> Option<i64> {
    if let Some(n) = value.as_i64() {
        return Some(n);
    }
    let raw = value.as_str()?;
    raw.parse::<jiff::Timestamp>().ok().map(|d| d.as_second())
}

fn day_info(now: i64) -> Result<(String, i64, i64)> {
    let (day, first, next) = crate::civil_day(now, &crate::config::timezone())?;
    Ok((day.to_string(), first, next))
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
    let mut ids = BTreeSet::new();
    let sections = root
        .children()
        .filter(|n| n.is_element())
        .map(|node| {
            let kind = attr(&node, "type");
            let id = attr(&node, "key").parse::<u64>().map_err(|_| "catalog")?;
            if !node.has_tag_name("Directory") || kind.trim().is_empty() || !ids.insert(id) {
                return Err("catalog");
            }
            Ok((kind, id.to_string()))
        })
        .collect::<Result<Vec<_>>>()?;
    // Un conteneur vide sans taille ne prouve pas la disparition d’une section.
    if (sections.is_empty() && !root.has_attribute("size") && !root.has_attribute("totalSize"))
        || root
            .attribute("offset")
            .is_some_and(|v| v.parse::<usize>() != Ok(0))
        || ["size", "totalSize"].iter().any(|name| {
            root.attribute(*name)
                .is_some_and(|v| v.parse::<usize>() != Ok(sections.len()))
        })
    {
        return Err("catalog");
    }
    let mut partial = false;
    let mut limited_groups = Vec::new();
    let mut revoked_groups = Vec::new();
    let mut denied = 0;
    let mut sizes = Map::new();
    let mut scopes = Map::new();
    let previous = std::cell::OnceCell::new();
    for (group, library_type, kind, _) in categories {
        let keys = sections
            .iter()
            .filter(|(t, _)| *t == library_type)
            .map(|(_, key)| key.as_str())
            .collect::<BTreeSet<_>>();
        let name = format!("plex_sections:{library_type}");
        let pending = format!("{name}:pending");
        let selection = json!(keys);
        // Après redémarrage, la taille seule ne repère pas un remplacement.
        let scope = gallery_ref(&format!("{name}:{selection}"));
        let reduced = match ctx.cache_get(&name) {
            Some(v) => v.as_array().is_some_and(|old| {
                old.iter()
                    .filter_map(Value::as_str)
                    .any(|s| !keys.contains(s))
            }),
            None => {
                let old = &previous
                    .get_or_init(|| ctx.previous("cadrans.json").unwrap_or_default())["galleryStatus"]
                    [group];
                old["sections"].as_u64().is_some_and(|n| {
                    n > keys.len() as u64
                        || (n == keys.len() as u64
                            && old["sectionScope"].as_str().is_some_and(|s| s != scope))
                })
            }
        };
        if reduced {
            // Une section de remplacement peut réutiliser un chemin d’affiche.
            ctx.cache.invalidate("media_plex:");
        }
        // Une catégorie lente ne doit pas épuiser le budget des suivantes.
        let result = plex_category(
            &ctx.budget(12),
            keys.iter().copied(),
            group,
            kind,
            midnight,
            now,
        );
        if reduced
            && (result.is_ok() || keys.is_empty())
            && ctx.cache_get(&pending).as_ref() != Some(&selection)
        {
            ctx.cache_put(&pending, selection, 3600);
            groups.insert(group.to_owned(), Value::Null);
            partial = true;
            continue;
        }
        match result {
            Ok((gallery, count, limited)) => {
                ctx.cache_put(&pending, Value::Null, 0);
                ctx.cache_put(&name, selection, 86400);
                sizes.insert(group.to_owned(), json!(keys.len()));
                scopes.insert(group.to_owned(), json!(scope));
                if limited {
                    partial = true;
                    limited_groups.push(group);
                }
                groups.insert(group.to_owned(), Value::Array(gallery));
                counts.insert(group.to_owned(), json!(count));
            }
            Err(reason) => {
                if reason == "auth" || (reduced && keys.is_empty()) {
                    denied += usize::from(reason == "auth");
                    revoked_groups.push(group);
                    ctx.cache.invalidate(&name);
                    ctx.cache.invalidate("media_plex:");
                }
                partial = true;
                groups.insert(group.to_owned(), Value::Null);
            }
        }
    }
    if denied == groups.len() {
        return Err("auth");
    }
    if revoked_groups.is_empty() && groups.values().all(Value::is_null) {
        return Err("Plex library unavailable");
    }
    Ok(
        json!({"additions":{"day":day,"groups":groups,"counts":counts,"partial":partial,
        "limitedGroups":limited_groups,"revokedGroups":revoked_groups,
        "sections":sizes,"sectionScopes":scopes}}),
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
    let mut failure = None;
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
                Err("auth") => return Err("auth"),
                Err(e) => {
                    // Un refus obligatoire sur une autre section prime sur cette panne.
                    failure = Some(e);
                    break;
                }
            }
        }
    }
    if let Some(reason) = failure {
        return Err(reason);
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
    let mut card = json!({"title":title.chars().take(150).collect::<String>(),"subtitle":subtitle.chars().take(150).collect::<String>(),"stamp":stamp,"year":year,"_identity":identity,"_coverPath":cover_path});
    // Une série garde son ancre même si un épisode plus récent la représente.
    if !rating.trim().is_empty() {
        card["ref"] = json!(gallery_ref(&format!("plex:{identity}")));
    }
    card
}

const MISSING_LIBRARY: &str = "BookOrbit library missing";
const LIBRARY_MISMATCH: &str = "BookOrbit library mismatch";

fn audio(value: &Value) -> bool {
    value["isAudio"] == true
        || value["isAudiobook"] == true
        || ["type", "mediaType", "libraryType", "bookType", "format"]
            .iter()
            .any(|key| {
                value[*key]
                    .as_str()
                    .is_some_and(|s| s.to_ascii_lowercase().contains("audio"))
            })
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
    // Une réponse peut déclarer une provenance contraire à l’URL demandée.
    let foreign = |v: &Value| {
        v.get("libraryId")
            .is_some_and(|value| value.as_i64() != Some(id))
            || audio(v)
    };
    if foreign(&result)
        || result["items"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(foreign))
    {
        return Err(LIBRARY_MISMATCH);
    }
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

fn book_group<'a>(libraries: &'a [Value], name: &str, id: i64) -> Result<&'a Value> {
    // Les deux libellés d'une même rubrique peuvent signaler une ambiguïté.
    // Seule la paire exacte déclarée permet de charger les ouvrages.
    let mut candidates = libraries.iter().filter(|library| {
        library["id"].as_i64() == Some(id)
            || library["name"].as_str().map(BookOrbit::group) == Some(BookOrbit::group(name))
    });
    let library = candidates.next().ok_or(MISSING_LIBRARY)?;
    if candidates.next().is_some()
        || library["id"].as_i64() != Some(id)
        || library["name"].as_str() != Some(name)
        || audio(library)
    {
        return Err(LIBRARY_MISMATCH);
    }
    Ok(library)
}

fn library_books(
    ctx: &Context,
    id: i64,
    library: &Value,
    midnight: i64,
    now: i64,
) -> Result<(u64, Vec<(Value, i64)>)> {
    // Une seule bibliothèque par groupe. BookPages rejette les identifiants
    // dupliqués dans une page et entre deux pages du même groupe.
    let mut visited = BookPages::default();
    let (total, rows, dates) = visited.read(ctx, id, 0, None)?;
    if library
        .get("bookCount")
        .is_some_and(|n| n.as_u64() != Some(total))
    {
        return Err("catalog");
    }
    let daily = since_count(&mut visited, ctx, id, total, &dates, midnight)?.saturating_sub(
        since_count(&mut visited, ctx, id, total, &dates, now.saturating_add(1))?,
    );
    Ok((daily, rows.into_iter().zip(dates).take(6).collect()))
}

fn book_card(ctx: &Context, library: i64, row: Value, stamp: i64) -> Result<Value> {
    let id = row["id"].as_i64().ok_or("catalog")?;
    let title = row["title"].as_str().unwrap_or("Livre");
    let series = row["seriesName"]
        .as_str()
        .or(row["series"].as_str())
        .unwrap_or("");
    Ok(json!({
        "title": title.chars().take(150).collect::<String>(),
        "subtitle": series.chars().take(120).collect::<String>(),
        "stamp": stamp,
        "year": row["publishedYear"].as_i64().or(row["year"].as_i64()),
        "pages": row["pageCount"].as_i64(),
        "ref": gallery_ref(&format!("book:{library}:{id}")),
        "cover": art::book_cover(ctx, &id.to_string()),
    }))
}

fn book_source(ctx: &Context, now: i64) -> Result<Value> {
    let books = book_permissions(ctx).ok_or("unavailable")?;
    let ctx = &ctx.budget(45);
    let (day, midnight, _) = day_info(now)?;
    let inventory = ctx
        .api("bookorbit", "/api/v1/libraries")
        .inspect_err(|&reason| {
            if reason == "auth" {
                ctx.cache.invalidate("bookorbit_");
            }
        })?;
    let libraries = inventory.as_array().ok_or("invalid BookOrbit libraries")?;
    let mut selected = Vec::new();
    let mut ids = Map::new();
    let mut conflict = None;
    for (name, id) in books.libraries() {
        match book_group(libraries, name, id) {
            Ok(library) => {
                ids.insert(name.into(), json!(id));
                selected.push((BookOrbit::group(name), id, library));
            }
            Err(reason) if conflict.is_none() || reason == LIBRARY_MISMATCH => {
                conflict = Some(reason)
            }
            Err(_) => {}
        }
    }

    // Une ancienne liste de numéros ne garantit pas les associations actuelles.
    // Valider les paires avant de consulter les pages ou les vignettes en cache.
    let ids = Value::Object(ids);
    let previous = ctx.cache_get("bookorbit_library_ids");
    let trusted = previous
        .as_ref()
        .and_then(Value::as_object)
        .is_some_and(|pairs| pairs.iter().all(|(name, id)| ids.get(name) == Some(id)));
    let candidate = "bookorbit_pending_ids";
    let confirmed = previous.as_ref() == Some(&ids)
        || (selected.is_empty()
            && previous.is_none()
            && ctx
                .previous("cadrans.json")
                .is_some_and(|v| v["library_count"] == 0));
    let pending = ctx.cache_get(candidate).as_ref() == Some(&ids);
    if !trusted || (conflict.is_some() && !confirmed) {
        ctx.cache.invalidate("bookorbit_");
    }
    let mut counts = Map::new();
    let mut galleries = Vec::new();
    for (group, id, library) in selected {
        let (daily, newest) = match library_books(ctx, id, library, midnight, now) {
            Ok(result) => result,
            Err(reason) => {
                if conflict.is_some() || matches!(reason, "auth" | LIBRARY_MISMATCH) {
                    ctx.cache.invalidate("bookorbit_");
                    return Err(if reason == "auth" {
                        reason
                    } else {
                        LIBRARY_MISMATCH
                    });
                }
                return Err(reason);
            }
        };
        counts.insert(group.into(), json!(daily));
        galleries.push((group, id, newest));
    }
    // Ne jamais confirmer une réduction sur une lecture de pages incomplète.
    if let Some(reason) = conflict
        && !confirmed
        && !pending
    {
        ctx.cache.invalidate("bookorbit_");
        ctx.cache_put(candidate, ids, 3600);
        return Err(reason);
    }
    ctx.cache_put(candidate, Value::Null, 0);
    let mut groups = Map::new();
    for (group, id, newest) in galleries {
        let cards = newest
            .into_iter()
            .map(|(row, stamp)| book_card(ctx, id, row, stamp))
            .collect::<Result<Vec<_>>>()?;
        groups.insert(group.into(), Value::Array(cards));
    }
    ctx.cache_put("bookorbit_library_ids", ids, 86_400);
    Ok(
        json!({"bookorbit":{"day":day,"groups":groups,"counts":counts,
        "libraryCount":groups.len(),"partial":conflict.is_some()}}),
    )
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
    fn plex_access_denied_on_all_mandatory_pages_preserves_auth() {
        for reason in ["auth", "timeout"] {
            let ctx = Context::mock(180_000, move |_, path| {
                if path == "/library/sections" {
                    Ok(br#"<MediaContainer size="3"><Directory key="1" type="movie"/><Directory key="2" type="show"/><Directory key="3" type="artist"/></MediaContainer>"#.to_vec())
                } else {
                    Err(reason)
                }
            });
            let error = plex_source(&ctx, ctx.now()).unwrap_err();
            assert_eq!(error == "auth", reason == "auth");
        }
    }

    #[test]
    fn plex_access_loss_takes_priority_over_a_sibling_timeout() {
        let ctx = Context::mock(180_000, |_, path| {
            if path == "/library/sections" {
                Ok(br#"<MediaContainer size="3"><Directory key="1" type="movie"/><Directory key="2" type="movie"/><Directory key="3" type="show"/></MediaContainer>"#.to_vec())
            } else if path.contains("/2/all?") {
                Err("auth")
            } else {
                Err("timeout")
            }
        });
        let data = plex_source(&ctx, ctx.now()).unwrap();
        assert_eq!(data["additions"]["revokedGroups"], json!(["Films"]));
        assert_eq!(data["additions"]["counts"], json!({}));
    }

    #[test]
    fn plex_access_incomplete_inventory_never_confirms_a_removal() {
        for xml in [
            r#"<MediaContainer/>"#,
            r#"<MediaContainer size="0" offset="1"/>"#,
            r#"<MediaContainer size="1"><Video type="photo" key="3"/></MediaContainer>"#,
        ] {
            let ctx = Context::mock(180_000, move |_, path| {
                assert_eq!(path, "/library/sections");
                Ok(xml.as_bytes().to_vec())
            });
            ctx.cache_put("plex_sections:movie", json!(["1"]), 600);
            for _ in 0..2 {
                assert!(plex_source(&ctx, ctx.now()).is_err());
                assert!(ctx.cache_get("plex_sections:movie:pending").is_none());
            }
        }
    }

    #[test]
    fn plex_access_confirmed_last_section_removal_never_invents_zero() {
        let ctx = Context::mock(180_000, |_, path| {
            assert_eq!(path, "/library/sections");
            Ok(br#"<MediaContainer size="0"/>"#.to_vec())
        });
        assert!(plex_source(&ctx, ctx.now()).is_err());
        ctx.cache_put("plex_sections:movie", json!(["1"]), 600);
        assert!(plex_source(&ctx, ctx.now()).is_err());
        let data = plex_source(&ctx, ctx.now()).unwrap();
        assert_eq!(data["additions"]["revokedGroups"], json!(["Films"]));
        assert!(data["additions"]["groups"]["Films"].is_null());
        assert!(data["additions"]["counts"].get("Films").is_none());
    }

    #[test]
    fn plex_access_denied_on_an_optional_episode_page_keeps_verified_items() {
        let ctx = Context::mock(180_000, |_, path| {
            if path == "/library/sections" {
                Ok(
                    br#"<MediaContainer><Directory key="2" type="show"/></MediaContainer>"#
                        .to_vec(),
                )
            } else if path.contains("Start=0&") {
                Ok(br#"<MediaContainer totalSize="3"><Video type="episode" ratingKey="1" grandparentRatingKey="8" addedAt="179999"/><Video type="episode" ratingKey="2" grandparentRatingKey="8" addedAt="1"/></MediaContainer>"#.to_vec())
            } else {
                assert!(path.contains("Start=2&"));
                Err("auth")
            }
        });
        let data = plex_source(&ctx, ctx.now()).unwrap();
        assert_eq!(data["additions"]["counts"]["Séries"], 1);
        assert_eq!(data["additions"]["limitedGroups"], json!(["Séries"]));
        assert_eq!(
            data["additions"]["groups"]["Séries"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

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
    fn plex_refs_follow_the_film_series_or_album_without_exposing_keys() {
        let card = |kind, group, id, parent, title| {
            let ctx = Context::mock(180000, move |_, _| {
                let item = match kind {
                    1 => "movie",
                    4 => "episode",
                    _ => "album",
                };
                Ok(format!(r#"<MediaContainer totalSize="1"><Video type="{item}" title="{title}" ratingKey="{id}" grandparentRatingKey="{parent}" addedAt="179999"/></MediaContainer>"#).into_bytes())
            });
            let (cards, count, _) =
                plex_category(&ctx, ["1"].into_iter(), group, kind, 170000, 180000).unwrap();
            assert_eq!(count, 1);
            let card = &cards[0];
            assert!(!card.to_string().contains("hidden-"));
            assert!(card.get("_identity").is_none());
            let anchor = card["ref"].as_str().unwrap();
            assert_eq!(anchor.len(), 20);
            assert!(anchor.bytes().all(|b| b.is_ascii_hexdigit()));
            anchor.to_string()
        };
        let film = card(1, "Films", "hidden-1", "", "Horizon");
        let series = card(4, "Séries", "hidden-2", "hidden-1", "Épisode A");
        let album = card(9, "Albums", "hidden-1", "", "Horizon");
        assert_eq!(
            series,
            card(4, "Séries", "hidden-3", "hidden-1", "Épisode B")
        );
        assert_ne!(film, series);
        assert_ne!(film, album);
        assert_ne!(film, card(1, "Films", "hidden-2", "", "Horizon"));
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

    fn permissions() -> BookOrbit {
        BookOrbit {
            bd: Some(4),
            comics: Some(2),
            livres: Some(3),
            manga: Some(1),
            ..Default::default()
        }
    }

    #[test]
    fn unselected_libraries_change_neither_requests_nor_output() {
        use std::sync::{Arc, Mutex};
        let scan = |extras| {
            let paths = Arc::new(Mutex::new(Vec::new()));
            let calls = paths.clone();
            let ctx = Context::mock(180000, move |service, path| {
                assert_eq!(service, "bookorbit");
                calls.lock().unwrap().push(path.to_owned());
                let json = match path {
                    "/api/v1/libraries" => {
                        let mut libraries = vec![
                            json!({"id":1,"name":"Manga"}),
                            json!({"id":2,"name":"Comics"}),
                            json!({"id":3,"name":"Livres"}),
                            json!({"id":4,"name":"BD"}),
                        ];
                        if extras {
                            libraries
                                .insert(0, json!({"id":5,"name":"Livres audio","bookCount":8456}));
                            libraries.push(json!({"id":6,"name":"Inconnue","bookCount":9321}));
                        }
                        json!(libraries)
                    }
                    path if path.ends_with("/books") => {
                        let id: i64 = path.split('/').nth(4).unwrap().parse().unwrap();
                        json!({"page":0,"size":50,"total":1,"items":[
                            {"id":100+id,"title":"Le même titre","addedAt":179999}
                        ]})
                    }
                    _ => return Ok([b"RIFF".as_slice(), path.as_bytes()].concat()),
                };
                Ok(json.to_string().into_bytes())
            })
            .with_books(permissions());
            let data = read(&ctx, "bookorbit").unwrap();
            assert_eq!(
                data["bookorbit"]["counts"],
                json!({"BD":1,"Comics":1,"Livres":1,"Manga":1})
            );
            assert_eq!(data["bookorbit"]["libraryCount"], 4);
            assert_eq!(
                ctx.cache_get("bookorbit_library_ids"),
                Some(json!({"BD":4,"Comics":2,"Livres":3,"Manga":1}))
            );
            for id in 5..=6 {
                assert!(
                    ctx.cache_get(&format!("bookorbit_page:{id}:0:3000"))
                        .is_none()
                );
                assert!(
                    ctx.cache_get(&format!("bookorbit_cover:{}", 100 + id))
                        .is_none()
                );
            }
            let paths = paths.lock().unwrap().clone();
            assert_eq!(
                paths
                    .iter()
                    .filter(|s| s.ends_with("/books"))
                    .collect::<Vec<_>>(),
                [
                    "/api/v1/libraries/4/books",
                    "/api/v1/libraries/2/books",
                    "/api/v1/libraries/3/books",
                    "/api/v1/libraries/1/books"
                ]
            );
            assert_eq!(paths.len(), 9);
            (data, paths)
        };
        assert_eq!(scan(false), scan(true));
    }

    #[test]
    fn unscoped_cache_is_dropped_before_reading_any_book_or_cover() {
        for ids in [json!([4]), json!({"Comics":4})] {
            let ctx = Context::mock(180000, |_, path| {
                Ok(match path {
                    "/api/v1/libraries" => br#"[{"id":4,"name":"BD"}]"#.to_vec(),
                    "/api/v1/libraries/4/books" => br#"{"page":0,"size":50,"total":1,"items":[{"id":11,"title":"BD","addedAt":179999}]}"#.to_vec(),
                    "/api/v1/books/11/thumbnail" => b"RIFF-couverture".to_vec(),
                    _ => panic!("requête inattendue"),
                })
            }).with_books(BookOrbit { bd: Some(4), ..Default::default() });
            ctx.cache_put("bookorbit_library_ids", ids, 86400);
            ctx.cache_put("bookorbit_page:4:0:3000", json!({
                "total":1,"rows":[{"id":11,"title":"sentinelle","addedAt":179999}],"dates":[179999]
            }), 60);
            ctx.cache_put("bookorbit_cover:11", json!("sentinelle"), 3600);
            let d = read(&ctx, "bookorbit").unwrap();
            assert_eq!(d["bookorbit"]["groups"]["BD"][0]["title"], "BD");
            assert!(d["bookorbit"]["groups"]["BD"][0]["cover"].is_string());
            assert!(!d.to_string().contains("sentinelle"));
            assert!(ctx.cache_get("bookorbit_page:4:0:3000").is_some());
        }
    }

    #[test]
    fn bookorbit_explicit_library_names_keep_public_groups_and_exclude_other_rows() {
        let books: BookOrbit = serde_json::from_value(json!({
            "bandes_dessinees": 4, "comics": 2, "livres": 3, "mangas": 1
        }))
        .unwrap();
        let ctx = Context::mock(180000, |_, path| {
            let data = match path {
                "/api/v1/libraries" => json!([
                    {"id": 1, "name": "Mangas"}, {"id": 2, "name": "Comics"},
                    {"id": 3, "name": "Livres"}, {"id": 4, "name": "Bandes dessinées"},
                    {"id": 5, "name": "Livres audio"}, {"id": 6, "name": "Autre"}
                ]),
                "/api/v1/libraries/1/books"
                | "/api/v1/libraries/2/books"
                | "/api/v1/libraries/3/books"
                | "/api/v1/libraries/4/books" => json!({"page":0,"size":50,"total":0,"items":[]}),
                _ => panic!("bibliothèque hors sélection"),
            };
            Ok(data.to_string().into_bytes())
        })
        .with_books(books);
        let sample = book_source(&ctx, 180000).unwrap();
        assert_eq!(
            sample["bookorbit"]["counts"],
            json!({"BD":0,"Comics":0,"Livres":0,"Manga":0})
        );
        assert_eq!(
            sample["bookorbit"]["groups"],
            json!({"BD":[],"Comics":[],"Livres":[],"Manga":[]})
        );
        assert_eq!(
            ctx.cache_get("bookorbit_library_ids"),
            Some(json!({
                "Bandes dessinées":4, "Comics":2, "Livres":3, "Mangas":1
            }))
        );
    }

    #[test]
    fn bookorbit_explicit_library_names_refuse_fallback_and_ambiguity_before_loading() {
        for (settings, inventory) in [
            (json!({"mangas":1}), json!([{"id":1,"name":"Manga"}])),
            (
                json!({"mangas":1}),
                json!([{"id":1,"name":"Mangas","type":"AUDIOBOOK"}]),
            ),
            (
                json!({"mangas":1}),
                json!([{"id":1,"name":"Mangas"},{"id":2,"name":"Manga"}]),
            ),
            (
                json!({"manga":1}),
                json!([{"id":1,"name":"Manga"},{"id":2,"name":"Mangas"}]),
            ),
            (json!({"bandes_dessinees":1}), json!([{"id":1,"name":"BD"}])),
            (
                json!({"bandes_dessinees":1}),
                json!([{"id":1,"name":"Bandes dessinées"},{"id":2,"name":"Bandes dessinées"}]),
            ),
            (
                json!({"bandes_dessinees":1}),
                json!([{"id":1,"name":"Bandes dessinées"},{"id":1,"name":"Livres audio"}]),
            ),
            (
                json!({"bandes_dessinees":1}),
                json!([{"id":1,"name":"Livres audio"}]),
            ),
        ] {
            let ctx = Context::mock(180000, move |_, path| {
                assert_eq!(path, "/api/v1/libraries");
                Ok(inventory.to_string().into_bytes())
            })
            .with_books(serde_json::from_value(settings).unwrap());
            ctx.cache_put("bookorbit_cover:77", json!("interdit"), 3600);
            assert_eq!(book_source(&ctx, 180000), Err(LIBRARY_MISMATCH));
            assert!(ctx.cache_get("bookorbit_cover:77").is_none());
        }
    }

    #[test]
    fn ambiguous_or_reassigned_libraries_revoke_pages_covers_and_counts() {
        for libraries in [
            json!([{"id":7,"name":"Manga"}]),
            json!([{"id":1,"name":"Manga"},{"id":1,"name":"Livres audio"}]),
            json!([{"id":1,"name":"Manga"},{"id":2,"name":"Manga"}]),
            json!([{"id":1,"name":"Manga","type":"AUDIOBOOK"}]),
            json!([{"id":1,"name":"Manga","mediaType":"audio"}]),
        ] {
            let ctx = Context::mock(180000, move |_, path| {
                assert_eq!(path, "/api/v1/libraries");
                Ok(libraries.to_string().into_bytes())
            })
            .with_books(BookOrbit {
                manga: Some(1),
                ..Default::default()
            });
            ctx.cache_put("bookorbit_library_ids", json!({"Manga":1}), 86400);
            ctx.cache_put(
                "bookorbit_page:1:0:3000",
                json!({"total":0,"rows":[],"dates":[]}),
                60,
            );
            ctx.cache_put("bookorbit_cover:99", json!("sentinelle"), 3600);
            assert_eq!(book_source(&ctx, 180000), Err("BookOrbit library mismatch"));
            assert!(ctx.cache_get("bookorbit_library_ids").is_none());
            assert!(ctx.cache_get("bookorbit_page:1:0:3000").is_none());
            assert!(ctx.cache_get("bookorbit_cover:99").is_none());
            assert_eq!(ctx.cache_get("bookorbit_pending_ids"), Some(json!({})));
            let confirmed = book_source(&ctx, 180300).unwrap();
            assert_eq!(confirmed["bookorbit"]["counts"], json!({}));
            assert_eq!(confirmed["bookorbit"]["groups"], json!({}));
            assert_eq!(confirmed["bookorbit"]["partial"], true);
        }
    }

    #[test]
    fn foreign_page_or_book_is_never_cached_or_illustrated() {
        for page in [
            json!({"page":0,"size":50,"total":0,"libraryId":5,"items":[]}),
            json!({"page":0,"size":50,"total":1,"items":[{"id":18,"libraryId":5,"addedAt":179999}]}),
            json!({"page":0,"size":50,"total":1,"items":[{"id":18,"type":"Audiobook","addedAt":179999}]}),
        ] {
            let ctx = Context::mock(180000, move |_, path| match path {
                "/api/v1/libraries" => Ok(br#"[{"id":4,"name":"BD"}]"#.to_vec()),
                "/api/v1/libraries/4/books" => Ok(page.to_string().into_bytes()),
                _ => panic!("aucune vignette attendue"),
            })
            .with_books(BookOrbit {
                bd: Some(4),
                ..Default::default()
            });
            assert_eq!(book_source(&ctx, 180000), Err("BookOrbit library mismatch"));
            assert!(ctx.cache_get("bookorbit_page:4:0:3000").is_none());
            assert!(ctx.cache_get("bookorbit_library_ids").is_none());
        }
    }

    #[test]
    fn permission_loss_takes_priority_over_sibling_failure_and_keeps_auth() {
        for cause in ["timeout", "auth"] {
            let ctx = Context::mock(180000, move |_, path| {
                if path == "/api/v1/libraries" {
                    return Ok(br#"[{"id":1,"name":"Livres audio"},{"id":4,"name":"BD"}]"#.to_vec());
                }
                assert_eq!(path, "/api/v1/libraries/4/books");
                Err(cause)
            })
            .with_books(BookOrbit {
                manga: Some(1),
                bd: Some(4),
                ..Default::default()
            });
            ctx.cache_put("bookorbit_library_ids", json!({"Manga":1,"BD":4}), 86400);
            ctx.cache_put("bookorbit_cover:22", json!("sentinelle"), 3600);
            let expected = if cause == "auth" {
                "auth"
            } else {
                "BookOrbit library mismatch"
            };
            assert_eq!(book_source(&ctx, 180000), Err(expected));
            assert!(ctx.cache_get("bookorbit_cover:22").is_none());
            assert!(ctx.cache_get("bookorbit_pending_ids").is_none());
        }
    }

    #[test]
    fn shared_books_only_take_one_place_in_the_gallery() {
        let ctx = Context::mock(100, |_, path| {
            let data = if path.ends_with("/libraries") {
                json!([{"id":2,"name":"Comics"},{"id":4,"name":"BD"}])
            } else if path.ends_with("/books") {
                json!({"page":0,"size":50,"total":2,"items":[
                    {"id":12,"title":"A","addedAt":91},{"id":13,"title":"B","addedAt":90}
                ]})
            } else {
                return Err("unavailable");
            };
            Ok(data.to_string().into_bytes())
        })
        .with_books(BookOrbit {
            bd: Some(4),
            comics: Some(2),
            ..Default::default()
        });
        let data = read(&ctx, "bookorbit").unwrap();
        let cards = data["bookorbit"]["groups"]["Comics"].as_array().unwrap();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[1]["title"], "B");
        assert_eq!(data["bookorbit"]["counts"]["Comics"], 2);
        let bd = &data["bookorbit"]["groups"]["BD"];
        assert_eq!(bd.as_array().unwrap().len(), 2);
        assert_eq!(bd[0]["title"], cards[0]["title"]);
        assert_ne!(bd[0]["ref"], cards[0]["ref"]);
        assert_eq!(data["bookorbit"]["counts"]["BD"], 2);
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
        })
        .with_books(BookOrbit {
            comics: Some(1),
            ..Default::default()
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
        })
        .with_books(BookOrbit {
            bd: Some(1),
            livres: Some(2),
            ..Default::default()
        });
        ctx.cache_put("bookorbit_library_ids", json!({"BD":1}), 86400);
        assert_eq!(book_source(&ctx, 100), Err("catalog"));
        assert_eq!(
            ctx.cache_get("bookorbit_library_ids"),
            Some(json!({"BD":1}))
        );
    }
    #[test]
    fn one_group_counts_unique_books_across_midnight_and_rejects_duplicate_rows() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let now = 180000;
        let (_, midnight, _) = day_info(now).unwrap();
        for duplicate in [false, true] {
            let counter = AtomicU64::new(0);
            let ctx = Context::mock(now, move |_, path| {
                if path.ends_with("/libraries") {
                    return Ok(br#"[{"id":4,"name":"BD","bookCount":73}]"#.to_vec());
                }
                if path.ends_with("/thumbnail") {
                    assert!(!duplicate);
                    return Err("unavailable");
                }
                assert_eq!(path, "/api/v1/libraries/4/books");
                let page = counter.fetch_add(1, Ordering::Relaxed);
                assert!(page < 2);
                let items = (50 * page..73.min(50 * (page + 1)))
                    .map(|i| {
                        let date = if i < 2 {
                            now + 1
                        } else if i < 67 {
                            midnight
                        } else {
                            midnight - 1
                        };
                        json!({"id":if duplicate && i == 51 {51} else {i+1}, "addedAt":date})
                    })
                    .collect::<Vec<_>>();
                Ok(json!({"page":page,"size":50,"total":73,"items":items})
                    .to_string()
                    .into_bytes())
            })
            .with_books(BookOrbit {
                bd: Some(4),
                ..Default::default()
            });
            let data = read(&ctx, "bookorbit");
            if duplicate {
                assert_eq!(data, Err("catalog"));
            } else {
                let d = data.unwrap();
                assert_eq!(d["bookorbit"]["counts"]["BD"], 65);
                assert_eq!(d["bookorbit"]["groups"]["BD"].as_array().unwrap().len(), 6);
            }
        }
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
        })
        .with_books(BookOrbit {
            comics: Some(1),
            ..Default::default()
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
    fn finish_discards_foreign_groups_and_never_totals_their_counts() {
        let (day, _, _) = day_info(180000).unwrap();
        let mut data = json!({
            "additions":{"day":day,"groups":{"Films":[],"Manga":["interdit"]},"counts":{"Films":1,"Manga":20}},
            "bookorbit":{"day":day,"groups":{"BD":[],"Mangas":[],"Livres audio":[],"Films":["interdit"]},
                "counts":{"BD":2,"Mangas":3,"Livres audio":4,"Films":10},"libraryCount":4}
        });
        finish(&mut data, 180000);
        assert_eq!(data["additions"]["_gallery"], json!({"Films":[],"BD":[]}));
        assert_eq!(data["additions"]["counts"], json!({"Films":1,"BD":2}));
        assert_eq!(data["additions"]["today"], 3);
        assert!(data.get("library_count").is_none());
    }

    #[test]
    fn an_orphan_counter_cannot_make_a_complete_summary() {
        let (day, _, _) = day_info(180000).unwrap();
        let mut data = json!({
            "additions":{"day":day,"groups":{"Films":[]},"counts":{"Films":2,"Séries":5}},
            "bookorbit":{"day":day,"groups":{},"counts":{}}
        });
        finish(&mut data, 180000);
        assert!(data["additions"]["today"].is_null());
        assert_eq!(data["additions"]["partial"], true);
        assert_eq!(data["additions"]["counts"], json!({"Films":2}));
    }

    #[test]
    fn invalid_timestamps_do_not_parse_as_dates() {
        assert_eq!(stamp(&json!("bad")), None);
        assert!(crate::parse_day("2026-99-99").is_err());
    }
}

#[test]
fn confirms_empty_library_list_without_inventing_book_counts() {
    let make = |now| {
        Context::mock(now, |_, _| Ok(b"[]".to_vec())).with_books(BookOrbit {
            bd: Some(1),
            livres: Some(2),
            ..Default::default()
        })
    };
    let mut ctx = make(180000);
    let tmp = tempfile::tempdir().unwrap();
    ctx.output = tmp.path().into();
    let index = tmp.path().join("cadrans.json");
    std::fs::write(&index, br#"{"library_count":2}"#).unwrap();
    assert!(book_source(&ctx, 180000).is_err());
    let mut data = book_source(&ctx, 180300).unwrap();
    // Une liste vide confirmée ne prouve pas qu’une bibliothèque absente est vide.
    assert_eq!(data["bookorbit"]["counts"], json!({}));
    assert_eq!(data["bookorbit"]["groups"], json!({}));
    assert_eq!(data["bookorbit"]["partial"], true);
    data["additions"] = json!({"day":data["bookorbit"]["day"],"groups":{},"counts":{}});
    finish(&mut data, 180300);
    assert_eq!(data["library_count"], 0);
    assert!(data["additions"]["today"].is_null());
    std::fs::write(index, data.to_string()).unwrap();
    let mut fresh = make(180600);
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
    })
    .with_books(BookOrbit {
        bd: Some(1),
        livres: Some(2),
        ..Default::default()
    });
    ctx.cache_put("bookorbit_library_ids", json!({"BD":1,"Livres":2}), 86400);
    assert_eq!(book_source(&ctx, 180000), Err("BookOrbit library missing"));
    // La sélection réduite reste à confirmer et la précédente est révoquée.
    assert_eq!(ctx.cache_get("bookorbit_library_ids"), None);
    assert_eq!(
        ctx.cache_get("bookorbit_pending_ids"),
        Some(json!({"Livres":2}))
    );
    let d = book_source(&ctx, 180030).unwrap();
    assert_eq!(d["bookorbit"]["libraryCount"], 1);
    assert_eq!(d["bookorbit"]["partial"], true);
    assert_eq!(d["bookorbit"]["counts"], json!({"Livres":0}));
    assert_eq!(d["bookorbit"]["groups"], json!({"Livres":[]}));
    assert_eq!(
        ctx.cache_get("bookorbit_library_ids"),
        Some(json!({"Livres":2}))
    );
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
    })
    .with_books(BookOrbit {
        bd: Some(1),
        ..Default::default()
    });
    assert_eq!(book_source(&ctx, ctx.now()), Err("catalog"));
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
                        .map(|i| json!({"id":i,"name":if i == 1 {"BD"} else {"Comics"},"bookCount":0}))
                        .collect::<Vec<_>>()
                )
            } else {
                json!({"page":0,"size":50,"total":0,"items":[]})
            };
            Ok(value.to_string().into_bytes())
        }).with_books(BookOrbit { bd: Some(1), comics: Some(2), ..Default::default() });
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
fn book_group_rejects_missing_names_and_renames_without_reclassification() {
    for name in [
        Value::Null,
        json!(2),
        json!("  "),
        json!("Comics"),
        json!("Mangas"),
        json!("Romans"),
        json!("Livres audio"),
        json!("Manga audio"),
        json!("BD"),
        json!("manga"),
        json!(" Manga "),
    ] {
        let ctx = Context::mock(180000, move |_, path| {
            assert_eq!(path, "/api/v1/libraries");
            Ok(json!([{"id":1,"name":name}]).to_string().into_bytes())
        })
        .with_books(BookOrbit {
            manga: Some(1),
            ..Default::default()
        });
        assert_eq!(book_source(&ctx, 180000), Err("BookOrbit library mismatch"));
        let data = book_source(&ctx, 180300).unwrap();
        assert_eq!(data["bookorbit"]["partial"], true);
        assert_eq!(data["bookorbit"]["counts"], json!({}));
        assert_eq!(data["bookorbit"]["groups"], json!({}));
    }
}
