use super::{BTreeSet, Map, Value, day_info, json};
pub fn finish(data: &mut Value, now: i64) {
    let Ok((day, _, _)) = day_info(now) else {
        return;
    };
    let mut groups = Map::new();
    let mut counts = Map::new();
    let mut complete = true;
    let mut library_count = None;
    for source in ["additions", "bookorbit"] {
        let Some(part) = data.get(source) else {
            complete = false;
            continue;
        };
        complete &= part["partial"] != true;
        // Les dernières affiches restent valables à minuit, les totaux du jour changent.
        if let Some(values) = part["groups"].as_object() {
            groups.extend(values.clone());
        }
        if source == "bookorbit" {
            library_count = part["libraryCount"].as_u64();
        }
        if part["day"].as_str() == Some(&day) {
            if let Some(values) = part["counts"].as_object() {
                counts.extend(values.clone());
            }
        } else {
            complete = false;
        }
    }
    if data.get("additions").is_none() || data.get("bookorbit").is_none() {
        complete = false;
    }
    complete &= counts.keys().collect::<BTreeSet<_>>() == groups.keys().collect::<BTreeSet<_>>();
    let today = if complete {
        counts
            .values()
            .filter_map(Value::as_u64)
            .fold(0u64, u64::saturating_add)
    } else {
        0
    };
    let mut merged = json!({"day":day,"counts":counts,"today":if complete { Some(today) } else { None::<u64> },"partial":!complete,"_gallery":groups});
    if let Some(groups) = data["additions"]["limitedGroups"]
        .as_array()
        .filter(|v| !v.is_empty())
    {
        merged["limitedGroups"] = json!(groups);
    }
    if let Some(o) = data.as_object_mut() {
        o.remove("bookorbit");
        if let Some(count) = library_count {
            o.insert("library_count".into(), json!(count));
        }
        o.insert("additions".into(), merged.take());
    }
}
