use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const LIMIT: usize = 32 * 1024 * 1024;
struct Entry {
    value: Value,
    expires: Instant,
    size: usize,
}
#[derive(Default)]
pub struct Cache(Mutex<BTreeMap<String, Entry>>);
impl Cache {
    #[cfg(test)]
    pub(crate) fn expiry(&self, key: &str) -> Option<Instant> {
        Some(self.0.lock().ok()?.get(key)?.expires)
    }

    pub fn invalidate(&self, prefix: &str) {
        if let Ok(mut map) = self.0.lock() {
            map.retain(|name, _| !name.starts_with(prefix));
        }
    }
    pub fn get(&self, key: &str) -> Option<Value> {
        let mut map = self.0.lock().ok()?;
        let entry = map.get(key)?;
        if entry.expires > Instant::now() {
            return Some(entry.value.clone());
        }
        map.remove(key);
        None
    }
    pub fn put(
        &self,
        key: &str,
        value: Value,
        ttl: u64,
        alive: Option<&std::sync::atomic::AtomicBool>,
    ) {
        let now = Instant::now();
        let size = key.len() + value.to_string().len();
        let Ok(mut map) = self.0.lock() else { return };
        // Tester sous le même verrou que la purge, après la sérialisation.
        if alive.is_some_and(|flag| !flag.load(std::sync::atomic::Ordering::Acquire)) {
            return;
        }
        map.remove(key);
        if ttl == 0 || size > LIMIT {
            return;
        }
        map.retain(|_, e| e.expires > now);
        let mut used = map.values().map(|e| e.size).sum::<usize>();
        while used + size > LIMIT || map.len() >= 1024 {
            let Some(victim) = map
                .iter()
                .min_by_key(|(_, e)| e.expires)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(old) = map.remove(&victim) {
                used -= old.size
            }
        }
        map.insert(
            key.into(),
            Entry {
                value,
                expires: now + Duration::from_secs(ttl.min(86400)),
                size,
            },
        );
    }
}
#[test]
fn invalidation_and_bound() {
    let cache = Cache::default();
    for i in 0..1030 {
        cache.put(&i.to_string(), Value::from(i), 60, None)
    }
    assert_eq!(cache.0.lock().unwrap().len(), 1024);
    assert!(cache.get("0").is_none());
    assert_eq!(cache.get("1029"), Some(Value::from(1029)));
    cache.put("1029", Value::Null, 0, None);
    assert!(cache.get("1029").is_none());
    cache.invalidate("102");
    let retired = std::sync::atomic::AtomicBool::new(false);
    cache.put("1028", Value::from(1), 60, Some(&retired));
    assert!(cache.get("1028").is_none());
    assert!(cache.get("999").is_some());
}
