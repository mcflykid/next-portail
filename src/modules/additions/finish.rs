use super::{Map, Value, day_info, json};
pub fn finish(data: &mut Value, now: i64) {
    let Ok((day, _, _)) = day_info(now) else {
        return;
    };
    let mut groups = Map::new();
    let mut counts = Map::new();
    let mut complete = true;
    let mut library_count = None;
    const PLEX: &[&str] = &["Films", "Séries", "Albums"];
    const BOOKS: &[&str] = &["BD", "Comics", "Livres", "Manga"];
    for (source, names) in [("additions", PLEX), ("bookorbit", BOOKS)] {
        let Some(part) = data.get(source) else {
            complete = false;
            continue;
        };
        let current = part["day"].as_str() == Some(&day);
        complete &= current && part["partial"] != true && part["groups"].is_object();
        let mut selected = 0;
        // Les dernières affiches restent valables à minuit, les totaux du jour changent.
        for &name in names {
            let Some(items) = part["groups"].get(name) else {
                complete &= part["counts"].get(name).is_none();
                continue;
            };
            selected += 1;
            groups.insert(name.into(), items.clone());
            if current && let Some(n) = part["counts"][name].as_u64() {
                counts.insert(name.into(), json!(n));
            } else {
                complete = false;
            }
        }
        if source == "bookorbit" {
            library_count = part["libraryCount"].as_u64().filter(|n| *n == selected);
        }
    }
    let today = complete.then(|| {
        counts
            .values()
            .filter_map(Value::as_u64)
            .fold(0u64, u64::saturating_add)
    });
    let limited = data["additions"]["limitedGroups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| PLEX.contains(name) && groups.contains_key(*name))
        .collect::<Vec<_>>();
    let mut merged =
        json!({"day":day,"counts":counts,"today":today,"partial":!complete,"_gallery":groups});
    if !limited.is_empty() {
        merged["limitedGroups"] = json!(limited);
    }
    if let Some(o) = data.as_object_mut() {
        o.remove("bookorbit");
        o.remove("library_count");
        if let Some(count) = library_count {
            o.insert("library_count".into(), json!(count));
        }
        o.insert("additions".into(), merged);
    }
}
