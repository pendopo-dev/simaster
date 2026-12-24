//! SIMASTER web sessions.

use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    browser::{Browser, CREDENTIALS_REJECTED, Page, hidden, host_of},
    store::SecretStore,
    unix_time,
};
use crate::Error;

const PORTAL: &str = "https://simaster.ugm.ac.id";
const CAS: &str = "https://sso.ugm.ac.id";
const SIGNIN: &str = "/ugmfw/signin_simaster/signin_proses";
const CAPTCHA: &str = "/ugmfw/signin_simaster/captchasound_verification";
const DASHBOARD: &str = "/beranda/beranda/view";
const COOKIE: &str = "simaster-ugm_sess";
const CSRF_COOKIE: &str = "simasterUGM_cookie";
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
    browser: Browser,
    store: SecretStore,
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
            browser: Browser::new(
                Url::parse(portal).map_err(|_| Error::Upstream("invalid portal origin"))?,
                Url::parse(cas).map_err(|_| Error::Upstream("invalid CAS origin"))?,
            ),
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
        let url = self.authenticated_url(path)?;
        let response = self.browser.send_get(url, false)?;
        self.portal_body(response)
    }

    /// Post a form to the portal using the stored session cookie. Never retried.
    pub(crate) fn post_form(
        &mut self,
        path: &str,
        fields: &[(&str, &str)],
    ) -> Result<String, Error> {
        let url = self.authenticated_url(path)?;
        let response = self.browser.send_form(url, fields, false)?;
        self.portal_body(response)
    }

    /// The portal's CSRF cookie, set by the page fetched before a form post.
    pub(crate) fn csrf_token(&self) -> Option<String> {
        let host = self.browser.home.host_str()?;
        self.browser.jar.get(host, CSRF_COOKIE).map(str::to_owned)
    }

    pub(crate) fn set_csrf_token(&mut self, token: &str) -> Result<(), Error> {
        let host = host_of(&self.browser.home)?;
        self.browser.jar.store(host, CSRF_COOKIE, token);
        Ok(())
    }

    /// Resolve a portal path or link and load the stored session into the cookie jar.
    fn authenticated_url(&mut self, path: &str) -> Result<Url, Error> {
        let session = self.stored()?.ok_or(Error::Required)?;
        let host = host_of(&self.browser.home)?;
        // Keep a cookie the portal rotated earlier in this run.
        if self.browser.jar.get(host, COOKIE).is_none() {
            self.browser.jar.store(host, COOKIE, &session.cookie);
        }
        let url = self
            .browser
            .home
            .join(path)
            .map_err(|_| Error::Upstream("invalid portal path"))?;
        if url.origin() != self.browser.home.origin() {
            return Err(Error::Upstream("portal link points to another site"));
        }
        Ok(url)
    }

    /// Follow redirects and return the body, detecting an expired session.
    fn portal_body(&mut self, response: Page) -> Result<String, Error> {
        let response = self.browser.follow_for(response, false)?;
        if response.url.origin() != self.browser.home.origin() {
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
        self.browser.jar.clear();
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
        let host = host_of(&self.browser.home)?;
        self.browser.jar.store(host, COOKIE, &session.cookie);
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
        self.browser.jar.clear();
        let url = self
            .browser
            .home
            .join("/services/simaster/service_login")
            .unwrap();
        let credentials = [("aId", ""), ("username", username), ("password", password)];
        let direct = self.browser.send_form(url, &credentials, true)?;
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
        let form = self.browser.get(self.browser.home.join(SIGNIN).unwrap())?;
        let response = self.browser.submit_cas_form(&form, username, password)?;
        let page = self.browser.follow(response)?;
        if page.url.origin() != self.browser.home.origin() {
            // CAS re-renders its sign-in form when it rejects the credentials.
            return Err(match page.url.path() {
                "/cas/login" => Error::Failed(CREDENTIALS_REJECTED),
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
            let mut asset = self.browser.home.join(CAPTCHA_ASSET).unwrap();
            asset.set_query(Some(&format!("_={}", unix_time().as_nanos())));
            let response = self.browser.send_get(asset, true)?;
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
            let response = self.browser.send_form(
                self.browser.home.join(CAPTCHA).unwrap(),
                &[
                    ("simasterUGM_token", token.as_str()),
                    ("captcha", answer.trim()),
                ],
                true,
            )?;
            let next = self.browser.follow(response)?;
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
        let response = self
            .browser
            .get(self.browser.home.join(DASHBOARD).unwrap())?;
        Ok(response.status == 200
            && response.url.path() == DASHBOARD
            && response.url.origin() == self.browser.home.origin()
            && self.cookie().is_some())
    }

    fn cookie(&self) -> Option<String> {
        let host = self.browser.home.host_str()?;
        self.browser
            .jar
            .get(host, COOKIE)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests;
