use clap::{Args, Subcommand};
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

/// Run `simaster whoami`.
pub fn run_whoami(json: bool) -> Result<(), Error> {
    let store = SessionStore::open()?;
    let identity = profile::whoami(&store)?;
    if json {
        output::print_json(&output::envelope(identity, "ugm-id", Vec::new()))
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
                output::print_json(&output::envelope(user_profile, "ugm-id", Vec::new()))
            } else {
                print_profile(&user_profile);
                Ok(())
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_matches_cli_contract() {
        let identity: Identity =
            serde_json::from_str(include_str!("../../tests/fixtures/mock-ugm-id-api-me.json"))
                .unwrap();
        let value = serde_json::to_value(output::envelope(identity, "ugm-id", Vec::new())).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["data"]["username"], "mock-student");
        assert_eq!(value["meta"]["source"], "ugm-id");
        assert_eq!(value["meta"]["warnings"], serde_json::json!([]));
        assert!(value["meta"]["fetched_at"].as_str().unwrap().ends_with('Z'));
    }
}
