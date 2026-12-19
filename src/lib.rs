//! SIMASTER feature modules.
#![warn(unreachable_pub)]

pub mod api;
pub mod auth;
pub mod profile;

/// Typed errors returned by SIMASTER library operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "AUTH_FAILED: browser interaction is required. Use --method browser with a registered public client"
    )]
    BrowserRequired,
    #[error("CONFIG: set SIMASTER_CLIENT_ID to a registered UGM ID public client ID")]
    ClientId,
    #[error("AUTH_REQUIRED: not signed in; run `simaster auth login`")]
    Required,
    #[error("AUTH_EXPIRED: session expired; run `simaster auth login`")]
    Expired,
    #[error("AUTH_FAILED: {0}")]
    Failed(&'static str),
    #[error("PERMISSION_DENIED: upstream refused access")]
    PermissionDenied,
    #[error("NOT_IMPLEMENTED: {0}")]
    NotImplemented(&'static str),
    #[error("NOT_FOUND: {0}")]
    NotFound(String),
    #[error("NETWORK: request failed")]
    Network,
    #[error("RATE_LIMITED: the upstream service asked the client to slow down")]
    RateLimited,
    #[error("UPSTREAM_CHANGED: {0}")]
    Upstream(&'static str),
    #[error("IO: local session storage could not be accessed")]
    Storage,
}

pub(crate) fn http_client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .into()
}

pub(crate) fn from_http_status(status: u16, upstream_message: &'static str) -> Error {
    match status {
        401 => Error::Expired,
        403 => Error::PermissionDenied,
        429 => Error::RateLimited,
        _ => Error::Upstream(upstream_message),
    }
}
