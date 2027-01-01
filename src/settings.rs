//! Contrat privé de config.yaml. Construire la projection publique champ par champ.
use serde::{Deserialize, Serialize};
use serde_saphyr::{
    granit_parser::{Scanner, StrInput, TokenType},
    path_map::{PathKey, PathMap},
};
use std::collections::{BTreeMap, BTreeSet};

pub mod grid;

pub const EXAMPLE: &str = include_str!("../config.example.yaml");
pub const MAX_BYTES: usize = 128 * 1024;

// Une clé facultative peut être omise. Une clé présente mais vide signale
// une écriture incomplète et ne doit pas supprimer le choix précédent.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub version: u8,
    pub apparence: Appearance,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub positions: Option<Vec<Option<String>>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub libres: Option<[usize; 5]>,
    pub categories: Vec<Category>,
    pub modules: Vec<Module>,
    pub raccourcis: Vec<Shortcut>,
    pub collectes: BTreeMap<String, u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub volumes: BTreeMap<String, String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub bookorbit: Option<BookOrbit>,
    pub alertes: Alerts,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub titre: String,
    pub theme: Theme,
    pub fond: String,
    #[serde(default, deserialize_with = "background_mode")]
    pub animation_fond: Background,
    #[serde(default, deserialize_with = "background_material")]
    pub matiere_fond: BackgroundMaterial,
    #[serde(default, skip_serializing_if = "grid::default_choice")]
    pub couleur_lueur: grid::Glow,
    #[serde(default, skip_serializing_if = "grid::default_choice")]
    pub theme_decor: grid::DecorTheme,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub image_fond: Option<String>,
    pub accent: String,
    pub flou_px: u8,
    pub espacement_px: u8,
    pub animations: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    #[default]
    Pulse,
    Balayage,
    BalayageLibre,
    Fixe,
    Circuit,
    Interieur,
}

fn background_mode<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Background, D::Error> {
    Ok(match serde_json::Value::deserialize(de)?.as_str() {
        Some("balayage") => Background::Balayage,
        Some("balayage_libre") => Background::BalayageLibre,
        Some("fixe") => Background::Fixe,
        Some("circuit") => Background::Circuit,
        Some("interieur") => Background::Interieur,
        _ => Background::Pulse,
    })
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundMaterial {
    #[default]
    Plastique,
    MetalBrosse,
    MetalTexture,
    Carbone,
}

fn background_material<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<BackgroundMaterial, D::Error> {
    Ok(match serde_json::Value::deserialize(de)?.as_str() {
        Some("metal_brosse") => BackgroundMaterial::MetalBrosse,
        Some("metal_texture") => BackgroundMaterial::MetalTexture,
        Some("carbone") => BackgroundMaterial::Carbone,
        _ => BackgroundMaterial::Plastique,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    // Conserver les anciens fichiers lisibles sans rétablir les variantes retirées.
    #[serde(alias = "auto", alias = "clair")]
    Sombre,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Category {
    pub id: String,
    pub nom: String,
    pub ordre: u16,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub id: String,
    pub categorie: String,
    #[serde(default = "visible", skip_serializing_if = "is_visible")]
    pub afficher: bool,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub ordre: Option<u16>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub portrait: Option<u16>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub compact: Option<u16>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub taille: Option<Size>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub couleur: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub lien: Option<String>,
}

fn visible() -> bool {
    true
}

fn is_visible(value: &bool) -> bool {
    *value
}

impl Module {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            categorie: "accueil".into(),
            afficher: true,
            ordre: None,
            portrait: None,
            compact: None,
            taille: None,
            couleur: None,
            lien: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    S,
    M,
    L,
    XL,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    pub id: String,
    pub nom: String,
    pub url: String,
    pub categorie: String,
    pub ordre: u16,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub portrait: Option<u16>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub compact: Option<u16>,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookOrbit {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub bd: Option<i64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub bandes_dessinees: Option<i64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub comics: Option<i64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub livres: Option<i64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub manga: Option<i64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub mangas: Option<i64>,
}

impl BookOrbit {
    // Noms exacts côté source. Les utiliser aussi pour identifier les données
    // réutilisables après une modification de la configuration.
    pub(crate) fn libraries(&self) -> impl Iterator<Item = (&'static str, i64)> {
        [
            ("BD", self.bd),
            ("Bandes dessinées", self.bandes_dessinees),
            ("Comics", self.comics),
            ("Livres", self.livres),
            ("Manga", self.manga),
            ("Mangas", self.mangas),
        ]
        .into_iter()
        .filter_map(|(name, id)| id.map(|id| (name, id)))
    }

    // Une rubrique d'affichage n'autorise jamais à elle seule une lecture.
    pub(crate) fn group(name: &str) -> &str {
        match name {
            "Bandes dessinées" => "BD",
            "Mangas" => "Manga",
            other => other,
        }
    }

    pub fn groups(&self) -> impl Iterator<Item = (&'static str, i64)> {
        self.libraries().map(|(name, id)| (Self::group(name), id))
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alerts {
    /// L'ancien module masqué reste sans sorties externes après migration.
    #[serde(default, skip_serializing_if = "grid::default_choice")]
    pub local_uniquement: bool,
    pub seuils: Vec<Threshold>,
    pub confirmation_s: u32,
    pub retablissement_s: u32,
    #[serde(default = "enabled")]
    pub avis_retablissement: bool,
    pub regroupement_s: u32,
    pub silence_s: u32,
    pub plages_silencieuses: Vec<QuietHours>,
    pub canaux: Vec<Channel>,
}

fn enabled() -> bool {
    true
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Threshold {
    pub mesure: Metric,
    pub avertissement: u8,
    pub critique: u8,
}

impl Threshold {
    pub(crate) fn valid(&self) -> bool {
        self.avertissement < self.critique && self.critique <= 100
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Metric {
    Cpu,
    Ram,
    Stockage,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuietHours {
    pub debut: String,
    pub fin: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Telegram,
    Discord,
    Ntfy,
    Smtp,
    Webhook,
}

#[derive(Debug)]
pub struct Diagnostic {
    pub field: &'static str,
    pub code: &'static str,
    pub line: Option<usize>,
}
impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.field, self.code)?;
        if let Some(line) = self.line {
            write!(f, ", ligne {line}")?;
        }
        Ok(())
    }
}

fn document(code: &'static str, line: Option<usize>) -> Diagnostic {
    Diagnostic {
        field: "document",
        code,
        line,
    }
}

fn yaml_error(text: &str, line: usize) -> Diagnostic {
    // Une erreur YAML, y compris le nom d'une clé inconnue, peut citer un secret.
    // Ne jamais rendre le message du parseur. Seuls ces noms littéraux sont sûrs.
    let key = text
        .lines()
        .nth(line.saturating_sub(1))
        .and_then(|s| s.trim().split_once(':'));
    let field = [
        "version",
        "apparence",
        "titre",
        "volumes",
        "theme",
        "fond",
        "animation_fond",
        "couleur_lueur",
        "theme_decor",
        "positions",
        "libres",
        "matiere_fond",
        "image_fond",
        "accent",
        "flou_px",
        "espacement_px",
        "animations",
        "categories",
        "modules",
        "raccourcis",
        "collectes",
        "bookorbit",
        "alertes",
        "seuils",
        "plages_silencieuses",
        "canaux",
        "confirmation_s",
        "retablissement_s",
        "avis_retablissement",
        "regroupement_s",
        "silence_s",
        "id",
        "nom",
        "categorie",
        "afficher",
        "ordre",
        "portrait",
        "compact",
        "taille",
        "couleur",
        "lien",
        "url",
        "bd",
        "bandes_dessinees",
        "comics",
        "livres",
        "manga",
        "mangas",
        "debut",
        "fin",
        "mesure",
        "avertissement",
        "critique",
    ]
    .into_iter()
    .find(|k| key.is_some_and(|(name, _)| name == *k))
    .unwrap_or("document");
    Diagnostic {
        field,
        code: "YAML invalide",
        line: Some(line),
    }
}

impl Settings {
    pub fn parse(bytes: &[u8], catalog: &BTreeSet<String>) -> Result<Self, Diagnostic> {
        if bytes.len() > MAX_BYTES {
            return Err(document("fichier trop grand", None));
        }
        let text = std::str::from_utf8(bytes).map_err(|_| document("UTF-8 invalide", None))?;
        let mut lines = text.trim_end().lines();
        if lines.next_back() != Some("...") {
            return Err(document(
                "fin de document absente",
                Some(text.lines().count().max(1)),
            ));
        }
        if let Some(i) = lines.position(|line| {
            line.starts_with("...") && line.split_ascii_whitespace().next() == Some("...")
        }) {
            return Err(document("plusieurs fins de document", Some(i + 1)));
        }
        // Un tag YAML standard (par exemple !!int) peut contourner le typage.
        // Le scanner distingue les indicateurs des caractères cités dans le texte.
        for token in Scanner::new(StrInput::new(text)) {
            let token = token.map_err(|e| yaml_error(text, e.marker().line()))?;
            if matches!(
                token.token_type(),
                TokenType::Tag { .. }
                    | TokenType::TagDirective { .. }
                    | TokenType::Anchor { .. }
                    | TokenType::Alias { .. }
                    | TokenType::VersionDirective { .. }
            ) {
                return Err(yaml_error(text, token.span().start.line()));
            }
        }
        let options = serde_saphyr::options! {
            strict_booleans: true,
            no_schema: true,
            strict_indentation: true,
            merge_keys: serde_saphyr::MergeKeyPolicy::Error,
            duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
            with_snippet: false,
            allow_numeric_underscores: false,
            leading_zero_numbers_as_strings: true,
            budget: serde_saphyr::budget! {
                max_documents: 1, max_depth: 12, flow_nesting_limit: 12,
                max_nodes: 16384, max_anchors: 0, max_aliases: 0,
            },
        };
        let (mut settings, paths) =
            serde_saphyr::with_deserializer_from_str_with_options(text, options, |de| {
                de.deserialize_with_path_map::<Self>()
            })
            .map_err(|e| match e.location() {
                Some(loc) => yaml_error(text, loc.line() as usize),
                None => document("YAML invalide", None),
            })?;
        settings.validate(catalog, &paths)?;
        Ok(settings)
    }

    /// Génération initiale ou migration uniquement. Le fichier édité reste intact.
    pub fn to_yaml(&self) -> Result<String, Diagnostic> {
        let header = EXAMPLE
            .split_once("\nversion:")
            .ok_or_else(|| document("modèle invalide", None))?
            .0;
        let options = serde_saphyr::ser_options! { compact_list_indent: false };
        let yaml = serde_saphyr::to_string_with_options(self, options)
            .map_err(|_| document("sérialisation impossible", None))?;
        let text = format!("{header}\n{}\n...\n", yaml.trim_end());
        if text.len() > MAX_BYTES {
            return Err(document("fichier trop grand", None));
        }
        Ok(text)
    }

    fn validate(&mut self, catalog: &BTreeSet<String>, paths: &PathMap) -> Result<(), Diagnostic> {
        let root = PathKey::new();
        let check = |ok: bool, path: &PathKey, field: &'static str| {
            if ok {
                return Ok(());
            }
            let line = paths
                .locations_exact_or_ancestor(&path.clone().join_key(field))
                .map(|site| site.reference_location.line() as usize);
            Err(Diagnostic {
                field,
                code: "valeur ou référence invalide",
                line,
            })
        };
        check(self.version == 1, &root, "version")?;
        let mut names = BTreeSet::new();
        for (role, name) in &self.volumes {
            check(
                crate::smart_wire::VOLUMES.contains(&role.as_str())
                    && label(name)
                    && name.trim() == name
                    && name.chars().count() <= 12
                    && name
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
                    && name.chars().any(char::is_alphanumeric)
                    && names.insert(name.to_lowercase()),
                &root,
                "volumes",
            )?;
        }
        // Les copies du premier prototype ne portaient pas l'identité des décors.
        // La fixer dans la forme canonique sans réécrire le document original.
        match self.grid() {
            Ok(grid) if self.positions.is_some() => self.libres = Some(grid.free()),
            Ok(_) => {}
            Err(field) => check(false, &root, field)?,
        }
        let appearance = PathKey::from("apparence");
        let a = &self.apparence;
        check(label(&a.titre), &appearance, "titre")?;
        check(color(&a.fond), &appearance, "fond")?;
        check(
            a.image_fond
                .as_deref()
                .is_none_or(crate::personal_art::valid_background_name),
            &appearance,
            "image_fond",
        )?;
        check(color(&a.accent), &appearance, "accent")?;
        check(a.flou_px <= MAX_STYLE_PX, &appearance, "flou_px")?;
        check(
            a.espacement_px <= MAX_STYLE_PX,
            &appearance,
            "espacement_px",
        )?;

        let mut categories = BTreeSet::new();
        let mut ranks = BTreeSet::new();
        for (i, c) in self.categories.iter().enumerate() {
            let p = PathKey::from("categories").join_index(i);
            check(id(&c.id) && categories.insert(c.id.as_str()), &p, "id")?;
            check(label(&c.nom), &p, "nom")?;
            check(c.ordre > 0 && ranks.insert(c.ordre), &p, "ordre")?;
        }
        let known =
            |name: &str| matches!(name, "clock" | "weather" | "alerts") || catalog.contains(name);
        let mut names = BTreeSet::new();
        let mut positions = BTreeSet::new();
        let mut place = |p: &PathKey,
                         category: &str,
                         order: Option<u16>,
                         portrait: Option<u16>,
                         compact: Option<u16>| {
            check(categories.contains(category), p, "categorie")?;
            for (field, rank) in [
                ("ordre", order),
                ("portrait", portrait.or(order)),
                ("compact", compact.or(order)),
            ] {
                if let Some(rank) = rank {
                    check(
                        rank > 0 && positions.insert((category.to_owned(), field, rank)),
                        p,
                        field,
                    )?;
                }
            }
            Ok(())
        };
        for (i, m) in self.modules.iter().enumerate() {
            let p = PathKey::from("modules").join_index(i);
            check(
                id(&m.id) && m.id != "additions" && known(&m.id) && names.insert(m.id.as_str()),
                &p,
                "id",
            )?;
            check(
                m.afficher
                    || !(matches!(m.id.as_str(), "clock" | "weather")
                        || (self.positions.is_some() && grid::native(&m.id))),
                &p,
                "afficher",
            )?;
            check(m.lien.as_deref().is_none_or(public_link), &p, "lien")?;
            check(m.couleur.as_deref().is_none_or(color), &p, "couleur")?;
            place(&p, &m.categorie, m.ordre, m.portrait, m.compact)?;
        }
        check(
            names.contains("clock") && names.contains("weather"),
            &root,
            "modules",
        )?;
        for (i, s) in self.raccourcis.iter().enumerate() {
            let p = PathKey::from("raccourcis").join_index(i);
            check(
                id(&s.id)
                    && s.id != "additions"
                    && (self.positions.is_none() || !grid::native(&s.id))
                    && !known(&s.id)
                    && names.insert(s.id.as_str()),
                &p,
                "id",
            )?;
            check(label(&s.nom), &p, "nom")?;
            check(public_link(&s.url), &p, "url")?;
            place(&p, &s.categorie, Some(s.ordre), s.portrait, s.compact)?;
        }
        for (name, interval) in &self.collectes {
            if !(name == "additions" || known(name)) || !(1..=1800).contains(interval) {
                let line = paths
                    .locations_exact(&PathKey::from("collectes").join_key(name))
                    .map(|site| site.reference_location.line() as usize);
                return Err(Diagnostic {
                    field: "collectes",
                    code: "collecte invalide",
                    line,
                });
            }
        }
        if let Some(book) = &self.bookorbit {
            let path = PathKey::from("bookorbit");
            check(
                book.bd.is_none() || book.bandes_dessinees.is_none(),
                &path,
                "bandes_dessinees",
            )?;
            check(
                book.manga.is_none() || book.mangas.is_none(),
                &path,
                "mangas",
            )?;
            let mut ids = BTreeSet::new();
            for (field, value) in [
                ("bd", book.bd),
                ("bandes_dessinees", book.bandes_dessinees),
                ("comics", book.comics),
                ("livres", book.livres),
                ("manga", book.manga),
                ("mangas", book.mangas),
            ] {
                if let Some(value) = value {
                    check(value > 0 && ids.insert(value), &path, field)?;
                }
            }
        }
        let p = PathKey::from("alertes");
        let a = &self.alertes;
        check(a.confirmation_s > 0, &p, "confirmation_s")?;
        check(a.retablissement_s > 0, &p, "retablissement_s")?;
        let mut metrics = BTreeSet::new();
        for (i, threshold) in a.seuils.iter().enumerate() {
            let p = p.clone().join_key("seuils").join_index(i);
            check(metrics.insert(threshold.mesure), &p, "mesure")?;
            check(threshold.valid(), &p, "critique")?;
        }
        for (i, hours) in a.plages_silencieuses.iter().enumerate() {
            let p = p.clone().join_key("plages_silencieuses").join_index(i);
            check(time(&hours.debut), &p, "debut")?;
            check(time(&hours.fin) && hours.debut != hours.fin, &p, "fin")?;
        }
        check(
            a.canaux.iter().collect::<BTreeSet<_>>().len() == a.canaux.len(),
            &p,
            "canaux",
        )
    }
}

fn id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

pub(crate) fn label(value: &str) -> bool {
    !value.trim().is_empty() && value.chars().count() <= 120 && !value.chars().any(char::is_control)
}

pub(crate) const MAX_STYLE_PX: u8 = 64;

pub(crate) fn color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

fn time(value: &str) -> bool {
    matches!(
        value.as_bytes(),
        [b'0'..=b'1', b'0'..=b'9', b':', b'0'..=b'5', b'0'..=b'9']
            | [b'2', b'0'..=b'3', b':', b'0'..=b'5', b'0'..=b'9']
    )
}

fn public_link(value: &str) -> bool {
    if value.len() > 2048
        || value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '@' | '%' | '\\' | '='))
    {
        return false;
    }
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    // Examiner aussi le chemin saisi avant la normalisation de « /../ » par Url.
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && !rest.starts_with('/')
        && !rest.split('/').any(|s| matches!(s, "." | ".."))
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().split('/').all(|segment| {
            segment.len() <= 32
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
                && !matches!(
                    segment.to_ascii_lowercase().as_str(),
                    "token"
                        | "access_token"
                        | "auth"
                        | "password"
                        | "secret"
                        | "apikey"
                        | "api_key"
                        | "key"
                        | "bearer"
                        | "webhooks"
                )
        })
}
