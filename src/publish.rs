//! Caddy ne sert que « current ». Une configuration ne devient visible qu’après
//! la préparation du catalogue, des ressources et de l’index de la même génération.
use crate::{
    Context, Result,
    catalog::Catalog,
    engine::CORE_FILES,
    files,
    state::{SHEETS, expected},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

const SLOTS: [&str; 2] = [".public-a", ".public-b"];
const MARKER: &[u8] = b"next-portal-public-v1";

pub(crate) struct Publisher {
    root: PathBuf,
    active: Option<usize>,
    catalog: Vec<u8>,
    sheets: BTreeMap<&'static str, Sheet>,
}

#[derive(Clone)]
struct Sheet {
    input: String,
    revision: String,
    file: (u64, i64, i64),
}

fn slot(root: &Path, active: usize) -> PathBuf {
    root.join(SLOTS[active]).join("site")
}

fn previous(root: &Path, name: &str) -> Result<Option<usize>> {
    let path = root.join(name);
    let link = match fs::read_link(path) {
        Ok(path) => path,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => return Err("foreign projection"),
    };
    (0..2)
        .find(|i| link == slot(Path::new(""), *i))
        .map(Some)
        .ok_or("foreign projection")
}

fn owned(folder: &Path) -> Result<()> {
    if !folder.symlink_metadata().is_ok_and(|m| m.is_dir())
        || files::read(&folder.join(".owner"), 64)? != MARKER
    {
        return Err("foreign projection");
    }
    Ok(())
}

fn clear(root: &Path, index: usize) -> Result<()> {
    let path = root.join(SLOTS[index]);
    if path
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return Ok(());
    }
    owned(&path)?;
    // Même interrompue au milieu de l’effacement, une ancienne génération
    // privée ne peut plus immobiliser le prochain emplacement.
    let retired = files::temporary(root, "retired")?;
    files::publish_new(&path, &retired).map_err(|_| "projection cleanup")?;
    fs::remove_dir_all(retired).map_err(|_| "projection cleanup")
}

fn atomic(target: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let temp = files::temporary(target, name)?;
    let mut file = fs::File::create_new(&temp).map_err(|_| "projection")?;
    let result = file
        .write_all(bytes)
        .and_then(|_| fs::rename(&temp, target.join(name)));
    if result.is_err() {
        let _ = fs::remove_file(temp);
        return Err("projection");
    }
    Ok(())
}

impl Publisher {
    pub fn new(root: &Path) -> Result<Self> {
        let active = previous(root, "current")?;
        if let Some(i) = active {
            owned(&root.join(SLOTS[i]))?;
            if !slot(root, i).symlink_metadata().is_ok_and(|m| m.is_dir()) {
                return Err("foreign projection");
            }
        }
        if previous(root, ".switch")?.is_some() {
            fs::remove_file(root.join(".switch")).map_err(|_| "projection")?;
        }
        Ok(Self {
            root: root.to_owned(),
            active,
            catalog: vec![],
            sheets: BTreeMap::new(),
        })
    }

    fn prepare(&self, index: usize, catalog: &Catalog) -> Result<PathBuf> {
        clear(&self.root, index)?;
        // Il n’existe aucun instant où le nom définitif contient un marqueur
        // incomplet. Les temporaires interrompus ne sont jamais adoptés.
        let draft = files::temporary(&self.root, "draft")?;
        fs::create_dir(&draft).map_err(|_| "projection")?;
        let marked = fs::File::create_new(draft.join(".owner"))
            .and_then(|mut f| f.write_all(MARKER))
            .and_then(|_| fs::create_dir(draft.join("site")))
            .and_then(|_| files::publish_new(&draft, &self.root.join(SLOTS[index])));
        if marked.is_err() {
            let _ = fs::remove_dir_all(draft);
            return Err("projection");
        }
        let site = slot(&self.root, index);
        let files = catalog.public_files();
        for name in CORE_FILES
            .iter()
            .copied()
            .chain(["portal/modules.txt"])
            .chain(files.iter().map(String::as_str))
        {
            let bytes = files::read(&self.root.join(name), 4 * 1024 * 1024)?;
            let target = site.join(name);
            fs::create_dir_all(target.parent().ok_or("projection")?).map_err(|_| "projection")?;
            fs::File::create_new(&target)
                .and_then(|mut f| f.write_all(&bytes))
                .map_err(|_| "projection")?;
        }
        Ok(site)
    }

    fn reusable(&self, name: &str, input: &str) -> Option<&Sheet> {
        let old = self.sheets.get(name)?;
        let meta = slot(&self.root, self.active?)
            .join(name)
            .symlink_metadata()
            .ok()?;
        (old.input == input && meta.is_file() && files::identity(&meta) == old.file).then_some(old)
    }

    pub fn publish(
        &mut self,
        ctx: &Context,
        catalog: &Catalog,
        public: &mut Value,
        changed: bool,
    ) -> Result<()> {
        let registry = files::read(&self.root.join("portal/modules.txt"), 4 * 1024 * 1024)?;
        let refresh = changed || self.active.is_none() || self.catalog != registry;
        // Un index seul peut être remplacé en place. Dès qu’une fiche change,
        // disparaît ou n’est plus intacte, préparer une génération complète.
        let switching = refresh
            || SHEETS
                .iter()
                .any(|&(key, name)| match expected(public, key) {
                    Some(input) => self.reusable(name, input).is_none(),
                    None => {
                        self.sheets.contains_key(name)
                            || self.active.is_some_and(|i| {
                                slot(&self.root, i).join(name).symlink_metadata().is_ok()
                            })
                    }
                });
        let index = if switching {
            self.active.map_or(0, |i| 1 - i)
        } else {
            self.active.ok_or("projection")?
        };
        let site = if switching {
            self.prepare(index, catalog)?
        } else {
            slot(&self.root, index)
        };
        let mut next = BTreeMap::new();
        for (key, name) in SHEETS {
            let Some(rev) = expected(public, key) else {
                continue;
            };
            let path = site.join(name);
            let published = if !refresh && let Some(old) = self.reusable(name, rev) {
                let mut same = old.clone();
                if switching {
                    let source = slot(&self.root, self.active.ok_or("projection")?).join(name);
                    let bytes = files::read(&source, 64 * 1024 * 1024)?;
                    if format!("{:x}", Sha256::digest(&bytes))[..20] != same.revision {
                        return Err("integrity");
                    }
                    atomic(&site, name, &bytes)?;
                    same.file =
                        files::identity(&path.symlink_metadata().map_err(|_| "projection")?);
                }
                same
            } else {
                if !switching {
                    return Err("integrity");
                }
                let bytes = files::read(&self.root.join(name), 64 * 1024 * 1024)?;
                if &format!("{:x}", Sha256::digest(&bytes))[..20] != rev {
                    return Err("integrity");
                }
                let source = serde_json::from_slice(&bytes).map_err(|_| "integrity")?;
                let view = crate::sheets::project(ctx, key, &source)?;
                let bytes = serde_json::to_vec(&view).map_err(|_| "projection")?;
                atomic(&site, name, &bytes)?;
                Sheet {
                    input: rev.to_owned(),
                    revision: format!("{:x}", Sha256::digest(&bytes))[..20].to_owned(),
                    file: files::identity(&path.symlink_metadata().map_err(|_| "projection")?),
                }
            };
            let version = if key == "weather" {
                &mut public["weatherRevision"]
            } else {
                &mut public["versions"][key]
            };
            *version = Value::String(published.revision.clone());
            next.insert(name, published);
        }
        atomic(
            &site,
            "cadrans.json",
            &serde_json::to_vec(&*public).map_err(|_| "projection")?,
        )?;
        if switching {
            let link = self.root.join(".switch");
            symlink(slot(Path::new(""), index), &link).map_err(|_| "projection")?;
            if fs::rename(&link, self.root.join("current")).is_err() {
                let _ = fs::remove_file(link);
                return Err("projection");
            }
            let retired = self.active.replace(index);
            self.catalog = registry;
            if let Some(i) = retired {
                // La bascule est faite. Un échec de nettoyage laisse l’ancienne
                // génération hors du site et sera repris au prochain changement.
                let _ = clear(&self.root, i);
            }
        }
        self.sheets = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in CORE_FILES.iter().copied().chain(["portal/modules.txt"]) {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name.as_bytes()).unwrap();
        }
        dir
    }

    fn snapshot(root: &Path, temp: i64) -> Value {
        let weather = serde_json::to_vec(&json!({"temp":temp})).unwrap();
        // La fiche publique ne doit varier qu’avec l’effectif des sessions.
        let rows = vec![json!({"title":format!("Film {temp}")}); (temp % 3 + 1) as usize];
        let sessions = serde_json::to_vec(&rows).unwrap();
        fs::write(root.join("meteo.json"), &weather).unwrap();
        fs::write(root.join("details-plex.json"), &sessions).unwrap();
        let revision = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes))[..20].to_owned();
        json!({"timestamp":temp,"weatherRevision":revision(&weather),"versions":{"plex":revision(&sessions)}})
    }

    fn assert_snapshot(root: &Path, temp: i64) {
        let file = |name: &str| fs::read(root.join("current").join(name)).unwrap();
        let index: Value = serde_json::from_slice(&file("cadrans.json")).unwrap();
        assert_eq!(index["timestamp"], temp);
        for (key, name) in [("weather", "meteo.json"), ("plex", "details-plex.json")] {
            let bytes = file(name);
            let revision = format!("{:x}", Sha256::digest(&bytes));
            assert_eq!(expected(&index, key).unwrap(), &revision[..20]);
            let data: Value = serde_json::from_slice(&bytes).unwrap();
            match key {
                "weather" => assert_eq!(data["temp"], temp),
                _ => assert_eq!(
                    data,
                    json!(vec![
                        json!({"title":"Session Plex"});
                        (temp % 3 + 1) as usize
                    ])
                ),
            }
        }
    }

    #[test]
    fn interrupted_sheet_update_never_mutates_the_active_generation() {
        let dir = workspace();
        let root = dir.path();
        let ctx = Context::offline();
        let catalog = Catalog::default();
        let mut publisher = Publisher::new(root).unwrap();
        publisher
            .publish(&ctx, &catalog, &mut snapshot(root, 15), false)
            .unwrap();
        let mut broken = snapshot(root, 16);
        fs::write(root.join("details-plex.json"), b"interrupted").unwrap();
        assert!(
            publisher
                .publish(&ctx, &catalog, &mut broken, false)
                .is_err()
        );
        assert_snapshot(root, 15);
        publisher
            .publish(&ctx, &catalog, &mut snapshot(root, 17), false)
            .unwrap();
        assert_snapshot(root, 17);
    }

    #[test]
    fn interrupted_index_write_cannot_drop_a_previously_announced_sheet() {
        let dir = workspace();
        let root = dir.path();
        let ctx = Context::offline();
        let catalog = Catalog::default();
        let mut publisher = Publisher::new(root).unwrap();
        publisher
            .publish(&ctx, &catalog, &mut snapshot(root, 15), false)
            .unwrap();
        // L’ancien moteur écrit dans current, le nouveau doit préparer ailleurs.
        fs::create_dir(root.join("current/.cadrans.json.new")).unwrap();
        fs::create_dir(root.join(".switch")).unwrap();
        let mut next = snapshot(root, 16);
        next["versions"] = json!({});
        assert!(publisher.publish(&ctx, &catalog, &mut next, false).is_err());
        assert_snapshot(root, 15);
        fs::remove_dir(root.join(".switch")).unwrap();
        publisher
            .publish(&ctx, &catalog, &mut snapshot(root, 17), false)
            .unwrap();
        assert_snapshot(root, 17);
    }

    #[test]
    fn an_interrupted_draft_and_a_retired_marker_do_not_undo_a_successful_switch() {
        let dir = workspace();
        let root = dir.path();
        let draft = root.join(".draft.1.1.0");
        fs::create_dir(&draft).unwrap();
        fs::write(draft.join(".owner"), b"partial").unwrap();
        let ctx = Context::offline();
        let catalog = Catalog::default();
        let mut p = Publisher::new(root).unwrap();
        p.publish(&ctx, &catalog, &mut snapshot(root, 15), false)
            .unwrap();
        let retired = root.join(SLOTS[p.active.unwrap()]).join(".owner");
        fs::write(&retired, b"foreign").unwrap();
        p.publish(&ctx, &catalog, &mut snapshot(root, 16), false)
            .unwrap();
        assert_snapshot(root, 16);
        assert_eq!(fs::read(retired).unwrap(), b"foreign");
        assert_eq!(fs::read(draft.join(".owner")).unwrap(), b"partial");
        let first = fs::read_link(root.join("current")).unwrap();
        p.publish(&ctx, &catalog, &mut snapshot(root, 16), false)
            .unwrap();
        assert_eq!(fs::read_link(root.join("current")).unwrap(), first);
    }

    #[test]
    fn foreign_directory_is_never_claimed_or_cleared() {
        let dir = workspace();
        let root = dir.path();
        let foreign = root.join(SLOTS[0]);
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join(".owner"), b"someone").unwrap();
        let mut publisher = Publisher::new(root).unwrap();
        assert!(
            publisher
                .publish(
                    &Context::offline(),
                    &Catalog::default(),
                    &mut snapshot(root, 18),
                    false
                )
                .is_err()
        );
        assert_eq!(fs::read(foreign.join(".owner")).unwrap(), b"someone");
        assert!(!root.join("current").exists());
    }
}
