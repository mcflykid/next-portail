//! Projection privée des statistiques de la Sonde. Le disque ne reçoit ni inventaire,
//! ni nom, ni jeton de la Sonde. L'ordre des lignes est celui du lot authentifié.
use super::{Batch, Recorder};
use crate::{
    Context,
    monitoring_history::MIN_INTERVAL,
    smart_wire::containers::{FRESH, Frame, Row},
};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

pub(crate) type Reading = ([u8; 16], [Option<f64>; 4]);
pub(crate) type Range = ([u8; 16], i64, Option<i64>, Option<i64>);
const CACHE: &str = "monitoring.live.services";

fn tag(secret: &str, domain: &[u8], text: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac");
    mac.update(domain);
    mac.update(text);
    mac.finalize().into_bytes().into()
}

// La portée réseau ou bloc ne doit pas recouvrir un changement de groupe.
fn private(frame: &Frame, secret: &str, revision: [u8; 32]) -> (Value, Vec<Reading>) {
    let mut readings = Vec::new();
    let mut rows = Vec::with_capacity(frame.rows.len());
    let mut scope: Vec<Option<Range>> = Vec::with_capacity(frame.rows.len());
    for Row(summary, measure) in &frame.rows {
        let mut v = json!(summary);
        let range = measure.as_ref().map(|m| {
            let mut opaque = [0; 16];
            let label = format!(
                "{}:{}",
                m.generation,
                summary.name.as_deref().unwrap_or_default()
            );
            opaque.copy_from_slice(
                &tag(secret, b"next-containers/v1/history", label.as_bytes())[..16],
            );
            v["cpu"] = json!(m.cpu);
            v["memory"] = json!(m.memory);
            v["read"] = json!(m.read);
            v["write"] = json!(m.write);
            if m.members > 1 {
                v["members"] = json!(m.members);
                v["group"] = json!(m.owner - 1);
                if let Some(rate) = m.network {
                    v["sharedNetwork"] = json!(rate);
                }
            } else {
                v["network"] = json!(m.network);
            }
            let io = m.read.zip(m.write).map(|(r, w)| r + w);
            readings.push((opaque, [m.cpu, m.memory.map(|b| b as f64), m.network, io]));
            let start = |age: u32| frame.at - i64::from(age);
            (
                opaque,
                // La génération et le nom font déjà partie de la clé. Une
                // reprise de la Sonde coupe les taux, pas l'identité CPU/RAM.
                (frame.at - crate::monitoring_history::RETENTION).max(0),
                m.network_age.map(start),
                m.io_age.map(start),
            )
        });
        scope.push(range);
        rows.push(v);
    }
    let cohort = u128::from_be_bytes(revision[..16].try_into().unwrap());
    (
        json!({"at":frame.at,"expires":frame.at.saturating_add(FRESH+1),"cohort":format!("{cohort:032x}"),
        "values":{"docker.running":frame.running,"docker.total":frame.total},"containers":rows,"_scope":scope}),
        readings,
    )
}

// Une mesure plus récente ne doit pas couper une lecture déjà commencée.
// L'ordre, la génération et les bornes réseau et bloc doivent rester identiques.
// Les seuls champs mobiles sont les mesures et la limite glissante des 60 jours.
fn same_series(old: &Value, new: &Value) -> bool {
    let Some((a, b)) = old["_scope"].as_array().zip(new["_scope"].as_array()) else {
        return false;
    };
    if a.len() != b.len()
        || a.iter().zip(b).any(|(x, y)| {
            let changed = |i: usize| {
                // Une portée de plus de 60 jours avance avec la rétention.
                let capped = y[i] == y[1]
                    && x[i]
                        .as_i64()
                        .zip(y[1].as_i64())
                        .is_some_and(|(a, b)| a <= b);
                x[i] != y[i] && !capped
            };
            x.is_null() != y.is_null() || x[0] != y[0] || changed(2) || changed(3)
        })
    {
        return false;
    }
    let Some((a, b)) = old["containers"]
        .as_array()
        .zip(new["containers"].as_array())
    else {
        return false;
    };
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            [
                "name", "state", "stack", "image", "health", "ports", "group", "members",
            ]
            .iter()
            .all(|&id| x[id] == y[id])
        })
}

#[derive(Default)]
pub(super) struct Sampling {
    last: Option<(i64, [u8; 32])>,
    due: Option<std::time::Instant>,
    pending: Option<std::thread::JoinHandle<Option<Frame>>>,
}

impl Sampling {
    pub(super) fn invalidate(&mut self) {
        self.last = None;
        // La lecture en vol termine sur son propre délai, sans publier son résultat.
        self.due = None;
    }
}

impl Recorder {
    // Une lecture de la copie en RAM occupe un des six créneaux existants.
    // Elle ne dépend ni du délai ni de la réussite de l'inventaire du relais.
    pub(crate) fn poll_containers(
        &mut self,
        ctx: &Context,
        now: std::time::Instant,
        available: bool,
    ) -> bool {
        if let Some(job) = self.docker.pending.as_ref() {
            if !job.is_finished() {
                return true;
            }
            let frame = self
                .docker
                .pending
                .take()
                .and_then(|task| task.join().ok().flatten());
            if self.docker.due.is_some() && ctx.sonde_docker() {
                self.containers(ctx, frame);
            }
        }
        if !available || !ctx.sonde_docker() || self.docker.due.is_some_and(|t| t > now) {
            return false;
        }
        self.docker.due =
            Some(now + std::time::Duration::from_secs(crate::smart_wire::SYSTEM_PERIOD as u64));
        let reader = ctx.budget(1);
        self.docker.pending = std::thread::Builder::new()
            .name("sonde-conteneurs".into())
            .spawn(move || reader.sonde_containers())
            .ok();
        if self.docker.pending.is_none() {
            ctx.cache.invalidate(CACHE);
        }
        self.docker.pending.is_some()
    }

    pub(crate) fn containers(&mut self, ctx: &Context, frame: Option<Frame>) {
        let now = ctx.now();
        let (Some(f), Ok(secret)) = (
            frame.filter(|f| ctx.sonde_docker() && f.valid(now)),
            ctx.env("PORTAL_PROBE_KEY"),
        ) else {
            ctx.cache.invalidate(CACHE);
            return;
        };
        let Ok(payload) = serde_json::to_vec(&f) else {
            ctx.cache.invalidate(CACHE);
            return;
        };
        let revision = tag(&secret, b"next-containers/v1/read", &payload);
        if let Some((at, r)) = self.docker.last
            && f.at <= at
        {
            if f.at != at || revision != r {
                ctx.cache.invalidate(CACHE);
            }
            return;
        }
        let (mut view, rows) = private(&f, &secret, revision);
        view["_line"] = ctx
            .cache_get(CACHE)
            .filter(|old| {
                old["expires"].as_i64().is_some_and(|end| now < end) && same_series(old, &view)
            })
            .and_then(|old| old.get("_line").cloned())
            .unwrap_or_else(|| view["cohort"].clone());
        self.docker.last = Some((f.at, revision));
        ctx.cache_put(CACHE, view, (FRESH + 1 - (now - f.at)) as u64);
        if self.next.get("services").is_some_and(|t| f.at < *t) {
            return;
        }
        self.next
            .insert("services", f.at.saturating_add(MIN_INTERVAL));
        self.send(Batch {
            now,
            at: f.at,
            host_at: None,
            fields: json!({"docker.total":f.total,"docker.running":f.running}),
            containers: rows,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        monitoring_history::{ContainerWindow, FILE, History},
        smart_wire::containers::Frame,
    };
    use std::sync::Arc;

    pub(crate) fn sample(at: i64) -> Frame {
        let mut rows = Vec::new();
        for n in 1..=2 {
            rows.push(json!([{"name":format!("service-{n}"),"state":"running","stack":"privee","ports":["80/tcp"]},
                {"generation":format!("{n:032x}"),"owner":1,"members":2,"cpu":0.0,"memory":234,
                 "network":(n==1).then_some(76.),"network_age":(n==1).then_some(180),
                 "io_age":120,"age":200,"read":100.,"write":20.}]));
        }
        serde_json::from_value(json!({"version":1,"at":at,"revision":format!("{at:032x}"),"running":2,"total":2,"rows":rows})).unwrap()
    }

    #[test]
    fn containers_only_reuse_pages_across_compatible_series() {
        let f = sample(1000);
        let original = private(&f, "clé de banc", [4; 32]).0;
        let mut rolling = original.clone();
        rolling["_scope"][0][1] = json!(825);
        rolling["_scope"][0][2] = json!(825);
        assert!(same_series(&original, &rolling));
        rolling["_scope"][0][2] = json!(826);
        assert!(!same_series(&original, &rolling));
        let valid = |alter: &dyn Fn(&mut Frame)| {
            let mut updated = f.clone();
            alter(&mut updated);
            same_series(&original, &private(&updated, "clé de banc", [5; 32]).0)
        };
        assert!(valid(&|f| f.rows[0].1.as_mut().unwrap().memory = Some(0)));
        assert!(!valid(&|f| f.rows.swap(0, 1)));
        assert!(!valid(
            &|f| f.rows[0].1.as_mut().unwrap().network_age = Some(0)
        ));
        assert!(!valid(&|f| f.rows[0].1.as_mut().unwrap().io_age = Some(0)));
        assert!(!valid(&|f| f.rows[1].1.as_mut().unwrap().owner = 2));
        assert!(!valid(&|f| f.rows[1].0.stack = Some("nouvelle".into())));
    }

    #[test]
    fn containers_rotation_drops_the_reserved_answer_and_keeps_the_worker_bound() {
        let mut ctx = Context::mock(1020, |_, _| Ok(serde_json::to_vec(&sample(1000)).unwrap()));
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_DOCKER", Ok("1".to_owned())),
                ("PORTAL_PROBE_KEY", Ok("73ba".repeat(16))),
            ]
            .into(),
        ));
        let tmp = tempfile::tempdir().unwrap();
        let mut r = Recorder::start(tmp.path());
        let now = std::time::Instant::now();
        assert!(!r.poll_containers(&ctx, now, false));
        assert!(r.poll_containers(&ctx, now, true));
        r.reset_source("services");
        while r.poll_containers(&ctx, now, false) {
            assert!(now.elapsed() < std::time::Duration::from_secs(2));
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        assert!(ctx.cache_get(CACHE).is_none());
        assert!(r.docker.last.is_none());
    }

    #[test]
    fn containers_expire_at_source_and_store_no_name() {
        let mut ctx = Context::mock(1020, |service, path| {
            assert_eq!((service, path), ("sonde", "/containers"));
            Ok(serde_json::to_vec(&sample(1000)).unwrap())
        });
        assert!(ctx.sonde_containers().is_none());
        ctx.inputs = Some(Arc::new(
            [
                ("PORTAL_PROBE_DOCKER", Ok("1".to_owned())),
                ("PORTAL_PROBE_KEY", Ok("73ba".repeat(16))),
            ]
            .into(),
        ));
        let tmp = tempfile::tempdir().unwrap();
        let mut r = Recorder::start(tmp.path());
        r.containers(&ctx, ctx.sonde_containers());
        let data = ctx.cache_get(CACHE).unwrap();
        let items = &data["containers"];
        assert_eq!(data["at"], 1000);
        assert_eq!(data["expires"], 1031);
        assert_eq!(items[0]["sharedNetwork"], 76.);
        assert!(items[1].get("sharedNetwork").is_none());
        assert!(items[0].get("network").is_none());
        assert_eq!(items[1]["group"], 0);
        assert!(!items.to_string().contains("generation"));
        assert!(!data.to_string().contains(&format!("{:032x}", 1)));
        assert_eq!(items[1]["cpu"], 0.);
        let ids: Vec<Option<Range>> = serde_json::from_value(data["_scope"].clone()).unwrap();
        let id = ids[0].unwrap();
        assert_eq!(id.2, Some(820));
        r.containers(&ctx, None);
        r.containers(&ctx, ctx.sonde_containers());
        assert!(ctx.cache_get(CACHE).is_none());
        r.containers(&ctx, Some(sample(1021)));
        assert!(ctx.cache_get(CACHE).is_none());
        drop(r);
        let db = History::reader(tmp.path()).unwrap();
        for (metric, value) in [0., 234., 76., 120.].into_iter().enumerate() {
            let rows = db
                .read_containers(
                    ContainerWindow {
                        now: 1020,
                        begin: 900,
                        end: 1021,
                        hourly: false,
                        metric,
                    },
                    &[Some((id.0, id.1))],
                )
                .unwrap();
            assert_eq!(rows[0][0].mean(), value);
            assert_eq!(rows[0][0].at, 1000);
        }
        let bytes = std::fs::read(tmp.path().join(FILE)).unwrap();
        for secret in ["privee", "service-1", "00000000000000000000000000000001"] {
            assert!(!bytes.windows(secret.len()).any(|x| x == secret.as_bytes()));
        }
    }
}
