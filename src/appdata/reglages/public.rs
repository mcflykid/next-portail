//! Lecture publique strictement limitée à la collection sélectionnée et à la
//! projection de la même génération de catalogue.
use super::{Catalog, DecorTheme, View};
#[cfg(test)]
use super::{Value, json};
use crate::personal_art::collections::Collections;
use std::collections::BTreeSet;

impl Catalog {
    pub fn capture(active: BTreeSet<String>, generation: u64, packs: &Collections) -> Self {
        Self {
            active,
            generation,
            themes: packs.names().clone(),
            images: packs.revision(),
            source: None,
        }
    }
}
impl View {
    /// Ces liens sont ceux de la projection du catalogue public existant.
    #[cfg(test)]
    pub fn public_links(&self) -> Value {
        json!(self.settings.raccourcis)
    }
    pub fn decor<'p>(&self, packs: &'p Collections, path: &str) -> Option<&'p [u8]> {
        let (slug, file) = path.strip_prefix("/decors/")?.split_once('/')?;
        let digits = file.strip_suffix(".webp")?;
        if digits.len() != 2
            || !digits.bytes().all(|n| n.is_ascii_digit())
            || Some(slug) != packs.selected(&self.settings.apparence.theme_decor)
            || self.catalog.images != packs.revision()
        {
            return None;
        }
        let rank = digits.parse().ok()?;
        let projection = self.settings.grid().ok()?.project(&self.catalog.active);
        let id = DecorTheme::try_from(slug.to_owned()).ok()?;
        packs.image(&id, projection.manifest_rank(rank)?)
    }
}
#[cfg(test)]
mod tests;
