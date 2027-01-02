use crate::{
    Context, Result,
    catalog::{Catalog, Plan, Task},
    files::Output,
    modules::{export, releases},
    origins,
    runtime::Runtime,
    state::Attempt,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct Job {
    task: Task,
    due: Instant,
    last_start: Option<(Instant, i64)>,
    completed: Option<(i64, Option<i64>)>,
    generation: Arc<AtomicBool>,
    good: Option<(i64, Value)>,
    needs_prepare: bool,
    restored: bool,
    error: Option<(i64, &'static str)>,
    journal: crate::journal::Collection,
}
fn next_due(key: &str, start: (Instant, i64), now: i64, interval: u64, failed: bool) -> Instant {
    let delay = if failed {
        interval.min(60)
    } else {
        export::delay(key, start.1, now, interval)
    };
    start.0 + Duration::from_secs(delay)
}
type Reading = (i64, Result<Value>, Option<releases::Denials>);
struct Worker {
    handle: JoinHandle<Reading>,
    generation: Arc<AtomicBool>,
    start: Instant,
    started_at: i64,
}

// Réveiller l'ordonnanceur même si le connecteur se termine par une panique.
struct Completion(Sender<&'static str>, &'static str);
impl Drop for Completion {
    fn drop(&mut self) {
        let _ = self.0.send(self.1);
    }
}

pub(crate) const CORE_FILES: &[&str] = &[
    "index.html",
    "icons/next.svg",
    "icons/vpn-map.svg",
    "portal/accueil.js",
    "portal/artwork.js",
    "portal/backdrop.css",
    "portal/backdrop.js",
    "portal/boitier-bluray.webp",
    "portal/boitier-cd.webp",
    "portal/boitier-dvd.webp",
    "portal/boitier-livre.webp",
    "portal/cache.js",
    "portal/cadrans.js",
    "portal/carbone.png",
    "portal/carousel.css",
    "portal/carousel.js",
    "portal/catalog.js",
    "portal/circuit.js",
    "portal/complications.js",
    "portal/components.css",
    "portal/components.js",
    "portal/core.js",
    "portal/details.js",
    "portal/grid.css",
    "portal/grid.js",
    "portal/grille.js",
    "portal/identite.js",
    "portal/indicators.js",
    "portal/layout.js",
    "portal/lumiere.js",
    "portal/media.js",
    "portal/menu.js",
    "portal/metal-brosse.png",
    "portal/metal-texture.png",
    "portal/modules.js",
    "portal/natifs.js",
    "portal/navigation.js",
    "portal/onde.js",
    "portal/panels.css",
    "portal/placement.js",
    "portal/preferences.js",
    "portal/radial.js",
    "portal/reglages.css",
    "portal/reglages.js",
    "portal/relief-bleu.png",
    "portal/relief-jaune.png",
    "portal/relief-rouge.png",
    "portal/relief-vert.png",
    "portal/roue.svg",
    "portal/swipe.js",
    "portal/synthese.js",
    "portal/ui.js",
    "portal/verticale.js",
];

pub struct Engine {
    ctx: Context,
    catalog: Catalog,
    out: Output,
    jobs: BTreeMap<&'static str, Job>,
    workers: BTreeMap<&'static str, Worker>,
    notify: Sender<&'static str>,
    finished: Receiver<&'static str>,
    previous: Value,
    assets: export::Assets,
    denied_posters: [bool; 2],
    monitoring: Option<crate::monitoring::Recorder>,
    runtime: Option<Runtime>,
    portal: Option<crate::appdata::server::Service>,
    dirty: bool,
}

impl Engine {
    pub fn install(&mut self, site: &Path) -> Result<()> {
        crate::files::directory(&self.out.root.join("icons"))?;
        for folder in ["icons", "portal"] {
            if !site
                .join(folder)
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir())
            {
                return Err("site");
            }
        }
        for &file in CORE_FILES {
            let mut data = crate::files::read(&site.join(file), 4 * 1024 * 1024)?;
            if file == "index.html" {
                data = String::from_utf8(data)
                    .map_err(|_| "invalid")?
                    .replace(
                        "data-zone=\"Europe/Paris\"",
                        &format!(
                            "data-zone=\"{}\"",
                            crate::config::timezone().iana_name().unwrap_or("UTC")
                        ),
                    )
                    .into_bytes();
            }
            self.out.write(file, &data)?;
        }
        Ok(())
    }
    pub fn open(mut ctx: Context, dir: &Path) -> Result<Self> {
        let mut out = Output::open(dir, ctx.simulated())?;
        out.remove(".progress")?;
        let (notify, finished) = mpsc::channel();
        ctx.output = dir.to_path_buf();
        let previous = ctx
            .previous("cadrans.json")
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        Ok(Self {
            ctx,
            out,
            catalog: Catalog::default(),
            jobs: BTreeMap::new(),
            workers: BTreeMap::new(),
            notify,
            finished,
            previous,
            assets: export::Assets::default(),
            denied_posters: [false; 2],
            monitoring: None,
            runtime: None,
            portal: None,
            dirty: true,
        })
    }
    pub fn managed(ctx: Context, dir: &Path, root: &Path) -> Result<Self> {
        crate::runtime::disjoint(dir, root)?;
        let mut engine = Self::open(ctx, dir)?;
        let (runtime, previous) = Runtime::open(&mut engine.ctx, &mut engine.out, root)?;
        if engine.ctx.monitoring() {
            engine.monitoring = engine
                .ctx
                .appdata
                .as_deref()
                .map(crate::monitoring::Recorder::start);
        }
        engine.previous = previous;
        engine.runtime = Some(runtime);
        Ok(engine)
    }
    pub fn scan(&mut self, root: &Path) -> Result<()> {
        self.scan_with(root, origins::capture)
    }

    fn scan_with(
        &mut self,
        root: &Path,
        capture: impl FnOnce(&Context) -> origins::Inputs,
    ) -> Result<()> {
        if let Some(portal) = &mut self.portal {
            self.dirty |= portal.begin()?;
        }
        let old_inputs = self.ctx.inputs.clone();
        let mut access_changed = false;
        if let Some(rt) = self.runtime.as_mut() {
            if rt.config.reload() {
                self.ctx.settings = Some(rt.config.settings.clone());
                self.catalog.invalidate();
                rt.mark_changed();
                self.dirty = true;
                access_changed = true;
            }
            let inputs = capture(&self.ctx);
            if self.ctx.inputs.as_deref() != Some(&inputs) {
                self.ctx.inputs = Some(Arc::new(inputs));
                access_changed = true;
            }
        }
        if let Some(portal) = &mut self.portal
            && portal.scan(&mut self.ctx, root.parent().ok_or("site")?)?
        {
            self.catalog.invalidate();
            self.dirty = true;
        }
        let old = self.ctx.active.clone();
        let owners = self.ctx.owners.clone();
        let old_providers = self.ctx.poster_scope.clone();
        let plan = self.catalog.scan(root, &mut self.ctx, &mut self.out)?;
        if old != self.ctx.active {
            self.dirty = true;
        }
        let mut revoked = origins::Changes::new();
        if let Some(rt) = self.runtime.as_mut()
            && (access_changed
                || old != self.ctx.active
                || owners != self.ctx.owners
                || old_providers != self.ctx.poster_scope)
        {
            revoked = rt.authorize(&self.ctx, &plan, &mut self.previous)?;
            if revoked.contains("services")
                || revoked.contains("services.dockhand")
                || origins::container_probe(old_inputs.as_deref())
                    != origins::container_probe(self.ctx.inputs.as_deref())
            {
                self.ctx.cache.invalidate("monitoring.live.services");
                if let Some(r) = &mut self.monitoring {
                    r.reset_source("services");
                }
            }
            if !revoked.is_empty() {
                if revoked.iter().any(|key| key.starts_with("volumes")) {
                    self.ctx.cache.invalidate("monitoring.live.volumes");
                    self.ctx.cache.invalidate("monitoring.io.");
                    if let Some(recorder) = &mut self.monitoring {
                        recorder.reset_source("volumes");
                    }
                }
                if revoked.iter().any(|key| key.starts_with("system")) {
                    self.ctx.cache.invalidate("monitoring.live.system");
                    if let Some(recorder) = &mut self.monitoring {
                        recorder.reset_source("system");
                    }
                }
                for &key in &revoked {
                    if let Some(job) = self.jobs.remove(key) {
                        job.generation.store(false, Ordering::Release);
                        self.assets.prune(key, &self.ctx, false);
                        export::release(&self.ctx, key, &plan);
                    }
                }
                origins::invalidate(&self.ctx, &revoked, old_inputs.as_deref());
                self.out
                    .write("cadrans.json", self.previous.to_string().as_bytes())?;
                self.dirty = true;
            }
        }
        for (i, app) in releases::PROVIDERS.iter().enumerate() {
            if !plan.contains_key("releases") || !self.ctx.poster_available(app) {
                self.denied_posters[i] = false;
            } else if old.is_none() {
                self.denied_posters[i] = self.previous["_deniedPosters"][i] == true;
            }
        }
        // La colonne voisine peut avoir une preuve valide dans le même relevé.
        let retained = (!revoked.is_empty()).then(|| origins::retained(&self.ctx, &revoked));
        self.configure(
            plan,
            old.as_deref(),
            old_providers.as_deref(),
            retained.as_ref(),
        );
        let prior = retained.as_ref().unwrap_or(&self.ctx);
        export::restrict_system(prior, &mut self.out, &mut self.previous)?;
        if old.is_none() {
            for (&key, job) in &mut self.jobs {
                if revoked.contains(key) {
                    continue;
                }
                job.good = self.assets.restore(prior, key, &self.previous);
                job.restored = job.good.is_some();
            }
        }
        Ok(())
    }
    fn configure(
        &mut self,
        plan: Plan,
        old: Option<&std::collections::BTreeSet<String>>,
        old_providers: Option<&std::collections::BTreeSet<String>>,
        retained: Option<&Context>,
    ) {
        let providers_changed = old_providers != self.ctx.poster_scope.as_deref();
        let prior = retained.unwrap_or(&self.ctx);
        self.jobs.retain(|key, job| {
            let keep = plan
                .get(key)
                .is_some_and(|t| !t.owners.is_disjoint(&job.task.owners));
            let rotated = job
                .task
                .owners
                .iter()
                .any(|&id| self.ctx.owns(key, id) && !prior.owns(key, id));
            let changed = rotated
                || (providers_changed && matches!(*key, "releases" | "requests"))
                || old.is_some_and(|ids| export::affected(key, ids, &self.ctx))
                || plan
                    .get(key)
                    .is_some_and(|task| task.owners != job.task.owners);
            if changed || !keep {
                self.assets.prune(key, &self.ctx, keep);
            }
            if keep && changed {
                job.generation.store(false, Ordering::Release);
                export::release(&self.ctx, key, &plan);
                job.generation = Arc::new(AtomicBool::new(true));
                if let Some((_, fields)) = job.good.as_mut()
                    && !export::retain_fields(key, prior, fields)
                {
                    job.good = None;
                    job.needs_prepare = false;
                }
                // Une projection encore complète garde son échéance et sa fraîcheur.
                if rotated
                    || job.good.is_none()
                    || plan
                        .get(key)
                        .is_some_and(|task| !task.owners.is_subset(&job.task.owners))
                    || !old.is_some_and(|ids| export::projection_only(key, ids, &self.ctx))
                {
                    job.last_start = None;
                    job.completed = None;
                    job.due = Instant::now();
                    job.error = None;
                    job.restored = job.good.is_some();
                }
                self.dirty = true;
            }
            if !keep {
                job.generation.store(false, Ordering::Release);
                export::release(&self.ctx, key, &plan);
                self.dirty = true;
            }
            keep
        });
        if providers_changed && let Some(old_providers) = old_providers {
            export::release_posters(&self.ctx, old_providers);
        }
        for (key, task) in plan {
            if let Some(job) = self.jobs.get_mut(key) {
                if job.task.interval != task.interval
                    && let Some(start) = job.last_start
                {
                    job.due = next_due(
                        key,
                        start,
                        self.ctx.now(),
                        task.interval,
                        job.error.is_some(),
                    );
                }
                job.task = task;
            } else {
                self.jobs.insert(
                    key,
                    Job {
                        task,
                        due: Instant::now(),
                        last_start: None,
                        completed: None,
                        generation: Arc::new(AtomicBool::new(true)),
                        good: None,
                        needs_prepare: false,
                        restored: false,
                        error: None,
                        journal: crate::journal::Collection::default(),
                    },
                );
                self.dirty = true;
            }
        }
    }
    pub fn poll(&mut self) -> Result<()> {
        self.tick(Instant::now(), None)
    }
    fn tick(&mut self, cutoff: Instant, first: Option<&'static str>) -> Result<()> {
        for key in first.into_iter().chain(self.finished.try_iter()) {
            let w = self.workers.remove(key).ok_or("worker")?;
            let (stamp, result, calendar) = w
                .handle
                .join()
                .unwrap_or_else(|_| (self.ctx.now(), Err("invalid"), None));
            let Some(job) = self.jobs.get_mut(key) else {
                continue;
            };
            if !Arc::ptr_eq(&job.generation, &w.generation) {
                continue;
            }
            if let Some(checks) = calendar {
                for (prior, check) in self.denied_posters.iter_mut().zip(checks) {
                    if let Some(denied) = check {
                        *prior = denied;
                    }
                }
            }
            if matches!(key, "requests" | "releases") {
                // Une réponse Seerr en vol peut avoir rempli le cache après le refus.
                for (i, app) in releases::PROVIDERS.iter().enumerate() {
                    if self.denied_posters[i] {
                        self.ctx.cache.invalidate(&format!("media_poster:{app}:"));
                    }
                }
            }
            let start = (w.start, w.started_at);
            job.last_start = Some(start);
            let now = self.ctx.now();
            let mut invalidated: &[&str] = &[];
            let resuming = job.restored && job.error.is_none();
            match result {
                Ok(mut value) if value.is_object() => {
                    if export::delay(key, w.started_at, now, job.task.interval) == 0 {
                        // Le refus d’accès reste valable au changement de jour.
                        if key == "additions"
                            && let Some(revoked) = value[key]["revokedGroups"]
                                .as_array()
                                .filter(|v| !v.is_empty())
                            && let Some((_, fields)) = job.good.as_mut()
                        {
                            if !self
                                .assets
                                .revoke_plex_groups(revoked, fields, &mut self.previous)
                            {
                                job.good = None;
                                job.needs_prepare = false;
                                job.restored = false;
                            }
                            self.dirty = true;
                        }
                        // Le résultat appartient à la veille. Reprendre sans le publier.
                        job.due = Instant::now();
                        continue;
                    }
                    // L'enrichissement peut durer plusieurs secondes après la mesure.
                    let observed_at = value
                        .as_object_mut()
                        .and_then(|fields| fields.remove("_observed_at"))
                        .and_then(|at| at.as_i64())
                        .filter(|at| {
                            // Le cache authentifié de la Sonde précède normalement le lecteur.
                            let floor = if self.monitoring.is_some()
                                && matches!(key, "system" | "volumes")
                            {
                                stamp.saturating_sub(crate::smart_wire::HOST_AGE - 1).max(1)
                            } else {
                                w.started_at
                            };
                            (floor..=stamp).contains(at)
                        })
                        .unwrap_or(stamp);
                    if let Some(recorder) = &mut self.monitoring
                        && matches!(key, "system" | "volumes" | "services")
                    {
                        recorder.observe(
                            &self.ctx,
                            key,
                            &mut value,
                            observed_at,
                            job.task.interval,
                        );
                    }
                    let gap = job.restored
                        || job.error.is_some()
                        || job
                            .good
                            .as_ref()
                            .is_some_and(|(at, _)| stamp - *at > job.task.interval as i64 + 60);
                    invalidated =
                        export::invalidated_by(key, job.good.as_ref().map(|(_, v)| v), &value, gap);
                    job.needs_prepare = true;
                    job.error = None;
                    job.restored = false;
                    job.completed = Some((stamp, Some(observed_at)));
                    job.good = Some((observed_at, value));
                }
                failure => {
                    if self.monitoring.is_some()
                        && (matches!(key, "system" | "volumes")
                            || key == "services" && !self.ctx.sonde_docker())
                    {
                        self.ctx.cache.invalidate(&format!("monitoring.live.{key}"));
                    }
                    if matches!(failure, Err("auth"))
                        || (key == "bookorbit"
                            && matches!(
                                failure,
                                Err("BookOrbit library missing" | "BookOrbit library mismatch")
                            ))
                    {
                        // Une indisponibilité transitoire et la perte d’une
                        // autorisation n’ont pas la même politique de reprise.
                        job.good = None;
                        job.restored = false;
                        job.needs_prepare = false;
                        self.assets.prune(key, &self.ctx, false);
                        match key {
                            "bookorbit" => {
                                self.ctx.cache.invalidate("bookorbit_");
                                crate::runtime::clear_books(&mut self.previous);
                            }
                            "additions" => {
                                self.ctx.cache.invalidate("plex_sections:");
                                self.ctx.cache.invalidate("media_plex:");
                            }
                            "plex" => self.ctx.cache.invalidate("media_plex:"),
                            "requests" => self.ctx.cache.invalidate("seerr_"),
                            "dsm" => self.ctx.cache.invalidate("dsm_"),
                            "system" | "volumes" => self.ctx.cache.invalidate("system_sample"),
                            _ => (),
                        }
                    }
                    job.completed = Some((stamp, None));
                    job.error = Some((
                        stamp,
                        match failure.err() {
                            Some(
                                s @ ("http" | "connection" | "timeout" | "catalog" | "unavailable"),
                            ) => s,
                            Some("auth") => "http",
                            Some("BookOrbit library missing" | "BookOrbit library mismatch") => {
                                "catalog"
                            }
                            _ => "invalid",
                        },
                    ));
                }
            };
            let fields = job.good.as_ref().map(|(_, fields)| fields);
            job.journal.record_result(
                key,
                w.start.elapsed(),
                job.error.map(|(_, reason)| reason),
                fields,
                job.error.is_none()
                    && fields.is_some_and(|value| {
                        crate::runtime::incomplete(key, &job.task.owners, value)
                    }),
            );
            job.due = next_due(key, start, now, job.task.interval, job.error.is_some())
                .max(Instant::now() + Duration::from_millis(250));
            for &source in invalidated {
                if let Some(dependent) = self.jobs.get_mut(source) {
                    if resuming {
                        // Au démarrage, seule la valeur héritée est antérieure à la coupure.
                        // La première collecte locale peut avoir déjà terminé ou être en vol.
                        if dependent.last_start.is_some() && !dependent.restored {
                            continue;
                        }
                        if self.workers.contains_key(source) {
                            dependent.good = None;
                            continue;
                        }
                    }
                    dependent.generation.store(false, Ordering::Release);
                    dependent.generation = Arc::new(AtomicBool::new(true));
                    dependent.good = None;
                    // Une requête annulée reste soumise à la cadence de sa source.
                    if let Some(worker) = self.workers.get(source) {
                        dependent.due = worker.start + Duration::from_secs(dependent.task.interval);
                        dependent.last_start = Some((worker.start, worker.started_at));
                    }
                }
            }
            self.dirty = true;
        }
        let mut slots = 6usize.saturating_sub(self.workers.len());
        if let Some(recorder) = &mut self.monitoring {
            recorder.maintain(self.ctx.now());
            if recorder.poll_containers(&self.ctx, cutoff, slots > 0) {
                slots = slots.saturating_sub(1);
            }
        }
        let mut due: Vec<_> = self
            .jobs
            .iter()
            .filter(|(k, job)| job.due <= cutoff && !self.workers.contains_key(*k))
            .collect();
        due.sort_by_key(|(_, job)| job.due);
        for (&key, job) in due.into_iter().take(slots) {
            let mut ctx = self.ctx.budget(60);
            if key == "requests"
                && !self.workers.contains_key("releases")
                && self
                    .jobs
                    .get("releases")
                    .is_some_and(|job| job.due > cutoff)
                && let Some(scope) = &mut ctx.poster_scope
            {
                // Entre deux vérifications du calendrier, éviter les lectures refusées.
                for (i, app) in releases::PROVIDERS.iter().enumerate() {
                    if self.denied_posters[i] {
                        Arc::make_mut(scope).remove(*app);
                    }
                }
            }
            ctx.alive = Some(job.generation.clone());
            let reader = job.task.read;
            let start = Instant::now();
            let started_at = ctx.now();
            let notify = self.notify.clone();
            let handle = thread::Builder::new()
                .name(key.into())
                .spawn(move || {
                    let _completion = Completion(notify, key);
                    let value = reader(&ctx, key);
                    (ctx.now(), value, ctx.calendar_denials.into_inner())
                })
                .map_err(|_| "worker")?;
            self.workers.insert(
                key,
                Worker {
                    handle,
                    generation: job.generation.clone(),
                    start,
                    started_at,
                },
            );
        }
        Ok(())
    }
    pub fn publish(&mut self) -> Result<&Value> {
        self.publish_cycle(false)
    }

    fn publish_cycle(&mut self, continuous: bool) -> Result<&Value> {
        let now = self.ctx.now();
        let mut data =
            json!({"timestamp":now,"failures":{},"observed":{},"stale":{},"versions":{}});
        if self.denied_posters.contains(&true) {
            data["_deniedPosters"] = json!(self.denied_posters);
        }
        for (&key, job) in &mut self.jobs {
            let error = job.error.or_else(|| {
                let at = job.good.as_ref()?.0 + job.task.interval as i64 + 60;
                (now > at).then_some((at, "timeout"))
            });
            if let Some((at, reason)) = error {
                data["failures"][key] = json!({"source":key,"reason":reason,"at":at})
            }
            let Some((stamp, fields)) = &mut job.good else {
                continue;
            };
            let expired = *stamp > now || now - *stamp >= 3600;
            if expired || (key == "releases" && crate::date(*stamp)? != crate::date(now)?) {
                // Une fiche supprimée ne peut plus être référencée après retour de l’horloge.
                job.good = None;
                job.needs_prepare = false;
                // À minuit le nouveau calendrier peut simplement être en attente.
                job.error = error.or(expired.then_some((now, "unavailable")));
                continue;
            }
            // Conserver l'ancienne fiche pendant tout le délai de regroupement.
            let readable = if key == "requests"
                && self.denied_posters.contains(&true)
                && (job.needs_prepare || self.previous["_deniedPosters"] != data["_deniedPosters"])
            {
                let filtered = export::restrict_posters(&self.ctx, fields, self.denied_posters);
                job.needs_prepare = filtered == Some(true);
                filtered.is_some()
            } else {
                true
            };
            if job.needs_prepare {
                export::prepare(&mut self.assets, &mut self.out, key, fields)?;
                job.needs_prepare = false;
            } else if !readable || !export::intact(&mut self.out, key, fields) {
                job.good = None;
                job.restored = false;
                job.error = Some((now, "invalid"));
                data["failures"][key] = json!({"source":key,"at":now,"reason":"invalid"});
                if error.is_none() {
                    job.due = Instant::now();
                }
                continue;
            }
            let section = if error.is_some() || job.restored {
                "stale"
            } else {
                "observed"
            };
            data[section][key] = json!(*stamp);
            for (field, v) in fields.as_object().ok_or("invalid")? {
                if field == "_revision" {
                    data["versions"][key] = v.clone();
                    continue;
                }
                if field.starts_with('_')
                    || matches!(
                        field.as_str(),
                        "observed" | "failures" | "versions" | "timestamp" | "stale" | "incidents"
                    )
                {
                    continue;
                }
                data[section][field] = json!(*stamp);
                data[field] = v.clone();
            }
        }
        let active = |k: &str| self.jobs.contains_key(k);
        export::finish(
            &mut self.assets,
            &self.ctx,
            &mut self.out,
            &mut data,
            &self.previous,
            active,
        )?;
        if let Some(runtime) = self.runtime.as_mut() {
            let attempts: Vec<_> = self
                .jobs
                .iter_mut()
                .map(|(&source, job)| {
                    let (at, success) = job.completed.take().unwrap_or((0, None));
                    Attempt {
                        source,
                        at,
                        success,
                    }
                })
                .collect();
            runtime.publish(
                &self.ctx,
                &self.catalog,
                &mut data,
                &self.previous,
                &attempts,
                continuous,
            )?;
        }
        // Le rapport a lu l'état Internet. La sortie historique et la
        // démonstration autonome ne conservent que les chiffres du cadran.
        if let Some(router) = data.get("freebox") {
            data["freebox"] = crate::public::freebox(router, data["observed"]["freebox"].is_i64());
        }
        self.out
            .write("cadrans.json", data.to_string().as_bytes())?;
        self.previous = data;
        self.dirty = false;
        Ok(&self.previous)
    }
    pub fn once(&mut self, modules: &Path) -> Result<&Value> {
        self.scan(modules)?;
        let cutoff = Instant::now();
        self.tick(cutoff, None)?;
        while !self.workers.is_empty() {
            let key = self.finished.recv().map_err(|_| "worker")?;
            self.tick(cutoff, Some(key))?;
        }
        self.publish()
    }
    // Une tentative terminée, même en erreur HTTP, renouvelle son échéance.
    // Six lecteurs, dix-sept sources et un budget individuel de 60 secondes.
    fn progressing(&self, now: Instant) -> bool {
        let grace = Duration::from_secs(75);
        let waves = (self.jobs.len() as u32).div_ceil(6).max(1);
        self.workers
            .values()
            .all(|w| now.saturating_duration_since(w.start) < grace)
            && self
                .jobs
                .values()
                .all(|j| now.saturating_duration_since(j.due) < grace * waves)
    }

    pub fn run(&mut self, modules: &Path) -> Result<()> {
        self.portal = crate::appdata::server::Service::start(&self.ctx)?;
        let start = Instant::now();
        let mut scan = start;
        let mut last = None::<Instant>;
        let mut completed = None;
        loop {
            let now = Instant::now();
            if now >= scan {
                self.scan(modules)?;
                scan = now + Duration::from_secs(2)
            }
            self.tick(Instant::now(), completed)?;
            let ready = last.map_or(
                self.workers.is_empty() || start.elapsed().as_secs() >= 3,
                |at| {
                    // Grouper les réponses rapides sans attendre les sources lentes.
                    at.elapsed().as_secs() >= if self.dirty { 1 } else { 30 }
                        && self
                            .workers
                            .values()
                            .all(|w| w.start.elapsed() >= Duration::from_millis(50))
                },
            );
            if ready {
                self.publish_cycle(true)?;
                if let (Some(portal), Some(rt)) = (&mut self.portal, &self.runtime) {
                    let source = if rt.config.failed {
                        None
                    } else {
                        rt.config.fingerprint
                    };
                    portal.publish(&self.ctx, &rt.config.normalized, source)?;
                }
                // Seule une publication terminée prouve la progression du moteur.
                let status = if self.progressing(Instant::now()) {
                    "ready"
                } else {
                    "blocked"
                };
                self.out.write(
                    ".progress",
                    format!(
                        "{} {status} {} {}",
                        std::process::id(),
                        jiff::Timestamp::now().as_second(),
                        std::env::var("PORTAL_RUN").unwrap_or_default()
                    )
                    .as_bytes(),
                )?;
                last = Some(now)
            }
            completed = self.finished.recv_timeout(Duration::from_millis(200)).ok();
        }
    }
}

#[test]
fn containers_can_refresh_without_waiting_for_the_service_relay() {
    let root = tempfile::tempdir().unwrap();
    let mut ctx = Context::mock(1020, |service, path| {
        assert_eq!((service, path), ("sonde", "/containers"));
        Ok(serde_json::to_vec(&crate::monitoring::containers::tests::sample(1000)).unwrap())
    });
    ctx.inputs = Some(Arc::new(
        [
            ("PORTAL_PROBE_DOCKER", Ok("1".to_owned())),
            ("PORTAL_PROBE_KEY", Ok("73ba".repeat(16))),
        ]
        .into(),
    ));
    let mut engine = Engine::open(ctx, &root.path().join("out")).unwrap();
    engine.monitoring = Some(crate::monitoring::Recorder::start(root.path()));
    let (release, wait) = mpsc::channel::<()>();
    let start = Instant::now();
    engine.workers.insert(
        "services",
        Worker {
            handle: thread::spawn(move || {
                let _ = wait.recv_timeout(Duration::from_secs(4));
                (1020, Err("unavailable"), None)
            }),
            generation: Arc::new(AtomicBool::new(true)),
            start,
            started_at: 1020,
        },
    );
    loop {
        engine.tick(start, None).unwrap();
        if let Some(frame) = engine.ctx.cache_get("monitoring.live.services") {
            assert_eq!(frame["at"], 1000);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!engine.workers["services"].handle.is_finished());
    release.send(()).unwrap();
    let _ = engine
        .workers
        .remove("services")
        .unwrap()
        .handle
        .join()
        .unwrap();
}

#[test]
fn managed_probe_retains_sample_time_in_the_grid_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("appdata");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(data.join("config.yaml"), crate::settings::EXAMPLE).unwrap();
    let mut engine = Engine::managed(Context::network(), &dir.path().join("out"), &data).unwrap();
    engine.install(Path::new("site")).unwrap();
    let inputs = |key: &str| {
        [
            ("PORTAL_PROBE_KEY", Ok(key.repeat(16))),
            ("PORTAL_SMART_COUNT", Ok("0".to_string())),
        ]
        .into()
    };
    engine
        .scan_with(Path::new("site/modules"), |_| inputs("85fe"))
        .unwrap();
    engine.jobs.retain(|&id, _| id == "system");
    let at = engine.ctx.now() - 4;
    engine.ctx.cache_put(
        "monitoring.sonde",
        json!({
        "version":2,"checked":at,"disks":[],
        "system":{"at":at,"epoch":[81,65],"cpu":[30,0,0,30,0,0,0,0],"cores":[],
        "memory":{"total_bytes":4096,"available_bytes":3072,"used_bytes":1024},
        "load":[0.0,0.2,0.3],"swap":[0,0]}}),
        60,
    );
    let cutoff = Instant::now();
    engine.tick(cutoff, None).unwrap();
    let key = engine
        .finished
        .recv_timeout(Duration::from_secs(3))
        .unwrap();
    assert_eq!(key, "system");
    engine.tick(cutoff, Some(key)).unwrap();
    assert_eq!(engine.jobs["system"].good.as_ref().unwrap().0, at);
    let frame = engine.publish().unwrap();
    assert_eq!(frame["system"]["ram"], 25);
    assert_eq!(frame["observed"]["system"], at);
    assert!(frame["system"].get("epoch").is_none());
    assert_eq!(
        engine.ctx.cache_get("monitoring.live.system").unwrap()["at"],
        at
    );
    let previous = Arc::clone(&engine.jobs["system"].generation);
    engine
        .scan_with(Path::new("site/modules"), |_| inputs("6d10"))
        .unwrap();
    assert!(!previous.load(Ordering::Acquire));
    for name in [
        "monitoring.sonde",
        "monitoring.ticks",
        "monitoring.live.system",
    ] {
        assert!(engine.ctx.cache_get(name).is_none(), "{name}");
    }
    drop(engine);
    let db = crate::monitoring_history::History::reader(&data).unwrap();
    let rows = db.read("ram.percent", at + 6, at - 1, at + 7).unwrap();
    assert_eq!(
        rows.iter().map(|p| (p.at, p.mean())).collect::<Vec<_>>(),
        [(at, 25.)]
    );
}

#[test]
fn monitoring_native_owners_follow_declarations_without_network_or_yaml_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("appdata");
    std::fs::create_dir(&data).unwrap();
    let path = data.join("config.yaml");
    let empty = crate::settings::EXAMPLE;
    let declared = empty.replace(
        "raccourcis: []",
        concat!(
            "  - {id: cpu, categorie: accueil, afficher: false}\n",
            "  - {id: raid, categorie: accueil, afficher: false}\n",
            "raccourcis: []"
        ),
    );
    std::fs::write(&path, empty).unwrap();
    let mut ctx = Context::network();
    ctx.blocks = None;
    let mut engine = Engine::managed(ctx, &dir.path().join("out"), &data).unwrap();
    for (yaml, raid) in [(empty, false), (declared.as_str(), true), (empty, false)] {
        std::fs::write(&path, yaml).unwrap();
        engine
            .scan_with(Path::new("site/modules"), |_| BTreeMap::new())
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), yaml);
        for (src, id) in [
            ("system", "cpu"),
            ("system", "ram"),
            ("volumes", "storage"),
            ("volumes", "raid"),
        ] {
            let expected = id != "raid" || raid;
            assert_eq!(engine.ctx.enabled(id), expected, "tuile {id}");
            assert_eq!(engine.ctx.owns(src, id), expected, "collecte {id}");
            assert_eq!(
                engine
                    .ctx
                    .settings
                    .as_ref()
                    .unwrap()
                    .modules
                    .iter()
                    .any(|m| m.id == id && m.afficher),
                expected
            );
        }
    }
}

#[test]
fn removal_keeps_unaffected_groups_while_plex_is_down() {
    for (app, group) in [
        ("deemix", "Albums"),
        ("radarr", "Films"),
        ("sonarr", "Séries"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let p = root.path();
        for name in ["additions", "radarr", "sonarr", "deemix", "bookorbit"] {
            std::fs::create_dir(p.join(name)).unwrap();
            std::fs::write(
                p.join(name).join("module.json"),
                if name == "additions" {
                    r#"{"sources":["additions","bookorbit"]}"#
                } else {
                    "{}"
                },
            )
            .unwrap();
        }
        let ctx = Context::mock(200, |_, _| Err("http")).with_books(crate::settings::BookOrbit {
            livres: Some(3),
            ..Default::default()
        });
        let mut engine = Engine::open(ctx, out.path()).unwrap();
        engine.scan(p).unwrap();
        for (key, groups) in [
            ("additions", json!({"Films":[{}],"Albums":[],"Séries":[{}]})),
            ("bookorbit", json!({"Livres":[]})),
        ] {
            let job = engine.jobs.get_mut(key).unwrap();
            job.good = Some((
                100,
                json!({(key):{"day":"1970-01-01","groups":groups,"counts":{}}}),
            ));
            job.needs_prepare = true;
        }
        engine.publish().unwrap();
        let generation = engine.jobs["additions"].generation.clone();
        std::fs::rename(p.join(app), p.join("_off")).unwrap();
        engine.scan(p).unwrap();
        assert!(!generation.load(Ordering::Acquire));
        for phase in 0..3 {
            if phase == 2 {
                std::fs::rename(p.join("_off"), p.join(app)).unwrap();
            }
            let d = if phase == 0 {
                engine.publish()
            } else {
                engine.once(p)
            }
            .unwrap();
            assert!(d["galleryStatus"].get(group).is_none());
            assert_eq!(d["galleryStatus"].as_object().unwrap().len(), 3);
            assert!(
                d["galleryStatus"]
                    .as_object()
                    .unwrap()
                    .values()
                    .all(|v| v["at"] == 100)
            );
            let sheet: Value =
                serde_json::from_slice(&std::fs::read(out.path().join("nouveautes.json")).unwrap())
                    .unwrap();
            assert!(sheet.get(group).is_none());
            assert_eq!(sheet.as_object().unwrap().len(), 3);
        }
    }
}

#[test]
fn rejected_library_revokes_every_book_without_erasing_other_galleries() {
    for reason in [
        "BookOrbit library missing",
        "BookOrbit library mismatch",
        "auth",
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ctx = Context::mock(250, move |service, _| {
            Err(if service == "bookorbit" {
                reason
            } else {
                "timeout"
            })
        })
        .with_books(crate::settings::BookOrbit {
            livres: Some(3),
            ..Default::default()
        });
        let mut engine = Engine::open(ctx, out.path()).unwrap();
        for id in ["additions", "bookorbit", "radarr"] {
            let path = root.path().join(id);
            std::fs::create_dir(&path).unwrap();
            std::fs::write(
                path.join("module.json"),
                r#"{"sources":["additions","bookorbit"]}"#,
            )
            .unwrap();
        }
        engine.scan(root.path()).unwrap();
        for (source, group) in [("bookorbit", "Livres"), ("additions", "Films")] {
            let job = engine.jobs.get_mut(source).unwrap();
            job.good = Some((
                220,
                json!({(source):{"day":"1970-01-01","groups":{(group):[{"title":group}]},"counts":{(group):1}}}),
            ));
            job.needs_prepare = true;
        }
        let initial = engine.publish().unwrap().clone();
        let before = crate::public::project(&engine.ctx, &initial);
        let first = engine.once(root.path()).unwrap().clone();
        let after = crate::public::project(&engine.ctx, &first);
        assert!(first["galleryStatus"].get("Livres").is_none(), "{reason}");
        assert!(after["catalogScopes"]["additions"].is_string());
        assert_ne!(
            before["catalogScopes"]["additions"], after["catalogScopes"]["additions"],
            "révocation à réglages inchangés, {reason}"
        );
        assert_eq!(first["galleryStatus"]["Films"]["at"], 220);
        let sheet: Value =
            serde_json::from_slice(&std::fs::read(out.path().join("nouveautes.json")).unwrap())
                .unwrap();
        assert!(sheet.get("Livres").is_none());
        assert_eq!(sheet["Films"][0]["title"], "Films");
    }
}

#[test]
fn reconnect_discards_old_session_and_location() {
    check_reconnect("unhealthy", false, false);
}
#[test]
fn reconnect_after_monitor_gap() {
    check_reconnect("missing", true, false);
    check_reconnect("healthy", true, false);
    check_reconnect("healthy", false, true);
}
#[cfg(test)]
fn check_reconnect(state: &str, failed: bool, restored: bool) {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path().join("airvpn");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(
        dir.join("module.json"),
        r#"{"sources":["services","location","airvpn"]}"#,
    )
    .unwrap();
    let ctx = Context::mock(100, |_, _| {
        Ok(br#"[{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let mut generations = Vec::new();
    for key in ["airvpn", "location"] {
        let job = engine.jobs.get_mut(key).unwrap();
        job.due = Instant::now() + Duration::from_secs(30);
        job.good = Some((90, json!({(key):{"matched":true}})));
        generations.push(job.generation.clone());
    }
    let services = engine.jobs.get_mut("services").unwrap();
    services.good = (state != "missing").then_some((95, json!({"vpn":state})));
    services.error = failed.then_some((97, "timeout"));
    services.restored = restored;
    let d = engine.once(root.path()).unwrap();
    assert_eq!(d["vpn"], "healthy");
    assert!(d["airvpn"].is_null() && d["location"].is_null());
    assert!(generations.iter().all(|g| !g.load(Ordering::Acquire)));
}
#[test]
fn prepared_sheets_wait_for_index_publication() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path().join("plex");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("module.json"), r#"{"sources":["plex"]}"#).unwrap();
    let ctx = Context::mock(100, |_, _| {
        Ok(br#"<MediaContainer><Video type="movie" title="Test"/></MediaContainer>"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let path = out.path().join("details-plex.json");
    std::fs::write(&path, b"[]").unwrap();
    engine.poll().unwrap();
    let key = engine
        .finished
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    engine.tick(Instant::now(), Some(key)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"[]");
    let revision = engine.publish().unwrap()["versions"]["plex"].clone();
    assert!(revision.is_string());
    assert_ne!(std::fs::read(&path).unwrap(), b"[]");
    assert_eq!(engine.publish().unwrap()["versions"]["plex"], revision);
    let initial = engine.ctx.clone();
    engine.ctx = Context::mock(4000, |_, _| Err("timeout"));
    assert!(engine.publish().unwrap()["versions"]["plex"].is_null());
    assert!(!path.exists());
    engine.ctx = initial;
    assert!(engine.publish().unwrap()["versions"]["plex"].is_null());
}

#[test]
fn invalid_details_are_not_advertised_even_after_restart() {
    for mode in ["missing", "same-size", "replacement"] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let dir = root.path().join("plex");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("module.json"), r#"{"sources":["plex"]}"#).unwrap();
        let ctx = Context::mock(100, |_, _| {
            Ok(br#"<MediaContainer><Video type="movie" title="Test"/></MediaContainer>"#.to_vec())
        });
        let mut engine = Engine::open(ctx.clone(), out.path()).unwrap();
        let version = engine.once(root.path()).unwrap()["versions"]["plex"].clone();
        assert!(version.is_string());
        drop(engine);
        let mut engine = Engine::open(ctx, out.path()).unwrap();
        engine.scan(root.path()).unwrap();
        assert_eq!(engine.publish().unwrap()["versions"]["plex"], version);
        let file = out.path().join("details-plex.json");
        let bytes = std::fs::read(&file).unwrap();
        match mode {
            "missing" => std::fs::remove_file(&file).unwrap(),
            "replacement" => {
                let tmp = out.path().join("replacement");
                std::fs::write(&tmp, b"[]").unwrap();
                std::fs::rename(tmp, &file).unwrap();
            }
            _ => std::fs::write(&file, vec![b' '; bytes.len()]).unwrap(),
        }
        let d = engine.publish().unwrap();
        assert!(d["versions"]["plex"].is_null() && d["plex"].is_null());
        assert_eq!(
            engine.once(root.path()).unwrap()["versions"]["plex"],
            version
        );
    }
}

#[test]
fn loss_of_provider_access_cancels_both_readers_without_retiring_their_links() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (id, source) in [
        ("releases", "releases"),
        ("seerr", "requests"),
        ("radarr", ""),
        ("sonarr", ""),
    ] {
        let dir = root.path().join(id);
        std::fs::create_dir(&dir).unwrap();
        let spec = if source.is_empty() {
            std::fs::write(dir.join("app.svg"), "icon").unwrap();
            json!({"name":"Application","access":"server","url":"https://example.invalid/","icon":"app.svg"})
        } else {
            json!({"sources":[source]})
        };
        std::fs::write(dir.join("module.json"), spec.to_string()).unwrap();
    }
    let now = 1_798_500_000;
    let day = crate::date(now).unwrap().to_string();
    let ctx = Context::mock(now, move |service, path| {
        let d = match service {
            "radarr" | "sonarr" if path.starts_with("/api/v3/MediaCover/") => {
                return Ok(vec![255, 216, 255, 1]);
            }
            "radarr" => json!([{"id":7,"title":"Retiré","digitalRelease":day}]),
            "sonarr" => json!([{"seriesId":8,"series":{"title":"Actuel"},"airDate":day}]),
            "seerr" => {
                json!({"pageInfo":{"pages":1},"results":[{"id":1,"status":1,"media":{"status":2,"externalServiceId":7}}]})
            }
            _ => panic!("service inattendu"),
        };
        Ok(d.to_string().into_bytes())
    });
    let mut engine = Engine::open(ctx.clone(), out.path()).unwrap();
    let initial = engine.once(root.path()).unwrap();
    assert_eq!(initial["releases"]["count"], 2);
    assert_eq!(initial["requests"]["count"], 1);
    let keys = ["releases", "requests"];
    let generations = keys.map(|key| engine.jobs[key].generation.clone());
    let sheet = |key: &str| out.path().join(format!("details-{key}.json"));
    let radarr = "media_poster:radarr:7";
    let sonarr = "media_poster:sonarr:8";
    assert!(ctx.cache_get(radarr).is_some());
    assert!(ctx.cache_get(sonarr).is_some());
    // Deux résultats de l'ancienne génération restent à traiter.
    for key in keys {
        engine.jobs.get_mut(key).unwrap().due = Instant::now();
    }
    engine.poll().unwrap();
    assert_eq!(engine.workers.len(), 2);
    // Simuler le retrait du fichier sans écrire de secret ni modifier l'environnement.
    let remaining =
        |ctx: &Context, key: &str| key != "RADARR_API" && crate::config::ready(ctx, key);
    engine.ctx.poster_ready = remaining;
    let prior = engine.publish().unwrap();
    for key in keys {
        assert_eq!(prior["catalogScopes"][key], json!([true, true]));
    }
    engine.scan(root.path()).unwrap();
    let data = engine.publish().unwrap();
    for key in keys {
        assert!(data[key].is_null(), "{key}");
        assert!(data["versions"][key].is_null());
        assert_eq!(data["catalogScopes"][key], json!([false, true]));
        assert!(!sheet(key).exists());
    }
    assert!(generations.iter().all(|g| !g.load(Ordering::Acquire)));
    assert!(ctx.cache_get(radarr).is_none());
    assert!(ctx.cache_get(sonarr).is_some());
    for id in ["radarr", "sonarr"] {
        assert!(
            out.path()
                .join("modules")
                .join(id)
                .join("module.json")
                .is_file()
        );
    }
    let check_reduced = |data: &Value| {
        for key in keys {
            assert_eq!(data["catalogScopes"][key], json!([false, true]));
            assert_eq!(data[key]["count"], 1);
        }
        let rows = |key: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(sheet(key)).unwrap()).unwrap()
        };
        let releases = rows("releases");
        assert_eq!(releases.as_array().unwrap().len(), 1);
        assert_eq!(releases[0][2], "Actuel");
        assert!(releases[0][3].is_string());
        let requests = rows("requests");
        assert_eq!(requests.as_array().unwrap().len(), 1);
        assert!(requests[0]["cover"].is_null());
    };
    check_reduced(engine.once(root.path()).unwrap());
    assert!(ctx.cache_get(radarr).is_none());
    drop(engine);
    let mut offline = Context::mock(now + 5, |_, _| Err("http"));
    offline.poster_ready = remaining;
    let mut restart = Engine::open(offline, out.path()).unwrap();
    check_reduced(restart.once(root.path()).unwrap());
    // Au retour de Radarr, aucune fiche de la portée réduite ne peut changer d'étiquette.
    restart.ctx.poster_ready = crate::config::ready;
    let data = restart.once(root.path()).unwrap();
    for key in keys {
        assert_eq!(data["catalogScopes"][key], json!([true, true]));
        assert!(data[key].is_null());
        assert!(!sheet(key).exists());
    }
}

#[test]
fn calendar_expires_at_day_change_without_inventing_a_failure() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for id in ["releases", "radarr"] {
        let dir = root.path().join(id);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("module.json"), r#"{"sources":["releases"]}"#).unwrap();
    }
    let today = jiff::civil::date(2026, 1, 16);
    let now = crate::day_start_in(today, &crate::config::timezone()).unwrap();
    let mut engine = Engine::open(Context::mock(now, |_, _| Err("http")), out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let path = "details-releases.json";
    for failure in [None, Some((now, "http"))] {
        let revision = engine
            .out
            .write(path, br#"[["2026-01-15","Film","Ancien",null]]"#)
            .unwrap();
        let job = engine.jobs.get_mut("releases").unwrap();
        job.good = Some((
            now - 5,
            json!({"releases":{"count":1},"_revision":revision}),
        ));
        job.error = failure;
        // Une republication ne doit pas interpréter le retrait comme une corruption.
        for _ in 0..2 {
            let d = engine.publish().unwrap();
            assert!(d["releases"].is_null());
            assert!(d["versions"]["releases"].is_null());
            assert_eq!(
                d["failures"]["releases"]["reason"].as_str(),
                failure.map(|(_, reason)| reason)
            );
            assert!(!out.path().join(path).exists());
        }
    }
}

#[test]
fn interval_change_keeps_retry_and_midnight_deadlines() {
    let start = Instant::now();
    let before = "2026-12-29T23:59:45+01:00"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second();
    for interval in [300, 1800] {
        assert_eq!(
            next_due("plex", (start, before), before + 2, interval, true),
            start + Duration::from_secs(60)
        );
        assert_eq!(
            next_due("releases", (start, before), before + 2, interval, false),
            start + Duration::from_secs(15)
        );
        assert_eq!(
            next_due("plex", (start, before), before + 2, interval, false),
            start + Duration::from_secs(interval)
        );
    }
}

#[test]
fn restored_monitor_preserves_new_generation_readings() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path().join("airvpn");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(
        dir.join("module.json"),
        r#"{"sources":["services","airvpn","location"]}"#,
    )
    .unwrap();
    let ctx = Context::mock(100, |_, _| {
        Ok(br#"[{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]"#.to_vec())
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let monitor = engine.jobs.get_mut("services").unwrap();
    monitor.restored = true;
    monitor.good = Some((90, json!({"vpn":"healthy"})));
    for key in ["airvpn", "location"] {
        let job = engine.jobs.get_mut(key).unwrap();
        job.due = Instant::now() + Duration::from_secs(30);
        job.good = Some((100, json!({(key):{"matched":true}})));
        job.last_start = Some((Instant::now(), 100));
    }
    let d = engine.once(root.path()).unwrap();
    assert_eq!(d["vpn"], "healthy");
    assert_eq!(d["observed"]["airvpn"], 100);
    assert_eq!(d["observed"]["location"], 100);
}

#[test]
fn freebox_legacy_sqlite_cache_is_filtered_before_the_first_inventory() {
    let app = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(app.path().join("config.yaml"), crate::settings::EXAMPLE).unwrap();
    let old = json!({"timestamp":100,"observed":{"freebox":100,"dsm":100},"dsm":{"uptime":88},
        "freebox":{"online":true,"history":[[95,333,444]],"down":123,"up":42,"uptime":9,
            "devices":3,"temperature":35,"fiber":true,"model":"private","missed":3,
            "calls":[{"number":"private"}]}});
    crate::state::State::open(app.path(), true)
        .unwrap()
        .checkpoint(
            crate::settings::EXAMPLE.as_bytes(),
            &old,
            dir.path(),
            &[],
            &[],
        )
        .unwrap();
    let engine = Engine::managed(
        Context::mock(120, |_, _| Err("unavailable")),
        dir.path(),
        app.path(),
    )
    .unwrap();
    let saved: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("cadrans.json")).unwrap()).unwrap();
    for frame in [&engine.previous, &saved] {
        assert_eq!(frame["freebox"], json!({"down":123,"up":42,"uptime":9}));
        assert_eq!(frame["dsm"], old["dsm"]);
    }
}

#[test]
fn freebox_outage_drops_the_count_before_any_restart() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let module = dir.path().join("freebox-delta");
    std::fs::create_dir(&module).unwrap();
    std::fs::write(module.join("module.json"), r#"{"sources":["freebox"]}"#).unwrap();
    let offline = || Context::mock(120, |_, _| Err("connection"));
    let mut engine = Engine::open(offline(), out.path()).unwrap();
    engine.scan(dir.path()).unwrap();
    engine.jobs.get_mut("freebox").unwrap().good = Some((
        110,
        json!({"freebox":{"down":1,"up":0,"online":true,"missed":3,
            "temperature":35,"fiber":true,"model":"private","history":[[95,1,0]]}}),
    ));
    assert_eq!(
        engine.publish().unwrap()["freebox"],
        json!({"down":1,"up":0,"missed":3})
    );
    engine.jobs.get_mut("freebox").unwrap().error = Some((120, "connection"));
    let stale = engine.publish().unwrap();
    assert_eq!(stale["freebox"], json!({"down":1,"up":0}));
    assert_eq!(stale["stale"]["freebox"], 110);
    assert_eq!(stale["failures"]["freebox"]["reason"], "connection");
    drop(engine);
    let mut restarted = Engine::open(offline(), out.path()).unwrap();
    restarted.scan(dir.path()).unwrap();
    let restored = restarted.publish().unwrap();
    assert_eq!(restored["freebox"], json!({"down":1,"up":0}));
    assert_eq!(restored["stale"]["freebox"], 110);
}

#[test]
fn weather_integrity_survives_restart_and_outage() {
    for mode in ["missing", "corrupt", "same-size", "replacement"] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let dir = root.path().join("weather");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("module.json"), r#"{"sources":["weather"]}"#).unwrap();
        let ctx = Context::mock(100, |_, _| Err("offline"));
        let open = || {
            let mut e = Engine::open(ctx.clone(), out.path()).unwrap();
            e.scan(root.path()).unwrap();
            e
        };
        let mut engine = open();
        let file = out.path().join("meteo.json");
        engine.publish().unwrap();
        assert!(!file.exists());
        let job = engine.jobs.get_mut("weather").unwrap();
        job.good = Some((
            100,
            json!({"weather":{"updated":100,"temp":12,"hours":vec![1;24]}}),
        ));
        job.needs_prepare = true;
        assert!(!file.exists());
        engine.publish().unwrap();
        assert!(file.is_file());
        drop(engine);
        let mut restarted = open();
        assert_eq!(restarted.publish().unwrap()["stale"]["weather"], 100);
        let file = out.path().join("meteo.json");
        let text = std::fs::read_to_string(&file)
            .unwrap()
            .replace("\"temp\":12", "\"temp\":13");
        match mode {
            "missing" => std::fs::remove_file(&file).unwrap(),
            "replacement" => {
                let tmp = out.path().join("replacement");
                std::fs::write(&tmp, text).unwrap();
                std::fs::rename(tmp, &file).unwrap();
            }
            "corrupt" => std::fs::write(&file, b"{").unwrap(),
            _ => std::fs::write(&file, text).unwrap(),
        }
        assert!(
            export::Assets::default()
                .restore(&restarted.ctx, "weather", &restarted.previous)
                .is_none(),
            "{mode}"
        );
        let d = restarted.publish().unwrap();
        assert_eq!(d["failures"]["weather"]["reason"], "invalid");
        assert!(d["stale"]["weather"].is_null());
        assert!(!file.exists());
    }
}

#[test]
fn startup_discards_previous_progress_only_after_lock() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join(".progress");
    let engine = Engine::open(Context::offline(), dir.path()).unwrap();
    std::fs::write(&marker, format!("{} ready 100", std::process::id())).unwrap();
    assert!(Engine::open(Context::offline(), dir.path()).is_err());
    assert!(marker.exists());
    drop(engine);
    let _next = Engine::open(Context::offline(), dir.path()).unwrap();
    assert!(!marker.exists());
}

#[test]
fn health_tracks_attempts_not_external_success() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = root.path().join("weather");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("module.json"), r#"{"sources":["weather"]}"#).unwrap();
    let mut engine = Engine::open(Context::mock(100, |_, _| Err("timeout")), out.path()).unwrap();
    engine.once(root.path()).unwrap();
    assert!(engine.jobs["weather"].error.is_some());
    let due = engine.jobs["weather"].due;
    assert!(engine.progressing(due));
    assert!(!engine.progressing(due + Duration::from_secs(76)));
}

#[test]
fn shared_source_owner_removal_filters_samples_and_pending_tasks() {
    for (key, a, b, field, keep) in [
        ("volumes", "storage", "raid", "storage", "raid"),
        ("services", "airvpn", "dockhand", "vpn", "maintenance"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let mut engine = Engine::open(Context::offline(), out.path()).unwrap();
        let set = |name: &str, sources: Value| {
            let path = root.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join("module.json"),
                json!({"sources":sources}).to_string(),
            )
            .unwrap();
        };
        set(a, json!([key]));
        set(b, json!([key]));
        engine.scan(root.path()).unwrap();
        let job = engine.jobs.get_mut(key).unwrap();
        let generation = job.generation.clone();
        job.good = Some((1, json!({(field):1,(keep):2})));
        set(a, json!([]));
        engine.scan(root.path()).unwrap();
        assert!(!generation.load(Ordering::Acquire));
        assert_eq!(engine.jobs[key].good.as_ref().unwrap().1, json!({(keep):2}));
        set(a, json!([key]));
        engine.scan(root.path()).unwrap();
        assert!(
            engine.jobs[key]
                .good
                .as_ref()
                .unwrap()
                .1
                .get(field)
                .is_none()
        );
        assert!(engine.jobs[key].restored);
    }
}

#[test]
fn shared_intervals_follow_manifest_removal() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut engine = Engine::open(Context::mock(1, |_, _| Err("offline")), out.path()).unwrap();
    for (name, key, seconds) in [
        ("cpu", "system", 5),
        ("ram", "system", 30),
        ("plex", "plex", 1),
    ] {
        let dir = root.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("module.json"),
            json!({"sources":[key],"refreshSeconds":seconds}).to_string(),
        )
        .unwrap();
    }
    for (name, system, plex) in [
        ("cpu", Some(5), Some(5)),
        ("plex", Some(30), Some(5)),
        ("ram", Some(30), None),
    ] {
        engine.scan(root.path()).unwrap();
        assert_eq!(engine.jobs.get("system").map(|j| j.task.interval), system);
        assert_eq!(engine.jobs.get("plex").map(|j| j.task.interval), plex);
        std::fs::rename(root.path().join(name), root.path().join(format!(".{name}"))).unwrap();
    }
    engine.scan(root.path()).unwrap();
    assert!(engine.jobs.is_empty());
    assert_eq!(
        export::delay("additions", 1_800_000_000, 1_800_086_400, 300),
        0
    );
}

#[test]
fn unavailable_optional_history_and_filtered_location() {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (id, sources) in [
        ("additions", vec!["additions"]),
        ("sonarr", vec![]),
        ("airvpn", vec!["location", "services"]),
    ] {
        let dir = root.path().join(id);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("module.json"),
            json!({"sources":sources}).to_string(),
        )
        .unwrap();
    }
    let ctx = Context::mock(180000, |service, path| {
        match (service,path){
        ("gluetun","/v1/publicip/ip")=>Ok(br#"{"country":"France","city":"Test","ip":"excluded","other":"excluded"}"#.to_vec()),
        ("docker",_)=>Ok(br#"[{"Names":["/gluetun"],"State":"running","Status":"Up (healthy)"}]"#.to_vec()),
        ("plex","/library/sections")=>Ok(br#"<MediaContainer><Directory type="show" key="2"/></MediaContainer>"#.to_vec()),
        ("plex",p) if p.contains("Start=0&")=>Ok(br#"<MediaContainer totalSize="2"><Video type="episode" grandparentRatingKey="8" addedAt="1"/></MediaContainer>"#.to_vec()),
        _=>Err("timeout"),
    }
    });
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    let d = engine.once(root.path()).unwrap();
    assert_eq!(d["additions"]["limitedGroups"], json!(["Séries"]));
    assert_eq!(d["location"], json!({"country":"France","city":"Test"}));
    assert!(!d.to_string().contains("excluded"));
}

#[test]
fn plex_midnight_withdraws_a_prepared_gallery() {
    check_midnight_revocation(true);
}

#[test]
fn plex_midnight_withdraws_a_pending_gallery() {
    check_midnight_revocation(false);
}

#[cfg(test)]
fn check_midnight_revocation(prepared: bool) {
    let midnight = crate::config::timezone()
        .to_timestamp(jiff::civil::date(2026, 12, 30).at(0, 0, 0, 0))
        .unwrap()
        .as_second();
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for id in ["additions", "radarr", "sonarr", "bookorbit"] {
        let path = root.path().join(id);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(
            path.join("module.json"),
            r#"{"sources":["additions","bookorbit"]}"#,
        )
        .unwrap();
    }
    let books = crate::settings::BookOrbit {
        livres: Some(3),
        ..Default::default()
    };
    let offline = |at| Context::mock(at, |_, _| Err("timeout")).with_books(books.clone());
    let mut engine = Engine::open(offline(midnight - 2), out.path()).unwrap();
    engine.scan(root.path()).unwrap();
    let observed = midnight - 60;
    for (key, groups, counts) in [
        (
            "bookorbit",
            json!({"Livres":[{"title":"Roman"}]}),
            json!({"Livres":1}),
        ),
        (
            "additions",
            json!({"Films":[{"title":"Retiré","cover":"ancienne"}],"Séries":[{"title":"Saison"}]}),
            json!({"Films":3,"Séries":2}),
        ),
    ] {
        let job = engine.jobs.get_mut(key).unwrap();
        job.good = Some((
            observed,
            json!({(key):{"day":"2026-12-29","groups":groups,"counts":counts}}),
        ));
        job.needs_prepare = true;
        job.due = Instant::now() + Duration::from_secs(30);
    }
    let gallery = out.path().join("nouveautes.json");
    if prepared {
        assert_eq!(engine.publish().unwrap()["additions"]["counts"]["Films"], 3);
        assert!(
            std::fs::read_to_string(&gallery)
                .unwrap()
                .contains("Retiré")
        );
    }
    let mut after = offline(midnight + 1);
    after.output = out.path().into();
    after.active = engine.ctx.active.clone();
    after.owners = engine.ctx.owners.clone();
    engine.ctx = after;
    engine.dirty = false;
    let mut reader = Context::mock(midnight - 2, |_, path| {
        if path == "/library/sections" {
            Ok(br#"<MediaContainer size="2"><Directory key="1" type="movie"/><Directory key="2" type="show"/></MediaContainer>"#.to_vec())
        } else if path.contains("/1/all?") {
            Err("auth")
        } else {
            assert!(path.contains("/2/all?"));
            Ok(br#"<MediaContainer><Video type="episode" ratingKey="1" grandparentRatingKey="2" grandparentTitle="Tardive" addedAt="99"/></MediaContainer>"#.to_vec())
        }
    });
    reader.active = engine.ctx.active.clone();
    let cutoff = Instant::now() - Duration::from_secs(3);
    engine.workers.insert(
        "additions",
        Worker {
            handle: thread::spawn(move || {
                (
                    midnight + 1,
                    crate::modules::additions::read(&reader, "additions"),
                    None,
                )
            }),
            generation: engine.jobs["additions"].generation.clone(),
            start: cutoff,
            started_at: midnight - 2,
        },
    );
    engine.tick(cutoff, Some("additions")).unwrap();
    assert!(engine.workers.is_empty());
    let check = |frame: &Value| {
        let sheet: Value = serde_json::from_slice(&std::fs::read(&gallery).unwrap()).unwrap();
        assert!(sheet["Films"].is_null(), "préparée = {prepared}");
        assert!(frame["galleryStatus"]["Films"]["at"].is_null());
        assert_eq!(sheet["Séries"][0]["title"], "Saison");
        assert_eq!(sheet["Livres"][0]["title"], "Roman");
        assert_eq!(frame["galleryStatus"]["Séries"]["at"], observed);
        assert_eq!(frame["additions"]["day"], "2026-12-30");
        assert_eq!(frame["additions"]["counts"], json!({}));
        assert!(frame["additions"]["today"].is_null());
    };
    let dirty = engine.dirty;
    check(engine.publish().unwrap());
    assert!(dirty);
    assert!(engine.jobs["additions"].completed.is_none());
    check(engine.once(root.path()).unwrap());
    assert_eq!(
        engine.jobs["additions"].error,
        Some((midnight + 1, "timeout"))
    );
    drop(engine);
    let mut restart = Engine::open(offline(midnight + 2), out.path()).unwrap();
    check(restart.once(root.path()).unwrap());
}

#[test]
fn separate_or_simultaneous_denials_withdraw_only_the_affected_galleries() {
    for (plex, books) in [(true, false), (false, true), (true, true)] {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let modules = root.path();
        for id in ["additions", "bookorbit", "radarr"] {
            let path = modules.join(id);
            std::fs::create_dir(&path).unwrap();
            std::fs::write(
                path.join("module.json"),
                r#"{"sources":["additions","bookorbit"]}"#,
            )
            .unwrap();
        }
        let permissions = crate::settings::BookOrbit {
            livres: Some(3),
            ..Default::default()
        };
        let ctx = Context::mock(250, move |service, _| {
            let denied = (plex && service == "plex") || (books && service == "bookorbit");
            Err(if denied { "auth" } else { "timeout" })
        })
        .with_books(permissions.clone());
        let mut engine = Engine::open(ctx, out.path()).unwrap();
        engine.scan(modules).unwrap();
        for (key, group) in [("bookorbit", "Livres"), ("additions", "Films")] {
            let job = engine.jobs.get_mut(key).unwrap();
            job.good = Some((
                220,
                json!({(key):{"day":"1970-01-01",
                "groups":{(group):[{"title":group}]},"counts":{(group):1}}}),
            ));
            job.needs_prepare = true;
        }
        let gallery = out.path().join("nouveautes.json");
        engine.publish().unwrap();
        let original = std::fs::read_to_string(&gallery).unwrap();
        assert!(original.contains("Livres") && original.contains("Films"));
        for restart in [false, true] {
            if restart {
                drop(engine);
                let offline =
                    Context::mock(275, |_, _| Err("timeout")).with_books(permissions.clone());
                engine = Engine::open(offline, out.path()).unwrap();
            }
            let data = engine.once(modules).unwrap();
            assert_eq!(gallery.exists(), !(plex && books));
            let sheet: Value = if gallery.exists() {
                serde_json::from_slice(&std::fs::read(&gallery).unwrap()).unwrap()
            } else {
                Value::Null
            };
            for (group, denied) in [("Livres", books), ("Films", plex)] {
                if denied {
                    assert!(data["galleryStatus"].get(group).is_none());
                    assert!(data["additions"]["counts"][group].is_null());
                    assert!(sheet.get(group).is_none());
                } else {
                    assert_eq!(data["galleryStatus"][group]["at"], 220);
                    assert_eq!(data["additions"]["counts"][group], 1);
                    assert_eq!(sheet[group][0]["title"], group);
                }
            }
        }
    }
}

#[test]
fn a_denied_seerr_list_cannot_recover_the_previous_success_during_the_next_outage() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("seerr")).unwrap();
    std::fs::write(
        root.join("seerr/module.json"),
        r#"{"sources":["requests"]}"#,
    )
    .unwrap();
    let ctx = Context::mock(100, |_, _| Err("auth"));
    let mut engine = Engine::open(ctx, out.path()).unwrap();
    engine.scan(root).unwrap();
    let job = engine.jobs.get_mut("requests").unwrap();
    job.good = Some((95, json!({"requests":[1,[{"title":"Chèvrefeuille"}]]})));
    job.needs_prepare = true;
    engine
        .ctx
        .cache_put("seerr_title:movie:1", json!("Chèvrefeuille"), 3600);
    engine.publish().unwrap();
    let path = out.path().join("details-requests.json");
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("Chèvrefeuille")
    );
    for restart in [false, true] {
        if restart {
            drop(engine);
            engine = Engine::open(Context::mock(140, |_, _| Err("timeout")), out.path()).unwrap();
        }
        let data = engine.once(root).unwrap();
        assert!(data["requests"].is_null() && data["versions"]["requests"].is_null());
        assert!(!path.exists());
        assert!(engine.ctx.cache_get("seerr_title:movie:1").is_none());
    }
}

#[cfg(test)]
mod access_tests {
    use super::*;
    use std::fs;

    const USERS: &str = "  - {id: storage, categorie: accueil}
  - {id: raid, categorie: accueil}
  - {id: cpu, categorie: accueil}
  - {id: ram, categorie: accueil}
  - {id: airvpn, categorie: accueil, lien: 'https://example.invalid/vpn/'}
  - {id: dockhand, categorie: accueil, lien: 'https://example.invalid/containers/'}
";
    const CATALOG: &str =
        "  - {id: radarr, categorie: accueil, lien: 'https://example.invalid/cinema/'}
  - {id: sonarr, categorie: accueil, lien: 'https://example.invalid/series/'}
  - {id: seerr, categorie: accueil, lien: 'https://example.invalid/demandes/'}
";
    const MODULES: &str = "site/modules";

    fn configure(dir: &Path, entries: &str) {
        let root = dir.join("data");
        fs::create_dir_all(&root).unwrap();
        let config =
            crate::settings::EXAMPLE.replace("raccourcis: []", &format!("{entries}raccourcis: []"));
        fs::write(root.join("config.yaml"), config).unwrap();
    }
    fn open(dir: &Path) -> Engine {
        let ctx = Context::mock(190, |_, _| Err("timeout"));
        let mut engine = Engine::managed(ctx, &dir.join("out"), &dir.join("data")).unwrap();
        engine.install(Path::new("site")).unwrap();
        engine
    }
    fn rotate(engine: &mut Engine, name: &'static str) {
        engine
            .scan_with(Path::new(MODULES), |ctx| {
                let mut next = origins::capture(ctx);
                assert!(next.insert(name, Ok("second".into())).is_some());
                next
            })
            .unwrap();
    }
    #[test]
    fn freebox_checkpoint_keeps_rates_but_no_call_or_connection_state() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        configure(
            dir,
            "  - {id: freebox-delta, categorie: accueil, lien: 'https://example.invalid/box/'}\n",
        );
        let mut engine = open(dir);
        engine.scan(Path::new(MODULES)).unwrap();
        engine.jobs.get_mut("freebox").unwrap().good = Some((
            189,
            json!({"freebox":{"online":true,"down":12,"up":34,"uptime":88,"missed":3}}),
        ));
        let live = engine.publish().unwrap();
        assert_eq!(live["freebox"]["missed"], 3);
        assert!(live["freebox"]["online"].is_null());
        drop(engine);
        let state = crate::state::State::open(&dir.join("data"), true).unwrap();
        let saved = state.restore_with(|_, _| Ok(())).unwrap().unwrap();
        assert_eq!(saved["freebox"], json!({"down":12,"up":34,"uptime":88}));
    }

    #[test]
    fn selector_changes_retain_the_other_owner_across_hot_and_cold_reads() {
        for cold in [false, true] {
            for (input, shared, kept, gone, episode) in [
                ("BESZEL_VOLUME", "volumes", "raid", "storage", "raid"),
                (
                    "GLUETUN_CONTAINER",
                    "services",
                    "maintenance",
                    "vpn",
                    "dockhand",
                ),
            ] {
                let tmp = tempfile::tempdir().unwrap();
                configure(tmp.path(), USERS);
                let mut engine = open(tmp.path());
                engine.scan(Path::new(MODULES)).unwrap();
                let job = engine.jobs.get_mut(shared).unwrap();
                let fields = if shared == "volumes" {
                    json!({"raid":"degraded","disks":[],"storage":{"data":{"free":14}}})
                } else {
                    json!({"maintenance":{"running":2,"total":3,"problems":1},"vpn":"healthy"})
                };
                job.good = Some((175, fields));
                job.completed = Some((180, Some(175)));
                let generation = job.generation.clone();
                engine.publish().unwrap();
                let old = engine.previous["_origins"].clone();
                // finish complète la synthèse de maintenance avec la météo.
                let expected = engine.previous[kept].clone();
                assert!(expected == "degraded" || expected["running"] == 2);
                if cold {
                    drop(engine);
                    engine = open(tmp.path());
                }
                // Témoins privés propres au voisin qui n’a pas changé.
                engine.previous["_report"]["memory"][episode] = json!({"since":120});
                engine.previous["_notifications"]["browser"][episode] = json!({"at":140});
                rotate(&mut engine, input);
                if !cold {
                    assert!(!generation.load(Ordering::Acquire));
                }
                assert_eq!(engine.previous["_report"]["memory"][episode]["since"], 120);
                assert_eq!(
                    engine.previous["_notifications"]["browser"][episode]["at"],
                    140
                );
                let current = engine.publish().unwrap();
                assert_eq!(current[kept], expected);
                assert!(current.get(gone).is_none());
                let (same, other) = if shared == "volumes" {
                    ("volumes.raid", "volumes.storage")
                } else {
                    ("services.dockhand", "services.airvpn")
                };
                assert_eq!(current["_origins"][same], old[same]);
                assert_ne!(current["_origins"][other], old[other]);
                let public: Value = serde_json::from_slice(
                    &fs::read(tmp.path().join("out/current/cadrans.json")).unwrap(),
                )
                .unwrap();
                assert!(public[kept].is_string() || public[kept].is_object());
                assert_eq!(public["status"][episode]["lastSuccess"], 175);
                assert!(public.get(gone).is_none());
            }
        }
    }

    #[test]
    fn moving_the_system_changes_both_beszel_readers_but_not_the_docker_summary() {
        let tmp = tempfile::tempdir().unwrap();
        configure(tmp.path(), USERS);
        let mut engine = open(tmp.path());
        engine.scan(Path::new(MODULES)).unwrap();
        let old = engine.publish().unwrap()["_origins"].clone();
        rotate(&mut engine, "BESZEL_SYSTEM_ID");
        let next = &engine.publish().unwrap()["_origins"];
        for key in [
            "system",
            "system.cpu",
            "system.ram",
            "volumes",
            "volumes.storage",
            "volumes.raid",
        ] {
            assert!(old[key].is_array() && next[key].is_array());
            assert_ne!(old[key], next[key], "{key}");
        }
        for key in ["services", "services.airvpn", "services.dockhand"] {
            assert_eq!(old[key], next[key]);
        }
    }

    #[test]
    fn disabling_playback_preserves_the_gallery_until_its_own_access_changes() {
        let tmp = tempfile::tempdir().unwrap();
        configure(
            tmp.path(),
            &format!(
                "{CATALOG}  - {{id: plex, categorie: accueil, lien: 'https://example.invalid/lectures/'}}\n"
            ),
        );
        let mut engine = open(tmp.path());
        engine.scan(Path::new(MODULES)).unwrap();
        let keys = ["media_plex:poster:1", "plex_sections:movie"];
        for key in keys {
            engine.ctx.cache_put(key, json!(1), 86400);
        }
        configure(tmp.path(), CATALOG);
        engine.scan(Path::new(MODULES)).unwrap();
        assert!(engine.jobs.contains_key("additions") && !engine.jobs.contains_key("plex"));
        assert!(keys.iter().all(|key| engine.ctx.cache_get(key).is_some()));
        rotate(&mut engine, "PLEX_API");
        assert!(keys.iter().all(|key| engine.ctx.cache_get(key).is_none()));
    }

    #[test]
    fn a_calendar_change_does_not_restart_the_seerr_stopwatch_or_drop_unrelated_posters() {
        const SEERR: &str = "seerr_progress:7";
        const FILM: &str = "media_poster:radarr:3";
        const SERIES: &str = "media_poster:sonarr:4";
        for input in ["retirer", "RADARR_API", "NEXT_SONARR_URL", "SEERR_API"] {
            let tmp = tempfile::tempdir().unwrap();
            configure(
                tmp.path(),
                &format!("{CATALOG}  - {{id: releases, categorie: accueil}}\n"),
            );
            let mut engine = open(tmp.path());
            engine.scan(Path::new(MODULES)).unwrap();
            assert!(engine.jobs.contains_key("releases") && engine.jobs.contains_key("requests"));
            for key in [SEERR, FILM, SERIES] {
                engine.ctx.cache_put(key, json!({"since":1}), 86400);
            }
            if input == "retirer" {
                configure(tmp.path(), CATALOG);
                engine.scan(Path::new(MODULES)).unwrap();
                assert!(!engine.jobs.contains_key("releases"));
            } else {
                rotate(&mut engine, input);
            }
            for (key, owner) in [
                (SEERR, "SEERR_API"),
                (FILM, "RADARR_API"),
                (SERIES, "NEXT_SONARR_URL"),
            ] {
                assert_eq!(
                    engine.ctx.cache_get(key).is_some(),
                    input != owner,
                    "{input} et {key}"
                );
            }
        }
    }
}
