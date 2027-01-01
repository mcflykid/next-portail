//! Lecture publique strictement limitée à la collection sélectionnée et à la
//! projection de la même génération de catalogue.
use super::{Catalog, DecorTheme, View};
#[cfg(test)]
use super::{Value, json};
use crate::personal_art::collections::Collections;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

impl Catalog {
    pub fn capture(active: BTreeSet<String>, generation: u64, packs: &Collections) -> Self {
        Self {
            active,
            monitoring: false,
            generation,
            themes: packs.names().clone(),
            images: packs.revision(),
            source: None,
        }
    }
}
impl View {
    // Même décision pour l’en-tête de grille, son empreinte et les images.
    // Ne jamais envoyer une collection demandée mais absente du catalogue.
    pub fn public_decor<'p>(&self, packs: &'p Collections) -> Option<&'p str> {
        if self.catalog.images != packs.revision() {
            return None;
        }
        packs.selected(&self.settings.apparence.theme_decor)
    }

    /// Seules les empreintes des WebP réencodées, dans leur ordre public,
    /// suivent le JSON servi. Les empreintes des fichiers sources restent privées.
    pub fn public_grid(&self, packs: &Collections) -> (Vec<u8>, String) {
        let body = self.public_positions().to_string().into_bytes();
        let mut hash = Sha256::new();
        hash.update(&body);
        if let Some(slug) = self.public_decor(packs)
            && let Ok(id) = DecorTheme::try_from(slug.to_owned())
        {
            let projection = self
                .settings
                .grid()
                .expect("grille validée")
                .project(&self.catalog.active);
            let mut rank = 1;
            while let Some(index) = projection.manifest_rank(rank) {
                if let Some(webp) = packs.image(&id, index) {
                    hash.update(Sha256::digest(webp));
                }
                rank += 1;
            }
        }
        (body, format!("{:x}", hash.finalize()))
    }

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
            || Some(slug) != self.public_decor(packs)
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
