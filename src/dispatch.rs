//! L'écriture du point de reprise et la diffusion du relevé précèdent
//! toujours le réseau. Revérifier les bornes civiles au départ effectif,
//! même lorsque le délai monotone du transport n'a pas expiré.
use std::sync::Arc;

pub(crate) type Clock = Arc<dyn Fn(i64) -> i64 + Send + Sync>;

pub(crate) fn system() -> Clock {
    Arc::new(|_| jiff::Timestamp::now().as_second())
}

#[derive(Clone)]
pub(crate) struct Window {
    at: i64,
    until: i64,
    clock: Clock,
}

impl Window {
    pub fn new(at: i64, until: i64, clock: &Clock) -> Self {
        // Au prochain jour UTC, les quotas et avertissements de budget
        // doivent être recalculés à partir du compte mis à jour.
        let midnight = at.saturating_add(86_400 - at.rem_euclid(86_400));
        Self {
            at,
            until: until.min(midnight),
            clock: clock.clone(),
        }
    }

    pub fn contains(&self, stamp: i64) -> bool {
        (self.at..self.until).contains(&stamp)
    }

    pub fn current(&self) -> bool {
        self.contains((self.clock)(self.at))
    }
}
