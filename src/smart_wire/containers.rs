//! Trame privée de la Sonde, indépendante du corps SMART. Authentifier avant decode.
use serde::{
    Deserialize, Serialize, Serializer,
    de::{Error, SeqAccess, Visitor},
};
use std::collections::BTreeSet;

pub const MAX_FRAME: usize = 128 * 1024;
pub const FRESH: i64 = 30;
pub const ROWS: usize = 128;
pub const RETENTION: u32 = 60 * 86400;
pub const EXACT: u64 = (1 << 53) - 1;
// Enveloppe, lignes [résumé,mesure] et virgules. ASCII filtré, aucun échappement.
const _: () = assert!(121 + ROWS * 1020 + ROWS - 1 <= MAX_FRAME);

pub fn token(s: &str) -> bool {
    s.len() == 32
        && s.bytes().all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f'))
        && s.bytes().any(|c| c != b'0')
}

// Limiter avant allocation, y compris les listes de valeurs nulles.
pub fn limited<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct List<T, const N: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for List<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(out, "{N} éléments au plus")
        }
        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() == N {
                    return Err(S::Error::custom("lot trop long"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(List::<T, N>(std::marker::PhantomData))
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Ports(#[serde(deserialize_with = "limited::<_,_,32>")] pub Vec<String>);

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    pub image: Option<String>,
    pub state: Option<String>,
    pub health: Option<bool>,
    pub ports: Option<Ports>,
}
impl Summary {
    fn valid(&self) -> bool {
        let word = |s: &str| {
            !s.is_empty()
                && s.len() <= 96
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        };
        self.name.as_deref().is_none_or(word)
            && self.stack.as_deref().is_none_or(|s| {
                s.len() <= 96
                    && s.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                    && s.bytes().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_')
                    })
            })
            && self.image.as_deref().is_none_or(|s| {
                let mut p = s.split(':');
                p.next().is_some_and(|s| s != "sha256" && word(s))
                    && p.next().is_none_or(word)
                    && p.next().is_none()
            })
            && matches!(
                self.state.as_deref(),
                None | Some(
                    "running"
                        | "created"
                        | "restarting"
                        | "removing"
                        | "paused"
                        | "exited"
                        | "dead"
                )
            )
            && (self.health.is_none() || self.state.as_deref() == Some("running"))
            && self.ports.as_ref().is_none_or(|Ports(ports)| {
                let mut seen = BTreeSet::new();
                ports.len() <= 32
                    && ports.iter().all(|p| {
                        seen.insert(p)
                            && p.split_once('/').is_some_and(|(n, kind)| {
                                !n.starts_with('0')
                                    && n.bytes().all(|c| c.is_ascii_digit())
                                    && n.parse::<u16>().is_ok()
                                    && matches!(kind, "tcp" | "udp" | "sctp")
                            })
                    })
            })
    }
}

/// CPU en % de l'hôte, mémoire en octets, débits en octets/s. Durées en secondes.
/// owner est l'indice à partir de 1 du seul rapporteur RX + TX, zéro sans attribution.
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    pub generation: String,
    pub owner: u8,
    pub members: u8,
    pub cpu: Option<f64>,
    pub memory: Option<u64>,
    pub read: Option<f64>,
    pub write: Option<f64>,
    pub network: Option<f64>,
    pub age: u32,
    pub network_age: Option<u32>,
    pub io_age: Option<u32>,
}
#[derive(Clone, Deserialize)]
pub struct Row(pub Summary, pub Option<Measure>);

impl Serialize for Row {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let Self(a, b) = self;
        let summary = (&a.name, &a.stack, &a.image, &a.state, a.health, &a.ports);
        let sample = b.as_ref().map(|m| {
            (
                &m.generation,
                m.owner,
                m.members,
                m.cpu,
                m.memory,
                m.read,
                m.write,
                m.network,
                m.age,
                m.network_age,
                m.io_age,
            )
        });
        (summary, sample).serialize(s)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub version: u8,
    pub at: i64,
    pub revision: String,
    pub total: u8,
    pub running: Option<u8>,
    #[serde(deserialize_with = "limited::<_,_,ROWS>")]
    pub rows: Vec<Row>,
}

impl Frame {
    pub fn valid(&self, now: i64) -> bool {
        if self.version != 1
            || self.at <= 0
            || !now
                .checked_sub(self.at)
                .is_some_and(|dt| (0..=FRESH).contains(&dt))
            || !token(&self.revision)
            || self.rows.len() > ROWS
            || self.rows.len() != usize::from(self.total)
        {
            return false;
        }
        let (mut names, mut generations) = (BTreeSet::new(), BTreeSet::new());
        let mut running = Some(0u8);
        let mut counts = [0u8; ROWS];
        for (i, Row(s, m)) in self.rows.iter().enumerate() {
            if !s.valid() || s.name.as_ref().is_some_and(|n| !names.insert(n)) {
                return false;
            }
            let active = s.state.as_deref() == Some("running");
            running = running
                .zip(s.state.as_ref())
                .map(|(n, _)| n + u8::from(active));
            let Some(m) = m else { continue };
            let rate = |x: Option<f64>, max: f64| x.is_none_or(|v| (0.0..=max).contains(&v));
            if !active
                || s.name.is_none()
                || !token(&m.generation)
                || !generations.insert(&m.generation)
                || !rate(m.cpu, 100.)
                || m.memory.is_some_and(|b| b > EXACT)
                || !rate(m.read, EXACT as f64)
                || !rate(m.write, EXACT as f64)
                || !rate(m.network, 2. * EXACT as f64)
                || m.read.is_some() != m.write.is_some()
                || m.io_age.is_some() != m.read.is_some()
                || m.network_age.is_some() != m.network.is_some()
                || (m.age == 0 && (m.cpu.is_some() || m.read.is_some() || m.owner != 0))
                || m.age > RETENTION
                || i64::from(m.age) >= self.at
                || [m.network_age, m.io_age]
                    .into_iter()
                    .flatten()
                    .any(|a| a > m.age)
            {
                return false;
            }
            if m.owner == 0 {
                if m.members != 0 || m.network.is_some() {
                    return false;
                }
            } else {
                let j = usize::from(m.owner) - 1;
                let Some(Row(_, Some(reporter))) = self.rows.get(j) else {
                    return false;
                };
                if reporter.owner != m.owner
                    || reporter.members != m.members
                    || reporter.network_age.is_some_and(|age| age > m.age)
                    || (i == j) != m.network.is_some()
                {
                    return false;
                }
                counts[j] += 1;
            }
        }
        running == self.running
            && self
                .rows
                .iter()
                .zip(counts)
                .all(|(r, n)| n == 0 || r.1.as_ref().is_some_and(|m| m.members == n))
    }
}
