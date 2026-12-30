use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Ok,
    Unknown,
    Warning,
    Critical,
}

#[derive(PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Section {
    Incidents,
    Recoveries,
    Resources,
    Verified,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Fact {
    index: u8,
    level: Level,
    section: Section,
    text: String,
}

pub(super) struct Facts {
    pub revision: String,
    pub digest: String,
    pub events: String,
    pub input: String,
    rows: Vec<Fact>,
}

impl Facts {
    // Uniquement les phrases construites localement par report::build. Ne jamais
    // transmettre la fiche, les titres, les journaux, les codes ou la révision.
    pub fn read(result: &Value) -> Option<Self> {
        let revision = result["revision"].as_str()?;
        let rows = result["facts"].as_array()?;
        if revision.len() != 64
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
            || !(1..=12).contains(&rows.len())
        {
            return None;
        }
        let rows = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                row.as_object()?;
                let fact: Fact = serde_json::from_value(row.clone()).ok()?;
                if usize::from(fact.index) != index
                    || fact.text.trim().is_empty()
                    || fact.text.len() > 480
                    || !fact.text.chars().all(|c| {
                        c.is_alphabetic() || c.is_ascii_digit() || " ,’'.·%°()-".contains(c)
                    })
                    || (fact.section == Section::Incidents) != (fact.level != Level::Ok)
                {
                    return None;
                }
                Some(fact)
            })
            .collect::<Option<Vec<_>>>()?;
        // Les relevés ordinaires et les simples absences de données restent locaux.
        let incidents = rows
            .iter()
            .filter(|r| r.level >= Level::Warning || r.section == Section::Recoveries)
            .map(|r| (r.level, &r.section, &r.text))
            .collect::<Vec<_>>();
        if incidents.is_empty() || rows.iter().filter(|r| r.level == Level::Critical).count() > 3 {
            return None;
        }
        let input = serde_json::to_string(&rows).ok()?;
        let digest = format!("{:x}", Sha256::digest(input.as_bytes()));
        // Une variation ordinaire peut invalider une phrase sans justifier
        // une nouvelle dépense pour l'incident inchangé.
        let events = format!("{:x}", Sha256::digest(serde_json::to_vec(&incidents).ok()?));
        Some(Self {
            revision: revision.to_owned(),
            digest,
            events,
            input,
            rows,
        })
    }

    pub fn render(&self, choice: &Selection) -> Option<String> {
        let indices = &choice.indices;
        if !(1..=3).contains(&indices.len())
            || choice.relations.len() + 1 != indices.len()
            || self
                .rows
                .iter()
                .any(|r| r.level == Level::Critical && !indices.contains(&r.index))
        {
            return None;
        }
        let first = self.rows.get(usize::from(indices[0]))?;
        if self.rows.iter().any(|r| r.level > first.level)
            || (first.level == Level::Ok && first.section != Section::Recoveries)
        {
            return None;
        }
        let mut lines = Vec::new();
        let mut previous = first;
        for (i, &index) in indices.iter().enumerate() {
            let row = self.rows.get(usize::from(index))?;
            if indices[..i].contains(&index) {
                return None;
            }
            if i != 0 {
                let valid = match choice.relations[i - 1] {
                    Relation::Priorite => previous.level > row.level,
                    Relation::MemeNiveau => previous.level == row.level,
                };
                if !valid {
                    return None;
                }
            }
            lines.push(row.text.as_str());
            previous = row;
        }
        Some(lines.join(" "))
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Relation {
    Priorite,
    MemeNiveau,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    indices: Vec<u8>,
    relations: Vec<Relation>,
}
