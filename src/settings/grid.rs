//! Contrat de la grille. La disposition privée garde toutes les réservations.
//! Une projection reçoit les identifiants du catalogue effectif après filtrage.
use super::Settings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const SLOTS: usize = 37;
const FREE: usize = 5;
const CENTER: usize = SLOTS / 2;

#[rustfmt::skip]
const DEFAULT: [Option<&str>; SLOTS] = [
    Some("cpu"), Some("ram"), Some("raid"), Some("settings"),
    Some("storage"), Some("dockhand"), None, Some("beszel"), Some("freebox-delta"),
    None, Some("homebridge"), Some("myelectricaldata"), Some("weather"), Some("freetv"), None,
    Some("dsm"), Some("tautulli"), Some("releases"), Some("clock"), Some("plex"), Some("seerr"), Some("bookorbit"),
    Some("agregarr"), Some("freshrss"), Some("posterizarr"), Some("radarr"), Some("sonarr"), Some("c411"),
    None, Some("prowlarr"), Some("deemix"), Some("github"), None,
    Some("cloudflare"), Some("airvpn"), Some("c411-site"), Some("alerts"),
];

pub(super) fn default_choice<T: Default + PartialEq>(value: &T) -> bool {
    value == &T::default()
}

/// Les quatre liserés natifs sont jaunes, indépendamment de la lueur du fond.
pub fn native(id: &str) -> bool {
    matches!(id, "clock" | "weather" | "alerts" | "settings")
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glow {
    #[default]
    Jaune,
    Bleu,
    Rouge,
    Vert,
}

#[derive(Clone, PartialOrd, Ord, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct DecorTheme(String);

impl Default for DecorTheme {
    fn default() -> Self {
        Self("espace".into())
    }
}

impl TryFrom<String> for DecorTheme {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() > 32
            || !value.starts_with(|c: char| c.is_ascii_lowercase())
            || !value
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || matches!(
                value.as_str(),
                "null"
                    | "true"
                    | "false"
                    | "yes"
                    | "no"
                    | "on"
                    | "off"
                    | "constructor"
                    | "prototype"
            )
        {
            return Err("theme_decor");
        }
        Ok(Self(value))
    }
}

impl DecorTheme {
    pub fn id(&self) -> &str {
        &self.0
    }

    /// Ne jamais publier le choix privé s'il manque dans le catalogue validé.
    pub fn selected<'a>(&self, installed: &'a BTreeSet<Self>) -> Option<&'a str> {
        installed
            .get(self)
            .or_else(|| installed.get(&Self::default()))
            .or_else(|| installed.first())
            .map(Self::id)
    }
}

/// Cette structure privée ne se sérialise pas accidentellement vers un visiteur.
pub struct Grid {
    slots: [Option<&'static str>; SLOTS],
    free: [usize; FREE],
}

impl Settings {
    /// Le défaut ne dépend ni des modules présents ni du résultat de leur collecte.
    pub fn grid(&self) -> Result<Grid, &'static str> {
        let mut slots = DEFAULT;
        if let Some(input) = &self.positions {
            if input.len() != SLOTS || input[CENTER].as_deref() != Some("clock") {
                return Err("positions");
            }
            let mut ids = DEFAULT.into_iter().flatten().collect::<BTreeSet<_>>();
            for (slot, item) in slots.iter_mut().zip(input) {
                *slot = match item.as_deref() {
                    Some(id) => Some(ids.take(id).ok_or("positions")?),
                    None => None,
                };
            }
            if !ids.is_empty() {
                return Err("positions");
            }
        } else if self.libres.is_some() {
            return Err("libres");
        }
        let indices: [usize; FREE] = slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.is_none().then_some(i))
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "positions")?;
        let free = self.libres.unwrap_or(indices);
        let mut sorted = free;
        sorted.sort_unstable();
        if sorted != indices {
            return Err("libres");
        }
        Ok(Grid { slots, free })
    }
}

/// Seule la liste de positions expurgée quitte le serveur.
#[derive(Serialize)]
pub struct Projection {
    positions: Vec<Option<&'static str>>,
    #[serde(skip)]
    ranks: Vec<usize>,
}

impl Projection {
    /// Les deux rangs commencent à 1. La liste du manifeste peut être réordonnée.
    pub fn manifest_rank(&self, public_rank: usize) -> Option<usize> {
        self.ranks.get(public_rank.checked_sub(1)?).copied()
    }
}

impl Grid {
    /// Inclut les emplacements réservés. Pour la lecture privée uniquement.
    pub fn positions(&self) -> &[Option<&'static str>] {
        &self.slots
    }

    pub fn free(&self) -> [usize; FREE] {
        self.free
    }

    /// Appeler après validation des deux dispositions, avec un même catalogue.
    /// Les positions d'un module absent ou désactivé sont indisponibles.
    pub fn permits(&self, next: &Self, active: &BTreeSet<String>) -> bool {
        self.slots
            .iter()
            .zip(next.slots)
            .all(|(&old, new)| old == new || old.is_none_or(|id| native(id) || active.contains(id)))
    }

    /// Utiliser les identifiants du catalogue effectif, jamais une liste
    /// déduite des échantillons, des secrets disponibles ou des erreurs.
    pub fn project(&self, active: &BTreeSet<String>) -> Projection {
        let mut ranks = Vec::new();
        let mut reserved = FREE;
        let positions = self
            .slots
            .iter()
            .enumerate()
            .map(|(index, &slot)| {
                match slot {
                    Some(id) if native(id) || active.contains(id) => return Some(id),
                    Some(_) => {
                        reserved += 1;
                        ranks.push(reserved);
                    }
                    None => {
                        let rank = self
                            .free
                            .iter()
                            .position(|&i| i == index)
                            .expect("case libre");
                        ranks.push(rank + 1);
                    }
                }
                None
            })
            .collect();
        Projection { positions, ranks }
    }
}
