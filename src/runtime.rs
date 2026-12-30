//! Coordination entre la collecte, la dernière configuration valide et la
//! publication. Le collecteur reste l’unique propriétaire de la connexion SQLite.
use crate::{
    Context, Result,
    appdata::Configuration,
    catalog::Catalog,
    files::{self, Output},
    modules::PLUGINS,
    publish::Publisher,
    state::{Attempt, Measure, Metric, State},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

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
        let state = State::open(&root, ctx.simulated())?;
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
                changed: true,
                dates: BTreeMap::new(),
            },
            frame,
        ))
    }

    pub fn mark_changed(&mut self) {
        self.changed = true
    }

    pub fn publish(
        &mut self,
        ctx: &Context,
        catalog: &Catalog,
        frame: &Value,
        attempts: &[Attempt],
    ) -> Result<()> {
        let now = crate::int(&frame["timestamp"])?;
        let mut public = crate::public::project(ctx, frame);
        let measures = measures(&public);
        self.state.checkpoint(
            &self.config.normalized,
            frame,
            &ctx.output,
            attempts,
            &measures,
        )?;
        self.dates.retain(|_, (at, success)| {
            at.is_none_or(|t| t <= now) && success.is_none_or(|t| t <= now)
        });
        for attempt in attempts {
            if let std::collections::btree_map::Entry::Vacant(slot) =
                self.dates.entry(attempt.source)
            {
                slot.insert((
                    self.state.last_attempt(attempt.source)?,
                    self.state.last_success(attempt.source)?,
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
        self.public
            .publish(ctx, catalog, &mut public, self.changed)?;
        self.changed = false;
        Ok(())
    }
}

pub(crate) fn reset_books(frame: &mut Value) {
    if let Some(map) = frame.as_object_mut() {
        map.remove("library_count");
    }
    frame["gallerySamples"]["bookorbit"] = Value::Null;
    if let Some(map) = frame["galleryStatus"].as_object_mut() {
        map.retain(|name, _| matches!(name.as_str(), "Films" | "Séries" | "Albums"));
    }
}

fn measures(index: &Value) -> Vec<Measure> {
    let mut list = Vec::new();
    for (metric, key, field) in [
        (Metric::Cpu, "system", "/system/cpu"),
        (Metric::Ram, "system", "/system/ram"),
        (Metric::Temperature, "system", "/system/temp"),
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
    if index["observed"]["myelectricaldata"].is_number()
        && let Some(day) = index["myelectricaldata"]["end"]
            .as_str()
            .and_then(|s| crate::parse_day(s).ok())
        && let Some(days) = index["myelectricaldata"]["days"].as_array()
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
            if let Some((at, ok)) = dates.get(source) {
                attempted = attempted.max(at.filter(|t| *t <= now));
                success = success.max(ok.filter(|t| *t <= now));
            }
            if frame["observed"][source].is_number() {
                fresh += 1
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
