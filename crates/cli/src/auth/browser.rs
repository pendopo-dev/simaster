//! Cookie-carrying HTTP client for the UGM sign-in flows.

use std::collections::{BTreeMap, HashMap};

use scraper::{Html, Selector};
use url::{Url, form_urlencoded};

use crate::Error;

pub(super) const CREDENTIALS_REJECTED: &str =
    "UGM CAS returned the sign-in page; check the username and password";

/// Talks to one UGM service (`home`) and the CAS server, and refuses to follow
/// redirects anywhere else.
pub(super) struct Browser {
    http: ureq::Agent,
    pub(super) jar: CookieJar,
    pub(super) home: Url,
    pub(super) cas: Url,
}

#[derive(Default)]
pub(super) struct CookieJar(HashMap<String, BTreeMap<String, String>>);

impl CookieJar {
    pub(super) fn store(&mut self, host: &str, name: &str, value: &str) {
        let host_cookies = self.0.entry(host.to_ascii_lowercase()).or_default();
        if value.is_empty() {
            host_cookies.remove(name);
        } else {
            host_cookies.insert(name.to_owned(), value.to_owned());
        }
    }

    pub(super) fn store_set_cookie(&mut self, host: &str, header: &str) {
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

    pub(super) fn get(&self, host: &str, name: &str) -> Option<&str> {
        self.0
            .get(&host.to_ascii_lowercase())
            .and_then(|cookies| cookies.get(name))
            .map(String::as_str)
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

pub(super) struct Page {
    pub(super) url: Url,
    pub(super) status: u16,
    pub(super) location: Option<String>,
    pub(super) content_type: Option<String>,
    pub(super) body: Vec<u8>,
}

impl Page {
    pub(super) fn is_redirect(&self) -> bool {
        matches!(self.status, 301..=303)
    }

    pub(super) fn text(&self) -> Result<String, Error> {
        String::from_utf8(self.body.clone()).map_err(|_| Error::Network)
    }
}

impl Browser {
    pub(super) fn new(home: Url, cas: Url) -> Self {
        Self {
            http: crate::http_client(),
            jar: CookieJar::default(),
            home,
            cas,
        }
    }

    pub(super) fn get(&mut self, url: Url) -> Result<Page, Error> {
        let response = self.send_get(url, true)?;
        self.follow(response)
    }

    /// Post credentials to the CAS sign-in form in `form`, without following the response.
    pub(super) fn submit_cas_form(
        &mut self,
        form: &Page,
        username: &str,
        password: &str,
    ) -> Result<Page, Error> {
        if form.url.origin() != self.cas.origin() || form.url.path() != "/cas/login" {
            return Err(Error::BrowserRequired);
        }
        let ticket = hidden(&form.text()?, "lt").ok_or(Error::BrowserRequired)?;
        self.send_form(
            form.url.clone(),
            &[
                ("username", username),
                ("password", password),
                ("lt", ticket.as_str()),
                ("_eventId", "submit"),
                ("submit", "LOGIN"),
            ],
            true,
        )
    }

    pub(super) fn send_get(&mut self, url: Url, for_login: bool) -> Result<Page, Error> {
        let host = host_of(&url)?.to_owned();
        let mut request = self.http.get(url.as_str());
        if let Some(header) = self.jar.header(&host) {
            request = request.header("Cookie", &header);
        }
        let response = request.call().map_err(|_| Error::Network)?;
        self.finish_response(url, &host, response, for_login)
    }

    pub(super) fn send_form(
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
        if !for_login {
            // Portal pages submit their forms over XHR and answer with JSON.
            request = request.header("X-Requested-With", "XMLHttpRequest");
        }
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

    pub(super) fn follow(&mut self, response: Page) -> Result<Page, Error> {
        self.follow_for(response, true)
    }

    /// Resolve where a redirect points, allowing only `home` and CAS.
    pub(super) fn redirect_target(&self, response: &Page, for_login: bool) -> Result<Url, Error> {
        let location = response
            .location
            .as_deref()
            .ok_or(Error::Upstream("missing redirect location"))?;
        let mut url = response
            .url
            .join(location)
            .map_err(|_| Error::Upstream("invalid redirect location"))?;
        let refused = || {
            if for_login {
                Error::BrowserRequired
            } else {
                Error::Expired
            }
        };
        if url.scheme() == "http"
            && self.home.scheme() == "https"
            && url.host_str() == self.home.host_str()
        {
            url.set_scheme("https").map_err(|()| refused())?;
        }
        if ![self.home.origin(), self.cas.origin()].contains(&url.origin())
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(refused());
        }
        Ok(url)
    }

    pub(super) fn follow_for(
        &mut self,
        mut response: Page,
        for_login: bool,
    ) -> Result<Page, Error> {
        for _ in 0..8 {
            if !response.is_redirect() {
                return Ok(response);
            }
            let url = self.redirect_target(&response, for_login)?;
            response = self.send_get(url, for_login)?;
        }
        Err(if for_login {
            Error::BrowserRequired
        } else {
            Error::Upstream("too many redirects from SIMASTER web")
        })
    }
}

pub(super) fn host_of(url: &Url) -> Result<&str, Error> {
    url.host_str()
        .ok_or(Error::Upstream("invalid portal origin"))
}

pub(super) fn hidden(html: &str, name: &str) -> Option<String> {
    let selector = Selector::parse(&format!("input[type=hidden][name={name}]")).ok()?;
    Some(
        Html::parse_document(html)
            .select(&selector)
            .next()?
            .attr("value")?
            .to_owned(),
    )
}
