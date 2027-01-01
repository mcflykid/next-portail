//! Le collecteur fournit la dernière génération publiée. Aucun chemin demandé
//! par le visiteur ne sert à ouvrir un fichier. Une seule session par instance.
use super::{
    reglages::{Catalog, View, api::Endpoint},
    session::{Credentials, SessionStore},
    transport::{self, Answer, Message},
};
use crate::{Context, Result, personal_art::collections::Collections};
use std::{
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

mod monitoring;

struct Access {
    store: SessionStore,
    alerts: super::alertes::Shared,
    user: String,
    password: String,
}
impl Access {
    fn from_env(ctx: &Context) -> Option<Self> {
        let origin = std::env::var("PORTAL_SETTINGS_ORIGIN").ok()?;
        let store = SessionStore::new(&origin).ok()?;
        let user = std::env::var("PORTAL_SETTINGS_USER").ok()?;
        let password = std::env::var("PORTAL_SETTINGS_PASSWORD").ok()?;
        let alerts = ctx.alert_display.clone();
        *alerts.lock().ok()? = super::alertes::Display::open(ctx.appdata.as_deref()?);
        Some(Self {
            alerts,
            store,
            user,
            password,
        })
    }

    fn alerts_request(
        &mut self,
        root: &Path,
        catalog: &Catalog,
        message: &Message,
        headers: &[(&str, &str)],
    ) -> Answer {
        use super::{
            alertes::Change,
            reglages::api::{Reply, check_json},
            session::Request,
        };
        let mut run = || -> std::result::Result<Answer, Reply> {
            self.store.sync(Some(Credentials {
                user: &self.user,
                password: &self.password,
            }))?;
            let req = Request::from_headers(headers.iter().copied())?;
            let change: Option<Change> = match message.method.as_str() {
                "GET" if message.body.is_empty() => {
                    self.store.check_read(req)?;
                    None
                }
                "PATCH" => {
                    self.store.check_patch(req)?;
                    check_json(headers, &message.body)?;
                    Some(serde_json::from_slice(&message.body).map_err(|_| Reply::empty(400))?)
                }
                "GET" => return Err(Reply::empty(400)),
                _ => return Err(Reply::empty(405)),
            };
            if !catalog.active.contains("alerts") {
                return Err(Reply::empty(404));
            }
            // Le YAML peut avoir changé depuis le dernier scan du moteur.
            let bytes =
                super::read_once(&root.join("config.yaml")).map_err(|_| Reply::empty(503))?;
            let fingerprint: [u8; 32] = <sha2::Sha256 as sha2::Digest>::digest(&bytes).into();
            if catalog.source != Some(fingerprint) {
                return Err(Reply::empty(409));
            }
            let mut display = self.alerts.lock().map_err(|_| Reply::empty(503))?;
            let display = display.as_mut().ok_or_else(|| Reply::empty(503))?;
            let now = jiff::Timestamp::now().as_second();
            display.current(catalog.source, now)?;
            let session = if let Some(change) = change {
                let permit = self.store.check_patch(req)?;
                display.apply(root, change)?;
                permit.finish()?
            } else {
                self.store.read(req)?
            };
            let mut view = display.view();
            view["csrf"] = session.csrf.into();
            view["reste_ms"] = session.reste_ms.into();
            view["maintenant"] = now.into();
            Ok(Answer {
                body: view.to_string().into_bytes(),
                ..Answer::empty(200)
            })
        };
        run().unwrap_or_else(|reply| Answer::empty(reply.status))
    }
}
struct Published {
    catalog: Catalog,
    view: View,
    packs: Collections,
    positions: Vec<u8>,
    grid: String,
}
impl Published {
    fn new(catalog: Catalog, view: View, packs: Collections) -> Self {
        let (positions, grid) = view.public_grid(&packs);
        Self {
            catalog,
            view,
            packs,
            positions,
            grid,
        }
    }
}
struct Handler {
    root: PathBuf,
    key: [u8; 32],
    published: Option<Published>,
    access: Option<Access>,
    edits: u64,
}
impl Handler {
    fn route(&mut self, message: &Message) -> Answer {
        let Some(Published {
            catalog,
            view,
            packs,
            positions,
            grid,
        }) = &mut self.published
        else {
            return Answer::empty(503);
        };
        let read = matches!(message.method.as_str(), "GET" | "HEAD");
        if read && message.body.is_empty() {
            if message.path == "/api/positions" {
                return Answer {
                    body: positions.clone(),
                    grid: Some(grid.clone()),
                    decor: Some(view.public_decor(packs).unwrap_or("-").to_owned()),
                    ..Answer::empty(200)
                };
            }
            if let Some(image) = view.decor(packs, &message.path) {
                return Answer {
                    body: image.to_vec(),
                    mime: "image/webp",
                    ..Answer::empty(200)
                };
            }
        }
        let Some(access) = &mut self.access else {
            return Answer::empty(404);
        };
        // La déconnexion ne lit pas le document et reste soumise à l'origine,
        // au jeton de session et au contrôle CSRF effectué par Endpoint.
        if catalog.source.is_none()
            && !(message.method == "POST" && message.path == "/api/reglages/logout")
        {
            return Answer::empty(503);
        }
        let headers: Vec<_> = message
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        if message.path == "/api/alertes" {
            return access.alerts_request(&self.root, catalog, message, &headers);
        }
        let mut endpoint = Endpoint {
            root: &self.root,
            catalog,
            store: &mut access.store,
            key: &self.key,
        };
        let reply = endpoint.handle(
            &message.method,
            &message.path,
            &headers,
            &message.body,
            || {
                Some(Credentials {
                    user: &access.user,
                    password: &access.password,
                })
            },
        );
        let confirmed = reply.confirmed.map(|saved| {
            catalog.source = Some(saved.source);
            *view = *saved;
            (*positions, *grid) = view.public_grid(packs);
            self.edits = self.edits.wrapping_add(1);
            grid.clone()
        });
        Answer {
            body: if reply.body.is_null() {
                Vec::new()
            } else {
                reply.body.to_string().into_bytes()
            },
            cookie: reply.cookie,
            retry: reply.retry,
            grid: confirmed,
            ..Answer::empty(reply.status)
        }
    }
}

fn exchange(
    stream: UnixStream,
    state: &Mutex<Handler>,
    reads: &monitoring::Queue,
) -> std::io::Result<()> {
    let timeout = Some(Duration::from_secs(2));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let (answer, head) = match transport::receive(&stream) {
        Ok(request) if monitoring::matches(&request.path) => {
            if let Err(e) = reads.try_send((stream, request)) {
                let (stream, _) = match e {
                    std::sync::mpsc::TrySendError::Full(item)
                    | std::sync::mpsc::TrySendError::Disconnected(item) => item,
                };
                return transport::send(stream, &Answer::empty(503), false);
            }
            return Ok(());
        }
        Ok(request) => {
            let reply = state
                .lock()
                .map_err(|_| std::io::ErrorKind::Other)?
                .route(&request);
            (reply, request.method == "HEAD")
        }
        Err(code) => (Answer::empty(code), false),
    };
    transport::send(stream, &answer, head)
}

pub(crate) struct Service {
    state: Arc<Mutex<Handler>>,
    packs: Collections,
    refresh: Instant,
    epoch: u64,
    generation: u64,
    changed: bool,
    worker: thread::JoinHandle<()>,
}
impl Service {
    pub(crate) fn start(ctx: &Context) -> Result<Option<Self>> {
        let Some(root) = ctx.appdata.as_ref() else {
            return Ok(None);
        };
        if std::env::var_os("PORTAL_RUN").is_none() {
            return Ok(None);
        }
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|_| "settings")?;
        let state = Arc::new(Mutex::new(Handler {
            root: root.clone(),
            key,
            published: None,
            access: if ctx.simulated() {
                None
            } else {
                Access::from_env(ctx)
            },
            edits: 0,
        }));
        // Le superviseur lance exactement un processus sur un tmpfs privé
        // vierge avec umask 077. Ne pas suivre ni remplacer un nom préexistant.
        let listener = UnixListener::bind("/tmp/next-portail.sock").map_err(|_| "settings")?;
        let locked = state.clone();
        let reads = monitoring::queue(state.clone(), ctx.cache.clone()).map_err(|_| "settings")?;
        let worker = thread::Builder::new()
            .name("portal-http".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    match incoming {
                        Ok(stream) => {
                            let _ = exchange(stream, &locked, &reads);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(|_| "settings")?;
        Ok(Some(Self {
            state,
            packs: Collections::default(),
            refresh: Instant::now(),
            epoch: 0,
            generation: 0,
            changed: true,
            worker,
        }))
    }

    /// Relire les collections hors du verrou de service. L'identifiant effectif
    /// de l'horloge ne contient ni chemin privé ni préférence indisponible.
    pub(crate) fn scan(&mut self, ctx: &mut Context, site: &Path) -> Result<bool> {
        if self.worker.is_finished() {
            return Err("settings");
        }
        let root = ctx.appdata.as_ref().ok_or("appdata")?;
        let requested = &ctx
            .settings
            .as_ref()
            .ok_or("configuration")?
            .apparence
            .theme_decor;
        if Instant::now() >= self.refresh {
            let previous = self.packs.revision();
            self.packs.refresh_with_defaults(root, site);
            self.changed |= self.packs.revision() != previous;
            self.refresh = Instant::now() + Duration::from_secs(5);
        }
        let selected = self.packs.selected(requested).map(str::to_owned);
        let change = ctx.decor != selected;
        ctx.decor = selected;
        Ok(change || self.changed)
    }
    pub(crate) fn begin(&mut self) -> Result<bool> {
        let state = self.state.lock().map_err(|_| "settings")?;
        self.epoch = state.edits;
        // Rééditer le seul index au prochain passage. Aucun scan de module supplémentaire.
        Ok(state.access.as_ref().is_some_and(|access| {
            access
                .alerts
                .lock()
                .is_ok_and(|v| v.as_ref().is_some_and(|d| d.changed))
        }))
    }
    pub(crate) fn publish(
        &mut self,
        ctx: &Context,
        document: &[u8],
        source: Option<[u8; 32]>,
    ) -> Result<()> {
        let active = ctx.active.as_deref().ok_or("settings")?;
        let mut state = self.state.lock().map_err(|_| "settings")?;
        // Un PATCH terminé après le début du cycle conserve sa projection
        // jusqu'au prochain scan, même si ce cycle publie une vue plus ancienne.
        if self.epoch != state.edits {
            self.changed = true;
            return Ok(());
        }
        if state
            .published
            .as_ref()
            .is_none_or(|prior| prior.catalog.active != *active)
        {
            self.generation = self.generation.wrapping_add(1);
        }
        let mut catalog = Catalog::capture(active.clone(), self.generation, &self.packs);
        catalog.monitoring = ctx.monitoring();
        catalog.source = source;
        let view = View::read(document, &catalog, &state.key).map_err(|_| "configuration")?;
        // Un nouveau relevé ne change généralement ni la grille ni ses images.
        if state
            .published
            .as_ref()
            .is_none_or(|prior| prior.catalog != catalog || prior.view.source != view.source)
        {
            state.published = Some(Published::new(catalog, view, self.packs.clone()));
        }
        self.changed = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::EXAMPLE;
    use sha2::Digest;
    use std::{collections::BTreeSet, fs};
    const JSON: &str = "application/json";
    fn request(method: &str, path: &str) -> Message {
        Message {
            method: method.into(),
            path: path.into(),
            headers: vec![("Host".into(), "portail.invalid".into())],
            body: Vec::new(),
        }
    }

    fn grid_header(answer: &Answer, head: bool) -> Option<String> {
        let mut bytes = Vec::new();
        transport::send(&mut bytes, answer, head).unwrap();
        let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        if head {
            assert_eq!(end, bytes.len());
        }
        let fields = std::str::from_utf8(&bytes[..end]).unwrap();
        let mut values = fields
            .lines()
            .filter_map(|line| line.strip_prefix("X-Portal-Grid: "));
        let tag = values.next()?;
        assert!(values.next().is_none());
        assert!(
            tag.len() == 64
                && tag
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        );
        Some(tag.to_owned())
    }

    #[test]
    fn public_decor_follows_the_authorized_collection_and_never_the_private_choice() {
        let root = tempfile::tempdir().unwrap();
        let site = std::path::Path::new("site").canonicalize().unwrap();
        let mut packs = Collections::default();
        packs.refresh_with_defaults(&root.path().canonicalize().unwrap(), &site);
        let mut handler = Handler {
            root: root.path().to_owned(),
            key: [1; 32],
            access: None,
            edits: 0,
            published: None,
        };
        for (requested, expected) in [("nature", "nature"), ("absent-local", "espace"), ("-", "-")]
        {
            if requested == "-" {
                packs = Collections::default();
            }
            let mut cfg = crate::appdata::validate(EXAMPLE.as_bytes()).unwrap();
            if requested != "-" {
                cfg.apparence.theme_decor = requested.to_owned().try_into().unwrap();
            }
            let catalog = Catalog::capture(BTreeSet::new(), 1, &packs);
            let bytes = crate::appdata::normalized(&cfg).unwrap();
            let view = View::read(&bytes, &catalog, &[1; 32]).unwrap();
            handler.published = Some(Published::new(catalog, view, packs.clone()));
            for method in ["GET", "HEAD"] {
                let answer = handler.route(&request(method, "/api/positions"));
                let mut wire = Vec::new();
                transport::send(&mut wire, &answer, method == "HEAD").unwrap();
                let text = std::str::from_utf8(&wire).unwrap();
                assert!(!text.contains("absent-local"));
                assert_eq!(text.matches("X-Portal-Decor: ").count(), 1);
                assert!(text.contains(&format!("X-Portal-Decor: {expected}\r\n")));
            }
            for slug in ["nature", "espace", "absent-local"] {
                let path = format!("/decors/{slug}/01.webp");
                let answer = handler.route(&request("GET", &path));
                assert_eq!(answer.status, if slug == expected { 200 } else { 404 });
                let mut wire = Vec::new();
                transport::send(&mut wire, &answer, true).unwrap();
                assert!(!String::from_utf8(wire).unwrap().contains("X-Portal-Decor"));
            }
        }
    }

    #[test]
    fn only_published_positions_are_public_and_missing_access_stays_closed() {
        let folder = tempfile::tempdir().unwrap();
        let packs = Collections::default();
        let mut catalog = Catalog::capture(BTreeSet::from(["ram".to_owned()]), 1, &packs);
        catalog.source = Some(super::super::Sha256::digest(EXAMPLE.as_bytes()).into());
        let view = View::read(EXAMPLE.as_bytes(), &catalog, &[1; 32]).unwrap();
        let mut handler = Handler {
            root: folder.path().to_owned(),
            key: [1; 32],
            access: None,
            edits: 0,
            published: None,
        };
        let positions = request("GET", "/api/positions");
        assert_eq!(handler.route(&positions).status, 503);
        assert!(grid_header(&handler.route(&positions), false).is_none());
        handler.published = Some(Published::new(catalog, view, packs));
        let answer = handler.route(&positions);
        assert_eq!(answer.status, 200);
        let tag = grid_header(&answer, false).expect("repère même sans thème");
        let head = handler.route(&request("HEAD", "/api/positions"));
        assert_eq!(grid_header(&head, true), Some(tag));
        let data: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(data.as_object().unwrap().len(), 1);
        assert_eq!(data["positions"].as_array().unwrap().len(), 37);
        assert!(data["positions"][0].is_null());
        for (i, id) in [
            (1, "ram"),
            (18, "clock"),
            (14, "date"),
            (3, "settings"),
            (36, "alerts"),
            (12, "weather"),
        ] {
            assert_eq!(data["positions"][i], id);
        }
        for (method, path) in [
            ("GET", "/api/reglages"),
            ("POST", "/api/reglages/login"),
            ("PATCH", "/api/reglages"),
            ("GET", "/api/positions?test"),
            ("GET", "/decors/espace/01.webp"),
            ("GET", "/themes/espace/01.webp"),
            ("GET", "/appdata/config.yaml"),
            ("POST", "/api/positions"),
        ] {
            let reply = handler.route(&request(method, path));
            assert_eq!(reply.status, 404);
            assert!(reply.body.is_empty());
            assert!(grid_header(&reply, false).is_none());
        }
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn authentication_and_a_single_move_update_only_the_confirmed_public_positions() {
        use serde_json::{Value, json};
        use std::os::unix::fs::PermissionsExt;
        const SITE: &str = "https://portail.invalid";
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let document = root.join("config.yaml");
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&document, EXAMPLE).unwrap();
        fs::set_permissions(&document, fs::Permissions::from_mode(0o600)).unwrap();
        let packs = Collections::default();
        let mut catalog = Catalog::capture(BTreeSet::from(["ram".to_owned()]), 1, &packs);
        catalog.source = Some(super::super::Sha256::digest(EXAMPLE.as_bytes()).into());
        let view = View::read(EXAMPLE.as_bytes(), &catalog, &[1; 32]).unwrap();
        let (user, password) = crate::appdata::session::tests::generate();
        let mut login = request("POST", "/api/reglages/login");
        login.headers.extend([
            ("Origin".to_owned(), SITE.to_owned()),
            ("Content-Type".to_owned(), JSON.to_owned()),
        ]);
        login.body = json!({"utilisateur":user,"mot_de_passe":password})
            .to_string()
            .into_bytes();
        let access = Access {
            user,
            password,
            alerts: Arc::default(),
            store: SessionStore::new(SITE).unwrap(),
        };
        let mut handler = Handler {
            root: root.to_path_buf(),
            key: [1; 32],
            published: Some(Published::new(catalog, view, packs)),
            access: Some(access),
            edits: 0,
        };
        let response = handler.route(&login);
        assert_eq!(response.status, 200);
        assert!(grid_header(&response, false).is_none());
        assert_eq!(handler.route(&request("GET", "/api/alertes")).status, 401);
        let mut forbidden = request("PATCH", "/api/alertes");
        forbidden.headers = login.headers.clone();
        forbidden.headers.push((
            "Cookie".into(),
            response
                .cookie
                .as_ref()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .into(),
        ));
        forbidden.body = b"{}".to_vec();
        assert_eq!(handler.route(&forbidden).status, 403);
        let positions_get = request("GET", "/api/positions");
        let initial = grid_header(&handler.route(&positions_get), false).unwrap();
        let mut session: Value = serde_json::from_slice(&response.body).unwrap();
        let mut patch = request("PATCH", "/api/reglages");
        patch.headers = login.headers.clone();
        patch.headers.push((
            "Cookie".into(),
            response.cookie.unwrap().split(';').next().unwrap().into(),
        ));
        let mut positions = session["positions"].take();
        positions.as_array_mut().unwrap().swap(1, 6);
        patch.body =
            json!({"revision":session["revision"],"positions":positions,"libres":[1,9,14,28,32]})
                .to_string()
                .into_bytes();
        let refused = handler.route(&patch);
        assert_eq!(refused.status, 403);
        assert!(grid_header(&refused, false).is_none());
        assert_eq!(handler.edits, 0);
        patch.headers.push((
            "X-CSRF-Token".into(),
            session["csrf"].as_str().unwrap().into(),
        ));
        // Le fichier change avant le prochain scan. Le catalogue encore
        // publié considère RAM active. Il ne doit fournir aucune révision
        // permettant de déplacer la réservation désormais masquée.
        let hidden = EXAMPLE.replace(
            "raccourcis: []",
            "  - {id: ram, categorie: accueil, afficher: false}\nraccourcis: []",
        );
        assert!(super::super::validate(hidden.as_bytes()).is_ok());
        fs::write(&document, &hidden).unwrap();
        let mut get = request("GET", "/api/reglages");
        get.headers = patch.headers.clone();
        let conflict = handler.route(&get);
        assert_eq!(conflict.status, 409);
        assert!(conflict.body.is_empty());
        assert_eq!(handler.route(&patch).status, 409);
        assert_eq!(fs::read(&document).unwrap(), hidden.as_bytes());
        fs::write(&document, EXAMPLE).unwrap();
        let confirmed = handler.route(&patch);
        assert_eq!(confirmed.status, 200);
        let saved = grid_header(&confirmed, false).expect("repère après confirmation");
        assert_ne!(saved, initial);
        let stale = handler.route(&patch);
        assert_eq!(stale.status, 409);
        assert!(grid_header(&stale, false).is_none());
        let private = handler.route(&get);
        assert_eq!(private.status, 200);
        assert!(grid_header(&private, false).is_none());
        assert_eq!(handler.edits, 1);
        let public = handler.route(&request("GET", "/api/positions"));
        assert_eq!(public.status, 200);
        assert_eq!(grid_header(&public, false), Some(saved));
        assert!(public.cookie.is_none());
        let published: Value = serde_json::from_slice(&public.body).unwrap();
        assert_eq!(published.as_object().unwrap().len(), 1);
        assert!(published["positions"][0].is_null() && published["positions"][1].is_null());
        assert_eq!(published["positions"][6], "ram");
        assert_eq!(
            fs::read(root.join(".reglages-original.yaml")).unwrap(),
            EXAMPLE.as_bytes()
        );
        let data = fs::read(&document).unwrap();
        let catalog = &handler.published.as_ref().unwrap().catalog;
        let reopened = View::read(&data, catalog, &[2; 32]).unwrap();
        assert_eq!(reopened.public_positions(), published);
        assert_eq!(reopened.private()["positions"], positions);
        // Une relecture impossible interdit les réglages, mais une session
        // valide doit toujours pouvoir être révoquée pendant le repli SQLite.
        let prior = handler.published.as_mut().unwrap().catalog.source.take();
        assert_eq!(handler.route(&get).status, 503);
        let mut logout = request("POST", "/api/reglages/logout");
        logout.headers = patch.headers.clone();
        logout.body = b"{}".to_vec();
        logout
            .headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case("x-csrf-token"));
        assert_eq!(handler.route(&logout).status, 403);
        logout.headers = patch.headers.clone();
        let response = handler.route(&logout);
        assert_eq!(response.status, 204);
        assert!(grid_header(&response, false).is_none());
        assert!(response.cookie.unwrap().contains("Max-Age=0"));
        handler.published.as_mut().unwrap().catalog.source = prior;
        assert_eq!(handler.route(&get).status, 401);
    }

    #[test]
    fn edit_after_scan_requires_another_publication_even_if_a_patch_was_identical() {
        let folder = tempfile::tempdir().unwrap();
        let state = Arc::new(Mutex::new(Handler {
            root: folder.path().to_owned(),
            key: [1; 32],
            published: None,
            access: None,
            edits: 1,
        }));
        let mut service = Service {
            state,
            packs: Collections::default(),
            refresh: Instant::now(),
            epoch: 0,
            generation: 0,
            changed: false,
            worker: thread::spawn(|| {}),
        };
        let mut ctx = Context::offline();
        ctx.active = Some(Arc::new(BTreeSet::new()));
        service.publish(&ctx, EXAMPLE.as_bytes(), None).unwrap();
        assert!(service.changed);
        assert!(service.state.lock().unwrap().published.is_none());
        service.begin().unwrap();
        service.publish(&ctx, EXAMPLE.as_bytes(), None).unwrap();
        assert!(!service.changed);
        assert!(service.state.lock().unwrap().published.is_some());
    }
}
