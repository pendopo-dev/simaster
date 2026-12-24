//! KKN activity reports. Report text is Indonesian: it goes to supervisors and villages.

use std::fmt::Write;

use jiff::{ToSpan, civil::DateTime};
use simaster::kkn::{Activity, Logbook};

/// One activity with the program and entry it belongs to.
struct Row<'a> {
    program: &'a str,
    kind: String,
    entry: &'a str,
    activity: &'a Activity,
}

fn rows(logbook: &Logbook) -> Vec<Row<'_>> {
    let own = logbook.programs.iter().flat_map(|program| {
        program.entries.iter().flat_map(|entry| {
            entry.activities.iter().map(|activity| Row {
                program: &program.title,
                kind: "Utama".to_owned(),
                entry: &entry.title,
                activity,
            })
        })
    });
    let assisted = logbook.assisted.iter().flat_map(|entry| {
        entry.activities.iter().map(|activity| Row {
            program: &entry.title,
            kind: format!("Bantu ({})", entry.coordinator),
            entry: &entry.title,
            activity,
        })
    });
    own.chain(assisted).collect()
}

pub(super) fn html(logbook: &Logbook, generated_at: DateTime) -> String {
    let rows = rows(logbook);
    let attended = rows.iter().filter(|row| row.activity.attended).count();
    let mut body = String::new();
    for row in &rows {
        let activity = row.activity;
        let duration = activity
            .duration_minutes
            .map_or_else(|| "-".to_owned(), |minutes| format!("{minutes} menit"));
        body.push_str("<tr>");
        for cell in [
            row.program,
            &row.kind,
            row.entry,
            &activity.title,
            activity.date.as_deref().unwrap_or("-"),
            activity.time.as_deref().unwrap_or("-"),
            &duration,
            &activity.status,
        ] {
            let _ = write!(body, "<td>{}</td>", escape_html(cell));
        }
        body.push_str("</tr>\n");
    }
    format!(
        r#"<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Laporan Kegiatan KKN</title>
<style>
body {{ font-family: system-ui, sans-serif; margin: 2rem; }}
table {{ border-collapse: collapse; width: 100%; font-size: 0.875rem; }}
th, td {{ border: 1px solid #bbb; padding: 0.4rem 0.6rem; text-align: left; vertical-align: top; }}
thead {{ display: table-header-group; }}
tr {{ break-inside: avoid; }}
</style>
</head>
<body>
<h1>Laporan Kegiatan KKN</h1>
<p>Dibuat {} WIB. {} kegiatan: {attended} sudah presensi, {} belum.</p>
<table>
<thead><tr><th>Program</th><th>Tipe</th><th>Entri</th><th>Kegiatan</th><th>Tanggal</th><th>Waktu</th><th>Durasi</th><th>Status</th></tr></thead>
<tbody>
{body}</tbody>
</table>
</body>
</html>
"#,
        generated_at.strftime("%Y-%m-%d %H:%M"),
        rows.len(),
        rows.len() - attended,
    )
}

/// An iCalendar file of the attended activities. One without a printed start is left out.
pub(super) fn ics(logbook: &Logbook) -> String {
    let mut out = String::new();
    let mut line = |text: &str| {
        // RFC 5545 folds lines at 75 octets, counting the leading space.
        let mut width = 0;
        for character in text.chars() {
            if width + character.len_utf8() > 75 {
                out.push_str("\r\n ");
                width = 1;
            }
            out.push(character);
            width += character.len_utf8();
        }
        out.push_str("\r\n");
    };
    line("BEGIN:VCALENDAR");
    line("VERSION:2.0");
    line("PRODID:-//simaster//kkn//ID");
    for row in rows(logbook) {
        let activity = row.activity;
        let Some(start) = activity.starts_at.filter(|_| activity.attended) else {
            continue;
        };
        // WIB is UTC+7 all year.
        let stamp = |at: DateTime| {
            at.saturating_sub(7.hours())
                .strftime("%Y%m%dT%H%M%SZ")
                .to_string()
        };
        line("BEGIN:VEVENT");
        line(&format!("UID:{}-{}@simaster", stamp(start), activity.r#ref));
        line(&format!("DTSTAMP:{}", stamp(start)));
        line(&format!("DTSTART:{}", stamp(start)));
        if let Some(minutes) = activity.duration_minutes {
            line(&format!("DURATION:PT{minutes}M"));
        }
        line(&format!("SUMMARY:{}", escape_ics(&activity.title)));
        line(&format!(
            "DESCRIPTION:{}",
            escape_ics(&format!("Program: {}\nEntri: {}", row.program, row.entry))
        ));
        line("END:VEVENT");
    }
    line("END:VCALENDAR");
    out
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_ics(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}
