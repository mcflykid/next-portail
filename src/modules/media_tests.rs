use serde_json::json;

use crate::{Context, modules};

fn bytes(value: &str) -> crate::Result<Vec<u8>> {
    Ok(value.as_bytes().to_vec())
}

#[test]
fn plex_normalizes_playback_fields_from_fake_xml() {
    let ctx = Context::mock(1_798_500_000, |service, path| {
        if service == "plex" && path == "/status/sessions" {
            return bytes(
                r#"<MediaContainer><Video type="movie" title="Demo" year="2026" viewOffset="12000" duration="60000"><Media selected="1" videoResolution="1080" bitrate="2500"><Part><Stream streamType="1" colorTrc="bt709"/></Part></Media><Player state="playing"/></Video></MediaContainer>"#,
            );
        }
        Err("unexpected fake request")
    });
    let result = modules::plex::read(&ctx, "plex").unwrap();
    assert_eq!(result["plex"][0]["title"], "Demo");
    assert_eq!(result["plex"][0]["position"], 12);
    assert_eq!(result["plex"][0]["duration"], 60);
    assert_eq!(result["playback"], 60);
}

#[test]
fn seerr_returns_pending_count_and_details_with_mock_data() {
    let ctx = Context::mock(1_798_500_000, |service, path| {
        if service == "seerr" && path.starts_with("/api/v1/request?") {
            return Ok(json!({"results":[{"id":1,"status":1,"media":{"mediaType":"movie","tmdbId":42,"status":3}}],"pageInfo":{"pages":1}}).to_string().into_bytes());
        }
        Err("unexpected fake request")
    });
    let result = modules::seerr::read(&ctx, "requests").unwrap();
    assert_eq!(result["requests"][0], 1);
    assert_eq!(result["requests"][1][0]["status"], "pending");
}

#[test]
fn releases_sort_fake_rows_by_date_and_title() {
    let ctx = Context::mock(1_798_500_000, |service, _path| {
        if service == "sonarr" {
            return Ok(b"[]".to_vec());
        }
        if service == "radarr" {
            return Ok(br#"[{"id":2,"title":"Second","inCinemas":"2026-12-30"},{"id":1,"title":"First","digitalRelease":"2026-12-29"}]"#.to_vec());
        }
        Err("unexpected fake request")
    });
    let result = modules::releases::read(&ctx, "releases").unwrap();
    assert_eq!(result["releases"].as_array().unwrap().len(), 2);
    assert_eq!(result["releases"][0][2], "First");
}

#[test]
fn tautulli_publishes_only_daily_totals() {
    let ctx = Context::mock(1_798_500_000, |service, _path| {
        if service == "tautulli" {
            return Ok(json!({"response":{"result":"success","data":{"categories":["2026-12-28"],"series":[{"data":[3]},{"data":[2]}]}}}).to_string().into_bytes());
        }
        Err("unexpected fake request")
    });
    let result = modules::tautulli::read(&ctx, "tautulli").unwrap();
    assert_eq!(result["tautulli"]["2026-12-28"], 5);
}

#[test]
fn bookorbit_reads_mock_library_without_external_media() {
    let ctx = Context::mock(1_798_500_000, |service, path| {
        if service == "bookorbit" && path == "/api/v1/libraries" {
            return Ok(br#"[{"id":1,"name":"Manga","bookCount":1}]"#.to_vec());
        }
        if service == "bookorbit" && path == "/api/v1/libraries/1/books" {
            return Ok(json!({"total":1,"page":0,"size":50,"items":[{"id":5,"title":"Livre test","addedAt":"2026-12-29T10:00:00Z","publishedYear":2026}]}).to_string().into_bytes());
        }
        Err("unexpected fake request")
    });
    let result = modules::additions::read(&ctx, "bookorbit").unwrap();
    assert_eq!(
        result["bookorbit"]["groups"]["Mangas"][0]["title"],
        "Livre test"
    );
}
