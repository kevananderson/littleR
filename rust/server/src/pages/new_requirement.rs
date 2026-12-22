//! The page for creating a requirement, at `/requirement/new`, opened by the
//! rNew item of the top menu.
//!
//! The page's script keeps Create grayed out until the requirement text is
//! typed, and keeps the labels until Create sends them with the form here.
//! The new requirement gets the next r index, and the page goes to it.
use askama::Template;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::Form;
use data_files::{Orm, Requirement};
use serde::Deserialize;

use super::edit::{self, one_line, text, EditError};
use super::{render, type_style, PageError};

/// The address of the page, which its form is also sent to.
pub(super) const PAGE: &str = "/requirement/new";

#[derive(Template)]
#[template(path = "new_requirement.html")]
struct NewRequirementPage {
    /// The configured types, each with the style of its color. The first is
    /// chosen at first.
    types: Vec<(String, String)>,
}

/// Shows the empty form.
pub(super) async fn page(State(orm): State<Orm>) -> Result<Response, PageError> {
    let config = orm.config().await?;
    let types = (config.requirements.types.into_iter())
        .map(|kind| {
            let style = type_style(&config.color, &kind);
            (kind, style)
        })
        .collect();
    render(&NewRequirementPage { types })
}

/// The fields of the form. Labels are one to a line.
#[derive(Deserialize)]
pub(super) struct NewForm {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    title: String,
    requirement: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    assumptions: String,
    #[serde(default)]
    component: String,
    #[serde(default)]
    labels: String,
}

/// Creates the requirement, and answers with its r index.
pub(super) async fn create(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<NewForm>,
) -> Result<Response, EditError> {
    edit::from_page(&headers)?;
    let requirement = Requirement {
        kind: one_line(&form.kind),
        title: one_line(&form.title),
        requirement: text(&form.requirement),
        description: text(&form.description),
        assumptions: text(&form.assumptions),
        component: one_line(&form.component),
        label: labels(&form.labels).collect(),
    };
    if requirement.requirement.is_empty() {
        return Err(EditError::Invalid("Type the requirement.".into()));
    }
    let r = orm.create_requirement(requirement).await?;
    Ok(r.to_string().into_response())
}

/// The labels in text with one to a line, without blanks.
fn labels(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().map(one_line).filter(|label| !label.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_one_to_a_line() {
        let found: Vec<_> = labels(" gui\n\r\nundo, redo \nmenu").collect();
        assert_eq!(found, ["gui", "undo, redo", "menu"]);
        assert_eq!(labels("  ").count(), 0);
    }
}
