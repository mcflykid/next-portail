use jiff::{Timestamp, ToSpan};
use next_portal::{Context, date, settings::BookOrbit};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn context() -> Context {
    let seq = AtomicUsize::new(0);
    Context::mock(jiff::Timestamp::now().as_second(),move|service,path|{
   let now=jiff::Timestamp::now().as_second();
   let today=date(now)?;
   let iso=Timestamp::from_second(now-2).map_err(|_|"invalid")?.to_string();
   let d=match (service,path){
     ("docker",_)=>json!([{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"},{"Names":["/hidden-example"],"State":"running","Status":"Up"}]),
     ("dockhand",_)=>json!([{"containers":{"pendingUpdates":1}}]),
     ("gluetun",_)=>json!({"country":"France","city":"Port Lumière","location":"48.50,-5.75"}),
     ("airvpn",_)=>json!({"result":"ok","user":{"expiration_days":30},"sessions":[{"device_name":"test","connected_since_unix":now-800,"bytes_write":10000,"bytes_read":400,"speed_write":11400,"speed_read":194}]}),
     ("seedbox",_)=>json!([{"state":"downloading","progress":0.55,"dlspeed":12000,"upspeed":2000,"size":100000000,"amount_left":45000000,"eta":3750,"name":"hidden-example"}]),
     ("freebox","/api/v8/login/")=>json!({"success":true,"result":{"challenge":"mock"}}),
     ("freebox","/api/v8/login/session/")=>json!({"success":true,"result":{"session_token":"hidden-example"}}),
     ("freebox","/api/v8/connection/")=>json!({"success":true,"result":{"rate_down":80000,"rate_up":600,"media":"ftth","state":"up"}}),
     ("freebox","/api/v8/system/")=>json!({"success":true,"result":{"uptime_val":200000,"sensors":[{"id":"temp1","value":35}]}}),
     ("freebox",_)=>json!({"success":true,"result":[{"active":true}]}),
     ("dsm",_)=>{
        let v=match seq.fetch_add(1,Ordering::Relaxed){
            0=>json!({}),1=>json!({"sid":"hidden-example"}),_=>json!({"up_time":"240:00:00","cpu":{"user_load":15,"system_load":2},"memory":{"real_usage":23},"vol_info":[{"total_size":3000000000000u64,"used_size":1000000000000u64}]})
        };
        json!({"success":true,"data":v})
     }
     ("beszel",p) if p.contains("auth-with")=>json!({"token":"hidden-example"}),
     ("beszel",p) if p.contains("/systems/")=>json!({"page":1,"perPage":100,"totalPages":1,"totalItems":1,"items":[{"id":"test","status":"up","info":{"cpu":8,"mp":38}}]}),
     ("beszel",p) if p.contains("smart_devices")=>json!({"page":1,"perPage":100,"totalPages":1,"totalItems":2,"items":[{"id":"array-example","type":"mdraid","state":"PASSED","attributes":[{"n":"ArrayState","rs":"clean"}]},{"id":"device-example","name":"sda","model":"Disque test","temp":32,"state":"PASSED","type":"sat","capacity":2000000000000u64,"serial":"hidden-example"}]}),
     ("beszel",_)=>json!({"items":[{"created":iso,"stats":{"m":16,"mu":6,"t":{"coretemp_package_id_0":41},"efs":{"RAID6":{"du":10,"d":32}}}}]}),
     ("weather",_)=>json!({"current":{"time":now,"temperature_2m":18,"apparent_temperature":17,"is_day":1,"weather_code":2},"daily":{"time":[now],"sunrise":[now-now%86400+21600],"sunset":[now-now%86400+64800],"temperature_2m_max":[21],"temperature_2m_min":[10]},"hourly":{"time":(1..=24).map(|h|now+h*3600).collect::<Vec<_>>(),"temperature_2m":vec![17;24],"weather_code":vec![2;24],"is_day":vec![1;24],"precipitation_probability":vec![12;24]}}),
     ("myelectricaldata","/api/pdl")=>json!({"success":true,"data":[{"usage_point_id":"123","is_active":true,"has_consumption":true}]}),
     ("myelectricaldata",_)=>json!({"success":true,"data":{"grandeur":[{"unite":"Wh","points":(1..=14).map(|i|json!({"d":(today-i.days()).to_string(),"v":7000+i*98})).collect::<Vec<_>>()}]}}),
     ("plex","/status/sessions")=>return Ok(br#"<MediaContainer><Video type="movie" title="Horizon" year="2026" viewOffset="12000" duration="60000"><Media selected="1" videoResolution="4k" bitrate="2500"/><Player state="playing"/></Video><Track type="track" title="Test" grandparentTitle="Artiste" duration="150000"><Media audioCodec="mp3"/><Player state="paused"/></Track></MediaContainer>"#.to_vec()),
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
     ("seerr",p) if p.contains("request?")=>json!({"results":[{"id":1,"status":1,"media":{"mediaType":"movie","tmdbId":1,"status":3}}],"pageInfo":{"pages":1}}),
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
 }).realtime()
}
#[cfg(test)]
mod tests {
    use super::*;
    use next_portal::engine::Engine;
    use std::{fs, path::Path};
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
        for group in groups {
            let cards = gallery[group].as_array().unwrap();
            assert_eq!(cards.len(), 4);
            for (i, card) in cards.iter().enumerate() {
                assert_eq!(card["title"], format!("Horizon {i}"));
                let key = card["ref"].as_str().unwrap();
                assert!(refs.insert(key));
                assert_eq!(key.len(), 20);
                assert!(key.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
        assert_eq!(d["dsm"]["cpu"], 17);
        assert_eq!(d["freebox"]["temperature"], 35.);
        assert_eq!(d["raid"], "healthy");
        assert_eq!(d["system"]["cpu"], 8);
        assert_eq!(d["versions"].as_object().unwrap().len(), 5);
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
