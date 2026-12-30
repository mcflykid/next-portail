use crate::{
    Context, Result,
    files::{Output, directory, read},
    modules::{PLUGINS, Reader},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
    sync::Arc,
};

#[derive(Clone)]
pub struct Task {
    pub read: Reader,
    pub interval: u64,
    pub owners: BTreeSet<&'static str>,
}
pub type Plan = BTreeMap<&'static str, Task>;
type Signature = Vec<(String, u64, i64, i64, u64)>;
#[derive(Default)]
pub struct Catalog {
    warnings: BTreeMap<String, &'static str>,
    entries: BTreeMap<String, (Signature, Value, String)>,
}
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}
fn asset(name: &str) -> bool {
    matches!(name, "style.css" | "widget.js" | "module.json")
        || name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty()
                && matches!(ext, "svg" | "png")
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        })
}
fn entries(path: &Path) -> Result<Vec<String>> {
    fs::read_dir(path)
        .map_err(|_| "directory")?
        .map(|e| {
            e.map(|e| e.file_name().to_string_lossy().into_owned())
                .map_err(|_| "directory")
        })
        .collect()
}
fn project(
    dir: &Path,
    id: &str,
    out: &mut Output,
    prior: Option<&(Signature, Value, String)>,
    ctx: &Context,
) -> Result<(Signature, Value, String)> {
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("invalid");
    }
    let mut sig = Vec::new();
    // Un retrait pendant le scan concerne cette source seule. Les erreurs
    // de lecture de la racine ou d'écriture de la sortie restent distinctes.
    let names = entries(dir).map_err(|_| "read")?;
    if !names.iter().any(|name| name == "module.json") {
        return Err("manifest");
    }
    for name in names.into_iter().filter(|n| asset(n)) {
        let m = dir.join(&name).symlink_metadata().map_err(|_| "missing")?;
        if name == "module.json" && !m.is_file() {
            return Err("manifest");
        }
        if !m.is_file() || m.len() > 2097152 {
            return Err("invalid");
        }
        sig.push((name, m.ino(), m.ctime(), m.ctime_nsec(), m.len()));
    }
    sig.sort();
    let target = out.root.join("modules").join(id);
    if let Some((old, spec, encoded)) = prior
        && *old == sig
        && target.symlink_metadata().is_ok_and(|m| m.is_dir())
        && out.unchanged(&target.join("module.json"))
        && sig.iter().all(|(name, ..)| {
            !matches!(name.as_str(), "widget.js" | "style.css") && spec["icon"] != name.as_str()
                || out.unchanged(&target.join(name))
        })
    {
        return Ok((sig, spec.clone(), encoded.clone()));
    }
    let mut spec: Value =
        serde_json::from_slice(&read(&dir.join("module.json"), 24576)?).map_err(|_| "invalid")?;
    if !spec.is_object() {
        return Err("invalid");
    }
    if ctx.appdata.is_some() {
        // Les deux cadrans structurants sont livrés avec le binaire. Les seules
        // personnalisations à chaud passent par le YAML, après cette vérification.
        let native = match id {
            "clock" => Some(include_bytes!("../site/modules/clock/module.json").as_slice()),
            "weather" => Some(include_bytes!("../site/modules/weather/module.json").as_slice()),
            _ => None,
        };
        if let Some(bytes) = native
            && serde_json::from_slice::<Value>(bytes).map_err(|_| "native module")? != spec
        {
            return Err("native module");
        }
    }
    // Ces champs ne peuvent provenir que du document validé. Un manifeste
    // tiers ne peut pas fournir un objet arbitraire au registre public.
    for key in ["placement", "interface", "category", "size", "color"] {
        spec.as_object_mut().ok_or("invalid")?.remove(key);
    }
    crate::config::configure(ctx, id, &mut spec)?;
    let mut public = json!({});
    for key in [
        "name",
        "url",
        "icon",
        "access",
        "order",
        "portrait",
        "short",
        "dial",
        "refreshSeconds",
        "category",
        "color",
        "size",
        "placement",
        "interface",
    ] {
        if let Some(v) = spec.get(key) {
            public[key] = v.clone()
        }
    }
    if ctx.simulated() && public["url"].is_string() {
        public["url"] = json!(format!("https://{id}.example.invalid/"))
    }
    let mut files = vec![];
    if let Some(icon) = spec.get("icon") {
        let icon = crate::string(icon)?;
        // Respecter la casse de l'inventaire et les chemins minuscules servis par Caddy.
        if !(icon.ends_with(".png") || icon.ends_with(".svg"))
            || icon.bytes().any(|c| c.is_ascii_uppercase())
            || !sig.iter().any(|(name, ..)| name == icon)
        {
            return Err("invalid");
        }
        files.push(icon);
    } else if spec["url"].is_string() {
        return Err("invalid");
    }
    let mut assets = Vec::new();
    for filename in ["widget.js", "style.css"] {
        if sig.iter().any(|(name, ..)| name == filename) {
            assets.push(filename);
            files.push(filename)
        }
    }
    // Un dernier fichier illisible doit laisser toute la révision précédente intacte.
    let mut staged = Vec::with_capacity(files.len());
    let mut digest = Sha256::new();
    for name in &files {
        let bytes = read(&dir.join(name), 2097152)?;
        digest.update(&bytes);
        staged.push((name, bytes));
    }
    for (name, ino, sec, nanos, len) in &sig {
        let m = dir.join(name).symlink_metadata().map_err(|_| "missing")?;
        if (m.ino(), m.ctime(), m.ctime_nsec(), m.len()) != (*ino, *sec, *nanos, *len) {
            return Err("read");
        }
    }
    directory(&target)?;
    let mut retired = Vec::new();
    for old in entries(&target)? {
        if old == "module.json" || files.contains(&old.as_str()) {
            continue;
        }
        // Sur un volume insensible à la casse, Output::write pourrait réutiliser
        // un alias identique, puis le nettoyage supprimerait le fichier attendu.
        if old.eq_ignore_ascii_case("module.json")
            || files.iter().any(|name| name.eq_ignore_ascii_case(&old))
        {
            out.remove(&format!("modules/{id}/{old}"))?;
        } else if asset(&old) {
            retired.push(old);
        }
    }
    for (name, bytes) in staged {
        out.write(&format!("modules/{id}/{name}"), &bytes)?;
    }
    public["revision"] = json!(&format!("{:x}", digest.finalize())[..16]);
    public["assets"] = json!(assets);
    out.write(
        &format!("modules/{id}/module.json"),
        public.to_string().as_bytes(),
    )?;
    for old in retired {
        out.remove(&format!("modules/{id}/{old}"))?
    }
    Ok((sig, spec, STANDARD.encode(public.to_string())))
}
impl Catalog {
    pub(crate) fn public_files(&self) -> Vec<String> {
        let mut files = Vec::new();
        for (id, (signature, spec, _)) in &self.entries {
            for (file, ..) in signature {
                if matches!(file.as_str(), "module.json" | "style.css" | "widget.js")
                    || spec["icon"] == file.as_str()
                {
                    files.push(format!("modules/{id}/{file}"));
                }
            }
        }
        files
    }

    pub fn invalidate(&mut self) {
        self.entries.clear();
    }

    pub fn scan(&mut self, root: &Path, ctx: &mut Context, out: &mut Output) -> Result<Plan> {
        let mut next = BTreeMap::new();
        let mut warnings = BTreeMap::new();
        let mut text = "catalog-v1\n".to_string();
        let mut ids = entries(root)?;
        ids.sort();
        for id in ids.into_iter().filter(|s| valid(s)) {
            let item = match project(&root.join(&id), &id, out, self.entries.get(&id), ctx) {
                Ok(item) => item,
                Err("disabled") => continue,
                Err(reason @ ("manifest" | "link" | "unconfigured" | "refresh")) => {
                    if self.warnings.get(&id) != Some(&reason) {
                        if reason == "manifest" {
                            eprintln!("Module ignoré, fichier module.json absent ou non conforme.");
                        } else {
                            eprintln!("Module {id} ignoré, vérifier ses paramètres ({reason}).");
                        }
                    }
                    warnings.insert(id, reason);
                    continue;
                }
                Err("invalid" | "missing" | "read")
                    if root.join(&id).join("module.json").is_file()
                        && root.join(&id).symlink_metadata().is_ok_and(|m| m.is_dir()) =>
                {
                    let Some(last) = self.entries.get(&id) else {
                        continue;
                    };
                    last.clone()
                }
                Err("invalid" | "missing" | "read") => continue,
                Err(e) => return Err(e),
            };
            text.push_str(&format!("{id} {}\n", item.2));
            next.insert(id, item);
        }
        // Les deux cadrans intégrés portent le calendrier, le thème et la météo.
        // Un retrait de leurs fichiers n’est jamais une désactivation volontaire.
        if ctx.appdata.is_some() {
            for id in ["clock", "weather"] {
                let (signature, spec, _) = next.get(id).ok_or("native module")?;
                if spec["dial"][0] != id
                    || !["widget.js", "style.css"].iter().all(|required| {
                        signature
                            .iter()
                            .any(|(name, .., bytes)| name == required && *bytes > 0)
                    })
                {
                    return Err("native module");
                }
            }
        }
        out.write("portal/modules.txt", text.as_bytes())?;
        for id in entries(&out.root.join("modules"))? {
            if !valid(&id) || next.contains_key(&id) {
                continue;
            }
            let dir = out.root.join("modules").join(&id);
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                continue;
            }
            for filename in entries(&dir)?.into_iter().filter(|s| asset(s)) {
                out.remove(&format!("modules/{id}/{filename}"))?
            }
            if entries(&dir)?.is_empty() {
                fs::remove_dir(dir).map_err(|_| "directory")?
            }
        }
        self.warnings = warnings;
        self.entries = next;
        ctx.active = Some(Arc::new(self.entries.keys().cloned().collect()));
        ctx.capture_poster_scope();
        let mut plan = Plan::new();
        for p in PLUGINS {
            let Some((_, spec, _)) = self.entries.get(p.id) else {
                continue;
            };
            let Some(sources) = spec["sources"].as_array() else {
                continue;
            };
            for &(key, min) in p.sources {
                if !sources.iter().any(|k| k == key) || !(p.active)(ctx, key) {
                    continue;
                }
                let interval = spec["refreshSeconds"]
                    .as_i64()
                    .unwrap_or(30)
                    .clamp(min as i64, 1800) as u64;
                let task = plan.entry(key).or_insert_with(|| Task {
                    read: p.read,
                    interval,
                    owners: BTreeSet::new(),
                });
                task.interval = task.interval.min(interval);
                task.owners.insert(p.id);
            }
        }
        ctx.owners = Some(Arc::new(
            plan.iter()
                .flat_map(|(&key, task)| task.owners.iter().map(move |&id| (key, id)))
                .collect(),
        ));
        Ok(plan)
    }
}

#[test]
fn disabled_module_never_touches_the_output_directory() {
    let root = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let mut ctx = Context::network();
    let mut out = Output::open(dest.path(), false).unwrap();
    let mut catalog = Catalog::default();
    let id = "unselected-fixture";
    fs::create_dir(root.path().join(id)).unwrap();
    fs::write(root.path().join(id).join("module.json"), "{}").unwrap();
    // Même un répertoire créé puis aussitôt supprimé modifie la date du parent.
    let modules = fs::File::open(dest.path().join("modules")).unwrap();
    modules
        .set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    let before = modules.metadata().unwrap().modified().unwrap();
    for _ in 0..2 {
        let plan = catalog.scan(root.path(), &mut ctx, &mut out).unwrap();
        assert!(plan.is_empty());
        assert!(!ctx.enabled(id));
        assert!(!dest.path().join("modules").join(id).exists());
        assert_eq!(modules.metadata().unwrap().modified().unwrap(), before);
    }
}

#[test]
fn repairs_modified_projection_without_source_change() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let ctx = Context::mock(1, |_, _| Err("unavailable"));
    let mut out = Output::open(dest.path(), true).unwrap();
    std::fs::write(source.path().join("module.json"), "{}").unwrap();
    std::fs::write(source.path().join("widget.js"), "valid").unwrap();
    let previous = project(source.path(), "clock", &mut out, None, &ctx).unwrap();
    let path = dest.path().join("modules/clock/widget.js");
    std::fs::write(&path, "wrong").unwrap();
    project(source.path(), "clock", &mut out, Some(&previous), &ctx).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), "valid");
}
