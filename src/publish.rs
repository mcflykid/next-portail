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

fn clear(root: &Path, index: usize) -> Result<()> {
    let path = root.join(SLOTS[index]);
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() && files::read(&path.join(".owner"), 64)? == MARKER => {
            fs::remove_dir_all(path).map_err(|_| "projection cleanup")
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("foreign projection"),
    }
}

fn atomic(target: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let temp = target.join(format!(".{name}.new"));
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
        let folder = self.root.join(SLOTS[index]);
        fs::create_dir(&folder).map_err(|_| "projection")?;
        fs::File::create_new(folder.join(".owner"))
            .and_then(|mut f| f.write_all(MARKER))
            .map_err(|_| "projection")?;
        let site = folder.join("site");
        fs::create_dir(&site).map_err(|_| "projection")?;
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

    pub fn publish(
        &mut self,
        ctx: &Context,
        catalog: &Catalog,
        public: &mut Value,
        changed: bool,
    ) -> Result<()> {
        let registry = files::read(&self.root.join("portal/modules.txt"), 4 * 1024 * 1024)?;
        let switching = changed || self.active.is_none() || self.catalog != registry;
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
            if let Some(rev) = expected(public, key) {
                let path = site.join(name);
                let published = if !switching
                    && let Some(old) = self.sheets.get(name)
                    && old.input == rev
                    && path
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && files::identity(&m) == old.file)
                {
                    old.clone()
                } else {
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
            } else if !switching && self.sheets.contains_key(name) {
                fs::remove_file(site.join(name)).map_err(|_| "projection")?;
            }
        }
        atomic(
            &site,
            "cadrans.json",
            &serde_json::to_vec(&*public).map_err(|_| "projection")?,
        )?;
        if switching {
            let link = self.root.join(".switch");
            symlink(slot(Path::new(""), index), &link).map_err(|_| "projection")?;
            fs::rename(link, self.root.join("current")).map_err(|_| "projection")?;
            if let Some(retired) = self.active {
                clear(&self.root, retired)?;
            }
            self.active = Some(index);
            self.catalog = registry;
        }
        self.sheets = next;
        Ok(())
    }
}
