//! The page for viewing and editing one requirement, and the addresses its
//! script sends each edited part to.
//!
//! The page sends the text fields that changed once a second while they
//! change, and when the cursor leaves a field.
//!
//! Edits change the ORM's copy of the requirement. They are not written to
//! the files yet, so they are lost when the server stops.
use std::collections::BTreeSet;

use askama::Template;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Form;
use data_files::{Orm, RIndex, Requirement};
use serde::Deserialize;

use super::{not_found, render, PageError};

/// Header the page's script sends with every edit. Other websites cannot make
/// a browser send it to this server, so they cannot make edits.
pub(super) const EDIT_HEADER: &str = "x-littler-edit";

#[derive(Template)]
#[template(path = "requirement.html")]
struct RequirementPage {
    r: RIndex,
    requirement: Requirement,
    /// The types to choose from: the configured ones, and the requirement's
    /// own type if it is not one of them.
    types: Vec<String>,
}

#[derive(Template)]
#[template(path = "labels.html")]
struct LabelsPart {
    r: RIndex,
    requirement: Requirement,
}

/// Shows the page for the requirement at `/requirement/<r index>`.
pub(super) async fn page(
    State(orm): State<Orm>,
    Path(r): Path<String>,
) -> Result<Response, PageError> {
    let Ok(r) = r.parse::<RIndex>() else {
        return not_found().await;
    };
    let Some(requirement) = orm.requirement(r).await? else {
        return not_found().await;
    };
    let mut types = orm.config().await?.requirements.types;
    if !types.contains(&requirement.kind) {
        types.push(requirement.kind.clone());
    }
    render(&RequirementPage { r, requirement, types })
}

/// Text fields of a requirement, as the page sends them: only those that
/// changed.
#[derive(Deserialize)]
pub(super) struct TextForm {
    #[serde(rename = "type")]
    kind: Option<String>,
    title: Option<String>,
    requirement: Option<String>,
    description: Option<String>,
    assumptions: Option<String>,
    component: Option<String>,
}

/// Changes the text fields that were sent. The others, and the labels, stay
/// as they are. Answers with no text when the change is made.
pub(super) async fn edit_text(
    State(orm): State<Orm>,
    Path(r): Path<String>,
    headers: HeaderMap,
    Form(form): Form<TextForm>,
) -> Result<Response, EditError> {
    let r = start_edit(&r, &headers)?;
    orm.change_requirement(r, move |requirement| {
        let fields = [
            (form.kind, &mut requirement.kind, true),
            (form.title, &mut requirement.title, true),
            (form.requirement, &mut requirement.requirement, false),
            (form.description, &mut requirement.description, false),
            (form.assumptions, &mut requirement.assumptions, false),
            (form.component, &mut requirement.component, true),
        ];
        for (sent, field, is_one_line) in fields {
            if let Some(value) = sent {
                *field = if is_one_line { one_line(&value) } else { text(&value) };
            }
        }
        Ok(())
    })
    .await?;
    Ok(StatusCode::OK.into_response())
}

/// One label, as the page sends it.
#[derive(Deserialize)]
pub(super) struct LabelForm {
    label: String,
}

/// Adds a label and returns the new list of labels.
pub(super) async fn add_label(
    State(orm): State<Orm>,
    Path(r): Path<String>,
    headers: HeaderMap,
    Form(form): Form<LabelForm>,
) -> Result<Response, EditError> {
    let r = start_edit(&r, &headers)?;
    let label = one_line(&form.label);
    if label.is_empty() {
        return Err(EditError::Invalid("Type a label to add.".into()));
    }
    change_labels(&orm, r, move |labels| {
        if labels.insert(label) {
            Ok(())
        } else {
            Err("The requirement already has this label.".into())
        }
    })
    .await
}

/// Removes a label and returns the new list of labels.
pub(super) async fn remove_label(
    State(orm): State<Orm>,
    Path(r): Path<String>,
    headers: HeaderMap,
    Form(form): Form<LabelForm>,
) -> Result<Response, EditError> {
    let r = start_edit(&r, &headers)?;
    change_labels(&orm, r, move |labels| {
        // Already gone, perhaps removed in another window: show the list as it is.
        labels.remove(&form.label);
        Ok(())
    })
    .await
}

/// Changes the labels, and answers with the new list of labels.
async fn change_labels<F>(orm: &Orm, r: RIndex, change: F) -> Result<Response, EditError>
where
    F: FnOnce(&mut BTreeSet<String>) -> Result<(), String> + Send + 'static,
{
    let requirement = orm.change_requirement(r, move |req| change(&mut req.label)).await?;
    let part = LabelsPart { r, requirement }.render().map_err(PageError::from)?;
    Ok(Html(part).into_response())
}

/// Checks that the edit came from the page and is for a valid r index.
/// Whether the requirement exists is checked when it is changed.
fn start_edit(r: &str, headers: &HeaderMap) -> Result<RIndex, EditError> {
    if !headers.contains_key(EDIT_HEADER) {
        return Err(EditError::NotFromPage);
    }
    r.parse().map_err(|_| EditError::NotFound)
}

/// Text from a text area, with the line endings browsers send changed to the
/// ones in the files. Blank text becomes empty.
fn text(value: &str) -> String {
    let value = value.replace("\r\n", "\n");
    if value.trim().is_empty() {
        String::new()
    } else {
        value
    }
}

/// Text from a one-line box, without spaces at either end.
fn one_line(value: &str) -> String {
    value.trim().to_string()
}

/// Why an edit was not made. Shown by the page's script as plain text.
#[derive(Debug, thiserror::Error)]
pub(super) enum EditError {
    #[error("Edits can only be made from the littleR page.")]
    NotFromPage,
    #[error("The requirement does not exist.")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Failed(#[from] PageError),
}

impl From<data_files::Error> for EditError {
    fn from(e: data_files::Error) -> Self {
        match e {
            data_files::Error::RequirementNotFound(_) => Self::NotFound,
            data_files::Error::InvalidRequirement { reason, .. } => Self::Invalid(reason),
            e => Self::Failed(e.into()),
        }
    }
}

impl IntoResponse for EditError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::NotFromPage => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Failed(e) => {
                log::error!("{e}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The change could not be made. See the log for details.",
                )
                    .into_response();
            }
        };
        (status, self.to_string()).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_uses_the_line_endings_of_the_files() {
        assert_eq!(text("a\r\nb\r\n"), "a\nb\n");
        assert_eq!(text(" \r\n "), "");
        assert_eq!(one_line("  a b "), "a b");
    }
}
