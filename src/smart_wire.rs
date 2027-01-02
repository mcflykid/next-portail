//! Contrat interne unique. Aucun nom, chemin, numéro de série ou texte libre.
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    io::{self, Read},
    net::TcpStream,
    time::Instant,
};

#[path = "smart_wire/containers.rs"]
pub mod containers;
#[path = "smart_wire/storage.rs"]
pub mod storage;
pub const PORT: u16 = 9625;
pub const MAX_FRAME: usize = 48 * 1024;
pub const SYSTEM_PERIOD: i64 = 5;
pub const HOST_PERIOD: i64 = 30;
pub const HOST_AGE: i64 = HOST_PERIOD * 3;
pub const CHANNEL_LIMIT: usize = 16;
pub const MAX_DISKS: usize = 16;
pub const PERIOD: i64 = 1800;
pub const MAX_AGE: i64 = PERIOD + 300;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Health {
    Passed,
    Failed,
    Standby,
    Missing,
    Unavailable,
    Timeout,
    Denied,
    Unsupported,
    Stale,
    Unknown,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Ata,
    Nvme,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Power {
    pub kind: Bus,
    pub hours: Option<u32>,
    pub cycles: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disk {
    pub slot: u8,
    pub block: Option<[u32; 2]>,
    pub state: Health,
    pub celsius: Option<i16>,
    pub bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<Power>,
}

/// Compteurs noyau, relevés plus souvent que le matériel. Aucune chaîne fournie par l’hôte.
pub type CpuTicks = [u64; 8];
pub const CORE_LIMIT: usize = 32;

// Ne jamais laisser une charge aberrante faire rejeter les autres séries par SQLite.
pub fn valid_load(n: f64) -> bool {
    (0.0..=1e100).contains(&n)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub cache_bytes: Option<u64>,
    pub buffers_bytes: Option<u64>,
    pub swap_total_bytes: Option<u64>,
    pub swap_used_bytes: Option<u64>,
}

impl Memory {
    pub fn valid(&self) -> bool {
        self.total_bytes > 0
            && self.available_bytes.checked_add(self.used_bytes) == Some(self.total_bytes)
            && self.cache_bytes.is_none_or(|v| v <= self.total_bytes)
            && self.buffers_bytes.is_none_or(|v| v <= self.total_bytes)
            && self
                .swap_used_bytes
                .is_none_or(|used| self.swap_total_bytes.is_some_and(|total| used <= total))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct System {
    pub at: i64,
    /// Empreinte opaque de la génération du noyau et de la Sonde.
    pub epoch: Option<[u64; 2]>,
    pub cpu: Option<CpuTicks>,
    pub cores: Vec<(u8, CpuTicks)>,
    pub memory: Option<Memory>,
    pub load: Option<[f64; 3]>,
    /// Compteurs cumulés en octets, entrée et sortie indépendantes.
    pub swap: [Option<u64>; 2],
}

impl System {
    pub fn valid(&self, now: i64) -> bool {
        self.at > 0
            && self.at <= now
            && self.epoch.is_none_or(|v| v != [0, 0])
            && (self.epoch.is_some() || (self.cpu.is_none() && self.swap == [None, None]))
            && (self.cpu.is_some() || self.cores.is_empty())
            && self.cores.len() <= CORE_LIMIT
            && self
                .cores
                .iter()
                .all(|(id, _)| usize::from(*id) < CORE_LIMIT)
            && self.cores.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self.memory.is_none_or(|m| m.valid())
            && self
                .load
                .is_none_or(|load| load.into_iter().all(valid_load))
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub version: u8,
    pub checked: i64,
    pub disks: Vec<Disk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<Host>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<storage::Storage>,
}

pub fn count(raw: &str) -> Option<usize> {
    let n: usize = raw.parse().ok()?;
    (n <= MAX_DISKS && n.to_string() == raw).then_some(n)
}

pub fn fresh(checked: i64, now: i64) -> bool {
    checked > 0 && checked <= now && now - checked < MAX_AGE
}

impl Snapshot {
    // Le Portail 0.5.0 refuse tout champ inconnu, même dans les objets imbriqués.
    // La Sonde projette son relevé. Le Portail refuse une trame v1 qui aurait
    // besoin de cette projection après réception.
    pub fn project_v1(&mut self) -> bool {
        let mut changed = self.version != 1;
        self.version = 1;
        changed |= self.system.take().is_some();
        changed |= self.storage.take().is_some();
        for disk in &mut self.disks {
            changed |= disk.power.take().is_some();
        }
        if let Some(host) = &mut self.host {
            changed |= host.tcp.take().is_some();
            if let Ok(link) = &mut host.network {
                changed |= link.faults.take().is_some();
            }
            if let Some(volumes) = &mut host.volumes {
                for volume in volumes.iter_mut().flatten() {
                    changed |= volume.inodes.take().is_some();
                }
            }
        }
        changed
    }

    pub fn valid(&self, n: usize, now: i64) -> bool {
        (match (&self.system, self.version) {
            (None, 1) => self.storage.is_none(),
            (Some(sys), 2) => {
                sys.valid(now)
                    && self.host.as_ref().is_none_or(|h| h.at <= sys.at)
                    && self.storage.as_ref().is_none_or(|s| s.valid(sys.at))
            }
            _ => false,
        }) && self.checked > 0
            && self.checked <= now
            && self.host.as_ref().is_none_or(|h| h.valid(now))
            && n <= MAX_DISKS
            && self.disks.len() == n
            && self.disks.iter().enumerate().all(|(i, d)| {
                let measured = matches!(d.state, Health::Passed | Health::Failed);
                usize::from(d.slot) == i + 1
                    && (!measured || d.block.is_some())
                    && (measured || (d.celsius.is_none() && d.bytes.is_none() && d.power.is_none()))
                    && (d.state != Health::Missing || d.block.is_none())
                    && d.celsius.is_none_or(|t| (-40..=125).contains(&t))
                    && d.bytes.is_none_or(|b| (1..=i64::MAX as u64).contains(&b))
                    && d.block.is_none_or(|[major, minor]| {
                        (1..4096).contains(&major)
                            && minor < (1 << 20)
                            && !self.disks[..i].iter().any(|old| old.block == d.block)
                    })
            })
    }
}

// Le client transmet un défi aléatoire et sa preuve. La réponse est liée
// à ce défi dans un domaine différent. La clé reste dans les deux services.
pub struct Key(Hmac<Sha256>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    // Contrats indépendants des versions des images. Chaque demande authentifie
    // son flux et son schéma, y compris si aucune option matérielle n'est active.
    Host,
    HostV1,
    Containers,
}

impl Feed {
    pub fn max(self) -> usize {
        match self {
            Self::Host => MAX_FRAME,
            Self::HostV1 => 8192,
            Self::Containers => containers::MAX_FRAME,
        }
    }
}

impl Key {
    pub fn parse(token: &str) -> Option<Self> {
        (token.len() == 64
            && token.bytes().all(|c| c.is_ascii_hexdigit())
            && token.bytes().any(|c| c != token.as_bytes()[0]))
        .then(|| Self(Hmac::<Sha256>::new_from_slice(token.as_bytes()).expect("hmac")))
    }

    pub fn proof(&self, feed: Feed, nonce: &[u8; 32], data: Option<&[u8]>) -> Hmac<Sha256> {
        let mut mac = self.0.clone();
        mac.update(match (feed, data.is_some()) {
            (Feed::Host, false) => b"next-smart/v2/request",
            (Feed::Host, true) => b"next-smart/v2/response",
            (Feed::HostV1, false) => b"next-smart/v1/request",
            (Feed::HostV1, true) => b"next-smart/v1/response",
            (Feed::Containers, false) => b"next-containers/v1/request",
            (Feed::Containers, true) => b"next-containers/v1/response",
        });
        mac.update(nonce);
        if let Some(data) = data {
            match feed {
                Feed::Host => mac.update(&(data.len() as u16).to_be_bytes()),
                Feed::HostV1 => (),
                Feed::Containers => mac.update(&(data.len() as u32).to_be_bytes()),
            }
            mac.update(data);
        }
        mac
    }
}

// Un délai global même lorsque le pair envoie les octets au compte-gouttes.
pub struct Reader(pub TcpStream, pub Instant);

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self
            .1
            .checked_duration_since(Instant::now())
            .ok_or(io::ErrorKind::TimedOut)?;
        self.0.set_read_timeout(Some(remaining))?;
        self.0.read(buf)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Issue {
    Missing,
    Denied,
    Unsupported,
    Unknown,
    Stale,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Up,
    Down,
    Dormant,
    LowerLayerDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interface {
    pub index: u32,
    pub link: Result<Link, Issue>,
    pub rx: u64,
    pub tx: u64,
    /// Erreurs RX/TX puis paquets rejetés RX/TX. Aucun identifiant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faults: Option<[u64; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Package,
    Temperature,
    Fan,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Channel {
    pub chip: u8,
    pub channel: u8,
    pub kind: Kind,
    pub value: Result<i32, Issue>,
}

/// Octets bruts d'un seul système de fichiers, jamais une somme de montages.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    pub block: [u32; 2],
    pub total: u64,
    pub used: u64,
    pub free: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inodes: Option<[u64; 2]>,
}

impl Space {
    pub fn valid(&self) -> bool {
        (1..4096).contains(&self.block[0])
            && self.block[1] < (1 << 20)
            && (1..=i64::MAX as u64).contains(&self.total)
            && self
                .used
                .checked_add(self.free)
                .is_some_and(|sum| sum <= self.total)
    }
}

pub const VOLUMES: [&str; 3] = ["root", "home", "data"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub at: i64,
    pub uptime: Result<u64, Issue>,
    pub network: Result<Interface, Issue>,
    /// Compteurs TCP de l'hôte, CurrEstab puis tw. Aucune adresse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tcp: Option<Result<[u32; 2], Issue>>,
    pub sensors: Result<Vec<Channel>, Issue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volumes: Option<[Result<Space, Issue>; VOLUMES.len()]>,
}

impl Host {
    pub fn valid(&self, now: i64) -> bool {
        self.at > 0
            && self.at <= now
            && self
                .uptime
                .map_or(true, |seconds| seconds <= self.at as u64)
            && self.network.map_or(true, |nic| nic.index > 0)
            && self.sensors.as_ref().map_or(true, |s| {
                (1..=CHANNEL_LIMIT).contains(&s.len())
                    && s.iter().enumerate().all(|(i, x)| {
                        let fan = x.kind == Kind::Fan;
                        (1..=64).contains(&x.channel)
                            && x.value.map_or(true, |value| {
                                if fan {
                                    (0..=100_000).contains(&value)
                                } else {
                                    (-40_000..=150_000).contains(&value)
                                }
                            })
                            && !s[..i].iter().any(|old| {
                                old.chip == x.chip
                                    && old.channel == x.channel
                                    && (old.kind == Kind::Fan) == fan
                            })
                    })
            })
    }

    pub fn current(&self, now: i64) -> bool {
        self.valid(now) && now - self.at < HOST_AGE
    }
}
