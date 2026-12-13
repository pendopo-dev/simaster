use std::{thread, time::Duration};

use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::{
    api::{vnext, web},
    auth::Error,
};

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
    expected_service: &'static str,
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
        assert_eq!(json["service"], expected_service);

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

fn serve_slow_once(delay: Duration) -> (String, thread::JoinHandle<()>) {
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || {
        if let Ok(request) = server.recv() {
            thread::sleep(delay);
            let _ =
                request.respond(Response::from_string("late").with_status_code(StatusCode(200)));
        }
    });
    (origin, handle)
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
    let week = web::fetch_schedule_week(&origin, "mock-cookie").unwrap();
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
    let today = web::fetch_schedule_today_for_day(&origin, "mock-cookie", "Monday").unwrap();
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
    let grades = web::fetch_grades(&origin, "mock-cookie").unwrap();
    handle.join().unwrap();
    assert_eq!(grades.len(), 2);
    assert_eq!(grades[0].course_code, "CS101");
    assert_eq!(grades[0].credits, 3);
    assert_eq!(grades[0].grade, "A");

    let attendance_html = include_str!("../../tests/fixtures/mock-web-attendance.html");
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        attendance_html,
    );
    let attendance = web::fetch_attendance(&origin, "mock-cookie").unwrap();
    handle.join().unwrap();
    assert_eq!(attendance.len(), 2);
    assert_eq!(attendance[0].attended, 12);
    assert_eq!(attendance[0].total, 14);
}

#[test]
fn web_adapter_maps_shape_change_and_error_statuses() {
    // Missing table -> UPSTREAM_CHANGED
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_krs/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        "<html><body><div>No table here</div></body></html>",
    );
    let err = web::fetch_schedule_week(&origin, "mock-cookie").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    // Redirect to CAS login -> AUTH_EXPIRED
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_khs/view",
        "simaster-ugm_sess=expired-cookie",
        302,
        Some(("Location", "https://sso.ugm.ac.id/cas/login")),
        "",
    );
    let err = web::fetch_grades(&origin, "expired-cookie").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Expired), "got {err:?}");

    // 403 -> PERMISSION_DENIED
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        403,
        None,
        "Forbidden",
    );
    let err = web::fetch_attendance(&origin, "mock-cookie").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::PermissionDenied), "got {err:?}");

    // 429 -> RATE_LIMITED
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        429,
        None,
        "Too Many Requests",
    );
    let err = web::fetch_attendance(&origin, "mock-cookie").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::RateLimited), "got {err:?}");

    // Timeout -> NETWORK
    let (origin, handle) = serve_slow_once(Duration::from_millis(250));
    let err = web::fetch_grades_with_timeout(&origin, "mock-cookie", Duration::from_millis(50))
        .unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Network), "got {err:?}");
}

#[test]
fn vnext_adapter_parses_all_fixtures() {
    let today_json = include_str!("../../tests/fixtures/mock-vnext-schedule-today.json");
    let (origin, handle) = serve_vnext_once(
        "get_jadwal_anda_now_student",
        "Bearer mock-official-token",
        200,
        today_json,
    );
    let today = vnext::fetch_schedule_today(&origin, "mock-official-token").unwrap();
    handle.join().unwrap();
    assert_eq!(today.len(), 1);
    assert_eq!(today[0].course_code, "CS101");

    let week_json = include_str!("../../tests/fixtures/mock-vnext-schedule-week.json");
    let (origin, handle) = serve_vnext_once(
        "get_jadwal_anda_studi_student",
        "Bearer mock-official-token",
        200,
        week_json,
    );
    let week = vnext::fetch_schedule_week(&origin, "mock-official-token").unwrap();
    handle.join().unwrap();
    assert_eq!(week.len(), 2);

    let grades_json = include_str!("../../tests/fixtures/mock-vnext-grades.json");
    let (origin, handle) = serve_vnext_once(
        "get_student_krs_by_niu_semester",
        "Bearer mock-official-token",
        200,
        grades_json,
    );
    let grades = vnext::fetch_grades(&origin, "mock-official-token").unwrap();
    handle.join().unwrap();
    assert_eq!(grades.len(), 2);
    assert_eq!(grades[1].grade, "A-");

    let attendance_json = include_str!("../../tests/fixtures/mock-vnext-attendance.json");
    let (origin, handle) = serve_vnext_once(
        "get_studi_kehadiran_rekap",
        "Bearer mock-official-token",
        200,
        attendance_json,
    );
    let attendance = vnext::fetch_attendance(&origin, "mock-official-token").unwrap();
    handle.join().unwrap();
    assert_eq!(attendance.len(), 2);
    assert_eq!(attendance[1].percentage, 100.0);
}

#[test]
fn vnext_adapter_maps_shape_change_and_error_statuses() {
    // Missing required field -> UPSTREAM_CHANGED
    let (origin, handle) = serve_vnext_once(
        "get_student_krs_by_niu_semester",
        "Bearer mock-token",
        200,
        r#"{"status": 200, "res": [{"kode_mk": "CS101"}]}"#,
    );
    let err = vnext::fetch_grades(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    // Non-200 envelope status -> UPSTREAM_CHANGED
    let (origin, handle) = serve_vnext_once(
        "get_studi_kehadiran_rekap",
        "Bearer mock-token",
        200,
        r#"{"status": 500, "res": []}"#,
    );
    let err = vnext::fetch_attendance(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    // 401 -> AUTH_EXPIRED
    let (origin, handle) = serve_vnext_once(
        "get_jadwal_anda_now_student",
        "Bearer expired-token",
        401,
        r#"{"error": "unauthorized"}"#,
    );
    let err = vnext::fetch_schedule_today(&origin, "expired-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Expired), "got {err:?}");

    // 403 -> PERMISSION_DENIED
    let (origin, handle) = serve_vnext_once(
        "get_jadwal_anda_now_student",
        "Bearer limited-token",
        403,
        r#"{"error": "forbidden"}"#,
    );
    let err = vnext::fetch_schedule_today(&origin, "limited-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::PermissionDenied), "got {err:?}");

    // 429 -> RATE_LIMITED
    let (origin, handle) = serve_vnext_once(
        "get_jadwal_anda_now_student",
        "Bearer mock-token",
        429,
        "slow down",
    );
    let err = vnext::fetch_schedule_today(&origin, "mock-token").unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::RateLimited), "got {err:?}");

    // Timeout -> NETWORK
    let (origin, handle) = serve_slow_once(Duration::from_millis(250));
    let err =
        vnext::fetch_attendance_with_timeout(&origin, "mock-token", Duration::from_millis(50))
            .unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Network), "got {err:?}");
}
