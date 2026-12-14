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

    #[error("{0}")]
    Other(String),
}

impl Error {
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
