use serde_json::{Map, Value, json};

use super::art;
use crate::{Context, Result};

pub const SOURCES: &[(&str, u64)] = &[("plex", 5)];

pub fn active(ctx: &Context, _source: &str) -> bool {
    ctx.enabled("plex")
}

fn attr<'a>(node: &roxmltree::Node<'a, '_>, key: &str) -> &'a str {
    node.attribute(key).unwrap_or("")
}

fn number(node: &roxmltree::Node<'_, '_>, key: &str) -> Option<u64> {
    node.attribute(key)?.parse().ok()
}

// Repère éphémère pour le carrousel, renouvelé au redémarrage.
// Les identifiants Plex et ceux des utilisateurs ne quittent pas le collecteur.
fn stream_ref(session: &roxmltree::Node<'_, '_>) -> Option<String> {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::LazyLock;
    static LABELS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    let key = session
        .children()
        .find(|n| n.has_tag_name("Session"))
        .and_then(|n| n.attribute("id"))
        .filter(|v| !v.is_empty())
        .or_else(|| session.attribute("sessionKey").filter(|v| !v.is_empty()))?;
    Some(format!("{:016x}", LABELS.hash_one(key)))
}

fn selected_media<'a, 'input>(
    session: &roxmltree::Node<'a, 'input>,
) -> Option<roxmltree::Node<'a, 'input>> {
    session
        .children()
        .find(|n| n.has_tag_name("Media") && n.attribute("selected") == Some("1"))
        .or_else(|| session.children().find(|n| n.has_tag_name("Media")))
}

fn stream<'a, 'input>(
    media: &roxmltree::Node<'a, 'input>,
    kind: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    let streams = media
        .descendants()
        .filter(|n| n.has_tag_name("Stream") && n.attribute("streamType") == Some(kind));
    streams
        .clone()
        .find(|n| n.attribute("selected") == Some("1"))
        .or_else(|| streams.into_iter().next())
}

fn formats(
    media: Option<&roxmltree::Node<'_, '_>>,
    conversion: Option<&roxmltree::Node<'_, '_>>,
) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(media) = media else { return out };
    let video = stream(media, "1");
    let audio = stream(media, "2");
    let codec = conversion
        .and_then(|n| n.attribute("audioCodec"))
        .filter(|s| !s.is_empty())
        .or_else(|| {
            audio
                .and_then(|n| n.attribute("codec"))
                .filter(|s| !s.is_empty())
        })
        .or_else(|| media.attribute("audioCodec"))
        .unwrap_or("")
        .to_ascii_uppercase();
    let audio_label = match codec.as_str() {
        "TRUEHD" => "TrueHD",
        "EAC3" => "Dolby Digital Plus",
        "AC3" => "Dolby Digital",
        "DCA" | "DTS" => "DTS",
        _ if codec.chars().count() <= 12 && codec.chars().all(char::is_alphanumeric) => &codec,
        _ => "",
    };
    let atmos = conversion.and_then(|n| n.attribute("audioDecision")) != Some("transcode")
        && audio
            .and_then(|n| n.attribute("displayTitle"))
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("atmos");
    let audio_label = if atmos { "Dolby Atmos" } else { audio_label };
    out.insert("audio".into(), json!(audio_label));
    if conversion.and_then(|n| n.attribute("videoDecision")) == Some("transcode") {
        if let Some(height) = conversion
            .and_then(|n| n.attribute("height"))
            .filter(|v| v.len() <= 4 && v.bytes().all(|b| b.is_ascii_digit()))
        {
            out.insert("resolution".into(), json!(format!("{height}p")));
        }
        return out;
    }
    let range = video.and_then(|v| {
        if v.attribute("DOVIPresent") == Some("1") || v.attribute("DOVIProfile").is_some() {
            Some("Dolby Vision")
        } else if v
            .attribute("displayTitle")
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("hdr10")
        {
            Some("HDR10")
        } else {
            match v
                .attribute("colorTrc")
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "smpte2084" => Some("HDR"),
                "arib-std-b67" => Some("HLG"),
                "bt709" => Some("SDR"),
                _ => None,
            }
        }
    });
    if let Some(range) = range {
        out.insert("range".into(), json!(range));
    }
    out
}

// Une déclaration ambiguë ne permet pas de confirmer l'état du lecteur.
fn player_state<'a>(session: &roxmltree::Node<'a, '_>) -> Option<&'a str> {
    let mut players = session
        .children()
        .filter(|n| n.tag_name().name() == "Player");
    let player = players.next()?;
    if players.next().is_some()
        || player.tag_name().namespace().is_some()
        || player
            .attributes()
            .any(|a| a.name() == "state" && a.namespace().is_some())
    {
        return None;
    }
    player.attribute("state")
}

// Règle de lecture partagée par le catalogue et les consommateurs directs.
// Un état manquant ou non reconnu n'autorise aucun indicateur positif.
fn playback_flags(state: Option<&str>) -> [(String, Value); 3] {
    ["playing", "paused", "buffering"]
        .map(|name| (name.to_owned(), Value::Bool(state == Some(name))))
}

pub fn read(ctx: &Context, _source: &str) -> Result<Value> {
    let bytes = ctx.bytes("plex", "/status/sessions")?;
    let observed_at = ctx.now();
    // Le catalogue n'utilise que les états anonymes et le nombre de sessions.
    // L'appel direct au connecteur conserve les détails de lecture.
    let details = ctx.owners.is_none().then(|| ctx.budget(4));
    let text = std::str::from_utf8(&bytes).map_err(|_| "invalid XML")?;
    let doc = roxmltree::Document::parse(text).map_err(|_| "invalid XML")?;
    let root = doc.root_element();
    if !root.has_tag_name("MediaContainer")
        || root.tag_name().namespace().is_some()
        || root.attributes().any(|a| {
            a.name() == "error"
                || (matches!(a.name(), "size" | "totalSize") && a.namespace().is_some())
        })
    {
        return Err("invalid");
    }
    let mut known = 0;
    for node in root.children() {
        if node.is_element() {
            if node.tag_name().namespace().is_some()
                || !matches!(node.tag_name().name(), "Video" | "Track" | "Photo")
            {
                return Err("invalid");
            }
            known += 1;
        } else if node.is_text() && node.text().is_some_and(|s| !s.trim().is_empty()) {
            return Err("invalid");
        }
    }
    if ["size", "totalSize"].iter().any(|&field| {
        root.attribute(field)
            .is_some_and(|s| s.parse::<usize>() != Ok(known))
    }) {
        return Err("invalid");
    }
    let mut output = Vec::with_capacity(known);
    for session in root.children().filter(|n| n.is_element()) {
        let flags = playback_flags(player_state(&session));
        let Some(ctx) = details.as_ref() else {
            output.push(Value::Object(Map::from_iter(flags)));
            continue;
        };
        let kind = attr(&session, "type");
        let stream = stream_ref(&session);
        let metadata = if kind == "track" {
            let key = attr(&session, "ratingKey");
            let needs = attr(&session, "title").trim().is_empty()
                || (attr(&session, "parentThumb").is_empty() && attr(&session, "thumb").is_empty())
                || (attr(&session, "originalTitle").is_empty()
                    && (attr(&session, "grandparentTitle").is_empty()
                        || attr(&session, "grandparentTitle") == "Various Artists"));
            if needs && !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()) {
                ctx.bytes("plex", &format!("/library/metadata/{key}"))
                    .ok()
                    .and_then(|bytes| {
                        std::str::from_utf8(&bytes)
                            .ok()
                            .and_then(|xml| roxmltree::Document::parse(xml).ok())
                            .map(|doc| {
                                doc.descendants()
                                    .find(|n| {
                                        n.has_tag_name("Track")
                                            && n.attribute("ratingKey") == Some(key)
                                    })
                                    .map(|track| {
                                        [
                                            "title",
                                            "originalTitle",
                                            "grandparentTitle",
                                            "parentTitle",
                                            "parentThumb",
                                            "thumb",
                                            "year",
                                        ]
                                        .into_iter()
                                        .filter_map(|field| {
                                            track
                                                .attribute(field)
                                                .map(|value| (field, value.to_owned()))
                                        })
                                        .collect::<std::collections::BTreeMap<_, _>>()
                                    })
                                    .unwrap_or_default()
                            })
                    })
                    .unwrap_or_default()
            } else {
                std::collections::BTreeMap::new()
            }
        } else {
            std::collections::BTreeMap::new()
        };
        let meta = |key: &str| metadata.get(key).map(String::as_str).unwrap_or("");
        let conversion = session
            .children()
            .find(|n| n.has_tag_name("TranscodeSession"));
        let mode = if conversion.is_none() {
            "direct"
        } else if conversion.and_then(|n| n.attribute("videoDecision")) == Some("transcode")
            || conversion.and_then(|n| n.attribute("audioDecision")) == Some("transcode")
        {
            "transcode"
        } else {
            "stream"
        };
        let media = selected_media(&session);
        let mut detail = formats(media.as_ref(), conversion.as_ref());
        let basic = match kind {
            "movie" => "Film",
            "episode" => "Épisode",
            "track" => "Musique",
            _ => "Lecture Plex",
        };
        let title_value = if attr(&session, "title").trim().is_empty() {
            meta("title")
        } else {
            attr(&session, "title")
        };
        let mut title =
            if matches!(kind, "movie" | "episode" | "track") && !title_value.trim().is_empty() {
                title_value.trim().to_owned()
            } else {
                basic.to_owned()
            };
        if kind == "episode" {
            let season = attr(&session, "parentIndex");
            let index = attr(&session, "index");
            if season.bytes().all(|b| b.is_ascii_digit())
                && index.bytes().all(|b| b.is_ascii_digit())
                && !season.is_empty()
                && !index.is_empty()
            {
                title = format!("S{season:0>2}E{index:0>2} · {title}");
                detail.insert("number".into(), json!(format!("S{season:0>2}E{index:0>2}")));
            }
            detail.insert(
                "series".into(),
                json!(
                    attr(&session, "grandparentTitle")
                        .chars()
                        .take(120)
                        .collect::<String>()
                ),
            );
            detail.insert(
                "episode".into(),
                json!(
                    attr(&session, "title")
                        .chars()
                        .take(120)
                        .collect::<String>()
                ),
            );
        }
        let parent_title = if attr(&session, "parentTitle").is_empty() {
            meta("parentTitle")
        } else {
            attr(&session, "parentTitle")
        };
        if kind == "track" {
            detail.insert(
                "album".into(),
                json!(parent_title.chars().take(120).collect::<String>()),
            );
        }
        let parent = if kind == "track" && !attr(&session, "originalTitle").is_empty() {
            attr(&session, "originalTitle")
        } else if !attr(&session, "grandparentTitle").is_empty()
            && attr(&session, "grandparentTitle") != "Various Artists"
        {
            attr(&session, "grandparentTitle")
        } else if !meta("originalTitle").is_empty() {
            meta("originalTitle")
        } else if !meta("grandparentTitle").is_empty() {
            meta("grandparentTitle")
        } else {
            attr(&session, "grandparentTitle")
        };
        if kind == "track" {
            detail.insert(
                "artist".into(),
                json!(parent.chars().take(120).collect::<String>()),
            );
            detail.insert(
                "trackTitle".into(),
                json!(title.chars().take(180).collect::<String>()),
            );
        }
        if !parent.is_empty() && matches!(kind, "episode" | "track") {
            title = format!("{} · {title}", parent);
        }
        let album = attr(&session, "parentRatingKey");
        let fallback = if !album.is_empty() && album.bytes().all(|c| c.is_ascii_digit()) {
            format!("/library/metadata/{album}/thumb")
        } else {
            String::new()
        };
        let thumb = if kind == "track" {
            art::first_image(
                ctx,
                &[
                    attr(&session, "parentThumb"),
                    attr(&session, "thumb"),
                    meta("parentThumb"),
                    meta("thumb"),
                    &fallback,
                ],
                false,
            )
        } else {
            art::cover(ctx, &session, false)
        };
        let background = if kind == "track" {
            None
        } else {
            art::cover(ctx, &session, true)
        };
        let quality = media
            .as_ref()
            .and_then(|m| m.attribute("videoResolution"))
            .unwrap_or("");
        let quality = if quality.bytes().all(|b| b.is_ascii_digit()) && !quality.is_empty() {
            format!("{quality}p")
        } else if quality.bytes().all(|b| b.is_ascii_alphanumeric()) && !quality.is_empty() {
            quality.to_owned()
        } else if kind == "track" {
            media
                .as_ref()
                .and_then(|m| m.attribute("audioCodec"))
                .unwrap_or("")
                .to_ascii_uppercase()
        } else {
            String::new()
        };
        let mut value = json!({
            "title": title.chars().take(180).collect::<String>(), "cover": thumb, "art": background,
            "music": kind == "track", "movie": kind == "movie", "year": if attr(&session,"year").is_empty() { meta("year").chars().take(4).collect::<String>() } else { attr(&session,"year").chars().take(4).collect::<String>() },
            "bitrate": media.as_ref().and_then(|m| m.attribute("bitrate")).and_then(|s| s.parse::<u64>().ok()),
            "mode": mode,
            "quality": quality.chars().take(12).collect::<String>(),
            "position": number(&session,"viewOffset").unwrap_or(0) / 1000,
            "duration": number(&session,"duration").unwrap_or(0) / 1000,
        });
        if let Some(map) = value.as_object_mut() {
            map.extend(flags);
            if let Some(id) = stream {
                map.insert("streamRef".into(), json!(id));
            }
            map.extend(detail);
        }
        output.push(value);
    }
    let mut result = json!({"_observed_at": observed_at});
    result["plex"] = Value::Array(output);
    if output_len(&result) == 1
        && let Some(duration) = result["plex"][0]["duration"].as_u64()
    {
        result["playback"] = json!(duration);
    }
    Ok(result)
}

fn output_len(value: &Value) -> usize {
    value["plex"].as_array().map_or(0, Vec::len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_is_exclusive_and_independent_of_the_transport() {
        for state in [
            None,
            Some("playing"),
            Some("paused"),
            Some("buffering"),
            Some("error"),
        ] {
            let flags = playback_flags(state);
            for (key, value) in &flags {
                assert_eq!(*value, state == Some(key.as_str()));
            }
            assert!(flags.iter().filter(|(_, v)| *v == true).count() <= 1);
        }
    }

    #[test]
    fn keeps_session_order_independent_of_titles() {
        let ctx = Context::mock(1, |_, _| {
            Ok(br#"<MediaContainer><Video type="movie" title="Test"><Session id="first-private"/></Video><Video type="movie" title="Test" sessionKey="second-private"/></MediaContainer>"#.to_vec())
        });
        let one = read(&ctx, "plex").unwrap();
        let two = read(&ctx, "plex").unwrap();
        assert_eq!(one["_observed_at"], 1);
        assert!(one["plex"][0]["streamRef"].is_string());
        assert_ne!(one["plex"][0]["streamRef"], one["plex"][1]["streamRef"]);
        assert_eq!(one, two);
        assert!(!one.to_string().contains("private"));
    }

    #[test]
    fn chooses_selected_media_and_stream_mode() {
        let doc = roxmltree::Document::parse(r#"<Video><Media videoResolution="1080"><Part><Stream streamType="1" codec="h264" colorTrc="bt709"/></Part></Media><Media selected="1" videoResolution="2160"><Part><Stream streamType="1" selected="1" DOVIPresent="1"/></Part></Media></Video>"#).unwrap();
        let media = selected_media(&doc.root_element()).unwrap();
        assert_eq!(media.attribute("videoResolution"), Some("2160"));
        assert_eq!(formats(Some(&media), None)["range"], "Dolby Vision");
        assert_eq!(formats(Some(&media), None)["audio"], "");
    }

    #[test]
    fn session_errors_are_not_empty_sessions() {
        for xml in [
            "<Error/>",
            "<html/>",
            r#"<MediaContainer error="failed"/>"#,
            r#"<MediaContainer size="1"/>"#,
            r#"<MediaContainer size="0" totalSize="1"/>"#,
            r#"<MediaContainer totalSize="2"><Video/></MediaContainer>"#,
            r#"<MediaContainer totalSize="broken"/>"#,
            r#"<MediaContainer size="0"><Track/></MediaContainer>"#,
            r#"<MediaContainer size="1"><Other/></MediaContainer>"#,
            "<MediaContainer><Video/><Other/></MediaContainer>",
            "<MediaContainer><Error/></MediaContainer>",
            "<MediaContainer>erreur</MediaContainer>",
            "<MediaContainer><Video/><![CDATA[erreur]]></MediaContainer>",
            r#"<MediaContainer xmlns="urn:autre" size="0"/>"#,
            r#"<MediaContainer xmlns:x="urn:autre" x:size="1"/>"#,
            r#"<MediaContainer xmlns:x="urn:autre" size="1"><x:Video><Player state="playing"/></x:Video></MediaContainer>"#,
            r#"<MediaContainer xmlns:x="urn:autre"><Video/><x:Track/></MediaContainer>"#,
            r#"<MediaContainer><Photo xmlns="urn:autre"/></MediaContainer>"#,
        ] {
            let ctx = Context::mock(1, move |_, _| Ok(xml.as_bytes().to_vec()));
            assert!(read(&ctx, "plex").is_err(), "{xml}");
        }
        for xml in [
            "<MediaContainer/>",
            r#"<MediaContainer size="0" totalSize="0"> <!-- rien --> </MediaContainer>"#,
            "<MediaContainer>\n\t</MediaContainer>",
        ] {
            let ctx = Context::mock(1, move |_, _| Ok(xml.as_bytes().to_vec()));
            assert_eq!(read(&ctx, "plex").unwrap()["plex"], json!([]), "{xml}");
        }
    }

    #[test]
    fn ambiguous_player_never_confirms_a_session_state() {
        let ctx = Context::mock(1, |_, _| {
            Ok(br#"<MediaContainer xmlns:x="urn:autre" size="4">
                <Video><x:Player state="playing"/></Video>
                <Track><Player state="paused"/><x:Player state="playing"/></Track>
                <Photo><Player x:state="playing"/></Photo>
                <Video><Player state="playing" x:state="paused"/></Video>
            </MediaContainer>"#
                .to_vec())
        });
        let result = read(&ctx, "plex").unwrap();
        let sessions = result["plex"].as_array().unwrap();
        assert_eq!(sessions.len(), 4);
        for session in sessions {
            for key in ["playing", "paused", "buffering"] {
                assert_eq!(session[key], false);
            }
        }
    }

    #[test]
    fn track_separator_does_not_imply_an_artist() {
        let ctx = Context::mock(1, |_, _| {
            Ok(
                r#"<MediaContainer><Track type="track" title="I · II"/></MediaContainer>"#
                    .as_bytes()
                    .to_vec(),
            )
        });
        let d = read(&ctx, "plex").unwrap();
        assert_eq!(d["plex"][0]["trackTitle"], "I · II");
        assert_eq!(d["plex"][0]["artist"], "");
    }
    #[test]
    fn incomplete_track_uses_album_art_and_metadata() {
        let ctx = Context::mock(1, |_, path| {
            match path{
          "/status/sessions"=>Ok(br#"<MediaContainer><Track type="track" ratingKey="1" parentRatingKey="7" grandparentTitle="Various Artists"/></MediaContainer>"#.to_vec()),
          "/library/metadata/1"=>Ok(br#"<MediaContainer><Track ratingKey="1" originalTitle="Artist" title="Test"/></MediaContainer>"#.to_vec()),
          p if p.ends_with("metadata%2F7%2Fthumb")=>Ok(vec![255,216,255,1]),
          _=>Err("invalid")
        }
        });
        let result = read(&ctx, "plex").unwrap();
        assert_eq!(result["plex"][0]["title"], "Artist · Test");
        assert_eq!(result["plex"][0]["artist"], "Artist");
        assert_eq!(result["plex"][0]["trackTitle"], "Test");
        assert!(result["plex"][0]["cover"].is_string());
    }
    #[test]
    fn skips_invalid_art_for_tracks_and_episodes() {
        let ctx = Context::mock(1, |_, path| {
            match path {
            "/status/sessions" => Ok(br#"<MediaContainer>
            <Track type="track" title="Test" parentThumb="/library/metadata/1/thumb" thumb="/library/metadata/2/thumb"/>
            <Video type="episode" title="Test" grandparentThumb="/library/metadata/3/thumb" thumb="/library/metadata/4/thumb"/>
            </MediaContainer>"#.to_vec()),
            p if p.ends_with("metadata%2F1%2Fthumb") => Ok(vec![0]),
            p if p.ends_with("metadata%2F2%2Fthumb") || p.ends_with("metadata%2F4%2Fthumb") => Ok(vec![255,216,255,1]),
            _ => Err("http"),
        }
        });
        let rows = read(&ctx, "plex").unwrap();
        for i in 0..2 {
            assert!(rows["plex"][i]["cover"].is_string());
        }
    }

    #[test]
    fn rejects_bad_numeric_metadata() {
        let doc =
            roxmltree::Document::parse(r#"<Video viewOffset="12x" duration="4000"/>"#).unwrap();
        assert_eq!(number(&doc.root_element(), "viewOffset"), None);
        assert_eq!(number(&doc.root_element(), "duration"), Some(4000));
    }
}
