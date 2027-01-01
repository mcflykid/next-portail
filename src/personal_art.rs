//! Seuls les pixels ou les primitives SVG reconstruites sont publiables.
//! Les chemins et les octets d'origine restent du côté privé.

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    collections::{HashMap, HashSet},
    ffi::CString,
    fs::{File, Metadata, OpenOptions},
    io::{Cursor, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

#[cfg(test)]
mod builtin_tests;
pub(crate) mod collections;

const ICON_LIMIT: usize = 1024 * 1024;
const SVG_LIMIT: usize = ICON_LIMIT / 4;
const BACKGROUND_LIMIT: usize = 4 * ICON_LIMIT;

pub(crate) struct Art {
    pub(crate) ext: &'static str,
    pub(crate) bytes: Vec<u8>,
}

fn valid_stem(stem: &str, underscore: bool) -> bool {
    !stem.is_empty()
        && stem.len() <= 48
        && !stem.starts_with(['-', '_'])
        && stem.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || (underscore && c == b'_')
        })
}

pub(crate) fn valid_background_name(name: &str) -> bool {
    name.split_once('.').is_some_and(|(stem, ext)| {
        valid_stem(stem, true) && matches!(ext, "png" | "jpg" | "jpeg" | "webp")
    })
}

pub(crate) fn icon(appdata: &Path, id: &str) -> Option<Art> {
    if !valid_stem(id, false) {
        return None;
    }
    read_stable(appdata, "icons", &format!("{id}.svg"), SVG_LIMIT, svg).or_else(|| {
        ["png", "webp"].into_iter().find_map(|ext| {
            read_stable(
                appdata,
                "icons",
                &format!("{id}.{ext}"),
                ICON_LIMIT,
                |bytes| pixels(bytes, ext, true),
            )
        })
    })
}

pub(crate) enum Brand {
    Custom(Art),
    Next,
}

// Seule l'absence de personnalisation active la marque par défaut.
// Un fichier illisible ou rejeté conserve le repli neutre.
pub(crate) fn brand(appdata: &Path) -> Option<Brand> {
    let absent = |name: &str| {
        appdata
            .join(name)
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    let mut supplied = false;
    for ext in ["webp", "png"] {
        let name = format!("logo.{ext}");
        if absent(&name) {
            continue;
        }
        supplied = true;
        if let Some(art) = read_stable(appdata, "", &name, ICON_LIMIT, |bytes| {
            pixels(bytes, ext, true)
        }) {
            return Some(Brand::Custom(art));
        }
    }
    if supplied {
        return None;
    }
    if absent("logo.next") {
        return Some(Brand::Next);
    }
    verified(appdata, "", "logo.next", 13, |bytes| {
        (bytes == b"next-portail" || bytes == b"next-portail\n").then_some(Brand::Next)
    })
}

pub(crate) fn background(appdata: &Path, name: &str) -> Option<Art> {
    if !valid_background_name(name) {
        return None;
    }
    let (_, ext) = name.split_once('.')?;
    read_stable(appdata, "backgrounds", name, BACKGROUND_LIMIT, |bytes| {
        pixels(bytes, ext, false)
    })
}

// Chaque ouverture est relative à un répertoire déjà ouvert. Une substitution
// entre deux appels ne peut donc pas rediriger la lecture vers un lien.
fn open_child(parent: &File, name: &str, flags: i32) -> Option<File> {
    if name.contains('/') || matches!(name, "" | "." | "..") {
        return None;
    }
    let name = CString::new(name).ok()?;
    let flags = flags
        | libc::O_RDONLY
        | libc::O_NOFOLLOW
        | libc::O_CLOEXEC
        | libc::O_NONBLOCK
        | libc::O_NOCTTY;
    // SAFETY: descripteur et chaîne terminée par NUL vivants pendant openat,
    // sans création. Un succès transfère un descripteur neuf à un seul File.
    let fd = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) };
    (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) })
}

fn open_art(appdata: &Path, directory: &str, name: &str) -> Option<(File, File, File)> {
    let root = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_NONBLOCK)
        .open(appdata.components().as_path())
        .ok()?;
    let dir = if directory.is_empty() {
        root.try_clone().ok()?
    } else {
        open_child(&root, directory, libc::O_DIRECTORY)?
    };
    let file = open_child(&dir, name, 0)?;
    Some((root, dir, file))
}

fn identity(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

fn stamp(meta: &Metadata) -> (u64, u64, u64, u64, i64, i64, i64, i64) {
    (
        meta.dev(),
        meta.ino(),
        meta.nlink(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}

fn read_stable(
    appdata: &Path,
    directory: &str,
    name: &str,
    limit: usize,
    decode: impl FnOnce(&[u8]) -> Option<Art>,
) -> Option<Art> {
    verified(appdata, directory, name, limit, |bytes| {
        decode(bytes).filter(|art| art.bytes.len() <= limit)
    })
}

fn verified<T>(
    appdata: &Path,
    directory: &str,
    name: &str,
    limit: usize,
    decode: impl FnOnce(&[u8]) -> Option<T>,
) -> Option<T> {
    let (root, dir, file) = open_art(appdata, directory, name)?;
    let before = file.metadata().ok()?;
    if !before.is_file() || before.nlink() != 1 || !(1..=limit as u64).contains(&before.len()) {
        return None;
    }
    let mut source = Vec::with_capacity(before.len() as usize);
    (&file)
        .take(before.len() + 1)
        .read_to_end(&mut source)
        .ok()?;
    if source.len() as u64 != before.len() || stamp(&file.metadata().ok()?) != stamp(&before) {
        return None;
    }
    let art = decode(&source)?;
    // Deux écritures de même taille peuvent avoir la même date sur un volume
    // peu précis. Relire le contenu sans allouer un deuxième tampon complet.
    let mut buffer = [0; 8192];
    for (index, chunk) in source.chunks(buffer.len()).enumerate() {
        let offset = index * buffer.len();
        file.read_exact_at(&mut buffer[..chunk.len()], offset as u64)
            .ok()?;
        if chunk != &buffer[..chunk.len()] {
            return None;
        }
    }
    // Conserver les trois descripteurs jusqu'au contrôle du chemin évite
    // qu'un remplacement récupère un ancien numéro d'inode.
    let (new_root, new_dir, new_file) = open_art(appdata, directory, name)?;
    (identity(&root.metadata().ok()?) == identity(&new_root.metadata().ok()?)
        && identity(&dir.metadata().ok()?) == identity(&new_dir.metadata().ok()?)
        && stamp(&before) == stamp(&new_file.metadata().ok()?))
    .then_some(art)
}

// Les profils et commentaires iCCP, zTXt et iTXt sont compressés séparément
// des pixels. Ne jamais les présenter au décodeur, même pour lire les dimensions.
fn png_pixels(source: &[u8]) -> Option<Vec<u8>> {
    let mut png = Vec::with_capacity(source.len());
    png.extend_from_slice(source.get(..8)?);
    let mut rest = &source[8..];
    loop {
        let size = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let chunk = rest.get(..size.checked_add(12)?)?;
        match &chunk[4..8] {
            b"IHDR" | b"PLTE" | b"IDAT" | b"tRNS" => png.extend_from_slice(chunk),
            b"IEND" if size == 0 => {
                png.extend_from_slice(chunk);
                return Some(png);
            }
            b"acTL" | b"fcTL" | b"fdAT" => return None,
            name if name[0].is_ascii_lowercase() => (),
            _ => return None,
        }
        rest = &rest[chunk.len()..];
    }
}

fn fits(width: u32, height: u32, side: u32, area: u32) -> bool {
    (1..=side).contains(&width) && (1..=side).contains(&height) && width * height <= area
}

// WebP étendu peut annoncer des dimensions de canevas et de trame distinctes.
// Borner aussi les blocs RIFF avant toute demande de métadonnées EXIF.
fn webp_frame(source: &[u8], side: u32, area: u32) -> Option<&[u8]> {
    let size = u32::from_le_bytes(source.get(4..8)?.try_into().ok()?) as usize;
    let source = source.get(..size.checked_add(8)?)?;
    let mut rest = source.get(12..)?;
    let mut canvas = None;
    let mut frame = None;
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?) as usize;
        let data = rest[8..].get(..len)?;
        match &rest[..4] {
            b"VP8X" if data.len() == 10 && data[0] & 2 == 0 && canvas.is_none() => {
                let size =
                    |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], 0]) + 1;
                canvas = Some((size(4), size(7)));
            }
            b"VP8 " if data.len() >= 10 && frame.is_none() => {
                let size =
                    |i: usize| u32::from(u16::from_le_bytes([data[i], data[i + 1]]) & 0x3fff);
                frame = Some((size(6), size(8)));
            }
            b"VP8L" if data.len() >= 5 && frame.is_none() => {
                let bits = u32::from_le_bytes(data[1..5].try_into().ok()?);
                frame = Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1));
            }
            b"ALPH" | b"EXIF" | b"ICCP" | b"XMP " => (),
            _ => return None,
        }
        rest = rest[8..].get(len + len % 2..)?;
    }
    let (width, height) = frame?;
    (fits(width, height, side, area) && (canvas.is_none() || canvas == frame)).then_some(source)
}

fn pixels(source: &[u8], ext: &str, icon: bool) -> Option<Art> {
    let format = match ext {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::WebP,
        _ => return None,
    };
    if image::guess_format(source).ok()? != format {
        return None;
    }
    let (side, area) = if icon {
        (1024, 1024 * 1024)
    } else {
        (2560, 2_560_000)
    };
    let png;
    let source = match format {
        ImageFormat::Png => {
            png = png_pixels(source)?;
            png.as_slice()
        }
        ImageFormat::WebP => webp_frame(source, side, area)?,
        _ => source,
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    limits.max_alloc = Some(16 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(source), format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if !fits(width, height, side, area)
        || decoder.color_type().bytes_per_pixel() > 4
        || decoder.total_bytes() > u64::from(area) * 4
    {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let mut decoded = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        decoded.apply_orientation(orientation);
    }
    encode(
        &decoded,
        icon,
        if icon { ICON_LIMIT } else { BACKGROUND_LIMIT },
    )
}

fn encode(decoded: &DynamicImage, icon: bool, limit: usize) -> Option<Art> {
    let mut bytes = vec![0; limit];
    let mut output = Cursor::new(bytes.as_mut_slice());
    let ext = if icon || decoded.color().has_alpha() {
        decoded.write_to(&mut output, ImageFormat::Png).ok()?;
        "png"
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, 90)
            .encode_image(decoded)
            .ok()?;
        "jpg"
    };
    let length = output.position() as usize;
    bytes.truncate(length);
    bytes.shrink_to_fit();
    Some(Art { ext, bytes })
}

const SVG_NS: &str = "http://www.w3.org/2000/svg";

fn number(text: &str) -> Option<f32> {
    let value = text.parse::<f32>().ok()?;
    (value.abs() <= 100_000.0).then_some(value)
}

fn numbers(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
}

fn view_box(text: &str) -> Option<()> {
    let mut parts = numbers(text);
    number(parts.next()?)?;
    number(parts.next()?)?;
    let width = number(parts.next()?)?;
    let height = number(parts.next()?)?;
    (width > 0. && height > 0. && parts.next().is_none()).then_some(())
}

// Les tracés SVG compacts admettent notamment « 2-1.5.7 » sans séparateurs.
fn path_data(mut path: &str) -> Option<()> {
    if !path.starts_with(['M', 'm']) {
        return None;
    }
    let mut arity = 0;
    let mut count = 0;
    while !path.is_empty() {
        let c = path.as_bytes()[0];
        if c.is_ascii_alphabetic() {
            if arity != 0 && (count == 0 || count % arity != 0) {
                return None;
            }
            arity = match c.to_ascii_lowercase() {
                b'z' => 0,
                b'h' | b'v' => 1,
                b'm' | b'l' | b't' => 2,
                b'q' | b's' => 4,
                b'c' => 6,
                b'a' => 7,
                _ => return None,
            };
            count = 0;
            path = &path[1..];
        } else {
            if arity == 0 {
                return None;
            }
            let old = path;
            let digits = |c: char| c.is_ascii_digit();
            path = path
                .strip_prefix(['+', '-'])
                .unwrap_or(path)
                .trim_start_matches(digits);
            if let Some(fraction) = path.strip_prefix('.') {
                path = fraction.trim_start_matches(digits);
            }
            if let Some(exp) = path.strip_prefix(['e', 'E']) {
                path = exp
                    .strip_prefix(['+', '-'])
                    .unwrap_or(exp)
                    .trim_start_matches(digits);
            }
            number(&old[..old.len() - path.len()])?;
            count += 1;
        }
        path = path.trim_start_matches(|c: char| c == ',' || c.is_ascii_whitespace());
    }
    (arity == 0 || count > 0 && count % arity == 0).then_some(())
}

fn transform(mut text: &str) -> Option<()> {
    while !text.is_empty() {
        let (op, rest) = text.split_once('(')?;
        let (args, tail) = rest.split_once(')')?;
        let mut count = 0;
        for value in numbers(args) {
            number(value)?;
            count += 1;
        }
        match (op.trim_ascii(), count) {
            ("translate" | "scale", 1 | 2)
            | ("rotate", 1 | 3)
            | ("matrix", 6)
            | ("skewX" | "skewY", 1) => (),
            _ => return None,
        }
        text = tail.trim_start_matches(|c: char| c == ',' || c.is_ascii_whitespace());
    }
    Some(())
}

// Liste fermée des propriétés de présentation. Aucun texte CSS n'est recopié.
fn presentation(key: &str, value: &str, gradients: &HashMap<&str, usize>) -> Option<String> {
    let valid = match key {
        "fill" | "stroke" | "stop-color" | "color" => {
            if let Some(hex) = value.strip_prefix('#') {
                matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
            } else if let Some(id) = value
                .strip_prefix("url(#")
                .and_then(|v| v.strip_suffix(')'))
            {
                if !matches!(key, "fill" | "stroke") {
                    return None;
                }
                return Some(format!("url(#g{})", gradients.get(id)?));
            } else {
                matches!(
                    value,
                    "none"
                        | "currentColor"
                        | "transparent"
                        | "black"
                        | "white"
                        | "red"
                        | "blue"
                        | "green"
                )
            }
        }
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" => {
            (0.0..=1.0).contains(&number(value)?)
        }
        "stroke-miterlimit" | "stroke-width" => number(value)? >= 0.,
        "stroke-linecap" => matches!(value, "butt" | "round" | "square"),
        "stroke-linejoin" => matches!(value, "miter" | "round" | "bevel"),
        "fill-rule" | "clip-rule" => matches!(value, "nonzero" | "evenodd"),
        _ => false,
    };
    valid.then(|| value.to_owned())
}

fn attribute(
    tag: &str,
    key: &str,
    value: &str,
    gradients: &HashMap<&str, usize>,
) -> Option<String> {
    match (tag, key) {
        ("svg", "viewBox") => view_box(value)?,
        ("svg", "width" | "height") => {
            let length = number(value.strip_suffix("px").unwrap_or(value))?;
            if length <= 0. || length > 4096. {
                return None;
            }
        }
        ("path", "d") => path_data(value)?,
        ("polyline" | "polygon", "points") => {
            let mut count = 0;
            for part in numbers(value) {
                number(part)?;
                count += 1;
            }
            if count < 4 || count % 2 != 0 {
                return None;
            }
        }
        ("linearGradient" | "radialGradient", "gradientUnits")
            if matches!(value, "userSpaceOnUse" | "objectBoundingBox") => {}
        ("linearGradient" | "radialGradient", "gradientTransform") | (_, "transform") => {
            transform(value)?
        }
        (_, "x" | "y" | "x1" | "y1" | "x2" | "y2" | "cx" | "cy" | "fx" | "fy" | "offset") => {
            number(value.strip_suffix('%').unwrap_or(value))?;
        }
        (_, "r" | "rx" | "ry" | "width" | "height") => {
            if number(value.strip_suffix('%').unwrap_or(value))? < 0. {
                return None;
            }
        }
        _ => return presentation(key, value, gradients),
    }
    Some(value.to_owned())
}

struct Vector<'a> {
    gradients: HashMap<&'a str, usize>,
    output: String,
    drawn: bool,
}

impl Vector<'_> {
    fn element(&mut self, node: roxmltree::Node<'_, '_>, depth: usize) -> Option<()> {
        use std::fmt::Write;
        let tag = node.tag_name().name();
        let parent = node.parent_element().map(|n| n.tag_name().name());
        if depth > 32 || node.tag_name().namespace().is_some_and(|ns| ns != SVG_NS) {
            return None;
        }
        match (parent, tag) {
            (None, "svg") => {
                if !(node.has_attribute("viewBox")
                    || node.has_attribute("width") && node.has_attribute("height"))
                {
                    return None;
                }
            }
            (_, "title" | "desc" | "metadata")
                if node.attributes().len() == 0 && node.first_element_child().is_none() =>
            {
                return Some(());
            }
            (Some("svg" | "g"), "g" | "defs") => (),
            (Some("defs"), "linearGradient" | "radialGradient") => (),
            (Some("linearGradient" | "radialGradient"), "stop") => (),
            (
                Some("svg" | "g"),
                "path" | "circle" | "rect" | "ellipse" | "line" | "polyline" | "polygon",
            ) => {
                if tag == "path" && !node.has_attribute("d") {
                    return None;
                }
                self.drawn = true;
            }
            _ => return None,
        }
        write!(self.output, "<{tag}").ok()?;
        if depth == 0 {
            write!(self.output, " xmlns=\"{SVG_NS}\"").ok()?;
        }
        let mut seen = HashSet::new();
        let mut emit = |key: &str, value: String| {
            if !seen.insert(key.to_owned()) || value.contains(['"', '<', '&']) {
                return None;
            }
            write!(self.output, " {key}=\"{value}\"").ok()
        };
        for attr in node.attributes() {
            let key = attr.name();
            let value = attr.value().trim_ascii();
            if let Some(ns) = attr.namespace() {
                if ns == "http://www.w3.org/XML/1998/namespace" && key == "space" {
                    continue;
                }
                return None;
            }
            match key {
                "id" if matches!(tag, "linearGradient" | "radialGradient") => {
                    emit("id", format!("g{}", self.gradients.get(value)?))?;
                }
                "id" | "version" | "data-name" => (),
                "style" => {
                    for part in value
                        .split(';')
                        .map(str::trim_ascii)
                        .filter(|s| !s.is_empty())
                    {
                        let (name, paint) = part.split_once(':')?;
                        let name = name.trim_ascii();
                        emit(
                            name,
                            presentation(name, paint.trim_ascii(), &self.gradients)?,
                        )?;
                    }
                }
                _ => emit(key, attribute(tag, key, value, &self.gradients)?)?,
            }
        }
        self.output.push('>');
        for child in node.children() {
            if child.is_element() {
                self.element(child, depth + 1)?;
            } else if !child.is_comment() && !child.text()?.trim().is_empty() {
                return None;
            }
        }
        write!(self.output, "</{tag}>").ok()?;
        Some(())
    }
}

fn svg(bytes: &[u8]) -> Option<Art> {
    if bytes.len() > SVG_LIMIT {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    if text.contains('&') || text.contains("<!DOCTYPE") || text.contains("<![CDATA[") {
        return None;
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 4096,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(text, options).ok()?;
    let mut vector = Vector {
        gradients: HashMap::new(),
        output: String::new(),
        drawn: false,
    };
    for node in doc.descendants() {
        if node.is_pi() {
            return None;
        }
        if matches!(node.tag_name().name(), "linearGradient" | "radialGradient") {
            let id = node.attribute("id")?;
            let index = vector.gradients.len();
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                || vector.gradients.insert(id, index).is_some()
            {
                return None;
            }
        }
    }
    vector.element(doc.root_element(), 0)?;
    (vector.drawn && vector.output.len() <= SVG_LIMIT).then(|| Art {
        ext: "svg",
        bytes: vector.output.into_bytes(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    const LOGO: &str = r##"<svg viewBox="0 0 24 24"><path d="M1 2h3v4z" fill="#abc"/></svg>"##;
    const SECRET: &str = "titre-confidentiel";

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for dir in ["icons", "backgrounds"] {
            fs::create_dir(root.path().join(dir)).unwrap();
        }
        root
    }

    fn raster(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(width, height)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn strict_single_component_names() {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            assert!(valid_background_name(&format!("bleu_1-fonce.{ext}")));
            assert!(valid_background_name(&format!("{}.{ext}", "a".repeat(48))));
        }
        for bad in [
            "",
            ".png",
            "_a.png",
            "-a.png",
            "a..png",
            "a.svg",
            "a.PNG",
            "A.png",
            "a.png\n",
            "a\0.png",
            "é.png",
            "a b.png",
            "a.png?x",
            "../a.png",
            "/a.png",
            "a\\b.png",
            "a%2fb.png",
            "a.png.jpg",
        ] {
            assert!(!valid_background_name(bad), "{bad:?}");
        }
        assert!(!valid_background_name(&format!("{}.png", "a".repeat(49))));
        let root = fixture();
        fs::write(root.path().join("outside.svg"), LOGO).unwrap();
        fs::write(
            root.path().join("outside.png"),
            raster(ImageFormat::Png, 1, 1),
        )
        .unwrap();
        assert!(background(root.path(), "../outside.png").is_none());
        assert!(icon(root.path(), "../outside").is_none());
        for id in ["", "-a", "m_n", "Ab", "é", "a.b", &"a".repeat(49)] {
            fs::write(root.path().join(format!("icons/{id}.svg")), LOGO).unwrap();
            assert!(icon(root.path(), id).is_none());
        }
    }

    #[test]
    fn first_safe_icon_wins_and_raster_output_contains_only_pixels() {
        let root = fixture();
        let dir = root.path().join("icons");
        fs::write(dir.join("app-2.webp"), raster(ImageFormat::WebP, 4, 3)).unwrap();
        fs::write(dir.join("app-2.png"), raster(ImageFormat::Png, 3, 2)).unwrap();
        fs::write(dir.join("app-2.svg"), LOGO).unwrap();
        assert_eq!(icon(root.path(), "app-2").unwrap().ext, "svg");
        fs::write(dir.join("app-2.svg"), "<svg onload='x()'/>").unwrap();
        let png = icon(root.path(), "app-2").unwrap();
        assert_eq!(png.ext, "png");
        assert_eq!(image::load_from_memory(&png.bytes).unwrap().width(), 3);
        fs::write(dir.join("app-2.png"), raster(ImageFormat::Jpeg, 2, 1)).unwrap();
        let webp = icon(root.path(), "app-2").unwrap();
        assert_eq!(webp.ext, "png");
        assert_eq!(image::load_from_memory(&webp.bytes).unwrap().width(), 4);
    }

    #[test]
    fn backgrounds_validate_type_and_remove_comments_and_trailing_bytes() {
        let root = fixture();
        for (ext, format) in [
            ("jpg", ImageFormat::Jpeg),
            ("jpeg", ImageFormat::Jpeg),
            ("png", ImageFormat::Png),
            ("webp", ImageFormat::WebP),
        ] {
            let name = format!("fond.{ext}");
            let file = root.path().join("backgrounds").join(&name);
            let mut input = raster(format, 7, 5);
            if format == ImageFormat::Jpeg {
                let comment = [
                    vec![0xff, 0xfe, 0, (SECRET.len() + 2) as u8],
                    SECRET.as_bytes().to_vec(),
                ]
                .concat();
                input.splice(2..2, comment);
            }
            input.extend_from_slice(SECRET.as_bytes());
            fs::write(&file, input).unwrap();
            let art = background(root.path(), &name).unwrap();
            let output = match art.ext {
                "jpg" => ImageFormat::Jpeg,
                "png" => ImageFormat::Png,
                _ => panic!("extension de sortie"),
            };
            assert_eq!(image::guess_format(&art.bytes).unwrap(), output);
            assert!(
                !art.bytes
                    .windows(SECRET.len())
                    .any(|w| w == SECRET.as_bytes())
            );
            let decoded = image::load_from_memory(&art.bytes).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (7, 5));
            fs::write(&file, LOGO).unwrap();
            assert!(background(root.path(), &name).is_none());
        }
    }

    #[test]
    fn bound_output_and_keep_compressed_metadata_away_from_decoders() {
        let png = raster(ImageFormat::Png, 3, 1);
        let mut annotated = png.clone();
        // Blocs auxiliaires avec flux zlib vide et CRC, juste après IHDR.
        for chunk in [
            &b"\0\0\0\x0ezTXtnote\0\0\x78\x9c\x03\0\0\0\0\x01\x7c\xc7\x2c\x4e"[..],
            &b"\0\0\0\x0eiCCPnote\0\0\x78\x9c\x03\0\0\0\0\x01\x31\x64\x06\xdc"[..],
            &b"\0\0\0\x11iTXtnote\0\x01\0\0\0\x78\x9c\x03\0\0\0\0\x01\xaa\x22\xcd\x5d"[..],
        ] {
            annotated.splice(33..33, chunk.iter().copied());
        }
        assert_eq!(png_pixels(&annotated), png_pixels(&png));
        assert!(pixels(&annotated, "png", true).is_some());
        annotated[33..37].fill(0xff);
        assert!(pixels(&annotated, "png", true).is_none());
        let mut webp = raster(ImageFormat::WebP, 3, 1);
        webp[16..20].fill(0xff);
        assert!(pixels(&webp, "webp", true).is_none());
        let decoded = DynamicImage::new_rgb8(5, 6);
        assert!(encode(&decoded, true, 10).is_none());
        assert!(encode(&decoded, false, 10).is_none());
    }

    #[test]
    fn reject_oversized_truncated_and_mismatched_images() {
        let root = fixture();
        let file = root.path().join("backgrounds/fond.png");
        let small = raster(ImageFormat::Png, 2, 1);
        for bytes in [
            raster(ImageFormat::Png, 2561, 1),
            raster(ImageFormat::Png, 1600, 1601),
            raster(ImageFormat::WebP, 2, 1),
            small[..32].to_vec(),
            vec![],
        ] {
            fs::write(&file, bytes).unwrap();
            assert!(background(root.path(), "fond.png").is_none());
        }
        fs::write(&file, small).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_len(4 * 1024 * 1024 + 1)
            .unwrap();
        assert!(background(root.path(), "fond.png").is_none());
        fs::write(
            root.path().join("icons/app.png"),
            raster(ImageFormat::Png, 1, 1025),
        )
        .unwrap();
        assert!(icon(root.path(), "app").is_none());
        fs::write(
            root.path().join("icons/app.svg"),
            format!("{LOGO}{}", " ".repeat(256 * 1024)),
        )
        .unwrap();
        assert!(icon(root.path(), "app").is_none());
    }

    #[test]
    fn rebuild_geometry_inline_paint_and_local_gradients_without_metadata() {
        let input = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
            <svg xmlns="http://www.w3.org/2000/svg" xml:space="preserve" viewBox="0 0 96 96">
            <!-- {SECRET} --><title>{SECRET}</title><desc>{SECRET}</desc><metadata>{SECRET}</metadata>
            <defs><linearGradient id="{SECRET}" x1="0%" y1="20%" x2="100%" y2="120%">
            <stop offset="0" style="stop-color:#747bff"/><stop offset="1" stop-color="#fff"/>
            </linearGradient></defs>
            <g id="{SECRET}-g" transform="translate(0 172) scale(1 -1)">
            <circle cx="4" cy="3" r="2" fill="url(#{SECRET})"/>
            <path style="fill:#0cf;stroke-width:2;fill-rule:evenodd" d="M1.5 2c1-3.5 4 2 3 2z"/>
            </g></svg>"##
        );
        let art = svg(input.as_bytes()).unwrap();
        assert_eq!(art.ext, "svg");
        let text = std::str::from_utf8(&art.bytes).unwrap();
        for private in [SECRET, "<!--", "<metadata", "style=", "<?xml"] {
            assert!(!text.contains(private));
        }
        let parsed = roxmltree::Document::parse(text).unwrap();
        let gradient = parsed
            .descendants()
            .find(|n| n.has_tag_name("linearGradient"))
            .unwrap();
        let circle = parsed
            .descendants()
            .find(|n| n.has_tag_name("circle"))
            .unwrap();
        assert_eq!(
            circle.attribute("fill").unwrap(),
            format!("url(#{})", gradient.attribute("id").unwrap())
        );
        assert!(
            parsed
                .descendants()
                .any(|n| n.has_tag_name("path") && n.attribute("fill") == Some("#0cf"))
        );
    }

    #[test]
    fn reject_active_ambiguous_external_or_unbounded_vectors() {
        for child in [
            "<script/>",
            "<foreignObject/>",
            "<animate/>",
            "<image href='file:///x'/>",
            "<use href='#x'/>",
            "<style>@import 'https://x';</style>",
            "<g onload='x()'/>",
            "<path d='M1 2z' fill='url(https://x)'/>",
            "<path d='M1 2z' style='fill:url(//x)'/>",
            "<path d='M1 2z' fill='url(#missing)'/>",
            "<path d='M1 2z' style='fill:#fff;cursor:url(file:///x)'/>",
            "<path d='M1 2z' style='fill:u\\72l(//x)'/>",
            "<path d='M1 2z &amp;'/>",
            "<title>&#65;</title>",
            "<metadata><script/></metadata>",
            "<g xmlns='urn:unknown'/>",
            "<g xml:base='//x'/>",
            "<path d='M1e100 0'/>",
            "<circle r='NaN'/>",
            "<text>secret</text>",
        ] {
            let text = format!("<svg viewBox='0 0 48 48'>{child}<path d='M1 2z'/></svg>");
            assert!(svg(text.as_bytes()).is_none(), "{child}");
        }
        for prefix in [
            "<!DOCTYPE svg>",
            "<!DOCTYPE svg [<!ENTITY x 'x'>]>",
            "<?xml-stylesheet href='//x'?>",
        ] {
            assert!(svg(format!("{prefix}{LOGO}").as_bytes()).is_none());
        }
        for area in ["0 0 0 48", "0 0 48 -1", "0 0 1e99 1", "0 0 1 1 1"] {
            assert!(svg(LOGO.replace("0 0 24 24", area).as_bytes()).is_none());
        }
        assert!(svg(LOGO.replace("<svg", "<svg width='1000000'").as_bytes()).is_none());
        assert!(svg(b"<svg><path d='M1 2z'/></svg>").is_none());
        assert!(svg(b"<svg/>").is_none());
    }

    #[test]
    fn refuse_links_and_changed_file_or_directory_even_when_bytes_match() {
        let root = fixture();
        let dir = root.path().join("icons");
        let file = dir.join("app.svg");
        let outside = root.path().join("outside.svg");
        fs::write(&outside, LOGO).unwrap();
        symlink(&outside, &file).unwrap();
        assert!(icon(root.path(), "app").is_none());
        fs::remove_file(&file).unwrap();
        fs::hard_link(&outside, &file).unwrap();
        assert!(icon(root.path(), "app").is_none());
        fs::remove_file(&file).unwrap();
        fs::write(&file, LOGO).unwrap();
        assert!(
            read_stable(root.path(), "icons", "app.svg", 1024, |bytes| {
                fs::write(&file, LOGO.replace("#abc", "#def")).unwrap();
                svg(bytes)
            })
            .is_none()
        );
        fs::write(&file, LOGO).unwrap();
        assert!(
            read_stable(root.path(), "icons", "app.svg", 1024, |bytes| {
                fs::rename(&outside, &file).unwrap();
                svg(bytes)
            })
            .is_none()
        );
        let other = root.path().join("other");
        assert!(
            read_stable(root.path(), "icons", "app.svg", 1024, |bytes| {
                fs::rename(&dir, &other).unwrap();
                fs::create_dir(&dir).unwrap();
                fs::write(&file, LOGO).unwrap();
                svg(bytes)
            })
            .is_none()
        );
        let alias = root.path().join("alias");
        symlink(root.path(), &alias).unwrap();
        assert!(icon(root.path(), "app").is_some());
        assert!(icon(&alias, "app").is_none());
        fs::remove_dir_all(&dir).unwrap();
        symlink(&other, &dir).unwrap();
        assert!(icon(root.path(), "app").is_none());
    }
}
