//! SIMASTER web session HTML read adapter (`simaster.ugm.ac.id`).
//!
//! Provenance: page markup captured from a maintainer's own session on 2026-12-14
//! (issue #72); redacted copies live in `tests/fixtures/mock-web-*.html`.
//! Status: `unverified`, `live-tested: yes (manual capture)`.
//!
//! Surfaces (each `view` page renders the current semester):
//! - Schedule: `GET /akademik/mhs_jadwal_kuliah/view`
//! - Grades: `GET /akademik/mhs_khs/view`
//! - Attendance: `GET /akademik/mhs_kehadiran/view`

use scraper::{ElementRef, Html, Selector};

use crate::{
    Error,
    api::{AttendanceEntry, GradeEntry, ScheduleEntry},
    auth::web::Web,
};

const SCHEDULE_PATH: &str = "/akademik/mhs_jadwal_kuliah/view";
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
    Ok(fetch_schedule_week(web)?
        .into_iter()
        .filter(|entry| entry.day == weekday)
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

/// Parse the weekly schedule table.
///
/// The "Jadwal Kuliah" cell holds one `<day>, HH:MM-HH:MM Ruang <room>` line per
/// session, so a course yields one entry per session. Courses without sessions
/// (thesis, internship) are not on the timetable and yield none.
pub(super) fn parse_schedule_html(html: &str) -> Result<Vec<ScheduleEntry>, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        &document,
        &["kode", "mata kuliah", "pengajar", "jadwal kuliah"],
    )?;
    let mut entries = Vec::new();
    for row in &table.rows {
        let code = required(
            &row[table.cols[0]],
            "missing course code in SIMASTER web HTML",
        )?;
        let (name, class) = course_and_class(&row[table.cols[1]])?;
        let lecturer = row[table.cols[2]].join("; ");
        for session in &row[table.cols[3]] {
            let (day, rest) = session.split_once(", ").ok_or(Error::Upstream(
                "unexpected session format in SIMASTER web HTML",
            ))?;
            let (time, room) = rest.split_once(" Ruang ").ok_or(Error::Upstream(
                "unexpected session format in SIMASTER web HTML",
            ))?;
            entries.push(ScheduleEntry {
                course_code: code.to_owned(),
                course_name: name.to_owned(),
                class: class.to_owned(),
                day: english_day(day)?.to_owned(),
                time: time.to_owned(),
                room: room.to_owned(),
                lecturer: lecturer.clone(),
            });
        }
    }
    Ok(entries)
}

/// Parse the semester grades (KHS) table. Unpublished grades are `None`.
pub(super) fn parse_grades_html(html: &str) -> Result<Vec<GradeEntry>, Error> {
    let document = Html::parse_document(html);
    let semester = selected_semester(&document)?;
    let table = select_table(&document, &["kode", "mata kuliah", "sks", "nilai", "bobot"])?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let code = required(
            &row[table.cols[0]],
            "missing course code in SIMASTER web HTML",
        )?;
        let (name, _) = course_and_class(&row[table.cols[1]])?;
        let credits: u8 = required(&row[table.cols[2]], "missing credits in SIMASTER web HTML")?
            .parse()
            .map_err(|_| Error::Upstream("invalid credits in SIMASTER web HTML"))?;
        let grade = row[table.cols[3]].first().cloned();
        let grade_point = match row[table.cols[4]].first() {
            None => None,
            Some(raw) => Some(
                parse_decimal(raw)
                    .ok_or(Error::Upstream("invalid grade point in SIMASTER web HTML"))?,
            ),
        };
        if grade.is_some() != grade_point.is_some() {
            return Err(Error::Upstream("incomplete grade row in SIMASTER web HTML"));
        }
        entries.push(GradeEntry {
            semester: semester.clone(),
            course_code: code.to_owned(),
            course_name: name.to_owned(),
            credits,
            grade,
            grade_point,
        });
    }
    Ok(entries)
}

/// Parse the attendance table. Courses with no recorded meetings yield no entry.
pub(super) fn parse_attendance_html(html: &str) -> Result<Vec<AttendanceEntry>, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        &document,
        &[
            "kode",
            "mata kuliah",
            "jumlah pertemuan",
            "jumlah kehadiran",
            "persentase",
        ],
    )?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let code = required(
            &row[table.cols[0]],
            "missing course code in SIMASTER web HTML",
        )?;
        let name = required(
            &row[table.cols[1]],
            "missing course name in SIMASTER web HTML",
        )?;
        let counts = [
            row[table.cols[2]].first(),
            row[table.cols[3]].first(),
            row[table.cols[4]].first(),
        ];
        let [Some(total), Some(attended), Some(percentage)] = counts else {
            if counts.iter().all(Option::is_none) {
                continue;
            }
            return Err(Error::Upstream(
                "incomplete attendance row in SIMASTER web HTML",
            ));
        };
        entries.push(AttendanceEntry {
            course_code: code.to_owned(),
            course_name: name.to_owned(),
            attended: attended
                .parse()
                .map_err(|_| Error::Upstream("invalid attended count in SIMASTER web HTML"))?,
            total: total
                .parse()
                .map_err(|_| Error::Upstream("invalid meeting count in SIMASTER web HTML"))?,
            percentage: parse_decimal(percentage.trim_end_matches('%'))
                .ok_or(Error::Upstream("invalid percentage in SIMASTER web HTML"))?,
        });
    }
    Ok(entries)
}

/// A data table: each cell is its non-empty text lines (`<br>` splits lines).
struct ParsedTable {
    cols: Vec<usize>,
    rows: Vec<Vec<Vec<String>>>,
}

fn select_table(document: &Html, required_headers: &[&str]) -> Result<ParsedTable, Error> {
    let table_sel = Selector::parse("table").expect("valid selector");
    let header_sel = Selector::parse("thead th").expect("valid selector");
    let row_sel = Selector::parse("tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");

    for table in document.select(&table_sel) {
        let headers: Vec<String> = table
            .select(&header_sel)
            .map(|th| cell_lines(th).join(" ").to_lowercase())
            .collect();
        let Some(cols) = required_headers
            .iter()
            .map(|wanted| headers.iter().position(|header| header == wanted))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };

        let mut rows = Vec::new();
        for tr in table.select(&row_sel) {
            let cells: Vec<_> = tr.select(&cell_sel).collect();
            // Empty-state ("data tidak ditemukan") and total rows start with a spanning cell.
            if cells.first().is_some_and(|td| td.attr("colspan").is_some()) {
                continue;
            }
            if cells.len() != headers.len() {
                return Err(Error::Upstream(
                    "unexpected row column count in SIMASTER web HTML",
                ));
            }
            rows.push(cells.into_iter().map(cell_lines).collect());
        }
        return Ok(ParsedTable { cols, rows });
    }

    Err(Error::Upstream(
        "expected data table missing from SIMASTER web HTML",
    ))
}

fn cell_lines(el: ElementRef<'_>) -> Vec<String> {
    el.text()
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect()
}

fn required<'a>(cell: &'a [String], missing: &'static str) -> Result<&'a str, Error> {
    match cell {
        [value] => Ok(value),
        _ => Err(Error::Upstream(missing)),
    }
}

/// Split a `<b>name</b><br>Kelas: X` cell into the course name and class.
fn course_and_class(cell: &[String]) -> Result<(&str, &str), Error> {
    match cell {
        [name, class] => class
            .strip_prefix("Kelas: ")
            .map(|class| (name.as_str(), class))
            .ok_or(Error::Upstream(
                "unexpected course cell in SIMASTER web HTML",
            )),
        _ => Err(Error::Upstream(
            "unexpected course cell in SIMASTER web HTML",
        )),
    }
}

fn selected_semester(document: &Html) -> Result<String, Error> {
    let sel = Selector::parse("#sesiId option[selected]").expect("valid selector");
    document
        .select(&sel)
        .next()
        .map(|option| cell_lines(option).join(" "))
        .filter(|semester| !semester.is_empty())
        .ok_or(Error::Upstream(
            "selected semester missing from SIMASTER web HTML",
        ))
}

fn parse_decimal(raw: &str) -> Option<f64> {
    raw.trim().parse::<f64>().ok()
}

fn english_day(day: &str) -> Result<&'static str, Error> {
    match day {
        "Senin" => Ok("Monday"),
        "Selasa" => Ok("Tuesday"),
        "Rabu" => Ok("Wednesday"),
        "Kamis" => Ok("Thursday"),
        "Jumat" => Ok("Friday"),
        "Sabtu" => Ok("Saturday"),
        "Minggu" => Ok("Sunday"),
        _ => Err(Error::Upstream("unknown day name in SIMASTER web HTML")),
    }
}
