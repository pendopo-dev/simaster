use clap::{Args, Subcommand};
use simaster_cli::{
    auth::web::Web,
    profile::{self, Identity, UserProfile},
};

use crate::{cli::READ_EXIT_CODES, error::Error, output};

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

pub fn run_whoami(json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let identity = profile::whoami(&mut web)?;
    if json {
        output::print_json(&output::envelope(identity, "web", Vec::new()))
    } else {
        print_identity(&identity);
        Ok(())
    }
}

pub fn run(profile_cmd: &Profile, json: bool) -> Result<(), Error> {
    match profile_cmd.command {
        ProfileCommand::Show => {
            let mut web = Web::open()?;
            let user_profile = profile::show(&mut web)?;
            if json {
                output::print_json(&output::envelope(user_profile, "web", Vec::new()))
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
}

fn print_profile(profile: &UserProfile) {
    println!("Username:    {}", profile.username);
    println!("Name:        {}", profile.name);
    println!("Email:       {}", profile.email);
    if let Some(birth_place) = &profile.birth_place {
        println!("Birth place: {birth_place}");
    }
    if let Some(birth_date) = &profile.birth_date {
        println!("Birth date:  {birth_date}");
    }
    if let Some(gender) = &profile.gender {
        println!("Gender:      {gender}");
    }
    if let Some(religion) = &profile.religion {
        println!("Religion:    {religion}");
    }
    if let Some(country) = &profile.country {
        println!("Country:     {country}");
    }
    if let Some(phone) = &profile.phone {
        println!("Phone:       {phone}");
    }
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
