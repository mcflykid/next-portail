//! Synthèse du dernier index public. Aucun message, titre ou libellé externe
//! n’entre dans les phrases. Seul le champ `report` du résultat est publiable.
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cmp::Reverse;
pub(crate) mod collection;
mod readings;
mod resources;
pub(crate) use resources::{tone, volume_title};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    #[default]
    Ok,
    Unknown,
    Warning,
    Critical,
}
use Level::{Critical, Unknown, Warning};

struct Reading {
    module: &'static str,
    code: &'static str,
    title: &'static str,
    level: Level,
    at: Option<i64>,
    since: Option<i64>,
    fact: String,
    detail: String,
    advice: Option<&'static str>,
    resource: bool,
    probe: bool,
}
impl Reading {
    fn lifetime(&self, settings: &Settings) -> i64 {
        match (self.code, self.probe) {
            ("temperature", true) => crate::smart_wire::HOST_AGE,
            ("temperature", false) => 181,
            ("smart", true) => crate::smart_wire::MAX_AGE,
            _ => readings::lifetime(settings, self.module),
        }
    }

    fn recovery(&self) -> String {
        match self.code {
            "airvpn" => "Le tunnel VPN est de nouveau actif.",
            "freebox-delta" => "La Freebox confirme le retour de la connexion Internet.",
            "smart" => "Les nouveaux tests SMART ne signalent plus d’erreur.",
            "raid" => "Le RAID est de nouveau fonctionnel.",
            "dockhand" => "Les conteneurs observés sont de nouveau en cours d’exécution, sans erreur signalée.",
            "c411" => "La Seedbox ne signale plus de transfert en attente de sources.",
            "cpu" => "La charge du processeur est repassée sous le seuil d’alerte.",
            "temperature" => "La température du processeur est repassée sous le seuil d’alerte.",
            "ram" => "L’utilisation de la mémoire est repassée sous le seuil d’alerte.",
            "dsm" => "La charge du NAS est revenue à la normale.",
            _ => {
                return format!(
                    "{} · L’occupation est repassée sous le seuil d’alerte.",
                    self.title
                );
            }
        }
        .to_owned()
    }

    fn new(
        module: &'static str,
        title: &'static str,
        at: Option<i64>,
        level: Level,
        text: impl Into<String>,
    ) -> Self {
        Self {
            module,
            code: module,
            title,
            at,
            level,
            fact: text.into(),
            detail: String::new(),
            since: None,
            advice: None,
            resource: false,
            probe: false,
        }
    }
    fn code(mut self, code: &'static str) -> Self {
        self.code = code;
        self
    }
    fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }
    fn advice(mut self, tip: &'static str) -> Self {
        self.advice = Some(tip);
        self
    }
    fn entry(&self) -> Value {
        let text = if self.detail.is_empty() {
            self.fact.clone()
        } else {
            format!("{} {}", self.fact, self.detail)
        };
        json!({"module":self.module,"title":self.title,"level":self.level,"text":text,"at":self.at,
            "since":self.since,"advice":self.advice})
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum RaidSignal {
    Offline,
    Degraded,
    Busy,
    Check,
    Recover,
    Repair,
    Resync,
    Reshape,
    Warning,
}

// Repères privés du seul épisode ouvert avant un recul d’horloge. Ils
// n’établissent ni le niveau ni la date d’un constat après le recul.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Continuity {
    origin: i64,
    through: i64,
    occurrence: i64,
    signal: Option<RaidSignal>,
}

// L'état mémorisé ne contient aucune phrase. Une ancienne formulation, même
// correcte au moment de sa production, ne constitue jamais une observation.
#[derive(Default, Serialize, Deserialize)]
struct Trace {
    policy: [u32; 4],
    last: i64,
    since: Option<i64>,
    active: Level,
    candidate: Level,
    started: Option<i64>,
    recovered: Option<i64>,
    #[serde(default)]
    coverage: u64,
    #[serde(default)]
    slots: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    docker_issues: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    docker_rise: Option<u64>,
    #[serde(default)]
    legacy_since: Option<i64>,
    #[serde(default)]
    interrupted: bool,
    #[serde(default)]
    raid_signal: Option<RaidSignal>,
    #[serde(default)]
    confirmed_raid: Option<RaidSignal>,
    // L’heure du symptôme affiché peut changer pendant un même épisode.
    // La déduplication et l’avis de retour restent liés à l’épisode initial.
    #[serde(default)]
    episode_since: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    continuity: Option<Continuity>,
}
impl Trace {
    fn rewind(mut self) -> Self {
        let continuity = self
            .continuity
            .map(|c| Continuity {
                through: c.through.max(self.last),
                ..c
            })
            .or_else(|| {
                Some(Continuity {
                    origin: self.episode_since.or(self.since)?,
                    through: self.last,
                    occurrence: self.since?,
                    signal: self.confirmed_raid,
                })
            });
        Self {
            policy: self.policy,
            interrupted: true,
            continuity,
            // Un inventaire diminué ne prouve toujours pas un retour sain.
            coverage: self.coverage,
            slots: std::mem::take(&mut self.slots),
            docker_issues: self.docker_issues,
            docker_rise: self.docker_rise,
            ..Self::default()
        }
    }

    fn restore(value: &Value, now: i64, code: &str, settings: &Settings) -> Self {
        // Reclasser une mesure n’est ni une guérison ni un incident sur les
        // autres cadrans. Conserver uniquement les règles de ce signal.
        let limits = match code {
            "cpu" => Some(crate::settings::Metric::Cpu),
            "ram" => Some(crate::settings::Metric::Ram),
            "local_free" | "portal_free" | "host_free" | "nas_free" => {
                Some(crate::settings::Metric::Stockage)
            }
            _ => None,
        }
        .map(|m| resources::limits(settings, m))
        .unwrap_or_default();
        let policy = [
            settings.alertes.confirmation_s,
            settings.alertes.retablissement_s,
            limits.0 as u32,
            limits.1 as u32,
        ];
        serde_json::from_value::<Self>(value.clone())
            .ok()
            .filter(|v| {
                v.policy == policy
                    && (v.last > 0
                        || (v.last == 0
                            && v.interrupted
                            && v.active == Level::Ok
                            && v.candidate == Level::Ok))
                    && [v.since, v.started, v.recovered, v.legacy_since]
                        .into_iter()
                        .flatten()
                        .all(|t| (1..=v.last).contains(&t))
                    && (v.active >= Warning) == v.since.is_some()
                    && v.episode_since
                        .is_none_or(|t| v.since.is_some_and(|s| (1..=s).contains(&t)))
                    && v.continuity.is_none_or(|c| {
                        c.origin > 0 && c.origin <= c.occurrence && c.occurrence <= c.through
                    })
            })
            .map(|v| if v.last > now { v.rewind() } else { v })
            .unwrap_or(Self {
                policy,
                ..Self::default()
            })
    }

    // Deux opérations différentes ne se confirment pas mutuellement,
    // même si elles ont le même niveau. Un retour sain, lui, doit encore
    // être confirmé en regard de l'incident ouvert.
    fn identify_raid(&mut self, public: &Value) {
        let current = match public["raid"].as_str() {
            Some("degraded") => RaidSignal::Degraded,
            Some("offline") => RaidSignal::Offline,
            Some("busy") => match public["operation"]["action"].as_str() {
                Some("check") => RaidSignal::Check,
                Some("recover") => RaidSignal::Recover,
                Some("repair") => RaidSignal::Repair,
                Some("resync") => RaidSignal::Resync,
                Some("reshape") => RaidSignal::Reshape,
                _ => RaidSignal::Busy,
            },
            Some("warning") => RaidSignal::Warning,
            _ => return,
        };
        if self.raid_signal != Some(current) {
            // Garder l’obligation de confirmer le retour d’un incident
            // ouvert jusqu’à la confirmation du nouveau symptôme.
            self.started = None;
            self.legacy_since = None;
            self.raid_signal = Some(current);
        }
    }

    // La disparition du disque ou du conteneur en erreur ne valide pas
    // son rétablissement. Ne conserver ni inventaire, ni identifiant privé.
    fn compare_coverage(&mut self, row: &mut Reading, public: &Value) {
        let count = match row.code {
            "dockhand" => public["maintenance"]["total"].as_u64().unwrap_or_default(),
            "smart" => public["disks"].as_array().map_or(0, |v| v.len() as u64),
            _ => return,
        };
        let disks = public["disks"].as_array().map_or(&[][..], Vec::as_slice);
        if row.level >= Warning {
            self.coverage = self.coverage.max(count);
            if row.code == "smart" {
                for slot in disks
                    .iter()
                    .filter(|d| d["ok"] == false)
                    .filter_map(|d| d["slot"].as_u64())
                {
                    if !self.slots.contains(&slot) && self.slots.len() < 256 {
                        self.slots.push(slot);
                    }
                }
            } else if row.at.is_some_and(|at| at > self.last) {
                let m = &public["maintenance"];
                let running = m["running"].as_u64();
                let errors = m["unhealthy"].as_u64().unwrap_or_default();
                // Un inventaire partiel donne un minimum, jamais la preuve
                // d'une baisse. Seule une hausse invalide l'acquittement.
                let known = match running {
                    Some(n) => count - n + errors,
                    None => public["_dockerProblems"]
                        .as_u64()
                        .filter(|n| *n < count)
                        .unwrap_or_default()
                        .max(errors),
                };
                if self.docker_issues.is_some_and(|prior| known > prior) {
                    self.docker_rise = Some(self.docker_rise.unwrap_or_default().saturating_add(1));
                }
                if running.is_some() || self.docker_issues.is_none_or(|prior| known > prior) {
                    self.docker_issues = Some(known);
                }
            }
        } else if row.level == Level::Ok
            && (self.active >= Warning || self.continuity.is_some())
            && (count < self.coverage
                || self
                    .slots
                    .iter()
                    .any(|slot| !disks.iter().any(|d| d["slot"] == *slot && d["ok"] == true)))
        {
            *row = Reading::new(row.module, row.title, row.at, Unknown,
                format!("{} · Le périmètre des vérifications a changé. Le rétablissement reste à confirmer.",row.title))
                .code(row.code);
        }
    }

    fn observe(
        &mut self,
        row: &mut Reading,
        s: &Settings,
        now: i64,
        events: &mut Vec<Value>,
    ) -> Option<Reading> {
        // Une lacune suspend le constat sans prouver un retour à la normale.
        if row.level == Unknown || row.at.is_none() {
            self.started = None;
            self.interrupted = true;
            return None;
        }
        let at = row.at?;
        if at < self.last {
            let signal = self.raid_signal;
            *self = std::mem::take(self).rewind();
            self.raid_signal = signal;
        }
        let fresh = at > self.last;
        let gap = at - self.last > row.lifetime(s);
        if self.candidate != row.level || gap || self.started.is_none() {
            // À la toute première mesure seule, la courbe peut fournir le
            // début. Ensuite une mesure normale ou une lacune observée prime
            // toujours sur le sous-échantillonnage du graphique.
            self.started = Some(if self.last == 0 && !self.interrupted {
                row.since.unwrap_or(at)
            } else {
                at
            });
        }
        self.interrupted = false;
        self.candidate = row.level;
        self.last = at;
        let start = self.started.unwrap_or(at);
        let active = self.active >= Warning || self.continuity.is_some();
        let origin = self.continuity.map(|c| c.origin);
        if row.level < Warning {
            self.legacy_since = None;
        }
        if row.level >= Warning {
            self.recovered = None;
            let same = self.confirmed_raid == self.raid_signal;
            let confirmed = (same && self.active == row.level)
                || (fresh && at - start >= i64::from(s.alertes.confirmation_s));
            if confirmed {
                let episode = self.episode_since.or(self.since);
                if !same {
                    self.since = None;
                    self.confirmed_raid = self.raid_signal;
                }
                let since = *self.since.get_or_insert(
                    self.legacy_since
                        .take()
                        .filter(|t| *t > 0 && *t <= start)
                        .unwrap_or(start),
                );
                self.episode_since = episode.or(Some(since));
                if self.active < row.level {
                    events.push(json!({"code":row.code,"kind":"open","level":row.level,
                        "at":at,"since":origin.or(self.episode_since),"text":row.fact}));
                }
                self.active = row.level;
                row.since = Some(since);
            } else {
                row.level = Warning;
                row.since = Some(start);
                row.advice = None;
                if row.code == "cpu" {
                    row.fact = "La charge du processeur est élevée.".to_owned();
                }
                row.fact
                    .push_str(" Un nouveau relevé doit confirmer la durée de cette situation.");
            }
        } else if active {
            if fresh
                && at - start >= i64::from(s.alertes.retablissement_s)
                && self
                    .continuity
                    .is_none_or(|c| at >= c.through && at > c.origin)
            {
                let text = row.recovery();
                events.push(json!({"code":row.code,"kind":"recovery","level":Level::Ok,
                    "at":at,"since":origin.or(self.episode_since).or(self.since),"text":text}));
                self.recovered = Some(at);
                self.coverage = 0;
                self.slots.clear();
                self.docker_issues = None;
                self.docker_rise = None;
                self.since = None;
                self.episode_since = None;
                self.continuity = None;
                self.active = Level::Ok;
                self.confirmed_raid = None;
                self.raid_signal = None;
            } else {
                row.level = Warning;
                row.fact.push_str(" Le rétablissement reste à confirmer.");
                row.since = self.since;
            }
        }
        self.recovered = self.recovered.filter(|t| now - *t < 86_400);
        let back = self.recovered?;
        Some(
            Reading::new(row.module, row.title, Some(back), Level::Ok, row.recovery())
                .code(row.code),
        )
    }
}

/// L'ancien format suit aussi la collecte technique. Seule la date de
/// l’épisode ouvert d’un symptôme comparable peut être réutilisée. Une
/// observation récente doit le confirmer de nouveau avant de le dater.
pub(crate) fn migrate(previous: &Value, now: i64) -> Value {
    let mut starts = json!({});
    for item in previous["incidents"]
        .as_array()
        .into_iter()
        .flatten()
        .take(100)
    {
        let code = match item["kind"].as_str() {
            Some("vpn") => "airvpn",
            Some("raid") => "raid",
            Some("smart") => "smart",
            Some("services") => "dockhand",
            _ => continue,
        };
        if !matches!(item.get("end"), Some(Value::Null)) {
            continue;
        }
        let Some(start) = item["start"].as_i64().filter(|s| *s > 0 && *s <= now) else {
            continue;
        };
        let Some(since) = item
            .get("since")
            .unwrap_or(&item["start"])
            .as_i64()
            .filter(|t| *t >= start && *t <= now)
        else {
            continue;
        };
        if starts[code].as_i64().is_none_or(|t| since > t) {
            starts[code] = json!(since);
        }
    }
    json!({"legacy":starts})
}

fn summarize(rows: &[Reading], recoveries: &[Reading]) -> String {
    let Some(first) = rows.first() else {
        return "Aucun relevé récent ne permet encore de vérifier les services.".to_owned();
    };
    let mut highlights: Vec<&Reading> = Vec::new();
    if first.level != Level::Ok {
        highlights.push(first);
        if let Some(second) = rows.get(1).filter(|r| r.level >= Warning) {
            highlights.push(second);
        }
    }
    if let Some(back) = recoveries.first()
        && !highlights.iter().any(|r| r.module == back.module)
    {
        highlights.push(back);
    }
    // Donner du contexte sur les usages encore vérifiables. Un courant
    // d’activité ou une session ouverte ne garantit pas la lecture à distance.
    let max = if first.level == Level::Ok { 3 } else { 2 };
    for module in [
        "plex",
        "seerr",
        "bookorbit",
        "freebox-delta",
        "weather",
        "raid",
        "cpu",
        "ram",
    ]
    .into_iter()
    .chain(rows.iter().map(|r| r.module))
    {
        if highlights.len() >= max {
            break;
        }
        if !highlights.iter().any(|r| r.module == module)
            && !rows
                .iter()
                .any(|r| r.module == module && r.level != Level::Ok)
            && let Some(ok) = rows
                .iter()
                .find(|r| r.module == module && r.level == Level::Ok)
        {
            highlights.push(ok);
        }
    }
    highlights
        .iter()
        .map(|r| r.fact.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cache en mémoire du texte commun. Ni une variation de mesure sans
/// changement de sens ni un accès HTTP ne renouvelle la synthèse.
#[derive(Default)]
pub(crate) struct Cache {
    revision: String,
    summary: String,
    updated: i64,
}

/// `previous` est le résultat privé du cycle précédent. Il peut être nul au
/// premier démarrage ou après la désactivation du rapport.
pub fn build(public: &Value, settings: &Settings, previous: &Value) -> Value {
    update(public, settings, previous, &mut Cache::default())
}

pub(crate) fn update(
    public: &Value,
    settings: &Settings,
    previous: &Value,
    cache: &mut Cache,
) -> Value {
    let now = public["timestamp"].as_i64().unwrap_or_default().max(0);
    let mut legacy = json!({});
    let mut rows = readings::collect(public, settings, now);
    let mut memory = json!({});
    let mut events = Vec::new();
    let mut recoveries = Vec::new();
    let mut until = now.saturating_add(180);
    for row in &mut rows {
        if row.level != Unknown
            && let Some(at) = row.at
        {
            let valid = readings::valid_for(settings, row.module, row.lifetime(settings));
            until = until.min(at.saturating_add(valid));
        }
        if public["status"][row.module]["state"] == "unconfigured" {
            continue;
        }
        let mut trace = Trace::restore(&previous["memory"][row.code], now, row.code, settings);
        if row.code == "raid" && row.level >= Warning {
            trace.identify_raid(public);
        }
        if let Some(t) = previous["legacy"][row.code]
            .as_i64()
            .filter(|t| *t > 0 && *t <= now)
        {
            if row.level == Unknown {
                legacy[row.code] = json!(t);
            } else if row.level >= Warning
                && row.at.is_some_and(|at| t <= at)
                && (row.code != "raid" || public["raid"] == "degraded")
            {
                trace.legacy_since = Some(t);
            }
        }
        trace.compare_coverage(row, public);
        if let Some(recovery) = trace.observe(row, settings, now, &mut events) {
            recoveries.push(recovery);
        }
        if trace.active >= Warning
            || trace.continuity.is_some()
            || trace.candidate >= Warning
            || trace.recovered.is_some()
            || ((trace.last > 0 || trace.interrupted) && matches!(row.code, "cpu" | "ram"))
        {
            memory[row.code] = json!(trace);
        }
    }
    // Au redémarrage, la première publication peut précéder les mesures
    // secondaires. Ne garder que leurs incidents ouverts, jamais leur texte.
    for (id, code) in [
        ("cpu", "temperature"),
        ("raid", "smart"),
        ("dsm", "nas_free"),
        ("storage", "host_free"),
        ("storage", "local_free"),
        ("storage", "portal_free"),
    ] {
        if !readings::enabled(public, settings, id)
            || rows.iter().any(|r| r.code == code)
            || public["status"][id]["state"] == "unconfigured"
            || (code == "portal_free" && public["storage"]["shared"] == true)
        {
            continue;
        }
        if let Some(t) = previous["legacy"][code]
            .as_i64()
            .filter(|t| *t > 0 && *t <= now)
        {
            legacy[code] = json!(t);
        }
        let mut held = Trace::restore(&previous["memory"][code], now, code, settings);
        if held.active >= Warning || held.continuity.is_some() {
            held.started = None;
            memory[code] = json!(held);
            // Si la source principale attend encore sa première réponse,
            // elle indique déjà le manque. Ne pas répéter l'ancien détail.
            if !rows.iter().any(|r| r.module == id && r.level == Unknown) {
                let title = match code {
                    "temperature" => "Température",
                    "smart" => "Santé des disques",
                    "nas_free" => "Volume du NAS",
                    "host_free" => "Volume de l’hôte",
                    "local_free" => "Volume du conteneur",
                    _ => "Volume du portail",
                };
                let title = volume_title(settings, code, title);
                rows.push(
                    Reading::new(
                        id,
                        title,
                        None,
                        Unknown,
                        format!("{title} · Le dernier incident n’a pas pu être revérifié."),
                    )
                    .code(code),
                );
            }
        }
    }
    until = until.min(collection::update(
        public,
        settings,
        previous,
        &mut memory,
        &mut rows,
        &mut recoveries,
        &mut events,
    ));
    rows.sort_by_key(|r| Reverse(r.level));
    recoveries.sort_by_key(|r| Reverse(r.at));
    let level = rows.first().map_or(Unknown, |r| r.level);
    let title = match level {
        Critical => "Incident critique confirmé",
        Warning => "Un point demande votre attention",
        Unknown => "Bilan incomplet",
        Level::Ok => "Aucune anomalie détectée",
    };
    let mut report = json!({"level":level,"title":title,"updatedAt":now,
        "validUntil":until,"incidents":[],"resources":[],"verified":[],"recoveries":[]});
    let mut facts = Vec::new();
    let mut significant = Vec::new();
    let mut occurrences = json!({});
    let (problems, normal) = rows.split_at(rows.partition_point(|r| r.level != Level::Ok));
    let has_event = level >= Warning || !recoveries.is_empty();
    for (row, section) in problems
        .iter()
        .map(|r| (r, "incidents"))
        .chain(recoveries.iter().map(|r| (r, "recoveries")))
        .chain(
            normal
                .iter()
                .map(|r| (r, if r.resource { "resources" } else { "verified" })),
        )
    {
        report[section]
            .as_array_mut()
            .expect("section")
            .push(row.entry());
        significant.push(json!([
            section,
            row.module,
            row.code,
            row.level,
            row.fact,
            row.since,
            (section == "recoveries").then_some(row.at)
        ]));
        // Lors d'un événement, les autres usages, attentes et situations
        // provisoires ne quittent pas la synthèse locale. Un relevé sans
        // événement est de toute façon refusé par le préparateur IA.
        let trace = &memory[row.code];
        let confirmed = row.level >= Warning
            && trace["active"] == json!(row.level)
            && trace["candidate"] == trace["active"]
            && trace["started"].is_i64()
            && trace["raid_signal"] == trace["confirmed_raid"];
        if facts.len() < 12 && (!has_event || section == "recoveries" || confirmed) {
            // Une perte de mesure n'est pas un nouvel événement pour les
            // autres sources. Ces repères restent côté serveur, séparés du
            // texte admissible pour le classement facultatif.
            if has_event {
                let kind = match row.level {
                    Level::Ok => "back",
                    Critical => "critical",
                    Warning => "warning",
                    Unknown => continue,
                };
                let stamp = if confirmed {
                    trace["continuity"]["occurrence"]
                        .as_i64()
                        .filter(|_| trace["continuity"]["signal"] == trace["confirmed_raid"])
                        .or(row.since)
                } else {
                    row.at
                };
                occurrences[format!("{}.{kind}", row.code)] = json!(stamp);
            }
            facts.push(
                json!({"index":facts.len(),"section":section,"level":row.level,"text":row.fact}),
            );
        }
    }
    let revision = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&significant).expect("faits"))
    );
    if cache.revision != revision || cache.updated > now {
        cache.revision = revision.clone();
        cache.updated = now;
        cache.summary = summarize(&rows, &recoveries);
    }
    // La fraîcheur date la dernière vérification des faits et des détails,
    // indépendamment de la dernière reformulation de la synthèse.
    report["summary"] = json!(cache.summary);
    // Seuls les incidents suivis peuvent être acquittés. Conserver un emplacement
    // nul pour les autres lignes afin de ne pas décaler les décisions du propriétaire.
    let codes: Vec<_> = problems
        .iter()
        .map(|r| memory.get(r.code).map(|_| r.code))
        .collect();
    json!({"report":report,"memory":memory,"revision":revision,"facts":facts,"events":events,
        "occurrences":occurrences,"legacy":legacy,"_incidentCodes":codes})
}
