//! Collections privées sous appdata/themes. Seuls les pixels reconstruits sont
//! servis, exclusivement par identifiant installé et rang dans l'ordre privé.
use super::{identity, open_child, stamp, webp_frame};
use crate::settings::grid::DecorTheme;
use icu_normalizer::ComposingNormalizer;
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup as Group},
};
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::Cursor,
    os::unix::fs::{FileExt, MetadataExt},
    path::{Component, Path},
    sync::Arc,
};

const COUNT: usize = 36;
const SIDE: u32 = 362;
const MANIFEST_LIMIT: usize = 4096;
const FILE_LIMIT: usize = 600 * 1024;
const PACK_LIMIT: usize = 12 * 1024 * 1024;
const PACKS: usize = 12;
const ENTRIES: usize = 128;

#[derive(Clone, Default)]
pub(crate) struct Collections {
    names: BTreeMap<DecorTheme, String>,
    packs: BTreeMap<DecorTheme, Pack>,
}

#[derive(Clone)]
struct Pack {
    order: [u8; COUNT],
    frames: Vec<Frame>,
}

#[derive(Clone)]
struct Frame {
    digest: [u8; 32],
    bytes: Arc<[u8]>,
}

impl Collections {
    /// Les retraits et les erreurs d'accès font immédiatement perdre les anciens
    /// droits de lecture. Appeler au rechargement, hors du chemin de service HTTP.
    #[cfg(test)]
    fn refresh(&mut self, appdata: &Path) {
        *self = Self::scan(appdata, self, Origin::Isolated).unwrap_or_default();
    }

    /// Les deux collections livrées restent utilisables même si tout le
    /// catalogue personnel est absent ou invalide. Les deux espaces de noms
    /// sont disjoints, y compris si un des fichiers fournis a disparu.
    pub(crate) fn refresh_with_defaults(&mut self, appdata: &Path, site: &Path) {
        let mut next = Self::scan(site, self, Origin::BuiltIn).unwrap_or_default();
        if let Some(mut private) = Self::scan(appdata, self, Origin::Personal) {
            next.names.append(&mut private.names);
            next.packs.append(&mut private.packs);
        }
        *self = next;
    }

    pub(crate) fn names(&self) -> &BTreeMap<DecorTheme, String> {
        &self.names
    }

    pub(crate) fn selected(&self, wanted: &DecorTheme) -> Option<&str> {
        self.names
            .get_key_value(wanted)
            .or_else(|| self.names.get_key_value(&DecorTheme::default()))
            .or_else(|| self.names.first_key_value())
            .map(|(id, _)| id.id())
    }

    /// Le rang est celui de Projection::manifest_rank, à partir de 1.
    /// Le demandeur vérifie le thème actif avant toute réponse publique.
    pub(crate) fn image(&self, id: &DecorTheme, rank: usize) -> Option<&[u8]> {
        self.packs
            .get(id)?
            .frames
            .get(rank.checked_sub(1)?)
            .map(|f| f.bytes.as_ref())
    }

    /// Clés en ordre stable. La permutation est significative même si deux
    /// images sont identiques. Une simple retouche de mise en page YAML ne l'est pas.
    pub(crate) fn revision(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"collections-v1\0");
        for (id, pack) in &self.packs {
            for text in [id.id(), self.names[id].as_str()] {
                hash.update((text.len() as u32).to_be_bytes());
                hash.update(text.as_bytes());
            }
            hash.update(pack.order);
            for frame in &pack.frames {
                hash.update(frame.digest);
            }
        }
        hash.finalize().into()
    }
}

struct Manifest {
    name: String,
    order: [u8; COUNT],
}

fn scalar(value: &str) -> Option<&str> {
    let value = value.trim();
    if let Some(quote @ ('\'' | '"')) = value.chars().next() {
        let inner = value.strip_prefix(quote)?.strip_suffix(quote)?;
        return (!inner.contains(['\'', '"'])).then_some(inner);
    }
    Some(value)
}

fn display_name(value: &str) -> Option<String> {
    let name = ComposingNormalizer::new_nfc().normalize(scalar(value)?);
    let category = CodePointMapData::<GeneralCategory>::new();
    if name.chars().count() > 48
        || name.ends_with(' ')
        || !Group::Letter.contains(category.get(name.chars().next()?))
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "null" | "true" | "false" | "yes" | "no" | "on" | "off" | "constructor" | "prototype"
        )
    {
        return None;
    }
    for ch in name.chars().skip(1) {
        let kind = category.get(ch);
        if !(Group::Letter.contains(kind)
            || Group::Mark.contains(kind)
            || kind == GeneralCategory::DecimalNumber
            || matches!(ch, ' ' | '’' | '\'' | '-'))
        {
            return None;
        }
    }
    Some(name.into_owned())
}

fn number(value: &str) -> Option<u8> {
    let digits = scalar(value)?.strip_suffix(".webp")?;
    if digits.len() != 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits
        .parse()
        .ok()
        .filter(|n| (1..=COUNT as u8).contains(n))
}

// Sous-ensemble fermé du manifeste. Aucun tag, alias, champ supplémentaire,
// chemin libre, clé répétée ou conversion implicite n'est interprété.
fn manifest(source: &[u8]) -> Option<Manifest> {
    if source.len() > MANIFEST_LIMIT || source.contains(&0) || source.contains(&b'\t') {
        return None;
    }
    let text = std::str::from_utf8(source).ok()?;
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|s| !s.is_empty())
        .peekable();
    lines.next_if_eq(&"---");
    let mut name = None;
    let mut order = None;
    while let Some(line) = lines.next() {
        if line == "..." && lines.peek().is_none() {
            break;
        }
        if let Some(value) = line.strip_prefix("name: ") {
            if name.replace(display_name(value)?).is_some() {
                return None;
            }
        } else {
            if order.is_some() {
                return None;
            }
            let mut numbers = Vec::with_capacity(COUNT);
            if line == "order:" {
                let first = *lines.peek()?;
                let spaces = first.len() - first.trim_start_matches(' ').len();
                if spaces > 8 || !first[spaces..].starts_with("- ") {
                    return None;
                }
                let prefix = &first[..spaces + 2];
                while let Some(item) = lines.next_if(|item| item.starts_with(prefix)) {
                    numbers.push(number(&item[prefix.len()..])?);
                }
            } else {
                let list = line
                    .strip_prefix("order: ")?
                    .trim_start_matches(' ')
                    .strip_prefix('[')?
                    .strip_suffix(']')?;
                for item in list.split(',') {
                    numbers.push(number(item)?);
                }
            }
            let values: [u8; COUNT] = numbers.try_into().ok()?;
            let mut seen = [false; COUNT];
            for n in values {
                if std::mem::replace(&mut seen[usize::from(n) - 1], true) {
                    return None;
                }
            }
            order = Some(values);
        }
    }
    Some(Manifest {
        name: name?,
        order: order?,
    })
}

// webp_frame borne la trame et le canevas avant toute allocation. Pour une
// collection, rejeter aussi les métadonnées et exiger une seule trame finale.
fn static_frame(source: &[u8]) -> Option<()> {
    if source.len() > FILE_LIMIT
        || source.get(..4)? != b"RIFF"
        || source.get(8..12)? != b"WEBP"
        || webp_frame(source, SIDE, SIDE * SIDE)?.len() != source.len()
    {
        return None;
    }
    let mut rest = &source[12..];
    let mut alpha_flag = false;
    let mut has_alpha_chunk = false;
    if rest.starts_with(b"VP8X") {
        let header = rest.get(8..18)?;
        if header[0] & !16 != 0 || header[1..4] != [0, 0, 0] {
            return None;
        }
        alpha_flag = header[0] == 16;
        rest = &rest[18..];
        if alpha_flag && rest.starts_with(b"ALPH") {
            let size = u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?) as usize;
            if !(2..=FILE_LIMIT).contains(&size) {
                return None;
            }
            rest = rest.get(8 + size + size % 2..)?;
            has_alpha_chunk = true;
        }
    }
    match rest.get(..4)? {
        b"VP8 " if alpha_flag == has_alpha_chunk => (),
        b"VP8L" if !has_alpha_chunk => (),
        _ => return None,
    }
    let size = u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?) as usize;
    (size <= FILE_LIMIT && rest.len() == 8 + size + size % 2).then_some(())
}

fn webp(source: &[u8]) -> Option<Arc<[u8]>> {
    static_frame(source)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    limits.max_alloc = Some(16 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(source), ImageFormat::WebP);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    if decoder.dimensions() != (SIDE, SIDE) || decoder.total_bytes() > u64::from(SIDE * SIDE) * 4 {
        return None;
    }
    let decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    let mut output = vec![0; FILE_LIMIT];
    let mut cursor = Cursor::new(output.as_mut_slice());
    decoded.write_to(&mut cursor, ImageFormat::WebP).ok()?;
    let len = cursor.position() as usize;
    Some(Arc::from(&output[..len]))
}

// Une seule ouverture relative par composant, y compris pour les parents
// d'appdata. Le chemin n'intervient ensuite plus dans la lecture des fichiers.
fn directories(path: &Path) -> Option<(File, File)> {
    let mut root = File::open(if path.is_absolute() { "/" } else { "." }).ok()?;
    for part in path.components() {
        match part {
            Component::Normal(name) => root = open_child(&root, name.to_str()?, libc::O_DIRECTORY)?,
            Component::RootDir | Component::CurDir => (),
            _ => return None,
        }
    }
    let themes = open_child(&root, "themes", libc::O_DIRECTORY)?;
    Some((root, themes))
}

struct Entry {
    name: String,
    file: File,
    before: Metadata,
    bytes: Vec<u8>,
}

impl Entry {
    fn open(dir: &File, name: String, limit: usize) -> Option<Self> {
        let file = open_child(dir, &name, 0)?;
        let before = file.metadata().ok()?;
        if !before.is_file() || before.nlink() != 1 || !(1..=limit as u64).contains(&before.len()) {
            return None;
        }
        let mut bytes = vec![0; before.len() as usize];
        file.read_exact_at(&mut bytes, 0).ok()?;
        if stamp(&file.metadata().ok()?) != stamp(&before) {
            return None;
        }
        Some(Self {
            name,
            file,
            before,
            bytes,
        })
    }

    // Comme read_stable, relire même à dates et tailles égales. Les descripteurs
    // de toutes les entrées restent vivants jusqu'au contrôle du dernier chemin.
    fn check(&self, dir: &File) -> Option<()> {
        let mut buffer = [0; 8192];
        for (index, chunk) in self.bytes.chunks(buffer.len()).enumerate() {
            let offset = index * buffer.len();
            self.file
                .read_exact_at(&mut buffer[..chunk.len()], offset as u64)
                .ok()?;
            if chunk != &buffer[..chunk.len()] {
                return None;
            }
        }
        let latest = open_child(dir, &self.name, 0)?;
        (stamp(&latest.metadata().ok()?) == stamp(&self.before)).then_some(())
    }
}

// Budget des entrées contrôlé avant le premier décodage.
fn read_files(dir: &File, order: [u8; COUNT]) -> Option<Vec<Entry>> {
    let mut available = PACK_LIMIT;
    order
        .into_iter()
        .map(|n| {
            let file = Entry::open(dir, format!("{n:02}.webp"), FILE_LIMIT.min(available))?;
            available -= file.bytes.len();
            Some(file)
        })
        .collect()
}

impl Pack {
    fn load(
        themes: &File,
        id: &DecorTheme,
        old: Option<Self>,
        origin: Origin,
    ) -> Option<(String, Self)> {
        let dir = open_child(themes, id.id(), libc::O_DIRECTORY)?;
        let before = stamp(&dir.metadata().ok()?);
        let yaml = Entry::open(&dir, "theme.yaml".into(), MANIFEST_LIMIT)?;
        let Manifest { name, order } = manifest(&yaml.bytes)?;
        if !origin.accepts(id, &name) {
            return None;
        }

        let files = read_files(&dir, order)?;

        // Budget indépendant des WebP sans perte. Au plus 12 Mio par pack,
        // donc 168 Mio retenus pour 12 privés et les 2 fournis. Le cache est
        // repris par contenu, jamais par les seules dates du système de fichiers.
        let mut cache = BTreeMap::new();
        if let Some(pack) = old {
            for frame in pack.frames {
                cache.insert(frame.digest, frame.bytes);
            }
        }
        let mut remaining = PACK_LIMIT;
        let mut frames = Vec::with_capacity(COUNT);
        for file in &files {
            let digest: [u8; 32] = Sha256::digest(&file.bytes).into();
            let bytes = match cache.get(&digest) {
                Some(known) => Arc::clone(known),
                None => {
                    let bytes = webp(&file.bytes)?;
                    cache.insert(digest, Arc::clone(&bytes));
                    bytes
                }
            };
            remaining = remaining.checked_sub(bytes.len())?;
            frames.push(Frame { digest, bytes });
        }
        yaml.check(&dir)?;
        for file in &files {
            file.check(&dir)?;
        }
        let current = open_child(themes, id.id(), libc::O_DIRECTORY)?;
        (stamp(&current.metadata().ok()?) == before).then_some((name, Self { order, frames }))
    }
}

const BUILTINS: [&str; 2] = ["espace", "nature"];

#[derive(Clone, Copy)]
enum Origin {
    BuiltIn,
    Personal,
    #[cfg(test)]
    Isolated,
}

fn name_key(name: &str) -> String {
    ComposingNormalizer::new_nfkc()
        .normalize(name)
        .to_lowercase()
}

impl Origin {
    fn accepts(self, id: &DecorTheme, name: &str) -> bool {
        match self {
            Self::BuiltIn => name_key(name) == id.id(),
            Self::Personal => {
                !BUILTINS.contains(&id.id()) && !BUILTINS.contains(&name_key(name).as_str())
            }
            #[cfg(test)]
            Self::Isolated => true,
        }
    }

    fn discover(self, path: &Path) -> Option<Vec<DecorTheme>> {
        if matches!(self, Self::BuiltIn) {
            return BUILTINS
                .into_iter()
                .map(|s| DecorTheme::try_from(s.to_owned()).ok())
                .collect();
        }
        let mut ids = Vec::new();
        for (index, entry) in fs::read_dir(path.join("themes")).ok()?.enumerate() {
            if index >= ENTRIES {
                return None;
            }
            let entry = entry.ok()?;
            if !entry.file_type().ok()?.is_dir() {
                continue;
            }
            let Some(id) = entry
                .file_name()
                .into_string()
                .ok()
                .and_then(|s| DecorTheme::try_from(s).ok())
            else {
                continue;
            };
            if matches!(self, Self::Personal) && BUILTINS.contains(&id.id()) {
                continue;
            }
            ids.push(id);
            if ids.len() > PACKS {
                return None;
            }
        }
        Some(ids)
    }
}

impl Collections {
    fn scan(path: &Path, old: &mut Self, origin: Origin) -> Option<Self> {
        let (root, themes) = directories(path)?;
        let before = stamp(&themes.metadata().ok()?);
        let mut next = Self::default();
        let mut names = BTreeMap::new();
        for id in origin.discover(path)? {
            let Some((name, pack)) = Pack::load(&themes, &id, old.packs.remove(&id), origin) else {
                continue;
            };
            // Conserver l'entrée de détection après la 2e occurrence pour
            // que les 3e et suivantes soient également écartées.
            let key = name_key(&name);
            if let Some(first) = names.get(&key) {
                next.names.remove(first);
                next.packs.remove(first);
                continue;
            }
            names.insert(key, id.clone());
            next.names.insert(id.clone(), name);
            next.packs.insert(id, pack);
        }
        let (current_root, current_themes) = directories(path)?;
        (identity(&current_root.metadata().ok()?) == identity(&root.metadata().ok()?)
            && stamp(&current_themes.metadata().ok()?) == before)
            .then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf};

    fn theme(id: &str) -> DecorTheme {
        DecorTheme::try_from(id.to_owned()).unwrap()
    }

    fn yaml(name: &str) -> String {
        let files = (1..=36)
            .map(|i| format!("'{i:02}.webp'"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("name: {name}\norder: [{files}]\n")
    }

    #[test]
    fn exact_manifest_in_both_forms_and_unicode_nfc() {
        let mut block = String::from("---\r\norder:\r\n");
        for i in (1..=36).rev() {
            block.push_str(&format!("        - \"{i:02}.webp\"\r\n"));
        }
        block.push_str("\r\nname: 'E\u{301}toiles d’été ٢'\r\n...\r\n");
        let doc = manifest(block.as_bytes()).unwrap();
        assert_eq!(doc.name, "Étoiles d’été ٢");
        assert_eq!(doc.order[0], 36);
        assert_eq!(doc.order[35], 1);
        let mut full = yaml(&"A".repeat(48)).into_bytes();
        full.resize(4096, b'\n');
        assert_eq!(manifest(&full).unwrap().order[0], 1);
        full.push(b'\n');
        assert!(manifest(&full).is_none());
    }

    #[test]
    fn rejects_non_canonical_filenames_yaml_extensions_and_unsafe_names() {
        let good = yaml("L'été");
        assert!(manifest(good.as_bytes()).is_some());
        for suspect in [
            "../01.webp",
            "01.WEBP",
            "00.webp",
            "37.webp",
            "02.webp",
            "1.webp",
            "01.webp\0",
            "０１.webp",
        ] {
            assert!(manifest(good.replace("01.webp", suspect).as_bytes()).is_none());
        }
        for suspect in [
            "",
            "0Alpha",
            "null",
            "OFF",
            "YeS",
            "Prototype",
            "constructor",
            "ab\tcd",
            "'Nom '",
            "abc # essai",
            "A😀",
            "A½",
            "A\u{200d}B",
            "!tag nom",
            "*nom",
            "&nom",
            &"É".repeat(49),
        ] {
            assert!(manifest(yaml(suspect).as_bytes()).is_none());
        }
        for bad in [
            format!("{good}name: Autre"),
            format!("{good}{}", yaml("Deux")),
            format!("{good}extra: 1"),
            good.replace("'01.webp', ", ""),
            good.replace(']', ", 37.webp]"),
            good.replace("order:", "order:\n  -"),
            good.replace("name:", " name:"),
            good.replace("order:", "order :"),
        ] {
            assert!(manifest(bad.as_bytes()).is_none());
        }
        assert!(manifest(&[0xff]).is_none());
    }

    fn raster(side: u32, color: u8) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let img = image::RgbImage::from_pixel(side, 362, image::Rgb([color, 2, 3]));
        img.write_to(&mut out, ImageFormat::WebP).unwrap();
        out.into_inner()
    }

    fn insert_chunk(input: &[u8], tag: &[u8; 4], chunk: &[u8]) -> Vec<u8> {
        let mut result = input[..12].to_vec();
        result.extend(tag);
        result.extend((chunk.len() as u32).to_le_bytes());
        result.extend(chunk);
        if chunk.len() % 2 == 1 {
            result.push(0)
        }
        result.extend(&input[12..]);
        let len = (result.len() - 8) as u32;
        result[4..8].copy_from_slice(&len.to_le_bytes());
        result
    }

    #[test]
    fn static_webp_only_checks_dimensions_chunks_and_actual_decoding() {
        let good = raster(362, 1);
        let clean = webp(&good).unwrap();
        assert_eq!(
            image::load_from_memory(&clean)
                .unwrap()
                .to_rgb8()
                .get_pixel(0, 0)
                .0,
            [1, 2, 3]
        );
        assert!(webp(&raster(361, 1)).is_none());
        for tag in [
            b"ICCP", b"EXIF", b"XMP ", b"ANIM", b"ANMF", b"JUNK", b"ALPH",
        ] {
            assert!(webp(&insert_chunk(&good, tag, b"x")).is_none());
        }
        let mut frame = good[..26].to_vec();
        frame[4..8].copy_from_slice(&18_u32.to_le_bytes());
        frame[16..20].copy_from_slice(&5_u32.to_le_bytes());
        frame[25] = 0;
        assert!(webp(&frame).is_none());
        let mut oversized = good.clone();
        oversized[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(webp(&oversized).is_none());
        let mut canvas = [0, 0, 0, 0, 105, 1, 0, 105, 1, 0];
        let extended = insert_chunk(&good, b"VP8X", &canvas);
        assert!(webp(&extended).is_some());
        canvas[0] = 2;
        assert!(webp(&insert_chunk(&good, b"VP8X", &canvas)).is_none());
        canvas[0] = 0;
        canvas[4] = 104;
        assert!(webp(&insert_chunk(&good, b"VP8X", &canvas)).is_none());
        let mut trailing = good.clone();
        trailing.push(0);
        assert!(webp(&trailing).is_none());
        assert!(webp(&insert_chunk(&good, b"VP8L", &good[20..])).is_none());
    }

    fn install(root: &Path, id: &str, name: &str, pixels: &[u8]) -> PathBuf {
        let dir = root.join("themes").join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("theme.yaml"), yaml(name)).unwrap();
        for n in 1..=36 {
            fs::write(dir.join(format!("{n:02}.webp")), pixels).unwrap();
        }
        dir
    }

    #[test]
    fn cache_tracks_changes_to_pixels_order_names_and_removals() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let mut catalog = Collections::default();
        let empty = catalog.revision();
        let id = theme("nature");
        let dir = install(&root, "nature", "Nature", &raster(362, 1));
        catalog.refresh(&root);
        let initial = catalog.revision();
        assert_ne!(empty, initial);
        assert_eq!(catalog.names()[&id], "Nature");
        for invalid in [0, 37, usize::MAX] {
            assert!(catalog.image(&id, invalid).is_none());
        }
        assert!(catalog.image(&theme("espace"), 1).is_none());
        let original = catalog.image(&id, 1).unwrap().as_ptr();
        catalog.refresh(&root);
        assert_eq!(catalog.image(&id, 1).unwrap().as_ptr(), original);
        assert_eq!(catalog.revision(), initial);
        let reversed = yaml("Nature")
            .replace("01.webp", "zz")
            .replace("36.webp", "01.webp")
            .replace("zz", "36.webp");
        fs::write(dir.join("theme.yaml"), &reversed).unwrap();
        catalog.refresh(&root);
        let reordered = catalog.revision();
        assert_ne!(initial, reordered);
        fs::write(dir.join("36.webp"), raster(362, 7)).unwrap();
        catalog.refresh(&root);
        let changed = catalog.revision();
        assert_ne!(reordered, changed);
        let decoded = image::load_from_memory(catalog.image(&id, 1).unwrap()).unwrap();
        assert_eq!(decoded.to_rgb8().get_pixel(0, 0).0, [7, 2, 3]);
        assert_ne!(catalog.image(&id, 1), catalog.image(&id, 36));
        fs::write(dir.join("theme.yaml"), reversed.replace("Nature", "Jardin")).unwrap();
        catalog.refresh(&root);
        assert_ne!(catalog.revision(), changed);
        fs::remove_file(dir.join("36.webp")).unwrap();
        catalog.refresh(&root);
        assert_eq!(catalog.revision(), empty);
        assert!(catalog.image(&id, 1).is_none());
        assert!(catalog.names().is_empty());
    }

    #[test]
    fn duplicate_names_disqualify_all_matches_and_fallback_is_reversible() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let pixels = raster(362, 1);
        let mut catalog = Collections::default();
        let wanted = theme("nature");
        assert!(catalog.selected(&wanted).is_none());
        let dir = install(&root, "nature", "Nature", &pixels);
        install(&root, "espace", "Espace", &pixels);
        install(&root, "a", "Autre", &pixels);
        catalog.refresh(&root);
        assert_eq!(catalog.selected(&wanted), Some("nature"));
        fs::remove_file(dir.join("theme.yaml")).unwrap();
        catalog.refresh(&root);
        assert_eq!(catalog.selected(&wanted), Some("espace"));
        install(&root, "b", "Ｅspace", &pixels);
        install(&root, "c", "ESPACE", &pixels);
        catalog.refresh(&root);
        assert_eq!(catalog.names().len(), 1);
        assert_eq!(catalog.selected(&wanted), Some("a"));
        fs::write(dir.join("theme.yaml"), yaml("Nature")).unwrap();
        catalog.refresh(&root);
        assert_eq!(catalog.selected(&wanted), Some("nature"));
        assert!(catalog.image(&theme("b"), 1).is_none());
    }

    #[test]
    fn rejects_links_at_each_level_and_refuses_cached_images_after_substitution() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let app = root.join("app");
        let dir = install(&app, "nature", "Nature", &raster(362, 1));
        let mut catalog = Collections::default();
        for path in [
            app.clone(),
            app.join("themes"),
            dir.clone(),
            dir.join("theme.yaml"),
            dir.join("01.webp"),
        ] {
            catalog.refresh(&app);
            assert_eq!(catalog.names().len(), 1);
            let away = root.join("outside");
            fs::rename(&path, &away).unwrap();
            symlink(&away, &path).unwrap();
            catalog.refresh(&app);
            assert!(catalog.names().is_empty());
            fs::remove_file(&path).unwrap();
            fs::rename(away, path).unwrap();
        }
        for file in ["theme.yaml", "02.webp"] {
            let other = root.join("hard");
            fs::hard_link(dir.join(file), &other).unwrap();
            catalog.refresh(&app);
            assert!(catalog.names().is_empty());
            fs::remove_file(other).unwrap();
        }
    }

    #[test]
    fn discovery_limits_include_invalid_entries_and_incomplete_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = install(&root, "nature", "Nature", &raster(362, 1));
        let themes = dir.parent().unwrap();
        let mut catalog = Collections::default();
        for i in 1..=11 {
            fs::create_dir(themes.join(format!("pack{i}"))).unwrap();
        }
        for i in 1..=116 {
            fs::write(themes.join(format!(".ignore{i}")), []).unwrap();
        }
        catalog.refresh(&root);
        assert_eq!(catalog.names().len(), 1);
        let extra = themes.join("extra");
        fs::write(&extra, []).unwrap();
        catalog.refresh(&root);
        assert!(catalog.names().is_empty());
        fs::remove_file(extra).unwrap();
        fs::remove_file(themes.join(".ignore1")).unwrap();
        fs::create_dir(themes.join("pack12")).unwrap();
        catalog.refresh(&root);
        assert!(catalog.names().is_empty());
    }

    #[test]
    fn builtins_are_independent_and_reserved_in_the_public_site() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let app = root.join("app");
        let site = root.join("site");
        let pixels = raster(362, 1);
        let mut catalog = Collections::default();
        install(&site, "espace", "Espace", &pixels);
        install(&site, "nature", "Nature", &pixels);
        install(&site, "ignored", "Ignoré", &pixels);
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.names().len(), 2);
        let original = catalog.revision();
        install(&app, "espace", "Pirate", &raster(362, 7));
        install(&app, "imposteur", "Ｅspace", &pixels);
        install(&app, "nature", "Autre", &pixels);
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.revision(), original);
        let private = install(&app, "vagues", "Vagues", &pixels);
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.names().len(), 3);
        assert_eq!(catalog.selected(&theme("vagues")), Some("vagues"));
        fs::remove_file(private.join("theme.yaml")).unwrap();
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.revision(), original);
        fs::remove_file(site.join("themes/espace/theme.yaml")).unwrap();
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.names().len(), 1);
        assert_eq!(catalog.selected(&theme("espace")), Some("nature"));
    }

    #[test]
    fn reread_rejects_rewrites_even_if_all_metadata_were_equal() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("theme.yaml");
        fs::write(&path, "abcd").unwrap();
        let dir = File::open(tmp.path()).unwrap();
        let mut file = Entry::open(&dir, "theme.yaml".into(), 4).unwrap();
        assert!(file.check(&dir).is_some());
        fs::write(path, "abce").unwrap();
        // Simuler le cas d'une écriture de même taille sur un volume dont
        // la résolution d'horodatage ne permet pas de détecter la réécriture.
        file.before = file.file.metadata().unwrap();
        assert!(file.check(&dir).is_none());
    }

    #[test]
    fn pack_sizes_are_bounded_before_decoding() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = install(&root, "nature", "Nature", &raster(362, 1));
        let handle = File::open(&dir).unwrap();
        let order = manifest(yaml("Nature").as_bytes()).unwrap().order;
        let resize = |i: usize, n: usize| {
            File::options()
                .write(true)
                .open(dir.join(format!("{i:02}.webp")))
                .unwrap()
                .set_len(n as u64)
                .unwrap();
        };
        resize(1, FILE_LIMIT + 1);
        assert!(read_files(&handle, order).is_none());
        // Atteindre exactement la somme limite puis dépasser d'un seul octet.
        for i in 1..=COUNT {
            resize(i, PACK_LIMIT / COUNT);
        }
        let first = PACK_LIMIT / COUNT + PACK_LIMIT % COUNT;
        resize(1, first);
        assert!(read_files(&handle, order).is_some());
        resize(1, first + 1);
        assert!(read_files(&handle, order).is_none());
    }

    #[test]
    fn too_many_personal_directories_cannot_disable_the_supplied_themes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let site = root.join("site");
        let app = root.join("app");
        let pixels = raster(362, 1);
        install(&site, "espace", "Espace", &pixels);
        install(&site, "nature", "Nature", &pixels);
        install(&app, "prive", "Privé", &pixels);
        let mut catalog = Collections::default();
        for i in 1..=11 {
            fs::create_dir(app.join(format!("themes/pack{i}"))).unwrap();
        }
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.names().len(), 3);
        fs::create_dir(app.join("themes/pack12")).unwrap();
        catalog.refresh_with_defaults(&app, &site);
        assert_eq!(catalog.names().len(), 2);
        assert_eq!(catalog.selected(&theme("prive")), Some("espace"));
    }
}
