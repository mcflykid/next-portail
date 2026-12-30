//! Les plafonds sont exprimés en millionièmes de dollar. Une tentative perdue
//! reste intégralement comptée, même après un arrêt brutal.
use super::{
    Booking,
    config::{Config, Id, Provider},
    transport::Receipt,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Usage {
    requests: u64,
    daily: u64,
    estimated: u64,
    measured: u64,
    remaining: Option<u64>,
    at: i64,
}
impl Usage {
    fn spent(&self) -> u64 {
        self.estimated.saturating_add(self.measured)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    at: i64,
    providers: BTreeMap<Id, Usage>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Accounting {
    updated: i64,
    requests: u64,
    pub next: i64,
    pub serial: u64,
    pub pending: bool,
    providers: BTreeMap<Id, Usage>,
    archive: Vec<Period>,
    exceeded: BTreeMap<Id, u64>,
    balance: Option<Balance>,
}

#[derive(Clone, Serialize, Deserialize)]
enum Currency {
    #[serde(rename = "USD")]
    Usd,
    #[serde(rename = "CNY")]
    Cny,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Balance {
    available: bool,
    currency: Currency,
    amount: String,
    at: i64,
}

impl Balance {
    fn valid(&self) -> bool {
        let amount = self.amount.strip_prefix('-').unwrap_or(&self.amount);
        let digits = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
        self.amount.len() <= 32
            && match amount.split_once('.') {
                None => digits(amount),
                Some((whole, fraction)) => digits(whole) && digits(fraction),
            }
    }

    pub fn read(value: &Value, at: i64) -> Option<Self> {
        let item = value["balance_infos"].as_array()?.first()?;
        let balance = Self {
            available: value["is_available"].as_bool()?,
            currency: serde_json::from_value(item["currency"].clone()).ok()?,
            amount: item["total_balance"].as_str()?.to_owned(),
            at,
        };
        balance.valid().then_some(balance)
    }
}

fn utc(at: i64) -> Option<String> {
    let date = jiff::tz::TimeZone::UTC
        .to_datetime(jiff::Timestamp::from_second(at).ok()?)
        .date()
        .to_string();
    (at >= 0 && date.len() == 10).then_some(date)
}

impl Accounting {
    pub fn read(previous: &Value, now: i64) -> Option<Self> {
        utc(now)?;
        if previous.is_null() {
            return Some(Self {
                updated: now,
                ..Self::default()
            });
        }
        previous["accounting"].as_object()?;
        let ledger: Self = serde_json::from_value(previous["accounting"].clone()).ok()?;
        utc(ledger.updated)?;
        let daily = ledger
            .providers
            .values()
            .try_fold(0_u64, |sum, u| sum.checked_add(u.daily))?;
        if ledger.archive.len() > 12
            || ledger.next < 0
            || ledger.requests > 10_000
            || daily != ledger.requests
            || (ledger.pending && (ledger.serial == 0 || ledger.requests == 0))
            || ledger.next > ledger.updated.saturating_add(86_400)
            || ledger
                .balance
                .as_ref()
                .is_some_and(|b| !b.valid() || !(0..=ledger.updated).contains(&b.at))
            || ledger.providers.values().any(|u| {
                !(0..=ledger.updated).contains(&u.at) || u.requests == 0 || u.daily > u.requests
            })
        {
            return None;
        }
        Some(ledger)
    }

    // Une marche arrière ne renouvelle ni quota ni enveloppe. Le dernier
    // relevé du mois reste modifiable jusqu'au retour du seul lecteur actif.
    pub fn advance(&mut self, now: i64) -> bool {
        if self
            .balance
            .as_ref()
            .is_some_and(|b| !(0..86_400).contains(&now.saturating_sub(b.at)))
        {
            self.balance = None;
        }
        if now < self.updated || self.pending {
            return false;
        }
        let old = utc(self.updated).expect("date privée validée");
        let day = utc(now).expect("date courante validée");
        if old[..7] != day[..7] && !self.providers.is_empty() {
            self.archive.push(Period {
                at: self.updated,
                providers: std::mem::take(&mut self.providers),
            });
            if self.archive.len() > 12 {
                self.archive.remove(0);
            }
        }
        if old != day {
            self.requests = 0;
            for entry in self.providers.values_mut() {
                entry.daily = 0;
            }
        }
        self.updated = now;
        true
    }

    fn total(&self) -> u64 {
        self.providers
            .values()
            .map(Usage::spent)
            .fold(0, u64::saturating_add)
    }

    fn blocked(&self, config: &Config) -> bool {
        self.exceeded.iter().any(|(id, measured)| {
            !config
                .order
                .iter()
                .any(|p| p.id == *id && p.maximum >= *measured)
        })
    }

    // Une réservation par fournisseur et par transaction. Le solde facultatif
    // n'est consulté que si les deux requêtes sont couvertes à l'avance.
    pub fn reserve(&mut self, config: &Config, provider: &Provider) -> Option<bool> {
        if self.pending || (provider.maximum > 0 && self.blocked(config)) {
            return None;
        }
        let fits = |count: u64| {
            let cost = provider.maximum.saturating_mul(count);
            let spent = self.providers.get(&provider.id).map_or(0, Usage::spent);
            self.requests + count <= config.daily
                && (provider.maximum == 0
                    || (cost <= config.monthly.saturating_sub(self.total())
                        && cost <= provider.monthly.saturating_sub(spent)))
        };
        if !fits(1) {
            return None;
        }
        let balance = config.balance && provider.id == Id::DeepSeek && fits(2);
        let count = 1 + u64::from(balance);
        self.serial = self.serial.checked_add(1)?;
        self.pending = true;
        self.requests += count;
        let usage = self.providers.entry(provider.id).or_default();
        usage.requests = usage.requests.saturating_add(count);
        usage.daily += count;
        usage.estimated = usage.estimated.saturating_add(provider.maximum * count);
        Some(balance)
    }

    pub fn settle(&mut self, booking: &Booking, receipt: &Receipt) -> bool {
        if !self.pending || self.serial != booking.serial {
            return false;
        }
        let Some(usage) = self.providers.get_mut(&booking.id) else {
            return false;
        };
        // Seul le travailleur vivant peut prouver que le client n'a
        // jamais été appelé. Un arrêt brutal n'autorise aucun remboursement.
        if receipt.unstarted > 0 {
            let count = receipt.unstarted;
            let reserved = booking.maximum * count;
            if count > booking.count
                || usage.requests < booking.count
                || usage.daily < count
                || usage.estimated < reserved
                || self.requests < count
            {
                return false;
            }
            self.requests -= count;
            usage.requests -= count;
            usage.daily -= count;
            usage.estimated -= reserved;
            if count == booking.count {
                if usage.requests == 0 {
                    if usage.measured != 0 || usage.estimated != 0 {
                        return false;
                    }
                    self.providers.remove(&booking.id);
                }
                self.pending = false;
                return true;
            }
        }
        if let Some(cost) = receipt.measured {
            let Some(remainder) = usage.estimated.checked_sub(booking.maximum) else {
                return false;
            };
            usage.estimated = remainder;
            usage.measured = usage.measured.saturating_add(cost);
            if cost > booking.maximum {
                self.exceeded.insert(booking.id, cost);
            }
        }
        usage.remaining = receipt.remaining;
        usage.at = booking.at;
        if let Some(balance) = &receipt.balance {
            self.balance = Some(balance.clone());
        }
        self.pending = false;
        true
    }

    pub fn notices(&self, config: &Config) -> Vec<Value> {
        let day = utc(self.updated).expect("date privée validée");
        let mut notices = Vec::new();
        let mut check = |provider: Option<Id>,
                         spent: u64,
                         limit: u64,
                         minimum: u64,
                         exceeded: bool,
                         daily: bool| {
            if limit == 0 {
                return;
            }
            let critical = exceeded || spent >= limit || minimum > limit.saturating_sub(spent);
            if critical || u128::from(spent) * 5 >= u128::from(limit) * 4 {
                let mut notice = json!({
                    "kind":if daily {"quota"} else {"budget"},
                    "provider":provider.map_or_else(||json!("global"),|p| json!(p)),
                    "period":if daily {day.as_str()} else {&day[..7]},
                    "level":if critical {"critical"} else {"warning"},
                    "spent":spent,"limit":limit,"unit":if daily {"requests"} else {"microUSD"}
                });
                if !daily {
                    let (measured, estimated) = self
                        .providers
                        .iter()
                        .filter(|(id, _)| provider.is_none_or(|selected| **id == selected))
                        .fold((0u64, 0u64), |(m, e), (_, usage)| {
                            (
                                m.saturating_add(usage.measured),
                                e.saturating_add(usage.estimated),
                            )
                        });
                    notice["measured"] = json!(measured);
                    notice["estimated"] = json!(estimated);
                }
                notices.push(notice);
            }
        };
        check(None, self.requests, config.daily, 1, false, true);
        let minimum = config
            .order
            .iter()
            .map(|p| p.maximum)
            .min()
            .unwrap_or_default();
        check(
            None,
            self.total(),
            config.monthly,
            minimum,
            self.blocked(config),
            false,
        );
        for p in &config.order {
            let spent = self.providers.get(&p.id).map_or(0, Usage::spent);
            let exceeded = self
                .exceeded
                .get(&p.id)
                .is_some_and(|cost| *cost > p.maximum);
            check(Some(p.id), spent, p.monthly, p.maximum, exceeded, false);
        }
        if config.balance
            && config.order.iter().any(|p| p.id == Id::DeepSeek)
            && let Some(b) = &self.balance
        {
            notices.push(json!({"kind":"balance","provider":"deepseek",
                "level":if b.available {"info"} else {"warning"},
                "currency":b.currency,"amount":b.amount,"at":b.at}));
        }
        notices
    }
}
