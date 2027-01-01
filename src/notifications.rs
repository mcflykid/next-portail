//! Avis facultatifs. Réserver les tentatives dans le même point de reprise
//! que le relevé avant de transmettre. Une réponse perdue ne prouve pas
//! qu’un destinataire n’a rien reçu. Ne jamais rejouer un envoi incertain.
use crate::{
    dispatch::{Clock, Window},
    settings::{Alerts, Channel, Settings},
};
use jiff::{Timestamp, tz::TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

mod delivery;
mod facts;
#[cfg(test)]
pub(crate) mod tests;
use delivery::Destination;
use facts::{Cause, Origin};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Info,
    Recovery,
    Warning,
    Critical,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Mark {
    kind: Kind,
    since: i64,
}

// Les seules clés conservées viennent du vocabulaire fermé des causes
// actuelles. Aucun texte, montant, compte, ni adresse dans le point de reprise.
#[derive(Serialize, Deserialize)]
struct Track {
    mark: Mark,
    first: i64,
    #[serde(default)]
    cancelled: bool,
    sent: BTreeMap<Kind, (i64, i64)>,
}

impl Track {
    fn resume(previous: &Value, cause: &Cause, now: i64) -> Option<Self> {
        let old = Self::deserialize(previous).ok().filter(|v| {
            (1..=now).contains(&v.first)
                && v.sent
                    .values()
                    .all(|&(since, at)| (1..=now).contains(&at) && (0..=at).contains(&since))
        });
        if matches!(cause.origin, Origin::Awaiting) {
            return old;
        }
        let same = old.as_ref().is_some_and(|v| v.mark == cause.mark);
        if !same {
            match cause.origin {
                Origin::Opening(false) if old.as_ref()?.mark.since != cause.mark.since => {
                    return None;
                }
                Origin::Recovery(since) => {
                    let start = since?;
                    if !old.as_ref()?.sent.iter().any(|(kind, &(origin, _))| {
                        matches!(kind, Kind::Warning | Kind::Critical) && start == origin
                    }) {
                        return None;
                    }
                }
                _ => {}
            }
        }
        let mut track = old.unwrap_or(Self {
            mark: cause.mark,
            first: now,
            cancelled: false,
            sent: BTreeMap::new(),
        });
        if !same {
            track.cancelled = false;
            // Actualiser le montant d’un avis privé en attente sans faire
            // repartir son délai à chaque nouvelle mesure.
            if !matches!(cause.origin, Origin::Private)
                || track.mark.kind != cause.mark.kind
                || track
                    .sent
                    .get(&track.mark.kind)
                    .is_some_and(|v| v.0 == track.mark.since)
            {
                track.first = now;
            }
            track.mark = cause.mark;
        }
        Some(track)
    }

    fn pending(&self, now: i64, silence: u32) -> bool {
        let Mark { kind, since } = self.mark;
        // Une baisse de gravité n’est ni une nouvelle panne ni un retour.
        if kind == Kind::Warning && self.sent.get(&Kind::Critical).is_some_and(|v| v.0 == since) {
            return false;
        }
        self.sent
            .get(&kind)
            .is_none_or(|&(previous, at)| since > previous && now - at >= i64::from(silence))
    }
}

#[derive(Default, Serialize)]
#[serde(transparent)]
struct Lane(BTreeMap<String, Track>);

impl Lane {
    fn prepare<'a>(
        &mut self,
        previous: &Value,
        causes: &'a [Cause],
        now: i64,
        rules: &Alerts,
        available: bool,
        browser: bool,
    ) -> (Vec<&'a Cause>, Vec<ReservedMark>) {
        let mut pending = Vec::new();
        let mut first = now;
        // Une mesure normale entre deux épisodes, ou un coût révisé
        // à la baisse, n'annule pas la période de silence. Une ancienne
        // piste ne permet jamais à elle seule un nouvel envoi.
        let financial = [
            "budget-global",
            "budget-openai",
            "budget-openrouter",
            "budget-anthropic",
            "budget-deepseek",
            "budget-local",
            "quota-global",
            "balance-deepseek",
        ];
        let keys = facts::sources()
            .map(|(key, _, _)| key)
            .chain(financial.into_iter().filter(|_| !browser));
        for key in keys {
            // Les réservations en attente masquent temporairement les seuils
            // du jour ou du mois. Garder les marques, jamais les montants.
            let period = if !financial.contains(&key) {
                0
            } else if key.starts_with("budget-") {
                31 * 86400
            } else {
                86400
            };
            if let Ok(track) = Track::deserialize(&previous[key])
                && (1..=now).contains(&track.first)
                && track.sent.values().any(|&(since, at)| {
                    (1..=now).contains(&at)
                        && (0..=at).contains(&since)
                        && (now - at < i64::from(rules.silence_s) || now - since < period)
                })
            {
                self.0.insert(key.to_owned(), track);
            }
        }
        for cause in causes {
            let Some(mut track) = Track::resume(&previous[&cause.key], cause, now) else {
                continue;
            };
            // Le retour reste dans le rapport. La réactivation de l’option
            // ne doit pas remettre en file un avis délibérément annulé.
            if track.mark.kind == Kind::Recovery && !rules.avis_retablissement {
                track.cancelled = true;
            }
            if available
                && !track.cancelled
                && cause.current
                && (!browser || cause.mark.kind != Kind::Warning)
                && track.pending(now, rules.silence_s)
            {
                pending.push(cause);
                first = first.min(track.first);
            }
            self.0.insert(cause.key.clone(), track);
        }
        if pending.is_empty() || now - first < i64::from(rules.regroupement_s) {
            return (vec![], vec![]);
        }
        let mut marks = Vec::new();
        for cause in &pending {
            let mark = cause.mark;
            if let Some(track) = self.0.get_mut(&cause.key) {
                let replaced = track.sent.insert(mark.kind, (mark.since, now));
                if !browser {
                    marks.push(ReservedMark {
                        key: cause.key.clone(),
                        mark,
                        replaced,
                    });
                }
            }
        }
        (pending, marks)
    }

    fn signal(&self, causes: &[Cause], now: i64) -> Option<Value> {
        let (at, kind) = causes
            .iter()
            .filter(|c| c.current)
            .filter_map(|cause| {
                let Mark { kind, since } = cause.mark;
                let track = self.0.get(&cause.key).filter(|v| !v.cancelled)?;
                let &(start, at) = track.sent.get(&kind)?;
                (matches!(kind, Kind::Critical | Kind::Recovery) && since == start && now - at < 90)
                    .then_some((at, kind))
            })
            .max()?;
        Some(json!({"kind":kind,"at":at}))
    }
}

struct Permit {
    expires: Instant,
    window: Window,
    revoked: Arc<AtomicBool>,
}

impl Permit {
    fn active(&self) -> bool {
        self.window.current()
            && Instant::now() < self.expires
            && !self.revoked.load(Ordering::Acquire)
    }
}

struct ReservedMark {
    key: String,
    mark: Mark,
    replaced: Option<(i64, i64)>,
}

struct Reservation {
    at: i64,
    marks: Vec<ReservedMark>,
    revoked: Arc<AtomicBool>,
}

impl Reservation {
    // Réparer uniquement la marque que ce lot a réservée. Depuis cette
    // décision une autre cause peut être apparue, ou le retour a été annulé.
    fn release(&self, saved: &Value) -> Value {
        let mut next = saved.clone();
        for ReservedMark {
            key,
            mark,
            replaced,
        } in &self.marks
        {
            let Ok(mut track) = Track::deserialize(&saved[key]) else {
                continue;
            };
            if track.sent.get(&mark.kind) != Some(&(mark.since, self.at)) {
                continue;
            }
            if let Some(pair) = replaced {
                track.sent.insert(mark.kind, *pair);
            } else {
                track.sent.remove(&mark.kind);
            }
            // Un retour constaté pendant l’attente ne doit jamais partir
            // si son unique ouverture a finalement été omise.
            if track.mark.kind == Kind::Recovery
                && matches!(mark.kind, Kind::Warning | Kind::Critical)
                && !track.sent.iter().any(|(kind, &(since, _))| {
                    matches!(kind, Kind::Warning | Kind::Critical) && since == mark.since
                })
            {
                track.cancelled = true;
            }
            next[key] = json!(track);
        }
        next
    }

    fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }
}

struct Envelope {
    channel: Channel,
    destination: Destination,
    text: String,
    permit: Permit,
    reservation: Option<Reservation>,
}

pub struct Notifications {
    clock: Clock,
    read: fn(&str) -> Option<String>,
    zone: TimeZone,
    send: Arc<dyn Fn(Envelope) -> bool + Send + Sync>,
    queued: Vec<Envelope>,
    running: BTreeMap<Channel, JoinHandle<bool>>,
    reservations: BTreeMap<Channel, Reservation>,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            clock: crate::dispatch::system(),
            read: |key| std::env::var(key).ok(),
            zone: crate::config::timezone(),
            send: Arc::new(|job| job.destination.send(&job.text, &job.permit)),
            queued: Vec::new(),
            running: BTreeMap::new(),
            reservations: BTreeMap::new(),
        }
    }
}

impl Drop for Notifications {
    fn drop(&mut self) {
        self.revoke_all();
    }
}

// L’exécution ponctuelle ne dispose d’aucun canal. Elle peut toutefois
// constater une ouverture ou un retour. Ne garder que les bornes de ceux
// encore vérifiables, sans contenu, destination ni réservation d’envoi.
pub(crate) fn postpone(now: i64, result: &Value, settings: &Settings) -> Value {
    let mut pending = json!({});
    for cause in facts::public(now, result, settings) {
        let origin = match cause.origin {
            Origin::Opening(true) => cause.mark.since,
            Origin::Recovery(Some(origin)) if settings.alertes.avis_retablissement => origin,
            _ => continue,
        };
        pending[cause.key] = json!({"mark":cause.mark,"origin":origin});
    }
    pending
}

impl Notifications {
    fn revoke_all(&self) {
        for reserved in self.reservations.values() {
            reserved.revoke();
        }
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Appeler avant l’écriture SQLite. Le prochain passage annule un lot
    /// non validé, y compris en cas de retrait de l’autorisation.
    pub fn prepare(
        &mut self,
        now: i64,
        result: &Value,
        notices: &Value,
        previous: &Value,
        settings: &Settings,
        enabled: bool,
    ) -> Value {
        self.queued.clear();
        // Libérer la réservation seulement si le travailleur vivant
        // atteste que l'appel n'a pas démarré. Une erreur de transport, une
        // panique ou une reprise après arrêt laissent l'issue incertaine.
        let mut skipped = BTreeMap::new();
        for (channel, reserved) in std::mem::take(&mut self.reservations) {
            match self.running.remove(&channel) {
                Some(task) if !task.is_finished() => {
                    self.running.insert(channel, task);
                    self.reservations.insert(channel, reserved);
                }
                Some(task) => {
                    if matches!(task.join(), Ok(false)) {
                        skipped.insert(channel, reserved);
                    }
                }
                None => {
                    skipped.insert(channel, reserved);
                }
            }
        }
        if !enabled || now <= 0 || !settings.modules.iter().any(|m| m.id == "alerts") {
            self.revoke_all();
            return Value::Null;
        }
        let Ok(timestamp) = Timestamp::from_second(now) else {
            self.revoke_all();
            return Value::Null;
        };
        // Pendant un recul, garder les dates d'envoi et enregistrer les
        // nouveaux candidats. Leur état sera revérifié au rattrapage.
        let observed = previous["observedAt"].as_i64().unwrap_or(now).max(now);
        let rules = &settings.alertes;
        let local = timestamp.to_zoned_datetime(self.zone.clone());
        let time = format!("{:02}:{:02}", local.hour(), local.minute());
        let quiet = observed > now
            || rules.plages_silencieuses.iter().any(|h| {
                if h.debut < h.fin {
                    h.debut <= time && time < h.fin
                } else {
                    h.debut <= time || time < h.fin
                }
            });
        let mut causes = facts::public(now, result, settings);
        let mut browser = Lane::default();
        browser.prepare(&previous["browser"], &causes, observed, rules, !quiet, true);
        let mut state = json!({"browser":browser,"channels":{},"observedAt":observed});
        if !quiet && let Some(signal) = browser.signal(&causes, now) {
            state["notice"] = signal;
        }
        let mut lanes = BTreeMap::new();
        causes.extend(facts::private(timestamp, notices));
        // Révoquer les lots encore en attente si l'accord, les faits ou
        // les horaires ont changé depuis le dernier relevé.
        for (channel, reserved) in &self.reservations {
            if quiet
                || !rules.canaux.contains(channel)
                || reserved.marks.iter().any(|ReservedMark { key, mark, .. }| {
                    (mark.kind == Kind::Recovery && !rules.avis_retablissement)
                        || !causes
                            .iter()
                            .any(|c| c.current && c.key == *key && c.mark == *mark)
                })
            {
                reserved.revoke();
            }
        }
        for channel in rules.canaux.iter().copied().collect::<BTreeSet<_>>() {
            let Some(destination) = Destination::read(channel, self.read) else {
                if let Some(reserved) = self.reservations.get(&channel) {
                    reserved.revoke();
                }
                continue;
            };
            let key = json!(channel);
            let mut lane = Lane::default();
            let saved = &previous["channels"][key.as_str().unwrap_or_default()];
            let restored = skipped.get(&channel).map(|lot| lot.release(saved));
            let (lines, marks) = lane.prepare(
                restored.as_ref().unwrap_or(saved),
                &causes,
                observed,
                rules,
                !quiet && !self.running.contains_key(&channel),
                false,
            );
            lanes.insert(channel, lane);
            if !lines.is_empty() {
                // Ne pas commencer un lot si une transaction lente peut
                // avoir franchi la minute d’entrée dans une plage de silence.
                let lifetime = if rules.plages_silencieuses.is_empty() {
                    10
                } else {
                    (60 - local.second() as u64).min(10)
                };
                let until = result["report"]["validUntil"]
                    .as_i64()
                    .unwrap_or(now)
                    .min(now.saturating_add(lifetime as i64));
                let revoked = Arc::new(AtomicBool::new(false));
                let text = lines
                    .iter()
                    .map(|c| c.line.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.queued.push(Envelope {
                    channel,
                    destination,
                    text: format!("Next Portail\n{text}"),
                    permit: Permit {
                        expires: Instant::now() + Duration::from_secs(lifetime),
                        window: Window::new(now, until, &self.clock),
                        revoked: revoked.clone(),
                    },
                    reservation: Some(Reservation {
                        at: observed,
                        marks,
                        revoked,
                    }),
                });
            }
        }
        state["channels"] = json!(lanes);
        state
    }

    /// Uniquement après validation durable. Une seule tâche par destination,
    /// sans attente et sans file en arrière-plan.
    pub fn dispatch(&mut self) {
        for mut item in self.queued.drain(..) {
            let channel = item.channel;
            let Some(reserved) = item.reservation.take() else {
                continue;
            };
            self.reservations.insert(channel, reserved);
            let send = self.send.clone();
            if let Ok(task) =
                thread::Builder::new().spawn(move || item.permit.active() && send(item))
            {
                self.running.insert(channel, task);
            }
        }
    }
}
