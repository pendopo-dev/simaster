//! SIMASTER core library.
#![warn(unreachable_pub)]

pub mod api;
pub mod auth;
pub mod edom;
mod form;
pub mod kkn;
pub mod profile;
#[cfg(test)]
pub(crate) mod test_support;

use std::path::PathBuf;

use directories::ProjectDirs;

/// Platform-appropriate configuration directory for SIMASTER (`id.ugm.simaster`).
pub fn config_dir() -> Option<PathBuf> {
    ProjectDirs::from("id", "ugm", "simaster").map(|dirs| dirs.config_dir().to_path_buf())
}

/// Typed domain errors returned by SIMASTER library operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "UGM asked for a sign-in step that simaster can't do, such as MFA; sign in on the SIMASTER website, then try again"
    )]
    BrowserRequired,
    #[error("not signed in")]
    Required,
    #[error("session expired")]
    Expired,
    #[error("UGM didn't accept the username or password; check them and try again")]
    CredentialsRejected,
    #[error("{0}")]
    Failed(&'static str),
    #[error("SIMASTER refused this request for your account")]
    PermissionDenied,
    #[error("{0}")]
    NotImplemented(&'static str),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    InvalidInput(String),
    #[error("SIMASTER rejected the change: {0}")]
    Rejected(String),
    #[error("the connection to SIMASTER failed; check your internet connection")]
    Network,
    #[error("too many requests to SIMASTER; wait a few minutes before trying again")]
    RateLimited,
    #[error("{0}")]
    Upstream(&'static str),
    #[error("local session storage could not be accessed")]
    Storage,
}

impl Error {
    /// Stable machine-readable error code shared across CLI, MCP, and SDK callers.
    pub fn code(&self) -> &'static str {
        match self {
            Self::BrowserRequired | Self::CredentialsRejected | Self::Failed(_) => "AUTH_FAILED",
            Self::Required => "AUTH_REQUIRED",
            Self::Expired => "AUTH_EXPIRED",
            Self::PermissionDenied => "PERMISSION_DENIED",
            Self::NotImplemented(_) => "NOT_IMPLEMENTED",
            Self::NotFound(_) => "NOT_FOUND",
            Self::InvalidInput(_) => "INVALID_INPUT",
            Self::Rejected(_) => "REJECTED",
            Self::Network => "NETWORK",
            Self::RateLimited => "RATE_LIMITED",
            Self::Upstream(_) => "UPSTREAM_CHANGED",
            Self::Storage => "IO",
        }
    }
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
