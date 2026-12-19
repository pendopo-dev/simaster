use std::io::Write;

use jiff::Timestamp;
use serde::Serialize;

use crate::error::Error;

#[derive(Serialize)]
pub struct Envelope<T> {
    pub schema_version: u8,
    pub data: T,
    pub meta: Meta,
}

#[derive(Serialize)]
pub struct Meta {
    pub fetched_at: Option<String>,
    pub source: &'static str,
    pub warnings: Vec<String>,
}

pub fn envelope<T: Serialize>(data: T, source: &'static str, warnings: Vec<String>) -> Envelope<T> {
    Envelope {
        schema_version: 1,
        data,
        meta: Meta {
            fetched_at: Some(Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()),
            source,
            warnings,
        },
    }
}

pub fn local_envelope<T: Serialize>(data: T, source: &'static str) -> Envelope<T> {
    Envelope {
        schema_version: 1,
        data,
        meta: Meta {
            fetched_at: None,
            source,
            warnings: Vec::new(),
        },
    }
}

pub fn print_json<T: Serialize>(value: &T) -> Result<(), Error> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    serde_json::to_writer_pretty(&mut handle, value)?;
    writeln!(handle)?;
    Ok(())
}

pub fn print_text(text: impl AsRef<[u8]>) -> Result<(), Error> {
    std::io::stdout().lock().write_all(text.as_ref())?;
    Ok(())
}
