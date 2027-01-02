//! Une lecture authentifiée du dernier relevé. Destination et opération fixes.
use super::Context;
use crate::Result;
use crate::smart_wire::{self as wire, Feed, Key, PORT, Snapshot, containers::Frame};
use hmac::Mac;
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

fn source(feed: Feed) -> &'static str {
    match feed {
        Feed::Host => "host_v2",
        Feed::HostV1 => "host_v1",
        Feed::Containers => "docker",
    }
}

fn io_reason(stage: &'static str) -> impl Fn(io::Error) -> &'static str {
    move |error| match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "timeout",
        _ => stage,
    }
}

// Une seule issue par échange, négociation comprise. La réponse doit aussi
// passer les contrôles du schéma et de fraîcheur pour annoncer une reprise.
fn receive<T>(
    mut feed: Feed,
    read: impl FnOnce(&mut Feed) -> Result<(Vec<u8>, u64)>,
    validate: impl FnOnce(Feed, &[u8]) -> Option<T>,
    report: impl FnOnce(&'static str, Duration, Option<&'static str>, Option<u64>),
) -> Option<T> {
    let start = Instant::now();
    let mut frame_id = None;
    let result = read(&mut feed).and_then(|(body, prefix)| {
        frame_id = Some(prefix);
        validate(feed, &body).ok_or("invalid")
    });
    report(
        source(feed),
        start.elapsed(),
        result.as_ref().err().copied(),
        frame_id,
    );
    result.ok()
}

fn fetch<R: Read>(
    key: &Key,
    feed: &mut Feed,
    mut send: impl FnMut(&[u8; 64]) -> Result<R>,
) -> Result<(Vec<u8>, u64)> {
    loop {
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).map_err(|_| "random")?;
        let mut request = [0; 64];
        request[..32].copy_from_slice(&nonce);
        request[32..].copy_from_slice(&key.proof(*feed, &nonce, None).finalize().into_bytes());
        let mut stream = send(&request)?;
        let mut header = [0; 36];
        let start = match feed {
            Feed::Host | Feed::HostV1 => 2,
            Feed::Containers => 0,
        };
        let n = stream
            .read(&mut header[start..])
            .map_err(io_reason("read"))?;
        // La Sonde 0.5.0 ferme sans réponse devant un domaine inconnu. Un
        // seul nouvel essai, jamais après le premier octet ni sur erreur.
        if n == 0 && *feed == Feed::Host {
            *feed = Feed::HostV1;
            continue;
        }
        if n == 0 {
            return Err("empty");
        }
        stream
            .read_exact(&mut header[start + n..])
            .map_err(io_reason("read"))?;
        let len = u32::from_be_bytes(header[..4].try_into().map_err(|_| "size")?) as usize;
        if !(1..=feed.max()).contains(&len) {
            return Err("size");
        }
        let mut body = vec![0; len];
        stream.read_exact(&mut body).map_err(io_reason("read"))?;
        key.proof(*feed, &nonce, Some(&body))
            .verify_slice(&header[4..])
            .map_err(|_| "auth")?;
        // Même préfixe que sonde/diagnostic.rs, jamais avant authentification.
        let prefix = u64::from_be_bytes(nonce[..8].try_into().map_err(|_| "invalid")?);
        return Ok((body, prefix));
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

fn decode_containers(data: &[u8], now: i64) -> Option<Frame> {
    if data.len() > wire::containers::MAX_FRAME {
        return None;
    }
    let f: Frame = serde_json::from_slice(data).ok()?;
    f.valid(now).then_some(f)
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
        let key = self.sonde_key(Feed::Containers)?;
        self.sonde_read(&key, Feed::Containers, |_, data| {
            decode_containers(data, self.now())
        })
    }

    fn sonde_ready(&self) -> bool {
        self.monitoring()
            && self
                .alive
                .as_ref()
                .is_none_or(|alive| alive.load(Ordering::Acquire))
    }

    fn sonde_key(&self, feed: Feed) -> Option<Key> {
        let start = Instant::now();
        let key = self
            .env("PORTAL_PROBE_KEY")
            .ok()
            .and_then(|v| Key::parse(&v));
        if key.is_none() && self.sonde_ready() {
            crate::journal::sonde_frame(source(feed), start.elapsed(), Some("key"), None);
        }
        key
    }

    fn sonde_read<T>(
        &self,
        key: &Key,
        feed: Feed,
        validate: impl FnOnce(Feed, &[u8]) -> Option<T>,
    ) -> Option<T> {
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
            return validate(if legacy { Feed::HostV1 } else { feed }, &data);
        }
        if !self.sonde_ready() {
            return None;
        }
        receive(
            feed,
            |actual| self.sonde_request(key, actual),
            validate,
            crate::journal::sonde_frame,
        )
    }

    fn sonde_request(&self, key: &Key, feed: &mut Feed) -> Result<(Vec<u8>, u64)> {
        let limit = Instant::now() + Duration::from_secs(1);
        let until = self.until.map_or(limit, |end| end.min(limit));
        let remaining = || {
            until
                .checked_duration_since(Instant::now())
                .filter(|time| !time.is_zero())
                .ok_or("timeout")
        };
        let mut addrs = ("next-sonde", PORT)
            .to_socket_addrs()
            .map_err(io_reason("dns"))?
            .filter(|addr| matches!(addr,SocketAddr::V4(v4) if v4.ip().is_private()));
        let peer = addrs.next().ok_or("peer")?;
        if addrs.next().is_some() {
            return Err("peer");
        }
        fetch(key, feed, |request| {
            let mut stream =
                TcpStream::connect_timeout(&peer, remaining()?).map_err(io_reason("connect"))?;
            stream
                .set_write_timeout(Some(remaining()?))
                .map_err(io_reason("write"))?;
            stream.write_all(request).map_err(io_reason("write"))?;
            Ok(wire::Reader(stream, until))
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
        let key = self.sonde_key(Feed::Host)?;
        let _guard = self.samples.lock().ok()?;
        let cache = "monitoring.sonde";
        let snapshot: Snapshot = if let Some(value) = self.cache_get(cache) {
            serde_json::from_value(value).ok()?
        } else {
            // Mutualiser aussi l’échec sans prolonger le relevé précédent.
            self.cache_put(cache, Value::Null, 5);
            let mut s =
                self.sonde_read(&key, Feed::Host, |feed, bytes| decode(feed, bytes, n, now))?;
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
    let mut expected = None;
    let send = |request: &[u8; 64]| {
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
            expected = Some(u64::from_be_bytes(nonce[..8].try_into().unwrap()));
            proof.verify_slice(&request[32..]).unwrap();
            let mut out = (body.len() as u16).to_be_bytes().to_vec();
            out.extend(
                legacy(b"next-smart/v1/response", body)
                    .finalize()
                    .into_bytes(),
            );
            out.extend(body);
            Ok(std::io::Cursor::new(out))
        } else {
            previous = Some(nonce);
            assert!(proof.verify_slice(&request[32..]).is_err());
            Ok(std::io::Cursor::new(Vec::new()))
        }
    };
    let mut events = Vec::new();
    let sample = receive(
        Feed::Host,
        |feed| fetch(&key, feed, send),
        |feed, data| {
            assert!(feed == Feed::HostV1);
            assert!(decode(Feed::Host, data, 0, 101).is_none());
            decode(feed, data, 0, 101)
        },
        |source, _, error, prefix| events.push((source, error, prefix)),
    )
    .unwrap();
    assert!(expected.is_some());
    assert_eq!(events, vec![("host_v1", None, expected)]);
    assert!(sample.system.is_none() && sample.storage.is_none() && sample.host.is_none());
}

#[test]
fn sonde_rejects_downgrade_and_version_confusion() {
    let key = Key::parse(&"1bf4".repeat(16)).unwrap();
    let current = br#"{"version":2,"checked":101,"disks":[],"system":{"at":101,"cores":[],"swap":[null,null]}}"#;
    let mut calls = 0;
    let mut feed = Feed::Host;
    let (data, _) = fetch(&key, &mut feed, |request| {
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
        Ok(std::io::Cursor::new(out))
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
    for (feed, reply, limit, source, error) in [
        (Feed::Host, &[][..], 2, "host_v1", "empty"),
        (Feed::Containers, &[], 1, "docker", "empty"),
        (Feed::Host, &[0], 1, "host_v2", "read"),
        (Feed::Host, &forged, 1, "host_v2", "auth"),
        (Feed::Host, &[255; 34], 1, "host_v2", "size"),
    ] {
        let mut calls = 0;
        let mut events = Vec::new();
        let result = receive(
            feed,
            |actual| {
                fetch(&key, actual, |_| {
                    calls += 1;
                    assert!(calls <= limit);
                    Ok(reply)
                })
            },
            |_, _| Some(()),
            |s, _, reason, prefix| events.push((s, reason, prefix)),
        );
        assert!(result.is_none());
        assert_eq!(calls, limit);
        assert_eq!(events, vec![(source, Some(error), None)]);
    }
}

#[test]
fn sonde_only_reports_the_authenticated_prefix_and_validated_recovery() {
    let secret = "1bf4".repeat(16);
    let key = Key::parse(&secret).unwrap();
    let valid = br#"{"version":1,"at":101,"revision":"ab123456789012345678901234567890","total":0,"running":0,"rows":[]}"#;
    let mut events = Vec::new();
    for (body, authentic, error) in [
        (&valid[..], false, Some("auth")),
        (br#"{"private":"secret-temoin"}"#, true, Some("invalid")),
        (valid, true, None),
    ] {
        let mut expected = None;
        let result = receive(
            Feed::Containers,
            |feed| {
                fetch(&key, feed, |request| {
                    let nonce: &[u8; 32] = request[..32].try_into().unwrap();
                    let mut out = (body.len() as u32).to_be_bytes().to_vec();
                    out.extend(
                        key.proof(Feed::Containers, nonce, Some(body))
                            .finalize()
                            .into_bytes(),
                    );
                    if authentic {
                        expected = Some(u64::from_be_bytes(nonce[..8].try_into().unwrap()));
                    } else {
                        out[4] ^= 1;
                    }
                    out.extend(body);
                    Ok(std::io::Cursor::new(out))
                })
            },
            |_, bytes| decode_containers(bytes, 101),
            |source, _, reason, prefix| events.push((source, reason, prefix)),
        );
        assert_eq!(result.is_some(), error.is_none());
        assert_eq!(events.last(), Some(&("docker", error, expected)));
    }
    assert_eq!(events.len(), 3);
    let trace = format!("{events:?}");
    for sensitive in [
        secret.as_str(),
        "secret-temoin",
        "ab123456789012345678901234567890",
    ] {
        assert!(!trace.contains(sensitive));
    }
    for (kind, expected) in [
        (io::ErrorKind::TimedOut, "timeout"),
        (io::ErrorKind::WouldBlock, "timeout"),
        (io::ErrorKind::ConnectionReset, "read"),
    ] {
        assert_eq!(
            io_reason("read")(io::Error::new(kind, "secret-temoin")),
            expected
        );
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
