//! Adaptation en mémoire, sans écoute réseau. Le propriétaire du moteur tient
//! la même génération de catalogue du début de la requête à la publication.
use super::{Catalog, View};
use crate::appdata::session::{Credentials, SessionStore};
use serde_json::Value;
use std::path::Path;
const API: &str = "/api/reglages";
const LOGIN: &str = "/api/reglages/login";
const LOGOUT: &str = "/api/reglages/logout";

pub(in crate::appdata) struct Endpoint<'a> {
    pub root: &'a Path,
    pub catalog: &'a Catalog,
    pub store: &'a mut SessionStore,
    pub key: &'a [u8; 32],
}

pub(in crate::appdata) struct Reply {
    pub status: u16,
    pub cookie: Option<String>,
    pub retry: Option<u64>,
    pub confirmed: Option<Box<View>>,
    pub body: Value,
}
impl Reply {
    pub(in crate::appdata) fn empty(status: u16) -> Self {
        Self {
            status,
            cookie: None,
            retry: None,
            confirmed: None,
            body: Value::Null,
        }
    }
}

use super::{Refusal, storage};
use crate::appdata::{
    read_once,
    session::{self, COOKIE_NAME, Request, SessionInfo},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    utilisateur: String,
    mot_de_passe: String,
    #[serde(default)]
    appareil_prive: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

impl From<session::Error> for Reply {
    fn from(error: session::Error) -> Self {
        match error {
            session::Error::Disabled => Self::empty(404),
            session::Error::Unauthorized => Self::empty(401),
            session::Error::Forbidden => Self::empty(403),
            session::Error::Limited { retry_after } => Self {
                retry: Some(retry_after),
                ..Self::empty(429)
            },
            session::Error::Unavailable => Self::empty(503),
        }
    }
}
impl From<Refusal> for Reply {
    fn from(error: Refusal) -> Self {
        match error {
            Refusal::Invalid => Self::empty(400),
            Refusal::Conflict => Self::empty(409),
            Refusal::Uncertain | Refusal::Unavailable => Self::empty(503),
        }
    }
}

fn cookie(token: &str, age: u64) -> String {
    format!("{COOKIE_NAME}={token}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={age}")
}
fn response(view: &View, session: SessionInfo<'_>) -> Reply {
    let mut body = view.private();
    body["csrf"] = Value::from(session.csrf);
    body["reste_ms"] = Value::from(session.reste_ms);
    Reply {
        body,
        ..Reply::empty(200)
    }
}
pub(in crate::appdata) fn check_json(headers: &[(&str, &str)], body: &[u8]) -> Result<(), Reply> {
    if body.len() > 2048 {
        return Err(Reply::empty(413));
    }
    let mut types = headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("content-type"));
    let Some((_, mime)) = types.next() else {
        return Err(Reply::empty(415));
    };
    let mut parts = mime.split(';').map(str::trim);
    if types.next().is_some()
        || headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
        || !parts
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("application/json"))
        || parts
            .next()
            .is_some_and(|s| !s.eq_ignore_ascii_case("charset=utf-8"))
        || parts.next().is_some()
    {
        return Err(Reply::empty(415));
    }
    if body.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Reply::empty(400));
    }
    Ok(())
}

impl Endpoint<'_> {
    pub fn handle<'s>(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        mut credentials: impl FnMut() -> Option<Credentials<'s>>,
    ) -> Reply {
        let run = || -> Result<Reply, Reply> {
            if !matches!(path, API | LOGIN | LOGOUT) {
                return Err(Reply::empty(404));
            }
            self.store.sync(credentials())?;
            let req = Request::from_headers(headers.iter().copied())?;
            let (root, catalog, key) = (self.root, self.catalog, self.key);
            let current = || -> Result<View, Reply> {
                let bytes = read_once(&root.join("config.yaml")).map_err(|_| Reply::empty(503))?;
                View::current(&bytes, catalog, key).map_err(Reply::from)
            };
            match (path, method) {
                (LOGIN, "POST") => {
                    check_json(headers, body)?;
                    let login: Login =
                        serde_json::from_slice(body).map_err(|_| Reply::empty(400))?;
                    let token = self.store.login(
                        req,
                        Credentials {
                            user: &login.utilisateur,
                            password: &login.mot_de_passe,
                        },
                        login.appareil_prive,
                    )?;
                    let saved = current()?;
                    self.store.sync(credentials())?;
                    let mut reply = response(&saved, self.store.confirm_login(req, &token)?);
                    reply.cookie = Some(cookie(&token, session::cookie_age(login.appareil_prive)));
                    Ok(reply)
                }
                (API, "GET") => {
                    if !body.is_empty() {
                        return Err(Reply::empty(400));
                    }
                    self.store.check_read(req)?;
                    let saved = current()?;
                    self.store.sync(credentials())?;
                    Ok(response(&saved, self.store.read(req)?))
                }
                (LOGOUT, "POST") => {
                    check_json(headers, body)?;
                    serde_json::from_slice::<Empty>(body).map_err(|_| Reply::empty(400))?;
                    self.store.logout(req)?;
                    Ok(Reply {
                        cookie: Some(cookie("", 0)),
                        ..Reply::empty(204)
                    })
                }
                (API, "PATCH") => {
                    self.store.check_patch(req)?;
                    check_json(headers, body)?;
                    let store = &mut *self.store;
                    let failure = std::cell::Cell::new(None);
                    let issue = &failure;
                    let (grant, saved) = storage::save(root, catalog, key, body, move || {
                        store
                            .sync(credentials())
                            .and_then(|_| store.check_patch(req))
                            .map_err(|e| {
                                issue.set(Some(e));
                                Refusal::Unavailable
                            })
                    })
                    .map_err(|e| failure.take().map(Reply::from).unwrap_or_else(|| e.into()))?;
                    // L'échange est acquis. Une panne ou une expiration à cette
                    // étape ferme la vue et impose une relecture sans second PATCH.
                    let mut reply = response(&saved, grant.finish()?);
                    reply.confirmed = Some(Box::new(saved));
                    Ok(reply)
                }
                _ => Err(Reply::empty(405)),
            }
        };
        run().unwrap_or_else(|denied| denied)
    }
}
#[cfg(test)]
mod tests;
