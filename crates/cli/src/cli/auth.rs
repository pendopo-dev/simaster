use std::io::{self, IsTerminal, Write};

use clap::{Args, Subcommand};
use serde::Serialize;
use simaster::{
    Error as CoreError,
    auth::web::{Challenge, Web},
};

use crate::{error::Error, output};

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
    },
    /// Show safe metadata for the local session.
    Status,
    /// Remove the local session credentials.
    Logout,
}

pub fn run(auth: Auth, json: bool) -> Result<(), Error> {
    match auth.command {
        AuthCommand::Login {
            username,
            password_stdin,
        } => web_login(username.as_deref(), password_stdin, json),
        AuthCommand::Status => {
            let username = Web::open()?.status()?;
            print_status(username.as_deref(), "local", json)
        }
        AuthCommand::Logout => {
            let removed = Web::open()?.logout()?;
            if json {
                print_data(serde_json::json!({"removed": removed}), "local")
            } else {
                output::print_text("Local session cleared.\n")
            }
        }
    }
}

fn web_login(username: Option<&str>, password_stdin: bool, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    if let Some(username) = web.reuse(username)? {
        return print_status(Some(&username), "web", json);
    }

    let (username, password) = if password_stdin {
        let username = match username {
            Some(username) => username.to_owned(),
            None if io::stdin().is_terminal() => prompt("UGM username: ")?,
            None => {
                return Err(Error::Config(
                    "--username is required with --password-stdin when stdin is not a terminal"
                        .to_owned(),
                ));
            }
        };
        let password = read_password_stdin()?;
        (username, password)
    } else {
        if !io::stdin().is_terminal() {
            return Err(Error::Config(
                "web login needs a terminal for credentials (or pass --username <user> --password-stdin)".to_owned(),
            ));
        }
        let username = match username {
            Some(username) => username.to_owned(),
            None => prompt("UGM username: ")?,
        };
        let password = rpassword::prompt_password("UGM password: ")?;
        (username, password)
    };
    web.login(&username, &password, human_answer)?;
    print_status(Some(&username), "web", json)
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

fn print_status(username: Option<&str>, source: &'static str, json: bool) -> Result<(), Error> {
    if json {
        return print_data(
            serde_json::json!({
                "status": if username.is_some() { "signed_in" } else { "signed_out" },
                "provider": username.map(|_| "web"),
                "username": username,
                "scopes": [],
                "expires_at_unix": null,
                "storage": "file",
            }),
            source,
        );
    }

    output::print_text(match username {
        Some(account) => format!("Session: signed in (web)\nAccount: {account}\n"),
        None => "Session: signed out\n".to_owned(),
    })
}

fn print_data(data: impl Serialize, source: &'static str) -> Result<(), Error> {
    output::print_json(&output::local_envelope(data, source))
}
