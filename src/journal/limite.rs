//! Même cadence pour les deux journaux, sans dépendance au transport.
use std::time::Instant;

#[derive(Default)]
pub(super) struct Cadence {
    recent: [Option<Instant>; 3],
    repeats: u32,
}

impl Cadence {
    // Une transition n'efface pas un incident tant que son événement n'a
    // pas pu sortir. Chaque source a sa propre minute glissante.
    pub(super) fn admit(&mut self, now: Instant, unchanged: bool, normal: bool) -> Option<u32> {
        let since = |at| now.saturating_duration_since(at).as_secs();
        if self.recent[0].is_some_and(|t| since(t) < 60)
            || (unchanged
                && self.recent[2].is_some_and(|t| since(t) < if normal { 60 } else { 900 }))
        {
            self.repeats = self.repeats.saturating_add(1);
            return None;
        }
        self.recent.rotate_left(1);
        self.recent[2] = Some(now);
        Some(std::mem::take(&mut self.repeats))
    }
}
