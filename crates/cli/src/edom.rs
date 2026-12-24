//! Lecturer evaluations (EDOM, `Evaluasi Dosen oleh Mahasiswa`) on the SIMASTER web session.
//!
//! Provenance: prior-art extensions `fearhunt/simaster-edom-autofill` and
//! `hilmoo/simaster_tools`, read on 2026-12-25. They show the arrow links, the
//! answer field names, and the rating labels, but no captured pages.
//! Status: `unverified`. `live-tested`: only the period list, on 2026-12-25,
//! while no period was open; the evaluation list, form, and submission never.
//!
//! Surfaces, all under `/akademik/mhs_evaluasi_dosen` (links are read from the
//! page before and never stored):
//! - Period list: `GET periode`; an open period has an arrow link
//! - Evaluation list: an evaluation that can be filled in has an arrow link
//! - Evaluation form: one radio group per question

use std::collections::BTreeMap;

use scraper::{ElementRef, Html, Selector};
use serde::Serialize;

use crate::{Error, api::web::cell_lines, auth::web::Web, form::Form};

const PERIODS: &str = "/akademik/mhs_evaluasi_dosen/periode";
const FIRST_ANSWER: &str = "jawabanInstrumenPilihan[1]";
const ANSWERS: &str = "input[type='radio'][name^='jawabanInstrumenPilihan[']";

/// One lecturer evaluation in an open period.
#[derive(Debug, Clone, Serialize)]
pub struct Evaluation {
    /// Position in SIMASTER's list, starting at 1.
    pub r#ref: usize,
    pub semester: String,
    /// The course and lecturer cells as SIMASTER prints them.
    pub title: String,
    /// Whether SIMASTER still offers a form for it.
    pub pending: bool,
    #[serde(skip)]
    form_link: Option<String>,
}

/// The answer given to every question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    SangatBaik,
    Baik,
    Cukup,
    Kurang,
}

impl Rating {
    /// The label SIMASTER prints next to the answer.
    pub fn label(self) -> &'static str {
        match self {
            Self::SangatBaik => "Sangat Baik",
            Self::Baik => "Baik",
            Self::Cukup => "Cukup",
            Self::Kurang => "Kurang",
        }
    }
}

/// A filled-in evaluation form that has not been sent yet.
pub struct Draft {
    form: Form,
    pub questions: usize,
}

/// List the evaluations of every open period.
pub fn evaluations(web: &mut Web) -> Result<Vec<Evaluation>, Error> {
    let open: Vec<_> = parse_rows(&web.get_html(PERIODS)?)?
        .into_iter()
        .filter_map(|period| Some((period.cells.into_iter().next()?, period.link?)))
        .collect();
    if open.is_empty() {
        return Err(Error::NotFound(
            "no lecturer evaluation period is open".to_owned(),
        ));
    }
    let mut evaluations = Vec::new();
    for (semester, link) in open {
        let rows = parse_rows(&web.get_html(&link)?)?;
        // An open period always has something to evaluate, so do not report "nothing left".
        if rows.is_empty() {
            return Err(Error::Upstream(
                "evaluations missing from SIMASTER web HTML",
            ));
        }
        for row in rows {
            // Row numbers and credits say nothing about who is evaluated.
            let title: Vec<_> = row
                .cells
                .into_iter()
                .filter(|cell| !cell.chars().all(|c| c.is_ascii_digit()))
                .collect();
            evaluations.push(Evaluation {
                r#ref: evaluations.len() + 1,
                semester: semester.clone(),
                title: title.join(" | "),
                pending: row.link.is_some(),
                form_link: row.link,
            });
        }
    }
    Ok(evaluations)
}

/// Answer every question of an evaluation with `rating`, without sending it.
pub fn draft(web: &mut Web, evaluation: &Evaluation, rating: Rating) -> Result<Draft, Error> {
    let link = evaluation
        .form_link
        .as_deref()
        .ok_or_else(|| no_form(evaluation))?;
    let document = Html::parse_document(&web.get_html(link)?);
    let mut form = Form::containing(&document, FIRST_ANSWER)?;
    let answers = parse_answers(&document, rating)?;
    for (question, answer) in &answers {
        form.replace(question, vec![answer.clone()]);
    }
    Ok(Draft {
        form,
        questions: answers.len(),
    })
}

/// The error for an evaluation SIMASTER offers no form for.
pub fn no_form(evaluation: &Evaluation) -> Error {
    Error::InvalidInput(format!(
        "SIMASTER offers no form for evaluation {}; it may already be submitted",
        evaluation.r#ref
    ))
}

/// Send a draft. This changes data in SIMASTER and is never retried.
pub fn submit(web: &mut Web, draft: &Draft) -> Result<(), Error> {
    draft.form.submit(web)
}

struct Row {
    cells: Vec<String>,
    link: Option<String>,
}

fn parse_rows(html: &str) -> Result<Vec<Row>, Error> {
    let table_sel = Selector::parse("table").expect("valid selector");
    let row_sel = Selector::parse("tbody tr").expect("valid selector");
    let cell_sel = Selector::parse("td").expect("valid selector");
    let arrow_sel = Selector::parse("a[href] .fa-arrow-right").expect("valid selector");
    let document = Html::parse_document(html);
    let table = document.select(&table_sel).next().ok_or(Error::Upstream(
        "evaluation table missing from SIMASTER web HTML",
    ))?;
    Ok(table
        .select(&row_sel)
        .map(|row| Row {
            cells: row
                .select(&cell_sel)
                .map(|cell| cell_lines(cell).join(" "))
                .filter(|cell| !cell.is_empty())
                .collect(),
            link: row
                .select(&arrow_sel)
                .next()
                .and_then(|arrow| {
                    arrow
                        .ancestors()
                        .filter_map(ElementRef::wrap)
                        .find_map(|parent| parent.attr("href"))
                })
                .map(str::to_owned),
        })
        .collect())
}

/// Find each question's field and the value of the answer labelled `rating`.
///
/// A submitted evaluation may be final, so a question without that label stops
/// here instead of sending an answer the student did not choose.
fn parse_answers(document: &Html, rating: Rating) -> Result<BTreeMap<String, String>, Error> {
    let answer_sel = Selector::parse(ANSWERS).expect("valid selector");
    let mut answers: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    for answer in document.select(&answer_sel) {
        let (Some(question), value) = (answer.attr("name"), answer.attr("value")) else {
            continue;
        };
        let chosen = answers.entry(question).or_default();
        if answer_label(document, answer).eq_ignore_ascii_case(rating.label()) {
            *chosen = value;
        }
    }
    answers
        .into_iter()
        .map(|(question, value)| {
            let value = value.ok_or(Error::Upstream(
                "the rating's label is missing from a question in the SIMASTER evaluation form",
            ))?;
            Ok((question.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The text of the `<label>` around or pointing at an answer, or an empty string.
fn answer_label(document: &Html, answer: ElementRef<'_>) -> String {
    let label_sel = Selector::parse("label").expect("valid selector");
    answer
        .ancestors()
        .filter_map(ElementRef::wrap)
        .find(|parent| parent.value().name() == "label")
        .or_else(|| {
            let id = answer.attr("id")?;
            document
                .select(&label_sel)
                .find(|label| label.attr("for") == Some(id))
        })
        .map(|label| cell_lines(label).join(" "))
        .unwrap_or_default()
}
