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

use super::edit::{self, one_line, EditError};
use super::fields::{self, FieldBox};
use super::linked::Known;
use super::requirement::tidy_fields;
use super::{render, AppState, PageError};

/// The address of the page, which its form is also sent to.
pub(super) const PAGE: &str = "/requirement/new";

#[derive(Template)]
#[template(path = "new_requirement.html")]
struct NewRequirementPage {
    /// The boxes of the fields, in the order of the config, empty but for
    /// the type, the first configured one.
    fields: Vec<FieldBox>,
    /// This run of the server, which the draft kept in the browser belongs to.
    run: String,
    /// The indexes that exist, separated by spaces, for the script that
    /// lists the indexes typed in the fields.
    known_r: String,
    known_p: String,
}

/// Shows the empty form.
pub(super) async fn page(State(state): State<AppState>) -> Result<Response, PageError> {
    let orm = &state.orm;
    let config = orm.config().await?;
    let known = Known::load(orm).await?;
    render(&NewRequirementPage {
        fields: fields::boxes(&config, None),
        run: state.run.to_string(),
        known_r: known.r_list(),
        known_p: known.p_list(),
    })
}

/// Creates the requirement from the fields of the form, each named as in
/// the config, and its labels, one to a line; answers with its r index.
pub(super) async fn create(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> Result<Response, EditError> {
    edit::from_page(&headers)?;
    let config = orm.config().await?;
    let mut requirement = Requirement::default();
    let (labels_sent, sent): (Vec<_>, Vec<_>) =
        form.into_iter().partition(|(name, _)| name == "labels");
    for (name, value) in tidy_fields(&config, sent)? {
        requirement.set_field(&name, value);
    }
    requirement.labels = (labels_sent.iter())
        .flat_map(|(_, text)| labels(text))
        .collect();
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
