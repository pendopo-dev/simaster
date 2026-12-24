//! KKN logbook and checkpoint operations.
//!
//! The logbook lives on the SIMASTER web session (`web`) for the signed-in
//! student; checkpoint status and check-in live on the vNext gateway
//! (`checkpoint`), use one operator's UGM ID token, and accept target
//! usernames. Both are `unverified`; see each module for what was live-tested. Functions that change data in SIMASTER
//! say so, and callers must get approval first.

pub mod checkpoint;
mod web;

use std::{fmt, str::FromStr};

use jiff::{
    Timestamp,
    civil::{Date, DateTime},
};
use serde::Serialize;

use crate::{Error, api::WIB, auth::web::Web, form::Form};

/// SIMASTER values one participant-hour (`JOK`) at Rp20.000.
const RUPIAH_PER_PARTICIPANT_HOUR: u64 = 20_000;

/// The student's own programs and the programs they assist.
#[derive(Debug, Serialize)]
pub struct Logbook {
    pub programs: Vec<Program>,
    pub assisted: Vec<AssistedEntry>,
}

/// A program (`program utama`) the student owns.
#[derive(Debug, Serialize)]
pub struct Program {
    pub r#ref: ProgramRef,
    pub title: String,
    pub entries: Vec<Entry>,
}

/// A logbook entry (`tahapan`) of a program.
#[derive(Debug, Serialize)]
pub struct Entry {
    pub r#ref: EntryRef,
    pub title: String,
    /// ISO 8601 date, or `None` when SIMASTER prints another format.
    pub date: Option<String>,
    /// `latitude, longitude` as SIMASTER prints it.
    pub location: String,
    pub editable: bool,
    pub activities: Vec<Activity>,
    #[serde(skip)]
    activities_link: Option<String>,
    #[serde(skip)]
    edit_link: Option<String>,
}

/// An entry of a groupmate's program that the student assists (`program bantu`).
#[derive(Debug, Serialize)]
pub struct AssistedEntry {
    pub r#ref: String,
    pub coordinator: String,
    pub title: String,
    pub date: Option<String>,
    pub location: String,
    pub activities: Vec<Activity>,
}

/// One activity (`sub-entri`) with its attendance.
#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub r#ref: ActivityRef,
    pub title: String,
    pub date: Option<String>,
    /// `HH:MM-HH:MM` in WIB.
    pub time: Option<String>,
    pub duration_minutes: Option<u32>,
    /// The label SIMASTER prints, like `Sudah Presensi` or `Persetujuan DPL`.
    pub status: String,
    pub attended: bool,
    /// Whether the supervisor (`DPL`) approved it without a recorded attendance.
    pub approved: bool,
    /// Whether SIMASTER offers an attendance link for it.
    pub attendable: bool,
    pub editable: bool,
    #[serde(skip)]
    pub starts_at: Option<DateTime>,
    #[serde(skip)]
    attendance_link: Option<String>,
    #[serde(skip)]
    edit_link: Option<String>,
}

/// Recorded minutes, split by whether attendance is in or the supervisor approved it.
#[derive(Debug, Default, Serialize)]
pub struct Hours {
    pub attended_minutes: u32,
    pub approved_minutes: u32,
    pub unattended_minutes: u32,
}

#[derive(Debug, Serialize)]
pub struct HoursSummary {
    pub own: Hours,
    pub assisted: Hours,
}

/// A groupmate who can be listed on an entry.
#[derive(Debug, Serialize)]
pub struct Member {
    pub name: String,
    pub nim: String,
    pub group: String,
    /// Already listed on the entry being edited.
    pub selected: bool,
    #[serde(skip)]
    id: String,
}

/// The nth program in the logbook, written `1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramRef(pub usize);

/// The nth entry of a program, written `1.2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryRef {
    pub program: ProgramRef,
    pub entry: usize,
}

/// An activity: `1.2.3` in an own program, `a1.2` in an assisted one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityRef {
    Own { entry: EntryRef, activity: usize },
    Assisted { entry: usize, activity: usize },
}

/// Which entry form to open.
#[derive(Debug, Clone, Copy)]
pub enum EntryTarget {
    New(ProgramRef),
    Existing(EntryRef),
}

/// Which activity form to open.
#[derive(Debug, Clone, Copy)]
pub enum ActivityTarget {
    New(EntryRef),
    Existing { entry: EntryRef, activity: usize },
}

/// Where the student is, in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

/// Entry fields to set; `None` keeps what the form already holds.
#[derive(Debug, Default)]
pub struct EntryInput {
    pub title: Option<String>,
    pub date: Option<Date>,
    pub location: Option<Coordinates>,
    /// NIMs of the groupmates to list, replacing the current list.
    pub members: Option<Vec<String>>,
}

/// Activity fields to set; `None` keeps what the form already holds.
#[derive(Debug, Default)]
pub struct ActivityInput {
    pub title: Option<String>,
    pub starts_at: Option<DateTime>,
    pub duration_minutes: Option<u32>,
    pub audience: Option<String>,
    pub participants: Option<u32>,
    /// Funding in rupiah. An existing source is kept; otherwise UGM is recorded.
    pub budget: Option<u64>,
    pub description: Option<String>,
    pub result: Option<String>,
}

/// One field a write sets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub field: &'static str,
    /// The value in SIMASTER before the change; `None` when it was empty or not read.
    pub previous: Option<String>,
    pub value: String,
    /// The form field that holds it.
    #[serde(skip)]
    name: &'static str,
}

/// A filled-in SIMASTER form that has not been sent yet.
pub struct Draft {
    form: Form,
    changes: Vec<Change>,
}

/// Which activities to record attendance for.
#[derive(Debug, Clone)]
pub enum Selection {
    Refs(Vec<ActivityRef>),
    /// Every unattended activity that has started.
    Due,
    /// Every unattended activity that has started today.
    Today,
}

/// The activities a [`Selection`] resolved to.
#[derive(Debug)]
pub struct Selected {
    pub unattended: Vec<Activity>,
    /// Named explicitly but already recorded; nothing to send.
    pub already_attended: Vec<Activity>,
    /// Unattended, but left out because SIMASTER shows no readable start time.
    pub unscheduled: Vec<Activity>,
}

/// Read every program, entry, and activity.
pub fn logbook(web: &mut Web) -> Result<Logbook, Error> {
    web::fetch_logbook(web)
}

/// List the groupmates an entry form offers.
pub fn members(web: &mut Web, target: EntryTarget) -> Result<Vec<Member>, Error> {
    Ok(web::fetch_entry_form(web, target)?.1)
}

/// Set the change's field and record what it replaced.
fn apply(form: &mut Form, change: Change) -> Change {
    let previous = form
        .get(change.name)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    form.replace(change.name, vec![change.value.clone()]);
    Change { previous, ..change }
}

/// Fill in an entry form without sending it.
pub fn draft_entry(web: &mut Web, target: EntryTarget, input: &EntryInput) -> Result<Draft, Error> {
    let (mut form, members) = web::fetch_entry_form(web, target)?;
    let changes = input
        .changes()
        .into_iter()
        .map(|change| {
            if change.name != web::MEMBERS {
                return Ok(apply(&mut form, change));
            }
            let previous: Vec<_> = members
                .iter()
                .filter(|member| member.selected)
                .map(|member| member.nim.as_str())
                .collect();
            let ids = input
                .members
                .iter()
                .flatten()
                .map(|nim| {
                    members
                        .iter()
                        .find(|member| member.nim.eq_ignore_ascii_case(nim))
                        .map(|member| member.id.clone())
                        .ok_or_else(|| Error::NotFound(format!("no groupmate has NIM {nim}")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            form.replace(web::MEMBERS, ids);
            Ok(Change {
                previous: Some(previous.join(", ")).filter(|value| !value.is_empty()),
                ..change
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(Draft { form, changes })
}

/// Fill in an activity form without sending it.
pub fn draft_activity(
    web: &mut Web,
    target: ActivityTarget,
    input: &ActivityInput,
) -> Result<Draft, Error> {
    let mut form = web::fetch_activity_form(web, target)?;
    if input.budget.is_some() {
        let is_new = matches!(target, ActivityTarget::New(_));
        if !is_new && form.count(web::BUDGET) > 1 {
            return Err(Error::InvalidInput(
                "this activity has several funding sources; change its budget on the SIMASTER website"
                    .to_owned(),
            ));
        }
        if is_new || form.get(web::FUNDING_SOURCE).is_none_or(str::is_empty) {
            form.replace(
                web::FUNDING_SOURCE,
                vec![web::FUNDING_SOURCE_UGM.to_owned()],
            );
            form.replace(web::OTHER_FUNDING_SOURCE, vec![String::new()]);
        }
    }
    let changes = input
        .changes()
        .into_iter()
        .map(|change| apply(&mut form, change))
        .collect();
    if input.participants.is_some() || input.duration_minutes.is_some() {
        let number = |name| {
            form.get(name)
                .and_then(|value| value.trim().parse::<u64>().ok())
                .ok_or(Error::Upstream(
                    "participants or duration missing from the SIMASTER activity form",
                ))
        };
        let value = number(web::PARTICIPANTS)?
            .checked_mul(number(web::DURATION)?)
            .and_then(|minutes| minutes.checked_mul(RUPIAH_PER_PARTICIPANT_HOUR))
            .ok_or_else(|| {
                Error::InvalidInput("participants or duration is too large".to_owned())
            })?
            / 60;
        form.replace(web::PARTICIPANT_HOURS_VALUE, vec![value.to_string()]);
    }
    Ok(Draft { form, changes })
}

/// Send a draft. This changes data in SIMASTER and is never retried.
pub fn submit(web: &mut Web, draft: &Draft) -> Result<(), Error> {
    draft.form.submit(web)
}

/// Resolve a selection against the logbook. `now` is WIB wall-clock time.
pub fn select(logbook: &Logbook, selection: &Selection, now: DateTime) -> Result<Selected, Error> {
    let mut selected = Selected {
        unattended: Vec::new(),
        already_attended: Vec::new(),
        unscheduled: Vec::new(),
    };
    let refs = match selection {
        Selection::Refs(refs) => refs,
        Selection::Due | Selection::Today => {
            for activity in logbook
                .activities()
                .filter(|activity| !activity.attended && activity.attendable)
            {
                let Some(start) = activity.starts_at else {
                    selected.unscheduled.push(activity.clone());
                    continue;
                };
                let wanted = matches!(selection, Selection::Due) || start.date() == now.date();
                if wanted && start <= now {
                    selected.unattended.push(activity.clone());
                }
            }
            return Ok(selected);
        }
    };
    for (index, wanted) in refs.iter().enumerate() {
        if refs[..index].contains(wanted) {
            continue;
        }
        let activity = logbook
            .activities()
            .find(|activity| activity.r#ref == *wanted)
            .ok_or_else(|| Error::NotFound(format!("activity {wanted} is not in the logbook")))?;
        if activity.attended {
            selected.already_attended.push(activity.clone());
        } else if !activity.attendable {
            return Err(Error::InvalidInput(format!(
                "SIMASTER does not offer attendance for activity {wanted} ({})",
                activity.status
            )));
        } else if activity.starts_at.is_some_and(|start| start > now) {
            return Err(Error::InvalidInput(format!(
                "activity {wanted} has not started yet"
            )));
        } else {
            selected.unattended.push(activity.clone());
        }
    }
    Ok(selected)
}

/// Record attendance for one activity at `location`. This changes data in SIMASTER.
///
/// Call [`logbook`] on the same client first: SIMASTER ties the request to it.
pub fn attend(web: &mut Web, activity: &Activity, location: Coordinates) -> Result<(), Error> {
    let link = activity.attendance_link.as_deref().ok_or_else(|| {
        Error::InvalidInput(format!(
            "SIMASTER does not offer attendance for activity {}",
            activity.r#ref
        ))
    })?;
    web::post_attendance(web, link, location)
}

/// The current WIB wall-clock time.
pub fn now() -> DateTime {
    WIB.to_datetime(Timestamp::now())
}

impl Logbook {
    pub fn activities(&self) -> impl Iterator<Item = &Activity> {
        self.own_activities().chain(self.assisted_activities())
    }

    pub fn hours(&self) -> HoursSummary {
        HoursSummary {
            own: Hours::sum(self.own_activities()),
            assisted: Hours::sum(self.assisted_activities()),
        }
    }

    fn own_activities(&self) -> impl Iterator<Item = &Activity> {
        self.programs
            .iter()
            .flat_map(|program| &program.entries)
            .flat_map(|entry| &entry.activities)
    }

    fn assisted_activities(&self) -> impl Iterator<Item = &Activity> {
        self.assisted.iter().flat_map(|entry| &entry.activities)
    }
}

impl Hours {
    fn sum<'a>(activities: impl Iterator<Item = &'a Activity>) -> Self {
        let mut hours = Self::default();
        for activity in activities {
            let minutes = activity.duration_minutes.unwrap_or(0);
            if activity.attended {
                hours.attended_minutes += minutes;
            } else if activity.approved {
                hours.approved_minutes += minutes;
            } else {
                hours.unattended_minutes += minutes;
            }
        }
        hours
    }
}

impl Draft {
    /// What the form will set, with the values it replaces.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }
}

impl EntryInput {
    /// The requested fields, without reading SIMASTER.
    pub fn changes(&self) -> Vec<Change> {
        requested([
            ("title", web::TITLE, self.title.clone()),
            ("date", web::DATE, self.date.map(|date| date.to_string())),
            (
                "location",
                web::LOCATION,
                self.location.map(|at| at.to_string()),
            ),
            (
                "members",
                web::MEMBERS,
                self.members.as_ref().map(|nims| nims.join(", ")),
            ),
        ])
    }
}

impl ActivityInput {
    /// The requested fields, without reading SIMASTER.
    pub fn changes(&self) -> Vec<Change> {
        requested([
            ("title", web::TITLE, self.title.clone()),
            (
                "starts_at",
                web::DATE,
                self.starts_at
                    .map(|at| at.strftime("%Y-%m-%d %H:%M").to_string()),
            ),
            (
                "duration_minutes",
                web::DURATION,
                self.duration_minutes.map(|value| value.to_string()),
            ),
            ("audience", web::AUDIENCE, self.audience.clone()),
            (
                "participants",
                web::PARTICIPANTS,
                self.participants.map(|value| value.to_string()),
            ),
            (
                "budget",
                web::BUDGET,
                self.budget.map(|value| value.to_string()),
            ),
            ("description", web::DESCRIPTION, self.description.clone()),
            ("result", web::RESULT, self.result.clone()),
        ])
    }
}

fn requested<const N: usize>(
    fields: [(&'static str, &'static str, Option<String>); N],
) -> Vec<Change> {
    fields
        .into_iter()
        .filter_map(|(field, name, value)| {
            Some(Change {
                field,
                previous: None,
                value: value?,
                name,
            })
        })
        .collect()
}

impl fmt::Display for Coordinates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}", self.latitude, self.longitude)
    }
}

impl fmt::Display for ProgramRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Display for EntryRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.program, self.entry)
    }
}

impl fmt::Display for ActivityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Own { entry, activity } => write!(f, "{entry}.{activity}"),
            Self::Assisted { entry, activity } => write!(f, "a{entry}.{activity}"),
        }
    }
}

impl fmt::Display for EntryTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::New(program) => program.fmt(f),
            Self::Existing(entry) => entry.fmt(f),
        }
    }
}

impl fmt::Display for ActivityTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::New(entry) => entry.fmt(f),
            Self::Existing { entry, activity } => write!(f, "{entry}.{activity}"),
        }
    }
}

/// A ref was not written as positive numbers joined by dots.
#[derive(Debug, thiserror::Error)]
#[error("expected {0}")]
pub struct ParseRefError(&'static str);

/// Parse exactly `N` dot-separated positions, counted from 1.
fn positions<const N: usize>(raw: &str) -> Option<[usize; N]> {
    raw.split('.')
        .map(|part| part.parse().ok().filter(|position| *position > 0))
        .collect::<Option<Vec<usize>>>()?
        .try_into()
        .ok()
}

impl FromStr for ProgramRef {
    type Err = ParseRefError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        positions(raw)
            .map(|[program]| Self(program))
            .ok_or(ParseRefError("a program ref like 1"))
    }
}

impl FromStr for EntryRef {
    type Err = ParseRefError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        positions(raw)
            .map(|[program, entry]| Self {
                program: ProgramRef(program),
                entry,
            })
            .ok_or(ParseRefError("an entry ref like 1.2"))
    }
}

impl FromStr for ActivityRef {
    type Err = ParseRefError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.strip_prefix('a') {
            Some(rest) => {
                positions(rest).map(|[entry, activity]| Self::Assisted { entry, activity })
            }
            None => positions(raw).map(|[program, entry, activity]| Self::Own {
                entry: EntryRef {
                    program: ProgramRef(program),
                    entry,
                },
                activity,
            }),
        }
        .ok_or(ParseRefError("an activity ref like 1.2.3 or a1.2"))
    }
}

impl FromStr for EntryTarget {
    type Err = ParseRefError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        raw.parse()
            .map(Self::New)
            .or_else(|_| raw.parse().map(Self::Existing))
            .map_err(|_: ParseRefError| {
                ParseRefError("a program ref like 1 or an entry ref like 1.2")
            })
    }
}

macro_rules! serialize_as_display {
    ($($ty:ty),+) => {$(
        impl Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }
    )+};
}

serialize_as_display!(ProgramRef, EntryRef, ActivityRef);

#[cfg(test)]
mod tests;
