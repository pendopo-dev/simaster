use std::process::ExitCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] simaster::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("this command changes data in SIMASTER; pass --allow-write to run it")]
    WriteNotAllowed,

    #[error("cancelled; nothing was sent")]
    Cancelled,

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Core(err) => err.code(),
            Self::Config(_) => "CONFIG",
            Self::WriteNotAllowed => "WRITE_NOT_ALLOWED",
            Self::Cancelled => "CANCELLED",
            Self::Io(_) => "IO",
            Self::Json(_) => "INTERNAL",
        }
    }

    /// Whether stdout was closed early, as when the output is piped into `head`.
    pub fn is_broken_pipe(&self) -> bool {
        let kind = match self {
            Self::Io(err) => Some(err.kind()),
            Self::Json(err) => err.io_error_kind(),
            _ => None,
        };
        kind == Some(std::io::ErrorKind::BrokenPipe)
    }

    pub fn message(&self) -> String {
        match self {
            Self::Core(simaster::Error::Required) => {
                "not signed in; run `simaster auth login`".to_owned()
            }
            Self::Core(simaster::Error::Expired) => {
                "session expired; run `simaster auth login`".to_owned()
            }
            _ => self.to_string(),
        }
    }

    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Core(
                simaster::Error::Required
                | simaster::Error::Expired
                | simaster::Error::Failed(_)
                | simaster::Error::BrowserRequired,
            ) => ExitCode::from(3),
            Self::Core(simaster::Error::Network | simaster::Error::RateLimited) => {
                ExitCode::from(4)
            }
            Self::Core(simaster::Error::Upstream(_)) => ExitCode::from(5),
            Self::Core(simaster::Error::PermissionDenied | simaster::Error::Rejected(_)) => {
                ExitCode::from(6)
            }
            Self::WriteNotAllowed => ExitCode::from(7),
            _ => ExitCode::FAILURE,
        }
    }
}
