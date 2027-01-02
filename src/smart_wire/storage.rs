//! Contrat interne des mesures de stockage. Aucun nom de périphérique sur le fil.
//! Les libellés de modèles filtrés sont réservés à l’affichage privé.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const PERIOD: i64 = 15;
pub const MAX_MEMBERS: usize = 128;
pub type Block = [u32; 2];

pub fn block_id([major, minor]: Block) -> bool {
    (1..4096).contains(&major) && minor < 1 << 20
}

pub fn safe_model(name: &str) -> bool {
    (2..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" _.()+-".contains(&c))
        && name.bytes().any(|c| c.is_ascii_alphabetic())
        && !name.split_ascii_whitespace().any(|part| {
            let token = part.to_ascii_lowercase();
            ["serial", "wwn", "eui.", "sn-", "0x", "unknown", "inconnu"]
                .iter()
                .any(|prefix| token.starts_with(prefix))
                || (token.len() >= 12 && token.bytes().all(|c| c.is_ascii_hexdigit()))
        })
}

// Intermédiaire non sérialisable de la Sonde et de la démo historique.
#[derive(Default)]
pub struct Array {
    pub name: Option<String>,
    pub members: BTreeMap<String, Value>,
    pub state: Option<&'static str>,
    pub operation: Value,
    pub details: Value,
}

pub fn device(s: &str) -> bool {
    if let Some(end) = s.strip_prefix("sd") {
        return !end.is_empty() && end.bytes().all(|c| c.is_ascii_lowercase());
    }
    fn digits(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
    }
    s.strip_prefix("nvme").is_some_and(|x| {
        x.split_once('n')
            .map_or_else(|| digits(x), |(a, b)| digits(a) && digits(b))
    })
}
pub fn label(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect()
}
pub fn round(n: f64) -> f64 {
    (n * 10.).round() / 10.
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Io {
    pub block: Block,
    pub sequence: u64,
    pub counters: [u64; 8],
}

impl Io {
    pub fn valid(&self) -> bool {
        block_id(self.block)
            && self.sequence != 0
            && [1, 4]
                .into_iter()
                .all(|i| self.counters[i].checked_mul(512).is_some())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub slot: Option<u16>,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<Block>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Details {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degraded: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Raid {
    pub block: Option<Block>,
    pub state: String,
    pub members: Vec<Member>,
    pub details: Details,
    pub progress: Option<f64>,
}

impl Raid {
    pub fn valid(&self) -> bool {
        let d = &self.details;
        if self.block.is_some_and(|id| !block_id(id))
            || self.members.len() > MAX_MEMBERS
            || !matches!(
                self.state.as_str(),
                "unknown" | "degraded" | "busy" | "warning" | "healthy" | "offline"
            )
            || d.level.as_deref().is_some_and(|s| {
                !matches!(
                    s,
                    "raid0" | "raid1" | "raid4" | "raid5" | "raid6" | "raid10" | "linear"
                )
            })
            || d.condition.as_deref().is_some_and(|s| {
                !matches!(
                    s,
                    "clean"
                        | "active"
                        | "active-idle"
                        | "write-pending"
                        | "inactive"
                        | "clear"
                        | "readonly"
                        | "read-auto"
                        | "suspended"
                )
            })
            || d.action.as_deref().is_some_and(|s| {
                !matches!(
                    s,
                    "idle" | "frozen" | "check" | "repair" | "recover" | "resync" | "reshape"
                )
            })
            || d.bytes == Some(0)
            || self.progress.is_some_and(|n| {
                !(0.0..=100.0).contains(&n)
                    || matches!(d.action.as_deref(), None | Some("idle" | "frozen"))
                    || self.state == "offline"
            })
        {
            return false;
        }
        let stopped = matches!(d.condition.as_deref(), Some("inactive" | "clear"));
        if stopped != (self.state == "offline") {
            return false;
        }
        let (Some(count), Some(degraded)) = (d.members, d.degraded) else {
            return stopped
                && self.members.is_empty()
                && d.members.is_none()
                && d.degraded.is_none();
        };
        if count == 0 || usize::from(count) > MAX_MEMBERS || degraded > count {
            return false;
        }
        let mut slots = [false; MAX_MEMBERS];
        for member in &self.members {
            if !matches!(
                member.state.as_str(),
                "sync" | "pending" | "fault" | "missing" | "spare"
            ) || member.block.is_some_and(|v| !block_id(v))
                || member.label.as_deref().is_some_and(|v| !safe_model(v))
                || member
                    .size
                    .is_some_and(|n| !(0.0..=u64::MAX as f64).contains(&n))
                || (member.state == "missing"
                    && (member.block.is_some() || member.label.is_some() || member.size.is_some()))
            {
                return false;
            }
            if let Some(slot) = member.slot {
                if !(1..=count).contains(&slot)
                    || member.state == "spare"
                    || std::mem::replace(&mut slots[usize::from(slot) - 1], true)
                {
                    return false;
                }
            } else if !matches!(member.state.as_str(), "spare" | "fault") {
                return false;
            }
        }
        if !slots[..usize::from(count)].iter().all(|s| *s) {
            return false;
        }
        if self.state == "healthy" {
            return d.action.as_deref() == Some("idle")
                && degraded == 0
                && matches!(
                    d.condition.as_deref(),
                    Some("clean" | "active" | "active-idle" | "write-pending")
                )
                && self
                    .members
                    .iter()
                    .all(|m| matches!(m.state.as_str(), "sync" | "spare"));
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    pub at: i64,
    pub array: Option<Raid>,
    pub raid_io: Option<Io>,
    pub volumes: [Option<Io>; super::VOLUMES.len()],
}

impl Storage {
    pub fn valid(&self, now: i64) -> bool {
        self.at > 0
            && self.at <= now
            && self.array.as_ref().is_none_or(Raid::valid)
            && self.raid_io.is_none_or(|v| {
                v.valid()
                    && self
                        .array
                        .as_ref()
                        .is_some_and(|a| a.block == Some(v.block) && a.state != "offline")
            })
            && self.volumes.iter().enumerate().all(|(i, v)| {
                v.is_none_or(|v| {
                    v.valid()
                        && self.array.as_ref().is_none_or(|a| a.block != Some(v.block))
                        && self.volumes[..i]
                            .iter()
                            .flatten()
                            .all(|old| old.block != v.block)
                })
            })
    }
}
