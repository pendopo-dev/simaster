//! Contract tests against a local mock server and synthetic fixtures.

use std::{collections::HashMap, thread};

use jiff::civil::date;
use tiny_http::{Header, Method, Response, Server};

use super::{
    checkpoint::{
        ActiveSession, CheckInOutcome, CheckInTarget, Checkpoint, LocationsConfig, SessionStatus,
        validate_username,
    },
    *,
};
use crate::auth::oauth::{AccessToken, Client, sign_in_at};

const LANDING: &str = include_str!("../../tests/fixtures/mock-kkn-landing.html");
const PROGRAM_LIST: &str = include_str!("../../tests/fixtures/mock-kkn-program-list.html");
const PROGRAM_DATA: &str = include_str!("../../tests/fixtures/mock-kkn-program-data.json");
const PROGRAM: &str = include_str!("../../tests/fixtures/mock-kkn-program.html");
const ENTRY_FORM: &str = include_str!("../../tests/fixtures/mock-kkn-entry-form.html");
const ACTIVITY_FORM: &str = include_str!("../../tests/fixtures/mock-kkn-activity-form.html");
const SAVED: &str = r#"{"status":"success","msg":"Tersimpan"}"#;
const PROGRAM_PATH: &str = "/kkn/kkn/logbook_program_rpp/MOCK/101";
const HERE: Coordinates = Coordinates {
    latitude: -7.931,
    longitude: 110.272,
};

struct Exchange {
    method: Method,
    url: &'static str,
    status: u16,
    header: Option<(&'static str, String)>,
    body: &'static str,
}

struct Received {
    form: Vec<(String, String)>,
    headers: HashMap<String, String>,
}

fn get(url: &'static str, body: &'static str) -> Exchange {
    Exchange {
        method: Method::Get,
        url,
        status: 200,
        header: None,
        body,
    }
}

fn post(url: &'static str, body: &'static str) -> Exchange {
    Exchange {
        method: Method::Post,
        ..get(url, body)
    }
}

/// Answer the exchanges in order, asserting each request line.
fn serve(server: Server, exchanges: Vec<Exchange>) -> thread::JoinHandle<Vec<Received>> {
    thread::spawn(move || {
        let answer = |exchange: Exchange| {
            let mut request = server
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
                .unwrap_or_else(|| panic!("no request for {}", exchange.url));
            assert_eq!(
                (request.method(), request.url()),
                (&exchange.method, exchange.url)
            );
            let mut body = Vec::new();
            request.as_reader().read_to_end(&mut body).unwrap();
            let received = Received {
                form: url::form_urlencoded::parse(&body).into_owned().collect(),
                headers: request
                    .headers()
                    .iter()
                    .map(|header| {
                        (
                            header.field.to_string().to_lowercase(),
                            header.value.to_string(),
                        )
                    })
                    .collect(),
            };
            let mut response =
                Response::from_string(exchange.body).with_status_code(exchange.status);
            if let Some((name, value)) = exchange.header {
                response.add_header(Header::from_bytes(name, value).unwrap());
            }
            request.respond(response).unwrap();
            received
        };
        exchanges.into_iter().map(answer).collect()
    })
}

fn server() -> (Server, String) {
    let server = Server::http(("127.0.0.1", 0)).unwrap();
    let origin = format!("http://{}", server.server_addr());
    (server, origin)
}

/// Serve the program list, then `rest`.
fn portal(rest: Vec<Exchange>) -> (Web, thread::JoinHandle<Vec<Received>>) {
    let (server, origin) = server();
    let mut exchanges = vec![
        get("/kkn/kkn", LANDING),
        Exchange {
            header: Some((
                "Set-Cookie",
                "simasterUGM_cookie=mock-csrf-1; Path=/".to_owned(),
            )),
            ..get("/kkn/kkn/logbook_program/MOCK", PROGRAM_LIST)
        },
        post("/kkn/kkn/logbook_program_data/MOCK/1", PROGRAM_DATA),
    ];
    exchanges.extend(rest);
    let store = crate::auth::store::SecretStore::memory(
        br#"{"username":"mock-student","cookie":"mock-cookie"}"#.to_vec(),
    );
    (
        Web::new(&origin, &origin, store).unwrap(),
        serve(server, exchanges),
    )
}

fn values<'a>(received: &'a Received, name: &str) -> Vec<&'a str> {
    received
        .form
        .iter()
        .filter(|(field, _)| field == name)
        .map(|(_, value)| value.as_str())
        .collect()
}

#[test]
fn logbook_reads_programs_entries_and_assisted_activities() {
    let (mut web, handle) = portal(vec![get(PROGRAM_PATH, PROGRAM)]);
    let logbook = logbook(&mut web).unwrap();
    let received = handle.join().unwrap();
    assert_eq!(values(&received[2], "simasterUGM_token"), ["mock-csrf-1"]);
    assert_eq!(received[2].headers["x-requested-with"], "XMLHttpRequest");
    // The listing rotates the CSRF cookie.
    assert!(received[3].headers["cookie"].contains("simasterUGM_cookie=mock-csrf-2"));

    assert_eq!(logbook.programs.len(), 2);
    assert!(logbook.programs[1].entries.is_empty());
    let entries = &logbook.programs[0].entries;
    assert_eq!(entries.len(), 2);
    assert!(entries[1].activities[0].date.is_none());
    assert_eq!(entries[0].date.as_deref(), Some("2026-07-02"));
    assert!(entries[0].editable);
    assert!(!entries[1].editable);

    let value = serde_json::to_value(&entries[0].activities).unwrap();
    assert_eq!(
        value[0],
        serde_json::json!({
            "ref": "1.1.1", "title": "Rapat (tim peta)", "date": "2026-07-02",
            "time": "07:00-08:30", "duration_minutes": 90, "status": "Sudah Presensi",
            "attended": true, "attendable": false, "editable": false,
        })
    );
    assert_eq!(value[1]["title"], "Wawancara Warga");
    assert_eq!(value[1]["duration_minutes"], 90);
    assert_eq!(value[1]["attendable"], true);
    assert_eq!(value[1]["editable"], true);

    let assisted = &logbook.assisted[0];
    assert_eq!(assisted.coordinator, "Mahasiswa Dua");
    assert_eq!(assisted.activities[0].r#ref.to_string(), "a1.1");
    assert_eq!(assisted.activities[0].status, "Persetujuan DPL");

    let hours = logbook.hours();
    assert_eq!(hours.own.attended_minutes, 90);
    assert_eq!(hours.own.unattended_minutes, 210);
    assert_eq!(hours.assisted.unattended_minutes, 120);
}

#[test]
fn attend_posts_the_exact_location_and_skips_recorded_and_future_activities() {
    let (mut web, handle) = portal(vec![
        get(PROGRAM_PATH, PROGRAM),
        post("/kkn/kkn/logbook_kegiatan_presensi", SAVED),
    ]);
    let logbook = logbook(&mut web).unwrap();
    let now = date(2026, 7, 4).at(12, 0, 0, 0);

    let refs =
        |refs: &[&str]| Selection::Refs(refs.iter().map(|raw| raw.parse().unwrap()).collect());
    assert!(matches!(
        select(&logbook, &refs(&["1.1.3"]), now),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        select(&logbook, &refs(&["a1.1"]), now),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        select(&logbook, &refs(&["1.9.1"]), now),
        Err(Error::NotFound(_))
    ));
    let named = select(&logbook, &refs(&["1.1.1", "1.1.2", "1.1.2"]), now).unwrap();
    assert_eq!(named.already_attended.len(), 1);
    assert_eq!(named.unattended.len(), 1);
    assert!(
        select(&logbook, &Selection::Today, now)
            .unwrap()
            .unattended
            .is_empty()
    );
    let selected = select(&logbook, &Selection::Due, now).unwrap();
    assert_eq!(selected.unscheduled[0].title, "Pameran (jadwal menyusul)");
    let due = selected.unattended;
    assert_eq!(due.len(), 1);

    attend(&mut web, &due[0], HERE).unwrap();
    let received = handle.join().unwrap();
    let expected = [
        ("timelineId", "11"),
        ("rppJenisProgram", "22"),
        ("rppMhsId", "33"),
        ("kegiatanMhsId", "44"),
        ("programMhsId", "55"),
        ("agreement", "1"),
        ("latitude", "-7.931"),
        ("longtitude", "110.272"),
        ("simasterUGM_token", "mock-csrf-2"),
    ];
    let sent: Vec<_> = received[4]
        .form
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(sent, expected);
}

#[test]
fn entry_edit_keeps_untouched_fields_and_resolves_members_by_nim() {
    let (mut web, handle) = portal(vec![
        get(PROGRAM_PATH, PROGRAM),
        get("/kkn/kkn/logbook_program_ubah/MOCK/201", ENTRY_FORM),
        post("/kkn/kkn/logbook_program_simpan/MOCK", SAVED),
    ]);
    let input = EntryInput {
        title: Some("Survei Ulang".to_owned()),
        members: Some(vec!["26/000002/PA/00002".to_owned()]),
        ..EntryInput::default()
    };
    let draft = draft_entry(&mut web, "1.1".parse().unwrap(), &input).unwrap();
    let changes = serde_json::to_value(draft.changes()).unwrap();
    assert_eq!(
        changes,
        serde_json::json!([
            {"field": "title", "previous": "Survei Lapangan", "value": "Survei Ulang"},
            {"field": "members", "previous": "26/000001/PA/00001", "value": "26/000002/PA/00002"},
        ])
    );
    submit(&mut web, &draft).unwrap();
    let received = handle.join().unwrap();
    let sent = &received[5];
    assert_eq!(values(sent, "dParam[id]"), ["201"]);
    assert_eq!(values(sent, "dParam[judul]"), ["Survei Ulang"]);
    assert_eq!(values(sent, "dParam[pelaksanaan]"), ["2026-07-02"]);
    assert_eq!(values(sent, "dParam[anggotaUnit][]"), ["m2"]);
    assert!(values(sent, "simpan").is_empty());
}

#[test]
fn entry_add_uses_the_add_form_and_reports_a_rejection() {
    let (mut web, handle) = portal(vec![
        get(PROGRAM_PATH, PROGRAM),
        get("/kkn/kkn/logbook_program_tambah/MOCK/101", ENTRY_FORM),
        post(
            "/kkn/kkn/logbook_program_simpan/MOCK",
            r#"{"status":"error","msg":"Tanggal di luar periode"}"#,
        ),
    ]);
    let input = EntryInput {
        title: Some("Baru".to_owned()),
        date: Some(date(2026, 7, 5)),
        location: Some(HERE),
        members: None,
    };
    let draft = draft_entry(&mut web, "1".parse().unwrap(), &input).unwrap();
    let error = submit(&mut web, &draft).unwrap_err();
    assert!(matches!(error, Error::Rejected(reason) if reason == "Tanggal di luar periode"));
    let received = handle.join().unwrap();
    assert_eq!(values(&received[5], "dParam[lokasi]"), ["-7.931, 110.272"]);
}

#[test]
fn activity_edit_recomputes_participant_hours_and_keeps_every_funding_source() {
    let (mut web, handle) = portal(vec![
        get(PROGRAM_PATH, PROGRAM),
        get("/kkn/kkn/logbook_kegiatan_ubah/MOCK/302", ACTIVITY_FORM),
        post("/kkn/kkn/logbook_kegiatan_simpan/MOCK", "<html>?</html>"),
    ]);
    let target = ActivityTarget::Existing {
        entry: "1.1".parse().unwrap(),
        activity: 2,
    };
    let input = ActivityInput {
        participants: Some(20),
        ..ActivityInput::default()
    };
    let draft = draft_activity(&mut web, target, &input).unwrap();
    // SIMASTER answered without confirming, so the write must not look successful.
    assert!(matches!(submit(&mut web, &draft), Err(Error::Upstream(_))));
    let received = handle.join().unwrap();
    let sent = &received[5];
    assert_eq!(values(sent, "dParam[jumPeserta]"), ["20"]);
    assert_eq!(values(sent, "dParam[jok]"), ["600000"]);
    assert_eq!(values(sent, "dParam[sumberDanaMulti][]"), ["2", "1"]);
    assert_eq!(values(sent, "dParam[jumDanaMulti][]"), ["50000", "25000"]);
    assert_eq!(values(sent, "dParam[deskripsi]"), ["Wawancara awal"]);
}

#[test]
fn oauth_signs_in_through_cas_and_consent() {
    let (issuer, issuer_origin) = server();
    let (cas, cas_origin) = server();
    let client = Client {
        id: "mock-client".to_owned(),
        secret: "mock-secret".to_owned(),
        redirect_uri: "mock.app://oauth2".to_owned(),
    };
    let location = |url: String| Some(("Location", url));
    // Only the paths matter here, so requests are matched without their query.
    let issuer_thread = thread::spawn(move || {
        let steps = [
            (302, location(format!("{cas_origin}/cas/login")), ""),
            (
                200,
                None,
                r#"<form><input type="hidden" name="csrf_token" value="mock-consent"></form>"#,
            ),
            (
                302,
                location("mock.app://oauth2?code=mock-code".to_owned()),
                "",
            ),
            (200, None, r#"{"access_token":"mock-token"}"#),
        ];
        steps.map(|(status, header, body)| {
            let mut request = issuer.recv().unwrap();
            let path = request.url().split('?').next().unwrap().to_owned();
            let mut form = String::new();
            request.as_reader().read_to_string(&mut form).unwrap();
            let mut response = Response::from_string(body).with_status_code(status);
            if let Some((name, value)) = header {
                response.add_header(Header::from_bytes(name, value).unwrap());
            }
            request.respond(response).unwrap();
            (path, form)
        })
    });
    let cas_url = format!("http://{}", cas.server_addr());
    let cas_thread = serve(
        cas,
        vec![
            get(
                "/cas/login",
                r#"<input type="hidden" name="lt" value="mock-lt">"#,
            ),
            Exchange {
                status: 302,
                header: location(format!("{issuer_origin}/oauth/authorize?ticket=ST-mock")),
                ..post("/cas/login", "")
            },
        ],
    );
    let token = sign_in_at(
        &issuer_origin,
        &cas_url,
        &client,
        "mock-student",
        "mock-password",
    )
    .unwrap();
    assert_eq!(token.0, "mock-token");
    let cas_received = cas_thread.join().unwrap();
    assert_eq!(values(&cas_received[1], "password"), ["mock-password"]);
    let steps = issuer_thread.join().unwrap();
    assert_eq!(steps[2].0, "/oauth/authorize");
    assert!(steps[2].1.contains("csrf_token=mock-consent"));
    assert_eq!(steps[3].0, "/oauth/token");
    assert!(steps[3].1.contains("code=mock-code"));
    // UGM ID never sees the password.
    assert!(
        steps
            .iter()
            .all(|(_, form)| !form.contains("mock-password"))
    );
}

#[test]
fn checkpoint_checks_in_multiple_students_and_maps_unknown_checkpoints() {
    let (server, origin) = server();
    let alice_session = "/vnext/v1/checkpoint/get_active_session/alice.mock";
    let bob_session = "/vnext/v1/checkpoint/get_active_session/bob.mock";
    let handle = serve(
        server,
        vec![
            get(alice_session, r#"{"check_point_log_id":null}"#),
            post(
                "/vnext/v1/checkpoint/checkin/alice.mock/123?lat=-7.931&long=110.272",
                "{}",
            ),
            get(
                alice_session,
                r#"{"check_point_log_id":9,"check_point_nama":"Desa Mock","check_point_log_check_in":"2026-07-02 08:00:00"}"#,
            ),
            get(
                bob_session,
                r#"{"check_point_log_id":10,"check_point_nama":"Desa Mock","check_point_log_check_in":"2026-07-02 07:55:00"}"#,
            ),
            Exchange {
                status: 404,
                ..get("/vnext/v1/checkpoint/get_active_session/typo.mock", "")
            },
            Exchange {
                status: 302,
                header: Some(("Location", "https://simaster.ugm.ac.id/notfound".to_owned())),
                ..post(
                    "/vnext/v1/checkpoint/checkin/alice.mock/404?lat=-7.931&long=110.272",
                    "",
                )
            },
        ],
    );
    let service = Checkpoint::at(&origin, AccessToken("mock-token".to_owned())).unwrap();
    assert_eq!(
        service.session_status("alice.mock").unwrap(),
        SessionStatus::NotCheckedIn
    );
    service.check_in("alice.mock", 123, HERE).unwrap();
    assert_eq!(
        service.session_status("alice.mock").unwrap(),
        SessionStatus::CheckedIn(ActiveSession {
            location: Some("Desa Mock".to_owned()),
            checked_in_at: Some("2026-07-02 08:00:00".to_owned()),
        })
    );
    assert_eq!(
        service.session_status("bob.mock").unwrap(),
        SessionStatus::CheckedIn(ActiveSession {
            location: Some("Desa Mock".to_owned()),
            checked_in_at: Some("2026-07-02 07:55:00".to_owned()),
        })
    );
    assert_eq!(
        service.session_status("typo.mock").unwrap(),
        SessionStatus::NotFound
    );
    assert!(matches!(
        service.check_in("alice.mock", 404, HERE),
        Err(Error::NotFound(_))
    ));
    let received = handle.join().unwrap();
    assert_eq!(received[1].headers["authorization"], "Bearer mock-token");
    assert_eq!(received[3].headers["authorization"], "Bearer mock-token");
}

#[test]
fn checkpoint_batch_skips_active_and_continues_past_not_found() {
    let (server, origin) = server();
    let handle = serve(
        server,
        vec![
            get(
                "/vnext/v1/checkpoint/get_active_session/already.mock",
                r#"{"check_point_log_id":1,"check_point_nama":"Desa A","check_point_log_check_in":"2026-07-02 07:00:00"}"#,
            ),
            get(
                "/vnext/v1/checkpoint/get_active_session/missing.mock",
                r#"{"check_point_log_id":null}"#,
            ),
            Exchange {
                status: 302,
                header: Some(("Location", "https://simaster.ugm.ac.id/notfound".to_owned())),
                ..post(
                    "/vnext/v1/checkpoint/checkin/missing.mock/123?lat=-7.931&long=110.272",
                    "",
                )
            },
            get(
                "/vnext/v1/checkpoint/get_active_session/fresh.mock",
                r#"{"check_point_log_id":null}"#,
            ),
            post(
                "/vnext/v1/checkpoint/checkin/fresh.mock/456?lat=-7.95&long=110.3",
                "{}",
            ),
            get(
                "/vnext/v1/checkpoint/get_active_session/fresh.mock",
                r#"{"check_point_log_id":2,"check_point_nama":"Desa B","check_point_log_check_in":"2026-07-02 08:05:00"}"#,
            ),
        ],
    );
    let service = Checkpoint::at(&origin, AccessToken("mock-token".to_owned())).unwrap();
    let targets = vec![
        CheckInTarget {
            username: "already.mock".to_owned(),
            site: Some("desa_a".to_owned()),
            checkpoint: 123,
            location: HERE,
        },
        CheckInTarget {
            username: "missing.mock".to_owned(),
            site: Some("desa_a".to_owned()),
            checkpoint: 123,
            location: HERE,
        },
        CheckInTarget {
            username: "fresh.mock".to_owned(),
            site: Some("desa_b".to_owned()),
            checkpoint: 456,
            location: Coordinates {
                latitude: -7.95,
                longitude: 110.3,
            },
        },
    ];
    let err = service.check_in_all(&targets).unwrap_err();
    assert!(matches!(err.source, Error::NotFound(ref msg) if msg.contains("missing.mock")));
    assert_eq!(err.checked_in, vec!["fresh.mock"]);
    assert_eq!(err.already_checked_in, vec!["already.mock"]);
    handle.join().unwrap();
}

#[test]
fn checkpoint_batch_succeeds_with_warning_when_session_not_visible_yet() {
    let (server, origin) = server();
    let handle = serve(
        server,
        vec![
            get(
                "/vnext/v1/checkpoint/get_active_session/alice.mock",
                r#"{"check_point_log_id":null}"#,
            ),
            post(
                "/vnext/v1/checkpoint/checkin/alice.mock/123?lat=-7.931&long=110.272",
                "{}",
            ),
            get(
                "/vnext/v1/checkpoint/get_active_session/alice.mock",
                r#"{"check_point_log_id":null}"#,
            ),
        ],
    );
    let service = Checkpoint::at(&origin, AccessToken("mock-token".to_owned())).unwrap();
    let batch = service
        .check_in_all(&[CheckInTarget {
            username: "alice.mock".to_owned(),
            site: None,
            checkpoint: 123,
            location: HERE,
        }])
        .unwrap();
    assert_eq!(batch.results.len(), 1);
    assert_eq!(batch.results[0].status, CheckInOutcome::CheckedIn);
    assert_eq!(batch.results[0].session, None);
    assert_eq!(batch.warnings.len(), 1);
    assert!(batch.warnings[0].contains("alice.mock"));
    handle.join().unwrap();
}

#[test]
fn locations_config_resolves_all_users_subsets_and_defaults() {
    let config = LocationsConfig::parse_json(
        r#"{
            "locations": {
                "desa_a": { "checkpoint": 111, "latitude": -7.93, "longitude": 110.27 },
                "desa_b": { "checkpoint": 222, "latitude": -7.95, "longitude": 110.30 }
            },
            "users": {
                "bob.mock": "desa_b",
                "alice.mock": "desa_a"
            },
            "default_location": "desa_a"
        }"#,
    )
    .unwrap();
    assert_eq!(config.usernames().unwrap(), vec!["alice.mock", "bob.mock"]);

    let all = config.resolve(&config.usernames().unwrap()).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].username, "alice.mock");
    assert_eq!(all[0].site.as_deref(), Some("desa_a"));
    assert_eq!(all[0].checkpoint, 111);
    assert_eq!(all[1].username, "bob.mock");
    assert_eq!(all[1].site.as_deref(), Some("desa_b"));
    assert_eq!(all[1].checkpoint, 222);

    let subset = config
        .resolve(&["bob.mock".to_owned(), "dave.mock".to_owned()])
        .unwrap();
    assert_eq!(subset.len(), 2);
    assert_eq!(subset[0].username, "bob.mock");
    assert_eq!(subset[0].checkpoint, 222);
    assert_eq!(subset[1].username, "dave.mock");
    assert_eq!(subset[1].site.as_deref(), Some("desa_a"));
    assert_eq!(subset[1].checkpoint, 111);
}

#[test]
fn locations_config_rejects_invalid_and_ambiguous_inputs() {
    for bad in [
        // Unknown field (e.g. legacy qr_value)
        r#"{"locations":{"a":{"qr_value":1,"latitude":-7.9,"longitude":110.2}},"users":{"u":"a"}}"#,
        // Out-of-range latitude
        r#"{"locations":{"a":{"checkpoint":1,"latitude":95.0,"longitude":110.2}},"users":{"u":"a"}}"#,
        // Undefined default_location
        r#"{"locations":{"a":{"checkpoint":1,"latitude":-7.9,"longitude":110.2}},"default_location":"missing"}"#,
        // User mapped to undefined location
        r#"{"locations":{"a":{"checkpoint":1,"latitude":-7.9,"longitude":110.2}},"users":{"u":"missing"}}"#,
        // Invalid username
        r#"{"locations":{"a":{"checkpoint":1,"latitude":-7.9,"longitude":110.2}},"users":{"bad/user":"a"}}"#,
    ] {
        assert!(
            matches!(
                LocationsConfig::parse_json(bad),
                Err(Error::InvalidInput(_))
            ),
            "should reject: {bad}"
        );
    }

    let no_default = LocationsConfig::parse_json(
        r#"{"locations":{"a":{"checkpoint":1,"latitude":-7.9,"longitude":110.2}},"users":{"alice.mock":"a"}}"#,
    )
    .unwrap();
    assert!(matches!(
        no_default.resolve(&["unknown.mock".to_owned()]),
        Err(Error::InvalidInput(_))
    ));

    for bad_user in ["", " ", "alice bob", "alice/bob", "alice?x=1", "alice#1"] {
        assert!(matches!(
            validate_username(bad_user),
            Err(Error::InvalidInput(_))
        ));
    }
}
