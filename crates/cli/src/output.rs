use std::io::Write;

use clap::ValueEnum;
use jiff::Timestamp;
use serde::Serialize;

use crate::error::Error;

/// Output format for CLI commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Human-readable text.
    Text,
    /// Single pretty-printed JSON envelope.
    Json,
    /// Newline-delimited JSON (one compact object per line for lists).
    Jsonl,
}

impl Format {
    pub fn is_machine(self) -> bool {
        !matches!(self, Self::Text)
    }
}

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

pub fn print_jsonl_line<T: Serialize>(value: &T) -> Result<(), Error> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    write_jsonl_line(&mut handle, value)
}

pub fn write_jsonl_line<T: Serialize>(writer: &mut impl Write, value: &T) -> Result<(), Error> {
    serde_json::to_writer(&mut *writer, value)?;
    writeln!(writer)?;
    writer.flush()?;
    Ok(())
}

pub fn write_jsonl<T: Serialize>(writer: &mut impl Write, items: &[T]) -> Result<(), Error> {
    for item in items {
        write_jsonl_line(writer, item)?;
    }
    Ok(())
}

pub fn print_machine<T: Serialize>(value: &T, format: Format) -> Result<(), Error> {
    match format {
        Format::Json => print_json(value),
        Format::Jsonl => print_jsonl_line(value),
        Format::Text => Ok(()),
    }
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

/// Print data read from SIMASTER as JSON/JSONL, or as text from `render`.
pub fn print<T: Serialize>(
    data: &T,
    source: &'static str,
    format: Format,
    render: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    print_with_warnings(data, source, format, Vec::new(), render)
}

pub fn print_with_warnings<T: Serialize>(
    data: &T,
    source: &'static str,
    format: Format,
    warnings: Vec<String>,
    render: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    if format.is_machine() {
        return print_machine(&envelope(data, source, warnings), format);
    }
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    print_text(render(data))
}

/// Print a list read from SIMASTER: envelope in `json`, one object per line in `jsonl`, or text.
pub fn print_list<T: Serialize>(
    items: &[T],
    source: &'static str,
    format: Format,
    render: impl FnOnce(&[T]) -> String,
) -> Result<(), Error> {
    match format {
        Format::Json => print_json(&envelope(items, source, Vec::new())),
        Format::Jsonl => {
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            write_jsonl(&mut handle, items)
        }
        Format::Text => print_text(render(items)),
    }
}

pub fn print_text(text: impl AsRef<[u8]>) -> Result<(), Error> {
    std::io::stdout().lock().write_all(text.as_ref())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[derive(Serialize)]
    struct Item {
        id: u32,
        name: &'static str,
    }

    #[test]
    fn write_jsonl_emits_one_compact_object_per_line() {
        let items = [Item { id: 1, name: "a" }, Item { id: 2, name: "b" }];
        let mut buf = Vec::new();
        write_jsonl(&mut buf, &items).unwrap();
        let text = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        let second: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first, serde_json::json!({"id": 1, "name": "a"}));
        assert_eq!(second, serde_json::json!({"id": 2, "name": "b"}));
    }

    #[test]
    fn write_jsonl_empty_list_writes_nothing() {
        let items: [Item; 0] = [];
        let mut buf = Vec::new();
        write_jsonl(&mut buf, &items).unwrap();
        assert!(buf.is_empty());
    }

    #[test]
    fn write_jsonl_stays_line_parseable_on_mid_stream_interruption() {
        struct FailAfterFlushes {
            buf: Vec<u8>,
            flushes: usize,
            limit: usize,
        }

        impl Write for FailAfterFlushes {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if self.flushes >= self.limit {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
                }
                self.buf.extend_from_slice(data);
                Ok(data.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                self.flushes += 1;
                Ok(())
            }
        }

        let items = [
            Item { id: 1, name: "one" },
            Item { id: 2, name: "two" },
            Item {
                id: 3,
                name: "three",
            },
        ];
        let mut writer = FailAfterFlushes {
            buf: Vec::new(),
            flushes: 0,
            limit: 1,
        };
        let err = write_jsonl(&mut writer, &items).unwrap_err();
        assert!(err.is_broken_pipe());

        let text = String::from_utf8(writer.buf).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1);
        let parsed: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(parsed, serde_json::json!({"id": 1, "name": "one"}));
    }
}
