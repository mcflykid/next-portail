mod sonde;
use crate::{Result, cache::Cache};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

// L’identité d’un fichier n’est utile que pendant l’inventaire des accès.
pub(crate) type Input = (String, Option<(u64, u64, i64, i64)>);

type Handler = dyn Fn(&str, &str) -> Result<Vec<u8>> + Send + Sync;

#[test]
fn legacy_beszel_is_simulation_only() {
    let mut ctx = Context::network();
    // Schéma volontairement impossible, même avant le contrôle d'accès.
    ctx.inputs = Some(Arc::new(
        [("NEXT_BESZEL_URL", Ok("fixture-invalid:".to_owned()))].into(),
    ));
    assert_eq!(ctx.address("beszel", "/api"), Err("invalid"));
    assert_eq!(ctx.api("beszel", "/api"), Err("invalid"));
    assert_eq!(
        ctx.post(
            "beszel",
            "/api/collections/users/auth-with-password",
            Value::Null
        ),
        Err("invalid")
    );
    for key in ["volumes", "system"] {
        let (_, names) = crate::modules::SOURCE_INPUTS
            .iter()
            .find(|row| row.0 == key)
            .unwrap();
        assert!(names.is_empty());
    }
}

#[test]
fn docker_only_reads_the_container_summary() {
    let ctx = Context::mock(0, |_, _| Ok(b"[]".to_vec()));
    let summary = "/containers/json?all=1";
    assert_eq!(ctx.api("docker", summary), Ok(serde_json::json!([])));
    assert_eq!(ctx.post("docker", summary, Value::Null), Err("invalid"));
    for service in ["Docker", "DOCKER", "dOcKeR", "docker ", "", "unknown"] {
        assert_eq!(
            ctx.post(service, summary, Value::Null),
            Err("invalid"),
            "{service}"
        );
        assert_eq!(
            ctx.request(&ctx.agent, service, summary, &[], None),
            Err("invalid"),
            "{service}"
        );
    }
    for service in ["plex", "seerr", "radarr", "dsm", "freebox", "dockhand"] {
        assert_eq!(
            ctx.post(service, "/", Value::Null),
            Err("invalid"),
            "{service}"
        );
    }
    for (service, path) in [
        ("airvpn", "/api/userinfo/"),
        ("beszel", "/api/collections/users/auth-with-password"),
        ("bookorbit", "/api/v1/libraries/1/books"),
    ] {
        assert_eq!(
            ctx.post(service, path, Value::Null),
            Ok(serde_json::json!([]))
        );
    }
    for path in [
        "/events",
        "/containers/json",
        "/containers/json?all=1&size=1",
        "/containers/test/stats?stream=0&one-shot=1",
        "/containers/test/json",
        "/containers/test/logs?stdout=1",
    ] {
        assert_eq!(ctx.api("docker", path), Err("invalid"));
    }
    assert_eq!(
        ctx.request(
            &ctx.agent,
            "docker",
            summary,
            &[("X-Example", "test")],
            None
        ),
        Err("invalid")
    );
}
#[derive(Clone)]
pub struct Context {
    pub(crate) alive: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(crate) active: Option<Arc<BTreeSet<String>>>,
    pub(crate) owners: Option<Arc<BTreeSet<(&'static str, &'static str)>>>,
    pub(crate) poster_scope: Option<Arc<BTreeSet<String>>>,
    pub(crate) calendar_denials: std::sync::OnceLock<crate::modules::releases::Denials>,
    pub(crate) inputs: Option<Arc<crate::origins::Inputs>>,
    #[cfg(test)]
    pub(crate) poster_ready: fn(&Self, &str) -> bool,
    pub(crate) output: PathBuf,
    pub(crate) appdata: Option<PathBuf>,
    pub(crate) decor: Option<String>,
    pub(crate) settings: Option<Arc<crate::settings::Settings>>,
    fixture_books: Option<crate::settings::BookOrbit>,
    #[cfg(test)]
    pub(crate) blocks: Option<PathBuf>,
    pub(crate) cache: Arc<Cache>,
    pub(crate) alert_display: crate::appdata::alertes::Shared,
    pub(crate) samples: Arc<Mutex<()>>,
    pub(crate) thermal: Arc<Mutex<()>>,
    pub(crate) agent: ureq::Agent,
    http: ureq::Agent,
    mock: Option<Arc<Handler>>,
    clock: Option<i64>,
    until: Option<std::time::Instant>,
}
impl Context {
    pub fn budget(&self, seconds: u64) -> Self {
        let mut ctx = self.clone();
        let limit = std::time::Instant::now() + Duration::from_secs(seconds.min(3600));
        ctx.until = Some(self.until.map_or(limit, |end| end.min(limit)));
        ctx
    }
    pub fn realtime(mut self) -> Self {
        self.clock = None;
        self
    }
    pub fn mock(
        now: i64,
        handler: impl Fn(&str, &str) -> Result<Vec<u8>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            alive: None,
            active: None,
            owners: None,
            poster_scope: None,
            calendar_denials: std::sync::OnceLock::new(),
            inputs: None,
            #[cfg(test)]
            poster_ready: crate::config::ready,
            output: PathBuf::new(),
            appdata: None,
            decor: None,
            settings: None,
            fixture_books: None,
            #[cfg(test)]
            blocks: None,
            cache: Arc::default(),
            alert_display: Arc::default(),
            samples: Arc::default(),
            thermal: Arc::default(),
            agent: Self::builder().build(),
            http: Self::builder().max_idle_connections(0).build(),
            mock: Some(Arc::new(handler)),
            clock: Some(now),
            until: None,
        }
    }
    pub fn offline() -> Self {
        let mut ctx = Self::mock(0, |_, _| Err("unavailable"));
        ctx.clock = None;
        ctx
    }
    pub fn network() -> Self {
        let mut ctx = Self::offline();
        ctx.mock = None;
        ctx
    }
    pub(crate) fn monitoring(&self) -> bool {
        self.appdata.is_some() && !self.simulated()
    }
    pub fn simulated(&self) -> bool {
        self.mock.is_some()
    }
    /// Fixture synthétique sans accès réseau. En mode géré seul le YAML fait foi.
    pub fn with_books(mut self, books: crate::settings::BookOrbit) -> Self {
        if self.simulated() {
            self.fixture_books = Some(books)
        }
        self
    }
    pub(crate) fn books(&self) -> Option<&crate::settings::BookOrbit> {
        match self.settings.as_ref() {
            Some(document) => document.bookorbit.as_ref(),
            None if self.simulated() => self.fixture_books.as_ref(),
            None => None,
        }
    }
    pub fn env(&self, key: &str) -> Result<String> {
        if let Some(inputs) = &self.inputs {
            // Une tâche doit utiliser exactement les accès de sa génération.
            return inputs.get(key).cloned().unwrap_or(Err("unavailable"));
        }
        self.read_input(key).map(|v| v.0)
    }

    pub(crate) fn read_input(&self, key: &str) -> Result<Input> {
        if self.simulated() {
            return Ok(("test".into(), None));
        }
        if let Some(path) = std::env::var_os(format!("{key}_FILE"))
            && !path.is_empty()
        {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
            let path = std::path::Path::new(&path);
            if path.parent() != Some(std::path::Path::new("/run/secrets")) {
                return Err("invalid");
            }
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                .open(path)
                .map_err(|_| "invalid")?;
            let before = file.metadata().map_err(|_| "invalid")?;
            if !before.is_file() || before.len() > 65536 {
                return Err("invalid");
            }
            let mut data = Vec::new();
            (&file)
                .take(65537)
                .read_to_end(&mut data)
                .map_err(|_| "invalid")?;
            if data.len() as u64 != before.len()
                || !path.symlink_metadata().is_ok_and(|m| {
                    m.is_file()
                        && m.dev() == before.dev()
                        && crate::files::identity(&m) == crate::files::identity(&before)
                })
            {
                return Err("invalid");
            }
            let secret = std::str::from_utf8(&data)
                .map_err(|_| "invalid")?
                .trim_end_matches(['\r', '\n']);
            if secret.is_empty() {
                return Err("invalid");
            }
            let (ino, changed, nanos) = crate::files::identity(&before);
            return Ok((secret.into(), Some((before.dev(), ino, changed, nanos))));
        }
        std::env::var(key)
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| (v, None))
            .ok_or("unavailable")
    }
    pub fn enabled(&self, id: &str) -> bool {
        self.active.as_ref().is_none_or(|a| a.contains(id))
    }
    fn provider_configured(&self, id: &str) -> bool {
        #[cfg(not(test))]
        let ready = crate::config::ready;
        #[cfg(test)]
        let ready = self.poster_ready;
        let name = id.to_ascii_uppercase();
        ready(self, &format!("NEXT_{name}_URL")) && ready(self, &format!("{name}_API"))
    }

    pub(crate) fn capture_poster_scope(&mut self) {
        // Les lecteurs d'une génération partagent ce périmètre, sans mémoriser
        // de clé ni relire les fichiers de configuration à chaque affiche.
        let needed = self.enabled("releases") || self.enabled("seerr");
        let providers = ["radarr", "sonarr"]
            .into_iter()
            .filter(|id| needed && self.enabled(id) && self.provider_configured(id))
            .map(str::to_owned)
            .collect();
        self.poster_scope = Some(Arc::new(providers));
    }

    pub(crate) fn poster_available(&self, id: &str) -> bool {
        matches!(id, "radarr" | "sonarr")
            && self.enabled(id)
            && self.poster_scope.as_deref().map_or_else(
                || self.provider_configured(id),
                |providers| providers.contains(id),
            )
    }
    pub fn owns(&self, source: &'static str, id: &'static str) -> bool {
        self.owners
            .as_ref()
            .map_or_else(|| self.enabled(id), |pairs| pairs.contains(&(source, id)))
    }
    pub fn now(&self) -> i64 {
        self.clock
            .unwrap_or_else(|| jiff::Timestamp::now().as_second())
    }
    pub fn previous(&self, name: &str) -> Option<Value> {
        if self.output.as_os_str().is_empty() || name.contains('/') || !name.ends_with(".json") {
            return None;
        }
        let p = self.output.join(name);
        let meta = p.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
            return None;
        }
        serde_json::from_slice(&std::fs::read(p).ok()?).ok()
    }
    pub fn cache_get(&self, key: &str) -> Option<Value> {
        self.cache.get(key)
    }
    pub fn cache_put(&self, key: &str, value: Value, ttl_secs: u64) {
        self.cache.put(key, value, ttl_secs, self.alive.as_deref())
    }
    pub(crate) fn builder() -> ureq::AgentBuilder {
        ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(8))
            .user_agent("NextPortal/1.0")
    }
    pub(crate) fn request(
        &self,
        agent: &ureq::Agent,
        service: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<(&str, &str)>,
    ) -> Result<Vec<u8>> {
        // Valider avant toute conversion en nom de variable d’environnement.
        // Un alias de casse ne doit jamais pouvoir contourner la règle du relais.
        if service == "beszel" && !self.simulated() {
            return Err("invalid");
        }
        if !matches!(
            service,
            "airvpn"
                | "beszel"
                | "bookorbit"
                | "docker"
                | "dockhand"
                | "dsm"
                | "freebox"
                | "gluetun"
                | "myelectricaldata"
                | "plex"
                | "radarr"
                | "seedbox"
                | "seerr"
                | "sonarr"
                | "tautulli"
                | "weather"
        ) {
            return Err("invalid");
        }
        if self
            .alive
            .as_ref()
            .is_some_and(|v| !v.load(std::sync::atomic::Ordering::Acquire))
        {
            return Err("unavailable");
        }
        if !path.starts_with('/')
            || path.starts_with("//")
            || path.contains(['\\', '\n', '\r', '#'])
            || path.split('/').any(|p| p == "..")
            || (service == "docker"
                && (body.is_some() || !headers.is_empty() || path != "/containers/json?all=1"))
        {
            return Err("invalid");
        }
        let mut remaining = Duration::from_secs(8);
        if let Some(until) = self.until {
            remaining = remaining.min(until.saturating_duration_since(std::time::Instant::now()));
            if remaining.is_zero() {
                return Err("timeout");
            }
        }
        if let Some(handler) = &self.mock {
            return handler(service, path);
        }
        let addr = self.address(service, path)?;
        // Revalider la destination réellement utilisée, y compris si le fichier
        // de configuration de la source a changé depuis le dernier inventaire.
        if service == "docker"
            && !addr
                .strip_suffix(path)
                .is_some_and(crate::config::docker_relay)
        {
            return Err("invalid");
        }
        let url = url::Url::parse(&addr).map_err(|_| "invalid")?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err("invalid");
        }
        // En HTTP interne, éviter l’attente entre en-têtes et petit corps
        // (Nagle et ACK différé). Conserver les connexions TLS réutilisables.
        let short = url.scheme() == "http";
        let agent = if short { &self.http } else { agent };
        let mut req = agent
            .request(if body.is_some() { "POST" } else { "GET" }, url.as_str())
            .timeout(remaining);
        for (k, v) in headers {
            req = req.set(k, v)
        }
        if short {
            req = req.set("Connection", "close");
        }
        let response = match body {
            Some((kind, data)) => req.set("Content-Type", kind).send_string(data),
            None => req.call(),
        }
        .map_err(|e| match e {
            ureq::Error::Status(401 | 403, _) => "auth",
            ureq::Error::Status(_, _) => "http",
            _ if self
                .until
                .is_some_and(|end| std::time::Instant::now() >= end) =>
            {
                "timeout"
            }
            _ => "connection",
        })?;
        if !matches!(response.status(), 200 | 201) {
            return Err("http");
        }
        let mut bytes = Vec::new();
        const LIMIT: u64 = 32 * 1024 * 1024;
        response
            .into_reader()
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "connection")?;
        if bytes.len() as u64 > LIMIT {
            return Err("invalid");
        }
        Ok(bytes)
    }
}
