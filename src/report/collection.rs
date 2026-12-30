//! Un échec de collecte ne permet pas de conclure à une panne du service.
//! La mémoire et les avis ont donc leurs propres codes, le bilan reste gris.
use super::{Level, Reading, Settings, Unknown, Value, Warning, json, readings};
use serde::{Deserialize, Serialize};

type Source = (&'static str, &'static str, &'static str);

pub(crate) fn sources() -> impl Iterator<Item = Source> {
    [
        (
            "collect_galleries",
            "galleries",
            "Collecte des nouveautés Plex",
        ),
        ("collect_plex", "plex", "Collecte des lectures Plex"),
        (
            "collect_bookorbit",
            "bookorbit",
            "Collecte des nouveautés de la bibliothèque",
        ),
        (
            "collect_airvpn",
            "airvpn",
            "Collecte des données du tunnel VPN",
        ),
        (
            "collect_freebox-delta",
            "freebox-delta",
            "Collecte des données de la Freebox",
        ),
        ("collect_c411", "c411", "Collecte des transferts"),
        ("collect_seerr", "seerr", "Collecte des demandes"),
        (
            "collect_releases",
            "releases",
            "Collecte du calendrier des sorties",
        ),
        (
            "collect_tautulli",
            "tautulli",
            "Collecte de l’historique des lectures",
        ),
        (
            "collect_dockhand",
            "dockhand",
            "Collecte de l’état des conteneurs",
        ),
        ("collect_raid", "raid", "Collecte de l’état du RAID"),
        (
            "collect_storage",
            "storage",
            "Collecte des données de stockage",
        ),
        ("collect_cpu", "cpu", "Collecte des données du processeur"),
        ("collect_ram", "ram", "Collecte des données de mémoire"),
        ("collect_dsm", "dsm", "Collecte des données du NAS"),
        (
            "collect_myelectricaldata",
            "myelectricaldata",
            "Collecte des relevés électriques",
        ),
        ("collect_weather", "weather", "Collecte de la météo"),
    ]
    .into_iter()
}

const GALLERIES: [(&str, &str); 3] = [
    ("radarr", "Films"),
    ("sonarr", "Séries"),
    ("deemix", "Albums"),
];
const BOOKS: [(&str, &str); 4] = [
    ("bookorbit", "BD"),
    ("bookorbit", "Comics"),
    ("bookorbit", "Livres"),
    ("bookorbit", "Manga"),
];

#[derive(Default, Deserialize, Serialize)]
struct Episode {
    policy: [u32; 2],
    members: u8,
    last: i64,
    attempt: i64,
    active: Level,
    candidate: Level,
    started: Option<i64>,
    since: Option<i64>,
    recovered: Option<i64>,
    continuous: bool,
    reduced: bool,
    elapsed: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sample {
    level: Level,
    attempt: i64,
    at: i64,
}

// Pour une galerie, le relevé agrégé « additions » peut être périmé à
// cause de BookOrbit. Vérifier la rubrique précise, jamais ce total.
fn sample(
    p: &Value,
    id: &str,
    name: &str,
    rows: &[Reading],
    now: i64,
    lifetime: i64,
) -> Option<Sample> {
    let status = &p["status"][id];
    let recent = |t: &i64| (1..=now).contains(t) && now - *t < lifetime;
    let attempt = status["attempt"].as_i64().filter(recent)?;
    let success = status["lastSuccess"].as_i64();
    let state = status["state"].as_str()?;
    match state {
        "unavailable" | "stale" => {
            if !((state == "unavailable" && status["lastSuccess"].is_null())
                || success.is_some_and(|t| (1..attempt).contains(&t)))
            {
                return None;
            }
            Some(Sample {
                level: Warning,
                attempt,
                at: attempt,
            })
        }
        "fresh" | "partial" if matches!(id, "airvpn" | "dockhand") => {
            if !p["_coverageProof"][id]
                .as_i64()
                .map_or(state == "fresh", |until| until > now)
            {
                return None;
            }
            // Une localisation ou une mise à jour plus récente fait avancer
            // les deux maxima publics sans nouvelle mesure du cadran. Seule
            // cette dernière distingue deux observations de reprise.
            let at = rows
                .iter()
                .find(|r| r.code == id && r.level != Unknown)?
                .at
                .filter(recent)?;
            if !(at..=attempt).contains(&success.filter(recent)?) {
                return None;
            }
            Some(Sample {
                level: Level::Ok,
                attempt: at,
                at,
            })
        }
        "fresh" => {
            let at = success.filter(recent)?;
            if at > attempt
                || !rows
                    .iter()
                    .any(|r| r.module == id && r.at == Some(at) && r.level != Unknown)
            {
                return None;
            }
            if !name.is_empty() {
                let group = &p["galleryStatus"][name];
                if at != attempt
                    || ((id == "bookorbit" || p["galleryStatus"].is_object())
                        && (group["at"] != at
                            || group["expired"] == true
                            || group["stale"] == true))
                    || p["additions"]["limitedGroups"]
                        .as_array()
                        .is_some_and(|v| v.iter().any(|g| g == name))
                {
                    return None;
                }
            }
            Some(Sample {
                level: Level::Ok,
                attempt,
                at,
            })
        }
        _ => None,
    }
}

impl Episode {
    fn restore(previous: &Value, policy: [u32; 2], enabled: u8, now: i64) -> Self {
        serde_json::from_value::<Self>(previous.clone())
            .ok()
            .filter(|v| {
                v.policy == policy
                    && v.members != 0
                    && (v.members & !enabled == 0
                        || (v.active == Warning && v.members & enabled != 0))
                    && v.attempt > 0
                    && (v.attempt <= now || v.active == Warning)
                    && (1..=v.attempt).contains(&v.last)
                    && [v.started, v.since, v.recovered]
                        .into_iter()
                        .flatten()
                        .all(|t| (1..=v.last).contains(&t))
                    && (v.active == Warning) == v.since.is_some()
                    && matches!(v.active, Level::Ok | Warning)
                    && (v.candidate == Unknown) == v.started.is_none()
                    && v.since.is_none_or(|t| {
                        v.last - t >= i64::from(policy[0])
                            && (!v.continuous || v.candidate != Warning || v.started == Some(t))
                    })
                    && v.recovered.is_none_or(|t| {
                        v.active == Level::Ok
                            && v.candidate == Level::Ok
                            && v.started
                                .is_some_and(|start| t - start >= i64::from(policy[1]))
                    })
                    && v.elapsed.is_none_or(|d| {
                        v.recovered.is_some()
                            && d >= i64::from(policy[0])
                            && v.started.is_some_and(|start| d < start)
                    })
            })
            .map(|mut v| {
                if v.members & !enabled != 0 {
                    // L’épisode reste le même pour les rubriques toujours
                    // visibles. Le retour du groupe initial est invérifiable.
                    v.members &= enabled;
                    v.reduced = true;
                    v.interrupt();
                }
                v
            })
            .unwrap_or(Self {
                policy,
                ..Self::default()
            })
    }

    fn interrupt(&mut self) {
        self.started = None;
        self.candidate = Unknown;
        self.continuous = false;
        self.recovered = None;
        self.elapsed = None;
    }

    // Seules des tentatives distinctes peuvent franchir un délai. Un cycle
    // sans donnée conserve l’épisode ouvert mais interrompt les deux délais.
    fn observe(&mut self, probe: Option<Sample>, lifetime: i64) -> Option<(&'static str, i64)> {
        let Some(Sample { level, at, attempt }) = probe else {
            self.interrupt();
            return None;
        };
        if attempt == self.attempt && at == self.last && self.candidate == level {
            return None;
        }
        if attempt <= self.attempt || at <= self.last {
            self.interrupt();
            return None;
        }
        if at - self.last >= lifetime {
            self.interrupt();
        }
        if self.candidate != level || self.started.is_none() {
            if level == Warning {
                self.interrupt();
                self.continuous = self.since.is_none();
            }
            self.started = Some(at);
        }
        self.candidate = level;
        self.attempt = attempt;
        self.last = at;
        let start = self.started?;
        let delay = if level == Warning {
            self.policy[0]
        } else {
            self.policy[1]
        };
        if self.active == level || at - start < i64::from(delay) {
            return None;
        }
        self.active = level;
        if level == Warning {
            self.since = Some(start);
            Some(("open", start))
        } else {
            let since = self.since.take()?;
            if self.reduced {
                return None;
            }
            self.recovered = Some(at);
            self.elapsed = self.continuous.then_some(start - since);
            Some(("recovery", since))
        }
    }
}

fn describe(source: Source, members: u8) -> (&'static str, String, String) {
    let (_, id, label) = source;
    if id != "galleries" {
        return (
            id,
            format!(
                "{label} · Plusieurs tentatives ont échoué. Les données actuelles restent à vérifier."
            ),
            format!(
                "La collecte {} a repris.",
                label.strip_prefix("Collecte ").unwrap_or(label)
            ),
        );
    }
    let names = match members {
        1 => "Films",
        2 => "Séries",
        4 => "Albums",
        3 => "Films et Séries",
        5 => "Films et Albums",
        6 => "Séries et Albums",
        _ => "Films, Séries et Albums",
    };
    let module = GALLERIES[members.trailing_zeros() as usize].0;
    let common = if members.count_ones() > 1 {
        "commune "
    } else {
        ""
    };
    (
        module,
        format!(
            "{names} · La collecte {common}des nouveautés Plex a échoué à plusieurs reprises. Les ajouts récents restent à vérifier."
        ),
        format!("La collecte des nouveautés Plex a repris pour {names}."),
    )
}

// Les galeries partagent une tentative mais conservent chacune leur
// dernier succès. Les bits suivent l'ordre de GALLERIES ou de BOOKS.
struct Observations {
    enabled: u8,
    failed: u8,
    unresolved: u8,
    samples: [Option<Sample>; 4],
    success: i64,
}

impl Observations {
    fn read(
        public: &Value,
        settings: &Settings,
        rows: &[Reading],
        members: &[(&str, &str)],
        now: i64,
        lifetime: i64,
    ) -> Self {
        let mut enabled = 0;
        let mut failed = 0;
        let mut unresolved = 0;
        let mut samples = [None; 4];
        let mut success = 0;
        for (i, &(module, name)) in members.iter().enumerate() {
            if !readings::enabled(public, settings, module) {
                continue;
            }
            // Le masque mémorise uniquement la position des rubriques
            // autorisées. Aucun identifiant de bibliothèque ne le compose.
            if module == "bookorbit"
                && !settings
                    .bookorbit
                    .as_ref()
                    .is_some_and(|books| books.groups().any(|(group, _)| group == name))
            {
                continue;
            }
            let status = &public["status"][module];
            if status["state"] != "fresh" {
                unresolved |= 1 << i;
            }
            if status["state"] == "unconfigured" {
                continue;
            }
            enabled |= 1 << i;
            samples[i] = sample(public, module, name, rows, now, lifetime);
            if samples[i].is_some_and(|s| s.level == Warning) {
                failed |= 1 << i;
                success = success.max(status["lastSuccess"].as_i64().unwrap_or_default());
            }
        }
        Self {
            enabled,
            failed,
            unresolved,
            samples,
            success,
        }
    }

    fn observe(&self, id: &str, state: &mut Episode, lifetime: i64) -> Option<(&'static str, i64)> {
        let Self {
            failed,
            samples,
            success,
            ..
        } = *self;
        if failed != 0 {
            if state.active == Warning && failed & !state.members != 0 {
                state.interrupt();
                state.members |= failed;
            } else if state.active != Warning && state.members != failed {
                state.interrupt();
                state.members = failed;
            }
            if success > state.last {
                state.interrupt();
            }
        }
        // La mesure des lectures précède parfois l’enrichissement des
        // illustrations. Son heure de fin n’est pas un échec au redémarrage.
        if id == "plex" && samples[0].is_some_and(|s| s.level == Level::Ok && s.at < s.attempt) {
            state.members = 1;
        }
        if state.members == 0 {
            return None;
        }
        // Les dates et le résultat doivent coïncider pour toutes les
        // rubriques touchées, même si plusieurs sont de nouveau à jour.
        let mut relevant = samples
            .iter()
            .enumerate()
            .filter(|(i, _)| state.members & (1 << i) != 0)
            .map(|(_, sample)| *sample);
        let probe = relevant
            .next()
            .flatten()
            .filter(|p| relevant.all(|v| v == Some(*p)));
        state.observe(probe, lifetime)
    }
}

pub(super) fn update(
    public: &Value,
    settings: &Settings,
    previous: &Value,
    memory: &mut Value,
    rows: &mut Vec<Reading>,
    recoveries: &mut Vec<Reading>,
    events: &mut Vec<Value>,
) -> i64 {
    let now = public["timestamp"].as_i64().unwrap_or_default().max(0);
    let mut until = now.saturating_add(180);
    let policy = [
        settings.alertes.confirmation_s,
        settings.alertes.retablissement_s,
    ];
    for source @ (key, id, label) in sources() {
        if public["_coverageProof"][id] == false {
            continue;
        }
        let single = [(id, "")];
        let members: &[_] = match id {
            "galleries" => &GALLERIES,
            "bookorbit" => &BOOKS,
            _ => &single,
        };
        let lifetime = readings::lifetime(settings, members[0].0);
        let observed = Observations::read(public, settings, rows, members, now, lifetime);
        if observed.enabled == 0 {
            continue;
        }
        let mut state = Episode::restore(&previous["memory"][key], policy, observed.enabled, now);
        // Après la perte avérée d’un complément, un ancien cadran remis
        // en présence de ce complément ne constitue pas un nouveau relevé.
        if state.active == Warning
            && let Some(at) = public["_coverageGap"][id]
                .as_i64()
                .filter(|t| (1..=now).contains(t))
        {
            state.attempt = state.attempt.max(at);
        }
        let transition = if state.attempt > now {
            // Conserver seulement la dette de vérification. Ni le retour
            // ni le périmètre d’un échec ne peuvent précéder sa tentative.
            state.interrupt();
            None
        } else {
            observed.observe(id, &mut state, lifetime)
        };
        if state.active != Warning
            && state.candidate != Warning
            && !state.recovered.is_some_and(|at| now - at < 86_400)
        {
            // Garder brièvement la borne de la dernière tentative pour
            // refuser sa réutilisation après une lacune.
            if state.last > 0
                && now - state.attempt < lifetime
                && (state.candidate == Unknown || state.attempt > state.last)
            {
                memory[key] = json!(state);
            }
            continue;
        }
        let (module, loss, back) = describe(source, state.members);
        if let Some((kind, since)) = transition {
            let text = if kind == "open" { &loss } else { &back };
            events.push(json!({"code":key,"kind":kind,"level":state.active,
                "at":state.last,"since":since,"text":text}));
        }
        if let Some(at) = state.recovered {
            until = until.min(at.saturating_add(86_400));
            if let Some(expiry) = public["_coverageProof"][id].as_i64().filter(|v| *v > now) {
                until = until.min(expiry);
            }
            let mut row = Reading::new(module, label, Some(at), Level::Ok, back).code(key);
            if let Some(d) = state.elapsed {
                let elapsed = if d % 60 == 0 {
                    format!("{} min", d / 60)
                } else {
                    format!("{d} s")
                };
                row.detail = format!(
                    "Le premier relevé réussi est arrivé {elapsed} après le premier échec."
                );
            }
            recoveries.push(row);
        } else if state.active == Warning {
            if matches!(id, "galleries" | "bookorbit") {
                // Ne pas déclarer à jour une rubrique contredite par son
                // propre état, même si les autres galeries restent visibles.
                rows.retain(|row| {
                    !members.iter().enumerate().any(|(i, &(mid, _))| {
                        row.module == mid
                            && row.level == Level::Ok
                            && state.members & (1 << i) != 0
                            && observed.samples[i].is_none()
                    })
                });
            }
            let missing = rows
                .iter_mut()
                .find(|row| (row.code == id || row.module == id) && row.level == Unknown);
            if state.candidate == Warning
                && observed.unresolved == state.members
                && state
                    .started
                    .is_some_and(|start| state.last - start >= i64::from(policy[0]))
            {
                until = until.min(state.last.saturating_add(lifetime));
                if let Some(row) = missing {
                    *row = Reading::new(module, label, Some(state.last), Unknown, loss).code(key);
                    if state.continuous {
                        row.since = state.since;
                    }
                }
            } else if missing.is_none() {
                let at = (state.candidate == Level::Ok).then_some(state.last);
                rows.push(
                    Reading::new(
                        module,
                        label,
                        at,
                        Unknown,
                        format!("{label} · La reprise reste à confirmer."),
                    )
                    .code(key),
                );
            }
        }
        memory[key] = json!(state);
    }
    until
}

#[cfg(test)]
mod tests {
    use super::super::build;
    use crate::settings::{Module, Settings};
    use serde_json::{Value, json};

    const DIALS: [&str; 3] = ["radarr", "sonarr", "deemix"];

    fn config(ids: &[&str]) -> Settings {
        let mut s = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        s.modules = ids
            .iter()
            .copied()
            .chain(["alerts"])
            .map(Module::new)
            .collect();
        s.alertes.confirmation_s = 60;
        s.alertes.retablissement_s = 60;
        s
    }

    fn gallery(t: i64, states: [&str; 3]) -> Value {
        let mut frame = json!({"timestamp":t,"status":{"plex":{"state":"fresh","attempt":t,"lastSuccess":t}},"observed":{"plex":t},"plex":[{"title":"PRIVATE"}]});
        for (id, state) in DIALS.into_iter().zip(states) {
            let last = match state {
                "fresh" | "partial" => Some(t),
                "stale" => Some(800),
                _ => None,
            };
            frame["status"][id] = json!({"state":state,"attempt":t,"lastSuccess":last,
                "reason":"PRIVATE","title":"PRIVATE"});
        }
        frame
    }

    fn interrupted(s: &Settings) -> Value {
        let mut result = Value::Null;
        for t in [1000, 1060] {
            result = build(&gallery(t, ["unavailable"; 3]), s, &result);
        }
        result
    }

    #[test]
    fn one_confirmed_collection_loss_then_one_dated_recovery_survive_a_restart() {
        let s = config(&["radarr", "sonarr", "deemix", "plex"]);
        let lost = |t| gallery(t, ["unavailable"; 3]);
        let first = build(&lost(1000), &s, &Value::Null);
        assert!(first["events"].as_array().unwrap().is_empty());
        assert_eq!(first["report"]["level"], "unknown");
        assert_eq!(first["report"]["incidents"][0]["since"], Value::Null);
        let mut copy = lost(1000);
        copy["timestamp"] = json!(1060);
        let repeated = build(&copy, &s, &first);
        assert_eq!(repeated["events"], json!([]));
        let confirmed = build(&lost(1060), &s, &repeated);
        assert_eq!(confirmed["events"].as_array().unwrap().len(), 1);
        let incident = &confirmed["report"]["incidents"][0];
        assert_eq!(
            confirmed["report"]["incidents"].as_array().unwrap().len(),
            1
        );
        assert_eq!(confirmed["report"]["level"], "unknown");
        assert_eq!(incident["at"], 1060);
        assert_eq!(incident["since"], 1000);
        assert!(
            incident["text"]
                .as_str()
                .unwrap()
                .contains("Films, Séries et Albums")
        );
        assert!(incident["text"].as_str().unwrap().contains("Plex"));
        assert_eq!(confirmed["report"]["verified"][0]["module"], "plex");
        assert_eq!(confirmed["events"][0]["code"], "collect_galleries");
        assert_eq!(confirmed["events"][0]["kind"], "open");
        assert_eq!(confirmed["events"][0]["since"], 1000);
        assert_eq!(confirmed["events"][0]["level"], "warning");
        assert!(!confirmed.to_string().contains("PRIVATE"));
        let mut restart: Value = serde_json::from_str(&confirmed.to_string()).unwrap();
        restart["memory"]["collect_galleries"]["text"] = json!("PRIVATE");
        let again = build(&lost(1070), &s, &restart);
        assert_eq!(again["events"], json!([]));
        assert_eq!(again["report"]["incidents"][0]["since"], 1000);
        let good = |t| gallery(t, ["fresh"; 3]);
        let wait = build(&good(1120), &s, &again);
        assert_eq!(wait["events"], json!([]));
        assert_eq!(wait["report"]["level"], "unknown");
        let mut duplicate = good(1120);
        duplicate["timestamp"] = json!(1180);
        let wait = build(&duplicate, &s, &wait);
        assert_eq!(wait["events"], json!([]));
        let restored = build(&good(1180), &s, &wait);
        assert_eq!(restored["events"].as_array().unwrap().len(), 1);
        assert_eq!(restored["events"][0]["kind"], "recovery");
        assert_eq!(restored["events"][0]["since"], 1000);
        assert_eq!(restored["report"]["level"], "ok");
        let returns = &restored["report"]["recoveries"];
        assert_eq!(returns.as_array().unwrap().len(), 1);
        assert_eq!(returns[0]["at"], 1180);
        let text = returns[0]["text"].as_str().unwrap();
        assert!(
            text.contains("Films, Séries et Albums") && text.contains("2 min"),
            "{text}"
        );
        assert!(!restored.to_string().contains("PRIVATE"));
        let after = build(&good(1200), &s, &restored);
        assert_eq!(after["events"], json!([]));
        assert_eq!(after["report"]["recoveries"], *returns);
    }

    #[test]
    fn no_recovery_when_part_of_the_affected_scope_is_missing_or_incomplete() {
        let s = config(&DIALS);
        let confirmed = interrupted(&s);
        for pending in ["partial", "waiting", "unavailable", "stale"] {
            let mut r = confirmed.clone();
            for at in [1120, 1180] {
                r = build(&gallery(at, ["fresh", pending, "fresh"]), &s, &r);
                assert_eq!(r["events"], json!([]), "{pending}");
                assert_eq!(r["report"]["level"], "unknown");
                assert_eq!(r["report"]["recoveries"], json!([]));
                assert_eq!(r["report"]["incidents"].as_array().unwrap().len(), 1);
            }
            let first = build(&gallery(1240, ["fresh"; 3]), &s, &r);
            assert_eq!(first["events"], json!([]));
            let complete = build(&gallery(1300, ["fresh"; 3]), &s, &first);
            assert_eq!(complete["events"][0]["kind"], "recovery", "{pending}");
            assert!(
                !complete["report"]["recoveries"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(" min")
            );
        }
        for which in ["disabled", "lost", "unconfigured"] {
            let mut r = confirmed.clone();
            let narrowed = if which == "disabled" {
                config(&["radarr", "sonarr"])
            } else {
                s.clone()
            };
            for at in [1120, 1180, 1240] {
                let mut p = gallery(at, ["fresh"; 3]);
                match which {
                    "lost" => {
                        p["status"].as_object_mut().unwrap().remove("deemix");
                    }
                    "unconfigured" => p["status"]["deemix"]["state"] = json!("unconfigured"),
                    _ => {}
                }
                r = build(&p, &narrowed, &r);
                assert_eq!(r["events"], json!([]));
                assert_eq!(r["report"]["recoveries"], json!([]));
                if which != "unconfigured" {
                    assert!(!r["report"].to_string().contains("Albums"));
                }
            }
        }
    }

    #[test]
    fn only_a_common_attempt_and_a_stable_subset_can_confirm_the_gallery_failure() {
        let s = config(&DIALS);
        let first = build(
            &gallery(1000, ["unavailable", "fresh", "fresh"]),
            &s,
            &Value::Null,
        );
        let subset = |t| gallery(t, ["fresh", "unavailable", "unavailable"]);
        let change = build(&subset(1060), &s, &first);
        assert_eq!(change["events"], json!([]));
        let confirmed = build(&subset(1120), &s, &change);
        assert_eq!(confirmed["events"][0]["since"], 1060);
        let text = confirmed["report"]["incidents"][0]["text"]
            .as_str()
            .unwrap();
        assert!(text.contains("Séries et Albums") && !text.contains("Films"));
        assert_eq!(confirmed["report"]["verified"][0]["module"], "radarr");
        let mut r = Value::Null;
        for t in [1000, 1060, 1120] {
            let mut p = subset(t);
            p["status"]["sonarr"]["attempt"] = json!(t - 4);
            r = build(&p, &s, &r);
            assert_eq!(r["events"], json!([]));
        }
    }

    #[test]
    fn an_old_date_or_a_partial_result_is_never_an_attempt() {
        let s = config(&DIALS);
        for state in ["waiting", "unconfigured", "partial", "stale", "unavailable"] {
            let mut r = Value::Null;
            for t in [1000, 1060, 1120] {
                let mut p = gallery(t, [state; 3]);
                for id in DIALS {
                    if state == "unavailable" {
                        p["status"][id]["attempt"] = json!(1000);
                    }
                    if state == "stale" {
                        p["status"][id]["attempt"] = json!(800);
                    }
                }
                r = build(&p, &s, &r);
                assert_eq!(r["events"], json!([]), "{state}");
                assert_eq!(r["report"]["incidents"][0]["since"], Value::Null);
            }
        }
        let mut r = Value::Null;
        for t in [1000, 1060] {
            r = build(&gallery(t, ["stale"; 3]), &s, &r);
        }
        assert_eq!(r["events"][0]["since"], 1000);
        assert_eq!(r["report"]["incidents"][0]["at"], 1060);
        assert_eq!(r["report"]["level"], "unknown");
    }

    #[test]
    fn interrupted_candidates_and_inconsistent_clocks_do_not_prove_a_return() {
        let s = config(&DIALS);
        let active = interrupted(&s);
        for reason in ["stale", "future", "older", "replay", "missing", "partial"] {
            let mut r = build(&gallery(1120, ["fresh"; 3]), &s, &active);
            let mut p = gallery(1180, ["fresh"; 3]);
            let status = &mut p["status"]["sonarr"];
            match reason {
                "future" => status["attempt"] = json!(1190),
                "older" => status["lastSuccess"] = json!(800),
                "replay" => status["lastSuccess"] = json!(1120),
                "missing" => status["attempt"] = Value::Null,
                "partial" => status["state"] = json!("partial"),
                _ => p["galleryStatus"]["Séries"] = json!({"at":1180,"stale":true}),
            }
            r = build(&p, &s, &r);
            assert_eq!(r["events"], json!([]), "{reason}");
            assert_eq!(r["report"]["level"], "unknown");
            let first = build(&gallery(1240, ["fresh"; 3]), &s, &r);
            assert_eq!(first["events"], json!([]), "{reason}");
            let back = build(&gallery(1300, ["fresh"; 3]), &s, &first);
            assert_eq!(back["events"][0]["kind"], "recovery");
        }
    }

    #[test]
    fn collection_and_service_are_different_even_when_the_service_is_down() {
        let s = config(&["freebox-delta"]);
        let mut r = Value::Null;
        for t in [1000, 1060] {
            let p = json!({"timestamp":t,"status":{"freebox-delta":{"state":"unavailable","attempt":t,"lastSuccess":800}}});
            r = build(&p, &s, &r);
        }
        assert_eq!(r["events"][0]["code"], "collect_freebox-delta");
        assert_eq!(r["report"]["level"], "unknown");
        assert!(!r["report"].to_string().contains("coupure"));
        for t in [1120, 1180] {
            let p = json!({"timestamp":t,"status":{"freebox-delta":{"state":"fresh","attempt":t,"lastSuccess":t}},"observed":{"freebox":t},"freebox":{"online":false}});
            r = build(&p, &s, &r);
        }
        assert_eq!(r["events"].as_array().unwrap().len(), 2);
        assert_eq!(r["report"]["level"], "critical");
        assert_eq!(r["report"]["recoveries"].as_array().unwrap().len(), 1);
        let text = r["report"]["recoveries"][0]["text"].as_str().unwrap();
        assert!(text.contains("collecte") && !text.contains("retour de la connexion"));
        assert_eq!(r["events"][0]["code"], "freebox-delta");
        assert_eq!(r["events"][1]["code"], "collect_freebox-delta");
    }

    #[test]
    fn expanding_the_affected_scope_does_not_backdate_new_failures_or_ring_twice() {
        let s = config(&DIALS);
        let mut r = Value::Null;
        for t in [1000, 1060] {
            r = build(&gallery(t, ["unavailable", "fresh", "fresh"]), &s, &r);
        }
        assert_eq!(r["events"][0]["kind"], "open");
        let extra = build(&gallery(1120, ["unavailable"; 3]), &s, &r);
        assert_eq!(extra["events"], json!([]));
        assert_eq!(extra["report"]["incidents"][0]["since"], Value::Null);
        let first = build(&gallery(1180, ["fresh"; 3]), &s, &extra);
        let back = build(&gallery(1240, ["fresh"; 3]), &s, &first);
        assert_eq!(back["events"][0]["since"], 1000);
        assert!(
            !back["report"]["recoveries"][0]["text"]
                .as_str()
                .unwrap()
                .contains(" min")
        );
    }

    #[test]
    fn a_replayed_failure_cannot_bridge_a_wait_or_a_missing_reading() {
        let s = config(&DIALS);
        let mut r = build(&gallery(1000, ["unavailable"; 3]), &s, &Value::Null);
        r = build(&gallery(1030, ["waiting"; 3]), &s, &r);
        let mut replay = gallery(1000, ["unavailable"; 3]);
        replay["timestamp"] = json!(1040);
        r = build(&replay, &s, &r);
        r = build(&gallery(1060, ["unavailable"; 3]), &s, &r);
        assert_eq!(r["events"], json!([]));
        let confirmed = build(&gallery(1120, ["unavailable"; 3]), &s, &r);
        assert_eq!(confirmed["events"][0]["since"], 1060);
    }

    #[test]
    fn reloading_a_plex_sample_cannot_turn_its_completion_time_into_a_failed_attempt() {
        let s = config(&["plex"]);
        let lost = |t| {
            json!({"timestamp":t,"status":{"plex":{"state":"stale","attempt":t,"lastSuccess":999}},
            "stale":{"plex":999},"plex":[]})
        };
        let p = json!({"timestamp":1000,"status":{"plex":{"state":"fresh","attempt":1000,"lastSuccess":999}},
            "observed":{"plex":999},"plex":[]});
        let good = build(&p, &s, &Value::Null);
        let mut restart = lost(1000);
        restart["timestamp"] = json!(1010);
        let stale = build(&restart, &s, &good);
        let now = build(&lost(1060), &s, &stale);
        assert_eq!(now["events"], json!([]));
        let confirmed = build(&lost(1120), &s, &now);
        assert_eq!(confirmed["events"][0]["since"], 1060);
        assert_eq!(confirmed["report"]["incidents"][0]["at"], 1120);
        assert_eq!(
            confirmed["report"]["validUntil"],
            1120 + super::readings::lifetime(&s, "plex")
        );
    }

    #[test]
    fn a_newer_enrichment_cannot_supply_or_postpone_the_dial_time() {
        let s = config(&["airvpn"]);
        let mut report = Value::Null;
        for at in [1000, 1060] {
            let p = json!({"timestamp":at,"status":{"airvpn":{"state":"unavailable","attempt":at,"lastSuccess":null}}});
            report = build(&p, &s, &report);
        }
        let reading = |at, last| {
            json!({"timestamp":last,"status":{"airvpn":{"state":"fresh",
            "attempt":last,"lastSuccess":last}},"observed":{"vpn":at,"location":last},"vpn":"healthy"})
        };
        let first = build(&reading(1120, 1121), &s, &report);
        let replay = build(&reading(1120, 1180), &s, &first);
        assert_eq!(replay["events"], json!([]));
        assert_eq!(replay["memory"]["collect_airvpn"]["started"], 1120);
        let recovered = build(&reading(1180, 1181), &s, &replay);
        assert_eq!(recovered["events"][0]["kind"], "recovery");
        assert_eq!(recovered["events"][0]["at"], 1180);
        for case in ["undated", "stale", "unknown", "inconsistent", "expired"] {
            let mut p = reading(1180, 1181);
            match case {
                "undated" => p["observed"]["vpn"] = Value::Null,
                "stale" => p["stale"]["vpn"] = json!(1180),
                "unknown" => p["vpn"] = json!("unknown"),
                "inconsistent" => p["status"]["airvpn"]["lastSuccess"] = json!(1179),
                _ => p["observed"]["vpn"] = json!(1110),
            }
            let invalid = build(&p, &s, &first);
            assert_eq!(invalid["events"], json!([]), "{case}");
            assert!(
                invalid["memory"]["collect_airvpn"]["started"].is_null(),
                "{case}"
            );
        }
    }

    #[test]
    fn a_partial_verification_must_not_generate_a_second_explanation() {
        let s = config(&["airvpn"]);
        let mut r = Value::Null;
        for t in [1000, 1060, 1120, 1180] {
            let frame = if t <= 1060 {
                json!({"timestamp":t,"status":{"airvpn":{"state":"unavailable","attempt":t,"lastSuccess":800}}})
            } else {
                json!({"timestamp":t,"status":{"airvpn":{"state":"partial","attempt":t,"lastSuccess":t}},"observed":{"vpn":t},"vpn":"healthy"})
            };
            r = build(&frame, &s, &r);
            assert_eq!(r["report"]["incidents"].as_array().unwrap().len(), 1);
            assert_eq!(r["report"]["recoveries"], json!([]));
        }
    }

    #[test]
    fn a_missing_group_cannot_be_replaced_by_an_aggregate_or_a_neighbour() {
        let s = config(&DIALS);
        let mut r = interrupted(&s);
        for at in [1120, 1180] {
            let mut p = gallery(at, ["fresh"; 3]);
            p["galleryStatus"] = json!({"Films":{"at":at},"Albums":{"at":at},"Livres":{"at":at}});
            p["observed"]["additions"] = json!(at);
            r = build(&p, &s, &r);
            assert_eq!(r["report"]["level"], "unknown");
            assert_eq!(r["report"]["recoveries"], json!([]));
            assert_eq!(r["events"], json!([]));
            assert!(
                !r["report"]["verified"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v["module"] == "sonarr")
            );
        }
    }

    #[test]
    fn a_second_late_attempt_must_not_renew_a_cached_success() {
        let s = config(&["weather"]);
        let mut r = Value::Null;
        for t in [1000, 1060] {
            r = build(
                &json!({"timestamp":t,"status":{"weather":{"state":"unavailable","attempt":t}}}),
                &s,
                &r,
            );
        }
        assert_eq!(r["events"][0]["kind"], "open");
        for t in [1120, 1180] {
            r = build(
                &json!({"timestamp":t,"status":{"weather":{"state":"fresh","attempt":t,"lastSuccess":1120}},
                "observed":{"weather":1120},"weatherRevision":"00000000000000000000"}),
                &s,
                &r,
            );
            assert_eq!(r["events"], json!([]));
            assert_eq!(r["report"]["level"], "unknown");
        }
    }

    #[test]
    fn library_recovery_requires_the_original_sections_but_no_private_keys() {
        let mut s = config(&["bookorbit"]);
        s.bookorbit = Some(crate::settings::BookOrbit {
            bd: Some(987654),
            livres: Some(987653),
            ..Default::default()
        });
        let mut outage = Value::Null;
        for at in [1000, 1060] {
            outage = build(
                &json!({"timestamp":at,"status":{"bookorbit":{"state":"unavailable","attempt":at}}}),
                &s,
                &outage,
            );
        }
        assert_eq!(outage["events"][0]["kind"], "open");
        for scope in ["complete", "missing", "changed"] {
            let mut r = outage.clone();
            let mut settings = s.clone();
            if scope == "changed" {
                settings.bookorbit.as_mut().unwrap().livres = None;
            }
            for at in [1120, 1180] {
                let mut p = json!({"timestamp":at,"status":{"bookorbit":{"state":"fresh","attempt":at,"lastSuccess":at}},
                    "galleryStatus":{"BD":{"at":at},"Livres audio":{"at":at},"PRIVATE":{"at":at}}});
                if scope == "complete" {
                    p["galleryStatus"]["Livres"] = json!({"at":at});
                }
                r = build(&p, &settings, &r);
                let body = r.to_string();
                assert!(
                    !body.contains("98765") && !body.contains("PRIVATE") && !body.contains("audio")
                );
            }
            if scope == "complete" {
                assert_eq!(r["events"][0]["kind"], "recovery");
            } else {
                assert_eq!(r["events"], json!([]), "{scope}");
                assert_eq!(r["report"]["recoveries"], json!([]));
            }
        }
    }

    #[test]
    fn restored_times_cannot_invent_an_earlier_start_or_a_negative_duration() {
        let s = config(&DIALS);
        let mut active = interrupted(&s);
        active["memory"]["collect_galleries"]["since"] = json!(1);
        let check = build(&gallery(1120, ["unavailable"; 3]), &s, &active);
        assert_eq!(check["report"]["incidents"][0]["since"], Value::Null);
        let mut valid = interrupted(&s);
        for at in [1120, 1180] {
            valid = build(&gallery(at, ["fresh"; 3]), &s, &valid);
        }
        valid["memory"]["collect_galleries"]["elapsed"] = json!(1170);
        let tampered = build(&gallery(1240, ["fresh"; 3]), &s, &valid);
        assert_eq!(tampered["report"]["recoveries"], json!([]));
        assert_eq!(tampered["events"], json!([]));
    }

    #[test]
    fn only_a_new_dated_failure_can_resume_after_an_expired_confirmation() {
        let mut s = config(&DIALS);
        s.alertes.confirmation_s = 90;
        s.alertes.retablissement_s = 120;
        let mut r = Value::Null;
        for t in [1000, 2000, 2060] {
            r = build(&gallery(t, ["unavailable"; 3]), &s, &r);
            assert_eq!(r["events"], json!([]));
        }
        r = build(&gallery(2090, ["unavailable"; 3]), &s, &r);
        assert_eq!(r["events"][0]["since"], 2000);
        for at in [2120, 2180] {
            r = build(&gallery(at, ["fresh"; 3]), &s, &r);
            assert_eq!(r["events"], json!([]));
        }
        r = build(&gallery(2240, ["fresh"; 3]), &s, &r);
        assert_eq!(r["events"][0]["kind"], "recovery");
        assert_eq!(r["report"]["recoveries"][0]["at"], 2240);
    }

    #[test]
    fn removing_one_affected_gallery_must_not_announce_the_same_failure_again() {
        let mut r = interrupted(&config(&DIALS));
        let s = config(&["radarr", "sonarr"]);
        for t in [1120, 1180, 1240, 1300] {
            let state = if t < 1240 { "unavailable" } else { "fresh" };
            r = build(&gallery(t, [state; 3]), &s, &r);
            assert_eq!(r["events"], json!([]));
            assert_eq!(r["report"]["recoveries"], json!([]));
            assert!(!r["report"].to_string().contains("Albums"));
        }
        assert_eq!(r["report"]["level"], "ok");
        for t in [1360, 1420] {
            r = build(&gallery(t, ["unavailable"; 3]), &s, &r);
        }
        assert_eq!(r["events"][0]["kind"], "open");
        assert_eq!(r["events"][0]["since"], 1360);
    }
}
