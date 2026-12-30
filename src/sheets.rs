//! Deuxième frontière de publication. Les six fichiers de détail suivent le
//! même filtrage au démarrage depuis SQLite et après chaque collecte.
use crate::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

fn plain(value: &Value, limit: usize) -> Option<&str> {
    value.as_str().filter(|s| {
        s.chars().count() <= limit && !s.chars().any(|c| c.is_control() && !c.is_whitespace())
    })
}

fn fields(item: &Value, text: &[&str], numbers: &[&str], flags: &[&str]) -> Value {
    let mut out = crate::public::fields(item, numbers, flags);
    for &name in text {
        if let Some(value) = plain(&item[name], 180) {
            out[name] = json!(value)
        }
    }
    out
}

fn opaque(item: &Value, view: &mut Value, key: &str, len: usize) {
    if let Some(text) = item[key].as_str().filter(|s| {
        s.len() == len
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }) {
        view[key] = json!(text)
    }
}

// Une signature de fichier ne garantit pas l’absence de commentaire, de GPS,
// d’aperçu EXIF ou de données après la fin de l’image. À la publication comme
// à la reprise, seul le rendu des pixels franchit cette frontière.
fn pixels(source: &[u8]) -> Option<Vec<u8>> {
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
    use std::io::Cursor;
    let format = image::guess_format(source).ok()?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(16 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(source), format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    if decoder.total_bytes() > 8 * 1024 * 1024 {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    for side in [1024, 512, 256] {
        if image.width().max(image.height()) > side {
            image = image.thumbnail(side, side);
        }
        let mut target = Vec::new();
        if image.color().has_alpha() {
            image
                .write_to(&mut Cursor::new(&mut target), ImageFormat::Png)
                .ok()?;
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut target, 92)
                .encode_image(&image)
                .ok()?;
        }
        if target.len() <= 180_000 {
            return Some(target);
        }
    }
    None
}

fn illustration(value: &Value) -> Value {
    value
        .as_str()
        .filter(|s| s.len() <= 240_000)
        .and_then(|text| STANDARD.decode(text).ok())
        .and_then(|source| pixels(&source))
        .map_or(Value::Null, |bytes| Value::String(STANDARD.encode(bytes)))
}

fn weather(source: &Value) -> Value {
    let mut view = fields(
        source,
        &[],
        &["code", "temp", "feels", "time", "updated", "high", "low"],
        &["day"],
    );
    let date = |s: &str| crate::parse_day(s).is_ok();
    if let Some(day) = source["date"].as_str().filter(|s| date(s)) {
        view["date"] = json!(day)
    }
    view["celebration"] = json!(plain(&source["celebration"], 64));
    let mut sun = json!({});
    if let Some(map) = source["sun"].as_object() {
        for (day, pair) in map {
            if date(day)
                && pair
                    .as_array()
                    .is_some_and(|v| v.len() == 2 && v.iter().all(Value::is_i64))
            {
                sun[day] = pair.clone()
            }
        }
    }
    view["sun"] = sun;
    view["hours"] = Value::Array(
        source["hours"]
            .as_array()
            .into_iter()
            .flatten()
            .take(24)
            .map(|row| fields(row, &[], &["time", "temp", "code", "rain"], &["day"]))
            .collect(),
    );
    view
}

fn gallery(ctx: &Context, source: &Value) -> Value {
    let mut view = json!({});
    for group in crate::public::gallery_groups(ctx) {
        if let Some(items) = source.get(group) {
            view[group] = match items.as_array() {
                Some(rows) => Value::Array(
                    rows.iter()
                        .take(6)
                        .map(|row| {
                            let mut entry = fields(
                                row,
                                &["title", "subtitle"],
                                &["stamp", "year", "pages"],
                                &[],
                            );
                            entry["cover"] = illustration(&row["cover"]);
                            opaque(row, &mut entry, "ref", 20);
                            entry
                        })
                        .collect(),
                ),
                None => Value::Null,
            }
        }
    }
    view
}

fn session(row: &Value) -> Value {
    let mut view = fields(
        row,
        &[
            "title",
            "album",
            "artist",
            "trackTitle",
            "year",
            "quality",
            "number",
            "series",
            "episode",
            "resolution",
            "range",
            "audio",
        ],
        &["duration", "bitrate"],
        &["music", "movie", "buffering"],
    );
    if let Some(mode @ ("direct" | "transcode" | "stream")) = row["mode"].as_str() {
        view["mode"] = json!(mode);
    }
    opaque(row, &mut view, "streamRef", 16);
    for name in ["cover", "art"] {
        view[name] = illustration(&row[name])
    }
    view
}

fn request(row: &Value) -> Value {
    let mut view = fields(row, &["title"], &["percent"], &["series", "stalled"]);
    if let Some(status @ ("pending" | "available" | "partial" | "processing")) =
        row["status"].as_str()
    {
        view["status"] = json!(status)
    }
    view["cover"] = illustration(&row["cover"]);
    view
}

fn release(row: &Value) -> Result<Value> {
    let date = crate::string(&row[0])?;
    crate::parse_day(date)?;
    let kind = match row[1].as_str() {
        Some(kind @ ("Épisode" | "Film")) => kind,
        _ => return Err("invalid"),
    };
    Ok(json!([
        date,
        kind,
        plain(&row[2], 120).unwrap_or_default(),
        illustration(&row[3])
    ]))
}

pub(crate) fn project(ctx: &Context, key: &str, sheet: &Value) -> Result<Value> {
    match key {
        "weather" if sheet.is_object() => Ok(weather(sheet)),
        "additions" if sheet.is_object() => Ok(gallery(ctx, sheet)),
        "downloads" => Ok(Value::Array(
            crate::rows(sheet)?.iter().map(|_| json!({})).collect(),
        )),
        "plex" => Ok(Value::Array(
            crate::rows(sheet)?.iter().map(session).collect(),
        )),
        "requests" => Ok(Value::Array(
            crate::rows(sheet)?.iter().map(request).collect(),
        )),
        "releases" => Ok(Value::Array(
            crate::rows(sheet)?
                .iter()
                .map(release)
                .collect::<Result<_>>()?,
        )),
        _ => Err("invalid"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    const HIDDEN: &str = "private-sentinel-test";
    fn clean(value: &Value) {
        assert!(!value.to_string().contains(HIDDEN));
    }

    #[test]
    fn galleries_drop_unlisted_groups_and_unknown_attributes() {
        let mut ctx = Context::offline();
        ctx.active = Some(Arc::new(
            [
                "additions".to_string(),
                "radarr".to_string(),
                "bookorbit".to_string(),
            ]
            .into(),
        ));
        let mut config = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        config.bookorbit = Some(crate::settings::BookOrbit {
            bd: Some(21),
            comics: None,
            livres: None,
            manga: Some(30),
        });
        ctx.settings = Some(Arc::new(config));
        let input = json!({"BD":[{"title":"L'île","pages":123,"_bookId":HIDDEN,"cover":HIDDEN,"ref":HIDDEN}],
            "Manga":[{"title":"Pluie","unknown":HIDDEN,"ref":"aabbccddeeff12345678"}],
            "Comics":[{"title":HIDDEN}], "Mangas":[{"title":HIDDEN}],
            "Livres":[{"title":HIDDEN}], "Films":[{"title":"Bagatelle","stamp":100}],
            "Albums":[{"title":HIDDEN}],"Livres audio":[{"title":HIDDEN}],"Nouveautés":[{"title":HIDDEN}]});
        let view = project(&ctx, "additions", &input).unwrap();
        clean(&view);
        assert_eq!(view.as_object().unwrap().len(), 3);
        assert_eq!(view["BD"][0]["title"], "L'île");
        assert_eq!(view["Manga"][0]["ref"], "aabbccddeeff12345678");
        assert_eq!(view["Films"][0]["stamp"], 100);
        assert_eq!(view["BD"][0]["pages"], 123);
    }

    #[test]
    fn no_unknown_details_even_after_restoring_a_private_sheet() {
        let ctx = Context::offline();
        for key in ["requests", "plex", "downloads"] {
            let private = json!([{"title":"Bagatelle","mode":"direct","duration":12,
                "position":HIDDEN,"streamRef":HIDDEN,"address":HIDDEN,"service":HIDDEN,
                "cover":HIDDEN,"art":HIDDEN,"year":{"detail":HIDDEN},"size":HIDDEN}]);
            let view = project(&ctx, key, &private).unwrap();
            clean(&view);
            if key == "downloads" {
                assert_eq!(view, json!([{}]));
            } else {
                assert_eq!(view[0]["title"], "Bagatelle")
            }
        }
        let private = json!([["2026-03-04", "Film", "Réserve", HIDDEN, HIDDEN]]);
        assert_eq!(
            project(&ctx, "releases", &private).unwrap(),
            json!([["2026-03-04", "Film", "Réserve", null]])
        );
        assert!(project(&ctx, "private", &json!({"service":"no"})).is_err());
    }

    #[test]
    fn remove_jpeg_metadata_and_trailing_data_from_live_and_restored_images() {
        let jpeg = include_bytes!("demo-art/501.jpg");
        let mut tainted = jpeg[..2].to_vec();
        for marker in [0xe1, 0xed, 0xfe] {
            tainted.extend([0xff, marker]);
            tainted.extend(((HIDDEN.len() + 2) as u16).to_be_bytes());
            tainted.extend(HIDDEN.as_bytes());
        }
        tainted.extend(&jpeg[2..]);
        tainted.extend(HIDDEN.as_bytes());
        let img = STANDARD.encode(tainted);
        let mut source = json!([{"title":"Affiche","cover":img,"art":img}]);
        let ctx = Context::offline();
        for _ in 0..2 {
            let frame = project(&ctx, "plex", &source).unwrap();
            for key in ["cover", "art"] {
                let bytes = STANDARD.decode(frame[0][key].as_str().unwrap()).unwrap();
                assert!(
                    !bytes
                        .windows(HIDDEN.len())
                        .any(|bytes| bytes == HIDDEN.as_bytes())
                );
            }
            source = serde_json::from_slice(&serde_json::to_vec(&source).unwrap()).unwrap();
        }
        for truncated in [
            &jpeg[..12],
            b"RIFFaaaaWEBP".as_slice(),
            b"\x89PNG\r\n\x1a\n".as_slice(),
        ] {
            assert_eq!(
                illustration(&json!(STANDARD.encode(truncated))),
                Value::Null
            );
        }
    }

    #[test]
    fn lossless_covers_keep_transparency_without_copying_metadata_or_large_frames() {
        use image::{DynamicImage, ImageFormat};
        use std::io::Cursor;
        for format in [ImageFormat::Png, ImageFormat::WebP] {
            for width in [24, 2049] {
                let mut encoded = Cursor::new(Vec::new());
                let img = DynamicImage::new_rgba8(width, 20);
                img.write_to(&mut encoded, format).unwrap();
                encoded.get_mut().extend(HIDDEN.as_bytes());
                let result = pixels(encoded.get_ref());
                if width == 2049 {
                    assert!(result.is_none());
                } else {
                    let bytes = result.unwrap();
                    assert!(
                        !bytes
                            .windows(HIDDEN.len())
                            .any(|bytes| bytes == HIDDEN.as_bytes())
                    );
                    let output = image::load_from_memory(&bytes).unwrap();
                    assert_eq!(output.to_rgba8(), img.to_rgba8());
                }
            }
        }
    }

    #[test]
    fn weather_does_not_export_location_or_arbitrary_map_keys() {
        let ctx = Context::offline();
        let data = json!({"temp":18,"lat":HIDDEN,"lon":HIDDEN,"name":HIDDEN,
            "sun":{"2026-10-25":[123,456],(HIDDEN):[1,2],"2026-10-26":[1,2,HIDDEN]},
            "hours":[{"time":123,"temp":17,"token":HIDDEN}],"date":"2026-10-25"});
        let view = project(&ctx, "weather", &data).unwrap();
        clean(&view);
        assert_eq!(view["hours"][0]["time"], 123);
        assert_eq!(view["sun"], json!({"2026-10-25":[123,456]}));
    }
}
