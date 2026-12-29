use std::io::{self, IsTerminal, Write};

use clap::{Args, Subcommand};
use serde::Serialize;
use simaster::{
    Error as CoreError,
    auth::{
        password::SavedPassword,
        web::{Challenge, Web},
    },
};

use crate::{
    cli::Context,
    error::Error,
    output::{self, Format},
};

/// Sign in and manage local sessions.
#[derive(Debug, Args)]
pub struct Auth {
    #[command(subcommand)]
    command: AuthCommand,
}

#[derive(Debug, Subcommand)]
enum AuthCommand {
    /// Sign in with SIMASTER web credentials.
    #[command(
        after_help = "Example: simaster auth login --username <ugm-username>\n\
        Exit codes: 1 configuration or local IO, 3 authentication, 4 network, 5 upstream response."
    )]
    Login {
        /// UGM username for web login. Omit to reuse the cached account or be prompted.
        #[arg(long)]
        username: Option<String>,
        /// Read the UGM password from stdin instead of prompting.
        #[arg(long)]
        password_stdin: bool,
        /// Save the password on this computer, unencrypted, in a file only you can read.
        #[arg(long)]
        save_password: bool,
    },
    /// Show safe metadata for the local session.
    Status,
    /// Remove the local session and the saved password.
    Logout,
}

pub fn run(auth: Auth, ctx: Context) -> Result<(), Error> {
    match auth.command {
        AuthCommand::Login {
            username,
            password_stdin,
            save_password,
        } => web_login(username, password_stdin, save_password, ctx),
        AuthCommand::Status => {
            let username = Web::open()?.status()?;
            print_status(username.as_deref(), "local", ctx.format)
        }
        AuthCommand::Logout => {
            // Try both, so a failure on one never leaves the other behind.
            let password = SavedPassword::delete();
            let session = Web::open()?.logout();
            let removed = password? | session?;
            if ctx.format.is_machine() {
                print_data(serde_json::json!({"removed": removed}), "local", ctx.format)
            } else {
                output::print_text("Local session and saved password cleared.\n")
            }
        }
    }
}

fn web_login(
    username: Option<String>,
    password_stdin: bool,
    save_password: bool,
    ctx: Context,
) -> Result<(), Error> {
    let mut web = Web::open()?;
    // Read this first: `reuse` forgets an expired session.
    let account = username.clone().or(web.status()?);
    if !save_password && let Some(username) = web.reuse(username.as_deref())? {
        return print_status(Some(&username), "web", ctx.format);
    }
    if !save_password
        && !password_stdin
        && let Some(saved) = SavedPassword::load()?
        && account.is_none_or(|account| account == saved.username)
    {
        login_with_captcha(&mut web, &saved.username, &saved.password, ctx.no_input).map_err(
            |err| match err {
                Error::Core(core) => saved_password_error(core),
                other => other,
            },
        )?;
        return print_status(Some(&saved.username), "web", ctx.format);
    }

    if !password_stdin && ctx.no_input {
        return Err(Error::InputRequired(
            "web login needs interactive credentials; pass --username <user> --password-stdin or sign in first"
                .to_owned(),
        ));
    }
    if !password_stdin && !io::stdin().is_terminal() {
        return Err(Error::Config(
            "web login needs a terminal for credentials (or pass --username <user> --password-stdin)".to_owned(),
        ));
    }
    let username = match username {
        Some(username) => username,
        None if ctx.no_input => {
            return Err(Error::InputRequired(
                "--username is required with --no-input".to_owned(),
            ));
        }
        None if io::stdin().is_terminal() => prompt("UGM username: ")?,
        None => {
            return Err(Error::Config(
                "--username is required with --password-stdin when stdin is not a terminal"
                    .to_owned(),
            ));
        }
    };
    let password = if password_stdin {
        read_password_stdin()?
    } else {
        rpassword::prompt_password("UGM password: ")?
    };
    login_with_captcha(&mut web, &username, &password, ctx.no_input)?;
    if save_password {
        let saved = SavedPassword { username, password };
        saved.save()?;
        eprintln!("Password saved unencrypted. `simaster auth logout` removes it.");
        return print_status(Some(&saved.username), "web", ctx.format);
    }
    print_status(Some(&username), "web", ctx.format)
}

fn login_with_captcha(
    web: &mut Web,
    username: &str,
    password: &str,
    no_input: bool,
) -> Result<(), Error> {
    let mut blocked = false;
    let result = web.login(username, password, |challenge| {
        if no_input {
            blocked = true;
            return Err(CoreError::Failed(
                "SIMASTER requested a CAPTCHA, which cannot be answered with --no-input",
            ));
        }
        human_answer(challenge)
    });
    if blocked {
        return Err(Error::InputRequired(
            "SIMASTER requested a CAPTCHA, which cannot be answered with --no-input".to_owned(),
        ));
    }
    result.map_err(Error::from)
}

/// Say which password was wrong when the user didn't type it.
pub(super) fn saved_password_error(error: CoreError) -> Error {
    match error {
        CoreError::CredentialsRejected => Error::SavedPasswordRejected,
        error => error.into(),
    }
}

pub(super) fn read_password_stdin() -> Result<String, Error> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let password = line.trim_end_matches(['\r', '\n']).to_owned();
    if password.is_empty() {
        return Err(Error::Config(
            "password on stdin must not be empty".to_owned(),
        ));
    }
    Ok(password)
}

pub(super) fn prompt(label: &str) -> io::Result<String> {
    eprint!("{label}");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

#[allow(clippy::needless_pass_by_value)]
fn human_answer(challenge: Challenge) -> Result<String, CoreError> {
    let failure = |_| CoreError::Failed("could not display the CAPTCHA challenge");
    let mut file = tempfile::Builder::new()
        .suffix(challenge.extension)
        .tempfile()
        .map_err(failure)?;
    file.write_all(&challenge.bytes).map_err(failure)?;
    if open::that_detached(file.path()).is_err() {
        eprintln!("Open the CAPTCHA file at {}.", file.path().display());
    }
    let answer = prompt("CAPTCHA answer: ")
        .map_err(|_| CoreError::Failed("could not read CAPTCHA answer"))?;
    if answer.is_empty() {
        return Err(CoreError::Failed("CAPTCHA answer is required"));
    }
    Ok(answer)
}

fn print_status(username: Option<&str>, source: &'static str, format: Format) -> Result<(), Error> {
    let password_saved = SavedPassword::load()?.is_some();
    if format.is_machine() {
        return print_data(
            serde_json::json!({
                "status": if username.is_some() { "signed_in" } else { "signed_out" },
                "provider": username.map(|_| "web"),
                "username": username,
                "scopes": [],
                "expires_at_unix": null,
                "storage": "file",
                "password_saved": password_saved,
            }),
            source,
            format,
        );
    }

    let mut text = match username {
        Some(account) => format!("Session: signed in (web)\nAccount: {account}\n"),
        None => "Session: signed out\n".to_owned(),
    };
    if password_saved {
        text.push_str("Password: saved\n");
    }
    output::print_text(text)
}

fn print_data(data: impl Serialize, source: &'static str, format: Format) -> Result<(), Error> {
    output::print_machine(&output::local_envelope(data, source), format)
}
