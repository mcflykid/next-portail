use super::super::tests::{catalog, legacy, values};
use super::*;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const SITE: &str = "https://portail.invalid";
fn setup() -> (tempfile::TempDir, Catalog, SessionStore, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let live = dir.path().join("config.yaml");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(&live, legacy()).unwrap();
    fs::set_permissions(live, fs::Permissions::from_mode(0o600)).unwrap();
    let mut store = SessionStore::new(SITE).unwrap();
    for _ in 0..32 {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).unwrap();
        let name = format!("A{}", URL_SAFE_NO_PAD.encode(&bytes[..12]));
        let pass = URL_SAFE_NO_PAD.encode(&bytes[12..]);
        if store
            .sync(Some(Credentials {
                user: &name,
                password: &pass,
            }))
            .is_ok()
        {
            return (dir, catalog(), store, name, pass);
        }
    }
    panic!("données synthétiques")
}

fn headers() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Host", "portail.invalid"),
        ("Origin", SITE),
        ("Content-Type", "application/json"),
    ]
}

#[test]
fn login_edit_conflict_read_logout_and_revocation_in_one_session() {
    let (dir, cat, mut store, user, password) = setup();
    let pair = Credentials {
        user: &user,
        password: &password,
    };
    let login = serde_json::to_vec(&json!({"utilisateur":user,"mot_de_passe":password})).unwrap();
    let mut headers = headers();
    let mut api = Endpoint {
        root: dir.path(),
        catalog: &cat,
        store: &mut store,
        key: &[8; 32],
    };
    let reply = api.handle("POST", LOGIN, &headers, &login, || Some(pair));
    assert_eq!(reply.status, 200);
    let response = reply.body.to_string();
    assert!(
        !response.contains(&user) && !response.contains(&password) && !response.contains("canaux")
    );
    assert_eq!(reply.body.as_object().unwrap().len(), 7);
    let cookie = reply.cookie.unwrap();
    for value in [
        "Secure",
        "HttpOnly",
        "SameSite=Strict",
        "Path=/",
        "Max-Age=600",
    ] {
        assert!(cookie.contains(value))
    }
    assert!(!cookie.contains("Domain="));
    let token = cookie.split(';').next().unwrap();
    headers.push(("Cookie", token));
    let csrf = reply.body["csrf"].as_str().unwrap();
    let patch =
        serde_json::to_vec(&json!({"valeurs":values(),"revision":reply.body["revision"]})).unwrap();
    let path = dir.path().join("config.yaml");
    assert_eq!(
        api.handle("PATCH", API, &headers, &patch, || Some(pair))
            .status,
        403
    );
    assert!(fs::read(&path).unwrap() == legacy());
    headers.push(("X-Csrf-Token", csrf));
    let updated = api.handle("PATCH", API, &headers, &patch, || Some(pair));
    assert_eq!(updated.status, 200);
    assert_ne!(updated.body["revision"], reply.body["revision"]);
    assert_eq!(updated.body["valeurs"]["couleur_lueur"], "bleu");
    assert_eq!(
        api.handle("PATCH", API, &headers, &patch, || Some(pair))
            .status,
        409
    );
    let saved = api.handle("GET", API, &headers, b"", || Some(pair));
    assert_eq!(saved.body["revision"], updated.body["revision"]);
    let logout = api.handle("POST", LOGOUT, &headers, b"{}", || Some(pair));
    assert_eq!(logout.status, 204);
    assert!(logout.cookie.unwrap().contains("Max-Age=0"));
    assert_eq!(
        api.handle("GET", API, &headers, b"", || Some(pair)).status,
        401
    );
    assert_eq!(api.handle("GET", API, &headers, b"", || None).status, 404);
}

#[test]
fn reject_bad_methods_syntax_and_content_without_exposing_credentials() {
    let (dir, cat, mut store, user, password) = setup();
    let pair = Credentials {
        user: &user,
        password: &password,
    };
    let headers = headers();
    let mut api = Endpoint {
        root: dir.path(),
        catalog: &cat,
        store: &mut store,
        key: &[9; 32],
    };
    for (method, path, data, code) in [
        ("POST", API, b"{}".as_slice(), 405),
        ("GET", LOGIN, b"", 405),
        ("GET", "/api/reglages/", b"", 404),
        ("POST", LOGIN, b"[]", 400),
        (
            "POST",
            LOGIN,
            b"{\"utilisateur\":\"x\",\"utilisateur\":\"y\",\"mot_de_passe\":\"z\"}",
            400,
        ),
        ("POST", LOGIN, &[b'x'; 2049], 413),
    ] {
        let denied = api.handle(method, path, &headers, data, || Some(pair));
        assert_eq!(denied.status, code);
        assert!(denied.cookie.is_none() && denied.body.is_null() && denied.retry.is_none());
    }
    for bad in [
        ("Content-Encoding", "gzip"),
        ("Content-Type", "application/json"),
    ] {
        let mut dup = headers.clone();
        dup.push(bad);
        assert_eq!(
            api.handle("POST", LOGIN, &dup, b"{}", || Some(pair)).status,
            415
        );
    }
    assert_eq!(
        api.handle("POST", LOGIN, &headers[..2], b"{}", || Some(pair))
            .status,
        415
    );
    assert!(fs::read(dir.path().join("config.yaml")).unwrap() == legacy());
}

#[test]
fn access_lost_during_the_disk_operation_preserves_the_original() {
    let (dir, cat, mut store, user, password) = setup();
    let pair = Credentials {
        user: &user,
        password: &password,
    };
    let login = serde_json::to_vec(&json!({"utilisateur":user,"mot_de_passe":password})).unwrap();
    let mut headers = headers();
    let mut api = Endpoint {
        root: dir.path(),
        catalog: &cat,
        store: &mut store,
        key: &[7; 32],
    };
    let r = api.handle("POST", LOGIN, &headers, &login, || Some(pair));
    assert_eq!(r.status, 200);
    let cookie = r.cookie.unwrap();
    headers.push(("Cookie", cookie.split(';').next().unwrap()));
    headers.push(("X-Csrf-Token", r.body["csrf"].as_str().unwrap()));
    let patch =
        serde_json::to_vec(&json!({"revision":r.body["revision"],"valeurs":values()})).unwrap();
    let mut sources = [Some(pair), None].into_iter();
    let denied = api.handle("PATCH", API, &headers, &patch, || sources.next().flatten());
    assert_eq!(denied.status, 404);
    assert!(fs::read(dir.path().join("config.yaml")).unwrap() == legacy());
}

#[test]
fn login_revoked_or_rotated_during_read_never_yields_a_cookie_or_private_body() {
    let (dir, cat, mut store, user, password) = setup();
    let (_other_dir, _, _, other, secret) = setup();
    let pair = Credentials {
        user: &user,
        password: &password,
    };
    let other = Credentials {
        user: &other,
        password: &secret,
    };
    let login = serde_json::to_vec(&json!({"utilisateur":user,"mot_de_passe":password})).unwrap();
    let mut api = Endpoint {
        root: dir.path(),
        catalog: &cat,
        store: &mut store,
        key: &[7; 32],
    };
    for (after, expected) in [(None, 404), (Some(other), 401)] {
        let mut sources = [Some(pair), after].into_iter();
        let reply = api.handle("POST", LOGIN, &headers(), &login, || {
            sources.next().flatten()
        });
        assert_eq!(reply.status, expected);
        assert!(reply.cookie.is_none() && reply.body.is_null() && reply.retry.is_none());
        assert_eq!(sources.len(), 0);
    }
    assert!(fs::read(dir.path().join("config.yaml")).unwrap() == legacy());
}
