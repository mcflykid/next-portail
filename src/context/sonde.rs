//! Une lecture authentifiée du dernier relevé. Destination et opération fixes.
use super::Context;
use crate::smart_wire::{self as wire, Feed, Key, PORT, Snapshot, containers::Frame};
use hmac::Mac;
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

fn fetch<R: Read>(
    key: &Key,
    mut feed: Feed,
    mut send: impl FnMut(&[u8; 64]) -> Option<R>,
) -> Option<(Feed, Vec<u8>)> {
    loop {
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).ok()?;
        let mut request = [0; 64];
        request[..32].copy_from_slice(&nonce);
        request[32..].copy_from_slice(&key.proof(feed, &nonce, None).finalize().into_bytes());
        let mut stream = send(&request)?;
        let mut header = [0; 36];
        let start = match feed {
            Feed::Host | Feed::HostV1 => 2,
            Feed::Containers => 0,
        };
        let n = stream.read(&mut header[start..]).ok()?;
        // La Sonde 0.5.0 ferme sans réponse devant un domaine inconnu. Un
        // seul nouvel essai, jamais après le premier octet ni sur erreur.
        if n == 0 && feed == Feed::Host {
            feed = Feed::HostV1;
            continue;
        }
        if n == 0 {
            return None;
        }
        stream.read_exact(&mut header[start + n..]).ok()?;
        let len = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
        if !(1..=feed.max()).contains(&len) {
            return None;
        }
        let mut body = vec![0; len];
        stream.read_exact(&mut body).ok()?;
        key.proof(feed, &nonce, Some(&body))
            .verify_slice(&header[4..])
            .ok()?;
        return Some((feed, body));
    }
}

fn decode(feed: Feed, bytes: &[u8], count: usize, now: i64) -> Option<Snapshot> {
    if bytes.len() > feed.max() {
        return None;
    }
    let mut s: Snapshot = serde_json::from_slice(bytes).ok()?;
    let compatible = match feed {
        Feed::Host => s.version == 2,
        Feed::HostV1 => !s.project_v1(),
        Feed::Containers => false,
    };
    (compatible && s.valid(count, now)).then_some(s)
}

impl Context {
    pub(crate) fn sonde_configured(&self) -> bool {
        matches!(
            self.inputs
                .as_deref()
                .and_then(|v| v.get("PORTAL_SMART_COUNT")),
            Some(Ok(_) | Err("invalid"))
        )
    }

    pub(crate) fn sonde_smart(&self) -> bool {
        self.sonde_configured() && self.env("PORTAL_SMART_COUNT").as_deref() != Ok("0")
    }

    // Le relais continue de servir l'inventaire de Dockhand et le statut du VPN.
    // Les mesures par conteneur ne viennent que de la Sonde explicitement activée.
    pub(crate) fn sonde_docker(&self) -> bool {
        self.owns("services", "dockhand")
            && crate::origins::container_probe(self.inputs.as_deref()).is_some()
    }
    pub(crate) fn sonde_containers(&self) -> Option<Frame> {
        if !self.sonde_docker() {
            return None;
        }
        let key = Key::parse(&self.env("PORTAL_PROBE_KEY").ok()?)?;
        let (_, data) = self.sonde_read(&key, Feed::Containers)?;
        if data.len() > wire::containers::MAX_FRAME {
            return None;
        }
        let f: Frame = serde_json::from_slice(&data).ok()?;
        f.valid(self.now()).then_some(f)
    }

    fn sonde_read(&self, key: &Key, feed: Feed) -> Option<(Feed, Vec<u8>)> {
        if let Some(handler) = &self.mock {
            let data = handler(
                "sonde",
                match feed {
                    Feed::Host | Feed::HostV1 => "/snapshot",
                    Feed::Containers => "/containers",
                },
            )
            .ok()?;
            // Une fixture décrit le relevé seul, sans enveloppe de transport.
            let legacy = feed == Feed::Host
                && data.len() <= Feed::HostV1.max()
                && serde_json::from_slice::<Snapshot>(&data).is_ok_and(|s| s.version == 1);
            return Some((if legacy { Feed::HostV1 } else { feed }, data));
        }
        if !self.monitoring()
            || self
                .alive
                .as_ref()
                .is_some_and(|alive| !alive.load(Ordering::Acquire))
        {
            return None;
        }
        let limit = Instant::now() + Duration::from_secs(1);
        let until = self.until.map_or(limit, |end| end.min(limit));
        let mut addrs = ("next-sonde", PORT)
            .to_socket_addrs()
            .ok()?
            .filter(|addr| matches!(addr,SocketAddr::V4(v4) if v4.ip().is_private()));
        let peer = addrs.next()?;
        if addrs.next().is_some() {
            return None;
        }
        fetch(key, feed, |request| {
            let mut stream =
                TcpStream::connect_timeout(&peer, until.checked_duration_since(Instant::now())?)
                    .ok()?;
            stream
                .set_write_timeout(Some(until.checked_duration_since(Instant::now())?))
                .ok()?;
            stream.write_all(request).ok()?;
            Some(wire::Reader(stream, until))
        })
    }

    // La Sonde répète entre deux lectures. Le verrou samples protège à la
    // fois ce contrôle et la publication. Le cache ne conserve ni modèle ni nom.
    fn ordered(&self, key: &str, at: i64, ttl: i64, value: &impl serde::Serialize) -> bool {
        use serde_json::json;
        use sha2::{Digest, Sha256};
        let old = self.cache_get(key).unwrap_or_default();
        let previous = old["at"].as_i64().unwrap_or_default();
        if at < previous {
            return false;
        }
        let Ok(body) = serde_json::to_vec(value) else {
            return false;
        };
        let signature = format!("{:x}", Sha256::digest(body));
        if at > previous {
            self.cache_put(key, json!({"at":at,"signature":signature}), ttl as u64);
            return true;
        }
        if old["signature"] == signature {
            return true;
        }
        if old.get("signature").is_some() {
            self.cache_put(key, json!({"at":at}), ttl as u64);
        }
        false
    }

    fn order_readings(&self, s: &mut Snapshot) {
        if let Some(md) = &mut s.storage
            && !self.ordered(
                "monitoring.sonde.md",
                md.at,
                wire::storage::PERIOD * 3,
                &md.array,
            )
        {
            md.array = None;
            md.raid_io = None;
        }
        for d in &mut s.disks {
            // Le message d’attente au démarrage ne date pas la première
            // lecture SMART, qui peut avoir commencé quelques secondes avant.
            if d.state == wire::Health::Unavailable && d.block.is_none() {
                continue;
            }
            let key = format!("monitoring.sonde.smart.{}", d.slot);
            if !self.ordered(&key, s.checked, wire::MAX_AGE, d) {
                *d = wire::Disk {
                    slot: d.slot,
                    state: wire::Health::Unknown,
                    block: None,
                    celsius: None,
                    power: None,
                    bytes: None,
                };
            }
        }
    }

    pub(crate) fn sonde(&self, now: i64) -> Option<Snapshot> {
        let n = wire::count(&self.env("PORTAL_SMART_COUNT").ok()?)?;
        let key = Key::parse(&self.env("PORTAL_PROBE_KEY").ok()?)?;
        let _guard = self.samples.lock().ok()?;
        let cache = "monitoring.sonde";
        let snapshot: Snapshot = if let Some(value) = self.cache_get(cache) {
            serde_json::from_value(value).ok()?
        } else {
            // Mutualiser aussi l’échec sans prolonger le relevé précédent.
            self.cache_put(cache, Value::Null, 5);
            let (feed, bytes) = self.sonde_read(&key, Feed::Host)?;
            let mut s = decode(feed, &bytes, n, now)?;
            self.order_readings(&mut s);
            // Un cache plus long que le cycle CPU sauterait des générations de compteurs.
            let ttl = if s.system.is_some() {
                (wire::SYSTEM_PERIOD - 1) as u64
            } else {
                15
            };
            self.cache_put(cache, serde_json::to_value(&s).ok()?, ttl);
            s
        };
        snapshot.valid(n, now).then_some(snapshot)
    }
}

#[test]
fn sonde_negotiates_the_published_probe_with_a_fresh_challenge() {
    let secret = "1bf4".repeat(16);
    let key = Key::parse(&secret).unwrap();
    let body = br#"{"version":1,"checked":101,"disks":[]}"#;
    let mut previous = None;
    let (feed, data) = fetch(&key, Feed::Host, |request| {
        let nonce: [u8; 32] = request[..32].try_into().unwrap();
        let legacy = |domain: &[u8], data: &[u8]| {
            let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
            mac.update(domain);
            mac.update(&nonce);
            mac.update(data);
            mac
        };
        let proof = legacy(b"next-smart/v1/request", &[]);
        if let Some(first) = previous {
            assert_ne!(first, nonce);
            proof.verify_slice(&request[32..]).unwrap();
            let mut out = (body.len() as u16).to_be_bytes().to_vec();
            out.extend(
                legacy(b"next-smart/v1/response", body)
                    .finalize()
                    .into_bytes(),
            );
            out.extend(body);
            Some(std::io::Cursor::new(out))
        } else {
            previous = Some(nonce);
            assert!(proof.verify_slice(&request[32..]).is_err());
            Some(std::io::Cursor::new(Vec::new()))
        }
    })
    .unwrap();
    assert!(feed == Feed::HostV1);
    let sample = decode(feed, &data, 0, 101).unwrap();
    assert!(sample.system.is_none() && sample.storage.is_none() && sample.host.is_none());
    assert!(decode(Feed::Host, &data, 0, 101).is_none());
}

#[test]
fn sonde_rejects_downgrade_and_version_confusion() {
    let key = Key::parse(&"1bf4".repeat(16)).unwrap();
    let current = br#"{"version":2,"checked":101,"disks":[],"system":{"at":101,"cores":[],"swap":[null,null]}}"#;
    let mut calls = 0;
    let (feed, data) = fetch(&key, Feed::Host, |request| {
        calls += 1;
        let nonce = request[..32].try_into().unwrap();
        key.proof(Feed::Host, nonce, None)
            .verify_slice(&request[32..])
            .unwrap();
        let mut out = (current.len() as u16).to_be_bytes().to_vec();
        out.extend(
            key.proof(Feed::Host, nonce, Some(current))
                .finalize()
                .into_bytes(),
        );
        out.extend(current);
        Some(std::io::Cursor::new(out))
    })
    .unwrap();
    assert_eq!(calls, 1);
    assert!(decode(feed, &data, 0, 101).is_some());
    assert!(decode(Feed::HostV1, &data, 0, 101).is_none());
    let extended = br#"{"version":1,"checked":101,"disks":[],"host":{"at":101,"uptime":{"Ok":90},"network":{"Err":"missing"},"tcp":{"Ok":[15,0]},"sensors":{"Err":"missing"}}}"#;
    assert!(decode(Feed::HostV1, extended, 0, 101).is_none());
    assert!(
        decode(
            Feed::Host,
            br#"{"version":3,"checked":101,"disks":[]}"#,
            0,
            101
        )
        .is_none()
    );
    let mut forged = vec![0; 35];
    forged[1] = 1;
    for (feed, reply, limit) in [
        (Feed::Host, &[][..], 2),
        (Feed::Containers, &[], 1),
        (Feed::Host, &[0], 1),
        (Feed::Host, &forged, 1),
        (Feed::Host, &[255; 34], 1),
    ] {
        let mut calls = 0;
        assert!(
            fetch(&key, feed, |_| {
                calls += 1;
                assert!(calls <= limit);
                Some(reply)
            })
            .is_none()
        );
        assert_eq!(calls, limit);
    }
}

#[test]
fn sonde_rejects_foreign_fields_future_duplicates_and_inconsistent_status() {
    use serde_json::json;
    use std::sync::Arc;
    let valid = json!({"slot":1,"block":[8,0],"state":"passed","celsius":32,"bytes":1024});
    for (checked, n, disks) in [
        (101, "1", json!([valid])),
        (100, "1", json!([{"slot":1,"state":"passed"}])),
        (100, "1", json!([{"slot":1,"state":"denied","celsius":41}])),
        (
            100,
            "1",
            json!([{"slot":1,"state":"standby","serial":"hidden"}]),
        ),
        (
            100,
            "1",
            json!([{"slot":1,"state":"passed","block":[8,0],"celsius":999}]),
        ),
        (100, "2", json!([valid])),
        (100, "2", json!([valid, valid])),
        (
            100,
            "2",
            json!([valid,{"slot":2,"block":[8,0],"state":"passed"}]),
        ),
        (
            100,
            "1",
            json!([{"slot":1,"state":"unknown","data":"x".repeat(8192)}]),
        ),
    ] {
        let mut ctx = Context::mock(100, move |_, _| {
            Ok(json!({"version":1,"checked":checked,"disks":disks})
                .to_string()
                .into_bytes())
        });
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_SMART_COUNT", Ok(n.to_owned())),
                ("PORTAL_PROBE_KEY", Ok("3fd2".repeat(16))),
            ]
            .into(),
        ));
        assert!(ctx.sonde(100).is_none());
    }
}
