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
fn private_browser_only_on_request_and_never_renewed_by_read() {
    let (dir, cat, mut store, user, password) = setup();
    let pair = Credentials {
        user: &user,
        password: &password,
    };
    let mut headers = headers();
    let mut api = Endpoint {
        root: dir.path(),
        catalog: &cat,
        store: &mut store,
        key: &[8; 32],
    };
    let login = |flag: Value| {
        serde_json::to_vec(&json!({
            "utilisateur":user, "mot_de_passe":password, "appareil_prive":flag
        }))
        .unwrap()
    };
    for invalid in [Value::Null, json!(1), json!("true")] {
        assert_eq!(
            api.handle("POST", LOGIN, &headers, &login(invalid), || Some(pair))
                .status,
            400
        );
    }
    let short = api.handle("POST", LOGIN, &headers, &login(json!(false)), || Some(pair));
    assert_eq!(short.status, 200);
    assert!(short.cookie.unwrap().ends_with("Max-Age=600"));
    let reply = api.handle("POST", LOGIN, &headers, &login(json!(true)), || Some(pair));
    assert_eq!(reply.status, 200);
    let value = reply.cookie.unwrap();
    let (cookie, attrs) = value.split_once("; ").unwrap();
    assert_eq!(
        attrs,
        "Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=604800"
    );
    let token = cookie.strip_prefix("__Host-reglages=").unwrap();
    assert_eq!(token.len(), 43);
    let csrf = reply.body["csrf"].as_str().unwrap();
    assert!(!reply.body.to_string().contains(token));
    assert_eq!(reply.body["reste_ms"], 300_000);
    headers.push(("Cookie", cookie));
    let read = api.handle("GET", API, &headers, b"", || Some(pair));
    assert_eq!(read.status, 200);
    assert!(read.cookie.is_none());
    assert_eq!(
        api.handle("POST", LOGOUT, &headers, b"{}", || Some(pair))
            .status,
        403
    );
    headers.push(("X-Csrf-Token", csrf));
    let exit = api.handle("POST", LOGOUT, &headers, b"{}", || Some(pair));
    assert_eq!(exit.status, 204);
    assert!(exit.cookie.unwrap().ends_with("Max-Age=0"));
    assert_eq!(
        api.handle("GET", API, &headers, b"", || Some(pair)).status,
        401
    );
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
    let allowed = [
        "revision",
        "valeurs",
        "themes",
        "positions",
        "libres",
        "csrf",
        "reste_ms",
        "raid_declare",
        "seuils_alertes",
        "affichage",
    ];
    let fields = reply.body.as_object().unwrap();
    assert_eq!(fields.len(), allowed.len());
    assert!(allowed.iter().all(|&key| fields.contains_key(key)));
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

#[test]
fn settings_sections_share_session_revision_and_atomic_write() {
    let (dir, cat, mut store, user, password) = setup();
    let pair = Credentials {
        user: &user,
        password: &password,
    };
    let login = serde_json::to_vec(&json!({"utilisateur":user,"mot_de_passe":password})).unwrap();
    let path = dir.path().join("config.yaml");
    let source=String::from_utf8(legacy()).unwrap()
        .replace("seuils: []","seuils: [{mesure: cpu, avertissement: 70, critique: 85}]")
        .replace("canaux: [smtp]","canaux: []")
        .replace("raccourcis: [", "  - {id: raid, categorie: accueil, afficher: false}\n  - {id: plex, categorie: accueil, lien: 'https://example.invalid/'}\nraccourcis: [");
    fs::write(&path, &source).unwrap();
    let mut headers = headers();
    let mut api = Endpoint {
        root: dir.path(),
        catalog: &cat,
        store: &mut store,
        key: &[8; 32],
    };
    let session = api.handle("POST", LOGIN, &headers, &login, || Some(pair));
    assert_eq!(session.status, 200);
    let view = session.body;
    assert_eq!(view["raid_declare"], true);
    assert_eq!(view["affichage"], json!([{"id":"plex","afficher":true}]));
    assert_eq!(view["seuils_alertes"][0]["critique"], 85);
    let cookie = session.cookie.unwrap();
    headers.push(("Cookie", cookie.split(';').next().unwrap()));
    let mut appearance = values();
    appearance["titre"] = json!("Portail test");
    appearance["theme"] = json!("clair");
    appearance["fond"] = json!("#001A29");
    appearance["accent"] = json!("#ccc099");
    appearance["flou_px"] = json!(0);
    appearance["espacement_px"] = json!(64);
    let mut body = json!({"revision":view["revision"],"valeurs":appearance,
        "affichage":[{"id":"plex","afficher":false}],
        "seuils_alertes":[{"mesure":"cpu","avertissement":75,"critique":90}]});
    let valid = body.to_string();
    assert_eq!(
        api.handle("PATCH", API, &headers, valid.as_bytes(), || Some(pair))
            .status,
        403
    );
    headers.push(("X-Csrf-Token", view["csrf"].as_str().unwrap()));
    for id in ["cpu", "ram", "raid", "storage", "clock", "alerts", "absent"] {
        body["affichage"][0]["id"] = json!(id);
        assert_eq!(
            api.handle(
                "PATCH",
                API,
                &headers,
                body.to_string().as_bytes(),
                || Some(pair)
            )
            .status,
            400
        );
    }
    body["affichage"][0]["id"] = json!("plex");
    for invalid in [
        json!([]),
        json!(null),
        json!([{"mesure":"ram","avertissement":5,"critique":10}]),
        json!([{"mesure":"cpu","avertissement":90,"critique":89}]),
        json!([{"mesure":"cpu","avertissement":75,"critique":90},{"mesure":"cpu","avertissement":10,"critique":90}]),
    ] {
        body["seuils_alertes"] = invalid;
        assert_eq!(
            api.handle(
                "PATCH",
                API,
                &headers,
                body.to_string().as_bytes(),
                || Some(pair)
            )
            .status,
            400
        );
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let result = api.handle("PATCH", API, &headers, valid.as_bytes(), || Some(pair));
    assert_eq!(result.status, 200);
    let saved = crate::appdata::validate(&fs::read(path).unwrap()).unwrap();
    assert_eq!(saved.apparence.titre, "Portail test");
    assert_eq!(saved.apparence.fond, "#001A29");
    assert_eq!(saved.apparence.accent, "#ccc099");
    assert_eq!(saved.apparence.flou_px, 0);
    assert_eq!(saved.apparence.espacement_px, 64);
    for field in ["fond", "accent", "flou_px", "espacement_px"] {
        assert_eq!(result.body["valeurs"][field], appearance[field]);
    }
    assert_eq!(saved.alertes.seuils[0].critique, 90);
    assert!(saved.alertes.canaux.is_empty());
    assert!(
        !saved
            .modules
            .iter()
            .find(|m| m.id == "plex")
            .unwrap()
            .afficher
    );
    assert_eq!(result.body["valeurs"]["theme"], "sombre");
    assert_eq!(
        api.handle("PATCH", API, &headers, valid.as_bytes(), || Some(pair))
            .status,
        409
    );
}
