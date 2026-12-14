use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Subcommand};
use serde::Serialize;
use simaster_cli::{
    auth::SessionStore,
    profile::{self, Identity, UserProfile},
};

use crate::{error::Error, output};

/// Profile commands.
#[derive(Debug, Args)]
pub struct Profile {
    #[command(subcommand)]
    command: ProfileCommand,
}

#[derive(Debug, Subcommand)]
enum ProfileCommand {
    /// Show the authenticated user's full SIMASTER profile via UGM ID.
    #[command(after_help = "Example: simaster profile show --json\n\
        Related: simaster auth login, simaster whoami\n\
        Exit codes: 1 local IO, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied.")]
    Show,
}

#[derive(Serialize)]
struct Envelope<T> {
    schema_version: u8,
    data: T,
    meta: Meta,
}

#[derive(Serialize)]
struct Meta {
    fetched_at: String,
    source: &'static str,
    warnings: Vec<String>,
}

/// Run `simaster whoami`.
pub fn run_whoami(json: bool) -> Result<(), Error> {
    let store = SessionStore::open()?;
    let identity = profile::whoami(&store)?;
    if json {
        output::print_json(&envelope(identity))
    } else {
        print_identity(&identity);
        Ok(())
    }
}

/// Run a profile subcommand.
pub fn run(profile_cmd: Profile, json: bool) -> Result<(), Error> {
    match profile_cmd.command {
        ProfileCommand::Show => {
            let store = SessionStore::open()?;
            let user_profile = profile::show(&store)?;
            if json {
                output::print_json(&envelope(user_profile))
            } else {
                print_profile(&user_profile);
                Ok(())
            }
        }
    }
}

fn envelope<T: Serialize>(data: T) -> Envelope<T> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Envelope {
        schema_version: 1,
        data,
        meta: Meta {
            fetched_at: format_rfc3339_utc(secs),
            source: "ugm-id",
            warnings: Vec::new(),
        },
    }
}

fn print_identity(identity: &Identity) {
    println!("Username: {}", identity.username);
    println!("Name:     {}", identity.name);
    println!("Email:    {}", identity.email);
    println!("Provider: {}", identity.provider);
}

fn print_profile(profile: &UserProfile) {
    println!("Username:   {}", profile.username);
    println!("Name:       {}", profile.nama_lengkap);
    println!("Email:      {}", profile.email);
    println!("Type:       {}", profile.user_tipe);
    println!(
        "Identity:   {} {}",
        profile.user_identitas, profile.user_identitas_nomor
    );
    println!("Attributes: {}", profile.total_attributes);
}

/// Format Unix seconds as an RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
fn format_rfc3339_utc(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs_of_day = unix_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant's civil-from-days algorithm (Gregorian calendar).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_epoch_and_known_date() {
        assert_eq!(format_rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_rfc3339_utc(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn envelope_matches_cli_contract() {
        let identity: Identity =
            serde_json::from_str(include_str!("../../tests/fixtures/mock-ugm-id-api-me.json"))
                .unwrap();
        let value = serde_json::to_value(envelope(identity)).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["data"]["username"], "mock-student");
        assert_eq!(value["meta"]["source"], "ugm-id");
        assert_eq!(value["meta"]["warnings"], serde_json::json!([]));
        assert!(value["meta"]["fetched_at"].as_str().unwrap().ends_with('Z'));
    }
}
