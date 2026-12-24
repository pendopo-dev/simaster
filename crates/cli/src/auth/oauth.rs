//! UGM ID (`oauth.simaster.ugm.ac.id`) access tokens for the vNext gateway.
//!
//! Provenance: prior-art client `Andhiki/sedang-kkn` (`src/utils/oauth.py`),
//! read on 2026-12-24. Status: `unverified`,
//! `live-tested`: sign-in with an already approved client on 2026-12-24.
//!
//! The caller supplies the OAuth client; none ships with this library. Tokens
//! live in memory only and are never logged.

use serde::Deserialize;
use url::Url;

use super::browser::{Browser, Page, hidden};
use crate::Error;

const ISSUER: &str = "https://oauth.simaster.ugm.ac.id";
const CAS: &str = "https://sso.ugm.ac.id";
const AUTHORIZE: &str = "/oauth/authorize";
const MAX_REDIRECTS: u8 = 8;
/// The scopes the prior-art client requests. It is the only set known to work
/// with the checkpoint endpoints; which one they need is undocumented.
const SCOPE: &str = "user.read user.read-write-update userDetail.read alumni.read student pegawai.all.read pegawai.unit.read staff tte notif.create-read ldap parent.read parent.read-write-update mygate.read-write vehicle.read transgama.read";

/// A user-supplied confidential OAuth client.
pub struct Client {
    pub id: String,
    pub secret: String,
    pub redirect_uri: String,
}

/// A bearer token for the signed-in user.
pub struct AccessToken(pub(crate) String);

/// Where the authorization redirects ended.
enum Step {
    Code(String),
    Page(Page),
}

struct Flow<'a> {
    browser: Browser,
    client: &'a Client,
    redirect_uri: Url,
}

/// Sign in through CAS, approve the consent page, and exchange the code for a token.
pub fn sign_in(client: &Client, username: &str, password: &str) -> Result<AccessToken, Error> {
    sign_in_at(ISSUER, CAS, client, username, password)
}

pub(crate) fn sign_in_at(
    issuer: &str,
    cas: &str,
    client: &Client,
    username: &str,
    password: &str,
) -> Result<AccessToken, Error> {
    let mut flow = Flow {
        browser: Browser::new(
            Url::parse(issuer).map_err(|_| Error::Upstream("invalid UGM ID origin"))?,
            Url::parse(cas).map_err(|_| Error::Upstream("invalid CAS origin"))?,
        ),
        client,
        redirect_uri: Url::parse(&client.redirect_uri)
            .map_err(|_| Error::Failed("the OAuth redirect URI is not a valid URL"))?,
    };
    let code = flow.authorize(username, password)?;
    flow.exchange(&code)
}

impl Flow<'_> {
    fn authorize(&mut self, username: &str, password: &str) -> Result<String, Error> {
        let mut url = self.endpoint(AUTHORIZE)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.client.id)
            .append_pair("redirect_uri", &self.client.redirect_uri)
            .append_pair("scope", SCOPE);
        let response = self.browser.send_get(url, true)?;
        let form = match self.follow(response)? {
            Step::Code(code) => return Ok(code),
            Step::Page(page) => page,
        };
        // UGM ID answers directly, without CAS, when it does not know the client.
        if form.url.origin() == self.browser.home.origin() {
            return Err(Error::Failed("UGM ID did not accept the OAuth client"));
        }
        let response = self.browser.submit_cas_form(&form, username, password)?;
        let consent = match self.follow(response)? {
            Step::Code(code) => return Ok(code),
            Step::Page(page) => page,
        };
        if consent.url.origin() == self.browser.cas.origin() {
            return Err(match consent.url.path() {
                "/cas/login" => Error::CredentialsRejected,
                _ => Error::BrowserRequired,
            });
        }
        if consent.url.path() != AUTHORIZE || consent.status != 200 {
            return Err(Error::Upstream("unexpected page from UGM ID"));
        }
        let csrf = hidden(&consent.text()?, "csrf_token");
        let mut fields = vec![("confirm", "Izinkan")];
        if let Some(csrf) = &csrf {
            fields.push(("csrf_token", csrf));
        }
        let response = self.browser.send_form(consent.url, &fields, true)?;
        match self.follow(response)? {
            Step::Code(code) => Ok(code),
            Step::Page(_) => Err(Error::Failed("UGM ID did not authorize the OAuth client")),
        }
    }

    /// Follow redirects until a page, or until the client's redirect URI carries a code.
    fn follow(&mut self, mut response: Page) -> Result<Step, Error> {
        for _ in 0..MAX_REDIRECTS {
            if !response.is_redirect() {
                return Ok(Step::Page(response));
            }
            let callback = response
                .location
                .as_deref()
                .and_then(|location| Url::parse(location).ok())
                .filter(|url| self.is_callback(url));
            if let Some(callback) = callback {
                return callback
                    .query_pairs()
                    .find(|(name, _)| name == "code")
                    .map(|(_, code)| Step::Code(code.into_owned()))
                    .ok_or(Error::Failed("UGM ID did not authorize the OAuth client"));
            }
            let url = self.browser.redirect_target(&response, true)?;
            response = self.browser.send_get(url, true)?;
        }
        Err(Error::Upstream("too many redirects from UGM ID"))
    }

    fn is_callback(&self, url: &Url) -> bool {
        let expected = &self.redirect_uri;
        url.scheme() == expected.scheme()
            && url.host_str() == expected.host_str()
            && url.port() == expected.port()
            && url.path().trim_end_matches('/') == expected.path().trim_end_matches('/')
    }

    fn exchange(&mut self, code: &str) -> Result<AccessToken, Error> {
        #[derive(Deserialize)]
        struct Token {
            access_token: String,
        }

        let url = self.endpoint("/oauth/token")?;
        let response = self.browser.send_form(
            url,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.client.redirect_uri),
                ("client_id", &self.client.id),
                ("client_secret", &self.client.secret),
            ],
            true,
        )?;
        match response.status {
            200 => serde_json::from_slice::<Token>(&response.body)
                .map(|token| AccessToken(token.access_token))
                .map_err(|_| Error::Upstream("unexpected token response from UGM ID")),
            400 | 401 => Err(Error::Failed("UGM ID did not accept the OAuth client")),
            _ => Err(Error::Upstream("unexpected token response from UGM ID")),
        }
    }

    fn endpoint(&self, path: &str) -> Result<Url, Error> {
        self.browser
            .home
            .join(path)
            .map_err(|_| Error::Upstream("invalid UGM ID endpoint"))
    }
}
