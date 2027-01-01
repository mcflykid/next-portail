//! Classement facultatif des faits publics. La transaction du portail enregistre
//! d'abord une réservation privée. Seul dispatch peut ensuite lancer le travail.
mod budget;
mod config;
mod facts;
#[cfg(test)]
pub(crate) mod tests;
mod transport;

use crate::dispatch::{Clock, Window};
use budget::Accounting;
use config::{Config, Id, Provider};
use facts::{Facts, Occurrences, Selection};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};
use transport::Receipt;

struct Request {
    id: Id,
    url: String,
    key: String,
    body: Option<Value>,
    cancel: Arc<AtomicBool>,
    window: Window,
}

struct Response {
    body: Vec<u8>,
    remaining: Option<u64>,
}

type Env = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
type Client = Arc<dyn Fn(Request, Duration) -> Option<Response> + Send + Sync>;

#[derive(Clone)]
struct Booking {
    serial: u64,
    id: Id,
    maximum: u64,
    count: u64,
    at: i64,
    window: Window,
    position: usize,
    digest: String,
    revision: String,
}

struct Job {
    booking: Booking,
    provider: Provider,
    input: String,
    balance: bool,
    deadline: Instant,
}

struct Flight {
    booking: Booking,
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Receipt>,
    receipt: Option<Receipt>,
}

impl Flight {
    fn poll(&mut self) {
        if self.receipt.is_none() {
            self.receipt = match self.receiver.try_recv() {
                Ok(value) => Some(value),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Receipt::default()),
            };
        }
    }

    fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub struct Providers {
    clock: Clock,
    env: Env,
    client: Client,
    staged: Option<Job>,
    running: Option<Flight>,
}

impl Default for Providers {
    fn default() -> Self {
        Self {
            clock: crate::dispatch::system(),
            env: Arc::new(|name| std::env::var(name).ok()),
            client: Arc::new(transport::network),
            staged: None,
            running: None,
        }
    }
}

impl Drop for Providers {
    fn drop(&mut self) {
        if let Some(flight) = &self.running {
            flight.cancel();
        }
    }
}

fn display(view: &mut Value, facts: &Facts, selection: &Selection) -> bool {
    let Some(text) = facts.render(selection) else {
        return false;
    };
    view["selection"] = json!(selection);
    view["digest"] = json!(facts.digest);
    view["summary"] = json!(text);
    view["revision"] = json!(facts.revision);
    true
}

impl Providers {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ne fait aucune lecture réseau. Le résultat entier est privé. Seul
    /// summary, reconstruit avec les faits de la révision courante, est publiable.
    pub fn prepare(&mut self, now: i64, result: &Value, previous: &Value, enabled: bool) -> Value {
        // Une préparation abandonnée ne donne jamais droit à un envoi ultérieur.
        self.staged = None;
        let blocked = || json!({"accounting":{"invalid":true},"notices":[]});
        let Some(mut account) = Accounting::read(previous, now) else {
            if let Some(flight) = &self.running {
                flight.cancel();
            }
            return blocked();
        };
        let current = result["report"]["updatedAt"].as_i64().is_some_and(|at| {
            at > 0
                && at <= now
                && result["report"]["validUntil"]
                    .as_i64()
                    .is_some_and(|until| now < until && until <= at.saturating_add(180))
        });
        let config = if enabled && current {
            Config::read(&self.env)
        } else {
            None
        };
        let facts = config.as_ref().and_then(|_| Facts::read(result));
        let Some(mut sent) = Occurrences::read(&previous["occurrences"]) else {
            if let Some(flight) = &self.running {
                flight.cancel();
            }
            return blocked();
        };
        let mut view = json!({"notices":[]});
        let mut fallback = None;
        // Pendant un redémarrage, la première publication attend souvent
        // les réponses du réseau. Conserver le seul identifiant de tentative
        // pour ne pas refacturer un épisode à l'identique à la reprise.
        if enabled
            && facts.is_none()
            && let Some(key) = previous["attempt"]
                .as_str()
                .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            view["attempt"] = json!(key);
        }
        if let Some(facts) = &facts
            && (previous["attempt"] == facts.events || sent.includes(&facts.occurrences))
        {
            view["attempt"] = json!(facts.events);
            if previous["attempt"] == facts.events
                && !account.pending
                && previous["revision"] == facts.revision
                && previous["digest"] == facts.digest
                && previous["selection"].is_object()
                && let Ok(choice) =
                    serde_json::from_value::<Selection>(previous["selection"].clone())
            {
                display(&mut view, facts, &choice);
            }
        }

        if let Some(flight) = &mut self.running {
            flight.poll();
            let booking = &flight.booking;
            if !account.pending || account.serial != booking.serial {
                flight.cancel();
                return blocked();
            }
            if !booking.window.contains(now)
                || facts
                    .as_ref()
                    .is_none_or(|f| f.revision != booking.revision || f.digest != booking.digest)
                || config
                    .as_ref()
                    .and_then(|c| c.order.get(booking.position))
                    .is_none_or(|p| p.id != booking.id)
            {
                flight.cancel();
            }
            if let Some(receipt) = &flight.receipt {
                // Une réponse tardive peut préciser les frais mais ne peut pas
                // remplacer un rapport actuel ni déclencher un nouvel essai.
                if !account.settle(booking, receipt) {
                    return blocked();
                }
                if !flight.cancel.load(Ordering::Acquire)
                    && let Some(facts) = &facts
                    && !receipt
                        .selection
                        .as_ref()
                        .is_some_and(|s| display(&mut view, facts, s))
                    && receipt.fallback_allowed
                {
                    fallback = Some(booking.position + 1);
                }
            }
        } else {
            // Au redémarrage, la requête réservée a pu partir avant l'arrêt.
            // Garder son estimation et son empreinte sans jamais la rejouer.
            account.pending = false;
        }

        let ready = account.advance(now);
        if let Some(config) = config {
            if ready
                && let Some(facts) = facts
                && (fallback.is_some() || (now >= account.next && view.get("attempt").is_none()))
            {
                for (position, provider) in
                    config.order.iter().enumerate().skip(fallback.unwrap_or(0))
                {
                    let Some(balance) = account.reserve(&config, provider) else {
                        continue;
                    };
                    if !sent.remember(&facts.occurrences) {
                        return blocked();
                    }
                    account.next = now.saturating_add(config.interval);
                    view["attempt"] = json!(facts.events);
                    self.staged = Some(Job {
                        booking: Booking {
                            serial: account.serial,
                            id: provider.id,
                            maximum: provider.maximum,
                            count: 1 + u64::from(balance),
                            at: now,
                            window: Window::new(
                                now,
                                result["report"]["validUntil"].as_i64().unwrap_or(now),
                                &self.clock,
                            ),
                            position,
                            digest: facts.digest,
                            revision: facts.revision,
                        },
                        provider: provider.clone(),
                        input: facts.input,
                        balance,
                        deadline: Instant::now() + config.timeout,
                    });
                    break;
                }
            }
            // Une réservation peut encore être annulée avant le premier
            // appel ou corrigée à la lecture des frais. Ne pas annoncer
            // un seuil transitoire comme un dépassement établi.
            if !account.pending {
                view["notices"] = json!(account.notices(&config));
            }
        }
        if enabled {
            view["occurrences"] = json!(sent);
        }
        view["accounting"] = json!(account);
        view
    }

    /// À appeler uniquement après validation durable de la transaction.
    pub fn dispatch(&mut self) {
        if self.running.as_ref().is_some_and(|f| f.receipt.is_some()) {
            self.running = None;
        }
        if self.running.is_some() {
            return;
        }
        let Some(job) = self.staged.take() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(1);
        let booking = job.booking.clone();
        let stop = cancel.clone();
        let client = self.client.clone();
        let _ = std::thread::Builder::new()
            .name("synthese".into())
            .spawn(move || {
                let _ = sender.send(transport::run(job, client, stop));
            });
        self.running = Some(Flight {
            booking,
            cancel,
            receiver,
            receipt: None,
        });
    }
}
