//! Acquittements locaux. La décision porte sur une occurrence confirmée,
//! jamais sur le libellé, le pourcentage instantané ou toute la source.
use super::{read_once, reglages::Refusal};
use crate::files;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex};

const FILE: &str = ".alertes-masquees.json";
const MAX: usize = 96;
type Marks = BTreeSet<String>;
pub(crate) type Shared = Arc<Mutex<Option<Display>>>;

#[derive(Default)]
pub(crate) struct Display {
    hidden: Marks,
    entries: Vec<Value>,
    from: i64,
    until: i64,
    source: Option<[u8; 32]>,
    pub(crate) changed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub id: String,
    pub masquer: bool,
}

fn id_for(code: &str, trace: &Value) -> Option<String> {
    if !matches!(trace["active"].as_str(), Some("warning" | "critical")) {
        return None;
    }
    let since = trace["episode_since"]
        .as_i64()
        .or_else(|| trace["since"].as_i64())?;
    if since <= 0 || !trace["policy"].is_array() {
        return None;
    }
    let detail = if code == "dockhand" {
        "docker_rise"
    } else {
        "members"
    };
    let key = json!([
        code,
        since,
        trace["policy"],
        trace["active"],
        trace["confirmed_raid"],
        trace["slots"],
        trace[detail]
    ]);
    Some(format!("{:x}", Sha256::digest(key.to_string())))
}

fn private_dir(root: &Path) -> Result<(), Refusal> {
    let dir = root.symlink_metadata().map_err(|_| Refusal::Unavailable)?;
    if !dir.is_dir() || dir.mode() & 0o077 != 0 {
        return Err(Refusal::Unavailable);
    }
    match root.join(FILE).symlink_metadata() {
        Ok(meta)
            if meta.is_file()
                && meta.nlink() == 1
                && meta.mode() & 0o777 == 0o600
                && meta.uid() == dir.uid() =>
        {
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(Refusal::Unavailable),
    }
}

fn save(root: &Path, marks: &Marks) -> Result<(), Refusal> {
    private_dir(root)?;
    let temp = files::temporary(root, "acquittement").map_err(|_| Refusal::Unavailable)?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .map_err(|_| Refusal::Unavailable)?;
    let result = (|| -> io::Result<()> {
        f.write_all(&serde_json::to_vec(marks)?)?;
        f.sync_all()?;
        fs::rename(&temp, root.join(FILE))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
        return Err(Refusal::Unavailable);
    }
    File::open(root)
        .and_then(|d| d.sync_all())
        .map_err(|_| Refusal::Uncertain)
}

impl Display {
    pub(super) fn open(root: &Path) -> Option<Self> {
        private_dir(root).ok()?;
        let path = root.join(FILE);
        let hidden: Marks = match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Marks::new(),
            Ok(m) if m.len() <= 8192 => serde_json::from_slice(&read_once(&path).ok()?).ok()?,
            _ => return None,
        };
        (hidden.len() <= MAX
            && hidden
                .iter()
                .all(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())))
        .then_some(Self {
            hidden,
            ..Self::default()
        })
    }

    /// Ne filtrer que le bilan visible. La mémoire, les événements, les faits
    /// de notification et leur déduplication restent ceux du moteur.
    pub(crate) fn project(&mut self, root: &Path, source: Option<[u8; 32]>, result: &mut Value) {
        self.changed = false;
        self.entries.clear();
        self.source = source;
        self.from = result["report"]["updatedAt"].as_i64().unwrap_or_default();
        self.until = result["report"]["validUntil"].as_i64().unwrap_or_default();
        if source.is_none() {
            return;
        }
        let Some(memory) = result["memory"].as_object() else {
            return;
        };
        let Some(codes) = result["_incidentCodes"].as_array() else {
            return;
        };
        let mut active = Marks::new();
        let mut remove = BTreeSet::new();
        for (code, trace) in memory {
            let Some(id) = id_for(code, trace) else {
                continue;
            };
            let hidden = self.hidden.contains(&id);
            if hidden {
                active.insert(id.clone());
            }
            let Some(index) = codes.iter().position(|c| c == code) else {
                continue;
            };
            let row = &result["report"]["incidents"][index];
            // Une perte de preuve reste visible. Une collecte en panne est
            // acquittable seulement si le moteur en a confirmé l’interruption.
            let outage = code.starts_with("collect_")
                && row["level"] == "unknown"
                && trace["candidate"] == "warning"
                && row["since"].is_i64();
            let missing = !outage && (row["level"] == "unknown" || row["at"].is_null());
            if missing && !hidden {
                continue;
            }
            if hidden && !missing {
                remove.insert(index);
            }
            if self.entries.len() < MAX {
                self.entries
                    .push(json!({"id":id,"titre":row["title"],"niveau":row["level"],
                    "depuis":trace["since"],"masquee":hidden}));
            }
        }
        // Une nouvelle règle, une aggravation ou la fin de l’épisode annule
        // définitivement la décision. Pas d’écriture à chaque relevé.
        if self.hidden != active {
            self.hidden = active;
            // Une purge non durable ne doit jamais laisser le cadran
            // présenter des incidents non vérifiables comme acquittés.
            if save(root, &self.hidden).is_err() {
                self.hidden.clear();
                self.entries.clear();
                self.source = None;
                return;
            }
        }
        if remove.is_empty() {
            return;
        }
        let report = &mut result["report"];
        let Some(rows) = report["incidents"].as_array_mut() else {
            return;
        };
        for i in remove.into_iter().rev() {
            if i < rows.len() {
                rows.remove(i);
            }
        }
        let first = rows.first().cloned().unwrap_or_default();
        let verified = ["verified", "resources"]
            .iter()
            .any(|k| report[k].as_array().is_some_and(|v| !v.is_empty()));
        let level = first["level"]
            .as_str()
            .unwrap_or(if verified { "ok" } else { "unknown" });
        report["level"] = json!(level);
        report["title"] = json!(match level {
            "critical" => "Incident critique confirmé",
            "warning" => "Un point demande votre attention",
            "unknown" => "Bilan incomplet",
            _ => "Aucune alerte visible",
        });
        report["summary"] = json!(
            first["text"]
                .as_str()
                .unwrap_or("La surveillance continue. Aucun autre incident à afficher.")
        );
        if level != "critical" && report["notice"]["kind"] == "critical" {
            report.as_object_mut().unwrap().remove("notice");
        }
    }

    pub(super) fn current(&self, source: Option<[u8; 32]>, now: i64) -> Result<(), Refusal> {
        if self.source.is_none()
            || self.source != source
            || now < self.from
            || now >= self.until
            || self.from <= 0
            || self.until - self.from > 180
        {
            return Err(Refusal::Conflict);
        }
        Ok(())
    }

    pub(super) fn apply(&mut self, root: &Path, change: Change) -> Result<(), Refusal> {
        let row = self
            .entries
            .iter_mut()
            .find(|r| r["id"] == change.id && r["masquee"] != change.masquer)
            .ok_or(Refusal::Conflict)?;
        let mut next = self.hidden.clone();
        if change.masquer {
            if next.len() >= MAX {
                return Err(Refusal::Unavailable);
            }
            next.insert(change.id);
        } else {
            next.remove(&change.id);
        }
        let result = save(root, &next);
        if matches!(result, Ok(()) | Err(Refusal::Uncertain)) {
            self.hidden = next;
            row["masquee"] = json!(change.masquer);
            self.changed = true;
        }
        result
    }

    pub(super) fn view(&self) -> Value {
        json!({"alertes":self.entries,"validite":self.until})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        report,
        settings::{Metric, Module, Settings, Threshold},
    };
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn nas() -> Settings {
        let mut s = super::super::validate(crate::settings::EXAMPLE.as_bytes()).unwrap();
        s.modules = vec![Module::new("dsm"), Module::new("alerts")];
        s.alertes.confirmation_s = 60;
        s.alertes.retablissement_s = 60;
        s.alertes.seuils = vec![Threshold {
            mesure: Metric::Stockage,
            avertissement: 80,
            critique: 95,
        }];
        s
    }
    fn temp() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }
    fn sample(at: i64, free: Option<u32>, settings: &Settings, previous: &Value) -> Value {
        let mut p = json!({"timestamp":at,"status":{"dsm":{"state":"fresh","attempt":at,"lastSuccess":at}},
            "observed":{"dsm":at},"dsm":{"cpu":8,"ram":11}});
        if let Some(f) = free {
            p["dsm"]["volume"] = json!({"total":100_000_000_000_u64,"free":f as u64*1_000_000_000});
        }
        report::build(&p, settings, previous)
    }
    fn incident(s: &Settings, free: u32) -> Value {
        let first = sample(1000, Some(free), s, &Value::Null);
        let mut second = sample(1060, Some(free), s, &first);
        second["report"]["notice"] = json!({"at":1060,"kind":"critical"});
        assert_eq!(second["events"][0]["kind"], "open");
        second
    }
    fn apply(d: &mut Display, p: &Path, id: &str, masquer: bool) -> Result<(), Refusal> {
        d.apply(
            p,
            Change {
                id: id.into(),
                masquer,
            },
        )
    }

    #[test]
    fn hiding_a_volume_keeps_incomplete_service_coverage_visible_and_unactionable() {
        let dir = temp();
        let mut d = Display::open(dir.path()).unwrap();
        let source = Some([3; 32]);
        let mut s = nas();
        s.modules.push(Module::new("airvpn"));
        let mut first = incident(&s, 3);
        d.project(dir.path(), source, &mut first);
        let id = d.entries[0]["id"].as_str().unwrap().to_owned();
        apply(&mut d, dir.path(), &id, true).unwrap();

        let input = json!({"timestamp":1090, "observed":{"vpn":1090,"dsm":1090},
            "status":{"airvpn":{"state":"partial","attempt":1090,"lastSuccess":1090},
                      "dsm":{"state":"fresh","attempt":1090,"lastSuccess":1090}},
            "vpn":"healthy", "dsm":{"cpu":8,"ram":11,"volume":{
                "total":100_000_000_000_u64,"free":3_000_000_000_u64}}});
        let mut r = report::build(&input, &s, &first);
        assert_eq!(r["_incidentCodes"], json!(["nas_free", null]));
        d.project(dir.path(), source, &mut r);
        assert_eq!(r["report"]["level"], "unknown");
        assert_eq!(r["report"]["incidents"].as_array().unwrap().len(), 1);
        assert_eq!(r["report"]["incidents"][0]["module"], "airvpn");
        assert_eq!(d.entries.len(), 1);
        assert_eq!(d.entries[0]["id"], id);
        assert_eq!(d.entries[0]["masquee"], true);
    }

    #[test]
    fn nas_acknowledgement_survives_restart_without_silencing_incidents() {
        let dir = temp();
        let root = dir.path();
        let source = Some([3; 32]);
        let s = nas();
        let mut d = Display::open(root).unwrap();
        let mut r = incident(&s, 3);
        d.project(root, source, &mut r);
        assert!(d.current(source, 1060).is_ok());
        assert!(d.current(None, 1060).is_err());
        assert!(d.current(Some([4; 32]), 1060).is_err());
        assert!(d.current(source, d.until).is_err());
        assert!(d.current(source, 1059).is_err());
        assert_eq!(d.entries.len(), 1);
        let id = d.entries[0]["id"].as_str().unwrap().to_owned();
        assert_eq!(r["report"]["level"], "critical");
        assert_eq!(apply(&mut d, root, "inconnu", true), Err(Refusal::Conflict));
        apply(&mut d, root, &id, true).unwrap();
        assert_eq!(apply(&mut d, root, &id, true), Err(Refusal::Conflict));
        let disk = fs::read_to_string(root.join(FILE)).unwrap();
        assert_eq!(disk, json!([id]).to_string());
        assert_eq!(fs::metadata(root.join(FILE)).unwrap().mode() & 0o777, 0o600);
        let mut d = Display::open(root).unwrap();
        let unchanged = (r["memory"].clone(), r["events"].clone(), r["facts"].clone());
        d.project(root, source, &mut r);
        assert_eq!(r["report"]["incidents"], json!([]));
        assert_eq!(r["report"]["level"], "ok");
        assert!(r["report"]["notice"].is_null());
        for hidden in ["Volume du NAS", "critique", "nas_free", "masquee", &id] {
            assert!(!r["report"].to_string().contains(hidden));
        }
        assert_eq!(
            (r["memory"].clone(), r["events"].clone(), r["facts"].clone()),
            unchanged
        );
        assert_eq!(d.entries[0]["masquee"], true);
        let mut changed = sample(1080, Some(2), &s, &r);
        d.project(root, source, &mut changed);
        assert_eq!(changed["events"], json!([]));
        assert_eq!(changed["report"]["incidents"], json!([]));
        let mut gap = sample(1090, None, &s, &changed);
        d.project(root, source, &mut gap);
        assert_eq!(gap["report"]["level"], "unknown");
        assert_eq!(d.entries[0]["masquee"], true);
        assert_eq!(gap["events"], json!([]));
        assert_eq!(gap["report"]["recoveries"], json!([]));
        let mut still = sample(1100, Some(1), &s, &gap);
        d.project(root, source, &mut still);
        assert_eq!(still["report"]["incidents"], json!([]));
        apply(&mut d, root, &id, false).unwrap();
        let mut visible = sample(1120, Some(1), &s, &still);
        d.project(root, source, &mut visible);
        assert_eq!(visible["report"]["level"], "critical");
        apply(&mut d, root, &id, true).unwrap();
        let pending = sample(1140, Some(50), &s, &visible);
        let mut back = sample(1200, Some(50), &s, &pending);
        d.project(root, source, &mut back);
        assert_eq!(back["events"][0]["kind"], "recovery");
        assert!(d.hidden.is_empty());
        let again = sample(1220, Some(1), &s, &back);
        let mut next = sample(1280, Some(2), &s, &again);
        d.project(root, source, &mut next);
        assert_eq!(next["report"]["level"], "critical");
        assert_ne!(d.entries[0]["id"], id);
        assert_eq!(apply(&mut d, root, &id, true), Err(Refusal::Conflict));
    }
    #[test]
    fn more_docker_failures_reopen_a_hidden_warning_even_at_the_same_level() {
        let dir = temp();
        let root = dir.path();
        let source = Some([6; 32]);
        let mut s = nas();
        s.modules = vec![Module::new("dockhand"), Module::new("alerts")];
        let frame = |at, running: Option<u32>, unhealthy, prior: &Value| {
            let input = json!({"timestamp":at, "observed":{"maintenance":at},
                "status":{"dockhand":{"state":if running.is_some(){"fresh"}else{"partial"},
                "attempt":at,"lastSuccess":at}},
                "maintenance":{"total":5,"running":running,"unhealthy":unhealthy}});
            report::build(&input, &s, prior)
        };
        let mut d = Display::open(root).unwrap();
        let initial = frame(1000, Some(4), 0, &Value::Null);
        let mut result = frame(1060, Some(4), 0, &initial);
        d.project(root, source, &mut result);
        let id = d.entries[0]["id"].as_str().unwrap().to_owned();
        apply(&mut d, root, &id, true).unwrap();
        let mut d = Display::open(root).unwrap();
        let mut stable = frame(1090, Some(4), 0, &result);
        d.project(root, source, &mut stable);
        assert!(stable["report"]["incidents"].as_array().unwrap().is_empty());
        let mut more = frame(1120, Some(4), 1, &stable);
        d.project(root, source, &mut more);
        assert_eq!(more["report"]["level"], "warning");
        assert_eq!(more["report"]["incidents"][0]["module"], "dockhand");
        assert_eq!(more["events"], json!([]));
        assert!(d.hidden.is_empty());
        assert_eq!(apply(&mut d, root, &id, true), Err(Refusal::Conflict));
        let next = d.entries[0]["id"].as_str().unwrap().to_owned();
        assert_ne!(next, id);
        apply(&mut d, root, &next, true).unwrap();
        for (at, running, errors) in [(1150, None, 1), (1180, Some(4), 1), (1210, Some(4), 0)] {
            more = frame(at, running, errors, &more);
            d.project(root, source, &mut more);
            assert_eq!(d.entries[0]["id"], next);
            assert_eq!(d.entries[0]["masquee"], true);
            assert_eq!(more["events"], json!([]));
        }
        let mut again = frame(1240, Some(3), 0, &more);
        d.project(root, source, &mut again);
        assert_eq!(again["report"]["level"], "warning");
        assert!(!again["report"].to_string().contains("docker_"));
        assert!(!again["facts"].to_string().contains("docker_"));
        let wait = frame(1270, Some(5), 0, &again);
        let back = frame(1330, Some(5), 0, &wait);
        assert_eq!(back["events"][0]["kind"], "recovery");
        assert_eq!(back["events"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn escalation_rule_change_and_other_incident_are_visible() {
        let dir = temp();
        let root = dir.path();
        let source = Some([1; 32]);
        let mut s = nas();
        let mut d = Display::open(root).unwrap();
        let mut warning = incident(&s, 12);
        d.project(root, source, &mut warning);
        let id = d.entries[0]["id"].as_str().unwrap().to_owned();
        apply(&mut d, root, &id, true).unwrap();
        let high = sample(1080, Some(1), &s, &warning);
        let mut urgent = sample(1140, Some(1), &s, &high);
        d.project(root, source, &mut urgent);
        assert_eq!(urgent["report"]["level"], "critical");
        assert_ne!(d.entries[0]["id"], id);
        assert!(d.hidden.is_empty());
        let id = d.entries[0]["id"].as_str().unwrap().to_owned();
        apply(&mut d, root, &id, true).unwrap();
        let mut other = urgent.clone();
        other["report"]["incidents"]
            .as_array_mut()
            .unwrap()
            .push(json!({
            "title":"Autre","text":"Deuxième alerte","level":"warning","module":"dsm"}));
        other["_incidentCodes"]
            .as_array_mut()
            .unwrap()
            .push(json!("dsm"));
        d.project(root, source, &mut other);
        assert_eq!(other["report"]["level"], "warning");
        assert_eq!(other["report"]["summary"], "Deuxième alerte");
        s.alertes.seuils[0].critique = 96;
        let pending = sample(1160, Some(1), &s, &urgent);
        let mut new = sample(1220, Some(1), &s, &pending);
        d.project(root, source, &mut new);
        assert_eq!(new["report"]["level"], "critical");
        assert_ne!(d.entries[0]["id"], id);
        assert!(d.hidden.is_empty());
    }
    #[test]
    fn never_use_foreign_or_invalid_marks() {
        let dir = temp();
        let root = dir.path();
        let target = root.join("config.yaml");
        fs::write(&target, b"intact").unwrap();
        symlink(&target, root.join(FILE)).unwrap();
        assert!(Display::open(root).is_none());
        assert!(save(root, &Marks::new()).is_err());
        assert_eq!(fs::read(target).unwrap(), b"intact");
        fs::remove_file(root.join(FILE)).unwrap();
        fs::write(root.join(FILE), br#"["short"]"#).unwrap();
        fs::set_permissions(root.join(FILE), fs::Permissions::from_mode(0o600)).unwrap();
        assert!(Display::open(root).is_none());
    }
}
