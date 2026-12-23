//! The page of one project, and the addresses its script sends changes to.
//!
//! The page has three views, chosen in its submenu:
//!
//! - organize, at `/project/<p index>`: the requirements as a numbered
//!   outline, where they can be moved by dragging and collapsed;
//! - config, at `/project/<p index>/config`: the project's configuration,
//!   which can be changed, above the outline;
//! - add/remove, at `/project/<p index>/add-remove`: the outline, each
//!   requirement with a minus that removes it; below it a filter bar; and
//!   below that the requirements not in the project that pass the filter,
//!   each with a plus that adds it.
//!
//! Every change is kept under `/project/<p index>`, whatever the view, so
//! Ctrl+Z on any view of a project undoes the changes made on its views.
use askama::Template;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use data_files::config::ColorConfig;
use data_files::project::{Node, Place};
use data_files::{Item, Orm, PIndex, Project, RIndex, Requirements};
use serde::{Deserialize, Serialize};

use super::edit::{self, one_line, EditError};
use super::linked::Known;
use super::{not_found, render, shown_title, shown_title_html, type_style, FilterBar, PageError};

/// The views of the page.
const ORGANIZE: &str = "organize";
const CONFIG: &str = "config";
const ADD_REMOVE: &str = "add-remove";

#[derive(Template)]
#[template(path = "project.html")]
struct ProjectPage {
    p: PIndex,
    project: Project,
    /// The project's name as HTML, with its indexes boxed.
    name: String,
    /// The indexes that exist, separated by spaces, for the script that
    /// lists the indexes typed in the name.
    known_r: String,
    known_p: String,
    /// The view shown: [`ORGANIZE`], [`CONFIG`] or [`ADD_REMOVE`].
    mode: &'static str,
    outline: Vec<OutlineRow>,
    /// In the add/remove view, the requirements not in the project;
    /// otherwise empty.
    available: Vec<AvailableRow>,
    /// The values of every requirement, in or out of the project, for the
    /// filter bar of the add/remove view.
    filters: FilterBar,
}

/// The outline, as the page shows it.
#[derive(Template)]
#[template(path = "project_outline.html")]
struct OutlinePart {
    p: PIndex,
    outline: Vec<OutlineRow>,
}

/// The requirements not in the project, as the add/remove view shows them.
#[derive(Template)]
#[template(path = "project_available.html")]
struct AvailablePart {
    available: Vec<AvailableRow>,
}

/// One requirement of the outline.
struct OutlineRow {
    /// Its place in the outline, such as `1.2`.
    number: String,
    /// How deep it is; 0 at the top.
    depth: usize,
    r: RIndex,
    /// Its title, or its requirement when it has none. Empty if the
    /// requirement does not exist.
    text: String,
    /// Its type, and its component. Empty if the requirement does not exist.
    kind: String,
    /// The style of its type's color.
    kind_style: String,
    component: String,
    /// Its labels, sorted. Empty if the requirement does not exist.
    labels: Vec<String>,
    /// Its own title and requirement, for the pop-up shown over its title.
    title: String,
    requirement: String,
    /// Whether there are requirements below it, which can be collapsed.
    has_children: bool,
}

/// One requirement not in the project.
struct AvailableRow {
    r: RIndex,
    kind: String,
    /// The style of its type's color.
    kind_style: String,
    /// Its title, or its requirement when it has none, as HTML with its r
    /// indexes boxed.
    text: String,
    /// Its component as written, for the filter bar, and as HTML.
    component: String,
    component_html: String,
    labels: Vec<String>,
    /// Its own title, as HTML, and requirement, for the pop-up shown over
    /// its title.
    title: String,
    requirement: String,
}

/// Shows the organize view at `/project/<p index>`.
pub(super) async fn organize(orm: State<Orm>, p: Path<String>) -> Result<Response, PageError> {
    show(orm, p, ORGANIZE).await
}

/// Shows the config view at `/project/<p index>/config`.
pub(super) async fn config(orm: State<Orm>, p: Path<String>) -> Result<Response, PageError> {
    show(orm, p, CONFIG).await
}

/// Shows the add/remove view at `/project/<p index>/add-remove`.
pub(super) async fn add_remove(orm: State<Orm>, p: Path<String>) -> Result<Response, PageError> {
    show(orm, p, ADD_REMOVE).await
}

async fn show(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    mode: &'static str,
) -> Result<Response, PageError> {
    let Ok(p) = p.parse::<PIndex>() else {
        return not_found().await;
    };
    let Some(project) = orm.project(p).await? else {
        return not_found().await;
    };
    let requirements = orm.requirements().await?;
    let colors = orm.config().await?.color;
    let known = Known::load(&orm).await?;
    let outline = outline(&project, &requirements, &colors, &known);
    let (available, filters) = if mode == ADD_REMOVE {
        (
            available(&project, &requirements, &colors, &known),
            FilterBar::new(requirements.values(), &colors),
        )
    } else {
        (Vec::new(), FilterBar::default())
    };
    render(&ProjectPage {
        p,
        name: known.html(&project.config.name, true),
        known_r: known.r_list(),
        known_p: known.p_list(),
        project,
        mode,
        outline,
        available,
        filters,
    })
}

/// The rows of a project's outline.
fn outline(
    project: &Project,
    requirements: &Requirements,
    colors: &ColorConfig,
    known: &Known,
) -> Vec<OutlineRow> {
    let mut rows = Vec::new();
    add_rows(&project.organization, "", 0, requirements, &mut rows);
    for row in &mut rows {
        row.kind_style = type_style(colors, &row.kind);
        // The texts shown, with their r indexes boxed.
        if let Some(requirement) = requirements.get(&row.r) {
            row.text = shown_title_html(requirement, known);
            row.component = known.html(&requirement.component, false);
            row.title = known.html(&requirement.title, false);
        }
    }
    rows
}

/// Add the rows for `nodes` and everything below them, numbered after
/// `prefix`.
fn add_rows(
    nodes: &[Node],
    prefix: &str,
    depth: usize,
    requirements: &Requirements,
    rows: &mut Vec<OutlineRow>,
) {
    for (i, node) in nodes.iter().enumerate() {
        let number = format!("{prefix}{}", i + 1);
        let requirement = requirements.get(&node.r);
        rows.push(OutlineRow {
            number: number.clone(),
            depth,
            r: node.r,
            text: requirement.map(shown_title).unwrap_or_default(),
            kind: requirement.map(|r| r.kind.clone()).unwrap_or_default(),
            kind_style: String::new(),
            component: requirement.map(|r| r.component.clone()).unwrap_or_default(),
            labels: (requirement.iter())
                .flat_map(|r| r.label.iter().cloned())
                .collect(),
            title: requirement.map(|r| r.title.clone()).unwrap_or_default(),
            requirement: (requirement.map(|r| r.requirement.clone())).unwrap_or_default(),
            has_children: !node.children.is_empty(),
        });
        add_rows(
            &node.children,
            &format!("{number}."),
            depth + 1,
            requirements,
            rows,
        );
    }
}

/// The requirements not in the project, sorted by r index.
fn available(
    project: &Project,
    requirements: &Requirements,
    colors: &ColorConfig,
    known: &Known,
) -> Vec<AvailableRow> {
    let in_project = project.indexes();
    let mut rows: Vec<_> = (requirements.iter())
        .filter(|(r, _)| !in_project.contains(r))
        .map(|(r, requirement)| AvailableRow {
            r: *r,
            kind: requirement.kind.clone(),
            kind_style: type_style(colors, &requirement.kind),
            text: shown_title_html(requirement, known),
            component: requirement.component.clone(),
            component_html: known.html(&requirement.component, false),
            labels: requirement.label.iter().cloned().collect(),
            title: known.html(&requirement.title, false),
            requirement: requirement.requirement.clone(),
        })
        .collect();
    rows.sort_by_key(|row| row.r);
    rows
}

/// The address of a project's page, which the changes made on all its views
/// are kept under.
fn page_of(p: PIndex) -> String {
    format!("/project/{p}")
}

/// The configuration, as the config view sends it.
#[derive(Deserialize)]
pub(super) struct ConfigForm {
    name: Option<String>,
}

/// Changes the parameters of the configuration that were sent. Answers with
/// the name as it is then, written and as HTML (see [`NameAnswer`]).
pub(super) async fn edit_config(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
    Form(form): Form<ConfigForm>,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let project = orm
        .change_project(p, page_of(p), move |project| {
            if let Some(name) = form.name {
                project.config.name = one_line(&name);
            }
            Ok(())
        })
        .await?;
    let known = Known::load(&orm).await?;
    Ok(Json(NameAnswer {
        name: project.config.name.clone(),
        html: known.html(&project.config.name, true),
    })
    .into_response())
}

/// The project's name after a change, as written and as HTML with its
/// indexes boxed.
#[derive(Serialize)]
struct NameAnswer {
    name: String,
    html: String,
}

/// The requirement to add, as the add/remove view sends it, and where it
/// goes when it was dragged into the outline. With neither `before` nor
/// `under`, it goes last at the top level.
#[derive(Deserialize)]
pub(super) struct AddForm {
    r: String,
    before: Option<String>,
    under: Option<String>,
}

/// The outline and the list of requirements not in the project, as they are
/// now, for the page to show.
#[derive(Serialize)]
struct Parts {
    outline: String,
    available: String,
}

/// Adds a requirement to the project's organization, at the place it was
/// dropped or else at the end of the top level, and answers with the outline
/// and the list of requirements not in the project. Adding it and placing it
/// is one change.
pub(super) async fn add_requirement(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
    Form(form): Form<AddForm>,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let r = parse_r(&form.r)?;
    let place = parse_place(form.before, form.under)?;
    let project = orm
        .change_project(p, page_of(p), move |project| {
            project.organization.push(Node {
                r,
                children: Vec::new(),
            });
            match place {
                Place::End => Ok(()),
                place => project.move_to(r, place),
            }
        })
        .await?;
    Ok(Json(parts(&orm, p, &project).await?).into_response())
}

/// A move, as the organize view sends it: the requirement, and where it goes.
/// With neither `before` nor `under`, it goes last at the top level.
#[derive(Deserialize)]
pub(super) struct MoveForm {
    r: String,
    before: Option<String>,
    under: Option<String>,
}

/// Moves a requirement, with everything below it, and answers with the
/// outline and the list of requirements not in the project.
pub(super) async fn move_requirement(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
    Form(form): Form<MoveForm>,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let r = parse_r(&form.r)?;
    let place = parse_place(form.before, form.under)?;
    let project = orm
        .change_project(p, page_of(p), move |project| project.move_to(r, place))
        .await?;
    Ok(Json(parts(&orm, p, &project).await?).into_response())
}

/// The requirement to remove, as the add/remove view sends it.
#[derive(Deserialize)]
pub(super) struct RemoveForm {
    r: String,
}

/// Takes a requirement out of the project, leaving the requirements below it
/// in its place, and answers with the outline and the list of requirements
/// not in the project.
pub(super) async fn remove_requirement(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
    Form(form): Form<RemoveForm>,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let r = parse_r(&form.r)?;
    let project = orm
        .change_project(p, page_of(p), move |project| project.remove(r))
        .await?;
    Ok(Json(parts(&orm, p, &project).await?).into_response())
}

/// Where a requirement goes: before or under another, or else last at the top
/// level.
fn parse_place(before: Option<String>, under: Option<String>) -> Result<Place, EditError> {
    Ok(match (before, under) {
        (Some(before), None) => Place::Before(parse_r(&before)?),
        (None, Some(under)) => Place::Under(parse_r(&under)?),
        (None, None) => Place::End,
        (Some(_), Some(_)) => {
            return Err(EditError::Invalid(
                "A requirement goes either before or under another, not both.".into(),
            ))
        }
    })
}

fn parse_r(r: &str) -> Result<RIndex, EditError> {
    r.parse()
        .map_err(|_| EditError::NotFound(edit::NO_REQUIREMENT))
}

async fn parts(orm: &Orm, p: PIndex, project: &Project) -> Result<Parts, PageError> {
    let requirements = orm.requirements().await?;
    let colors = orm.config().await?.color;
    let known = Known::load(orm).await?;
    Ok(Parts {
        outline: OutlinePart {
            p,
            outline: outline(project, &requirements, &colors, &known),
        }
        .render()?,
        available: AvailablePart {
            available: available(project, &requirements, &colors, &known),
        }
        .render()?,
    })
}

/// The answer to an undo or a redo.
#[derive(Serialize)]
struct StepAnswer {
    /// A short note for the user.
    note: &'static str,
    /// The project's name as it is now, as written and as HTML, if something
    /// changed.
    name: Option<NameAnswer>,
    /// The outline and the list as they are now, if something changed.
    parts: Option<Parts>,
}

/// Undoes the latest change made on the project's views.
pub(super) async fn undo(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let now = orm.undo(page_of(p)).await?;
    step_answer(&orm, now, "Undone.", "Nothing to undo on this project.").await
}

/// Redoes the change undone last on the project's views.
pub(super) async fn redo(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let now = orm.redo(page_of(p)).await?;
    step_answer(&orm, now, "Redone.", "Nothing to redo on this project.").await
}

/// The project after an undo or a redo, for the page to show.
async fn step_answer(
    orm: &Orm,
    now: Option<Item>,
    done: &'static str,
    nothing: &'static str,
) -> Result<Response, EditError> {
    // Only projects are changed on a project's page.
    let Some(Item::Project(p, project)) = now else {
        return Ok(Json(StepAnswer {
            note: nothing,
            name: None,
            parts: None,
        })
        .into_response());
    };
    let known = Known::load(orm).await?;
    let answer = StepAnswer {
        note: done,
        name: Some(NameAnswer {
            name: project.config.name.clone(),
            html: known.html(&project.config.name, true),
        }),
        parts: Some(parts(orm, p, &project).await?),
    };
    Ok(Json(answer).into_response())
}

/// Checks that the edit came from the page and is for a valid p index.
/// Whether the project exists is checked when it is changed.
fn start_edit(p: &str, headers: &HeaderMap) -> Result<PIndex, EditError> {
    edit::from_page(headers)?;
    p.parse().map_err(|_| EditError::NotFound(edit::NO_PROJECT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_files::Requirement;

    fn node(n: u32, children: Vec<Node>) -> Node {
        Node {
            r: RIndex::new(n).unwrap(),
            children,
        }
    }

    #[test]
    fn rows_are_numbered_as_an_outline() {
        let tree = [
            node(1, vec![node(2, vec![]), node(3, vec![node(4, vec![])])]),
            node(5, vec![]),
        ];
        let mut rows = Vec::new();
        add_rows(&tree, "", 0, &Requirements::new(), &mut rows);
        let numbers: Vec<_> = rows
            .iter()
            .map(|row| (row.number.as_str(), row.depth))
            .collect();
        assert_eq!(
            numbers,
            [("1", 0), ("1.1", 1), ("1.2", 1), ("1.2.1", 2), ("2", 0)]
        );
    }

    #[test]
    fn requirements_anywhere_in_the_project_are_not_available() {
        let requirements: Requirements = (1..=4)
            .map(|n| (RIndex::new(n).unwrap(), Requirement::default()))
            .collect();
        let project = Project {
            config: data_files::project::ProjectConfig {
                name: "Test".into(),
            },
            organization: vec![node(3, vec![node(1, vec![])])],
        };
        let rows: Vec<_> = available(
            &project,
            &requirements,
            &ColorConfig::default(),
            &Known::default(),
        )
        .iter()
        .map(|row| row.r.number())
        .collect();
        assert_eq!(rows, [2, 4]);
    }
}
