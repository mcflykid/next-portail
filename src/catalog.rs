use crate::{
    Context, Result,
    files::{Output, directory, read},
    journal,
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
    time::Instant,
};

#[derive(Clone)]
pub struct Task {
    pub read: Reader,
    pub interval: u64,
    pub owners: BTreeSet<&'static str>,
}
pub type Plan = BTreeMap<&'static str, Task>;
type Signature = Vec<(String, u64, i64, i64, u64)>;
// Le nom d’origine reste privé. Seuls les fichiers associés à un module
// visible ou au fond choisi peuvent provoquer un nouveau décodage.
fn art_signature(ctx: &Context, id: &str) -> Signature {
    let (Some(root), Some(settings)) = (&ctx.appdata, &ctx.settings) else {
        return Vec::new();
    };
    if !settings.modules.iter().any(|m| m.id == id) {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut watch = |dir: &str, name: &str| {
        let folder = root.join(dir);
        if folder.symlink_metadata().is_ok_and(|m| m.is_dir())
            && let Ok(m) = folder.join(name).symlink_metadata()
            && (dir.is_empty() || (m.is_file() && m.nlink() == 1))
        {
            result.push((
                format!("{dir}/{name}"),
                m.ino(),
                m.ctime(),
                m.ctime_nsec(),
                m.len(),
            ));
        }
    };
    // L'horloge porte les choix publics de la page, jamais une icône de cadran.
    if id == "clock" {
        for name in ["logo.webp", "logo.png", "logo.next"] {
            watch("", name);
        }
        if let Some(name) = &settings.apparence.image_fond {
            watch("backgrounds", name);
        }
    } else {
        for ext in ["svg", "png", "webp"] {
            watch("icons", &format!("{id}.{ext}"))
        }
    }
    result
}

#[derive(Clone)]
struct Entry {
    signature: Signature,
    personal: Signature,
    files: Vec<String>,
    spec: Value,
    encoded: String,
}

#[derive(Default)]
pub struct Catalog {
    warnings: BTreeMap<String, &'static str>,
    entries: BTreeMap<String, Entry>,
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
fn projected_asset(name: &str) -> bool {
    asset(name)
        || name
            .strip_prefix("background-")
            .and_then(|s| s.strip_suffix(".jpg"))
            .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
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
    prior: Option<&Entry>,
    ctx: &Context,
    mut personal: Signature,
) -> Result<Entry> {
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
    if let Some(old) = prior
        && old.signature == sig
        && old.personal == personal
        && target.symlink_metadata().is_ok_and(|m| m.is_dir())
        && old
            .files
            .iter()
            .all(|name| out.unchanged(&target.join(name)))
    {
        return Ok(old.clone());
    }
    let mut spec: Value =
        serde_json::from_slice(&read(&dir.join("module.json"), 24576)?).map_err(|_| "invalid")?;
    if !spec.is_object() {
        return Err("invalid");
    }
    if ctx.appdata.is_some() {
        // Les cadrans structurants sont livrés avec le binaire. Les seules
        // personnalisations à chaud passent par le YAML, après cette vérification.
        let native = match id {
            "cpu" if ctx.monitoring() => {
                Some(include_bytes!("../site/modules/cpu/module.json").as_slice())
            }
            "ram" if ctx.monitoring() => {
                Some(include_bytes!("../site/modules/ram/module.json").as_slice())
            }
            "storage" if ctx.monitoring() => {
                Some(include_bytes!("../site/modules/storage/module.json").as_slice())
            }
            "raid" if ctx.monitoring() => {
                Some(include_bytes!("../site/modules/raid/module.json").as_slice())
            }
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
    // Le manifeste ne choisit ni la route privée ni ses bénéficiaires.
    if ctx.monitoring() {
        match id {
            "cpu" | "ram" | "storage" | "raid" => public["monitoring"] = json!(true),
            "alerts" => public["acknowledgements"] = json!(true),
            _ => {}
        }
    }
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
        staged.push(((*name).to_owned(), bytes));
    }
    for (name, ino, sec, nanos, len) in &sig {
        let m = dir.join(name).symlink_metadata().map_err(|_| "missing")?;
        if (m.ino(), m.ctime(), m.ctime_nsec(), m.len()) != (*ino, *sec, *nanos, *len) {
            return Err("read");
        }
    }
    if (id == "clock" || !personal.is_empty())
        && let (Some(root), Some(settings)) = (&ctx.appdata, &ctx.settings)
    {
        let artwork = if id == "clock" {
            settings
                .apparence
                .image_fond
                .as_deref()
                .and_then(|file| crate::personal_art::background(root, file))
                .map(|art| ("background", "background", art))
        } else {
            crate::personal_art::icon(root, id).map(|art| ("customIcon", "custom", art))
        };
        let brand = if id == "clock" {
            crate::personal_art::brand(root)
        } else {
            None
        };
        let mut append = |key: &str, stem: &str, art: crate::personal_art::Art| -> Result<()> {
            let hash = format!("{:x}", Sha256::digest(&art.bytes));
            let name = format!("{stem}-{}.{}", &hash[..16], art.ext);
            if staged.iter().any(|(file, _)| file == &name) {
                return Err("invalid");
            }
            public[key] = json!(&name);
            digest.update(&art.bytes);
            staged.push((name, art.bytes));
            Ok(())
        };
        // Une édition en cours d'une image facultative ne doit jamais
        // écarter le module natif, même à la toute première génération.
        if personal != art_signature(ctx, id) {
            personal.clear();
        } else {
            if let Some((key, stem, art)) = artwork {
                append(key, stem, art)?;
            }
            match brand {
                Some(crate::personal_art::Brand::Custom(art)) => append("brand", "logo", art)?,
                Some(crate::personal_art::Brand::Next) => {
                    public["brand"] = json!("next");
                    digest.update(b"portal-brand-next");
                }
                None => {}
            }
        }
    }
    let mut owned: Vec<String> = staged.iter().map(|(name, _)| name.clone()).collect();
    owned.push("module.json".to_string());
    directory(&target)?;
    let mut retired = Vec::new();
    for old in entries(&target)? {
        if owned.contains(&old) {
            continue;
        }
        // Sur un volume insensible à la casse, Output::write pourrait réutiliser
        // un alias identique, puis le nettoyage supprimerait le fichier attendu.
        if owned.iter().any(|name| name.eq_ignore_ascii_case(&old)) {
            out.remove(&format!("modules/{id}/{old}"))?;
        } else if projected_asset(&old) {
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
    Ok(Entry {
        signature: sig,
        personal,
        files: owned,
        spec,
        encoded: STANDARD.encode(public.to_string()),
    })
}
impl Catalog {
    pub(crate) fn public_files(&self) -> Vec<String> {
        self.entries
            .iter()
            .flat_map(|(id, entry)| {
                entry
                    .files
                    .iter()
                    .map(move |file| format!("modules/{id}/{file}"))
            })
            .collect()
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
            let start = Instant::now();
            let item = match project(
                &root.join(&id),
                &id,
                out,
                self.entries.get(&id),
                ctx,
                art_signature(ctx, &id),
            ) {
                Ok(item) => item,
                Err("disabled") => continue,
                Err(reason @ ("manifest" | "link" | "unconfigured" | "refresh")) => {
                    if self.warnings.get(&id) != Some(&reason) {
                        journal::catalog(start.elapsed(), reason);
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
            text.push_str(&format!("{id} {}\n", item.encoded));
            next.insert(id, item);
        }
        // Les deux cadrans intégrés portent le calendrier, le thème et la météo.
        // Un retrait de leurs fichiers n’est jamais une désactivation volontaire.
        if ctx.appdata.is_some() {
            for id in ["clock", "weather"] {
                let Entry {
                    signature, spec, ..
                } = next.get(id).ok_or("native module")?;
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
        if ctx.monitoring() {
            for id in ["cpu", "ram", "storage", "raid"] {
                if id == "raid"
                    && !ctx
                        .settings
                        .as_ref()
                        .is_some_and(|s| s.modules.iter().any(|m| m.id == id))
                {
                    continue;
                }
                let entry = next.get(id).ok_or("native module")?;
                if entry.spec["dial"][0] != id
                    || !entry
                        .signature
                        .iter()
                        .any(|(name, .., size)| name == "widget.js" && *size > 0)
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
            for filename in entries(&dir)?.into_iter().filter(|s| projected_asset(s)) {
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
            let Some(Entry { spec, .. }) = self.entries.get(p.id) else {
                continue;
            };
            let Some(sources) = spec["sources"].as_array() else {
                continue;
            };
            for &(key, min) in p.sources {
                if !sources.iter().any(|k| k == key)
                    || (ctx.inputs.is_some() && !crate::origins::allowed(ctx, key, p.id, spec))
                    || !(p.active)(ctx, key)
                {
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
    let previous = project(source.path(), "clock", &mut out, None, &ctx, vec![]).unwrap();
    let path = dest.path().join("modules/clock/widget.js");
    std::fs::write(&path, "wrong").unwrap();
    project(
        source.path(),
        "clock",
        &mut out,
        Some(&previous),
        &ctx,
        vec![],
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), "valid");
}

#[test]
fn replacing_a_personal_file_during_the_initial_scan_keeps_the_native_dial() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let mut ctx = Context::offline();
    ctx.settings = Some(Arc::new(
        crate::appdata::validate(crate::settings::EXAMPLE.as_bytes()).unwrap(),
    ));
    ctx.appdata = Some(source.path().to_owned());
    let mut out = Output::open(dest.path(), true).unwrap();
    let icons = source.path().join("icons");
    fs::create_dir(&icons).unwrap();
    let name = icons.join("weather.svg");
    fs::write(&name, b"en cours").unwrap();
    for color in ["red", "blue"] {
        let stale = art_signature(&ctx, "weather");
        fs::write(&name,format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="13" fill="{color}"/></svg>"#)).unwrap();
        let dir = Path::new("site/modules/weather");
        let entry = project(dir, "weather", &mut out, None, &ctx, stale).unwrap();
        let data = |entry: &Entry| {
            serde_json::from_slice::<Value>(&STANDARD.decode(&entry.encoded).unwrap()).unwrap()
        };
        assert_eq!(data(&entry)["dial"][0], "weather");
        assert!(data(&entry).get("customIcon").is_none());
        let next = project(
            dir,
            "weather",
            &mut out,
            Some(&entry),
            &ctx,
            art_signature(&ctx, "weather"),
        )
        .unwrap();
        assert!(data(&next)["customIcon"].is_string());
    }
}
