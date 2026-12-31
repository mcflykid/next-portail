//! Préparation privée de la première disposition, sans écriture sur disque.
use super::{BTreeSet, DISTRIBUTION, invalid, normalized, validate};
use crate::settings::Diagnostic;

pub struct Migration {
    pub original: Vec<u8>,
    pub candidate: Vec<u8>,
}

pub fn prepare(source: &[u8]) -> Result<Migration, Diagnostic> {
    let mut settings = validate(source)?;
    // Une ancienne entrée masquée ne doit autoriser ni appel ni envoi
    // lors de l'apparition de la tuile native. Garder ses options privées.
    if let Some(module) = settings
        .modules
        .iter_mut()
        .find(|m| m.id == "alerts" && !m.afficher)
    {
        module.afficher = true;
        settings.alertes.local_uniquement = true;
    }

    if let Some(index) = settings
        .raccourcis
        .iter()
        .position(|link| link.id == "settings")
    {
        let taken: BTreeSet<_> = settings
            .raccourcis
            .iter()
            .map(|link| link.id.as_str())
            .chain(DISTRIBUTION.iter().map(|&(id, _)| id))
            .collect();
        // N identifiants occupés ne peuvent bloquer N + 1 suffixes distincts.
        let id = (2..=taken.len() + 2)
            .map(|n| format!("settings-{n}"))
            .find(|id| !taken.contains(id.as_str()))
            .ok_or_else(|| invalid("raccourcis", "identifiant indisponible"))?;
        settings.raccourcis[index].id = id;
    }
    let grid = settings
        .grid()
        .map_err(|field| invalid(field, "modèle invalide"))?;
    settings.positions = Some(
        grid.positions()
            .iter()
            .map(|v| v.map(str::to_owned))
            .collect(),
    );
    settings.libres = Some(grid.free());
    let candidate = normalized(&settings)
        .map_err(|_| invalid("document", "configuration non reproductible"))?;
    Ok(Migration {
        original: source.to_vec(),
        candidate,
    })
}
