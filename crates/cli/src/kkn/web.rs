//! SIMASTER web session adapter for the KKN logbook (`simaster.ugm.ac.id`).
//!
//! Provenance: prior-art client `Andhiki/sedang-kkn` (`src/utils/kkn.py`), read
//! on 2026-12-24. Fixtures in `tests/fixtures/mock-kkn-*` are synthetic pages
//! built from the selectors that client uses, not captures.
//! Status: `unverified`. `live-tested`: reading the logbook on 2026-12-24;
//! forms and writes never.
//!
//! Surfaces, all under `/kkn/kkn` (links carry opaque ids, so they are read
//! from the page before and never stored):
//! - Landing page: links to `logbook_program/...`
//! - Program list: `POST logbook_program_data/...` (DataTables JSON)
//! - Program logbook: `GET logbook_program_rpp/...`
//! - Entry and activity forms: the `Tambah` and `Ubah` links
//! - Activity attendance: `POST logbook_kegiatan_presensi`

use jiff::civil::{Date, DateTime, Time};
use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;

use crate::{
    Error,
    api::web::{cell_lines, iso_date},
    auth::web::Web,
    kkn::{
        Activity, ActivityRef, ActivityTarget, AssistedEntry, Coordinates, Entry, EntryRef,
        EntryTarget, Logbook, Member, Program, ProgramRef, form::Form,
    },
};

const LANDING: &str = "/kkn/kkn";
const PROGRAM_DATA: &str = "/kkn/kkn/logbook_program_data/";
const ATTENDANCE: &str = "/kkn/kkn/logbook_kegiatan_presensi";
const NOT_ATTENDED: &str = "Belum Presensi";
const APPROVED: &str = "Persetujuan DPL";

pub(super) const TITLE: &str = "dParam[judul]";
pub(super) const DATE: &str = "dParam[pelaksanaan]";
pub(super) const LOCATION: &str = "dParam[lokasi]";
pub(super) const MEMBERS: &str = "dParam[anggotaUnit][]";
pub(super) const AUDIENCE: &str = "dParam[sasaran]";
pub(super) const DESCRIPTION: &str = "dParam[deskripsi]";
pub(super) const RESULT: &str = "dParam[hasilKegiatan]";
pub(super) const DURATION: &str = "dParam[durasi]";
pub(super) const PARTICIPANTS: &str = "dParam[jumPeserta]";
pub(super) const PARTICIPANT_HOURS_VALUE: &str = "dParam[jok]";
pub(super) const BUDGET: &str = "dParam[jumDanaMulti][]";
pub(super) const FUNDING_SOURCE: &str = "dParam[sumberDanaMulti][]";
pub(super) const OTHER_FUNDING_SOURCE: &str = "dParam[sumberDanaLainMulti][]";
pub(super) const FUNDING_SOURCE_UGM: &str = "1";

/// A row of the program list.
struct ProgramRow {
    title: String,
    /// Missing until SIMASTER opens the program's logbook.
    link: Option<String>,
}

pub(super) fn fetch_logbook(web: &mut Web) -> Result<Logbook, Error> {
    let mut programs = Vec::new();
    let mut assisted = None;
    for (index, row) in fetch_programs(web)?.into_iter().enumerate() {
        let program = ProgramRef(index + 1);
        let entries = match &row.link {
            Some(link) => {
                let document = Html::parse_document(&web.get_html(link)?);
                // Every program page repeats the same list of assisted programs.
                if assisted.is_none() {
                    assisted = Some(parse_assisted(&document)?);
                }
                parse_entries(&document, program)?
            }
            None => Vec::new(),
        };
        programs.push(Program {
            r#ref: program,
            title: row.title,
            entries,
        });
    }
    Ok(Logbook {
        programs,
        assisted: assisted.unwrap_or_default(),
    })
}

pub(super) fn fetch_entry_form(
    web: &mut Web,
    target: EntryTarget,
) -> Result<(Form, Vec<Member>), Error> {
    let link = match target {
        EntryTarget::New(program) => {
            add_link(&fetch_program_page(web, program)?).ok_or_else(|| {
                Error::InvalidInput(format!(
                    "program {program} is closed for new entries, so it has no entry form or groupmate list"
                ))
            })?
        }
        EntryTarget::Existing(entry) => find_entry(web, entry)?.edit_link.ok_or_else(|| {
            Error::InvalidInput(format!("SIMASTER does not allow editing entry {entry}"))
        })?,
    };
    let document = Html::parse_document(&web.get_html(&link)?);
    Ok((
        Form::containing(&document, TITLE)?,
        parse_members(&document),
    ))
}

pub(super) fn fetch_activity_form(web: &mut Web, target: ActivityTarget) -> Result<Form, Error> {
    let link = match target {
        ActivityTarget::New(entry) => {
            let closed =
                || Error::InvalidInput(format!("entry {entry} is closed for new activities"));
            let activities = find_entry(web, entry)?.activities_link.ok_or_else(closed)?;
            add_link(&Html::parse_document(&web.get_html(&activities)?)).ok_or_else(closed)?
        }
        ActivityTarget::Existing { entry, activity } => find_entry(web, entry)?
            .activities
            .into_iter()
            .nth(activity - 1)
            .ok_or_else(|| Error::NotFound(format!("entry {entry} has no activity {activity}")))?
            .edit_link
            .ok_or_else(|| {
                Error::InvalidInput(format!("SIMASTER does not allow editing activity {target}"))
            })?,
    };
    Form::containing(&Html::parse_document(&web.get_html(&link)?), TITLE)
}

pub(super) fn submit_form(web: &mut Web, form: &Form) -> Result<(), Error> {
    check_saved(&web.post_form(&form.action, &form.pairs())?)
}

pub(super) fn post_attendance(
    web: &mut Web,
    link: &str,
    location: Coordinates,
) -> Result<(), Error> {
    // The link ends in the five ids the attendance form posts.
    let parts: Vec<_> = link.split('/').filter(|part| !part.is_empty()).collect();
    let [.., timeline, kind, plan, activity, program] = parts[..] else {
        return Err(Error::Upstream(
            "unexpected attendance link in SIMASTER web HTML",
        ));
    };
    let token = web.csrf_token().ok_or(Error::Upstream(
        "CSRF cookie missing from SIMASTER web response",
    ))?;
    let (latitude, longitude) = (
        location.latitude.to_string(),
        location.longitude.to_string(),
    );
    let body = web.post_form(
        ATTENDANCE,
        &[
            ("timelineId", timeline),
            ("rppJenisProgram", kind),
            ("rppMhsId", plan),
            ("kegiatanMhsId", activity),
            ("programMhsId", program),
            ("agreement", "1"),
            ("latitude", &latitude),
            // SIMASTER's own spelling.
            ("longtitude", &longitude),
            ("simasterUGM_token", &token),
        ],
    )?;
    check_saved(&body)
}

fn check_saved(body: &str) -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Reply {
        status: String,
        msg: Option<String>,
    }

    let reply: Reply = serde_json::from_str(body).map_err(|_| {
        Error::Upstream("SIMASTER did not confirm the change; check the logbook before retrying")
    })?;
    if reply.status == "success" {
        return Ok(());
    }
    Err(Error::Rejected(
        reply.msg.unwrap_or_else(|| "no reason given".to_owned()),
    ))
}

fn fetch_programs(web: &mut Web) -> Result<Vec<ProgramRow>, Error> {
    #[derive(Deserialize)]
    struct Listing {
        data: Vec<Row>,
        csrf_value: Option<String>,
    }
    #[derive(Deserialize)]
    struct Row {
        program_mhs_judul: String,
        action: String,
    }

    let landing = web.get_html(LANDING)?;
    let logbook = logbook_link(&landing)
        .ok_or_else(|| Error::NotFound("this account has no KKN logbook".to_owned()))?;
    let page = web.get_html(&logbook)?;
    let data_url = quoted(&page, PROGRAM_DATA).ok_or(Error::Upstream(
        "program list address missing from SIMASTER web HTML",
    ))?;
    let token = web.csrf_token().ok_or(Error::Upstream(
        "CSRF cookie missing from SIMASTER web response",
    ))?;
    let query = program_query(&token);
    let query: Vec<_> = query
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let listing: Listing = serde_json::from_str(&web.post_form(data_url, &query)?)
        .map_err(|_| Error::Upstream("unexpected program list from SIMASTER web"))?;
    if let Some(token) = &listing.csrf_value {
        web.set_csrf_token(token)?;
    }
    let link_sel = Selector::parse("a[href*='logbook_program_rpp']").expect("valid selector");
    Ok(listing
        .data
        .into_iter()
        .map(|row| ProgramRow {
            title: row.program_mhs_judul,
            link: Html::parse_fragment(&row.action)
                .select(&link_sel)
                .next()
                .and_then(|link| link.attr("href"))
                .map(str::to_owned),
        })
        .collect())
}

/// The DataTables request the program page sends for its first 25 rows.
fn program_query(token: &str) -> Vec<(String, String)> {
    let mut query: Vec<(String, String)> = [
        ("draw", "1"),
        ("start", "0"),
        ("length", "25"),
        ("search[value]", ""),
        ("search[regex]", "false"),
        ("dt", "{}"),
        ("simasterUGM_token", token),
    ]
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .into();
    let columns = [
        ("no", "false"),
        ("program_nama", "true"),
        ("program_mhs_judul", "true"),
        ("program_jenis_id", "true"),
        ("program_mhs_keberlanjutan", "true"),
        ("status_nama", "true"),
        ("action", "false"),
    ];
    for (index, (data, sortable)) in columns.into_iter().enumerate() {
        for (key, value) in [
            ("[data]", data),
            ("[name]", ""),
            ("[searchable]", sortable),
            ("[orderable]", sortable),
            ("[search][value]", ""),
            ("[search][regex]", "false"),
        ] {
            query.push((format!("columns[{index}]{key}"), value.to_owned()));
        }
    }
    query
}

fn fetch_program_page(web: &mut Web, program: ProgramRef) -> Result<Html, Error> {
    let row = fetch_programs(web)?
        .into_iter()
        .nth(program.0 - 1)
        .ok_or_else(|| Error::NotFound(format!("there is no KKN program {program}")))?;
    let link = row.link.ok_or_else(|| {
        Error::InvalidInput(format!("the logbook of program {program} is not open yet"))
    })?;
    Ok(Html::parse_document(&web.get_html(&link)?))
}

fn find_entry(web: &mut Web, entry: EntryRef) -> Result<Entry, Error> {
    parse_entries(&fetch_program_page(web, entry.program)?, entry.program)?
        .into_iter()
        .nth(entry.entry - 1)
        .ok_or_else(|| Error::NotFound(format!("there is no logbook entry {entry}")))
}

fn logbook_link(html: &str) -> Option<String> {
    let sel = Selector::parse("a[href*='logbook_program']").expect("valid selector");
    Html::parse_document(html)
        .select(&sel)
        .find(|link| text(*link).contains("Pelaksanaan Program"))
        .and_then(|link| link.attr("href"))
        .map(str::to_owned)
}

fn add_link(document: &Html) -> Option<String> {
    let sel = Selector::parse("a[title='Tambah'][href]").expect("valid selector");
    document
        .select(&sel)
        .next()
        .and_then(|link| link.attr("href"))
        .map(str::to_owned)
}

/// The quoted string in an inline script that contains `marker`.
fn quoted<'a>(html: &'a str, marker: &str) -> Option<&'a str> {
    let at = html.find(marker)?;
    let start = html[..at].rfind(['"', '\''])? + 1;
    let end = at + html[at..].find(['"', '\''])?;
    Some(&html[start..end])
}

/// Parse a program's entries. An activity row follows its entry and has an
/// empty first cell.
fn parse_entries(document: &Html, program: ProgramRef) -> Result<Vec<Entry>, Error> {
    let table_sel = Selector::parse("table#datatables2").expect("valid selector");
    let row_sel = Selector::parse("tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");
    let activities_sel = Selector::parse("a[href*='logbook_kegiatan']").expect("valid selector");
    let table = document.select(&table_sel).next().ok_or(Error::Upstream(
        "logbook table missing from SIMASTER web HTML",
    ))?;
    let mut entries: Vec<Entry> = Vec::new();
    for row in table.select(&row_sel) {
        let cells: Vec<_> = row.select(&cell_sel).collect();
        let numbered = cells.first().is_some_and(|cell| !text(*cell).is_empty());
        if numbered && cells.len() == 5 {
            let edit_link = edit_link(cells[4]);
            entries.push(Entry {
                r#ref: EntryRef {
                    program,
                    entry: entries.len() + 1,
                },
                title: text(cells[1]),
                date: iso_date(&text(cells[2])).ok(),
                location: text(cells[3]),
                editable: edit_link.is_some(),
                activities: Vec::new(),
                activities_link: cells[4]
                    .select(&activities_sel)
                    .next()
                    .and_then(|link| link.attr("href"))
                    .map(str::to_owned),
                edit_link,
            });
        } else if !numbered
            && cells.len() >= 2
            && let Some(entry) = entries.last_mut()
        {
            let position = ActivityRef::Own {
                entry: entry.r#ref,
                activity: entry.activities.len() + 1,
            };
            entry.activities.push(parse_activity(cells[1], position));
        }
    }
    Ok(entries)
}

/// Parse the assisted-program panel. A page without one means nothing to assist.
fn parse_assisted(document: &Html) -> Result<Vec<AssistedEntry>, Error> {
    let panel_sel = Selector::parse("div.panel").expect("valid selector");
    let heading_sel =
        Selector::parse("div.panel-heading span.panel-title").expect("valid selector");
    let row_sel = Selector::parse("table tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");
    let Some(panel) = document.select(&panel_sel).find(|panel| {
        panel
            .select(&heading_sel)
            .next()
            .is_some_and(|heading| text(heading).contains("Program Bantu"))
    }) else {
        return Ok(Vec::new());
    };
    let mut entries: Vec<AssistedEntry> = Vec::new();
    for row in panel.select(&row_sel) {
        let cells: Vec<_> = row.select(&cell_sel).collect();
        let numbered = cells.first().is_some_and(|cell| !text(*cell).is_empty());
        if numbered && cells.len() == 6 {
            entries.push(AssistedEntry {
                r#ref: format!("a{}", entries.len() + 1),
                title: text(cells[1]),
                coordinator: text(cells[3]),
                date: iso_date(&text(cells[4])).ok(),
                location: text(cells[5]),
                activities: Vec::new(),
            });
        } else if !numbered && cells.len() == 2 {
            let position = ActivityRef::Assisted {
                entry: entries.len(),
                activity: 0,
            };
            let entry = entries.last_mut().ok_or(Error::Upstream(
                "assisted activity without an entry in SIMASTER web HTML",
            ))?;
            entry.activities.push(parse_activity(cells[1], position));
        }
    }
    // SIMASTER lists an entry's assisted activities in a different order on each
    // request, so number them by schedule. Otherwise a ref could name another activity.
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.activities.sort_by(|a, b| {
            (a.starts_at, &a.time, &a.title).cmp(&(b.starts_at, &b.time, &b.title))
        });
        for (position, activity) in entry.activities.iter_mut().enumerate() {
            activity.r#ref = ActivityRef::Assisted {
                entry: index + 1,
                activity: position + 1,
            };
        }
    }
    Ok(entries)
}

/// Parse an activity cell: `<title> (<date> HH:MM - HH:MM WIB) [<duration>]`,
/// plus a status label and action links.
fn parse_activity(cell: ElementRef<'_>, position: ActivityRef) -> Activity {
    let label_sel = Selector::parse("span.label").expect("valid selector");
    let attend_sel = Selector::parse("span.pull-right a[ajaxify]").expect("valid selector");
    let status = cell
        .select(&label_sel)
        .next()
        .map(text)
        .filter(|status| !status.is_empty())
        .unwrap_or_else(|| NOT_ATTENDED.to_owned());
    let attendance_link = cell
        .select(&attend_sel)
        .next()
        .and_then(|link| link.attr("ajaxify"))
        .map(str::to_owned);
    let edit_link = edit_link(cell);
    let description = description(cell);
    let (title, schedule, duration) = split_description(&description);
    let schedule = schedule.and_then(parse_schedule);
    Activity {
        r#ref: position,
        title: title.to_owned(),
        date: schedule.map(|(date, _, _)| date.to_string()),
        time: schedule.map(|(_, start, end)| {
            let start = start.strftime("%H:%M");
            end.map_or_else(
                || start.to_string(),
                |end| format!("{start}-{}", end.strftime("%H:%M")),
            )
        }),
        duration_minutes: duration.and_then(parse_minutes),
        attended: status.contains("Sudah Presensi"),
        approved: status == APPROVED,
        attendable: attendance_link.is_some(),
        editable: edit_link.is_some(),
        status,
        starts_at: schedule.map(|(date, start, _)| DateTime::from_parts(date, start)),
        attendance_link,
        edit_link,
    }
}

/// The cell's text without the status label and action links.
fn description(cell: ElementRef<'_>) -> String {
    let words: Vec<_> = cell
        .descendants()
        .filter_map(|node| {
            let text = node.value().as_text()?;
            let action = node.ancestors().filter_map(ElementRef::wrap).any(|parent| {
                let mut classes = parent.value().classes();
                parent.value().name() == "span"
                    && classes.any(|class| class == "label" || class == "pull-right")
            });
            (!action).then_some(&**text)
        })
        .flat_map(str::split_whitespace)
        .collect();
    words.join(" ")
}

fn split_description(text: &str) -> (&str, Option<&str>, Option<&str>) {
    let parts = || {
        let (rest, duration) = text.rsplit_once('[')?;
        let (duration, _) = duration.split_once(']')?;
        let (title, schedule) = rest.trim_end().strip_suffix(')')?.rsplit_once('(')?;
        Some((title.trim_end(), Some(schedule), Some(duration)))
    };
    parts().unwrap_or((text, None, None))
}

/// Parse `2 Juli 2026 07:00 - 08:00 WIB`; the end time can be missing.
fn parse_schedule(raw: &str) -> Option<(Date, Time, Option<Time>)> {
    let first_time = raw.find(':')?.checked_sub(2)?;
    let (date, times) = raw.split_at_checked(first_time)?;
    let mut times = times
        .split(|c: char| !(c.is_ascii_digit() || c == ':'))
        .filter(|part| part.contains(':'))
        .map(|part| Time::strptime("%H:%M", part).ok());
    let date = iso_date(date.trim()).ok()?.parse().ok()?;
    Some((date, times.next()??, times.next().flatten()))
}

/// Parse `90 menit`, `1.5 jam`, or `1 jam 30 menit` into minutes.
fn parse_minutes(raw: &str) -> Option<u32> {
    let raw = raw.to_lowercase().replace(',', ".");
    let words: Vec<_> = raw.split_whitespace().collect();
    let mut minutes = 0.0;
    for pair in words.chunks(2) {
        let [amount, unit] = pair else { return None };
        let amount: f64 = amount.parse().ok()?;
        minutes += match *unit {
            "menit" => amount,
            "jam" => amount * 60.0,
            _ => return None,
        };
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (!words.is_empty() && minutes >= 0.0).then_some(minutes.round() as u32)
}

/// Parse the groupmates an entry form offers, printed as `<name> (<NIM>)`.
fn parse_members(document: &Html) -> Vec<Member> {
    let option_sel = Selector::parse("select[name='dParam[anggotaUnit][]'] option[value]")
        .expect("valid selector");
    document
        .select(&option_sel)
        .filter_map(|option| {
            let id = option.attr("value").filter(|id| !id.is_empty())?;
            let label = text(option);
            let (name, nim) = label
                .strip_suffix(')')
                .and_then(|label| label.rsplit_once('('))
                .unwrap_or((&label, ""));
            Some(Member {
                name: name.trim().to_owned(),
                nim: nim.trim().to_owned(),
                group: option
                    .ancestors()
                    .filter_map(ElementRef::wrap)
                    .find(|parent| parent.value().name() == "optgroup")
                    .and_then(|group| group.attr("label"))
                    .unwrap_or_default()
                    .to_owned(),
                selected: option.attr("selected").is_some(),
                id: id.to_owned(),
            })
        })
        .collect()
}

fn edit_link(scope: ElementRef<'_>) -> Option<String> {
    let sel =
        Selector::parse("a[title='Ubah'][href], a[title='Edit'][href]").expect("valid selector");
    scope
        .select(&sel)
        .next()
        .and_then(|link| link.attr("href"))
        .map(str::to_owned)
}

fn text(element: ElementRef<'_>) -> String {
    cell_lines(element).join(" ")
}
