use std::process::ExitCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] simaster::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("{0}")]
    InputRequired(String),

    /// Attendance stopped or was partly refused; `recorded` was saved anyway.
    #[error(
        "{source}{}; recorded: {}{}",
        list("; rejected: ", rejected, ""),
        list("", recorded, "none"),
        list("; no readable start time: ", unscheduled, "")
    )]
    Attendance {
        source: simaster::Error,
        rejected: Vec<String>,
        recorded: Vec<String>,
        unscheduled: Vec<String>,
    },

    /// Check-in stopped or failed for some accounts; `checked_in` was saved anyway.
    #[error(
        "{source}{}; checked in: {}{}",
        list("; failed: ", failed, ""),
        list("", checked_in, "none"),
        list("; already checked in: ", already_checked_in, "")
    )]
    CheckIn {
        source: simaster::Error,
        failed: Vec<String>,
        checked_in: Vec<String>,
        already_checked_in: Vec<String>,
    },

    /// Evaluations stopped at `failed`; `submitted` was saved anyway.
    #[error(
        "{source}; stopped at: {failed}; submitted: {}",
        list("", submitted, "none")
    )]
    Evaluation {
        source: simaster::Error,
        failed: String,
        submitted: Vec<String>,
    },

    #[error("UGM did not accept the saved password; run `simaster auth login --save-password`")]
    SavedPasswordRejected,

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
            Self::Core(err)
            | Self::Attendance { source: err, .. }
            | Self::CheckIn { source: err, .. }
            | Self::Evaluation { source: err, .. } => err.code(),
            Self::Config(_) => "CONFIG",
            Self::InputRequired(_) => "INPUT_REQUIRED",
            Self::SavedPasswordRejected => "AUTH_FAILED",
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
            Self::Core(err)
            | Self::Attendance { source: err, .. }
            | Self::CheckIn { source: err, .. }
            | Self::Evaluation { source: err, .. } => core_exit_code(err),
            Self::SavedPasswordRejected => ExitCode::from(3),
            Self::WriteNotAllowed => ExitCode::from(7),
            _ => ExitCode::FAILURE,
        }
    }
}

fn list(prefix: &str, items: &[String], empty: &str) -> String {
    if items.is_empty() {
        empty.to_owned()
    } else {
        format!("{prefix}{}", items.join(", "))
    }
}

fn core_exit_code(error: &simaster::Error) -> ExitCode {
    match error {
        simaster::Error::Required
        | simaster::Error::Expired
        | simaster::Error::CredentialsRejected
        | simaster::Error::Failed(_)
        | simaster::Error::BrowserRequired => ExitCode::from(3),
        simaster::Error::Network | simaster::Error::RateLimited => ExitCode::from(4),
        simaster::Error::Upstream(_) => ExitCode::from(5),
        simaster::Error::PermissionDenied | simaster::Error::Rejected(_) => ExitCode::from(6),
        _ => ExitCode::FAILURE,
    }
}
