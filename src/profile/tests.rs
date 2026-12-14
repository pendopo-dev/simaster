use std::thread;

use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::{
    auth::{Error, SessionStore},
    profile::{fetch_identity, fetch_profile},
};

fn serve_once(
    expected_path: &'static str,
    expected_token: &'static str,
    status: u16,
    content_type: &'static str,
    body: &'static str,
) -> (String, thread::JoinHandle<()>) {
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || {
        let request = server.recv().expect("mock server should receive request");
        assert_eq!(*request.method(), Method::Get);
        assert_eq!(request.url(), expected_path);
        let auth = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Authorization"))
            .map(|h| h.value.as_str().to_owned());
        assert_eq!(auth.as_deref(), Some(expected_token));
        let header = Header::from_bytes("Content-Type", content_type).unwrap();
        request
            .respond(
                Response::from_string(body)
                    .with_status_code(StatusCode(status))
                    .with_header(header),
            )
            .unwrap();
    });
    (origin, handle)
}

#[test]
fn whoami_parses_official_fixture_and_sends_bearer_token() {
    let fixture = include_str!("../../tests/fixtures/mock-ugm-id-api-me.json");
    let (origin, handle) = serve_once(
        "/api/me",
        "Bearer mock-secret-token",
        200,
        "application/json",
        fixture,
    );

    let identity = fetch_identity(&origin, "mock-secret-token").expect("whoami should succeed");
    handle.join().unwrap();

    assert_eq!(identity.username, "mock-student");
    assert_eq!(identity.email, "mock-student@mail.ugm.ac.id");
    assert_eq!(identity.name, "Mock Student");
    assert_eq!(identity.provider, "cas_sso");
    let serialized = serde_json::to_string(&identity).unwrap();
    assert!(!serialized.contains("mock-secret-token"));
}

#[test]
fn profile_show_parses_official_fixture_and_sends_bearer_token() {
    let fixture = include_str!("../../tests/fixtures/mock-ugm-id-user-me.json");
    let (origin, handle) = serve_once(
        "/user/me",
        "Bearer mock-secret-token",
        200,
        "application/json",
        fixture,
    );

    let profile = fetch_profile(&origin, "mock-secret-token").expect("profile show should succeed");
    handle.join().unwrap();

    assert_eq!(profile.user_id, 123456);
    assert_eq!(profile.username, "mock-student");
    assert_eq!(profile.nama_lengkap, "Mock Student");
    assert_eq!(profile.user_tipe, "Mahasiswa");
    assert_eq!(profile.user_identitas, "NIU");
    assert_eq!(profile.user_identitas_nomor, "500001");
    assert!(!profile.is_blacklist);
    assert_eq!(profile.total_attributes, 1);
    assert_eq!(profile.attributes.len(), 1);
    let serialized = serde_json::to_string(&profile).unwrap();
    assert!(!serialized.contains("mock-secret-token"));
}

#[test]
fn html_401_maps_to_auth_expired_not_parse_error() {
    let (origin, handle) = serve_once(
        "/api/me",
        "Bearer expired-token",
        401,
        "text/html",
        "<html><body><h1>401 Unauthorized</h1></body></html>",
    );
    let err = fetch_identity(&origin, "expired-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Expired), "unexpected error: {err:?}");
}

#[test]
fn forbidden_403_maps_to_permission_denied() {
    let (origin, handle) = serve_once(
        "/user/me",
        "Bearer limited-token",
        403,
        "application/json",
        r#"{"error":"insufficient_scope"}"#,
    );
    let err = fetch_profile(&origin, "limited-token").unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::PermissionDenied),
        "unexpected error: {err:?}"
    );
}

#[test]
fn rate_limit_429_maps_to_rate_limited() {
    let (origin, handle) = serve_once(
        "/api/me",
        "Bearer mock-token",
        429,
        "text/plain",
        "slow down",
    );
    let err = fetch_identity(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::RateLimited),
        "unexpected error: {err:?}"
    );
}

#[test]
fn missing_field_or_unexpected_status_returns_upstream_changed() {
    let (origin, handle) = serve_once(
        "/api/me",
        "Bearer mock-token",
        200,
        "application/json",
        r#"{"username":"mock-student"}"#,
    );
    let err = fetch_identity(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::Upstream(_)),
        "expected UPSTREAM_CHANGED for missing fields, got {err:?}"
    );

    let (origin, handle) = serve_once(
        "/user/me",
        "Bearer mock-token",
        200,
        "application/json",
        r#"{"user_id":1,"username":"mock-student"}"#,
    );
    let err = fetch_profile(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::Upstream(_)),
        "expected UPSTREAM_CHANGED for partial profile, got {err:?}"
    );

    let (origin, handle) = serve_once(
        "/user/me",
        "Bearer mock-token",
        502,
        "text/html",
        "<html>Bad Gateway</html>",
    );
    let err = fetch_profile(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::Upstream(_)),
        "expected UPSTREAM_CHANGED for 502, got {err:?}"
    );
}

#[test]
fn session_store_access_token_reports_missing_and_expired() {
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    let store = SessionStore::open().expect("mock keyring should open");
    let _ = store.logout();

    assert!(matches!(store.access_token(), Err(Error::Required)));

    let expired = serde_json::json!({
        "access_token": "old-token",
        "subject": "mock-student",
        "username": "mock-student",
        "scopes": ["openid", "user.read"],
        "expires_at_unix": 1
    });
    store
        .0
        .set_secret(&serde_json::to_vec(&expired).unwrap())
        .unwrap();
    assert!(matches!(store.access_token(), Err(Error::Expired)));

    let _ = store.logout();
}
