use crate::{
    Error,
    profile::{BIODATA_PATH, parse_biodata_html, show, whoami},
    test_support::{mock_web, serve_expired_redirect, serve_web_once as serve_once},
};

const BIODATA_HTML: &str = include_str!("../../tests/fixtures/mock-web-biodata.html");
const MOCK_COOKIE: &str = "simaster-ugm_sess=mock-secret-cookie";

#[test]
fn whoami_parses_web_biodata_fixture_and_sends_session_cookie() {
    let (origin, handle) = serve_once(BIODATA_PATH, MOCK_COOKIE, 200, None, BIODATA_HTML);
    let mut web = mock_web(&origin, Some("mock-secret-cookie"));

    let identity = whoami(&mut web).expect("whoami should succeed");
    handle.join().unwrap();

    assert_eq!(identity.username, "mock-student");
    assert_eq!(identity.name, "Mock Student");
    assert_eq!(identity.email, "mock-student@mail.ugm.ac.id");
    let serialized = serde_json::to_string(&identity).unwrap();
    assert!(!serialized.contains("mock-secret-cookie"));
}

#[test]
fn profile_show_parses_web_biodata_and_omits_sensitive_ids() {
    let (origin, handle) = serve_once(BIODATA_PATH, MOCK_COOKIE, 200, None, BIODATA_HTML);
    let mut web = mock_web(&origin, Some("mock-secret-cookie"));

    let profile = show(&mut web).expect("profile show should succeed");
    handle.join().unwrap();

    assert_eq!(profile.username, "mock-student");
    assert_eq!(profile.name, "Mock Student");
    assert_eq!(profile.email, "mock-student@mail.ugm.ac.id");
    assert_eq!(profile.birth_place.as_deref(), Some("Yogyakarta"));
    assert_eq!(profile.birth_date.as_deref(), Some("01-01-2000"));
    assert_eq!(profile.religion.as_deref(), Some("Islam"));
    assert_eq!(profile.gender.as_deref(), Some("L"));
    assert_eq!(profile.country.as_deref(), Some("Indonesia"));
    assert_eq!(profile.phone.as_deref(), Some("6280000000000"));

    let serialized = serde_json::to_string(&profile).unwrap();
    assert!(!serialized.contains("mock-secret-cookie"));
    assert!(!serialized.contains("0000000000000000"));
}

#[test]
fn whoami_and_profile_require_web_session() {
    let mut web = mock_web("http://127.0.0.1:9", None);
    assert!(matches!(whoami(&mut web), Err(Error::Required)));
    assert!(matches!(show(&mut web), Err(Error::Required)));
}

#[test]
fn expired_redirect_maps_to_auth_expired() {
    let (origin, handle) = serve_expired_redirect(BIODATA_PATH);
    let mut web = mock_web(&origin, Some("mock-secret-cookie"));
    let err = whoami(&mut web).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Expired), "unexpected error: {err:?}");
}

#[test]
fn forbidden_403_maps_to_permission_denied() {
    let (origin, handle) = serve_once(BIODATA_PATH, MOCK_COOKIE, 403, None, "Forbidden");
    let mut web = mock_web(&origin, Some("mock-secret-cookie"));
    let err = show(&mut web).unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::PermissionDenied),
        "unexpected error: {err:?}"
    );
}

#[test]
fn rate_limit_429_maps_to_rate_limited() {
    let (origin, handle) = serve_once(BIODATA_PATH, MOCK_COOKIE, 429, None, "slow down");
    let mut web = mock_web(&origin, Some("mock-secret-cookie"));
    let err = whoami(&mut web).unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::RateLimited),
        "unexpected error: {err:?}"
    );
}

#[test]
fn missing_table_or_required_fields_returns_upstream_changed() {
    assert!(matches!(
        parse_biodata_html("<div>no table</div>", "mock-student"),
        Err(Error::Upstream(_))
    ));
    assert!(matches!(
        parse_biodata_html(
            "<table><tbody><tr><td>Nama Ijazah</td><td>Mock Student</td></tr></tbody></table>",
            "mock-student"
        ),
        Err(Error::Upstream(_))
    ));

    let (origin, handle) = serve_once(BIODATA_PATH, MOCK_COOKIE, 502, None, "Bad Gateway");
    let mut web = mock_web(&origin, Some("mock-secret-cookie"));
    let err = show(&mut web).unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(err, Error::Upstream(_)),
        "expected UPSTREAM_CHANGED for 502, got {err:?}"
    );
}
