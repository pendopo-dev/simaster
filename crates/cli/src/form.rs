//! Reads an HTML form the way a browser would submit it.

use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;

use crate::{Error, auth::web::Web};

pub(crate) struct Form {
    action: String,
    fields: Vec<(String, String)>,
}

impl Form {
    /// Read the form that contains the field `name`.
    pub(crate) fn containing(document: &Html, name: &str) -> Result<Self, Error> {
        let form_sel = Selector::parse("form").expect("valid selector");
        let control_sel = Selector::parse("input, textarea, select").expect("valid selector");
        let form = document
            .select(&form_sel)
            .find(|form| {
                form.select(&control_sel)
                    .any(|control| control.attr("name") == Some(name))
            })
            .ok_or(Error::Upstream("form missing from SIMASTER web HTML"))?;
        let action = form
            .attr("action")
            .filter(|action| !action.is_empty())
            .ok_or(Error::Upstream(
                "form action missing from SIMASTER web HTML",
            ))?;
        Ok(Self {
            action: action.to_owned(),
            fields: form.select(&control_sel).flat_map(submitted).collect(),
        })
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn count(&self, name: &str) -> usize {
        self.fields
            .iter()
            .filter(|(field, _)| field == name)
            .count()
    }

    /// Replace every value of `name`.
    pub(crate) fn replace(&mut self, name: &str, values: Vec<String>) {
        self.fields.retain(|(field, _)| field != name);
        self.fields
            .extend(values.into_iter().map(|value| (name.to_owned(), value)));
    }

    /// Send the form. This changes data in SIMASTER and is never retried.
    pub(crate) fn submit(&self, web: &mut Web) -> Result<(), Error> {
        let fields: Vec<_> = self
            .fields
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        check_saved(&web.post_form(&self.action, &fields)?)
    }
}

/// Read the JSON reply SIMASTER sends after a form post.
pub(crate) fn check_saved(body: &str) -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Reply {
        status: String,
        msg: Option<String>,
    }

    let reply: Reply = serde_json::from_str(body).map_err(|_| {
        Error::Upstream(
            "SIMASTER did not confirm the change; check the SIMASTER website before retrying",
        )
    })?;
    if reply.status == "success" {
        return Ok(());
    }
    Err(Error::Rejected(
        reply.msg.unwrap_or_else(|| "no reason given".to_owned()),
    ))
}

/// The name-value pairs one control contributes to a submission.
fn submitted(control: ElementRef<'_>) -> Vec<(String, String)> {
    let Some(name) = control.attr("name").filter(|name| !name.is_empty()) else {
        return Vec::new();
    };
    if control.attr("disabled").is_some() {
        return Vec::new();
    }
    let values = match control.value().name() {
        "textarea" => vec![control.text().collect()],
        "select" => selected_options(control),
        _ => {
            let value = control.attr("value");
            match control.attr("type").unwrap_or("text") {
                "submit" | "button" | "reset" | "image" | "file" => Vec::new(),
                "checkbox" | "radio" if control.attr("checked").is_none() => Vec::new(),
                "checkbox" | "radio" => vec![value.unwrap_or("on").to_owned()],
                _ => vec![value.unwrap_or_default().to_owned()],
            }
        }
    };
    values
        .into_iter()
        .map(|value| (name.to_owned(), value))
        .collect()
}

fn selected_options(select: ElementRef<'_>) -> Vec<String> {
    let option_sel = Selector::parse("option").expect("valid selector");
    let value = |option: ElementRef<'_>| {
        option
            .attr("value")
            .map_or_else(|| option.text().collect(), str::to_owned)
    };
    let selected: Vec<_> = select
        .select(&option_sel)
        .filter(|option| option.attr("selected").is_some())
        .map(value)
        .collect();
    if !selected.is_empty() || select.attr("multiple").is_some() {
        return selected;
    }
    select
        .select(&option_sel)
        .next()
        .map(value)
        .into_iter()
        .collect()
}
