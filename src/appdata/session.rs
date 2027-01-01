//! Une instance par portail, partagée sous verrou. L'adaptateur valide
//! la route et le corps, puis appelle sync à chaque requête privée.
//! L'origine HTTPS approuvée provient de la configuration.
//! Le cookie __Host- doit rester Secure, HttpOnly, SameSite=Strict, Path=/.

use std::{
    collections::{HashSet, VecDeque},
    time::{Duration, Instant, SystemTime},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use icu_properties::{CodePointMapData, props::GeneralCategory};
use sha2::Sha256;
use url::Url;

pub(super) const COOKIE_NAME: &str = "__Host-reglages";
const SHORT: Duration = Duration::from_secs(600);
const PRIVATE_DEVICE: Duration = Duration::from_secs(7 * 24 * 3600);

pub(super) fn cookie_age(private_device: bool) -> u64 {
    if private_device {
        PRIVATE_DEVICE
    } else {
        SHORT
    }
    .as_secs()
}
const IDLE: Duration = Duration::from_secs(300);
const WINDOW: Duration = Duration::from_secs(60);
const MAX_FAILURES: usize = 5;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Disabled,
    Unauthorized,
    Forbidden,
    Limited { retry_after: u64 },
    Unavailable,
}

#[derive(Clone, Copy)]
pub(super) struct Credentials<'a> {
    pub(super) user: &'a str,
    pub(super) password: &'a str,
}

impl Credentials<'_> {
    fn valid(self) -> bool {
        use GeneralCategory::*;
        let categories = CodePointMapData::<GeneralCategory>::new();
        let name_char = |c: char| {
            c.is_ascii_digit()
                || matches!(
                    categories.get(c),
                    UppercaseLetter
                        | LowercaseLetter
                        | TitlecaseLetter
                        | ModifierLetter
                        | OtherLetter
                )
        };
        let mut user = self.user.chars();
        let password = self.password;
        (3..=64).contains(&self.user.chars().count())
            && user.next().is_some_and(name_char)
            && user.all(|c| {
                name_char(c)
                    || "._@-".contains(c)
                    || matches!(
                        categories.get(c),
                        NonspacingMark | EnclosingMark | SpacingMark
                    )
            })
            && (8..=128).contains(&password.chars().count())
            && password.trim() == password
            && !password.chars().any(|c| {
                matches!(
                    categories.get(c),
                    Control | Format | PrivateUse | Unassigned | LineSeparator | ParagraphSeparator
                )
            })
            && password.chars().collect::<HashSet<_>>().len() >= 6
            && !weak(&password.to_lowercase(), &self.user.to_lowercase())
    }
}

fn weak(password: &str, user: &str) -> bool {
    // Comme dans le prototype, chaque espace de « mot de passe » peut être
    // absent ou remplacé par un seul caractère Unicode.
    fn optional_separator(s: &str) -> [&str; 2] {
        let mut chars = s.chars();
        chars.next();
        [s, chars.as_str()]
    }
    [
        user, "password", "qwerty", "azerty", "123456", "abcdef", "changeme",
    ]
    .iter()
    .any(|&word| password.contains(word))
        || password.match_indices("mot").any(|(i, _)| {
            optional_separator(&password[i + 3..])
                .into_iter()
                .filter_map(|s| s.strip_prefix("de"))
                .any(|s| optional_separator(s).iter().any(|p| p.starts_with("passe")))
        })
}

#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    host: &'a str,
    origin: Option<&'a str>,
    site: Option<&'a str>,
    cookie: Option<&'a str>,
    csrf: Option<&'a str>,
}

impl<'a> Request<'a> {
    /// Fournir les champs d'origine, avant toute fusion ou conversion en dictionnaire.
    pub(super) fn from_headers(
        headers: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, Error> {
        let (mut host, mut origin, mut site, mut cookie, mut csrf) = (None, None, None, None, None);
        for (name, value) in headers {
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(Error::Forbidden);
            }
            let field = match name.to_ascii_lowercase().as_str() {
                "host" => &mut host,
                "origin" => &mut origin,
                "sec-fetch-site" => &mut site,
                "cookie" => &mut cookie,
                "x-csrf-token" => &mut csrf,
                _ => continue,
            };
            if value.is_empty()
                || value.contains(',')
                || !value.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                || field.replace(value).is_some()
            {
                return Err(Error::Forbidden);
            }
        }
        Ok(Self {
            host: host.ok_or(Error::Forbidden)?,
            origin,
            site,
            cookie,
            csrf,
        })
    }

    fn token(self) -> Result<&'a str, Error> {
        let mut token = None;
        for pair in self.cookie.ok_or(Error::Unauthorized)?.split(';') {
            let (name, value) = pair
                .trim_ascii()
                .split_once('=')
                .ok_or(Error::Unauthorized)?;
            if name.is_empty()
                || name.contains(' ')
                || (name == COOKIE_NAME && token.replace(value).is_some())
            {
                return Err(Error::Unauthorized);
            }
        }
        token.ok_or(Error::Unauthorized)
    }
}

pub(super) struct SessionInfo<'a> {
    pub(super) csrf: &'a str,
    pub(super) reste_ms: u32,
}

fn random_bytes() -> Result<[u8; 32], Error> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Unavailable)?;
    Ok(bytes)
}

fn random_token() -> Result<String, Error> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes()?))
}

type Tag = [u8; 32];
struct Verifier(Hmac<Sha256>);

impl Verifier {
    fn mac(&self, domain: &[u8], value: &str) -> Hmac<Sha256> {
        let mut mac = self.0.clone();
        mac.update(domain);
        mac.update(value.as_bytes());
        mac
    }

    fn tag(&self, domain: &[u8], value: &str) -> Tag {
        self.mac(domain, value).finalize().into_bytes().into()
    }

    fn matches(&self, pair: Credentials<'_>, expected: &(Tag, Tag)) -> bool {
        let user = self.mac(b"user\0", pair.user).verify_slice(&expected.0);
        let password = self
            .mac(b"password\0", pair.password)
            .verify_slice(&expected.1);
        user.is_ok() & password.is_ok()
    }
}

struct Active {
    id: Tag,
    csrf: String,
    started: Instant,
    touched: Instant,
    private_until: Option<SystemTime>,
}

impl Active {
    fn remaining_ms(&self, now: Instant) -> Result<u32, Error> {
        let left = |start, duration: Duration| {
            now.checked_duration_since(start)
                .and_then(|age| duration.checked_sub(age))
                .ok_or(Error::Unauthorized)
        };
        let remaining = match self.private_until {
            // Le délai de présentation privée reste court. Même sur un appareil
            // mémorisé, la veille de la machine ne décale pas la date de fin.
            Some(until) => left(self.started, PRIVATE_DEVICE)?
                .min(
                    until
                        .duration_since(SystemTime::now())
                        .map_err(|_| Error::Unauthorized)?,
                )
                .min(IDLE),
            None => left(self.touched, IDLE)?.min(left(self.started, SHORT)?),
        };
        let ms = remaining.as_millis() as u32;
        (ms > 0).then_some(ms).ok_or(Error::Unauthorized)
    }

    fn refresh(&mut self, now: Instant) -> Result<SessionInfo<'_>, Error> {
        self.remaining_ms(now)?;
        self.touched = now;
        Ok(SessionInfo {
            csrf: &self.csrf,
            reste_ms: self.remaining_ms(now)?,
        })
    }
}

/// À conserver sous le même verrou pendant la validation finale et le remplacement.
pub(super) struct PatchPermit<'a>(&'a mut Active);

impl<'a> PatchPermit<'a> {
    /// À appeler uniquement après succès. Un abandon ne prolonge aucun délai.
    pub(super) fn finish(self) -> Result<SessionInfo<'a>, Error> {
        self.0.refresh(Instant::now())
    }
}

pub(super) struct SessionStore {
    origin: String,
    verifier: Verifier,
    expected: Option<(Tag, Tag)>,
    failures: VecDeque<Instant>,
    active: Option<Active>,
}

impl SessionStore {
    pub(super) fn new(origin: &str) -> Result<Self, Error> {
        let url = Url::parse(origin).map_err(|_| Error::Unavailable)?;
        if url.scheme() != "https" || url.origin().ascii_serialization() != origin {
            return Err(Error::Unavailable);
        }
        let key =
            Hmac::<Sha256>::new_from_slice(&random_bytes()?).map_err(|_| Error::Unavailable)?;
        Ok(Self {
            origin: origin.to_owned(),
            verifier: Verifier(key),
            expected: None,
            failures: VecDeque::new(),
            active: None,
        })
    }

    /// Une source illisible, absente ou ambiguë doit toujours être transmise comme None.
    pub(super) fn sync(&mut self, source: Option<Credentials<'_>>) -> Result<(), Error> {
        let Some(pair) = source.filter(|p| p.valid()) else {
            self.expected = None;
            self.active = None;
            return Err(Error::Disabled);
        };
        if !self
            .expected
            .as_ref()
            .is_some_and(|tags| self.verifier.matches(pair, tags))
        {
            self.active = None;
            self.expected = Some((
                self.verifier.tag(b"user\0", pair.user),
                self.verifier.tag(b"password\0", pair.password),
            ));
        }
        Ok(())
    }

    fn check_origin(&self, req: Request<'_>, access: Access) -> Result<(), Error> {
        self.expected.as_ref().ok_or(Error::Disabled)?;
        let origin_ok = match req.origin {
            None => matches!(access, Access::Read),
            Some(origin) => origin == self.origin,
        };
        if self.origin.strip_prefix("https://") != Some(req.host)
            || !origin_ok
            || req.site.is_some_and(|site| site != "same-origin")
        {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    fn check_limit(&mut self, now: Instant) -> Result<(), Error> {
        self.failures.retain(|&t| now.duration_since(t) < WINDOW);
        if self.failures.len() >= MAX_FAILURES {
            let left = WINDOW - now.duration_since(self.failures[0]);
            let retry_after = left.as_secs() + u64::from(left.subsec_nanos() != 0);
            return Err(Error::Limited { retry_after });
        }
        Ok(())
    }

    pub(super) fn login(
        &mut self,
        req: Request<'_>,
        pair: Credentials<'_>,
        private_device: bool,
    ) -> Result<String, Error> {
        self.check_origin(req, Access::Write)?;
        let now = Instant::now();
        self.check_limit(now)?;
        let tags = self.expected.as_ref().ok_or(Error::Disabled)?;
        if !self.verifier.matches(pair, tags) {
            self.failures.push_back(now);
            return Err(Error::Unauthorized);
        }
        let token = random_token()?;
        let active = Active {
            id: self.verifier.tag(b"session\0", &token),
            csrf: random_token()?,
            started: now,
            touched: now,
            private_until: if private_device {
                Some(
                    SystemTime::now()
                        .checked_add(PRIVATE_DEVICE)
                        .ok_or(Error::Unavailable)?,
                )
            } else {
                None
            },
        };
        self.failures.clear();
        self.active = Some(active);
        Ok(token)
    }

    /// Après la lecture et un second sync, confirmer uniquement le jeton émis par login.
    pub(super) fn confirm_login(
        &mut self,
        req: Request<'_>,
        token: &str,
    ) -> Result<SessionInfo<'_>, Error> {
        self.check_origin(req, Access::Write)?;
        if token.contains(';') || token.trim_ascii() != token {
            return Err(Error::Unauthorized);
        }
        let cookie = format!("{COOKIE_NAME}={token}");
        self.read(Request {
            cookie: Some(&cookie),
            ..req
        })
    }

    fn verify(&mut self, req: Request<'_>, access: Access) -> Result<&mut Active, Error> {
        self.check_origin(req, access)?;
        let active = self.active.as_mut().ok_or(Error::Unauthorized)?;
        active.remaining_ms(Instant::now())?;
        self.verifier
            .mac(b"session\0", req.token()?)
            .verify_slice(&active.id)
            .map_err(|_| Error::Unauthorized)?;
        if matches!(access, Access::Write) {
            let supplied = req.csrf.ok_or(Error::Forbidden)?;
            let expected = self.verifier.tag(b"csrf\0", &active.csrf);
            self.verifier
                .mac(b"csrf\0", supplied)
                .verify_slice(&expected)
                .map_err(|_| Error::Forbidden)?;
        }
        Ok(active)
    }

    /// Vérifier l'accès avant la lecture des données, sans prolonger la session.
    pub(super) fn check_read(&mut self, req: Request<'_>) -> Result<(), Error> {
        self.verify(req, Access::Read).map(|_| ())
    }

    /// L’affichage du monitoring ne prolonge pas une session inactive.
    pub(super) fn remaining_ms(&mut self, req: Request<'_>) -> Result<u32, Error> {
        self.verify(req, Access::Read)?.remaining_ms(Instant::now())
    }

    /// Après une lecture réussie, refaire sync puis revérifier et renouveler.
    pub(super) fn read(&mut self, req: Request<'_>) -> Result<SessionInfo<'_>, Error> {
        self.verify(req, Access::Read)?.refresh(Instant::now())
    }

    /// Refaire sync puis check_patch juste avant l'écriture si la préparation a libéré le verrou.
    pub(super) fn check_patch(&mut self, req: Request<'_>) -> Result<PatchPermit<'_>, Error> {
        self.verify(req, Access::Write).map(PatchPermit)
    }

    pub(super) fn logout(&mut self, req: Request<'_>) -> Result<(), Error> {
        self.verify(req, Access::Write)?;
        self.active = None;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Access {
    Read,
    Write,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use Error::{Disabled, Forbidden, Unauthorized};

    const ORIGIN: &str = "https://portail.invalid";
    const HOST: (&str, &str) = ("Host", "portail.invalid");

    fn refused<T>(result: Result<T, Error>, error: Error) {
        assert_eq!(result.err(), Some(error));
    }

    fn request<'a>(cookie: &'a str, csrf: &'a str) -> Request<'a> {
        let mut headers = vec![HOST, ("Origin", ORIGIN), ("Sec-Fetch-Site", "same-origin")];
        if !cookie.is_empty() {
            headers.push(("Cookie", cookie));
        }
        if !csrf.is_empty() {
            headers.push(("X-Csrf-Token", csrf));
        }
        Request::from_headers(headers).unwrap()
    }

    fn credentials<'a>(user: &'a str, password: &'a str) -> Credentials<'a> {
        Credentials { user, password }
    }

    pub(in crate::appdata) fn generate() -> (String, String) {
        let user = format!("Ée\u{301}{}", random_token().unwrap());
        for _ in 0..32 {
            let password = random_token().unwrap();
            if credentials(&user, &password).valid() {
                return (user, password);
            }
        }
        panic!("génération de la paire synthétique impossible")
    }

    fn connect(store: &mut SessionStore, pair: Credentials<'_>) -> (String, String) {
        let req = request("", "");
        let token = store.login(req, pair, false).unwrap();
        store.sync(Some(pair)).unwrap();
        let session = store.confirm_login(req, &token).unwrap();
        assert_eq!(session.reste_ms, 300_000);
        assert!(token != session.csrf);
        (format!("{COOKIE_NAME}={token}"), session.csrf.to_owned())
    }

    #[test]
    fn confirmation_requires_the_issued_token_after_resync() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        let req = request("", "");
        store.sync(Some(pair)).unwrap();
        let token = store.login(req, pair, false).unwrap();
        refused(store.sync(None), Disabled);
        refused(store.confirm_login(req, &token), Disabled);
        store.sync(Some(pair)).unwrap();
        refused(store.confirm_login(req, &token), Unauthorized);

        let token = store.login(req, pair, false).unwrap();
        let rotated = format!("{password}!");
        store.sync(Some(credentials(&user, &rotated))).unwrap();
        refused(store.confirm_login(req, &token), Unauthorized);

        store.sync(Some(pair)).unwrap();
        let old = store.login(req, pair, false).unwrap();
        let current = store.login(req, pair, false).unwrap();
        store.sync(Some(pair)).unwrap();
        let cookie = format!("{COOKIE_NAME}={current}");
        refused(
            store.confirm_login(request(&cookie, ""), &old),
            Unauthorized,
        );
        let malformed = format!("{current}; extra=1");
        refused(store.confirm_login(req, &malformed), Unauthorized);
        let stale_cookie = format!("{COOKIE_NAME}={old}");
        assert!(
            store
                .confirm_login(request(&stale_cookie, ""), &current)
                .is_ok()
        );
    }

    #[test]
    fn disabled_until_valid_and_revoked_on_invalid_source() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        refused(store.login(request("", ""), pair, false), Disabled);
        for invalid in [None, Some(credentials(&user, ""))] {
            store.sync(Some(pair)).unwrap();
            let (cookie, csrf) = connect(&mut store, pair);
            let req = request(&cookie, &csrf);
            store.sync(Some(pair)).unwrap();
            store.check_patch(req).unwrap();
            refused(store.sync(invalid), Disabled);
            refused(store.read(req), Disabled);
            store.sync(Some(pair)).unwrap();
            refused(store.check_patch(req), Unauthorized);
        }
    }

    #[test]
    fn rejects_bad_unicode_categories_weak_or_identifying_values() {
        let (user, password) = generate();
        for prefix in ["-", "\u{301}", "\u{2160}", "\u{00aa}\u{200b}"] {
            assert!(!credentials(&format!("{prefix}{user}"), &password).valid());
        }
        for suffix in [
            " ",
            "\u{2028}",
            "\u{2029}",
            "\u{e000}",
            "\u{200b}",
            "\0",
            "mOt-de_PaSsE",
            "motdepasse",
            "QWERTY",
            &user.to_lowercase(),
        ] {
            assert!(!credentials(&user, &format!("{password}{suffix}")).valid());
        }
        assert!(!credentials(&user, &password[..7]).valid());
        assert!(!credentials(&user, &password.repeat(3)).valid());
        assert!(!credentials(&user, &password[..5].repeat(4)).valid());
        assert!(!credentials(&user.repeat(2), &password).valid());
    }

    #[test]
    fn eight_character_boundary_and_session_revocation() {
        let (user, _) = generate();
        for symbols in ["A2h5m9m9", "è文à界œßœß"] {
            for length in [7, 8, 11, 12, 128, 129] {
                let value: String = symbols.chars().cycle().take(length).collect();
                assert_eq!(
                    credentials(&user, &value).valid(),
                    (8..=128).contains(&length)
                );
            }
            let mut store = SessionStore::new(ORIGIN).unwrap();
            let pair = credentials(&user, symbols);
            store.sync(Some(pair)).unwrap();
            let (cookie, csrf) = connect(&mut store, pair);
            assert!(store.check_patch(request(&cookie, &csrf)).is_ok());
            refused(
                store.sync(Some(credentials(&user, "QwErTy!?"))),
                Error::Disabled,
            );
            refused(store.read(request(&cookie, "")), Error::Disabled);
        }
        for weak in ["QwErTy!?", "123456!?", "A2h5m5m5", " abcxy12", "Xb1234y "] {
            assert!(!credentials(&user, weak).valid());
        }
    }

    #[test]
    fn compares_both_fields_and_throttles_for_a_sliding_minute() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        store.sync(Some(pair)).unwrap();
        let other = random_token().unwrap();
        let invalid = [credentials(&other, &password), credentials(&user, &other)];
        for n in 0..5 {
            refused(
                store.login(request("", ""), invalid[n % 2], false),
                Unauthorized,
            );
        }
        let blocked = store.login(request("", ""), pair, false);
        assert!(matches!(blocked, Err(Error::Limited { .. })));
        let first = store.failures[0];
        let almost = first + Duration::from_millis(59_999);
        refused(store.check_limit(almost), Error::Limited { retry_after: 1 });
        store.check_limit(first + Duration::from_secs(60)).unwrap();
        connect(&mut store, pair);
        assert!(store.failures.is_empty());
    }

    #[test]
    fn refuses_ambiguous_headers_before_any_authorization() {
        refused(Request::from_headers([]), Forbidden);
        refused(Request::from_headers([HOST, ("host", HOST.1)]), Forbidden);
        refused(Request::from_headers([HOST, ("Host ", HOST.1)]), Forbidden);
        let value = random_token().unwrap();
        for name in ["Origin", "Sec-Fetch-Site", "Cookie", "X-Csrf-Token"] {
            let lower = name.to_ascii_lowercase();
            let duplicate = [
                HOST,
                (name, value.as_str()),
                (lower.as_str(), value.as_str()),
            ];
            refused(Request::from_headers(duplicate), Forbidden);
            for bad in ["", "a,b", "a\r\nb"] {
                refused(Request::from_headers([HOST, (name, bad)]), Forbidden);
            }
        }
    }

    #[test]
    fn requires_exact_https_origin_host_and_same_site() {
        for origin in [
            "",
            "http://portail.invalid",
            "https://portail.invalid/path",
            "https://x@portail.invalid",
            "https://portail.invalid#fragment",
        ] {
            assert!(SessionStore::new(origin).is_err());
        }
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        store.sync(Some(pair)).unwrap();
        let missing = Request::from_headers([HOST]).unwrap();
        refused(store.login(missing, pair, false), Forbidden);
        let (cookie, csrf) = connect(&mut store, pair);
        let req = request(&cookie, &csrf);
        let wrong_host = Request {
            host: "portail.invalid:8080",
            ..req
        };
        let wrong_origin = Request {
            origin: Some("https://portail.invalid.evil.invalid"),
            ..req
        };
        let wrong_site = Request {
            site: Some("same-site"),
            ..req
        };
        for bad in [wrong_host, wrong_origin, wrong_site] {
            refused(store.read(bad), Forbidden);
            refused(store.check_patch(bad), Forbidden);
        }
        let get = Request::from_headers([HOST, ("Cookie", cookie.as_str())]).unwrap();
        assert!(store.read(get).is_ok());
        let no_origin = Request {
            origin: None,
            ..req
        };
        refused(store.check_patch(no_origin), Forbidden);
        refused(store.logout(no_origin), Forbidden);
    }

    #[test]
    fn interrupted_read_does_not_extend_idle_deadline() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        store.sync(Some(pair)).unwrap();
        let (cookie, _) = connect(&mut store, pair);
        let req = Request::from_headers([HOST, ("Cookie", cookie.as_str())]).unwrap();
        let before = Instant::now() - Duration::from_secs(1);
        let active = store.active.as_mut().unwrap();
        active.started = before;
        active.touched = before;

        store.check_read(req).unwrap();
        let missing = Request::from_headers([HOST]).unwrap();
        refused(store.read(missing), Unauthorized);
        refused(store.check_read(missing), Unauthorized);
        assert_eq!(store.active.as_ref().unwrap().touched, before);

        store.read(req).unwrap();
        assert!(store.active.as_ref().unwrap().touched > before);
    }

    #[test]
    fn duplicate_cookie_csrf_replay_and_credentials_rotation() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        store.sync(Some(pair)).unwrap();
        let (cookie, csrf) = connect(&mut store, pair);
        let req = request(&cookie, &csrf);
        let duplicate = format!("{cookie}; {cookie}");
        let malformed = format!("{cookie}; {COOKIE_NAME}");
        for bad in ["", &duplicate, &malformed, &csrf] {
            refused(store.read(request(bad, &csrf)), Unauthorized);
        }
        let before = store.active.as_ref().unwrap().touched;
        for bad in ["", &random_token().unwrap()] {
            let invalid = request(&cookie, bad);
            refused(store.check_patch(invalid), Forbidden);
            refused(store.logout(invalid), Forbidden);
        }
        store.check_patch(req).unwrap();
        assert_eq!(store.active.as_ref().unwrap().touched, before);
        let view = store.check_patch(req).unwrap().finish().unwrap();
        assert!(view.csrf == csrf);
        let (new_cookie, new_csrf) = connect(&mut store, pair);
        refused(store.check_patch(req), Unauthorized);
        refused(store.check_patch(request(&new_cookie, &csrf)), Forbidden);
        let next = request(&new_cookie, &new_csrf);
        store.check_patch(next).unwrap();
        let rotated = format!("{password}!");
        store.sync(Some(credentials(&user, &rotated))).unwrap();
        refused(store.check_patch(next), Unauthorized);
        refused(store.login(request("", ""), pair, false), Unauthorized);
        store.sync(Some(pair)).unwrap();
        let (cookie, csrf) = connect(&mut store, pair);
        let req = request(&cookie, &csrf);
        store.logout(req).unwrap();
        refused(store.read(req), Unauthorized);
    }

    #[test]
    fn private_device_has_bounded_views_and_revocable_seven_day_deadline() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        store.sync(Some(pair)).unwrap();
        let login = |store: &mut SessionStore| {
            let req = request("", "");
            let token = store.login(req, pair, true).unwrap();
            let view = store.confirm_login(req, &token).unwrap();
            (format!("{COOKIE_NAME}={token}"), view.csrf.to_owned())
        };
        let (old, old_csrf) = login(&mut store);
        let (cookie, csrf) = login(&mut store);
        assert!(store.check_patch(request(&cookie, &csrf)).is_ok());
        refused(store.read(request(&old, &old_csrf)), Unauthorized);
        refused(store.check_patch(request(&cookie, &old_csrf)), Forbidden);
        let active = store.active.as_mut().unwrap();
        let start = active.started;
        let end = start + Duration::from_secs(604800);
        assert_eq!(
            active
                .refresh(start + Duration::from_secs(86400))
                .unwrap()
                .reste_ms,
            300_000
        );
        assert_eq!(
            active
                .refresh(end - Duration::from_millis(1))
                .unwrap()
                .reste_ms,
            1
        );
        refused(active.refresh(end), Unauthorized);
        let (cookie, csrf) = login(&mut store);
        let req = request(&cookie, &csrf);
        assert!(store.check_patch(req).is_ok());
        store.active.as_mut().unwrap().private_until = Some(SystemTime::UNIX_EPOCH);
        refused(store.read(req), Unauthorized);
        let (cookie, csrf) = login(&mut store);
        let req = request(&cookie, &csrf);
        let (other, pass) = generate();
        store.sync(Some(credentials(&other, &pass))).unwrap();
        store.sync(Some(pair)).unwrap();
        refused(store.check_patch(req), Unauthorized);
        let mut restarted = SessionStore::new(ORIGIN).unwrap();
        restarted.sync(Some(pair)).unwrap();
        refused(restarted.read(req), Unauthorized);
    }

    #[test]
    fn successful_activity_never_extends_the_absolute_deadline() {
        let mut store = SessionStore::new(ORIGIN).unwrap();
        let (user, password) = generate();
        let pair = credentials(&user, &password);
        store.sync(Some(pair)).unwrap();
        connect(&mut store, pair);
        let active = store.active.as_mut().unwrap();
        let t = active.started;
        let at = |ms| t + Duration::from_millis(ms);
        assert_eq!(active.remaining_ms(at(299_999)), Ok(1));
        refused(active.remaining_ms(at(300_000)), Unauthorized);
        assert_eq!(active.refresh(at(299_999)).unwrap().reste_ms, 300_000);
        assert_eq!(active.refresh(at(590_000)).unwrap().reste_ms, 10_000);
        assert_eq!(active.refresh(at(599_999)).unwrap().reste_ms, 1);
        refused(active.refresh(at(600_000)), Unauthorized);
    }
}
