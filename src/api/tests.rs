use std::thread;

use jiff::Timestamp;
use serde_json::json;
use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::{
    Error,
    api::{
        AttendanceEntry, CheckInMethod, ExamEntry, ExamKind, GradeEntry, Meeting, MeetingStatus,
        ScheduleEntry, TranscriptCourse, attendance_show, attendance_summary, exams_list,
        grades_list, grades_summary, schedule_week, transcript_show, vnext,
        web::{
            self, fetch_attendance, fetch_attendance_detail, fetch_exams, fetch_grade_summary,
            fetch_grades, fetch_schedule_today_for_day, fetch_schedule_week, fetch_transcript,
        },
        weekday_in_wib,
    },
    auth::{SessionStore, store::SecretStore, web::Web},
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
    Web::new(origin, origin, SecretStore::with_keyring_only(entry))
        .expect("mock web client should initialize")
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
    SessionStore(SecretStore::with_keyring_only(entry))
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

const MOCK_COOKIE: &str = "simaster-ugm_sess=mock-cookie";
const SCHEDULE_HTML: &str = include_str!("../../tests/fixtures/mock-web-schedule.html");
const GRADES_HTML: &str = include_str!("../../tests/fixtures/mock-web-grades.html");
const GRADES_CONTENT_HTML: &str = include_str!("../../tests/fixtures/mock-web-grades-content.html");
const ATTENDANCE_HTML: &str = include_str!("../../tests/fixtures/mock-web-attendance.html");
const ATTENDANCE_DETAIL_HTML: &str =
    include_str!("../../tests/fixtures/mock-web-attendance-detail.html");
const EXAMS_HTML: &str = include_str!("../../tests/fixtures/mock-web-exams.html");
const TRANSCRIPT_HTML: &str = include_str!("../../tests/fixtures/mock-web-transcript.html");

/// Serve `pages` in order, one GET each, asserting the path and session cookie.
fn serve_web_pages(pages: Vec<(&'static str, String)>) -> (Web, thread::JoinHandle<()>) {
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || {
        for (expected_path, body) in pages {
            let request = server.recv().expect("mock server should receive request");
            assert_eq!(*request.method(), Method::Get);
            assert_eq!(request.url(), expected_path);
            let cookie = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Cookie"))
                .map(|h| h.value.as_str().to_owned());
            assert_eq!(cookie.as_deref(), Some(MOCK_COOKIE));
            request
                .respond(
                    Response::from_string(body)
                        .with_header(Header::from_bytes("Content-Type", "text/html").unwrap()),
                )
                .unwrap();
        }
    });
    (mock_web(&origin, Some("mock-cookie")), handle)
}

/// Give one `#sesiId` option a distinct token so the test can see which one was used.
fn with_semester_token(view: &str, label: &str, token: &str) -> String {
    let redacted = format!("value=\"REDACTED=\">{label}<");
    assert!(view.contains(&redacted), "fixture lacks option {label}");
    view.replace(&redacted, &format!("value=\"{token}\">{label}<"))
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
    let before_7am_wib = "2026-01-05T23:30:00Z".parse::<Timestamp>().unwrap();
    assert_eq!(weekday_in_wib(before_7am_wib), "Tuesday");

    // 2026-01-06 00:30 UTC (Tuesday) is 2026-01-06 07:30 WIB (Tuesday).
    let after_7am_wib = "2026-01-06T00:30:00Z".parse::<Timestamp>().unwrap();
    assert_eq!(weekday_in_wib(after_7am_wib), "Tuesday");
}

#[test]
fn web_schedule_week_and_today_parse_fixture() {
    let fixture = include_str!("../../tests/fixtures/mock-web-schedule.html");
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_jadwal_kuliah/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        fixture,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let week = fetch_schedule_week(&mut client, None).unwrap();
    handle.join().unwrap();
    // 3 single-session courses + 2 two-session courses; the thesis row has no session.
    assert_eq!(week.len(), 7);
    assert_eq!(
        week[0],
        ScheduleEntry {
            course_code: "MII212201".to_owned(),
            course_name: "Analisis Algoritma dan Kompleksitas".to_owned(),
            class: "KOMB".to_owned(),
            day: "Thursday".to_owned(),
            time: "14:30-17:00".to_owned(),
            room: "S1.204".to_owned(),
            lecturer: "Dosen Satu, S.Kom., M.Cs.; Dosen Dua, S.Kom., M.Cs.".to_owned(),
        }
    );
    assert_eq!(week[3].course_code, "MFF1011");
    assert_eq!(week[4].course_code, "MFF1011");
    assert_eq!(week[4].day, "Tuesday");
    assert_eq!(week[4].room, "S1.102");
    assert!(week.iter().all(|entry| entry.course_code != "PACS262611"));

    let (origin, handle) = serve_web_once(
        "/akademik/mhs_jadwal_kuliah/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        fixture,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let today = fetch_schedule_today_for_day(&mut client, "Monday").unwrap();
    handle.join().unwrap();
    let codes: Vec<_> = today
        .iter()
        .map(|entry| entry.course_code.as_str())
        .collect();
    assert_eq!(codes, ["MII212601", "MFF1011", "MMM1101"]);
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
    let grades = fetch_grades(&mut client, None).unwrap();
    handle.join().unwrap();
    // 5 course rows; the "Jumlah SKS" total row is skipped.
    assert_eq!(grades.len(), 5);
    assert_eq!(
        grades[1],
        GradeEntry {
            semester: "Semester Gasal 2024/2025".to_owned(),
            course_code: "MII212501".to_owned(),
            course_name: "Basis Data".to_owned(),
            credits: 3,
            grade: Some("A-".to_owned()),
            grade_point: Some(3.75),
        }
    );
    assert_eq!(grades[4].course_code, "PACS262611");
    assert_eq!(grades[4].grade, None);
    assert_eq!(grades[4].grade_point, None);

    let attendance_html = include_str!("../../tests/fixtures/mock-web-attendance.html");
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_kehadiran/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        attendance_html,
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let attendance = fetch_attendance(&mut client, None).unwrap();
    handle.join().unwrap();
    // The thesis row has no recorded meetings and is skipped.
    assert_eq!(attendance.len(), 3);
    assert_eq!(
        attendance[0],
        AttendanceEntry {
            course_code: "MII212201".to_owned(),
            course_name: "Analisis Algoritma dan Kompleksitas".to_owned(),
            attended: 12,
            total: 14,
            percentage: 85.71,
        }
    );
    assert_eq!(attendance[1].percentage, 100.0);
}

#[test]
fn web_parsers_skip_empty_state_and_reject_shape_changes() {
    let attendance_headers = "<thead><tr><th>No</th><th>Kode</th><th>Mata Kuliah</th><th>SKS</th>\
        <th>Kelas</th><th>Dosen</th><th>Jumlah Pertemuan</th><th>Jumlah Kehadiran</th>\
        <th>Persentase</th><th>Detail</th></tr></thead>";
    let empty = format!(
        "<table>{attendance_headers}<tbody><tr><td colspan=\"8\">Mohon maaf, data tidak ditemukan.</td></tr></tbody></table>"
    );
    assert!(web::parse_attendance_html(&empty).unwrap().is_empty());

    let partial = format!(
        "<table>{attendance_headers}<tbody><tr><td>1</td><td>MII212201</td><td>Analisis</td>\
         <td>3</td><td>KOMB</td><td></td><td>14</td><td></td><td></td><td></td></tr></tbody></table>"
    );
    let err = web::parse_attendance_html(&partial).unwrap_err();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    let schedule = include_str!("../../tests/fixtures/mock-web-schedule.html").replace(
        "Kamis, 14:30-17:00 Ruang S1.204",
        "Kamis 14:30-17:00 S1.204",
    );
    let err = web::parse_schedule_html(&schedule).unwrap_err();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    let (mut client, handle) = serve_web_pages(vec![(
        "/akademik/mhs_khs/view",
        GRADES_HTML.replace(" selected=\"selected\"", ""),
    )]);
    let err = fetch_grades(&mut client, None).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");
}

#[test]
fn web_adapter_maps_shape_change_and_error_statuses() {
    let (origin, handle) = serve_web_once(
        "/akademik/mhs_jadwal_kuliah/view",
        "simaster-ugm_sess=mock-cookie",
        200,
        None,
        "<html><body><div>No table here</div></body></html>",
    );
    let mut client = mock_web(&origin, Some("mock-cookie"));
    let err = fetch_schedule_week(&mut client, None).unwrap_err();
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
    let err = fetch_grades(&mut client, None).unwrap_err();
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
    let err = fetch_attendance(&mut client, None).unwrap_err();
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
    let err = fetch_attendance(&mut client, None).unwrap_err();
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
        schedule_week(&mut web, &store, None),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        grades_list(&mut web, &store, None),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        attendance_summary(&mut web, &store, None),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        grades_summary(&mut web, &store, None),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        attendance_show(&mut web, &store, "MII212201", None),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        transcript_show(&mut web, &store),
        Err(Error::NotImplemented(_))
    ));
    assert!(matches!(
        exams_list(&mut web, &store, None),
        Err(Error::NotImplemented(_))
    ));
}

#[test]
fn semester_flag_reads_the_matching_content_fragment() {
    let genap = "Semester Genap 2024/2025";
    let (mut client, handle) = serve_web_pages(vec![
        (
            "/akademik/mhs_khs/view",
            with_semester_token(GRADES_HTML, genap, "GENAP-TOKEN"),
        ),
        (
            "/akademik/mhs_khs/content/GENAP-TOKEN",
            GRADES_CONTENT_HTML.to_owned(),
        ),
    ]);
    let grades = fetch_grades(&mut client, Some("genap  2024/2025")).unwrap();
    handle.join().unwrap();
    assert_eq!(grades.len(), 4);
    assert_eq!(
        grades[3],
        GradeEntry {
            semester: genap.to_owned(),
            course_code: "MII212503".to_owned(),
            course_name: "Metode Rekayasa Perangkat Lunak".to_owned(),
            credits: 2,
            grade: Some("A/B".to_owned()),
            grade_point: Some(3.5),
        }
    );

    let routes = [
        (
            "/akademik/mhs_jadwal_kuliah/view",
            SCHEDULE_HTML,
            "/akademik/mhs_jadwal_kuliah/content_mingguan/GENAP-TOKEN",
        ),
        (
            "/akademik/mhs_kehadiran/view",
            ATTENDANCE_HTML,
            "/akademik/mhs_kehadiran/content/GENAP-TOKEN",
        ),
        (
            "/akademik/mhs_jadwal_ujian/view",
            EXAMS_HTML,
            "/akademik/mhs_jadwal_ujian/content/GENAP-TOKEN",
        ),
    ];
    for (view_path, view, content_path) in routes {
        let (mut client, handle) = serve_web_pages(vec![
            (view_path, with_semester_token(view, genap, "GENAP-TOKEN")),
            (content_path, view.to_owned()),
        ]);
        let semester = Some("Semester Genap 2024/2025");
        let rows = match view_path {
            "/akademik/mhs_jadwal_kuliah/view" => {
                fetch_schedule_week(&mut client, semester).unwrap().len()
            }
            "/akademik/mhs_kehadiran/view" => {
                fetch_attendance(&mut client, semester).unwrap().len()
            }
            _ => fetch_exams(&mut client, semester).unwrap().len(),
        };
        handle.join().unwrap();
        assert!(rows > 0, "{content_path} yielded no rows");
    }

    let (mut client, handle) =
        serve_web_pages(vec![("/akademik/mhs_khs/view", GRADES_HTML.to_owned())]);
    let err = fetch_grades(&mut client, Some("Gasal 2030/2031")).unwrap_err();
    handle.join().unwrap();
    let Error::NotFound(message) = err else {
        panic!("expected NOT_FOUND, got {err:?}");
    };
    assert!(message.contains("Gasal 2030/2031"), "{message}");
    assert!(message.contains("Semester Gasal 2024/2025"), "{message}");
}

#[test]
fn grade_summary_reads_ips_and_ipk_lines() {
    let (mut client, handle) =
        serve_web_pages(vec![("/akademik/mhs_khs/view", GRADES_HTML.to_owned())]);
    let summary = fetch_grade_summary(&mut client, None).unwrap();
    handle.join().unwrap();
    assert_eq!(summary.semester, "Semester Gasal 2024/2025");
    assert_eq!(summary.semester_grade_points, Some(38.75));
    assert_eq!(summary.semester_credits, Some(11));
    assert_eq!(summary.ips, Some(3.52));
    assert_eq!(summary.cumulative_grade_points, Some(300.0));
    assert_eq!(summary.cumulative_credits, Some(80));
    assert_eq!(summary.ipk, Some(3.75));

    // The transcript page prints an empty IPS line (`= / =`).
    let summary = web::parse_grade_summary_html(TRANSCRIPT_HTML, "current".to_owned()).unwrap();
    assert_eq!(summary.ips, None);
    assert_eq!(summary.semester_credits, None);
    assert_eq!(summary.ipk, Some(3.75));

    let changed = GRADES_HTML.replace("= 300/80 = 3.75", "= 300/80 3.75");
    let err = web::parse_grade_summary_html(&changed, "current".to_owned()).unwrap_err();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");
    let missing = GRADES_HTML.replace("Indeks Prestasi Kumulatif", "Indeks Kumulatif");
    let err = web::parse_grade_summary_html(&missing, "current".to_owned()).unwrap_err();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");
}

#[test]
fn transcript_parses_courses_and_ipk() {
    let (mut client, handle) = serve_web_pages(vec![(
        "/akademik/mhs_transkrip_sementara/view",
        TRANSCRIPT_HTML.to_owned(),
    )]);
    let transcript = fetch_transcript(&mut client).unwrap();
    handle.join().unwrap();
    // 6 course rows; the "Jumlah" total row is skipped.
    assert_eq!(transcript.courses.len(), 6);
    assert_eq!(
        transcript.courses[0],
        TranscriptCourse {
            course_code: "MFF1011".to_owned(),
            course_name: "Fisika Dasar 1".to_owned(),
            credits: 3,
            grade: Some("A".to_owned()),
        }
    );
    assert_eq!(transcript.courses[3].grade.as_deref(), Some("A/B"));
    assert_eq!(transcript.courses[5].course_code, "PACS262702");
    assert_eq!(transcript.courses[5].grade, None);
    assert_eq!(transcript.credits, Some(80));
    assert_eq!(transcript.grade_points, Some(300.0));
    assert_eq!(transcript.ipk, Some(3.75));
}

#[test]
fn attendance_show_follows_the_course_detail_link() {
    let (mut client, handle) = serve_web_pages(vec![
        ("/akademik/mhs_kehadiran/view", ATTENDANCE_HTML.to_owned()),
        (
            "/akademik/mhs_kehadiran/detail/REDACTED=",
            ATTENDANCE_DETAIL_HTML.to_owned(),
        ),
    ]);
    let detail = fetch_attendance_detail(&mut client, "mii212201", None).unwrap();
    handle.join().unwrap();
    assert_eq!(detail.summary.course_code, "MII212201");
    assert_eq!((detail.summary.attended, detail.summary.total), (12, 14));
    assert_eq!(detail.class, "KOMB");
    assert_eq!(detail.meetings.len(), 14);
    assert_eq!(
        detail.meetings[0],
        Meeting {
            meeting: 1,
            date: "2024-08-15".to_owned(),
            time: "14:30-17:00".to_owned(),
            room: "S1.204".to_owned(),
            status: MeetingStatus::Present,
            method: Some(CheckInMethod::Qr),
            check_in: Some("14:32".to_owned()),
            note: None,
        }
    );
    assert_eq!(detail.meetings[1].status, MeetingStatus::NotRecorded);
    assert_eq!(detail.meetings[1].method, None);
    assert_eq!(detail.meetings[2].method, Some(CheckInMethod::Lecturer));
    assert_eq!(detail.meetings[2].check_in, None);
    assert_eq!(detail.meetings[4].method, Some(CheckInMethod::Admin));
    assert_eq!(detail.meetings[5].status, MeetingStatus::Removed);
    assert_eq!(detail.meetings[5].method, None);
    assert_eq!(detail.meetings[12].status, MeetingStatus::Excused);
    assert_eq!(detail.meetings[12].note.as_deref(), Some("Izin kegiatan"));
    // Present and excused meetings add up to the summary's attended count.
    let attended = detail
        .meetings
        .iter()
        .filter(|meeting| {
            matches!(
                meeting.status,
                MeetingStatus::Present | MeetingStatus::Excused
            )
        })
        .count();
    assert_eq!(attended, 12);

    for code in ["XYZ999", "PACS262611"] {
        let (mut client, handle) = serve_web_pages(vec![(
            "/akademik/mhs_kehadiran/view",
            ATTENDANCE_HTML.to_owned(),
        )]);
        let err = fetch_attendance_detail(&mut client, code, None).unwrap_err();
        handle.join().unwrap();
        assert!(matches!(err, Error::NotFound(_)), "{code}: got {err:?}");
    }

    // A recorded course whose detail link moved is an upstream change, not a missing course.
    let (mut client, handle) = serve_web_pages(vec![(
        "/akademik/mhs_kehadiran/view",
        ATTENDANCE_HTML.replace("/mhs_kehadiran/detail/", "/mhs_kehadiran/rincian/"),
    )]);
    let err = fetch_attendance_detail(&mut client, "MII212201", None).unwrap_err();
    handle.join().unwrap();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");

    // With --semester, the detail link comes from the semester's content fragment.
    let (mut client, handle) = serve_web_pages(vec![
        (
            "/akademik/mhs_kehadiran/view",
            with_semester_token(ATTENDANCE_HTML, "Semester Genap 2024/2025", "GENAP-TOKEN"),
        ),
        (
            "/akademik/mhs_kehadiran/content/GENAP-TOKEN",
            ATTENDANCE_HTML.to_owned(),
        ),
        (
            "/akademik/mhs_kehadiran/detail/REDACTED=",
            ATTENDANCE_DETAIL_HTML.to_owned(),
        ),
    ]);
    let detail =
        fetch_attendance_detail(&mut client, "MII212201", Some("genap 2024/2025")).unwrap();
    handle.join().unwrap();
    assert_eq!(detail.meetings.len(), 14);

    let changed = ATTENDANCE_DETAIL_HTML.replace(">Ditambah Admin<", ">Sakit<");
    let err = web::parse_attendance_detail_html(&changed).unwrap_err();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");
}

#[test]
fn exams_parse_both_sections_and_skip_undated_courses() {
    let (mut client, handle) = serve_web_pages(vec![(
        "/akademik/mhs_jadwal_ujian/view",
        EXAMS_HTML.to_owned(),
    )]);
    let exams = fetch_exams(&mut client, None).unwrap();
    handle.join().unwrap();
    // 3 dated rows per section; the undated practicum row is skipped.
    assert_eq!(exams.len(), 6);
    assert_eq!(
        exams[0],
        ExamEntry {
            course_code: "MII212201".to_owned(),
            course_name: "Analisis Algoritma dan Kompleksitas".to_owned(),
            class: "KOMB".to_owned(),
            kind: ExamKind::Midterm,
            date: "2024-10-02".to_owned(),
            time: "07:30-09:30".to_owned(),
            room: "S1.105".to_owned(),
            seat: Some("10".to_owned()),
        }
    );
    assert_eq!(exams[3].kind, ExamKind::Final);
    assert_eq!(exams[3].date, "2024-12-04");
    assert!(exams.iter().all(|exam| exam.course_code != "MII212603"));

    let changed = EXAMS_HTML.replace("2 Oktober 2024", "2 October 2024");
    let err = web::parse_exams_html(&changed).unwrap_err();
    assert!(matches!(err, Error::Upstream(_)), "got {err:?}");
    for (from, to) in [
        ("Jadwal Ujian", "Ujian"),
        ("Jadwal Ujian Akhir Semester", "Jadwal UAS"),
    ] {
        let changed = EXAMS_HTML.replace(from, to);
        let err = web::parse_exams_html(&changed).unwrap_err();
        assert!(matches!(err, Error::Upstream(_)), "{to}: got {err:?}");
    }
}
