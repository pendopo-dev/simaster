//! SIMASTER web session HTML read adapter (`simaster.ugm.ac.id`).
//!
//! Provenance: page markup captured from a maintainer's own session on 2026-12-14
//! (issues #72 and #74); redacted copies live in `tests/fixtures/mock-web-*.html`.
//! Status: `unverified`, `live-tested: yes (manual capture)`.
//!
//! Surfaces (each `view` page renders the current semester; the `#sesiId`
//! option values are per-session tokens for the semester `content` fragments):
//! - Schedule: `GET /akademik/mhs_jadwal_kuliah/view`, `.../content_mingguan/{token}`
//! - Grades, IPS/IPK: `GET /akademik/mhs_khs/view`, `.../content/{token}`
//! - Attendance: `GET /akademik/mhs_kehadiran/view`, `.../content/{token}`
//! - Attendance meetings: `GET /akademik/mhs_kehadiran/detail/{token}` (linked per course)
//! - Exams: `GET /akademik/mhs_jadwal_ujian/view`, `.../content/{token}`
//! - Transcript: `GET /akademik/mhs_transkrip_sementara/view`

use jiff::civil::Date;
use scraper::{ElementRef, Html, Selector};

use crate::{
    Error,
    api::{
        AttendanceDetail, AttendanceEntry, CheckInMethod, ExamEntry, ExamKind, GradeEntry,
        GradeSummary, Meeting, MeetingStatus, ScheduleEntry, Transcript, TranscriptCourse,
    },
    auth::web::Web,
};

/// A page with a `#sesiId` semester selector and its per-semester fragment path.
struct SemesterPage {
    view: &'static str,
    content: &'static str,
}

const SCHEDULE: SemesterPage = SemesterPage {
    view: "/akademik/mhs_jadwal_kuliah/view",
    content: "/akademik/mhs_jadwal_kuliah/content_mingguan/",
};
const GRADES: SemesterPage = SemesterPage {
    view: "/akademik/mhs_khs/view",
    content: "/akademik/mhs_khs/content/",
};
const ATTENDANCE: SemesterPage = SemesterPage {
    view: "/akademik/mhs_kehadiran/view",
    content: "/akademik/mhs_kehadiran/content/",
};
const EXAMS: SemesterPage = SemesterPage {
    view: "/akademik/mhs_jadwal_ujian/view",
    content: "/akademik/mhs_jadwal_ujian/content/",
};
const TRANSCRIPT_PATH: &str = "/akademik/mhs_transkrip_sementara/view";
const ATTENDANCE_DETAIL_PATH: &str = "/akademik/mhs_kehadiran/detail/";

pub(super) fn fetch_schedule_week(
    web: &mut Web,
    semester: Option<&str>,
) -> Result<Vec<ScheduleEntry>, Error> {
    let (_, html) = fetch_semester(web, &SCHEDULE, semester)?;
    parse_schedule_html(&html)
}

pub(super) fn fetch_schedule_today_for_day(
    web: &mut Web,
    weekday: &str,
) -> Result<Vec<ScheduleEntry>, Error> {
    Ok(fetch_schedule_week(web, None)?
        .into_iter()
        .filter(|entry| entry.day == weekday)
        .collect())
}

pub(super) fn fetch_grades(
    web: &mut Web,
    semester: Option<&str>,
) -> Result<Vec<GradeEntry>, Error> {
    let (label, html) = fetch_semester(web, &GRADES, semester)?;
    parse_grades_html(&html, &label)
}

pub(super) fn fetch_grade_summary(
    web: &mut Web,
    semester: Option<&str>,
) -> Result<GradeSummary, Error> {
    let (label, html) = fetch_semester(web, &GRADES, semester)?;
    parse_grade_summary_html(&html, label)
}

pub(super) fn fetch_attendance(
    web: &mut Web,
    semester: Option<&str>,
) -> Result<Vec<AttendanceEntry>, Error> {
    let (_, html) = fetch_semester(web, &ATTENDANCE, semester)?;
    parse_attendance_html(&html)
}

pub(super) fn fetch_attendance_detail(
    web: &mut Web,
    course_code: &str,
    semester: Option<&str>,
) -> Result<AttendanceDetail, Error> {
    let (label, html) = fetch_semester(web, &ATTENDANCE, semester)?;
    let row = parse_attendance_rows(&html)?
        .into_iter()
        .find(|row| row.summary.course_code.eq_ignore_ascii_case(course_code))
        .ok_or_else(|| Error::NotFound(format!("course {course_code} is not in {label}")))?;
    if !row.recorded {
        return Err(Error::NotFound(format!(
            "no attendance is recorded for {course_code} in {label}"
        )));
    }
    let detail_path = row.detail_path.ok_or(Error::Upstream(
        "attendance detail link missing from SIMASTER web HTML",
    ))?;
    let meetings = parse_attendance_detail_html(&web.get_html(&detail_path)?)?;
    Ok(AttendanceDetail {
        summary: row.summary,
        class: row.class,
        meetings,
    })
}

pub(super) fn fetch_transcript(web: &mut Web) -> Result<Transcript, Error> {
    parse_transcript_html(&web.get_html(TRANSCRIPT_PATH)?)
}

pub(super) fn fetch_exams(web: &mut Web, semester: Option<&str>) -> Result<Vec<ExamEntry>, Error> {
    let (_, html) = fetch_semester(web, &EXAMS, semester)?;
    parse_exams_html(&html)
}

/// Fetch a page's HTML for one semester and return the semester label with it.
///
/// Without a label this is the `view` page (the current semester). With a
/// label, the matching `#sesiId` option is read from the `view` page just
/// fetched and its token selects the `content` fragment. The token is used for
/// this one request only and never stored or logged.
fn fetch_semester(
    web: &mut Web,
    page: &SemesterPage,
    semester: Option<&str>,
) -> Result<(String, String), Error> {
    let view = web.get_html(page.view)?;
    let options = semester_options(&Html::parse_document(&view))?;
    let Some(wanted) = semester else {
        let current = options
            .into_iter()
            .find(|option| option.selected)
            .ok_or(Error::Upstream(
                "selected semester missing from SIMASTER web HTML",
            ))?;
        return Ok((current.label, view));
    };
    let wanted_key = semester_key(wanted);
    let Some(option) = options
        .iter()
        .find(|option| semester_key(&option.label) == wanted_key)
    else {
        let available: Vec<_> = options.iter().map(|option| option.label.as_str()).collect();
        return Err(Error::NotFound(format!(
            "semester \"{wanted}\" is not available; choose one of: {}",
            available.join(", ")
        )));
    };
    let html = web.get_html(&format!("{}{}", page.content, option.token))?;
    Ok((option.label.clone(), html))
}

struct SemesterOption {
    label: String,
    token: String,
    selected: bool,
}

fn semester_options(document: &Html) -> Result<Vec<SemesterOption>, Error> {
    let sel = Selector::parse("#sesiId option[value]").expect("valid selector");
    let options: Vec<_> = document
        .select(&sel)
        .filter_map(|option| {
            let token = option.attr("value").filter(|token| !token.is_empty())?;
            Some(SemesterOption {
                label: cell_lines(option).join(" "),
                token: token.to_owned(),
                selected: option.attr("selected").is_some(),
            })
        })
        .collect();
    if options.is_empty() {
        return Err(Error::Upstream(
            "semester selector missing from SIMASTER web HTML",
        ));
    }
    Ok(options)
}

/// Normalize a semester label so `gasal 2024/2025` matches `Semester Gasal 2024/2025`.
fn semester_key(label: &str) -> String {
    let key = label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    match key.strip_prefix("semester ") {
        Some(rest) => rest.to_owned(),
        None => key,
    }
}

/// Parse the weekly schedule table.
///
/// The "Jadwal Kuliah" cell holds one `<day>, HH:MM-HH:MM Ruang <room>` line per
/// session, so a course yields one entry per session. Courses without sessions
/// (thesis, internship) are not on the timetable and yield none.
pub(super) fn parse_schedule_html(html: &str) -> Result<Vec<ScheduleEntry>, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        document.root_element(),
        &["kode", "mata kuliah", "pengajar", "jadwal kuliah"],
    )?;
    let mut entries = Vec::new();
    for row in &table.rows {
        let code = required(
            &row[table.cols[0]].lines,
            "missing course code in SIMASTER web HTML",
        )?;
        let (name, class) = course_and_class(&row[table.cols[1]].lines)?;
        let lecturer = row[table.cols[2]].lines.join("; ");
        for session in &row[table.cols[3]].lines {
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
pub(super) fn parse_grades_html(html: &str, semester: &str) -> Result<Vec<GradeEntry>, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        document.root_element(),
        &["kode", "mata kuliah", "sks", "nilai", "bobot"],
    )?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let course = graded_course(row, &table.cols)?;
        let grade_point = match row[table.cols[4]].lines.first() {
            None => None,
            Some(raw) => Some(
                parse_decimal(raw)
                    .ok_or(Error::Upstream("invalid grade point in SIMASTER web HTML"))?,
            ),
        };
        if course.grade.is_some() != grade_point.is_some() {
            return Err(Error::Upstream("incomplete grade row in SIMASTER web HTML"));
        }
        entries.push(GradeEntry {
            semester: semester.to_owned(),
            course_code: course.course_code,
            course_name: course.course_name,
            credits: course.credits,
            grade: course.grade,
            grade_point,
        });
    }
    Ok(entries)
}

/// Read the code, name, credits, and grade columns (`cols[0..4]`) of a grades row.
fn graded_course(row: &[Cell], cols: &[usize]) -> Result<TranscriptCourse, Error> {
    let code = required(
        &row[cols[0]].lines,
        "missing course code in SIMASTER web HTML",
    )?;
    let (name, _) = course_and_class(&row[cols[1]].lines)?;
    Ok(TranscriptCourse {
        course_code: code.to_owned(),
        course_name: name.to_owned(),
        credits: parse_credits(&row[cols[2]].lines)?,
        grade: row[cols[3]].lines.first().cloned(),
    })
}

/// Parse the IPS and IPK lines printed under the KHS table.
pub(super) fn parse_grade_summary_html(
    html: &str,
    semester: String,
) -> Result<GradeSummary, Error> {
    let document = Html::parse_document(html);
    let ips = index_line(&document, IPS_PREFIX)?;
    let ipk = index_line(&document, IPK_PREFIX)?;
    Ok(GradeSummary {
        semester,
        semester_grade_points: ips.map(|score| score.grade_points),
        semester_credits: ips.map(|score| score.credits),
        ips: ips.map(|score| score.value),
        cumulative_grade_points: ipk.map(|score| score.grade_points),
        cumulative_credits: ipk.map(|score| score.credits),
        ipk: ipk.map(|score| score.value),
    })
}

/// Parse the attendance table. Courses with no recorded meetings yield no entry.
pub(super) fn parse_attendance_html(html: &str) -> Result<Vec<AttendanceEntry>, Error> {
    Ok(parse_attendance_rows(html)?
        .into_iter()
        .filter(|row| row.recorded)
        .map(|row| row.summary)
        .collect())
}

/// One attendance table row; counts are zero when `recorded` is false.
struct AttendanceRow {
    summary: AttendanceEntry,
    class: String,
    recorded: bool,
    detail_path: Option<String>,
}

fn parse_attendance_rows(html: &str) -> Result<Vec<AttendanceRow>, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        document.root_element(),
        &[
            "kode",
            "mata kuliah",
            "kelas",
            "jumlah pertemuan",
            "jumlah kehadiran",
            "persentase",
            "detail",
        ],
    )?;
    let mut rows = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let code = required(
            &row[table.cols[0]].lines,
            "missing course code in SIMASTER web HTML",
        )?;
        let name = required(
            &row[table.cols[1]].lines,
            "missing course name in SIMASTER web HTML",
        )?;
        let class = required(
            &row[table.cols[2]].lines,
            "missing class in SIMASTER web HTML",
        )?;
        let counts = [
            row[table.cols[3]].lines.first(),
            row[table.cols[4]].lines.first(),
            row[table.cols[5]].lines.first(),
        ];
        let (attended, total, percentage) = match counts {
            [Some(total), Some(attended), Some(percentage)] => (
                attended
                    .parse()
                    .map_err(|_| Error::Upstream("invalid attended count in SIMASTER web HTML"))?,
                total
                    .parse()
                    .map_err(|_| Error::Upstream("invalid meeting count in SIMASTER web HTML"))?,
                parse_decimal(percentage.trim_end_matches('%'))
                    .ok_or(Error::Upstream("invalid percentage in SIMASTER web HTML"))?,
            ),
            [None, None, None] => (0, 0, 0.0),
            _ => {
                return Err(Error::Upstream(
                    "incomplete attendance row in SIMASTER web HTML",
                ));
            }
        };
        let detail_path = row[table.cols[6]].href.as_deref().and_then(|href| {
            href.find(ATTENDANCE_DETAIL_PATH)
                .map(|at| href[at..].to_owned())
        });
        rows.push(AttendanceRow {
            summary: AttendanceEntry {
                course_code: code.to_owned(),
                course_name: name.to_owned(),
                attended,
                total,
                percentage,
            },
            class: class.to_owned(),
            recorded: counts[0].is_some(),
            detail_path,
        });
    }
    Ok(rows)
}

/// Parse the per-meeting attendance table of one course.
pub(super) fn parse_attendance_detail_html(html: &str) -> Result<Vec<Meeting>, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        document.root_element(),
        &[
            "pertemuan ke",
            "tanggal",
            "mulai",
            "selesai",
            "ruang",
            "jam masuk",
            "status",
            "keterangan",
        ],
    )?;
    let mut meetings = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let cell = |index: usize| &row[table.cols[index]].lines;
        let meeting = required(cell(0), "missing meeting number in SIMASTER web HTML")?
            .parse()
            .map_err(|_| Error::Upstream("invalid meeting number in SIMASTER web HTML"))?;
        let date = iso_date(required(
            cell(1),
            "missing meeting date in SIMASTER web HTML",
        )?)?;
        let start = required(cell(2), "missing meeting time in SIMASTER web HTML")?;
        let end = required(cell(3), "missing meeting time in SIMASTER web HTML")?;
        let (status, method) = match cell(6).first().map(String::as_str) {
            None => (MeetingStatus::NotRecorded, None),
            Some("QR") => (MeetingStatus::Present, Some(CheckInMethod::Qr)),
            Some("Ditambah Dosen") => (MeetingStatus::Present, Some(CheckInMethod::Lecturer)),
            Some("Ditambah Admin") => (MeetingStatus::Present, Some(CheckInMethod::Admin)),
            Some("Ijin") => (MeetingStatus::Excused, None),
            Some("Dihapus Dosen") => (MeetingStatus::Removed, None),
            Some(_) => {
                return Err(Error::Upstream(
                    "unknown attendance status in SIMASTER web HTML",
                ));
            }
        };
        meetings.push(Meeting {
            meeting,
            date,
            time: format!("{start}-{end}"),
            room: cell(4).join(" "),
            status,
            method,
            check_in: cell(5).first().cloned(),
            note: Some(cell(7).join(" ")).filter(|note| !note.is_empty()),
        });
    }
    Ok(meetings)
}

/// Parse the provisional transcript table and its IPK line.
pub(super) fn parse_transcript_html(html: &str) -> Result<Transcript, Error> {
    let document = Html::parse_document(html);
    let table = select_table(
        document.root_element(),
        &["kode", "mata kuliah", "sks", "nilai"],
    )?;
    let courses = table
        .rows
        .iter()
        .map(|row| graded_course(row, &table.cols))
        .collect::<Result<Vec<_>, _>>()?;
    let ipk = index_line(&document, IPK_PREFIX)?;
    Ok(Transcript {
        credits: ipk.map(|score| score.credits),
        grade_points: ipk.map(|score| score.grade_points),
        ipk: ipk.map(|score| score.value),
        courses,
    })
}

/// Parse the midterm and final exam tables. Courses without an exam date yield no entry.
///
/// Each table follows its own heading block (`Jadwal Ujian Tengah Semester`
/// or `Jadwal Ujian Akhir Semester`) in document order. Both sections must be present.
pub(super) fn parse_exams_html(html: &str) -> Result<Vec<ExamEntry>, Error> {
    let document = Html::parse_document(html);
    let block_sel = Selector::parse("div.col-md-12").expect("valid selector");
    let mut entries = Vec::new();
    let mut kind = None;
    let (mut midterm, mut final_exam) = (false, false);
    for block in document.select(&block_sel) {
        match cell_lines(block).join(" ").as_str() {
            "Jadwal Ujian Tengah Semester" => kind = Some(ExamKind::Midterm),
            "Jadwal Ujian Akhir Semester" => kind = Some(ExamKind::Final),
            _ => {
                let Some(kind) = kind.take() else {
                    continue;
                };
                match kind {
                    ExamKind::Midterm => midterm = true,
                    ExamKind::Final => final_exam = true,
                }
                entries.extend(parse_exam_table(block, kind)?);
            }
        }
    }
    if !(midterm && final_exam) {
        return Err(Error::Upstream(
            "exam schedule sections missing from SIMASTER web HTML",
        ));
    }
    Ok(entries)
}

fn parse_exam_table(block: ElementRef<'_>, kind: ExamKind) -> Result<Vec<ExamEntry>, Error> {
    let table = select_table(
        block,
        &[
            "kode",
            "mata kuliah",
            "kelas",
            "tanggal",
            "jam",
            "ruang",
            "no kursi",
        ],
    )?;
    let mut entries = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let cell = |index: usize| &row[table.cols[index]].lines;
        let Some(date) = cell(3).first() else {
            continue;
        };
        entries.push(ExamEntry {
            course_code: required(cell(0), "missing course code in SIMASTER web HTML")?.to_owned(),
            course_name: required(cell(1), "missing course name in SIMASTER web HTML")?.to_owned(),
            class: required(cell(2), "missing class in SIMASTER web HTML")?.to_owned(),
            kind,
            date: iso_date(date)?,
            time: required(cell(4), "missing exam time in SIMASTER web HTML")?.to_owned(),
            room: required(cell(5), "missing exam room in SIMASTER web HTML")?.to_owned(),
            seat: cell(6).first().cloned(),
        });
    }
    Ok(entries)
}

const IPS_PREFIX: &str = "Indeks Prestasi Sementara (IPS) =";
const IPK_PREFIX: &str = "Indeks Prestasi Kumulatif (IPK) =";

/// An `<points>/<credits> = <index>` line under a grades table.
#[derive(Clone, Copy)]
struct IndexScore {
    grade_points: f64,
    credits: u32,
    value: f64,
}

/// Find the `<prefix> <points>/<credits> = <index>` line; `None` when printed empty (`= / =`).
fn index_line(document: &Html, prefix: &str) -> Result<Option<IndexScore>, Error> {
    let sel = Selector::parse("div").expect("valid selector");
    let line = document
        .select(&sel)
        .map(cell_lines)
        .find_map(|lines| match lines.as_slice() {
            [line] => line.strip_prefix(prefix).map(|rest| rest.trim().to_owned()),
            _ => None,
        })
        .ok_or(Error::Upstream(
            "grade index line missing from SIMASTER web HTML",
        ))?;
    if line == "/ =" {
        return Ok(None);
    }
    let invalid = || Error::Upstream("invalid grade index line in SIMASTER web HTML");
    let (ratio, value) = line.split_once(" = ").ok_or_else(invalid)?;
    let (grade_points, credits) = ratio.split_once('/').ok_or_else(invalid)?;
    Ok(Some(IndexScore {
        grade_points: parse_decimal(grade_points).ok_or_else(invalid)?,
        credits: credits.trim().parse().map_err(|_| invalid())?,
        value: parse_decimal(value).ok_or_else(invalid)?,
    }))
}

/// A data table: each cell is its non-empty text lines (`<br>` splits lines).
struct ParsedTable {
    cols: Vec<usize>,
    rows: Vec<Vec<Cell>>,
}

struct Cell {
    lines: Vec<String>,
    /// The first link target in the cell.
    href: Option<String>,
}

fn select_table(scope: ElementRef<'_>, required_headers: &[&str]) -> Result<ParsedTable, Error> {
    let table_sel = Selector::parse("table").expect("valid selector");
    let header_sel = Selector::parse("thead th").expect("valid selector");
    let row_sel = Selector::parse("tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");
    let link_sel = Selector::parse("a[href]").expect("valid selector");

    for table in scope.select(&table_sel) {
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
            rows.push(
                cells
                    .into_iter()
                    .map(|td| Cell {
                        lines: cell_lines(td),
                        href: td
                            .select(&link_sel)
                            .next()
                            .and_then(|link| link.attr("href"))
                            .map(str::to_owned),
                    })
                    .collect(),
            );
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

fn parse_credits(cell: &[String]) -> Result<u8, Error> {
    required(cell, "missing credits in SIMASTER web HTML")?
        .parse()
        .map_err(|_| Error::Upstream("invalid credits in SIMASTER web HTML"))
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

fn parse_decimal(raw: &str) -> Option<f64> {
    raw.trim().parse::<f64>().ok()
}

/// Convert `2 Oktober 2024` or `Jumat, 16 Agustus 2024` to `2024-10-02`.
fn iso_date(raw: &str) -> Result<String, Error> {
    let invalid = || Error::Upstream("unexpected date format in SIMASTER web HTML");
    let raw = raw.split_once(", ").map_or(raw, |(_, date)| date);
    let [day, month, year] = raw.split(' ').collect::<Vec<_>>()[..] else {
        return Err(invalid());
    };
    let month = match month {
        "Januari" => 1,
        "Februari" => 2,
        "Maret" => 3,
        "April" => 4,
        "Mei" => 5,
        "Juni" => 6,
        "Juli" => 7,
        "Agustus" => 8,
        "September" => 9,
        "Oktober" => 10,
        "November" => 11,
        "Desember" => 12,
        _ => return Err(invalid()),
    };
    let date = Date::new(
        year.parse().map_err(|_| invalid())?,
        month,
        day.parse().map_err(|_| invalid())?,
    )
    .map_err(|_| invalid())?;
    Ok(date.to_string())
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
