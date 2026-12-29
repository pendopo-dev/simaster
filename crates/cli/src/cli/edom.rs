use std::fmt::Write;

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use simaster::{
    auth::web::Web,
    edom::{self, Evaluation, Rating},
};

use crate::{
    cli::{Context, READ_EXIT_CODES, WRITE_EXIT_CODES, write::WriteArgs},
    error::Error,
    output,
};

#[derive(Debug, Args)]
pub struct Edom {
    #[command(subcommand)]
    command: EdomCommand,
}

#[derive(Debug, Subcommand)]
enum EdomCommand {
    /// List your lecturer evaluations in the open period.
    #[command(after_help = READ_EXIT_CODES)]
    List,
    /// Give every question the same rating and submit.
    #[command(after_help = WRITE_EXIT_CODES)]
    Fill {
        /// Evaluation numbers from `edom list`. Omit them to fill in every pending one.
        #[arg(value_name = "REF")]
        refs: Vec<usize>,
        /// The answer to every question.
        #[arg(long, value_enum)]
        rating: RatingArg,
        #[command(flatten)]
        write: WriteArgs,
    },
}

#[derive(Debug, Clone, Copy, Serialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
enum RatingArg {
    SangatBaik,
    Baik,
    Cukup,
    Kurang,
}

impl From<RatingArg> for Rating {
    fn from(rating: RatingArg) -> Self {
        match rating {
            RatingArg::SangatBaik => Self::SangatBaik,
            RatingArg::Baik => Self::Baik,
            RatingArg::Cukup => Self::Cukup,
            RatingArg::Kurang => Self::Kurang,
        }
    }
}

/// What `edom fill` sent, or would send in a dry run.
#[derive(Serialize)]
struct FillReport {
    dry_run: bool,
    rating: RatingArg,
    evaluations: Vec<FilledEvaluation>,
}

#[derive(Serialize)]
struct FilledEvaluation {
    r#ref: usize,
    semester: String,
    title: String,
    questions: usize,
}

pub fn run(edom: Edom, ctx: Context) -> Result<(), Error> {
    match edom.command {
        EdomCommand::List => {
            let evaluations = edom::evaluations(&mut Web::open()?)?;
            output::print_list(&evaluations, "web", ctx.format, format_evaluations)
        }
        EdomCommand::Fill {
            refs,
            rating,
            write,
        } => run_fill(&refs, rating, &write, ctx),
    }
}

fn run_fill(
    refs: &[usize],
    rating: RatingArg,
    write: &WriteArgs,
    ctx: Context,
) -> Result<(), Error> {
    write.check(ctx)?;
    let mut web = Web::open()?;
    let evaluations = select(edom::evaluations(&mut web)?, refs)?;
    let label = Rating::from(rating).label();
    if !write.dry_run && !evaluations.is_empty() {
        let mut summary = format!("Answer \"{label}\" to every question for:\n");
        for evaluation in &evaluations {
            let _ = writeln!(summary, "  {}  {}", evaluation.r#ref, evaluation.title);
        }
        write.confirm(&summary, ctx.no_input)?;
    }
    let mut filled: Vec<FilledEvaluation> = Vec::new();
    for evaluation in evaluations {
        // Fetch each form just before sending it, so its CSRF token is current.
        let result = edom::draft(&mut web, &evaluation, rating.into()).and_then(|draft| {
            if !write.dry_run {
                edom::submit(&mut web, &draft)?;
            }
            Ok(draft.questions)
        });
        match result {
            Ok(questions) => filled.push(FilledEvaluation {
                r#ref: evaluation.r#ref,
                semester: evaluation.semester,
                title: evaluation.title,
                questions,
            }),
            Err(source) if write.dry_run => return Err(source.into()),
            Err(source) => {
                return Err(Error::Evaluation {
                    source,
                    failed: evaluation.r#ref.to_string(),
                    submitted: filled.iter().map(|done| done.r#ref.to_string()).collect(),
                });
            }
        }
    }
    let report = FillReport {
        dry_run: write.dry_run,
        rating,
        evaluations: filled,
    };
    output::print(&report, "web", ctx.format, |report| {
        if report.evaluations.is_empty() {
            return "SIMASTER offers no evaluation forms to fill in.\n".to_owned();
        }
        let mut out = if report.dry_run {
            format!("Dry run: would answer \"{label}\" for:\n")
        } else {
            format!("Submitted \"{label}\" for:\n")
        };
        for done in &report.evaluations {
            let _ = writeln!(
                out,
                "  {}  {} ({} questions)",
                done.r#ref, done.title, done.questions
            );
        }
        out
    })
}

/// Keep the named evaluations, or every pending one when none is named.
///
/// A named one without a form is refused here, before anything is sent.
fn select(evaluations: Vec<Evaluation>, refs: &[usize]) -> Result<Vec<Evaluation>, Error> {
    if let Some(missing) = refs
        .iter()
        .find(|wanted| !evaluations.iter().any(|found| found.r#ref == **wanted))
    {
        return Err(simaster::Error::NotFound(format!("there is no evaluation {missing}")).into());
    }
    if refs.is_empty() {
        return Ok(evaluations
            .into_iter()
            .filter(|found| found.pending)
            .collect());
    }
    let named: Vec<_> = evaluations
        .into_iter()
        .filter(|found| refs.contains(&found.r#ref))
        .collect();
    if let Some(closed) = named.iter().find(|found| !found.pending) {
        return Err(edom::no_form(closed).into());
    }
    Ok(named)
}

fn format_evaluations(evaluations: &[Evaluation]) -> String {
    output::table(
        ["REF", "STATUS", "SEMESTER", "EVALUATION"],
        evaluations.iter().map(|evaluation| {
            [
                evaluation.r#ref.to_string(),
                if evaluation.pending { "pending" } else { "-" }.to_owned(),
                evaluation.semester.clone(),
                evaluation.title.clone(),
            ]
        }),
    )
}
