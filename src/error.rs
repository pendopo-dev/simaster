use std::process::ExitCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] simaster_cli::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Core(err) => match err {
                simaster_cli::Error::BrowserRequired | simaster_cli::Error::Failed(_) => {
                    "AUTH_FAILED"
                }
                simaster_cli::Error::Required => "AUTH_REQUIRED",
                simaster_cli::Error::Expired => "AUTH_EXPIRED",
                simaster_cli::Error::PermissionDenied => "PERMISSION_DENIED",
                simaster_cli::Error::NotImplemented(_) => "NOT_IMPLEMENTED",
                simaster_cli::Error::NotFound(_) => "NOT_FOUND",
                simaster_cli::Error::Network => "NETWORK",
                simaster_cli::Error::RateLimited => "RATE_LIMITED",
                simaster_cli::Error::Upstream(_) => "UPSTREAM_CHANGED",
                simaster_cli::Error::Storage => "IO",
            },
            Self::Config(_) => "CONFIG",
            Self::Io(_) => "IO",
            Self::Json(_) => "INTERNAL",
        }
    }

    pub fn message(&self) -> String {
        let rendered = self.to_string();
        let prefix = format!("{}: ", self.code());
        rendered
            .strip_prefix(&prefix)
            .unwrap_or(&rendered)
            .to_owned()
    }

    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Core(
                simaster_cli::Error::Required
                | simaster_cli::Error::Expired
                | simaster_cli::Error::Failed(_)
                | simaster_cli::Error::BrowserRequired,
            ) => ExitCode::from(3),
            Self::Core(simaster_cli::Error::Network | simaster_cli::Error::RateLimited) => {
                ExitCode::from(4)
            }
            Self::Core(simaster_cli::Error::Upstream(_)) => ExitCode::from(5),
            Self::Core(simaster_cli::Error::PermissionDenied) => ExitCode::from(6),
            _ => ExitCode::FAILURE,
        }
    }
}
