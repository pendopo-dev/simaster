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

/// Lay out rows under `headers`, each column as wide as its longest cell.
pub fn table<const N: usize>(
    headers: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> String {
    let mut lines = vec![headers.map(str::to_owned)];
    lines.extend(rows);
    let widths: [usize; N] = std::array::from_fn(|column| {
        let cells = lines.iter().map(|line| line[column].chars().count());
        cells.max().unwrap_or(0)
    });
    let mut out = String::new();
    for line in &lines {
        let cells: Vec<_> = line
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        out.push_str(cells.join("  ").trim_end());
        out.push('\n');
    }
    out
}

/// Print data read from SIMASTER as JSON, or as text from `format`.
pub fn print<T: Serialize>(
    data: &T,
    source: &'static str,
    json: bool,
    format: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    print_with_warnings(data, source, json, Vec::new(), format)
}

pub fn print_with_warnings<T: Serialize>(
    data: &T,
    source: &'static str,
    json: bool,
    warnings: Vec<String>,
    format: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    if json {
        return print_json(&envelope(data, source, warnings));
    }
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    print_text(format(data))
}

pub fn print_text(text: impl AsRef<[u8]>) -> Result<(), Error> {
    std::io::stdout().lock().write_all(text.as_ref())?;
    Ok(())
}
