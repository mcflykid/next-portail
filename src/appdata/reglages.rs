//! Contrat privé de Réglages. Manipule le document validé complet, jamais
//! la liste filtrée du moteur. L'autorisation et le remplacement sur disque
//! appartiennent au service appelant.
use super::{migration, normalized, validate};
use crate::settings::{
    Background, BackgroundMaterial, Settings,
    grid::{DecorTheme, Glow},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Catalog {
    pub active: BTreeSet<String>,
    pub generation: u64,
    pub themes: BTreeMap<DecorTheme, String>,
    pub images: [u8; 32],
    pub source: Option<[u8; 32]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Invalid,
    Conflict,
    Unavailable,
    Uncertain,
}

// Une clé absente garde la valeur antérieure. Une clé à null est invalide.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(de: D) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}
fn choice<'de, T: DeserializeOwned, D: Deserializer<'de>>(de: D) -> Result<T, D::Error> {
    let s = String::deserialize(de)?;
    T::deserialize(serde::de::value::StrDeserializer::new(&s))
}
fn optional_glow<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Glow>, D::Error> {
    choice(de).map(Some)
}
fn appearance<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Appearance>, D::Error> {
    let value = <&serde_json::value::RawValue>::deserialize(de)?;
    if !value.get().starts_with('{') {
        return Err(serde::de::Error::custom("valeurs"));
    }
    serde_json::from_str(value.get())
        .map(Some)
        .map_err(|_| serde::de::Error::custom("valeurs"))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Appearance {
    #[serde(deserialize_with = "choice")]
    matiere_fond: BackgroundMaterial,
    #[serde(deserialize_with = "choice")]
    animation_fond: Background,
    animations: bool,
    #[serde(default, deserialize_with = "optional_glow")]
    couleur_lueur: Option<Glow>,
    #[serde(default, deserialize_with = "present")]
    theme_decor: Option<DecorTheme>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    revision: String,
    #[serde(default, deserialize_with = "appearance")]
    valeurs: Option<Appearance>,
    #[serde(default, deserialize_with = "present")]
    positions: Option<Vec<Option<String>>>,
    #[serde(default, deserialize_with = "present")]
    libres: Option<[usize; 5]>,
}

pub(crate) struct View {
    settings: Settings,
    catalog: Catalog,
    revision: String,
    pub source: [u8; 32],
}

impl View {
    /// Ne pas combiner un document changé hors du portail avec les droits
    /// de déplacement d'un ancien catalogue encore visible.
    pub fn current(bytes: &[u8], catalog: &Catalog, key: &[u8; 32]) -> Result<Self, Refusal> {
        if catalog
            .source
            .is_some_and(|expected| expected != <[u8; 32]>::from(Sha256::digest(bytes)))
        {
            return Err(Refusal::Conflict);
        }
        Self::read(bytes, catalog, key)
    }
    pub fn read(bytes: &[u8], catalog: &Catalog, key: &[u8; 32]) -> Result<Self, Refusal> {
        let migration = migration::prepare(bytes).map_err(|_| Refusal::Unavailable)?;
        let settings = validate(&migration.candidate).map_err(|_| Refusal::Unavailable)?;
        let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| Refusal::Unavailable)?;
        mac.update(b"portail/reglages/v1\0");
        mac.update(&(bytes.len() as u64).to_be_bytes());
        mac.update(bytes);
        mac.update(&catalog.generation.to_be_bytes());
        mac.update(&catalog.images);
        let names = catalog
            .themes
            .iter()
            .map(|(id, name)| (id.id(), name))
            .collect::<Vec<_>>();
        mac.update(
            &serde_json::to_vec(&(&catalog.active, names)).map_err(|_| Refusal::Unavailable)?,
        );
        Ok(Self {
            settings,
            source: Sha256::digest(bytes).into(),
            catalog: catalog.clone(),
            revision: URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()),
        })
    }

    fn selected(&self) -> Option<String> {
        let request = &self.settings.apparence.theme_decor;
        let installed = self.catalog.themes.keys().cloned().collect();
        request.selected(&installed).map(str::to_owned)
    }

    pub fn public_positions(&self) -> Value {
        let grid = self.settings.grid().expect("grille validée");
        json!(grid.project(&self.catalog.active))
    }

    pub fn appearance(&self) -> Value {
        let a = &self.settings.apparence;
        json!({"matiere_fond":a.matiere_fond,"animation_fond":a.animation_fond,
            "animations":a.animations,"couleur_lueur":a.couleur_lueur,"theme_decor":self.selected()})
    }

    /// Seule une requête authentifiée reçoit ces champs. La couche session
    /// ajoute le jeton et le temps restant une fois la lecture terminée.
    pub fn private(&self) -> Value {
        let themes = self
            .catalog
            .themes
            .iter()
            .map(|(id, nom)| json!({"id":id.id(),"nom":nom}))
            .collect::<Vec<_>>();
        json!({"revision":self.revision,"valeurs":self.appearance(),"themes":themes,
            "positions":self.settings.positions,"libres":self.settings.libres})
    }

    /// Le service relit la vue à partir du fichier courant avant chaque PATCH.
    pub fn change(&self, body: &[u8], current: &Catalog) -> Result<Vec<u8>, Refusal> {
        if body.len() > 2048 || body.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
            return Err(Refusal::Invalid);
        }
        let patch: Patch = serde_json::from_slice(body).map_err(|_| Refusal::Invalid)?;
        if patch.revision.len() != 43
            || !patch
                .revision
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || patch.positions.is_some() != patch.libres.is_some()
            || (patch.positions.is_none() && patch.valeurs.is_none())
        {
            return Err(Refusal::Invalid);
        }
        if patch.revision != self.revision || current != &self.catalog {
            return Err(Refusal::Conflict);
        }
        let mut next = self.settings.clone();
        if let (Some(positions), Some(free)) = (patch.positions, patch.libres) {
            let old = self.settings.grid().map_err(|_| Refusal::Unavailable)?;
            next.positions = Some(positions);
            next.libres = Some(free);
            let new = next.grid().map_err(|_| Refusal::Invalid)?;
            if !old.permits(&new, &current.active) {
                return Err(Refusal::Invalid);
            }
        }
        if let Some(changes) = patch.valeurs {
            let appearance = &mut next.apparence;
            appearance.matiere_fond = changes.matiere_fond;
            appearance.animation_fond = changes.animation_fond;
            appearance.animations = changes.animations;
            if let Some(glow) = changes.couleur_lueur {
                appearance.couleur_lueur = glow
            }
            if let Some(theme) = changes.theme_decor {
                if !current.themes.contains_key(&theme) {
                    return Err(Refusal::Invalid);
                }
                if self.selected().as_deref() != Some(theme.id()) {
                    appearance.theme_decor = theme
                }
            }
        }
        normalized(&next).map_err(|_| Refusal::Unavailable)
    }
}
#[cfg(test)]
mod tests;

mod storage;

pub(super) mod api;

mod public;
