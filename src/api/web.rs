//! SIMASTER web session HTML read adapter (`simaster.ugm.ac.id`).
//!
//! Provenance: paths observed in HAR captures 2026-11-11 (`docs/openapi/simaster-web/`,
//! issue #52). Status: `unverified`; HTML table parsers are provisional until redacted
//! DOM captures land (issue #72).
//!
//! Surfaces:
//! - Schedule: `GET /akademik/mhs_krs/view`
//! - Grades: `GET /akademik/mhs_khs/view`
//! - Attendance: `GET /akademik/mhs_kehadiran/view`

use scraper::{ElementRef, Html, Selector};

use crate::{
    Error,
    api::{AttendanceEntry, GradeEntry, ScheduleEntry},
    auth::web::Web,
};

const SCHEDULE_PATH: &str = "/akademik/mhs_krs/view";
const GRADES_PATH: &str = "/akademik/mhs_khs/view";
const ATTENDANCE_PATH: &str = "/akademik/mhs_kehadiran/view";

pub(super) fn fetch_schedule_week(web: &mut Web) -> Result<Vec<ScheduleEntry>, Error> {
    let html = web.get_html(SCHEDULE_PATH)?;
    parse_schedule_html(&html)
}

pub(super) fn fetch_schedule_today_for_day(
    web: &mut Web,
    weekday: &str,
) -> Result<Vec<ScheduleEntry>, Error> {
    let entries = fetch_schedule_week(web)?;
    let target = normalize_day(weekday);
    Ok(entries
        .into_iter()
        .filter(|entry| normalize_day(&entry.day) == target)
        .collect())
}

pub(super) fn fetch_grades(web: &mut Web) -> Result<Vec<GradeEntry>, Error> {
    let html = web.get_html(GRADES_PATH)?;
    parse_grades_html(&html)
}

pub(super) fn fetch_attendance(web: &mut Web) -> Result<Vec<AttendanceEntry>, Error> {
    let html = web.get_html(ATTENDANCE_PATH)?;
    parse_attendance_html(&html)
}

pub(super) fn parse_schedule_html(html: &str) -> Result<Vec<ScheduleEntry>, Error> {
    let table = select_table(
        html,
        &[
            &["kode", "code"],
            &["mata kuliah", "course"],
            &["kelas", "class"],
            &["hari", "day"],
            &["jam", "waktu", "time"],
            &["ruang", "room"],
            &["dosen", "lecturer"],
        ],
    )?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in table.rows {
        let code = &row[table.cols[0]];
        let name = &row[table.cols[1]];
        let day = &row[table.cols[3]];
        let time = &row[table.cols[4]];
        if code.is_empty() || name.is_empty() || day.is_empty() || time.is_empty() {
            return Err(Error::Upstream(
                "incomplete schedule row in SIMASTER web HTML",
            ));
        }
        entries.push(ScheduleEntry {
            course_code: code.clone(),
            course_name: name.clone(),
            class: row[table.cols[2]].clone(),
            day: day.clone(),
            time: time.clone(),
            room: row[table.cols[5]].clone(),
            lecturer: row[table.cols[6]].clone(),
        });
    }
    Ok(entries)
}

pub(super) fn parse_grades_html(html: &str) -> Result<Vec<GradeEntry>, Error> {
    let table = select_table(
        html,
        &[
            &["semester"],
            &["kode", "code"],
            &["mata kuliah", "course"],
            &["sks", "credits"],
            &["nilai", "grade"],
            &["bobot", "point"],
        ],
    )?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in table.rows {
        let semester = &row[table.cols[0]];
        let code = &row[table.cols[1]];
        let name = &row[table.cols[2]];
        if semester.is_empty() || code.is_empty() || name.is_empty() {
            return Err(Error::Upstream("incomplete grade row in SIMASTER web HTML"));
        }
        let credits: u8 = row[table.cols[3]]
            .parse()
            .map_err(|_| Error::Upstream("invalid credits in SIMASTER web HTML"))?;
        let raw_point = row[table.cols[5]].trim();
        let grade_point = if raw_point.is_empty() || raw_point == "-" {
            None
        } else {
            Some(
                parse_decimal(raw_point)
                    .ok_or(Error::Upstream("invalid grade point in SIMASTER web HTML"))?,
            )
        };
        entries.push(GradeEntry {
            semester: semester.clone(),
            course_code: code.clone(),
            course_name: name.clone(),
            credits,
            grade: row[table.cols[4]].clone(),
            grade_point,
        });
    }
    Ok(entries)
}

pub(super) fn parse_attendance_html(html: &str) -> Result<Vec<AttendanceEntry>, Error> {
    let table = select_table(
        html,
        &[
            &["kode", "code"],
            &["mata kuliah", "course"],
            &["hadir", "attended"],
            &["total"],
            &["persentase", "percentage", "%"],
        ],
    )?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in table.rows {
        let code = &row[table.cols[0]];
        let name = &row[table.cols[1]];
        if code.is_empty() || name.is_empty() {
            return Err(Error::Upstream(
                "incomplete attendance row in SIMASTER web HTML",
            ));
        }
        let attended: u32 = row[table.cols[2]]
            .parse()
            .map_err(|_| Error::Upstream("invalid attended count in SIMASTER web HTML"))?;
        let total: u32 = row[table.cols[3]]
            .parse()
            .map_err(|_| Error::Upstream("invalid total count in SIMASTER web HTML"))?;
        let percentage = parse_decimal(row[table.cols[4]].trim_end_matches('%').trim())
            .ok_or(Error::Upstream("invalid percentage in SIMASTER web HTML"))?;
        entries.push(AttendanceEntry {
            course_code: code.clone(),
            course_name: name.clone(),
            attended,
            total,
            percentage,
        });
    }
    Ok(entries)
}

struct ParsedTable {
    cols: Vec<usize>,
    rows: Vec<Vec<String>>,
}

fn select_table(html: &str, required_headers: &[&[&str]]) -> Result<ParsedTable, Error> {
    let document = Html::parse_document(html);
    let table_sel = Selector::parse("table").expect("valid selector");
    let header_sel = Selector::parse("thead tr th").expect("valid selector");
    let row_sel = Selector::parse("tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");

    for table in document.select(&table_sel) {
        let headers: Vec<String> = table
            .select(&header_sel)
            .map(|th| normalize_cell(th).to_ascii_lowercase())
            .collect();
        let Some(cols) = match_columns(&headers, required_headers) else {
            continue;
        };

        let mut rows = Vec::new();
        for tr in table.select(&row_sel) {
            let td_nodes: Vec<_> = tr.select(&cell_sel).collect();
            // DataTables and SIMASTER render empty states as a single spanning cell.
            if td_nodes.len() == 1 && td_nodes[0].attr("colspan").is_some() {
                continue;
            }
            if td_nodes.len() < headers.len() {
                return Err(Error::Upstream(
                    "unexpected row column count in SIMASTER web HTML",
                ));
            }
            rows.push(td_nodes.into_iter().map(normalize_cell).collect());
        }
        return Ok(ParsedTable { cols, rows });
    }

    Err(Error::Upstream(
        "expected data table missing from SIMASTER web HTML",
    ))
}

fn match_columns(headers: &[String], required: &[&[&str]]) -> Option<Vec<usize>> {
    let mut indices = Vec::with_capacity(required.len());
    for aliases in required {
        let idx = headers
            .iter()
            .position(|header| aliases.iter().any(|alias| header.contains(alias)))?;
        indices.push(idx);
    }
    Some(indices)
}

fn normalize_cell(el: ElementRef<'_>) -> String {
    el.text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_decimal(raw: &str) -> Option<f64> {
    raw.trim().replace(',', ".").parse::<f64>().ok()
}

fn normalize_day(day: &str) -> &'static str {
    match day.trim().to_ascii_lowercase().as_str() {
        "monday" | "senin" => "monday",
        "tuesday" | "selasa" => "tuesday",
        "wednesday" | "rabu" => "wednesday",
        "thursday" | "kamis" => "thursday",
        "friday" | "jumat" | "jum'at" => "friday",
        "saturday" | "sabtu" => "saturday",
        "sunday" | "minggu" => "sunday",
        _ => "",
    }
}
