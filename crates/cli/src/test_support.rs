//! Shared mock HTTP server and web-client helpers for unit tests.

use std::thread;

use serde_json::json;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::auth::{store::SecretStore, web::Web};

/// Build a [`Web`] client pointed at `origin`, optionally pre-seeded with a session cookie.
pub(crate) fn mock_web(origin: &str, cookie: Option<&str>) -> Web {
    let store = SecretStore::temp();
    if let Some(cookie) = cookie {
        let payload = json!({ "username": "mock-student", "cookie": cookie });
        store.set(&serde_json::to_vec(&payload).unwrap()).unwrap();
    }
    Web::new(origin, origin, store).expect("mock web client should initialize")
}

/// Assert that `request` is a `GET` for `expected_path` carrying `expected_cookie`.
pub(crate) fn assert_web_get(request: &Request, expected_path: &str, expected_cookie: &str) {
    assert_eq!(*request.method(), Method::Get);
    assert_eq!(request.url(), expected_path);
    let cookie = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Cookie"))
        .map(|h| h.value.as_str().to_owned());
    assert_eq!(cookie.as_deref(), Some(expected_cookie));
}

fn spawn_server(handler: impl FnOnce(Server) + Send + 'static) -> (String, thread::JoinHandle<()>) {
    let server = Server::http(("127.0.0.1", 0)).expect("mock server should bind");
    let origin = format!("http://{}", server.server_addr());
    let handle = thread::spawn(move || handler(server));
    (origin, handle)
}

/// Serve a single HTML response after asserting the GET path and session cookie.
pub(crate) fn serve_web_once(
    expected_path: &'static str,
    expected_cookie: &'static str,
    status: u16,
    extra_header: Option<(&'static str, &'static str)>,
    body: &'static str,
) -> (String, thread::JoinHandle<()>) {
    spawn_server(move |server| {
        let request = server.recv().expect("mock server should receive request");
        assert_web_get(&request, expected_path, expected_cookie);
        let mut resp = Response::from_string(body)
            .with_status_code(StatusCode(status))
            .with_header(Header::from_bytes("Content-Type", "text/html").unwrap());
        if let Some((name, val)) = extra_header {
            resp = resp.with_header(Header::from_bytes(name, val).unwrap());
        }
        request.respond(resp).unwrap();
    })
}

/// Serve a `302` redirect from `expected_path` to `/` followed by a `200` login page.
pub(crate) fn serve_expired_redirect(
    expected_path: &'static str,
) -> (String, thread::JoinHandle<()>) {
    spawn_server(move |server| {
        let first = server.recv().expect("first request");
        assert_eq!(first.url(), expected_path);
        first
            .respond(
                Response::from_string("")
                    .with_status_code(StatusCode(302))
                    .with_header(Header::from_bytes("Location", "/").unwrap()),
            )
            .unwrap();
        let second = server.recv().expect("redirect request");
        assert_eq!(second.url(), "/");
        second
            .respond(
                Response::from_string("<html><body>Login</body></html>")
                    .with_status_code(StatusCode(200)),
            )
            .unwrap();
    })
}
