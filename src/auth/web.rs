//! SIMASTER web sessions.

use std::collections::{BTreeMap, HashMap};

use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use url::{Url, form_urlencoded};

use super::{store::SecretStore, unix_time};
use crate::Error;

const PORTAL: &str = "https://simaster.ugm.ac.id";
const CAS: &str = "https://sso.ugm.ac.id";
const SIGNIN: &str = "/ugmfw/signin_simaster/signin_proses";
const CAPTCHA: &str = "/ugmfw/signin_simaster/captchasound_verification";
const DASHBOARD: &str = "/beranda/beranda/view";
const COOKIE: &str = "simaster-ugm_sess";
const CAPTCHA_ASSET: &str = "/ugmfw/signin_simaster/captcha_sound/";
/// Fresh challenges per login, from the prior-art client.
const MAX_CAPTCHA_ATTEMPTS: u8 = 5;

pub struct Challenge {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    /// True when the previous answer in this login was rejected and this is
    /// a re-presented challenge.
    pub rejected: bool,
}

pub struct Web {
    http: ureq::Agent,
    jar: CookieJar,
    portal: Url,
    cas: Url,
    store: SecretStore,
}

#[derive(Default)]
struct CookieJar(HashMap<String, BTreeMap<String, String>>);

impl CookieJar {
    fn store(&mut self, host: &str, name: &str, value: &str) {
        let host_cookies = self.0.entry(host.to_ascii_lowercase()).or_default();
        if value.is_empty() {
            host_cookies.remove(name);
        } else {
            host_cookies.insert(name.to_owned(), value.to_owned());
        }
    }

    fn store_set_cookie(&mut self, host: &str, header: &str) {
        let Some(pair) = header.split(';').next() else {
            return;
        };
        let Some((name, value)) = pair.split_once('=') else {
            return;
        };
        let name = name.trim();
        let value = value.trim();
        if !name.is_empty() {
            self.store(host, name, value);
        }
    }

    fn header(&self, host: &str) -> Option<String> {
        let cookies = self.0.get(&host.to_ascii_lowercase())?;
        if cookies.is_empty() {
            return None;
        }
        Some(
            cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    fn get(&self, host: &str, name: &str) -> Option<&str> {
        self.0
            .get(&host.to_ascii_lowercase())
            .and_then(|cookies| cookies.get(name))
            .map(String::as_str)
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

struct Page {
    url: Url,
    status: u16,
    location: Option<String>,
    content_type: Option<String>,
    body: Vec<u8>,
}

impl Page {
    fn text(&self) -> Result<String, Error> {
        String::from_utf8(self.body.clone()).map_err(|_| Error::Network)
    }
}

#[derive(Serialize, Deserialize)]
struct Session {
    username: String,
    cookie: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LoginResult {
    Boolean(bool),
    Number(u8),
}

#[derive(Deserialize)]
struct DirectLogin {
    #[serde(rename = "isLogin")]
    accepted: LoginResult,
}

impl Web {
    pub fn open() -> Result<Self, Error> {
        let store = SecretStore::open("web")?;
        Self::new(PORTAL, CAS, store)
    }

    /// Construct a `Web` client backed by an in-memory session cookie, without
    /// reading or writing local session files on disk.
    pub fn with_cookie(
        username: impl Into<String>,
        cookie: impl Into<String>,
    ) -> Result<Self, Error> {
        let session = Session {
            username: username.into(),
            cookie: cookie.into(),
        };
        let bytes = serde_json::to_vec(&session).map_err(|_| Error::Storage)?;
        Self::new(PORTAL, CAS, SecretStore::memory(bytes))
    }

    pub(crate) fn new(portal: &str, cas: &str, store: SecretStore) -> Result<Self, Error> {
        Ok(Self {
            http: crate::http_client(),
            jar: CookieJar::default(),
            portal: Url::parse(portal).map_err(|_| Error::Upstream("invalid portal origin"))?,
            cas: Url::parse(cas).map_err(|_| Error::Upstream("invalid CAS origin"))?,
            store,
        })
    }

    fn stored(&self) -> Result<Option<Session>, Error> {
        match self.store.get()? {
            Some(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| Error::Storage),
            None => Ok(None),
        }
    }

    /// Read local session metadata without contacting the portal.
    pub fn status(&self) -> Result<Option<String>, Error> {
        Ok(self.stored()?.map(|session| session.username))
    }

    /// Fetch an authenticated portal HTML page using the stored session cookie.
    pub(crate) fn get_html(&mut self, path: &str) -> Result<String, Error> {
        let session = self.stored()?.ok_or(Error::Required)?;
        let host = host_of(&self.portal)?;
        self.jar.store(host, COOKIE, &session.cookie);
        let url = self
            .portal
            .join(path)
            .map_err(|_| Error::Upstream("invalid portal path"))?;
        let response = self.send_get(url, false)?;
        let response = self.follow_for(response, false)?;
        if response.url.origin() != self.portal.origin() {
            return Err(Error::Expired);
        }
        let final_path = response.url.path().to_ascii_lowercase();
        if final_path.contains("login")
            || final_path.contains("signin")
            || final_path.contains("captcha")
            || final_path == "/"
            || final_path == "/beranda"
        {
            return Err(Error::Expired);
        }
        match response.status {
            200 => {
                let html = response.text()?;
                let lower = html.to_ascii_lowercase();
                if lower.contains("captchasound_verification")
                    || lower.contains("/cas/login")
                    || lower.contains("signin_simaster")
                {
                    return Err(Error::Expired);
                }
                Ok(html)
            }
            status => Err(crate::from_http_status(
                status,
                "unexpected status from SIMASTER web",
            )),
        }
    }

    pub fn logout(&mut self) -> Result<bool, Error> {
        self.jar.clear();
        self.store.delete()
    }

    /// Check the saved session before collecting credentials.
    pub fn reuse(&mut self, username: Option<&str>) -> Result<Option<String>, Error> {
        let Some(session) = self.stored()? else {
            return Ok(None);
        };
        if username.is_some_and(|username| username != session.username) {
            return Ok(None);
        }
        let host = host_of(&self.portal)?;
        self.jar.store(host, COOKIE, &session.cookie);
        if self.dashboard()? {
            return Ok(Some(session.username));
        }
        self.logout()?;
        Ok(None)
    }

    pub fn login(
        &mut self,
        username: &str,
        password: &str,
        answer: impl FnMut(Challenge) -> Result<String, Error>,
    ) -> Result<(), Error> {
        self.jar.clear();
        let url = self
            .portal
            .join("/services/simaster/service_login")
            .unwrap();
        let credentials = [("aId", ""), ("username", username), ("password", password)];
        let direct = self.send_form(url, &credentials, true)?;
        let accepted = if direct.status == 200 {
            serde_json::from_slice::<DirectLogin>(&direct.body).is_ok_and(|result| {
                matches!(
                    result.accepted,
                    LoginResult::Boolean(true) | LoginResult::Number(1)
                )
            })
        } else {
            false
        };
        if !accepted {
            self.cas_login(username, password, answer)?;
        }
        if !self.dashboard()? {
            return Err(Error::Failed("SIMASTER did not establish a web session"));
        }
        let session = Session {
            username: username.to_owned(),
            cookie: self
                .cookie()
                .ok_or(Error::Upstream("missing SIMASTER session cookie"))?,
        };
        let bytes = serde_json::to_vec(&session).map_err(|_| Error::Storage)?;
        self.store.set(&bytes)
    }

    fn cas_login(
        &mut self,
        username: &str,
        password: &str,
        answer: impl FnMut(Challenge) -> Result<String, Error>,
    ) -> Result<(), Error> {
        let form = self.get(self.portal.join(SIGNIN).unwrap())?;
        if form.url.origin() != self.cas.origin() || form.url.path() != "/cas/login" {
            return Err(Error::BrowserRequired);
        }
        let html = form.text()?;
        let ticket = hidden(&html, "lt").ok_or(Error::BrowserRequired)?;
        let response = self.send_form(
            form.url,
            &[
                ("username", username),
                ("password", password),
                ("lt", ticket.as_str()),
                ("_eventId", "submit"),
                ("submit", "LOGIN"),
            ],
            true,
        )?;
        let page = self.follow(response)?;
        if page.url.origin() != self.portal.origin() {
            // CAS re-renders its sign-in form when it rejects the credentials.
            return Err(match page.url.path() {
                "/cas/login" => Error::Failed(
                    "UGM CAS returned the sign-in page; check the username and password",
                ),
                _ => Error::BrowserRequired,
            });
        }
        match page.url.path() {
            CAPTCHA => self.complete_challenge(page, answer),
            _ => Ok(()),
        }
    }

    fn complete_challenge(
        &mut self,
        mut page: Page,
        mut answer: impl FnMut(Challenge) -> Result<String, Error>,
    ) -> Result<(), Error> {
        for attempt in 1..=MAX_CAPTCHA_ATTEMPTS {
            let html = page.text()?;
            let token = hidden(&html, "simasterUGM_token").ok_or(Error::BrowserRequired)?;
            let mut asset = self.portal.join(CAPTCHA_ASSET).unwrap();
            asset.set_query(Some(&format!("_={}", unix_time().as_nanos())));
            let response = self.send_get(asset, true)?;
            if response.status != 200 {
                return Err(Error::BrowserRequired);
            }
            let extension = match response
                .content_type
                .as_deref()
                .and_then(|value| value.split(';').next())
            {
                Some("audio/mpeg") => ".mp3",
                Some("audio/wav" | "audio/x-wav") => ".wav",
                Some("image/png") => ".png",
                Some("image/jpeg") => ".jpg",
                _ => return Err(Error::BrowserRequired),
            };
            let answer = answer(Challenge {
                bytes: response.body,
                extension,
                rejected: attempt > 1,
            })?;
            let response = self.send_form(
                self.portal.join(CAPTCHA).unwrap(),
                &[
                    ("simasterUGM_token", token.as_str()),
                    ("captcha", answer.trim()),
                ],
                true,
            )?;
            let next = self.follow(response)?;
            match next.url.path() {
                // A rejected answer re-presents the challenge with a fresh token.
                CAPTCHA => page = next,
                path if path.contains("login") || path.contains("signin") => {
                    return Err(Error::Failed(
                        "SIMASTER lost the login session during CAPTCHA verification",
                    ));
                }
                _ => return Ok(()),
            }
        }
        Err(Error::Failed("SIMASTER did not accept the CAPTCHA answer"))
    }

    fn dashboard(&mut self) -> Result<bool, Error> {
        let response = self.get(self.portal.join(DASHBOARD).unwrap())?;
        Ok(response.status == 200
            && response.url.path() == DASHBOARD
            && response.url.origin() == self.portal.origin()
            && self.cookie().is_some())
    }

    fn cookie(&self) -> Option<String> {
        let host = self.portal.host_str()?;
        self.jar
            .get(host, COOKIE)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }

    fn get(&mut self, url: Url) -> Result<Page, Error> {
        let response = self.send_get(url, true)?;
        self.follow(response)
    }

    fn send_get(&mut self, url: Url, for_login: bool) -> Result<Page, Error> {
        let host = host_of(&url)?.to_owned();
        let mut request = self.http.get(url.as_str());
        if let Some(header) = self.jar.header(&host) {
            request = request.header("Cookie", &header);
        }
        let response = request.call().map_err(|_| Error::Network)?;
        self.finish_response(url, &host, response, for_login)
    }

    fn send_form(
        &mut self,
        url: Url,
        fields: &[(&str, &str)],
        for_login: bool,
    ) -> Result<Page, Error> {
        let host = host_of(&url)?.to_owned();
        let encoded: String = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        let mut request = self
            .http
            .post(url.as_str())
            .header("Content-Type", "application/x-www-form-urlencoded");
        if let Some(header) = self.jar.header(&host) {
            request = request.header("Cookie", &header);
        }
        let response = request
            .send(encoded.as_bytes())
            .map_err(|_| Error::Network)?;
        self.finish_response(url, &host, response, for_login)
    }

    fn finish_response(
        &mut self,
        url: Url,
        host: &str,
        mut response: ureq::http::Response<ureq::Body>,
        for_login: bool,
    ) -> Result<Page, Error> {
        let status = response.status().as_u16();
        match status {
            429 => return Err(Error::RateLimited),
            403 => {
                return Err(if for_login {
                    Error::BrowserRequired
                } else {
                    Error::PermissionDenied
                });
            }
            code if code >= 500 => {
                return Err(Error::Upstream(if for_login {
                    "login service returned a server error"
                } else {
                    "SIMASTER web returned a server error"
                }));
            }
            _ => {}
        }
        for value in response.headers().get_all("set-cookie") {
            if let Ok(header) = value.to_str() {
                self.jar.store_set_cookie(host, header);
            }
        }
        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response
            .body_mut()
            .read_to_vec()
            .map_err(|_| Error::Network)?;
        Ok(Page {
            url,
            status,
            location,
            content_type,
            body,
        })
    }

    fn follow(&mut self, response: Page) -> Result<Page, Error> {
        self.follow_for(response, true)
    }

    fn follow_for(&mut self, mut response: Page, for_login: bool) -> Result<Page, Error> {
        for _ in 0..8 {
            if !matches!(response.status, 301..=303) {
                return Ok(response);
            }
            let location = response
                .location
                .as_deref()
                .ok_or(Error::Upstream("missing redirect location"))?;
            let mut url = response
                .url
                .join(location)
                .map_err(|_| Error::Upstream("invalid redirect location"))?;
            if url.scheme() == "http"
                && self.portal.scheme() == "https"
                && url.host_str() == self.portal.host_str()
            {
                url.set_scheme("https").map_err(|_| {
                    if for_login {
                        Error::BrowserRequired
                    } else {
                        Error::Expired
                    }
                })?;
            }
            if ![self.portal.origin(), self.cas.origin()].contains(&url.origin())
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err(if for_login {
                    Error::BrowserRequired
                } else {
                    Error::Expired
                });
            }
            response = self.send_get(url, for_login)?;
        }
        Err(if for_login {
            Error::BrowserRequired
        } else {
            Error::Upstream("too many redirects from SIMASTER web")
        })
    }
}

fn host_of(url: &Url) -> Result<&str, Error> {
    url.host_str()
        .ok_or(Error::Upstream("invalid portal origin"))
}

fn hidden(html: &str, name: &str) -> Option<String> {
    let selector = Selector::parse(&format!("input[type=hidden][name={name}]")).ok()?;
    Some(
        Html::parse_document(html)
            .select(&selector)
            .next()?
            .attr("value")?
            .to_owned(),
    )
}

#[cfg(test)]
mod tests;
