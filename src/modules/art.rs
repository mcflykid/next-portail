use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::Context;

pub fn poster(ctx: &Context, app: &str, id: &str) -> Option<String> {
    if !ctx.poster_available(app) || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let key = format!("media_poster:{app}:{id}");
    if let Some(value) = ctx
        .cache_get(&key)
        .and_then(|v| v.as_str().map(str::to_owned))
    {
        return Some(value);
    }
    let bytes = ctx
        .bytes(app, &format!("/api/v3/MediaCover/{id}/poster-250.jpg"))
        .ok()?;
    if bytes.len() < 100_000 && bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        let value = STANDARD.encode(bytes);
        ctx.cache_put(&key, serde_json::json!(value), 86_400);
        Some(value)
    } else {
        None
    }
}

pub fn plex_image(ctx: &Context, path: &str, background: bool) -> Option<String> {
    let valid = path
        .strip_prefix("/library/metadata/")?
        .split('/')
        .collect::<Vec<_>>();
    if !(2..=3).contains(&valid.len())
        || valid.iter().any(|s| s.is_empty())
        || !valid[0].bytes().all(|b| b.is_ascii_digit())
        || !matches!(valid[1], "thumb" | "art")
        || valid
            .iter()
            .skip(2)
            .any(|s| !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let key = format!(
        "media_plex:{}:{path}",
        if background { "background" } else { "poster" }
    );
    if let Some(value) = ctx
        .cache_get(&key)
        .and_then(|v| v.as_str().map(str::to_owned))
    {
        return Some(value);
    }
    let dimensions = if background {
        "width=640&height=360"
    } else {
        "width=192&height=288"
    };
    let encoded = url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
    let bytes = ctx
        .bytes(
            "plex",
            &format!("/photo/:/transcode?{dimensions}&minSize=0&url={encoded}"),
        )
        .ok()?;
    let limit = if background { 131_072 } else { 65_536 };
    if bytes.len() <= limit && bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        let value = STANDARD.encode(bytes);
        ctx.cache_put(&key, serde_json::json!(value), 86_400);
        Some(value)
    } else {
        None
    }
}

pub fn first_image(ctx: &Context, paths: &[&str], background: bool) -> Option<String> {
    paths.iter().enumerate().find_map(|(i, path)| {
        if path.is_empty() || paths[..i].contains(path) {
            return None;
        }
        plex_image(ctx, path, background)
    })
}

pub fn cover(ctx: &Context, item: &roxmltree::Node<'_, '_>, background: bool) -> Option<String> {
    let kind = item.attribute("type")?;
    if !matches!(kind, "movie" | "episode" | "track" | "album" | "season") {
        return None;
    }
    let field = match (background, kind) {
        (true, "episode") => "grandparentArt",
        (true, _) => "art",
        (false, "track") => "parentThumb",
        (false, "episode") => "grandparentThumb",
        (false, _) => "thumb",
    };
    let fields = if background {
        [field, "art", "grandparentArt"]
    } else {
        [field, "thumb", "parentThumb"]
    };
    first_image(
        ctx,
        &fields.map(|key| item.attribute(key).unwrap_or("")),
        background,
    )
}

pub fn book_cover(ctx: &Context, id: &str) -> Option<String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let key = format!("bookorbit_cover:{id}");
    if let Some(value) = ctx
        .cache_get(&key)
        .and_then(|v| v.as_str().map(str::to_owned))
    {
        return Some(value);
    }
    let bytes = ctx
        .bytes("bookorbit", &format!("/api/v1/books/{id}/thumbnail"))
        .ok()?;
    let valid = bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"RIFF")
        || bytes.starts_with(b"\x89PNG");
    (valid && bytes.len() <= 180_000).then(|| {
        let value = STANDARD.encode(bytes);
        ctx.cache_put(&key, serde_json::json!(value), 3600);
        value
    })
}
