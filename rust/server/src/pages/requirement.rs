//! The page for viewing and editing one requirement, and the addresses its
//! script sends each edited part to.
//!
//! The page sends each text field that changed on its own, once a second
//! while they change, and when the cursor leaves a field. The ORM writes the
//! changes to the files.
//!
//! Every change is kept under the address of the page, so Ctrl+Z on a page
//! undoes only the changes made on it.
use std::collections::BTreeSet;

use askama::Template;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Json};
use data_files::project::Node;
use data_files::{Item, Orm, PIndex, Project, RIndex, Requirement};
use serde::{Deserialize, Serialize};

use super::edit::{self, one_line, text, EditError};
use super::linked::Known;
use super::{not_found, render, type_style, PageError};

#[derive(Template)]
#[template(path = "requirement.html")]
struct RequirementPage {
    r: RIndex,
    requirement: Requirement,
    /// The types to choose from, each with the style of its color: the
    /// configured ones, and the requirement's
    /// own type if it is not one of them.
    types: Vec<(String, String)>,
    /// The style of the requirement's own type.
    type_style: String,
    /// The projects that hold the requirement, as "p000001 littleR", in
    /// index order and separated by commas; empty if there are none.
    projects: String,
    /// The indexes that exist, separated by spaces, for the script that
    /// lists the indexes typed in the fields.
    known_r: String,
    known_p: String,
    /// Where the requirement is in a project, when the page is shown as part
    /// of one.
    place: Option<Place>,
}

/// Where a requirement is in a project: its outline number, its line in
/// outline order out of how many, and the requirements before and after it.
#[derive(Debug, PartialEq, Eq)]
struct Place {
    p: PIndex,
    number: String,
    line: usize,
    total: usize,
    previous: Option<RIndex>,
    next: Option<RIndex>,
}

impl Place {
    /// Where `r` is in `project`, if it is there.
    fn find(p: PIndex, project: &Project, r: RIndex) -> Option<Self> {
        fn add(nodes: &[Node], prefix: &str, rows: &mut Vec<(RIndex, String)>) {
            for (i, node) in nodes.iter().enumerate() {
                let number = format!("{prefix}{}", i + 1);
                rows.push((node.r, number.clone()));
                add(&node.children, &format!("{number}."), rows);
            }
        }
        let mut rows = Vec::new();
        add(&project.organization, "", &mut rows);
        let at = rows.iter().position(|(row, _)| *row == r)?;
        Some(Self {
            p,
            number: rows[at].1.clone(),
            line: at + 1,
            total: rows.len(),
            previous: at.checked_sub(1).map(|before| rows[before].0),
            next: rows.get(at + 1).map(|(after, _)| *after),
        })
    }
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
    show(&orm, r, None).await
}

/// Shows the page for a requirement as part of a project, at
/// `/requirement/<r index>/<p index>`. If the project does not hold it, the
/// browser is sent to the requirement's own page.
pub(super) async fn page_in_project(
    State(orm): State<Orm>,
    Path((r, p)): Path<(String, String)>,
) -> Result<Response, PageError> {
    let Ok(r) = r.parse::<RIndex>() else {
        return not_found().await;
    };
    let place = match p.parse::<PIndex>() {
        Ok(p) => (orm.project(p).await?).and_then(|project| Place::find(p, &project, r)),
        Err(_) => None,
    };
    match place {
        Some(place) => show(&orm, r, Some(place)).await,
        None => Ok(Redirect::to(&format!("/requirement/{r}")).into_response()),
    }
}

async fn show(orm: &Orm, r: RIndex, place: Option<Place>) -> Result<Response, PageError> {
    let Some(requirement) = orm.requirement(r).await? else {
        return not_found().await;
    };
    let config = orm.config().await?;
    let mut holding: Vec<_> = (orm.projects().await?.into_iter())
        .filter(|(_, project)| project.indexes().contains(&r))
        .collect();
    holding.sort_by_key(|(p, _)| *p);
    let projects = (holding.iter())
        .map(|(p, project)| format!("{p} {}", project.config.name))
        .collect::<Vec<_>>()
        .join(", ");
    let mut types = config.requirements.types;
    if !types.contains(&requirement.kind) {
        types.push(requirement.kind.clone());
    }
    let known = Known::load(orm).await?;
    render(&RequirementPage {
        r,
        place,
        known_r: known.r_list(),
        known_p: known.p_list(),
        type_style: type_style(&config.color, &requirement.kind),
        projects,
        requirement,
        types: (types.into_iter())
            .map(|kind| {
                let style = type_style(&config.color, &kind);
                (kind, style)
            })
            .collect(),
    })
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
    orm.change_requirement(r, page_of(r), move |requirement| {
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
                *field = if is_one_line {
                    one_line(&value)
                } else {
                    text(&value)
                };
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
    // The label as the label rules keep it, so a label that only differs in
    // the way they change is found to be there already.
    let rules = orm.config().await?.labels;
    let label = rules.clean(&one_line(&form.label));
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
    let requirement =
        (orm.change_requirement(r, page_of(r), move |req| change(&mut req.label))).await?;
    let part = LabelsPart { r, requirement }
        .render()
        .map_err(PageError::from)?;
    Ok(Html(part).into_response())
}

/// The address of a requirement's page, which its changes are kept under.
fn page_of(r: RIndex) -> String {
    format!("/requirement/{r}")
}

/// The answer to an undo or a redo.
#[derive(Serialize)]
struct StepAnswer {
    /// A short note for the user.
    note: &'static str,
    /// The text fields as they are now, if something changed.
    fields: Option<TextFields>,
    /// The labels part as it is now, if something changed.
    labels: Option<String>,
}

/// The text fields of a requirement, named as in the page's form.
#[derive(Serialize)]
struct TextFields {
    #[serde(rename = "type")]
    kind: String,
    title: String,
    requirement: String,
    description: String,
    assumptions: String,
    component: String,
}

/// Deletes the requirement, and takes it out of every project. It cannot be
/// undone. Answers with no text when it is deleted.
pub(super) async fn delete(
    State(orm): State<Orm>,
    Path(r): Path<String>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let r = start_edit(&r, &headers)?;
    orm.delete_requirement(r).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Undoes the latest change made on the requirement's page.
pub(super) async fn undo(
    State(orm): State<Orm>,
    Path(r): Path<String>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let r = start_edit(&r, &headers)?;
    let now = orm.undo(page_of(r)).await?;
    step_answer(now, "Undone.", "Nothing to undo on this page.")
}

/// Redoes the change undone last on the requirement's page.
pub(super) async fn redo(
    State(orm): State<Orm>,
    Path(r): Path<String>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let r = start_edit(&r, &headers)?;
    let now = orm.redo(page_of(r)).await?;
    step_answer(now, "Redone.", "Nothing to redo on this page.")
}

/// The requirement after an undo or a redo, for the page to show.
fn step_answer(
    now: Option<Item>,
    done: &'static str,
    nothing: &'static str,
) -> Result<Response, EditError> {
    // Only requirements are changed on a requirement's page.
    let Some(Item::Requirement(r, requirement)) = now else {
        let answer = StepAnswer {
            note: nothing,
            fields: None,
            labels: None,
        };
        return Ok(Json(answer).into_response());
    };
    let fields = TextFields {
        kind: requirement.kind.clone(),
        title: requirement.title.clone(),
        requirement: requirement.requirement.clone(),
        description: requirement.description.clone(),
        assumptions: requirement.assumptions.clone(),
        component: requirement.component.clone(),
    };
    let labels = LabelsPart { r, requirement }
        .render()
        .map_err(PageError::from)?;
    let answer = StepAnswer {
        note: done,
        fields: Some(fields),
        labels: Some(labels),
    };
    Ok(Json(answer).into_response())
}

/// Checks that the edit came from the page and is for a valid r index.
/// Whether the requirement exists is checked when it is changed.
fn start_edit(r: &str, headers: &HeaderMap) -> Result<RIndex, EditError> {
    edit::from_page(headers)?;
    r.parse()
        .map_err(|_| EditError::NotFound(edit::NO_REQUIREMENT))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(number: u32) -> RIndex {
        format!("r{number:08}").parse().unwrap()
    }

    fn node(number: u32, children: Vec<Node>) -> Node {
        Node {
            r: r(number),
            children,
        }
    }

    #[test]
    fn a_place_is_found_in_outline_order() {
        let p: PIndex = "p000001".parse().unwrap();
        let project = Project {
            organization: vec![
                node(5, vec![node(7, vec![]), node(3, vec![node(9, vec![])])]),
                node(1, vec![]),
            ],
            config: data_files::project::ProjectConfig {
                name: "Test".into(),
            },
        };
        let place = Place::find(p, &project, r(9)).unwrap();
        assert_eq!(
            place,
            Place {
                p,
                number: "1.2.1".into(),
                line: 4,
                total: 5,
                previous: Some(r(3)),
                next: Some(r(1)),
            }
        );
        let first = Place::find(p, &project, r(5)).unwrap();
        assert_eq!((first.previous, first.next), (None, Some(r(7))));
        assert_eq!(Place::find(p, &project, r(1)).unwrap().next, None);
        assert_eq!(Place::find(p, &project, r(2)), None);
    }
}
