use jiff::{Timestamp, ToSpan};
use next_portal::{Context, date, settings::BookOrbit};
use serde_json::json;

fn illustration(id: &str) -> next_portal::Result<Vec<u8>> {
    let image: &[u8] = match id {
        "101" => include_bytes!("demo-art/101.jpg"),
        "102" => include_bytes!("demo-art/102.jpg"),
        "103" => include_bytes!("demo-art/103.jpg"),
        "104" => include_bytes!("demo-art/104.jpg"),
        "201" => include_bytes!("demo-art/201.jpg"),
        "202" => include_bytes!("demo-art/202.jpg"),
        "203" => include_bytes!("demo-art/203.jpg"),
        "204" => include_bytes!("demo-art/204.jpg"),
        "301" => include_bytes!("demo-art/301.jpg"),
        "302" => include_bytes!("demo-art/302.jpg"),
        "303" => include_bytes!("demo-art/303.jpg"),
        "304" => include_bytes!("demo-art/304.jpg"),
        "401" => include_bytes!("demo-art/401.jpg"),
        "402" => include_bytes!("demo-art/402.jpg"),
        "403" => include_bytes!("demo-art/403.jpg"),
        "404" => include_bytes!("demo-art/404.jpg"),
        "501" => include_bytes!("demo-art/501.jpg"),
        "502" => include_bytes!("demo-art/502.jpg"),
        "503" => include_bytes!("demo-art/503.jpg"),
        "504" => include_bytes!("demo-art/504.jpg"),
        "601" => include_bytes!("demo-art/601.jpg"),
        "602" => include_bytes!("demo-art/602.jpg"),
        "603" => include_bytes!("demo-art/603.jpg"),
        "604" => include_bytes!("demo-art/604.jpg"),
        "701" => include_bytes!("demo-art/701.jpg"),
        "702" => include_bytes!("demo-art/702.jpg"),
        "703" => include_bytes!("demo-art/703.jpg"),
        "704" => include_bytes!("demo-art/704.jpg"),
        _ => return Err("unavailable"),
    };
    Ok(image.to_vec())
}

pub fn context() -> Context {
    Context::mock(jiff::Timestamp::now().as_second(),|service,path|{
   let now=jiff::Timestamp::now().as_second();
   let today=date(now)?;
   let iso=Timestamp::from_second(now-2).map_err(|_|"invalid")?.to_string();
   let d=match (service,path){
     ("docker",_)=>json!([{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"},{"Names":["/hidden-example"],"State":"running","Status":"Up"}]),
     ("dockhand",_)=>json!([{"containers":{"pendingUpdates":1}}]),
     ("gluetun",_)=>json!({"country":"France","city":"Port Lumière","location":"48.50,-5.75"}),
     ("airvpn",_)=>json!({"result":"ok","user":{"expiration_days":30},"sessions":[{"device_name":"test","connected_since_unix":now-800,"bytes_write":10000,"bytes_read":400,"speed_write":11400,"speed_read":194}]}),
     ("seedbox","/api/v2/app/defaultSavePath")=>return Ok(b"/hidden-example".to_vec()),
     ("seedbox","/api/v2/sync/maindata")=>json!({
         "full_update":true,"server_state":{"free_space_on_disk":137_438_953_472u64},
         "torrents":{
             "a":{"state":"downloading","dlspeed":12000,"upspeed":0,"eta":3750,
                 "save_path":"/hidden-example","download_path":"/hidden-example"},
             "b":{"state":"uploading","upspeed":2000,"save_path":"/hidden-example","download_path":"/hidden-example"},
             "c":{"state":"stalledUP","upspeed":0,"save_path":"/hidden-example","download_path":"/hidden-example"},
             "d":{"state":"stalledUP","upspeed":0,"save_path":"/hidden-example","download_path":"/hidden-example"}
         }
     }),
     ("freebox","/api/v8/login/")=>json!({"success":true,"result":{"challenge":"mock"}}),
     ("freebox","/api/v8/login/session/")=>json!({"success":true,"result":{"session_token":"hidden-example","permissions":{"calls":true}}}),
     ("freebox","/api/v8/connection/")=>json!({"success":true,"result":{"rate_down":80000,"rate_up":600,"bandwidth_down":8_000_000_000_u64,"bandwidth_up":700_000_000,"state":"up"}}),
     ("freebox","/api/v8/system/")=>json!({"success":true,"result":{"uptime_val":200000}}),
     ("freebox","/api/v8/call/log/")=>json!({"success":true,"result":[{"type":"missed","new":true},{"type":"missed","new":false},{"type":"accepted","new":true},{"type":"missed","new":true}]}),
     ("freebox","/api/v8/login/logout/")=>json!({"success":true}),
     ("dsm","/webapi/query.cgi")=>json!({"success":true,"data":{
         "SYNO.API.Auth":{"path":"auth.cgi","maxVersion":1},
         "SYNO.Core.System":{"path":"entry.cgi","maxVersion":1},
         "SYNO.Core.System.Utilization":{"path":"entry.cgi","maxVersion":1}
     }}),
     ("dsm","/webapi/auth.cgi")=>json!({"success":true,"data":{"sid":"hidden-example"}}),
     ("dsm","/webapi/entry.cgi")=>json!({"success":true,"data":{
         "up_time":"240:00:00","cpu":{"user_load":15,"system_load":2},"memory":{"real_usage":23},
         "vol_info":[{"total_size":3000000000000u64,"used_size":1000000000000u64}]
     }}),
     ("beszel",p) if p.contains("auth-with")=>json!({"token":"hidden-example"}),
     ("beszel",p) if p.contains("/systems/")=>json!({"page":1,"perPage":100,"totalPages":1,"totalItems":1,"items":[{"id":"test","status":"up","info":{"cpu":8,"mp":38}}]}),
     ("beszel",p) if p.contains("smart_devices")=>json!({"page":1,"perPage":100,"totalPages":1,"totalItems":2,"items":[{"id":"array-example","type":"mdraid","state":"PASSED","attributes":[{"n":"ArrayState","rs":"clean"}]},{"id":"device-example","name":"sda","model":"Disque test","temp":32,"state":"PASSED","type":"sat","capacity":2000000000000u64,"serial":"hidden-example"}]}),
     ("beszel",_)=>json!({"items":[{"created":iso,"stats":{"m":16,"mu":6,"t":{"coretemp_package_id_0":41},"efs":{"RAID6":{"du":10,"d":32}}}}]}),
     ("weather",_)=>json!({"current":{"time":now,"temperature_2m":18,"apparent_temperature":17,"is_day":1,"weather_code":2},"daily":{"time":[now],"sunrise":[now-now%86400+21600],"sunset":[now-now%86400+64800],"temperature_2m_max":[21],"temperature_2m_min":[10]},"hourly":{"time":(1..=24).map(|h|now+h*3600).collect::<Vec<_>>(),"temperature_2m":vec![17;24],"weather_code":vec![2;24],"is_day":vec![1;24],"precipitation_probability":vec![12;24]}}),
     ("myelectricaldata","/api/pdl")=>json!({"success":true,"data":[{"usage_point_id":"123","is_active":true,"has_consumption":true}]}),
     ("myelectricaldata",_)=>json!({"success":true,"data":{"grandeur":[{"unite":"Wh","points":(1..=14).map(|i|json!({"d":(today-i.days()).to_string(),"v":7000+i*98})).collect::<Vec<_>>()}]}}),
     ("plex",p) if p.starts_with("/photo/:/transcode?")=>{
         let (_,query)=p.split_once('?').ok_or("unavailable")?;
         let (_,url)=url::form_urlencoded::parse(query.as_bytes()).find(|(k,_)|k=="url").ok_or("unavailable")?;
         let id=url.strip_prefix("/library/metadata/").and_then(|v|v.strip_suffix("/thumb")).ok_or("unavailable")?;
         return illustration(id)
     }
     ("bookorbit",p) if p.starts_with("/api/v1/books/")=>{
         let id=p.strip_prefix("/api/v1/books/").and_then(|v|v.strip_suffix("/thumbnail")).ok_or("unavailable")?;
         return illustration(id)
     }
     ("radarr","/api/v3/MediaCover/3/poster-250.jpg")=>return illustration("501"),
     ("plex","/status/sessions")=>return Ok(br#"<MediaContainer><Video type="movie" title="Horizon" thumb="/library/metadata/501/thumb" year="2026" viewOffset="12000" duration="60000"><Media selected="1" videoResolution="4k" bitrate="2500"/><Player state="playing"/></Video><Track type="track" title="Test" grandparentTitle="Artiste" parentThumb="/library/metadata/701/thumb" duration="150000"><Media audioCodec="mp3"/><Player state="paused"/></Track></MediaContainer>"#.to_vec()),
     ("plex","/library/sections")=>return Ok(br#"<MediaContainer><Directory key="1" type="movie"/><Directory key="2" type="show"/><Directory key="3" type="artist"/></MediaContainer>"#.to_vec()),
     ("plex",p) if p.starts_with("/library/sections/")=>{
       let (kind,base)=if p.contains("type=4"){("episode",601)}else if p.contains("type=9"){("album",701)}else{("movie",501)};
       let mut xml=String::from("<MediaContainer>");
       for i in 0..4 {
           let id=base+i;
           let thumb=format!("/library/metadata/{id}/thumb");
           xml.push_str(&format!(r#"<Video type="{kind}" ratingKey="{id}" grandparentRatingKey="{id}" title="Horizon {i}" grandparentTitle="Horizon {i}" parentIndex="1" index="1" addedAt="{}" thumb="{thumb}" parentThumb="{thumb}" grandparentThumb="{thumb}"/>"#,now-i-2))
       }
       return Ok(format!("{xml}</MediaContainer>").into_bytes())
     }
     ("bookorbit","/api/v1/libraries")=>json!([
         {"id":1,"name":"Manga"},{"id":2,"name":"Comics"},{"id":3,"name":"Livres"},{"id":4,"name":"BD"},
         {"id":5,"name":"Livres audio","bookCount":500},{"id":6,"name":"Inconnue","bookCount":600}
     ]),
     ("bookorbit",p) if p.ends_with("/books")=>{
        let library=match p {
            "/api/v1/libraries/1/books"=>1,
            "/api/v1/libraries/2/books"=>2,
            "/api/v1/libraries/3/books"=>3,
            "/api/v1/libraries/4/books"=>4,
            _=>return Err("catalog"),
        };
        let items=(0..4).map(|i|json!({
            "id":library*100+i+1,"title":format!("Horizon {i}"),"addedAt":now-i-2
        })).collect::<Vec<_>>();
        json!({"total":4,"page":0,"size":50,"items":items})
     },
     ("tautulli",_)=>json!({"response":{"result":"success","data":{"categories":[today.to_string()],"series":[{"data":[3]}]}}}),
     ("seerr",p) if p.contains("request?")=>json!({"results":[{"id":1,"status":1,"media":{"mediaType":"movie","tmdbId":1,"externalServiceId":3,"status":3}}],"pageInfo":{"pages":1}}),
     ("seerr",_)=>json!({"title":"Horizon"}),
     ("sonarr",_)=>json!([]),
     ("radarr",p) if p.contains("calendar")=>json!([{"id":3,"title":"Horizon","digitalRelease":today.to_string()}]),
     _=>return Err("unavailable")
   };
   Ok(d.to_string().into_bytes())
 }).with_books(BookOrbit {
     bd: Some(4),
     comics: Some(2),
     livres: Some(3),
     manga: Some(1),
     ..Default::default()
 }).realtime()
}
#[cfg(test)]
mod tests {
    use super::*;
    use next_portal::engine::Engine;
    use std::{fs, path::Path};

    #[test]
    fn dsm_renews_its_session_with_or_without_cached_api_paths() {
        let ctx = context();
        let poll = |stage: &str| {
            let result = next_portal::modules::dsm::read(&ctx, "dsm").expect(stage);
            let data = &result["dsm"];
            assert_eq!(data["cpu"], 17);
            assert_eq!(data["ram"], 23);
            assert_eq!(data["uptime"], 864000);
            assert_eq!(data["volume"]["free"], 2_000_000_000_000_u64);
            assert_eq!(data["volume"]["total"], 3_000_000_000_000_u64);
            assert!(!result.to_string().contains("hidden-example"));
            assert_eq!(ctx.cache_get("dsm_sid"), Some(json!("hidden-example")));
        };
        poll("première connexion");
        poll("session en cache");
        ctx.cache_put("dsm_sid", json!(null), 0);
        poll("renouvellement de session");
        ctx.cache_put("dsm_info", json!(null), 0);
        ctx.cache_put("dsm_sid", json!(null), 0);
        poll("nouvelle découverte et connexion");
        let paths = ctx.cache_get("dsm_info").unwrap();
        assert_eq!(paths["SYNO.API.Auth"]["path"], "auth.cgi");
        assert_eq!(paths["SYNO.Core.System"]["path"], "entry.cgi");
        assert_eq!(paths["SYNO.Core.System.Utilization"]["path"], "entry.cgi");
    }

    #[test]
    fn portal_contract() -> next_portal::Result<()> {
        let tmp = tempfile::tempdir().unwrap();
        let site = Path::new("site");
        let mut engine = Engine::open(context(), tmp.path())?;
        engine.install(site)?;
        let d = engine.once(&site.join("modules"))?;
        assert_eq!(d["failures"], json!({}));
        assert_eq!(d["vpn"], "healthy");
        assert_eq!(d["maintenance"]["total"], 2);
        assert_eq!(d["requests"]["count"], 1);
        let requests: serde_json::Value =
            serde_json::from_slice(&fs::read(tmp.path().join("details-requests.json")).unwrap())
                .unwrap();
        let request = &requests[0];
        assert_eq!(request["title"], "Horizon");
        let cover = request["cover"].as_str().expect("affiche Seerr fictive");
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        assert!(STANDARD.decode(cover).unwrap() == illustration("501")?);
        let groups = [
            "Albums", "BD", "Comics", "Films", "Livres", "Manga", "Séries",
        ];
        assert_eq!(
            d["additions"]["counts"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            groups
        );
        let gallery: serde_json::Value =
            serde_json::from_slice(&fs::read(tmp.path().join("nouveautes.json")).unwrap()).unwrap();
        assert_eq!(gallery.as_object().unwrap().len(), groups.len());
        let mut refs = std::collections::BTreeSet::new();
        let mut covers = std::collections::BTreeSet::new();
        for group in groups {
            let cards = gallery[group].as_array().unwrap();
            assert_eq!(cards.len(), 4);
            for (i, card) in cards.iter().enumerate() {
                assert_eq!(card["title"], format!("Horizon {i}"));
                let key = card["ref"].as_str().unwrap();
                assert!(refs.insert(key));
                let data = card["cover"]
                    .as_str()
                    .expect("illustration de démonstration");
                assert!(covers.insert(data));
                let jpeg = STANDARD.decode(data).unwrap();
                assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff]) && jpeg.ends_with(&[0xff, 0xd9]));
                assert!(jpeg.len() <= 65536);
                assert_eq!(key.len(), 20);
                assert!(key.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
        assert_eq!(d["dsm"]["cpu"], 17);
        assert_eq!(
            d["freebox"],
            json!({"down":80000,"up":600,"bandwidth_down":8_000_000_000_u64,
                "bandwidth_up":700_000_000,"uptime":200000,"missed":2})
        );
        assert_eq!(d["raid"], "healthy");
        assert_eq!(d["system"]["cpu"], 8);
        assert_eq!(d["versions"].as_object().unwrap().len(), 4);
        assert!(d["versions"].get("downloads").is_none());
        assert!(!tmp.path().join("details-downloads.json").exists());
        assert_eq!(
            d["downloads"],
            json!({
                "count":1,"speed":12000,"eta":3750,"stalled":false,
                "sharing":3,"freeBytes":137_438_953_472u64
            })
        );
        assert_eq!(d["uploads"], json!({"count":1,"speed":2000}));
        assert_eq!(d["waiting"], 0);
        for (name, v) in d["versions"].as_object().unwrap() {
            use sha2::{Digest, Sha256};
            let file = if name == "additions" {
                "nouveautes.json".to_string()
            } else {
                format!("details-{name}.json")
            };
            let bytes = fs::read(tmp.path().join(file)).unwrap();
            assert_eq!(
                &format!("{:x}", Sha256::digest(&bytes))[..20],
                v.as_str().unwrap()
            );
            assert!(!String::from_utf8_lossy(&bytes).contains("hidden-example"));
        }
        assert!(!d.to_string().contains("hidden-example"));
        assert!(d["plex"][0].get("title").is_none());
        assert_eq!(d["speeds"][0][1], 12000);
        assert_eq!(d["speeds"][0][2], 2000);
        assert_eq!(
            fs::read_to_string(tmp.path().join("portal/modules.txt"))
                .unwrap()
                .lines()
                .count(),
            32
        );
        Ok(())
    }
}
