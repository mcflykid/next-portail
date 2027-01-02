//! Journal privé de la Sonde. Les seules chaînes proviennent des tables
//! ci-dessous. Aucune valeur de capteur, de requête ou de configuration.
use crate::{
    Authenticated, Feed,
    wire::{
        self, Health, Issue, Snapshot,
        containers::{Frame, Row},
    },
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

type Label = (&'static str, &'static str);
const MISSING: Label = ("missing", "source absente");
const STALE: Label = ("stale", "relevé périmé ou non confirmé");
const UNKNOWN: Label = ("unknown", "état indéterminé");
const UNAVAILABLE: Label = ("unavailable", "mesure indisponible");
const PARTIAL: Label = ("partial", "mesures incomplètes");
const DENIED: Label = ("denied", "lecture refusée");
const UNSUPPORTED: Label = ("unsupported", "source non prise en charge");
const REJECTED: Label = ("rejected", "demande incomplète ou non authentifiée");

fn issue(value: Issue) -> Label {
    match value {
        Issue::Missing => MISSING,
        Issue::Denied => DENIED,
        Issue::Unsupported => UNSUPPORTED,
        Issue::Unknown => UNKNOWN,
        Issue::Stale => STALE,
        Issue::Unavailable => UNAVAILABLE,
    }
}

fn sequence() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn utc(seconds: libc::time_t) -> Option<String> {
    let mut stamp = std::mem::MaybeUninit::uninit();
    // SAFETY: gmtime_r écrit dans un tampon local de type tm, lu seulement en cas de succès.
    let tm = unsafe { libc::gmtime_r(&seconds, stamp.as_mut_ptr()).as_ref()? };
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        i64::from(tm.tm_year) + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    ))
}

fn format_line(mut event: Value, elapsed: Duration) -> String {
    event["time"] = json!(utc(crate::now()));
    event["duration_ms"] = json!(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX));
    event["version"] = json!(env!("CARGO_PKG_VERSION"));
    event["service"] = json!("sonde");
    event["component"] = json!("sonde");
    if let Some(sha) = option_env!("PORTAL_BUILD_SHA")
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        event["build"] = json!(sha);
    }
    let mut line = event.to_string();
    if line.len() >= 1024 {
        line = json!({
            "time": event["time"], "service": "sonde", "version": env!("CARGO_PKG_VERSION"),
            "level": "warn", "component": "journal", "operation": "écriture",
            "duration_ms": 0, "result": "ligne trop longue", "correlation": sequence(),
            "source": "journal", "reason": "taille dépassée", "repetitions": 0,
            "code": "log.oversize", "message": "Le journal a écarté un événement trop long.",
            "hint": "Vérifiez la taille des libellés dans le journal de la Sonde.",
        })
        .to_string();
    }
    line.push('\n');
    line
}

fn emit(event: Value, elapsed: Duration) {
    let line = format_line(event, elapsed);
    let _ = io::stderr().lock().write_all(line.as_bytes());
}

pub(super) enum Stop {
    Invalid,
    Flag,
    KeyMissing,
    KeyInvalid,
    Devices,
    Bind,
    Worker,
    Clock,
    Listener,
}

pub(super) fn stop(cause: Stop, elapsed: Duration) {
    let (reason, hint) = match cause {
        Stop::Invalid => (
            "invalid",
            "Utilisez l’image Linux de la Sonde sans argument supplémentaire.",
        ),
        Stop::Flag => (
            "flag",
            "Déclarez les options RAID, Docker et génération de clé avec 0 ou 1.",
        ),
        Stop::KeyMissing => (
            "key_missing",
            "Vérifiez la présence de la clé partagée dans la Sonde.",
        ),
        Stop::KeyInvalid => (
            "key_invalid",
            "Vérifiez le montage privé, les permissions et le format de la clé partagée.",
        ),
        Stop::Devices => (
            "devices",
            "Vérifiez le nombre et la déclaration des disques SMART.",
        ),
        Stop::Bind => (
            "bind",
            "Vérifiez la disponibilité du port interne dans le conteneur.",
        ),
        Stop::Worker => (
            "worker",
            "Vérifiez les ressources et les limites de processus de la Sonde.",
        ),
        Stop::Clock => ("clock", "Vérifiez la date de l’hôte."),
        Stop::Listener => (
            "listener",
            "Vérifiez le réseau interne et la limite de descripteurs de la Sonde.",
        ),
    };
    let stage = if matches!(cause, Stop::Listener) {
        "server"
    } else {
        "startup"
    };
    emit(
        json!({"level":"error","operation":"arrêt","result":"indisponible",
        "correlation":sequence(), "source":stage,"reason":reason,"repetitions":0,
        "code":format!("sonde.{stage}.{reason}"),"message":"La Sonde s’est arrêtée.","hint":hint}),
        elapsed,
    );
}

pub(super) fn started(md: bool, drives: usize, docker: bool, elapsed: Duration) {
    emit(
        json!({"level":"info","operation":"démarrage","result":"en écoute",
        "correlation":sequence(),"source":"startup","code":"sonde.startup.ready",
        "message":"Serveur interne en écoute. Première collecte en cours.",
        "hint":"Contrôlez ensuite la réception des trames dans le Portail.",
        "host_versions":[1,2],"raid":md,"smart_slots":drives,"docker":docker}),
        elapsed,
    );
}

fn hint(source: &str, code: &str, frame: bool) -> &'static str {
    match (source, code) {
        (_, "worker") => "Vérifiez les ressources et les limites de processus de la Sonde.",
        (_, "write") => "Vérifiez la disponibilité du Portail et le réseau interne.",
        (_, "unavailable") if frame => {
            "Vérifiez le flux activé, la collecte et la taille de la trame."
        }
        _ if frame => "Comparez la trame au journal du Portail avec frame_id.",
        ("request", _) => {
            "Vérifiez la clé partagée, les versions compatibles et le réseau interne."
        }
        ("docker", _) => "Contrôlez le tmpfs privé, la date et les compteurs du relais filtré.",
        ("snapshot", _) => "Vérifiez la cohérence, la date et la taille du relevé.",
        ("cpu", _) => "Contrôlez les lectures procfs du démarrage, des temps CPU et de la charge.",
        ("ram", _) => "Contrôlez les lectures procfs de la mémoire et du swap.",
        ("smart", "failed") => "Contrôlez les disques physiques indépendamment du RAID.",
        ("smart", "standby") => "Attendez une lecture après le réveil naturel du disque.",
        ("smart", _) => {
            "Vérifiez les disques déclarés, leur identité et le transport SMART autorisé."
        }
        ("storage", _) => "Vérifiez la fraîcheur des relevés de blocs et des volumes.",
        ("raid", _) => "Vérifiez la grappe déclarée, ses membres et les compteurs md.",
        ("host", _) => {
            "Contrôlez la fraîcheur du relevé hôte et la lecture du temps de fonctionnement."
        }
        ("temperature", _) => {
            "Vérifiez les capteurs de température et de ventilation en lecture seule."
        }
        ("network", _) => "Contrôlez le lien et l’origine commune des compteurs de l’interface.",
        ("tcp", _) => "Vérifiez les deux résumés TCP du même hôte montés en lecture seule.",
        ("volumes", _) => "Contrôlez les témoins en lecture seule et les compteurs de bloc.",
        _ => "Vérifiez les événements de la même corrélation.",
    }
}

#[derive(Default)]
struct Channel {
    incident: Option<(Label, u64)>,
    recent: [Option<Instant>; 3],
    repeats: u32,
}

impl Channel {
    // Trois transitions au plus par source sur une minute glissante, même
    // en cas d’alternance. Un refus ne consomme jamais le budget d’un capteur.
    fn event(
        &mut self,
        now: Instant,
        debug: bool,
        source: &'static str,
        cause: Option<Label>,
        request: Option<&Authenticated<'_>>,
    ) -> Option<Value> {
        let last = self.incident;
        let normal = last.is_none() && cause.is_none();
        if normal && !debug {
            return None;
        }
        let since = |at| now.saturating_duration_since(at).as_secs();
        if self.recent[0].is_some_and(|t| since(t) < 60)
            || (cause == last.map(|v| v.0)
                && self.recent[2].is_some_and(|t| since(t) < if normal { 60 } else { 900 }))
        {
            self.repeats = self.repeats.saturating_add(1);
            return None;
        }
        let id = last.map_or_else(sequence, |v| v.1);
        self.incident = cause.map(|c| (c, id));
        self.recent.rotate_left(1);
        self.recent[2] = Some(now);
        let frame = request.is_some();
        let ((code, reason), level, result, message) = match cause {
            Some(("standby", s)) => (
                ("standby", s),
                "info",
                "en veille",
                "Lecture SMART différée.",
            ),
            Some(("failed", s)) => (
                ("failed", s),
                "error",
                "défaillance",
                "SMART signale une défaillance.",
            ),
            Some(("degraded", s)) => (
                ("degraded", s),
                "error",
                "dégradée",
                "La grappe est dégradée.",
            ),
            Some(PARTIAL) => (
                PARTIAL,
                "warn",
                "partielle",
                "Une partie des mesures manque.",
            ),
            Some(STALE) => (STALE, "warn", "périmée", "Le relevé n’est plus confirmé."),
            Some(REJECTED) => (REJECTED, "warn", "refusée", "La demande a été refusée."),
            Some(c) if frame => (
                c,
                "warn",
                "indisponible",
                "La réponse n’a pas pu être envoyée.",
            ),
            Some(c) => (
                c,
                "warn",
                "indisponible",
                "La collecte requiert une vérification.",
            ),
            None if last.is_some() => (
                ("restored", "reprise confirmée"),
                "info",
                "rétablie",
                "La source répond à nouveau.",
            ),
            None if frame => (
                ("sent", "réponse écrite"),
                "debug",
                "envoyée",
                "La trame a été envoyée.",
            ),
            None => (
                ("ok", "relevé disponible"),
                "debug",
                "disponible",
                "La collecte est disponible.",
            ),
        };
        let domain = if frame { "frame" } else { source };
        let operation = if frame || source == "request" {
            "réponse"
        } else {
            "collecte"
        };
        let mut event = json!({
            "source": source, "level": level, "operation": operation, "result": result,
            "reason": reason, "repetitions": std::mem::take(&mut self.repeats), "correlation": id,
            "code": format!("sonde.{domain}.{code}"), "message": message,
            "hint": hint(source, code, frame),
        });
        if let Some(auth) = request {
            let prefix = u64::from_be_bytes(auth.nonce[..8].try_into().ok()?);
            event["frame_id"] = json!(format!("{prefix:016x}"));
        }
        Some(event)
    }
}

pub(super) struct Journal {
    #[cfg(test)]
    pub(super) lines: Vec<String>,
    debug: bool,
    channels: BTreeMap<&'static str, Channel>,
    started: Instant,
    smart: Option<Instant>,
    baseline: Option<Instant>,
    volumes: [bool; 3],
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            #[cfg(test)]
            lines: Vec::new(),
            debug: std::env::var("PORTAL_LOG_LEVEL").as_deref() == Ok("debug"),
            channels: BTreeMap::new(),
            started: Instant::now(),
            smart: None,
            baseline: None,
            volumes: [false; 3],
        }
    }
}

impl Journal {
    fn record(
        &mut self,
        source: &'static str,
        cause: Option<Label>,
        elapsed: Duration,
        request: Option<&Authenticated<'_>>,
    ) {
        if let Some(event) = self.channels.entry(source).or_default().event(
            Instant::now(),
            self.debug,
            source,
            cause,
            request,
        ) {
            #[cfg(not(test))]
            emit(event, elapsed);
            #[cfg(test)]
            self.lines.push(format_line(event, elapsed));
        }
    }
    pub(super) fn rejected(&mut self, elapsed: Duration) {
        self.record("request", Some(REJECTED), elapsed, None);
    }
    pub(super) fn response(
        &mut self,
        request: &Authenticated<'_>,
        sent: Option<bool>,
        elapsed: Duration,
    ) {
        let source = match request.feed {
            Feed::Host => "host_v2",
            Feed::HostV1 => "host_v1",
            Feed::Containers => "docker",
        };
        let cause = match sent {
            None => Some(UNAVAILABLE),
            Some(false) => Some(("write", "délai ou erreur d’écriture")),
            Some(true) => None,
        };
        self.record(source, cause, elapsed, Some(request));
    }
    pub(super) fn docker(
        &mut self,
        readable: bool,
        frame: Option<&Frame>,
        valid: bool,
        elapsed: Duration,
    ) {
        let cause = match frame {
            None if !readable => Some(("unreadable", "projection absente ou lecture refusée")),
            None => Some(("invalid", "projection invalide, périmée ou contradictoire")),
            Some(_) if !valid => Some(("oversize", "projection refusée à l’encodage")),
            Some(f)
                if f.running.is_none()
                    || f.rows.iter().any(|Row(s, m)| {
                        s.state.as_deref() == Some("running")
                            && m.as_ref().is_none_or(|m| {
                                m.memory.is_none()
                                    || (m.age > 0
                                        && (m.cpu.is_none() || m.read.is_none() || m.owner == 0))
                            })
                    }) =>
            {
                Some(PARTIAL)
            }
            // Une première base après coupure ne prouve aucun débit. Ne pas
            // annoncer de reprise avant le point suivant. Borner cette attente.
            Some(f)
                if f.rows
                    .iter()
                    .any(|Row(_, m)| m.as_ref().is_some_and(|m| m.age == 0)) =>
            {
                let since = self.baseline.get_or_insert_with(Instant::now);
                if since.elapsed().as_secs() <= wire::containers::FRESH as u64 {
                    return;
                }
                Some(PARTIAL)
            }
            Some(_) => None,
        };
        if cause != Some(PARTIAL) {
            self.baseline = None;
        }
        self.record("docker", cause, elapsed, None);
    }

    // Les durées portent sur le prélèvement système et l'assemblage du lot.
    // Les familles lentes sont évaluées telles qu’elles seront servies.
    pub(super) fn snapshot(
        &mut self,
        data: &Snapshot,
        md: bool,
        verified: bool,
        valid: bool,
        elapsed: Duration,
    ) {
        let age = self.started.elapsed().as_secs();
        let sys = data.system.as_ref();
        let cpu = match sys {
            Some(s) if s.epoch.is_none() => Some(("epoch", "génération du noyau non attestée")),
            Some(s) if s.cpu.is_some() => {
                (s.cores.is_empty() || s.load.is_none()).then_some(PARTIAL)
            }
            _ => Some(UNAVAILABLE),
        };
        let ram = match sys.and_then(|s| s.memory) {
            None => Some(UNAVAILABLE),
            Some(m) => (m.cache_bytes.is_none()
                || m.buffers_bytes.is_none()
                || m.swap_used_bytes.is_none()
                || sys.is_some_and(|s| s.swap.contains(&None)))
            .then_some(PARTIAL),
        };
        self.record(
            "snapshot",
            (!valid).then_some(("invalid", "lot refusé")),
            elapsed,
            None,
        );
        self.record("cpu", cpu, elapsed, None);
        self.record("ram", ram, elapsed, None);
        if !data.disks.is_empty() {
            if verified {
                self.smart = Some(Instant::now());
                let cause = data
                    .disks
                    .iter()
                    .filter_map(|d| match d.state {
                        Health::Passed => None,
                        Health::Failed => Some((9, ("failed", "défaillance signalée"))),
                        Health::Denied => Some((8, DENIED)),
                        Health::Timeout => Some((7, ("timeout", "délai de lecture dépassé"))),
                        Health::Missing => Some((6, MISSING)),
                        Health::Unsupported => Some((5, UNSUPPORTED)),
                        Health::Unknown => Some((4, UNKNOWN)),
                        Health::Stale => Some((3, STALE)),
                        Health::Unavailable => Some((2, UNAVAILABLE)),
                        Health::Standby => Some((1, ("standby", "disque en veille"))),
                    })
                    .max()
                    .map(|(_, c)| c);
                self.record("smart", cause, elapsed, None);
            // Au démarrage, laisser finir la première série SMART et les
            // contrôles d’identité suivants, y compris avec 16 disques déclarés.
            } else if self.smart.map_or(age >= 120, |at| {
                at.elapsed().as_secs() >= 3 * wire::storage::PERIOD as u64
            }) {
                self.record("smart", Some(STALE), elapsed, None);
            }
        }
        let storage = data.storage.as_ref();
        if storage.is_some() || age >= 3 * wire::storage::PERIOD as u64 {
            self.record("storage", storage.is_none().then_some(STALE), elapsed, None);
            if md {
                let cause = match storage
                    .and_then(|v| v.array.as_ref())
                    .map(|r| r.state.as_str())
                {
                    None => Some(UNAVAILABLE),
                    Some("degraded") => Some(("degraded", "membres dégradés")),
                    Some("offline") => Some(("offline", "grappe hors ligne")),
                    Some("warning") => Some(("warning", "état de la grappe à vérifier")),
                    Some("healthy" | "busy") => storage
                        .is_some_and(|v| v.raid_io.is_none())
                        .then_some(PARTIAL),
                    _ => Some(UNKNOWN),
                };
                self.record("raid", cause, elapsed, None);
            }
        }
        let Some(host) = data.host.as_ref() else {
            if age >= wire::HOST_AGE as u64 || self.channels.contains_key("host") {
                self.record("host", Some(STALE), elapsed, None);
            }
            return;
        };
        self.record("host", host.uptime.err().map(issue), elapsed, None);
        let sensors = match &host.sensors {
            Err(i) => Some(issue(*i)),
            Ok(rows) => rows
                .iter()
                .find_map(|r| r.value.err().map(issue))
                .or_else(|| {
                    (!rows.iter().any(|r| r.kind != wire::Kind::Fan)).then_some(UNAVAILABLE)
                }),
        };
        self.record("temperature", sensors, elapsed, None);
        let network = match host.network {
            Err(i) => Some(issue(i)),
            Ok(nic) => match nic.link {
                Err(i) => Some(issue(i)),
                Ok(wire::Link::Down | wire::Link::LowerLayerDown) => Some(("down", "lien inactif")),
                _ => None,
            },
        };
        self.record("network", network, elapsed, None);
        if host.tcp.is_some() || self.channels.contains_key("tcp") {
            let tcp = host.tcp.unwrap_or(Err(Issue::Missing)).err().map(issue);
            self.record("tcp", tcp, elapsed, None);
        }
        if let Some(storage) = storage {
            let cause = match &host.volumes {
                None => Some(UNAVAILABLE),
                Some(rows) => volume_issue(rows, storage, &mut self.volumes),
            };
            self.record("volumes", cause, elapsed, None);
        }
    }
}

fn volume_issue(
    rows: &[Result<wire::Space, Issue>; 3],
    storage: &wire::storage::Storage,
    seen: &mut [bool; 3],
) -> Option<Label> {
    let mut cause = None;
    for (i, row) in rows.iter().enumerate() {
        match row {
            Err(Issue::Missing) if !seen[i] => continue,
            Err(error) => {
                // Un témoin refusé a bien été vu. Sa disparition n’est pas une reprise.
                seen[i] = true;
                cause = Some(issue(*error));
            }
            Ok(volume) => {
                seen[i] = true;
                let shared = storage
                    .array
                    .as_ref()
                    .is_some_and(|a| a.block == Some(volume.block))
                    || rows[..i]
                        .iter()
                        .any(|s| s.is_ok_and(|s| s.block == volume.block));
                if !shared && storage.volumes[i].is_none() {
                    cause.get_or_insert(PARTIAL);
                }
            }
        }
    }
    cause
}

#[test]
fn interval_and_recovery_use_a_bounded_monotonic_window() {
    let start = Instant::now();
    let mut slot = Channel::default();
    let mut event = |second, cause| {
        slot.event(
            start + Duration::from_secs(second),
            false,
            "cpu",
            cause,
            None,
        )
    };
    assert!(event(0, None).is_none());
    let first = event(0, Some(MISSING)).unwrap();
    for t in 1..900 {
        assert!(event(t, Some(MISSING)).is_none());
    }
    let summary = event(900, Some(MISSING)).unwrap();
    assert_eq!(summary["repetitions"], 899);
    assert_eq!(summary["correlation"], first["correlation"]);
    assert!(event(901, Some(DENIED)).is_some());
    let restored = event(902, None).unwrap();
    assert_eq!(restored["code"], "sonde.cpu.restored");
    assert_eq!(restored["correlation"], first["correlation"]);
    for t in 903..960 {
        assert!(event(t, Some(DENIED)).is_none());
    }
    let next = event(960, Some(DENIED)).unwrap();
    assert_eq!(next["repetitions"], 57);
    assert_ne!(next["correlation"], first["correlation"]);
    let mut debug = Channel::default();
    for t in 0..180 {
        assert_eq!(
            debug
                .event(start + Duration::from_secs(t), true, "cpu", None, None)
                .is_some(),
            t % 60 == 0
        );
    }
}

#[test]
fn lines_are_bounded_and_always_valid_json() {
    assert_eq!(utc(0).as_deref(), Some("1970-01-01T00:00:00Z"));
    let line = format_line(json!({"message":"intrus\n".repeat(300)}), Duration::MAX);
    assert!(line.len() <= 1024 && !line.contains("intrus"));
    assert_eq!(
        serde_json::from_str::<Value>(&line).unwrap()["code"],
        "log.oversize"
    );
}

#[test]
fn sent_requires_debug_and_authentication() {
    use hmac::Mac;
    let key = crate::Key::parse(&"01a9".repeat(16)).unwrap();
    let nonce = [0x3e; 32];
    let mut challenge = [0; 64];
    challenge[..32].copy_from_slice(&nonce);
    challenge[32..].copy_from_slice(&key.proof(Feed::Host, &nonce, None).finalize().into_bytes());
    let auth = crate::authenticate(&key, Feed::Host, &challenge).unwrap();
    let mut log = Journal {
        debug: false,
        ..Journal::default()
    };
    log.response(&auth, Some(true), Duration::ZERO);
    assert!(log.lines.is_empty());
    log.debug = true;
    for _ in 0..100 {
        log.response(&auth, Some(true), Duration::ZERO);
    }
    assert_eq!(log.lines.len(), 1);
    let v: Value = serde_json::from_str(&log.lines[0]).unwrap();
    assert_eq!(v["frame_id"], "3e".repeat(8));
    assert_eq!(v["code"], "sonde.frame.sent");
    assert_eq!(v["level"], "debug");
}
