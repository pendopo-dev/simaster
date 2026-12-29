use std::io::Write;

use clap::{Args, Subcommand};
use simaster::{
    auth::web::Web,
    profile::{self, Identity, UserProfile},
};

use crate::{
    cli::READ_EXIT_CODES,
    error::Error,
    output::{self, Format},
};

#[derive(Debug, Args)]
pub struct Profile {
    #[command(subcommand)]
    command: ProfileCommand,
}

#[derive(Debug, Subcommand)]
enum ProfileCommand {
    /// Show the authenticated user's SIMASTER profile.
    #[command(after_help = READ_EXIT_CODES)]
    Show,
}

pub fn run_whoami(format: Format) -> Result<(), Error> {
    let mut web = Web::open()?;
    let identity = profile::whoami(&mut web)?;
    if format.is_machine() {
        output::print_machine(&output::envelope(identity, "web", Vec::new()), format)
    } else {
        print_identity(&identity)
    }
}

pub fn run(profile_cmd: &Profile, format: Format) -> Result<(), Error> {
    match profile_cmd.command {
        ProfileCommand::Show => {
            let mut web = Web::open()?;
            let user_profile = profile::show(&mut web)?;
            if format.is_machine() {
                output::print_machine(&output::envelope(user_profile, "web", Vec::new()), format)
            } else {
                print_profile(&user_profile)
            }
        }
    }
}

fn print_identity(identity: &Identity) -> Result<(), Error> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "Username: {}", identity.username)?;
    writeln!(out, "Name:     {}", identity.name)?;
    writeln!(out, "Email:    {}", identity.email)?;
    Ok(())
}

fn print_profile(profile: &UserProfile) -> Result<(), Error> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "Username:    {}", profile.username)?;
    writeln!(out, "Name:        {}", profile.name)?;
    writeln!(out, "Email:       {}", profile.email)?;
    if let Some(birth_place) = &profile.birth_place {
        writeln!(out, "Birth place: {birth_place}")?;
    }
    if let Some(birth_date) = &profile.birth_date {
        writeln!(out, "Birth date:  {birth_date}")?;
    }
    if let Some(gender) = &profile.gender {
        writeln!(out, "Gender:      {gender}")?;
    }
    if let Some(religion) = &profile.religion {
        writeln!(out, "Religion:    {religion}")?;
    }
    if let Some(country) = &profile.country {
        writeln!(out, "Country:     {country}")?;
    }
    if let Some(phone) = &profile.phone {
        writeln!(out, "Phone:       {phone}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_matches_cli_contract() {
        let identity = Identity {
            username: "mock-student".to_owned(),
            name: "Mock Student".to_owned(),
            email: "mock-student@mail.ugm.ac.id".to_owned(),
        };
        let value = serde_json::to_value(output::envelope(identity, "web", Vec::new())).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["data"]["username"], "mock-student");
        assert_eq!(value["data"]["name"], "Mock Student");
        assert_eq!(value["data"]["email"], "mock-student@mail.ugm.ac.id");
        assert_eq!(value["meta"]["source"], "web");
        assert_eq!(value["meta"]["warnings"], serde_json::json!([]));
        assert!(value["meta"]["fetched_at"].as_str().unwrap().ends_with('Z'));
    }
}
