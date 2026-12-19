//! Authenticated identity (`whoami`) and profile (`profile show`) queries
//! against the SIMASTER web session (`simaster.ugm.ac.id`).
//!
//! Provenance: HTML markup captured from a maintainer's own session on
//! 2026-12-19; redacted copy lives in `tests/fixtures/mock-web-biodata.html`.
//! Status: `unverified`, `live-tested: yes (manual capture)`.
//!
//! Surface: `GET /akademik/data_mahasiswa/pddikti_biodata`.

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};

use crate::{Error, auth::web::Web};

const BIODATA_PATH: &str = "/akademik/data_mahasiswa/pddikti_biodata";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub username: String,
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub username: String,
    pub name: String,
    pub email: String,
    pub birth_place: Option<String>,
    pub birth_date: Option<String>,
    pub religion: Option<String>,
    pub gender: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
}

pub fn whoami(web: &mut Web) -> Result<Identity, Error> {
    let profile = show(web)?;
    Ok(Identity {
        username: profile.username,
        name: profile.name,
        email: profile.email,
    })
}

pub fn show(web: &mut Web) -> Result<UserProfile, Error> {
    let username = web.status()?.ok_or(Error::Required)?;
    let html = web.get_html(BIODATA_PATH)?;
    parse_biodata_html(&html, &username)
}

fn parse_biodata_html(html: &str, session_username: &str) -> Result<UserProfile, Error> {
    let doc = Html::parse_document(html);
    let table_sel = Selector::parse("table").expect("valid selector");
    let row_sel = Selector::parse("tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");

    let table = doc.select(&table_sel).next().ok_or(Error::Upstream(
        "biodata table missing from SIMASTER web HTML",
    ))?;

    let mut name = None;
    let mut email = None;
    let mut birth_place = None;
    let mut birth_date = None;
    let mut religion = None;
    let mut gender = None;
    let mut country = None;
    let mut phone = None;

    for row in table.select(&row_sel) {
        let cells: Vec<String> = row.select(&cell_sel).map(clean_text).collect();
        if cells.len() < 2 {
            continue;
        }
        let key = cells[0].to_ascii_lowercase();
        let value = non_empty(&cells[1])
            .or_else(|| cells.get(2).and_then(|cell| non_empty(cell)))
            .map(str::to_owned);

        match key.as_str() {
            "nama ijazah" => name = value,
            "email ugm" => email = value,
            "tempat lahir ijazah" => birth_place = value,
            "tanggal lahir" => birth_date = value,
            "agama" => religion = value,
            "jenis kelamin" => gender = value,
            "negara" => country = value,
            "no telepon" => phone = value,
            _ => {}
        }
    }

    let name = name.ok_or(Error::Upstream("incomplete SIMASTER biodata response"))?;
    let email = email.ok_or(Error::Upstream("incomplete SIMASTER biodata response"))?;
    let username = non_empty(session_username)
        .or_else(|| email.split('@').next().and_then(non_empty))
        .ok_or(Error::Upstream("incomplete SIMASTER biodata response"))?
        .to_owned();

    Ok(UserProfile {
        username,
        name,
        email,
        birth_place,
        birth_date,
        religion,
        gender,
        country,
        phone,
    })
}

fn clean_text(element: ElementRef<'_>) -> String {
    element
        .text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn non_empty(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

#[cfg(test)]
mod tests;
