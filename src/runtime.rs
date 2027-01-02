//! Coordination entre la collecte, la dernière configuration valide et la
//! publication. Le collecteur reste l’unique propriétaire de la connexion SQLite.
use crate::{
    Context, Result,
    appdata::Configuration,
    catalog::Catalog,
    files::{self, Output},
    modules::PLUGINS,
    origins,
    publish::Publisher,
    state::{Attempt, Measure, Metric, State},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

#[cfg(test)]
mod dispatch_tests;

pub fn disjoint(out: &Path, root: &Path) -> Result<()> {
    let resolve = |path: &Path| {
        let parent = path
            .parent()
            .filter(|v| !v.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let name = path.file_name().ok_or("appdata scope")?;
        if path.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
            return Err("appdata scope");
        }
        Ok(parent
            .canonicalize()
            .map_err(|_| "appdata scope")?
            .join(name))
    };
    if !root.is_absolute() {
        return Err("appdata scope");
    }
    let site = resolve(out)?;
    let db = resolve(root)?;
    if db.starts_with(&site) || site.starts_with(&db) {
        return Err("appdata scope");
    }
    Ok(())
}

pub(crate) struct Runtime {
    pub config: Configuration,
    state: State,
    public: Publisher,
    report: crate::report::Cache,
    providers: crate::providers::Providers,
    notifications: crate::notifications::Notifications,
    history: crate::comparisons::History,
    origins: Option<origins::Map>,
    epochs: BTreeMap<&'static str, u64>,
    changed: bool,
    dates: BTreeMap<&'static str, (Option<i64>, Option<i64>)>,
}

fn legacy(root: &Path, mode: &str) -> Result<Value> {
    let path = root.join(".next-portal-rust");
    if path.try_exists().map_err(|_| "migration")? {
        if files::read(&path, 16)? != mode.as_bytes() {
            return Err("foreign mode");
        }
        let previous = root.join("cadrans.json");
        if previous.try_exists().map_err(|_| "migration")? {
            let frame: Value = serde_json::from_slice(&files::read(&previous, 8 * 1024 * 1024)?)
                .map_err(|_| "migration")?;
            if !frame.is_object() {
                return Err("migration");
            }
            // Reprendre les débuts des incidents. Les anciennes fiches ne
            // disposent pas d’une preuve d’autorisation des bibliothèques.
            // Le volume d’origine et ses données demeurent intacts.
            return Ok(json!({"incidents":frame["incidents"],"_legacy":true}));
        }
    }
    Ok(json!({}))
}

impl Runtime {
    pub fn open(ctx: &mut Context, output: &mut Output, root: &Path) -> Result<(Self, Value)> {
        files::directory(root)?;
        let root = root.canonicalize().map_err(|_| "appdata")?;
        let site = output.root.canonicalize().map_err(|_| "directory")?;
        if root.starts_with(&site) || site.starts_with(&root) {
            return Err("appdata scope");
        }
        let mode = if ctx.simulated() {
            "isolated"
        } else {
            "network"
        };
        let legacy_mode = root.join(".next-portal-rust");
        if legacy_mode.symlink_metadata().is_ok()
            && files::read(&legacy_mode, 16)? != mode.as_bytes()
        {
            return Err("foreign mode");
        }
        let mut state = State::open(&root, ctx.simulated())?;
        // Avant le premier inventaire, aucune mesure ni date n’est attribuable.
        state.bind_origins(BTreeMap::new(), BTreeMap::new());
        let config = Configuration::open(&root, &state, ctx)?;
        let public = Publisher::new(&site)?;
        let mut frame =
            match state.restore_with(|name, bytes| output.write(name, bytes).map(|_| ()))? {
                Some(saved) => saved,
                None => legacy(&root, mode)?,
            };
        // Un choix de bibliothèques plus restrictif entre deux démarrages ne
        // doit jamais récupérer le cache de la sélection précédente.
        let prior = state
            .configuration()?
            .and_then(|bytes| crate::appdata::validate(&bytes).ok());
        if prior.as_ref().and_then(|s| s.bookorbit.as_ref()) != config.settings.bookorbit.as_ref() {
            reset_books(&mut frame);
        }
        if let Some(router) = frame.get_mut("freebox") {
            *router = crate::public::freebox(router, false);
        }
        ctx.appdata = Some(root);
        ctx.settings = Some(config.settings.clone());
        output.write(
            "cadrans.json",
            &serde_json::to_vec(&frame).map_err(|_| "migration")?,
        )?;
        Ok((
            Self {
                config,
                state,
                public,
                report: crate::report::Cache::default(),
                providers: crate::providers::Providers::new(),
                notifications: crate::notifications::Notifications::new(),
                history: crate::comparisons::History::default(),
                origins: None,
                epochs: BTreeMap::new(),
                changed: true,
                dates: BTreeMap::new(),
            },
            frame,
        ))
    }

    pub fn mark_changed(&mut self) {
        self.changed = true
    }

    pub fn authorize(
        &mut self,
        ctx: &Context,
        plan: &crate::catalog::Plan,
        previous: &mut Value,
    ) -> Result<origins::Changes> {
        let (sources, metrics) = origins::scope(ctx, plan, &self.state.origin_seed()?)?;
        let changes = origins::differences(self.origins.as_ref(), previous, &sources);
        self.state.bind_origins(sources.clone(), metrics);
        self.origins = Some(sources);
        if !changes.is_empty() {
            origins::revoke(previous, &changes);
            self.dates.clear();
            self.history = crate::comparisons::History::default();
            self.report = crate::report::Cache::default();
            for &id in &changes {
                let key = if id == "bookorbit" { "additions" } else { id };
                *self.epochs.entry(key).or_default() += 1;
            }
            self.mark_changed();
        }
        Ok(changes)
    }

    pub fn publish(
        &mut self,
        ctx: &Context,
        catalog: &Catalog,
        frame: &mut Value,
        previous: &Value,
        attempts: &[Attempt],
        continuous: bool,
    ) -> Result<()> {
        let now = crate::int(&frame["timestamp"])?;
        if let Some(active) = &self.origins {
            frame["_origins"] = json!(active);
        }
        let mut public = crate::public::project(ctx, frame);
        // Une rotation peut laisser les mêmes octets publics. Le navigateur
        // doit alors détacher l’ancienne lecture. Seul un repère éphémère
        // par processus, indépendant des clés et de leur empreinte, est émis.
        for &(key, _) in &crate::state::SHEETS {
            if crate::state::expected(&public, key).is_some() {
                let scope = crate::public::scope((
                    key,
                    &public["catalogScopes"][key],
                    self.epochs.get(key),
                ));
                public["catalogScopes"][key] = scope;
            }
        }
        let measures = measures(&public);
        let scoped = scoped_attempts(ctx, frame, attempts);
        self.dates.retain(|_, (at, success)| {
            at.is_none_or(|t| t <= now) && success.is_none_or(|t| t <= now)
        });
        for attempt in &scoped {
            if let std::collections::btree_map::Entry::Vacant(slot) =
                self.dates.entry(attempt.source)
            {
                slot.insert((
                    // La dernière transaction peut précéder une correction
                    // de l’horloge. Ne pas laisser une date future masquer
                    // une vraie mesure de ce premier cycle.
                    self.state
                        .last_attempt(attempt.source)?
                        .filter(|t| *t <= now),
                    self.state
                        .last_success(attempt.source)?
                        .filter(|t| *t <= now),
                ));
            }
            if let Some((at, success)) = self.dates.get_mut(attempt.source) {
                if attempt.at > 0 && attempt.at <= now {
                    *at = (*at).max(Some(attempt.at))
                }
                if let Some(stamp) = attempt
                    .success
                    .filter(|v| *v <= attempt.at && attempt.at <= now && *v > 0)
                {
                    *success = (*success).max(Some(stamp))
                }
            }
        }
        public["status"] = statuses(ctx, frame, &self.dates, now);
        let prior_points = self.history.project(&self.state, &mut public, &measures)?;
        let settings = &self.config.settings;
        let active = ctx.enabled("alerts") && settings.modules.iter().any(|m| m.id == "alerts");
        // La tuile native permet un bilan local sans donner de droits d'envoi.
        let external = active && !settings.alertes.local_uniquement && !ctx.simulated();
        let enabled = continuous && external;
        let mut result = if active {
            let legacy;
            let prior = if previous["_legacy"] == true {
                legacy = crate::report::migrate(previous, now);
                &legacy
            } else {
                &previous["_report"]
            };
            let facts = report_input(ctx, frame, &public, prior_points);
            crate::report::update(&facts, settings, prior, &mut self.report)
        } else {
            self.report = crate::report::Cache::default();
            Value::Null
        };
        if external && previous["_report"]["postponed"].is_object() {
            result["postponed"] = previous["_report"]["postponed"].clone();
        }
        // Le bilan local suffit toujours. Une sélection éventuelle est
        // réinterprétée par Providers sur les faits connus de cette révision.
        // Même sans module, clôturer la comptabilité d'un essai déjà réservé.
        let (mut ledger, notices) = if !continuous && !ctx.simulated() {
            // Le mode ponctuel ne peut pas suivre une livraison asynchrone.
            // Ne pas consommer une occurrence ou solder un essai du service.
            let notices = if external {
                previous["_notifications"].clone()
            } else {
                Value::Null
            };
            (previous["_providers"].clone(), notices)
        } else {
            let ledger = self
                .providers
                .prepare(now, &result, &previous["_providers"], enabled);
            let notices = self.notifications.prepare(
                now,
                &result,
                &ledger["notices"],
                &previous["_notifications"],
                settings,
                enabled,
            );
            (ledger, notices)
        };
        if active {
            if enabled
                && ledger["revision"] == result["revision"]
                && let Some(summary) = ledger["summary"].as_str().filter(|s| !s.is_empty())
            {
                result["report"]["summary"] = json!(summary);
            }
            if enabled
                && let Some(signal) = public_notice(&notices["notice"], &result["report"], now)
            {
                result["report"]["notice"] = signal;
            }
            frame["_report"] = json!({"memory":result["memory"],"legacy":result["legacy"],"revision":result["revision"]});
            if !continuous && external {
                let pending = crate::notifications::postpone(now, &result, settings);
                if pending.as_object().is_some_and(|map| !map.is_empty()) {
                    frame["_report"]["postponed"] = pending;
                }
            }
            if continuous
                && let Some(root) = ctx.appdata.as_deref()
                && let Ok(mut display) = ctx.alert_display.lock()
                && let Some(display) = display.as_mut()
            {
                let source = if self.config.failed {
                    None
                } else {
                    self.config.fingerprint
                };
                display.project(root, source, &mut result);
            }
            public["alerts"] = result["report"].take();
        }
        if !ledger.is_null() && (active || !previous["_providers"].is_null()) {
            if let Some(saved) = ledger.as_object_mut() {
                saved.remove("summary");
                saved.remove("notices");
            }
            frame["_providers"] = ledger;
        }
        if notices.is_object() {
            frame["_notifications"] = notices;
        }
        // Le rapport a déjà consommé l’état de connexion. Le nombre d’appels
        // exige une lecture autorisée de la session courante. Aucun des deux
        // n’est restaurable. Ne copier que la petite branche concernée.
        let live = frame.get_mut("freebox").map(|router| {
            let saved = crate::public::freebox(router, false);
            std::mem::replace(router, saved)
        });
        let saved = self.state.checkpoint(
            &self.config.normalized,
            frame,
            &ctx.output,
            &scoped,
            &measures,
        );
        if let Some(router) = live {
            frame["freebox"] = router;
        }
        saved?;
        self.public
            .publish(ctx, catalog, &mut public, self.changed)?;
        // Rien ne sort avant la transaction durable et la publication.
        if continuous {
            self.providers.dispatch();
            self.notifications.dispatch();
        }
        self.changed = false;
        Ok(())
    }
}

fn public_notice(signal: &Value, report: &Value, now: i64) -> Option<Value> {
    let at = signal["at"].as_i64()?;
    if !(1..=now).contains(&at)
        || now - at >= 90
        || report["updatedAt"] != now
        || !report["validUntil"]
            .as_i64()
            .is_some_and(|t| t > now && t <= now.saturating_add(180))
    {
        return None;
    }
    let kind = match signal["kind"].as_str()? {
        "critical" if report["level"] == "critical" => "critical",
        "recovery"
            if report["recoveries"]
                .as_array()
                .is_some_and(|v| !v.is_empty()) =>
        {
            "recovery"
        }
        _ => return None,
    };
    Some(json!({"at":at,"kind":kind}))
}

pub(crate) fn reset_books(frame: &mut Value) {
    // Changer un identifiant sans changer le nom de la rubrique ne
    // constitue pas le rétablissement de la bibliothèque précédente.
    let remove = |node: &mut Value| {
        if let Some(map) = node.as_object_mut() {
            map.remove("collect_bookorbit");
        }
    };
    if let Some(memory) = frame.pointer_mut("/_report/memory") {
        remove(memory);
    }
    if let Some(postponed) = frame.pointer_mut("/_report/postponed") {
        remove(postponed);
    }
    if let Some(browser) = frame.pointer_mut("/_notifications/browser") {
        remove(browser);
    }
    if let Some(channels) = frame
        .pointer_mut("/_notifications/channels")
        .and_then(Value::as_object_mut)
    {
        channels.values_mut().for_each(remove);
    }
    clear_books(frame);
}

pub(crate) fn clear_books(frame: &mut Value) {
    if let Some(map) = frame.as_object_mut() {
        map.remove("library_count");
    }
    frame["gallerySamples"]["bookorbit"] = Value::Null;
    if let Some(map) = frame["galleryStatus"].as_object_mut() {
        map.retain(|name, _| matches!(name.as_str(), "Films" | "Séries" | "Albums"));
    }
}

pub(crate) fn measures(index: &Value) -> Vec<Measure> {
    let mut list = Vec::new();
    for (metric, key, field) in [
        (Metric::Cpu, "system", "/system/cpu"),
        (Metric::Ram, "system", "/system/ram"),
        (Metric::LocalFree, "storage", "/storage/root/free"),
        (Metric::PortalFree, "storage", "/storage/home/free"),
        (Metric::HostFree, "storage", "/storage/data/free"),
        (Metric::Down, "freebox", "/freebox/down"),
        (Metric::Up, "freebox", "/freebox/up"),
        (Metric::NasFree, "dsm", "/dsm/volume/free"),
    ] {
        if let (Some(at), Some(value)) = (
            index["observed"][key].as_i64(),
            index.pointer(field).and_then(Value::as_f64),
        ) {
            list.push(Measure { metric, at, value });
        }
    }
    if let Some(now) = index["timestamp"].as_i64()
        && index["observed"]["system"]
            .as_i64()
            .is_some_and(|t| (1..=now).contains(&t))
        && let Some(value) = index["system"]["temp"].as_f64()
        && let Some(at) = crate::comparisons::temperature_stamp(&index["system"], value)
        && (1..=now).contains(&at)
        && now - at <= 180
    {
        list.push(Measure {
            metric: Metric::Temperature,
            at,
            value,
        });
    }
    if let Some(at) = index["observed"]["myelectricaldata"].as_i64()
        && index["timestamp"]
            .as_i64()
            .is_some_and(|t| (1..=t).contains(&at))
        && let Some(day) = index["myelectricaldata"]["end"]
            .as_str()
            .and_then(|s| crate::parse_day(s).ok())
        && crate::date(at).is_ok_and(|today| day < today)
        && let Some(days) = index["myelectricaldata"]["days"].as_array()
        && days.len() == 7
        && days.iter().all(|v| v.is_u64() || v.is_null())
    {
        use jiff::ToSpan;
        for (n, item) in days.iter().rev().take(7).enumerate() {
            if let Some(value) = item.as_f64()
                && let Ok(sample) = day.checked_sub((n as i32).days())
                && let Ok(at) = crate::config::timezone().to_timestamp(sample.at(12, 0, 0, 0))
            {
                list.push(Measure {
                    metric: Metric::Energy,
                    at: at.as_second(),
                    value,
                });
            }
        }
    }
    list
}

// Une transaction HTTP peut avoir réussi sans renseigner chacun des cadrans.
// Leur dernière réussite doit donc être datée séparément, y compris à la reprise.
pub(crate) const SHARED: [(&str, &str, &str); 6] = [
    ("volumes", "raid", "volumes.raid"),
    ("volumes", "storage", "volumes.storage"),
    ("system", "cpu", "system.cpu"),
    ("system", "ram", "system.ram"),
    ("services", "airvpn", "services.airvpn"),
    ("services", "dockhand", "services.dockhand"),
];

#[derive(PartialEq)]
enum Coverage {
    Missing,
    Partial,
    Complete,
}

fn coverage(frame: &Value, source: &str, id: &str) -> Coverage {
    use Coverage::*;
    let present = match (source, id) {
        ("myelectricaldata", "myelectricaldata") => {
            let Some(days) = frame[id]["days"].as_array().filter(|v| v.len() == 7) else {
                return Missing;
            };
            match days.iter().filter(|v| v.is_u64()).count() {
                0 => false,
                7 => true,
                _ => return Partial,
            }
        }
        ("system", "cpu" | "ram") => {
            let sys = &frame["system"];
            if let Some(now) = frame["timestamp"].as_i64()
                && ((!sys[id].is_number() && sys.get("_tempAt").is_some())
                    || (sys.get("_sampleAt").is_some()
                        && crate::monitoring::counters_until(&sys["_sampleAt"], now).is_none()))
            {
                if id == "cpu"
                    && sys["temp"]
                        .as_f64()
                        .and_then(|v| crate::comparisons::temperature_stamp(sys, v))
                        .is_some_and(|at| {
                            at > 0 && at <= now && now - at < crate::smart_wire::HOST_AGE
                        })
                {
                    return Partial;
                }
                return Missing;
            }
            sys[id].is_number()
        }
        ("dsm", "dsm")
            if frame[id].is_object()
                && (!frame[id]["uptime"].is_u64()
                    || !["cpu", "ram"]
                        .iter()
                        .all(|key| crate::public::valid_nas_load(&frame[id][*key]))) =>
        {
            return Partial;
        }
        ("volumes", "raid")
            if frame.get("raidAt").is_some()
                && frame["timestamp"].as_i64().is_some_and(|now| {
                    crate::monitoring::block_time(&frame["raidAt"], now).is_none()
                }) =>
        {
            return Partial;
        }
        ("volumes", "raid") => match frame["raid"].as_str() {
            Some("unknown") => return Partial,
            Some("healthy" | "busy" | "warning" | "offline" | "degraded") => true,
            _ => false,
        },
        ("volumes", "storage") => {
            let storage = &frame["storage"];
            let count = crate::smart_wire::VOLUMES
                .iter()
                .filter(|key| storage[**key]["free"].is_number())
                .count();
            if let Some(expected) = storage["_count"].as_u64() {
                if frame["timestamp"].is_i64() && crate::public::host_volume_time(frame).is_none() {
                    return Missing;
                }
                if count > 0 && count < expected as usize {
                    return Partial;
                }
            }
            count > 0
        }
        ("airvpn", "airvpn") if frame[id].is_object() => {
            let account = &frame[id];
            if !account["days"].is_i64()
                || account.get("matched").is_some_and(Value::is_null)
                || (account["matched"] == true
                    && (!account["sent"].is_u64() || !account["received"].is_u64()))
            {
                return Partial;
            }
            true
        }
        ("services", "airvpn") => match frame["vpn"].as_str() {
            Some("unknown") => return Partial,
            Some("absent" | "healthy" | "starting" | "stopped" | "unhealthy") => true,
            _ => false,
        },
        ("services", "dockhand") => {
            if frame["maintenance"]["total"].is_number()
                && !frame["maintenance"]["running"].is_number()
            {
                return Partial;
            }
            frame["maintenance"]["total"].is_number()
        }
        _ => true,
    };
    if present { Complete } else { Missing }
}

fn scoped_attempts(ctx: &Context, frame: &Value, attempts: &[Attempt]) -> Vec<Attempt> {
    let mut scoped = Vec::with_capacity(attempts.len() + SHARED.len());
    for a in attempts {
        scoped.push(Attempt {
            source: a.source,
            at: a.at,
            success: a.success,
        });
        for (source, id, label) in SHARED {
            if a.source == source && ctx.owns(source, id) {
                scoped.push(Attempt {
                    source: label,
                    at: a.at,
                    // Reprise d’une base où seule la date de la source existait.
                    // Une mesure complète restaurée prouve sa propre date.
                    success: a
                        .success
                        .or_else(|| frame["stale"][source].as_i64())
                        .and_then(|at| {
                            if id == "storage" && frame["storage"]["_count"].is_u64() {
                                crate::public::host_volume_time(frame)
                            } else if id == "raid" && frame.get("raidAt").is_some() {
                                frame["raidAt"].as_i64()
                            } else {
                                Some(at)
                            }
                        })
                        .filter(|stamp| {
                            *stamp > 0
                                && *stamp <= a.at
                                && coverage(frame, source, id) == Coverage::Complete
                        }),
                });
            }
        }
    }
    scoped
}

pub(crate) fn incomplete(
    source: &str,
    owners: &std::collections::BTreeSet<&str>,
    value: &Value,
) -> bool {
    owners
        .iter()
        .any(|id| coverage(value, source, id) != Coverage::Complete)
}

fn report_input<'a>(
    ctx: &Context,
    frame: &Value,
    public: &'a Value,
    prior_points: Value,
) -> std::borrow::Cow<'a, Value> {
    let mut input = std::borrow::Cow::Borrowed(public);
    if prior_points.as_object().is_some_and(|v| !v.is_empty()) {
        input.to_mut()["history"] = prior_points;
    }
    if ctx.monitoring()
        && ctx.owns("volumes", "raid")
        && public["observed"]["raid"].is_i64()
        && public["stale"]["raid"].is_null()
        && let Some(disks) = frame["disks"].as_array()
    {
        if public["raidUntil"].is_i64() {
            input.to_mut()["_mdAt"] = frame["raidAt"].clone();
        }
        let mut summary = crate::monitoring::SmartSummary::default();
        input.to_mut()["disks"] = Value::Array(
            disks
                .iter()
                .filter(|d| d["state"] != "other")
                .map(|d| {
                    let ok = summary.observe(d, frame);
                    json!({"state":d["state"],"ok":ok,"slot":d["slot"]})
                })
                .collect(),
        );
        if let Some(t) = summary.checked() {
            input.to_mut()["_smartAt"] = json!(t);
        }
    }
    // L'état Internet sert au bilan privé. Le compteur d'appels ne lui
    // apporte aucune preuve et ne doit influencer ni le bilan ni ses envois.
    if let Some(router) = public.get("freebox") {
        let mut facts = crate::public::fields(router, &["down", "up"], &[]);
        if ctx.owns("freebox", "freebox-delta")
            && public["observed"]["freebox"].is_i64()
            && public["stale"]["freebox"].is_null()
            && let Some(online) = frame["freebox"]["online"].as_bool()
        {
            facts["online"] = json!(online);
        }
        input.to_mut()["freebox"] = facts;
    }
    // Un complément désactivé maintient l’affichage public « partiel ».
    // Seule la confirmation de collecte porte sur les tâches réellement
    // configurées. La preuve reste dans cette copie privée du rapport.
    let now = public["timestamp"].as_i64().unwrap_or_default();
    for (id, dial, default) in [("airvpn", "vpn", 10), ("dockhand", "maintenance", 30)] {
        // Les compléments seuls ne peuvent pas confirmer la santé du
        // service. Ne pas ouvrir un incident impossible à réexaminer.
        if !ctx.owns("services", id) {
            if public["status"][id].is_object() {
                input.to_mut()["_coverageProof"][id] = Value::Bool(false);
            }
            continue;
        }
        let Some(state @ ("fresh" | "partial")) = public["status"][id]["state"].as_str() else {
            continue;
        };
        // Si un état inédit interdit le ratio, conserver uniquement la preuve
        // d'une anomalie certaine du même inventaire pour le bilan local.
        if id == "dockhand"
            && public["maintenance"]["running"].is_null()
            && public["observed"][dial].is_i64()
            && public["observed"][dial] == frame["observed"]["services"]
            && public["stale"][dial].is_null()
            && frame["stale"]["services"].is_null()
            && let Some(n) = frame["maintenance"]["problems"].as_u64()
            && n > 0
            && public["maintenance"]["total"]
                .as_u64()
                .is_some_and(|total| n < total)
        {
            input.to_mut()["_dockerProblems"] = json!(n);
        }
        let Some(plugin) = PLUGINS.iter().find(|p| p.id == id) else {
            continue;
        };
        let interval = ctx
            .settings
            .as_ref()
            .and_then(|s| s.collectes.get(id))
            .copied()
            .unwrap_or(default);
        // Une preuve expire dès le premier relevé périmé, même si les
        // compléments ont des cadences bien plus lentes que le cadran.
        let mut service = 0;
        let mut deadline = i64::MAX;
        let mut failed = 0;
        for &(source, minimum) in plugin.sources {
            if !ctx.owns(source, id) {
                continue;
            }
            if let Some(at) = frame["failures"][source]["at"]
                .as_i64()
                .filter(|t| (1..=now).contains(t))
            {
                failed = failed.max(at);
            }
            let period = u64::from(interval).clamp(minimum, 1800) as i64;
            let expiry = frame["observed"][source]
                .as_i64()
                .filter(|at| {
                    (1..=now).contains(at)
                        && coverage(frame, source, id) == Coverage::Complete
                        && frame["failures"][source].is_null()
                        && frame["stale"][source].is_null()
                })
                .map_or(0, |at| at.saturating_add(period + 61));
            if source == "services" && frame["observed"][source] == public["observed"][dial] {
                service = expiry;
            }
            deadline = deadline.min(expiry);
        }
        if failed > 0 {
            input.to_mut()["_coverageGap"][id] = json!(failed);
        }
        let deadline = deadline.min(service);
        let fresh = deadline > now;
        if fresh != (state == "fresh") || (fresh && deadline < service) {
            input.to_mut()["_coverageProof"][id] = json!(deadline);
        }
    }
    input
}

type Dates = BTreeMap<&'static str, (Option<i64>, Option<i64>)>;

fn gallery_status(
    ctx: &Context,
    frame: &Value,
    id: &str,
    source: &'static str,
    dates: &Dates,
    now: i64,
) -> Value {
    let names: Vec<_> = match id {
        "radarr" => vec!["Films"],
        "sonarr" => vec!["Séries"],
        "deemix" => vec!["Albums"],
        _ => ctx
            .books()
            .into_iter()
            .flat_map(|b| b.groups().map(|(name, _)| name))
            .collect(),
    };
    if names.is_empty() || !ctx.owns(source, "additions") {
        return json!({"state":"unconfigured","attempt":null,"lastSuccess":null});
    }
    let attempt = dates.get(source).and_then(|v| v.0).filter(|at| *at <= now);
    let mut last = None;
    let mut usable = 0;
    let mut fresh = 0;
    let mut limited = false;
    let mut seen = false;
    for &name in &names {
        let group = &frame["galleryStatus"][name];
        seen |= group.is_object();
        if let Some(at) = group["at"].as_i64().filter(|v| *v > 0 && *v <= now) {
            last = last.max(Some(at));
            if group["expired"] != true && now - at < 3600 {
                usable += 1;
                fresh += usize::from(group["stale"] != true);
                limited |= frame["additions"]["limitedGroups"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|v| v == name));
            }
        }
    }
    let state = if usable == 0 {
        if seen
            || frame["failures"][source].is_object()
            || frame["gallerySamples"][source].is_number()
        {
            "unavailable"
        } else {
            "waiting"
        }
    } else if fresh == 0 {
        "stale"
    } else if limited || fresh < names.len() {
        "partial"
    } else {
        "fresh"
    };
    json!({"state":state,"attempt":attempt,"lastSuccess":last})
}

fn statuses(ctx: &Context, frame: &Value, dates: &Dates, now: i64) -> Value {
    let mut result = json!({});
    for item in ctx.settings.iter().flat_map(|v| &v.modules) {
        let id = item.id.as_str();
        if !ctx.enabled(id) {
            continue;
        }
        let mut sources = Vec::new();
        let gallery = match id {
            "bookorbit" => Some("bookorbit"),
            "radarr" | "sonarr" | "deemix" => Some("additions"),
            _ => None,
        };
        if let Some(source) = gallery {
            result[id] = gallery_status(ctx, frame, id, source, dates, now);
            continue;
        } else if let Some(plugin) = PLUGINS.iter().find(|p| p.id == id) {
            for &(source, _) in plugin.sources {
                sources.push((source, ctx.owns(source, plugin.id)));
            }
        }
        if sources.is_empty() {
            continue;
        }
        let mut fresh = 0;
        let mut stale = 0;
        let mut failed = 0;
        let mut waiting = 0;
        let mut disabled = 0;
        let mut attempted = None;
        let mut success = None;
        for (source, active) in sources {
            if !active {
                disabled += 1;
                continue;
            }
            let label = SHARED
                .iter()
                .find(|&&(key, owner, _)| key == source && owner == id)
                .map_or(source, |v| v.2);
            let coverage = coverage(frame, source, id);
            let stamp = if id == "storage" && frame["storage"]["_count"].is_u64() {
                crate::public::host_volume_time(frame)
            } else if id == "raid" && frame.get("raidAt").is_some() {
                frame["raidAt"].as_i64()
            } else {
                frame["observed"][source]
                    .as_i64()
                    .or_else(|| frame["stale"][source].as_i64())
            };
            let (at, ok) = dates.get(label).copied().unwrap_or_default();
            let at = at.filter(|t| *t <= now);
            attempted = attempted.max(at);
            success = success.max(ok.filter(|t| *t <= now));
            if label != source {
                // Une colonne absente avant la première demande de son cadran ne
                // prouve pas une panne. La source commune peut déjà avoir répondu.
                if coverage == Coverage::Missing && at.is_none() {
                    waiting += 1;
                    continue;
                }
                if coverage == Coverage::Complete {
                    success = success.max(stamp.filter(|t| *t <= now));
                }
            }
            // finish_system retire le relevé vide. Une tentative native achevée
            // sans mesure laisse le cadran indisponible, jamais en attente perpétuelle.
            let native_attempt =
                ctx.monitoring() && matches!(source, "system" | "volumes") && at.is_some();
            if (stamp.is_some() || native_attempt) && coverage == Coverage::Missing {
                failed += 1
            } else if frame["observed"][source].is_number() {
                fresh += 1;
                failed += usize::from(coverage == Coverage::Partial)
            } else if frame["stale"][source].is_number() {
                stale += 1
            } else if frame["failures"][source].is_object() {
                failed += 1
            } else {
                waiting += 1
            }
        }
        let state = if fresh > 0 {
            if failed + stale + waiting + disabled > 0 {
                "partial"
            } else {
                "fresh"
            }
        } else if stale > 0 {
            "stale"
        } else if failed > 0 {
            "unavailable"
        } else if waiting > 0 {
            "waiting"
        } else {
            "unconfigured"
        };
        result[id] = json!({"state":state,"attempt":attempted,"lastSuccess":success});
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_libraries_drops_only_the_old_collection_episode() {
        let both = json!({"collect_bookorbit":{"last":1000}, "collect_galleries":{"last":960}});
        let mut frame = json!({
            "gallerySamples":{"bookorbit":1000,"plex":960},
            "galleryStatus":{"BD":{"at":1000},"Films":{"at":960}},
            "_report":{"memory":both,"postponed":both},
            "_notifications":{"browser":both, "channels":{"ntfy":both,"webhook":both}},
            "_providers":{"budget":1},
        });
        // Une réponse refusée doit expurger les ajouts sans effacer
        // la perte de collecte que les tentatives suivantes confirmeront.
        clear_books(&mut frame);
        assert_eq!(frame["_report"]["memory"], both);
        reset_books(&mut frame);
        for entries in [
            &frame["_report"]["memory"],
            &frame["_report"]["postponed"],
            &frame["_notifications"]["browser"],
            &frame["_notifications"]["channels"]["ntfy"],
            &frame["_notifications"]["channels"]["webhook"],
        ] {
            assert_eq!(entries, &json!({"collect_galleries":{"last":960}}));
        }
        assert_eq!(frame["galleryStatus"], json!({"Films":{"at":960}}));
        assert_eq!(frame["_providers"], json!({"budget":1}));
    }
    use std::sync::Arc;
    fn active() -> Context {
        let mut ctx = Context::offline();
        let mut settings = crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        for id in [
            "radarr",
            "sonarr",
            "deemix",
            "bookorbit",
            "airvpn",
            "dockhand",
        ] {
            settings.modules.push(crate::settings::Module::new(id));
        }
        settings.bookorbit = Some(crate::settings::BookOrbit {
            bd: Some(1),
            comics: Some(2),
            ..Default::default()
        });
        ctx.settings = Some(Arc::new(settings));
        ctx
    }

    #[test]
    fn incomplete_tasks_follow_the_owners_of_the_current_generation() {
        let services = json!({"vpn":"healthy","maintenance":{"total":3,"running":null}});
        assert!(incomplete(
            "services",
            &["airvpn", "dockhand"].into(),
            &services
        ));
        assert!(!incomplete("services", &["airvpn"].into(), &services));
        assert!(incomplete(
            "services",
            &["airvpn"].into(),
            &json!({"vpn":"unknown"})
        ));
        let system = json!({"system":{"cpu":0}});
        assert!(incomplete("system", &["cpu", "ram"].into(), &system));
        assert!(!incomplete("system", &["cpu"].into(), &system));
        assert!(!incomplete(
            "volumes",
            &["raid"].into(),
            &json!({"raid":"degraded"})
        ));
        assert!(!incomplete(
            "location",
            &["airvpn"].into(),
            &json!({"location":{"country":"Test"}})
        ));
    }

    fn service_context(id: &'static str, sources: &[&'static str]) -> Context {
        let mut ctx = active();
        let settings = Arc::make_mut(ctx.settings.as_mut().unwrap());
        settings.modules.retain(|m| m.id == id || m.id == "alerts");
        settings.collectes.insert(id.into(), 30);
        settings.alertes.confirmation_s = 60;
        settings.alertes.retablissement_s = 60;
        ctx.owners = Some(Arc::new(sources.iter().map(|&key| (key, id)).collect()));
        ctx
    }

    fn service_report(ctx: &Context, id: &str, frame: &Value, state: &str, prior: &Value) -> Value {
        let now = frame["timestamp"].as_i64().unwrap();
        let mut dates = Dates::new();
        for &(source, _) in ctx.owners.as_ref().unwrap().iter() {
            let at = frame["observed"][source].as_i64();
            let attempt = frame["failures"][source]["at"].as_i64().or(at);
            dates.insert(source, (attempt, at));
            // Le collecteur constate ici un résultat pour ce titulaire précis.
            if let Some((_, _, label)) = SHARED
                .iter()
                .find(|&&(key, owner, _)| key == source && owner == id)
            {
                dates.insert(label, (attempt, at));
            }
        }
        let mut public = crate::public::project(ctx, frame);
        public["status"] = statuses(ctx, frame, &dates, now);
        assert_eq!(public["status"][id]["state"], state);
        assert_eq!(public["status"][id].as_object().unwrap().len(), 3);
        let input = report_input(ctx, frame, &public, Value::Null);
        let report = crate::report::build(&input, ctx.settings.as_ref().unwrap(), prior);
        assert!(!report.to_string().contains("_coverage"));
        report
    }

    fn service_outage(ctx: &Context, id: &str) -> Value {
        let mut report = Value::Null;
        for at in [1000, 1030, 1060] {
            let mut frame = json!({"timestamp":at});
            for &(source, _) in ctx.owners.as_ref().unwrap().iter() {
                frame["failures"][source] = json!({"at":at});
            }
            report = service_report(ctx, id, &frame, "unavailable", &report);
        }
        assert_eq!(report["events"][0]["kind"], "open");
        assert_eq!(report["events"][0]["code"], format!("collect_{id}"));
        report
    }

    #[test]
    fn airvpn_incomplete_account_marks_only_its_own_coverage_partial() {
        let mut frame =
            json!({"vpn":"healthy","airvpn":{"days":30,"matched":true,"since":10,"sent":0}});
        assert!(coverage(&frame, "airvpn", "airvpn") == Coverage::Partial);
        assert!(coverage(&frame, "services", "airvpn") == Coverage::Complete);
        frame["airvpn"]["received"] = json!(0);
        assert!(coverage(&frame, "airvpn", "airvpn") == Coverage::Complete);
        frame["airvpn"]["days"] = Value::Null;
        assert!(coverage(&frame, "airvpn", "airvpn") == Coverage::Partial);
        frame["airvpn"] = json!({"days":2,"matched":null});
        assert!(coverage(&frame, "airvpn", "airvpn") == Coverage::Partial);
        frame["airvpn"]["matched"] = json!(false);
        assert!(coverage(&frame, "airvpn", "airvpn") == Coverage::Complete);
    }

    #[test]
    fn nas_uptime_missing_makes_the_reading_partial() {
        let mut frame = json!({"dsm":{"cpu":51,"ram":13,"latency":1}});
        assert!(coverage(&frame, "dsm", "dsm") == Coverage::Partial);
        frame["dsm"]["uptime"] = json!(0);
        assert!(coverage(&frame, "dsm", "dsm") == Coverage::Complete);
    }

    #[test]
    fn nas_inconsistent_load_cannot_hide_a_confirmed_warning() {
        let mut ctx = service_context("dsm", &["dsm"]);
        let settings = Arc::make_mut(ctx.settings.as_mut().unwrap());
        settings.modules = vec![
            crate::settings::Module::new("dsm"),
            crate::settings::Module::new("alerts"),
        ];
        let frame = |at, cpu, ram| {
            json!({"timestamp":at,"observed":{"dsm":at},
            "dsm":{"cpu":cpu,"ram":ram,"latency":1,"uptime":25,"volume":{"free":80,"total":100}}})
        };
        for (cpu, ram) in [(91, -1), (101, 93)] {
            let start = frame(1000, cpu, ram);
            let public = crate::public::project(&ctx, &start);
            assert!(public["dsm"][if cpu == 91 { "ram" } else { "cpu" }].is_null());
            assert_eq!(public["dsm"]["volume"]["free"], 80);
            let pending = service_report(&ctx, "dsm", &start, "partial", &Value::Null);
            let open = service_report(&ctx, "dsm", &frame(1060, cpu, ram), "partial", &pending);
            assert_eq!(open["report"]["level"], "warning");
            assert_eq!(open["events"][0]["kind"], "open");
            assert_eq!(open["events"][0]["code"], "dsm");
            let gap = service_report(&ctx, "dsm", &frame(1090, -1, 50), "partial", &open);
            assert_eq!(gap["memory"]["dsm"]["active"], "warning");
            assert_eq!(gap["report"]["level"], "unknown");
            assert!(gap["report"]["recoveries"].as_array().unwrap().is_empty());
            assert_eq!(gap["events"], json!([]));
            let complete = service_report(&ctx, "dsm", &frame(1120, 0, 10), "fresh", &gap);
            let recovered = service_report(&ctx, "dsm", &frame(1180, 0, 10), "fresh", &complete);
            assert_eq!(recovered["report"]["level"], "ok");
            assert_eq!(
                recovered["report"]["recoveries"].as_array().unwrap().len(),
                1
            );
        }
    }

    #[test]
    fn stopped_container_survives_an_incomplete_inventory_without_public_details() {
        let ctx = service_context("dockhand", &["services"]);
        let frame = |at, problems| {
            json!({"timestamp":at,
            "observed":{"services":at,"maintenance":at},
            "maintenance":{"total":3,"running":null,"unhealthy":0,"problems":problems,
                           "containers":[{"name":"internal-only"}]}})
        };
        let first = frame(1000, Some(1));
        let public = crate::public::project(&ctx, &first);
        assert_eq!(
            public["maintenance"],
            json!({"total":3,"running":null,"unhealthy":0})
        );
        let start = service_report(&ctx, "dockhand", &first, "partial", &Value::Null);
        let next = service_report(&ctx, "dockhand", &frame(1060, Some(1)), "partial", &start);
        assert_eq!(next["report"]["level"], "warning");
        assert_eq!(next["events"][0]["code"], "dockhand");
        assert_eq!(next["events"][0]["kind"], "open");
        assert!(!next.to_string().contains("internal-only"));
        assert!(!next.to_string().contains("problems"));
        for evidence in [None, Some(0), Some(3), Some(4)] {
            let gap = service_report(&ctx, "dockhand", &frame(1090, evidence), "partial", &next);
            assert_eq!(gap["report"]["level"], "unknown");
            assert_eq!(gap["events"], json!([]));
            assert_eq!(gap["report"]["recoveries"], json!([]));
        }
        let mut outdated = frame(1090, Some(1));
        outdated["observed"]["services"] = json!(900);
        let gap = service_report(&ctx, "dockhand", &outdated, "partial", &next);
        assert_eq!(gap["report"]["level"], "unknown");
        assert!(gap["events"].as_array().unwrap().is_empty());
    }

    #[test]
    fn freebox_outage_reaches_alerts_without_call_data_or_a_public_connection_flag() {
        let mut ctx = service_context("freebox-delta", &["freebox"]);
        Arc::make_mut(ctx.settings.as_mut().unwrap())
            .modules
            .push(crate::settings::Module::new("freebox-delta"));
        let mut report = Value::Null;
        for at in [1000, 1030, 1060] {
            let frame = json!({"timestamp":at,"observed":{"freebox":at},"freebox":{
                "online":false,"down":12,"up":3,"missed":17,"uptime":600,"bandwidth_down":9000}});
            let public = crate::public::project(&ctx, &frame);
            assert!(public["freebox"].get("online").is_none());
            assert_eq!(public["freebox"]["missed"], 17);
            let input = report_input(&ctx, &frame, &public, Value::Null);
            assert_eq!(input["freebox"], json!({"online":false,"down":12,"up":3}));
            let samples = measures(&public);
            assert_eq!(samples.len(), 2);
            assert!(
                samples
                    .iter()
                    .all(|m| matches!(m.metric, Metric::Down | Metric::Up))
            );
            report = service_report(&ctx, "freebox-delta", &frame, "fresh", &report);
        }
        assert_eq!(report["report"]["level"], "critical");
        assert_eq!(report["events"][0]["code"], "freebox-delta");
        assert!(!report.to_string().contains("missed"));
    }

    fn services(at: i64, extra: i64) -> Value {
        json!({"timestamp":at.max(extra),
            "observed":{"services":at, "vpn":at,"maintenance":at,
                "airvpn":1090,"location":extra,"docker_updates":extra},
            "vpn":"healthy", "airvpn":{"days":30}, "location":{"country":"Test"},
            "maintenance":{"total":1,"running":1,"unhealthy":0}, "docker_updates":0})
    }

    #[test]
    fn enrichments_on_their_own_cannot_open_an_unverifiable_dial_episode() {
        for (id, source) in [
            ("airvpn", "location"),
            ("airvpn", "airvpn"),
            ("dockhand", "docker_updates"),
        ] {
            let ctx = service_context(id, &[source]);
            let key = format!("collect_{id}");
            for mut report in [
                Value::Null,
                service_outage(&service_context(id, &["services"]), id),
            ] {
                for at in [1000, 1030, 1060, 1090, 1120, 1150] {
                    let mut frame = json!({"timestamp":at});
                    let state = if at < 1090 {
                        frame["failures"][source] = json!({"at":at});
                        "unavailable"
                    } else {
                        frame["observed"][source] = json!(at);
                        frame[source] = services(at, at)[source].clone();
                        "partial"
                    };
                    report = service_report(&ctx, id, &frame, state, &report);
                    assert_eq!(report["events"], json!([]), "{source} à {at}");
                    assert!(report["memory"][&key].is_null(), "{source} à {at}");
                    assert_eq!(report["report"]["level"], "unknown");
                }
            }
        }
    }

    #[test]
    fn recovering_an_enrichment_cannot_backdate_a_dial_to_before_its_failure() {
        for (id, extra) in [("airvpn", "location"), ("dockhand", "docker_updates")] {
            let ctx = service_context(id, &["services", extra]);
            let mut report = service_outage(&ctx, id);
            let mut failed = services(1090, 1100);
            failed["observed"][extra] = Value::Null;
            failed["failures"][extra] = json!({"at":1100});
            report = service_report(&ctx, id, &failed, "partial", &report);
            let state = if id == "airvpn" { "partial" } else { "fresh" };
            for at in [1090, 1120, 1150, 1180] {
                report = service_report(&ctx, id, &services(at, 1119), state, &report);
                if at < 1180 {
                    assert_eq!(report["events"], json!([]), "{id} {at}");
                }
            }
            assert_eq!(report["events"][0]["kind"], "recovery");
            assert_eq!(report["events"][0]["at"], 1180);
        }
    }

    #[test]
    fn staggered_services_confirm_at_the_dial_time_and_ignore_enrichment_replays() {
        for (id, sources) in [
            ("airvpn", &["services", "airvpn", "location"][..]),
            ("dockhand", &["services", "docker_updates"][..]),
        ] {
            let ctx = service_context(id, sources);
            let mut report = service_outage(&ctx, id);
            for (at, extra) in [(1090, 1091), (1120, 1091), (1120, 1121), (1150, 1151)] {
                report = service_report(&ctx, id, &services(at, extra), "fresh", &report);
                if at < 1150 {
                    assert_eq!(report["events"], json!([]));
                    assert_eq!(report["memory"][format!("collect_{id}")]["started"], 1090);
                }
            }
            assert_eq!(report["events"][0]["kind"], "recovery");
            assert_eq!(report["events"][0]["at"], 1150);
            let replay = service_report(&ctx, id, &services(1150, 1181), "fresh", &report);
            assert_eq!(replay["events"], json!([]));
            assert_eq!(replay["report"]["recoveries"][0]["at"], 1150);
        }
    }

    #[test]
    fn services_only_recovers_while_public_coverage_remains_partial() {
        for id in ["airvpn", "dockhand"] {
            let ctx = service_context(id, &["services"]);
            let mut report = service_outage(&ctx, id);
            for at in [1090, 1120, 1150] {
                report = service_report(&ctx, id, &services(at, at), "partial", &report);
            }
            assert_eq!(report["events"][0]["kind"], "recovery");
            assert_eq!(report["events"][0]["at"], 1150);
            assert_eq!(report["report"]["level"], "unknown");
        }
    }

    #[test]
    fn incomplete_or_expired_active_enrichment_interrupts_the_confirmation() {
        let ctx = service_context("airvpn", &["services", "location"]);
        for reason in ["absent", "failed", "stale", "expired", "future"] {
            let mut report = service_outage(&ctx, "airvpn");
            for at in [1090, 1120, 1150] {
                let mut frame = services(at, at);
                if at == 1120 {
                    frame["observed"]["location"] = match reason {
                        "absent" => Value::Null,
                        "failed" => {
                            frame["failures"]["location"] = json!({"at":at});
                            Value::Null
                        }
                        "stale" => {
                            frame["stale"]["location"] = json!(at - 30);
                            Value::Null
                        }
                        "expired" => json!(at - 91),
                        _ => json!(at + 1),
                    };
                }
                report = service_report(&ctx, "airvpn", &frame, "partial", &report);
                assert_eq!(report["events"], json!([]), "{reason}");
            }
            for at in [1180, 1210] {
                report = service_report(&ctx, "airvpn", &services(at, at), "partial", &report);
            }
            assert_eq!(report["events"][0]["at"], 1210, "{reason}");
        }
    }

    #[test]
    fn active_enrichments_expire_at_their_own_cadence_despite_a_fresh_dial() {
        for (id, sources, key, period) in [
            (
                "airvpn",
                &["services", "airvpn", "location"][..],
                "airvpn",
                300,
            ),
            (
                "dockhand",
                &["services", "docker_updates"][..],
                "docker_updates",
                900,
            ),
        ] {
            let ctx = service_context(id, sources);
            for gap in [period + 60, period + 61] {
                let mut report = service_outage(&ctx, id);
                for at in [1090, 1120, 1150] {
                    let mut frame = services(at, at);
                    frame["observed"][key] = json!(1150 - gap);
                    report = service_report(&ctx, id, &frame, "fresh", &report);
                }
                assert_eq!(
                    report["events"].as_array().unwrap().len(),
                    usize::from(gap == period + 60),
                    "{id} {gap}"
                );
                if gap == period + 60 {
                    assert_eq!(report["report"]["validUntil"], 1151);
                }
            }
        }
    }

    #[test]
    fn smart_without_array_keeps_disk_health_independent() {
        for (smart, array, expected_array, expected_ok) in [
            ("FAILED", false, Some("unknown"), Some(false)),
            ("PASSED", false, Some("unknown"), Some(true)),
            ("UNKNOWN", false, None, None),
            ("", false, None, None),
            ("PASSED", true, Some("healthy"), Some(true)),
        ] {
            let at = 1200;
            let mut ctx = Context::mock(at, move |service, path| {
                assert_eq!(service, "beszel");
                assert!(path.contains("/smart_devices/"));
                let mut items = Vec::new();
                if !smart.is_empty() {
                    items.push(json!({"id":"disk","name":"sda","type":"sat","state":smart}));
                }
                if array {
                    items.push(json!({"id":"array","type":"mdraid","state":"PASSED",
                        "attributes":[{"n":"ArrayState","rs":"clean"}]}));
                }
                let total = items.len();
                Ok(
                    json!({"page":1,"perPage":100,"totalPages":usize::from(total > 0),
                    "totalItems":total,"items":items})
                    .to_string()
                    .into_bytes(),
                )
            });
            let mut settings =
                crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
            settings.modules = ["raid", "alerts"]
                .into_iter()
                .map(crate::settings::Module::new)
                .collect();
            settings.alertes.confirmation_s = 60;
            ctx.settings = Some(Arc::new(settings));
            ctx.active = Some(Arc::new(["raid".to_owned(), "alerts".to_owned()].into()));
            ctx.cache_put("system_sample", json!({"query":"test","stats":{}}), 20);
            ctx.cache_put("beszel_token", json!("test"), 20);

            let reading = crate::modules::raid::read(&ctx, "volumes").unwrap();
            let report = |stamp, previous: &Value| {
                let mut frame = reading.clone();
                frame["timestamp"] = json!(stamp);
                frame["observed"] = json!({"volumes":stamp,"raid":stamp});
                let mut public = crate::public::project(&ctx, &frame);
                public["status"] = statuses(&ctx, &frame, &Dates::new(), stamp);
                assert_eq!(public["raid"].as_str(), expected_array);
                assert_eq!(public["disks"][0]["ok"].as_bool(), expected_ok);
                assert!(public["disks"][0]["device"].is_null());
                if !array && expected_ok.is_some() {
                    assert_eq!(public["status"]["raid"]["state"], "partial");
                }
                crate::report::build(&public, ctx.settings.as_ref().unwrap(), previous)
            };
            let first = report(at, &Value::Null);
            let second = report(at + 60, &first);
            if expected_ok == Some(false) {
                assert_eq!(second["report"]["level"], "critical");
                assert_eq!(second["events"][0]["code"], "smart");
            } else {
                assert_eq!(second["events"], json!([]));
            }
        }
    }

    #[test]
    fn native_counters_expire_without_hiding_temperature() {
        let mut ctx = Context::network();
        ctx.appdata = Some(Default::default());
        ctx.active = Some(Arc::new(["cpu".to_owned(), "ram".to_owned()].into()));
        ctx.settings = Some(
            crate::appdata::validate(crate::settings::EXAMPLE.as_bytes())
                .unwrap()
                .into(),
        );
        ctx.inputs = Some(Arc::new(
            [("PORTAL_SMART_COUNT", Ok("0".to_owned()))].into(),
        ));
        let mut frame = json!({"timestamp":114,"observed":{"system":100},
            "system":{"_sampleAt":100,"cpu":90,"ram":97,"total":10,"used":9.7,"free":0.3,
            "temp":44,"temperatures":[[95,44]],"history":[[100,90,97]]}});
        let active = crate::public::project(&ctx, &frame);
        assert_eq!(active["system"]["cpu"], 90);
        for at in [json!(100), json!(116), Value::Null] {
            frame["timestamp"] = json!(115);
            frame["system"]["_sampleAt"] = at;
            let v = crate::public::project(&ctx, &frame);
            let sys = &v["system"];
            for key in ["cpu", "ram", "total", "free", "used", "_sampleAt"] {
                assert!(sys.get(key).is_none(), "{key}");
                assert!(sys["tones"].get(key).is_none());
            }
            assert_eq!(sys["history"], json!([[100, 90, 97]]));
            assert_eq!(sys["temp"], 44);
            assert_eq!(sys["tempUntil"], 185);
            assert!(matches!(
                coverage(&frame, "system", "cpu"),
                Coverage::Partial
            ));
            assert!(matches!(
                coverage(&frame, "system", "ram"),
                Coverage::Missing
            ));
        }
        assert_eq!(active["system"]["until"], 115);
        frame["system"] = json!({"temp":44,"temperatures":[[95,44]],"_tempAt":95});
        assert!(matches!(
            coverage(&frame, "system", "cpu"),
            Coverage::Partial
        ));
        assert!(matches!(
            coverage(&frame, "system", "ram"),
            Coverage::Missing
        ));
        frame["timestamp"] = json!(185);
        assert!(matches!(
            coverage(&frame, "system", "cpu"),
            Coverage::Missing
        ));
    }

    #[test]
    fn md_expires_independently_of_smart_and_space() {
        let mut ctx = Context::network();
        ctx.appdata = Some(Default::default());
        ctx.active = Some(Arc::new(["raid".to_owned()].into()));
        let mut frame = json!({"timestamp":144,"raidAt":100,"observed":{"volumes":141,"raid":141},"raid":"busy",
            "operation":{"action":"recover","percent":31},"disks":[{"slot":1,"state":"sync","ok":false,"smartAt":141}]});
        let success = |v: &Value| {
            scoped_attempts(
                &ctx,
                v,
                &[Attempt {
                    source: "volumes",
                    at: 144,
                    success: Some(141),
                }],
            )
            .into_iter()
            .find(|a| a.source == "volumes.raid")
            .unwrap()
            .success
        };
        let v = crate::public::project(&ctx, &frame);
        assert_eq!(v["raid"], "busy");
        assert_eq!(success(&frame), Some(100));
        assert_eq!(v["raidUntil"], 145);
        assert!(v.get("raidAt").is_none());
        for stamp in [json!(100), json!(146), Value::Null] {
            frame["timestamp"] = json!(145);
            frame["raidAt"] = stamp;
            let v = crate::public::project(&ctx, &frame);
            assert_eq!(v["raid"], "unknown");
            assert!(v.get("operation").is_none() && v.get("raidCount").is_none());
            assert_eq!(v["raidSmart"], false);
            assert!(matches!(
                coverage(&frame, "volumes", "raid"),
                Coverage::Partial
            ));
            assert_eq!(success(&frame), None);
            let input = report_input(&ctx, &frame, &v, Value::Null);
            assert_eq!(input["_smartAt"], 141);
            assert_eq!(input["disks"][0]["ok"], false);
        }
    }

    #[test]
    fn host_storage_does_not_inherit_the_timestamp_of_raid() {
        let ctx = Context::mock(176, |_, _| panic!("accès interdit"));
        let mut frame = json!({"timestamp":176,"observed":{"volumes":174},"raid":"healthy",
            "storage":{"_count":2,"_at":100,"data":{"free":0},"home":{"free":1}}});
        let sample = |f: &Value| {
            scoped_attempts(
                &ctx,
                f,
                &[Attempt {
                    source: "volumes",
                    at: 176,
                    success: Some(174),
                }],
            )
            .into_iter()
            .find(|a| a.source == "volumes.storage")
            .unwrap()
            .success
        };
        assert_eq!(sample(&frame), Some(100));
        frame["storage"]["home"] = Value::Null;
        assert!(matches!(
            coverage(&frame, "volumes", "storage"),
            Coverage::Partial
        ));
        assert_eq!(sample(&frame), None);
        frame["timestamp"] = json!(190);
        assert!(matches!(
            coverage(&frame, "volumes", "storage"),
            Coverage::Missing
        ));
        assert!(matches!(
            coverage(&frame, "volumes", "raid"),
            Coverage::Complete
        ));
    }

    #[test]
    fn a_valid_storage_report_is_not_proof_of_a_raid_reading() {
        let mut ctx = active();
        let settings = Arc::make_mut(ctx.settings.as_mut().unwrap());
        for id in ["raid", "storage", "cpu", "ram"] {
            settings.modules.push(crate::settings::Module::new(id));
        }
        let mut frame = json!({"observed":{"volumes":110,"system":110},
            "system":{"cpu":0,"ram":null},"storage":{"root":{"free":27}},"raid":null,"disks":[]});
        let mut dates = Dates::from([
            ("volumes", (Some(115), Some(110))),
            ("system", (Some(115), Some(110))),
            ("volumes.storage", (Some(115), Some(110))),
            ("system.cpu", (Some(115), Some(110))),
            ("volumes.raid", (Some(115), Some(65))),
            ("system.ram", (Some(115), None)),
        ]);
        let data = statuses(&ctx, &frame, &dates, 120);
        assert_eq!(
            data["storage"],
            json!({"state":"fresh","attempt":115,"lastSuccess":110})
        );
        assert_eq!(
            data["raid"],
            json!({"state":"unavailable","attempt":115,"lastSuccess":65})
        );
        assert_eq!(data["cpu"]["state"], "fresh");
        assert_eq!(
            data["ram"],
            json!({"state":"unavailable","attempt":115,"lastSuccess":null})
        );
        frame["raid"] = json!("healthy");
        dates.insert("volumes.raid", (Some(115), Some(110)));
        assert_eq!(
            statuses(&ctx, &frame, &dates, 120)["raid"],
            json!({"state":"fresh","attempt":115,"lastSuccess":110})
        );
        frame["raid"] = json!("unknown");
        assert_ne!(
            statuses(&ctx, &frame, &dates, 120)["raid"]["state"],
            "fresh"
        );
    }

    #[test]
    fn a_missing_member_does_not_replace_its_previous_success_in_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::offline();
        let mut state = State::open(dir.path(), true).unwrap();
        for (stamp, raid, last) in [
            (100, json!("healthy"), 100),
            (110, Value::Null, 100),
            (115, json!("unknown"), 100),
            (130, json!("busy"), 130),
        ] {
            let frame = json!({"timestamp":stamp, "observed":{"volumes":stamp},"storage":{"root":{"free":0}},"raid":raid});
            let attempts = scoped_attempts(
                &ctx,
                &frame,
                &[Attempt {
                    source: "volumes",
                    at: stamp,
                    success: Some(stamp),
                }],
            );
            state
                .checkpoint(b"valid", &frame, dir.path(), &attempts, &[])
                .unwrap();
            drop(state);
            state = State::open(dir.path(), true).unwrap();
            assert_eq!(state.last_attempt("volumes.raid").unwrap(), Some(stamp));
            assert_eq!(state.last_success("volumes.raid").unwrap(), Some(last));
            assert_eq!(state.last_success("volumes.storage").unwrap(), Some(stamp));
        }
    }

    #[test]
    fn restore_a_complete_raid_reading_before_separate_observations_existed() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = active();
        Arc::make_mut(ctx.settings.as_mut().unwrap())
            .modules
            .push(crate::settings::Module::new("raid"));
        let mut state = State::open(dir.path(), true).unwrap();
        let before = json!({"timestamp":100,"observed":{"volumes":100},"raid":"healthy"});
        state
            .checkpoint(
                b"valid",
                &before,
                dir.path(),
                &[Attempt {
                    source: "volumes",
                    at: 100,
                    success: Some(100),
                }],
                &[],
            )
            .unwrap();
        drop(state);
        let mut state = State::open(dir.path(), true).unwrap();
        let after = json!({"timestamp":110,"stale":{"volumes":100},"raid":"healthy","failures":{"volumes":{"at":110}}});
        let attempts = scoped_attempts(
            &ctx,
            &after,
            &[Attempt {
                source: "volumes",
                at: 110,
                success: None,
            }],
        );
        state
            .checkpoint(b"valid", &after, dir.path(), &attempts, &[])
            .unwrap();
        drop(state);
        let state = State::open(dir.path(), true).unwrap();
        let dates = Dates::from([(
            "volumes.raid",
            (
                state.last_attempt("volumes.raid").unwrap(),
                state.last_success("volumes.raid").unwrap(),
            ),
        )]);
        assert_eq!(
            statuses(&ctx, &after, &dates, 110)["raid"],
            json!({"state":"stale","attempt":110,"lastSuccess":100})
        );
        assert_eq!(state.last_success("volumes.raid").unwrap(), Some(100));
        assert_eq!(state.last_success("volumes.storage").unwrap(), None);
        let pending = Dates::from([
            ("volumes", (Some(100), Some(100))),
            ("volumes.raid", (None, None)),
        ]);
        assert_eq!(
            statuses(&ctx, &after, &pending, 110)["raid"]["lastSuccess"],
            100
        );
        let absent = json!({"timestamp":110,"observed":{"volumes":100},"raid":null});
        assert_eq!(
            statuses(&ctx, &absent, &pending, 110)["raid"]["lastSuccess"],
            Value::Null
        );
    }

    #[test]
    fn one_stale_or_restricted_gallery_cannot_age_its_neighbors() {
        let ctx = active();
        let sample = json!({"observed":{"bookorbit":110},"stale":{"additions":55},
            "gallerySamples":{"additions":110,"bookorbit":110},
            "additions":{"limitedGroups":["Albums"]},
            "galleryStatus":{"BD":{"at":110},"Comics":{"at":42,"expired":true},
                "Films":{"at":110},"Séries":{"at":55,"stale":true},"Albums":{"at":110}}});
        let dates = Dates::from([
            ("additions", (Some(115), Some(110))),
            ("bookorbit", (Some(115), Some(110))),
        ]);
        let result = statuses(&ctx, &sample, &dates, 120);
        assert_eq!(result["radarr"]["state"], "fresh");
        assert_eq!(
            result["sonarr"],
            json!({"state":"stale","attempt":115,"lastSuccess":55})
        );
        assert_eq!(result["bookorbit"]["state"], "partial");
        assert_eq!(result["deemix"]["state"], "partial");
        let mut partial = sample;
        partial["galleryStatus"]
            .as_object_mut()
            .unwrap()
            .remove("Comics");
        assert_eq!(
            statuses(&ctx, &partial, &dates, 120)["bookorbit"]["state"],
            "partial"
        );
        partial["galleryStatus"]["BD"] = json!({"at":45,"expired":true});
        assert_eq!(
            statuses(&ctx, &partial, &dates, 120)["bookorbit"]["state"],
            "unavailable"
        );
    }

    #[test]
    fn missing_provider_does_not_invent_complete_coverage_or_success() {
        let mut ctx = active();
        ctx.owners = Some(Arc::new(
            [
                ("services", "airvpn"),
                ("services", "dockhand"),
                ("bookorbit", "additions"),
            ]
            .into(),
        ));
        let mut frame = json!({"observed":{"services":80},"vpn":"unknown","maintenance":{"total":3,"running":null}});
        let dates = Dates::from([("services", (Some(100), Some(80)))]);
        let result = statuses(&ctx, &frame, &dates, 111);
        assert_eq!(result["airvpn"]["state"], "partial");
        assert_eq!(result["dockhand"]["state"], "partial");
        assert_eq!(result["radarr"]["state"], "unconfigured");
        assert_eq!(
            result["bookorbit"],
            json!({"state":"waiting","attempt":null,"lastSuccess":null})
        );
        frame["observed"] = json!({});
        frame["failures"] = json!({"bookorbit":{"reason":"timeout"}});
        assert_eq!(
            statuses(&ctx, &frame, &dates, 111)["bookorbit"]["state"],
            "unavailable"
        );
    }
}

#[test]
fn monitoring_smart_alert_uses_the_date_of_the_disk_that_actually_failed() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Context::network();
    ctx.appdata = Some(dir.path().into());
    ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
    let mut frame = json!({"timestamp":5000,"observed":{"raid":5000},"raid":"unknown",
        "disks":[{"slot":1,"state":"sync","ok":true,"smartAt":4980},
                 {"slot":2,"state":"sync","ok":false,"smartAt":4500},
                 {"slot":3,"state":"sync","ok":false,"smartAt":1}]});
    for _ in 0..2 {
        let public = crate::public::project(&ctx, &frame);
        assert_eq!(public["raidSmart"], false);
        let facts = report_input(&ctx, &frame, &public, Value::Null);
        assert_eq!(facts["_smartAt"], 4500);
        assert!(
            facts["disks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["slot"] == 3)
                .unwrap()["ok"]
                .is_null()
        );
        frame["disks"].as_array_mut().unwrap().reverse();
    }
    frame["disks"][1]["ok"] = json!(true);
    frame["disks"][2]["ok"] = json!(true);
    frame["disks"][2]["smartAt"] = Value::Null;
    let public = crate::public::project(&ctx, &frame);
    assert!(public["raidSmart"].is_null());
    let facts = report_input(&ctx, &frame, &public, Value::Null);
    assert!(facts["disks"][2]["ok"].is_null());
    frame["disks"][2]["smartAt"] = json!(4600);
    let public = crate::public::project(&ctx, &frame);
    assert_eq!(public["raidSmart"], true);
    let facts = report_input(&ctx, &frame, &public, Value::Null);
    assert_eq!(facts["_smartAt"], 4500);
}

#[test]
fn monitoring_smart_deadline_belongs_to_the_verdict_not_the_array() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Context::network();
    ctx.appdata = Some(dir.path().into());
    ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
    let old = 5000 - crate::smart_wire::MAX_AGE + 1;
    let mut frame = json!({"timestamp":5000,"observed":{"raid":5000},"raid":"healthy",
        "disks":[{"slot":1,"state":"sync","ok":true,"smartAt":old,"label":"private"},
                 {"slot":2,"state":"sync","ok":true,"smartAt":4999}]});
    let view = |sample: &Value| crate::public::project(&ctx, sample);
    let pass = view(&frame);
    assert_eq!(pass["raidSmart"], true);
    assert_eq!(pass["raidSmartUntil"], 5001);
    assert!(pass.get("disks").is_none());
    assert!(!pass.to_string().contains("private"));
    frame["timestamp"] = json!(5001);
    let stale = view(&frame);
    assert!(stale["raidSmart"].is_null());
    assert!(stale.get("raidSmartUntil").is_none());
    frame["timestamp"] = json!(5000);
    frame["raid"] = json!("unknown");
    frame["disks"][0]["ok"] = json!(false);
    frame["disks"][1]["ok"] = json!(false);
    frame["disks"][1]["smartAt"] = json!(old + 2);
    for _ in 0..2 {
        let failure = view(&frame);
        assert_eq!(failure["raidSmart"], false);
        assert_eq!(failure["raidSmartUntil"], 5003);
        assert_eq!(
            report_input(&ctx, &frame, &failure, Value::Null)["_smartAt"],
            old + 2
        );
        frame["disks"].as_array_mut().unwrap().reverse();
    }
    frame["disks"][0]["ok"] = Value::Null;
    frame["disks"][1]["ok"] = json!(true);
    let incomplete = view(&frame);
    assert!(incomplete["raidSmart"].is_null());
    assert!(incomplete.get("raidSmartUntil").is_none());
}

#[test]
fn monitoring_fresh_smart_facts_remain_private_and_independent() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Context::network();
    ctx.appdata = Some(dir.path().into());
    ctx.active = Some(std::sync::Arc::new(["raid".to_owned()].into()));
    let mut frame = json!({"timestamp":100,"observed":{"raid":100},
        "raid":"unknown","disks":[{"slot":1,"state":"sync","ok":false,"smartAt":97,"device":"private","label":"private","temp":45}]});
    let public = crate::public::project(&ctx, &frame);
    assert!(public.get("disks").is_none());
    assert_eq!(public["raidSmart"], false);
    assert!(!public.to_string().contains("private"));
    let mut next = frame.clone();
    next["raid"] = json!("healthy");
    next["disks"][0]["ok"] = json!(true);
    assert_eq!(crate::public::project(&ctx, &next)["raidSmart"], true);
    next["disks"][0]["ok"] = Value::Null;
    assert!(crate::public::project(&ctx, &next)["raidSmart"].is_null());
    let facts = report_input(&ctx, &frame, &public, Value::Null);
    assert_eq!(
        facts["disks"][0],
        json!({"state":"sync","slot":1,"ok":false})
    );
    frame["stale"] = json!({"raid":100});
    let stale = crate::public::project(&ctx, &frame);
    assert!(stale["raidSmart"].is_null());
    assert!(
        report_input(&ctx, &frame, &stale, Value::Null)
            .get("disks")
            .is_none()
    );
    ctx.active = Some(std::sync::Arc::default());
    assert!(
        crate::public::project(&ctx, &frame)
            .get("raidSmart")
            .is_none()
    );
    assert!(
        report_input(&ctx, &frame, &public, Value::Null)
            .get("disks")
            .is_none()
    );
}

#[test]
fn public_notice_requires_a_current_matching_report_and_keeps_only_the_signal() {
    let now = 500;
    let report = json!({"level":"critical","updatedAt":now,"validUntil":now+180,"recoveries":[{}]});
    for kind in ["critical", "recovery"] {
        let valid = json!({"kind":kind,"at":now-89,"channel":"privé","recipient":"privé"});
        assert_eq!(
            public_notice(&valid, &report, now),
            Some(json!({"kind":kind,"at":now-89}))
        );
        for at in [0, now - 90, now + 1] {
            assert!(public_notice(&json!({"kind":kind,"at":at}), &report, now).is_none());
        }
        let mut unrelated = report.clone();
        unrelated["level"] = json!("warning");
        unrelated["recoveries"] = json!([]);
        assert!(public_notice(&valid, &unrelated, now).is_none());
        for (field, at) in [
            ("updatedAt", now - 1),
            ("updatedAt", now + 1),
            ("validUntil", now),
            ("validUntil", now + 181),
        ] {
            let mut expired = report.clone();
            expired[field] = json!(at);
            assert!(
                public_notice(&valid, &expired, now).is_none(),
                "{field} {at}"
            );
        }
    }
    for kind in ["balance", "warning", "budget", "quota"] {
        assert!(public_notice(&json!({"kind":kind,"at":now}), &report, now).is_none());
    }
}
