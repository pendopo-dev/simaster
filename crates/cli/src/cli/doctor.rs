use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;
use serde::Serialize;
use simaster::auth::web::Web;

use crate::error::Error;
use crate::output::{self, Format};

/// Offline environment diagnostics.
#[derive(Debug, Args)]
pub struct Doctor {}

#[derive(Debug, Serialize)]
struct Envelope {
    schema_version: u8,
    data: DoctorData,
    meta: Meta,
}

#[derive(Debug, Serialize)]
struct DoctorData {
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    config_dir: Option<String>,
    auth: AuthState,
    checks: Vec<Check>,
}

#[derive(Debug, Serialize)]
struct AuthState {
    provider: Option<String>,
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct Check {
    name: &'static str,
    status: &'static str,
    detail: String,
}

#[derive(Debug, Serialize)]
struct Meta {
    generated_at_unix: u64,
}

/// Run offline diagnostics and print either human-readable text or JSON/JSONL.
pub fn run(format: Format) -> Result<(), Error> {
    let config_dir = simaster::config_dir().map(|path| path.display().to_string());
    let config_dir_display = config_dir.as_deref().unwrap_or("unavailable");
    let (auth, auth_check) = check_local_auth();

    let checks = vec![
        Check {
            name: "config_dir",
            status: if config_dir.is_some() { "ok" } else { "warn" },
            detail: config_dir_display.to_owned(),
        },
        auth_check,
        Check {
            name: "network",
            status: "skipped",
            detail: "offline diagnostics never contact SIMASTER".to_string(),
        },
    ];

    if format.is_machine() {
        let envelope = Envelope {
            schema_version: 1,
            data: DoctorData {
                version: env!("CARGO_PKG_VERSION"),
                os: std::env::consts::OS,
                arch: std::env::consts::ARCH,
                config_dir,
                auth,
                checks,
            },
            meta: Meta {
                generated_at_unix: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_secs()),
            },
        };

        return output::print_machine(&envelope, format);
    }

    let mut out = std::io::stdout().lock();
    writeln!(out, "simaster doctor")?;
    writeln!(out, "version: {}", env!("CARGO_PKG_VERSION"))?;
    writeln!(out, "os: {}", std::env::consts::OS)?;
    writeln!(out, "arch: {}", std::env::consts::ARCH)?;
    writeln!(out, "config_dir: {config_dir_display}")?;
    match auth.provider.as_deref() {
        Some(provider) => writeln!(out, "auth: {} ({provider})", auth.status)?,
        None => writeln!(out, "auth: {}", auth.status)?,
    }
    writeln!(out, "checks:")?;
    for check in &checks {
        writeln!(out, "  {:7} {}: {}", check.status, check.name, check.detail)?;
    }

    Ok(())
}

fn check_local_auth() -> (AuthState, Check) {
    match Web::open().and_then(|web| web.status()) {
        Ok(Some(username)) => (
            AuthState {
                provider: Some("web".to_owned()),
                status: "signed_in",
            },
            Check {
                name: "auth",
                status: "ok",
                detail: format!("signed in as {username} (web, local session file)"),
            },
        ),
        Ok(None) => (
            AuthState {
                provider: None,
                status: "signed_out",
            },
            Check {
                name: "auth",
                status: "warn",
                detail: "not signed in; run `simaster auth login`".to_owned(),
            },
        ),
        Err(_) => (
            AuthState {
                provider: None,
                status: "error",
            },
            Check {
                name: "auth",
                status: "error",
                detail: "local session storage could not be accessed".to_owned(),
            },
        ),
    }
}
