use std::thread;

use chrono::{TimeZone, Utc};
use serde_json::json;
use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::{
    Error,
    api::{
        attendance_summary, grades_list, schedule_week, vnext,
        web::{
            self, fetch_attendance, fetch_grades, fetch_schedule_today_for_day, fetch_schedule_week,
        },
        weekday_in_wib,
    },
    auth::{SessionStore, web::Web},
};

fn mock_web(origin: &str, cookie: Option<&str>) -> Web {
    let cred = Box::<keyring::mock::MockCredential>::default();
    let entry = keyring::Entry::new_with_credential(cred);
    if let Some(cookie) = cookie {
        let payload = json!({ "username": "mock-student", "cookie": cookie });
        entry
            .set_secret(&serde_json::to_vec(&payload).unwrap())
            .unwrap();
    }
    Web::new(origin, origin, entry).expect("mock web client should initialize")
}

fn mock_ugm_id_store(token: Option<&str>) -> SessionStore {
    let cred = Box::<keyring::mock::MockCredential>::default();
    let entry = keyring::Entry::new_with_credential(cred);
    if let Some(token) = token {
        let payload = json!({
            "access_token": token,
            "subject": "mock-student",
            "username": "mock-student",
            "scopes": ["openid", "user.read"],
            "expires_at_unix": u64::MAX
        });
        entry
            .set_secret(&serde_json::to_vec(&payload).unwrap())
            .unwrap();
    }
    SessionStore(entry)
}

fn serve_web_once(
    expected_path: &'static str,
    expected_cookie: &'static str,
    status: u16,
    extra_header: Option<(&'static str, &'static str)>,
    body: &'static str,
) -> (String, thread::JoinHandle<()>) {
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || {
        let request = server.recv().expect("mock server should receive request");
        assert_eq!(*request.method(), Method::Get);
        assert_eq!(request.url(), expected_path);
        let cookie = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Cookie"))
            .map(|h| h.value.as_str().to_owned());
        assert_eq!(cookie.as_deref(), Some(expected_cookie));
        let mut resp = Response::from_string(body)
            .with_status_code(StatusCode(status))
            .with_header(Header::from_bytes("Content-Type", "text/html").unwrap());
        if let Some((name, val)) = extra_header {
            resp = resp.with_header(Header::from_bytes(name, val).unwrap());
        }
        request.respond(resp).unwrap();
    });
    (origin, handle)
}

fn serve_vnext_once(
    expected_token: &'static str,
    status: u16,
    body: &'static str,
) -> (String, thread::JoinHandle<()>) {
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || {
        let mut request = server.recv().expect("mock server should receive request");
        assert_eq!(*request.method(), Method::Post);
        assert_eq!(request.url(), "/v1/student/micro/services");
        let auth = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Authorization"))
            .map(|h| h.value.as_str().to_owned());
        assert_eq!(auth.as_deref(), Some(expected_token));
        let ugmfw = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("UGMFWSERVICE"))
            .map(|h| h.value.as_str().to_owned());
        assert_eq!(ugmfw.as_deref(), Some("1"));
        let mut req_body = String::new();
        request.as_reader().read_to_string(&mut req_body).unwrap();
        let json: serde_json::Value = serde_json::from_str(&req_body).unwrap();
        assert_eq!(json["micro"], "student");
        assert_eq!(json["service"], "get_jadwal_anda_now_student");

        request
            .respond(
                Response::from_string(body)
                    .with_status_code(StatusCode(status))
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap()),
            )
            .unwrap();
    });
    (origin, handle)
}

#[test]
fn weekday_uses_wib_offset_not_utc() {
    // 2026-01-05 23:30 UTC (Monday) is 2026-01-06 06:30 WIB (Tuesday).
    let before_7am_wib = Utc.with_ymd_and_hms(2026, 1, 5, 23, 30, 0).unwrap();
    assert_eq!(weekday_in_wib(before_7am_wib), "Tuesday");

    // 2026-01-06 00:30 UTC (Tuesday) is 2026-01-06 07:30 WIB (Tuesday).
    let after_7am_wib = Utc.with_ymd_and_hms(2026, 1, 6, 0, 30, 0).unwrap();
    assert_eq!(weekday_in_wib(after_7am_wib), "Tuesday");
}

#[test]
fn web_schedule_week_and_today_parse_fixture() {
    let fixture = include_str!("../../tests/fixtures/mock-web-schedule.html");
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_krs/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        fixture,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let week = fetch_schedule_week(&mut client).unwrap();
    handle.join().unwrap();
    assert_eq!(week.len(), 2);
    assert_eq!(week[0].course_code, "CS101");
    assert_eq!(week[1].day, "Wednesday");

    let (origin, handle) = serve_web_once(
        "/akademik/mhs_krs/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        fixture,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let today = fetch_schedule_today_for_day(&mut client, "Monday").unwrap();
    handle.join().unwrap();
    assert_eq!(today.len(), 1);
    assert_eq!(today[0].course_code, "CS101");
}

#[test]
fn web_grades_and_attendance_parse_fixtures() {
    let grades_html = include_str!("../../tests/fixtures/mock-web-grades.html");
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_khs/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        grades_html,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let grades = fetch_grades(&mut client).unwrap();
    handle.join().unwrap();
    assert_eq!(grades.len(), 2);
    assert_eq!(grades[0].course_code, "CS101");
    assert_eq!(grades[0].credits, 3);
    assert_eq!(grades[0].grade, "A");
    assert_eq!(grades[0].grade_point, Some(4.0));

    let attendance_html = include_str!("../../tests/fixtures/mock-web-attendance.html");
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        attendance_html,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let attendance = fetch_attendance(&mut client).unwrap();
    handle.join().unwrap();
    assert_eq!(attendance.len(), 2);
    assert_eq!(attendance[0].attended, 12);
    assert_eq!(attendance[0].total, 14);
}

#[test]
fn web_parsers_handle_header_order_colspan_empty_comma_decimals_and_ungraded() {
    let empty_html = r#"
        <table>
          <thead><tr><th>Kode</th><th>Mata Kuliah</th><th>Hadir</th><th>Total</th><th>Persentase</th></tr></thead>
          <tbody><tr><td colspan="5">Tidak ada data</td></tr></tbody>
        </table>
    "#;
    assert!(web::parse_attendance_html(empty_html).unwrap().is_empty());

    // Reordered columns, comma decimal, and ungraded row.
    let grades_html = r#"
        <table>
          <thead><tr><th>Mata Kuliah</th><th>Kode</th><th>Semester</th><th>Nilai</th><th>Bobot</th><th>SKS</th></tr></thead>
          <tbody>
            <tr><td>Algorithms</td><td>CS101</td><td>2025/2026 Ganjil</td><td>A-</td><td>3,75</td><td>3</td></tr>
            <tr><td>Thesis</td><td>CS499</td><td>2025/2026 Genap</td><td></td><td>-</td><td>6</td></tr>
          </tbody>
        </table>
    "#;
    let grades = web::parse_grades_html(grades_html).unwrap();
    assert_eq!(grades.len(), 2);
    assert_eq!(grades[0].course_code, "CS101");
    assert_eq!(grades[0].grade_point, Some(3.75));
    assert_eq!(grades[1].grade, "");
    assert_eq!(grades[1].grade_point, None);
}

#[test]
fn web_adapter_maps_shape_change_and_error_statuses() {
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_krs/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        "<html><body><div>No table here</div></body></html>",
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let err = fetch_schedule_week(&mut client).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    // Redirect to root -> AUTH_EXPIRED (not UPSTREAM_CHANGED).
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || {
        let first = server.recv().expect("first request");
        assert_eq!(first.url(), "/akademik/mhs_khs/view");
        first
            .respond(
                Response::from_string("")
                    .with_status_code(StatusCode(302))
                    .with_header(Header::from_bytes("Location", "/").unwrap()),
            )
            .unwrap();
        let second = server.recv().expect("redirected request");
        assert_eq!(second.url(), "/");
        second
            .respond(
                Response::from_string("<html><body>Login</body></html>")
                    .with_status_code(StatusCode(200)),
            )
            .unwrap();
    });
    let mut client = mock_web(&origin, Some("expired-cookie"));
    let err = fetch_grades(&mut client).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Expired), "got {err:?}");

    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        403,
        None,
        "Forbidden",
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let err = fetch_attendance(&mut client).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::PermissionDenied), "got {err:?}");

    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        429,
        None,
        "Too Many Requests",
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let err = fetch_attendance(&mut client).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::RateLimited), "got {err:?}");
}

#[test]
fn vnext_adapter_parses_today_fixture_and_maps_errors() {
    let today_json = include_str!("../../tests/fixtures/mock-vnext-schedule-today.json");
    let (origin, handle) = serve_vnext_once("Bearer mock-official-token", 200, today_json);
    let today = vnext::fetch_schedule_today(&origin, "mock-official-token").unwrap();
    handle.join().unwrap();
    assert_eq!(today.len(), 1);
    assert_eq!(today[0].course_code, "CS101");

    let (origin, handle) = serve_vnext_once(
        "Bearer mock-token",
        200,
        r#"{"status": 200, "res": [{"kode_mk": "CS101"}]}"#,
    );
    let err = vnext::fetch_schedule_today(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    let (origin, handle) =
        serve_vnext_once("Bearer mock-token", 200, r#"{"status": 500, "res": []}"#);
    let err = vnext::fetch_schedule_today(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    let (origin, handle) = serve_vnext_once("Bearer expired-token", 401, r#"{"error":"expired"}"#);
    let err = vnext::fetch_schedule_today(&origin, "expired-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Expired), "got {err:?}");

    let (origin, handle) = serve_vnext_once("Bearer limited-token", 403, r#"{"error":"denied"}"#);
    let err = vnext::fetch_schedule_today(&origin, "limited-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::PermissionDenied), "got {err:?}");

    let (origin, handle) = serve_vnext_once("Bearer mock-token", 429, "slow down");
    let err = vnext::fetch_schedule_today(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::RateLimited), "got {err:?}");
}

#[test]
fn unsupported_vnext_operations_return_not_implemented() {
    let mut web = mock_web("http://127.0.0.1:9", None);
    let store = mock_ugm_id_store(Some("mock-official-token"));

    assert!(matches!(
        schedule_week(&mut web, &store),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        grades_list(&mut web, &store),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        attendance_summary(&mut web, &store),
        Err(Error::NotImplemented(_))
    ));
}
