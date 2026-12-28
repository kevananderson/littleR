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
use data_files::config::{FieldValues, Format, Owner};
use data_files::project::{Node, Place};
use data_files::{Config, Item, Orm, PIndex, Project, RIndex, Requirements};
use serde::{Deserialize, Serialize};

use super::columns::{self, Cell, Column, FilterColumn};
use super::edit::{self, one_line, text, EditError};
use super::fields::{self, FieldBox};
use super::linked::Known;
use super::{not_found, render, PageError};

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
    /// In the config view, a box for each of the project's fields;
    /// otherwise empty.
    fields: Vec<FieldBox>,
    /// The view shown: [`ORGANIZE`], [`CONFIG`] or [`ADD_REMOVE`].
    mode: &'static str,
    /// The columns after the index, as the config names them.
    columns: Vec<Column>,
    outline: Vec<OutlineRow>,
    /// In the add/remove view, the requirements not in the project;
    /// otherwise empty.
    available: Vec<AvailableRow>,
    /// The values of every requirement, in or out of the project, for the
    /// filter bar of the add/remove view; otherwise empty.
    filters: Vec<FilterColumn>,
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
    /// Whether there are requirements below it, which can be collapsed.
    has_children: bool,
    /// The cells of the columns; empty but for the title, which says it is
    /// missing, if the requirement does not exist.
    cells: Vec<Cell>,
    /// The values for the filter, by column.
    data: Vec<(String, String)>,
}

/// One requirement not in the project.
struct AvailableRow {
    r: RIndex,
    cells: Vec<Cell>,
    data: Vec<(String, String)>,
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
    let config = orm.config().await?;
    let known = Known::load(&orm).await?;
    let columns = columns::columns(&config);
    let outline = outline(&project, &requirements, &config, &known);
    let (available, filters) = if mode == ADD_REMOVE {
        (
            available(&project, &requirements, &config, &known),
            columns::filters(&columns, requirements.values(), &config),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let fields = if mode == CONFIG {
        fields::project_boxes(&config, &project)
    } else {
        Vec::new()
    };
    render(&ProjectPage {
        p,
        fields,
        name: known.html(&project.config.name, true),
        known_r: known.r_list(),
        known_p: known.p_list(),
        project,
        mode,
        columns,
        outline,
        available,
        filters,
    })
}

/// The text shown in the title of a requirement the project names that
/// does not exist.
const MISSING: &str = r#"<em class="text-body-secondary">(missing)</em>"#;

/// The rows of a project's outline.
fn outline(
    project: &Project,
    requirements: &Requirements,
    config: &Config,
    known: &Known,
) -> Vec<OutlineRow> {
    let columns = columns::columns(config);
    let mut rows = Vec::new();
    add_rows(&project.organization, "", 0, &mut rows);
    for row in &mut rows {
        let requirement = requirements.get(&row.r);
        (row.cells, row.data) = columns::cells(&columns, requirement, config, known, Some(MISSING));
    }
    rows
}

/// Add the rows for `nodes` and everything below them, numbered after
/// `prefix`, without their cells.
fn add_rows(nodes: &[Node], prefix: &str, depth: usize, rows: &mut Vec<OutlineRow>) {
    for (i, node) in nodes.iter().enumerate() {
        let number = format!("{prefix}{}", i + 1);
        rows.push(OutlineRow {
            number: number.clone(),
            depth,
            r: node.r,
            has_children: !node.children.is_empty(),
            cells: Vec::new(),
            data: Vec::new(),
        });
        add_rows(&node.children, &format!("{number}."), depth + 1, rows);
    }
}

/// The requirements not in the project, sorted by r index.
fn available(
    project: &Project,
    requirements: &Requirements,
    config: &Config,
    known: &Known,
) -> Vec<AvailableRow> {
    let columns = columns::columns(config);
    let in_project = project.indexes();
    let mut rows: Vec<_> = (requirements.iter())
        .filter(|(r, _)| !in_project.contains(r))
        .map(|(r, requirement)| {
            let (cells, data) = columns::cells(&columns, Some(requirement), config, known, None);
            AvailableRow { r: *r, cells, data }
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

/// Changes the fields that were sent, each named as in the config: only
/// those that changed. Long text keeps its lines; the others are one line.
/// Answers with the project's name and values as they are then (see
/// [`NameAnswer`]).
pub(super) async fn edit_config(
    State(orm): State<Orm>,
    Path(p): Path<String>,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> Result<Response, EditError> {
    let p = start_edit(&p, &headers)?;
    let config = orm.config().await?;
    let sent: Vec<(String, String)> = (form.into_iter())
        .map(|(name, value)| {
            let long = (config.table(Owner::Projects, &name))
                .is_some_and(|table| table.format == Format::LongText);
            let value = if long { text(&value) } else { one_line(&value) };
            (name, value)
        })
        .collect();
    let project = orm
        .change_project(p, page_of(p), move |project| {
            for (name, value) in sent {
                project.set_value(&name, value);
            }
            Ok(())
        })
        .await?;
    let known = Known::load(&orm).await?;
    Ok(Json(NameAnswer::new(&config, &project, &known)).into_response())
}

/// The project's name after a change, as written and as HTML with its
/// indexes boxed, and the values of its fields as written, by name.
#[derive(Serialize)]
struct NameAnswer {
    name: String,
    html: String,
    values: Vec<(String, String)>,
}

impl NameAnswer {
    fn new(config: &Config, project: &Project, known: &Known) -> Self {
        Self {
            name: project.config.name.clone(),
            html: known.html(&project.config.name, true),
            values: (config.projects.fields.iter())
                .map(|name| (name.clone(), project.value(name).to_string()))
                .collect(),
        }
    }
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
    let config = orm.config().await?;
    let known = Known::load(orm).await?;
    Ok(Parts {
        outline: OutlinePart {
            p,
            outline: outline(project, &requirements, &config, &known),
        }
        .render()?,
        available: AvailablePart {
            available: available(project, &requirements, &config, &known),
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
    let config = orm.config().await?;
    let answer = StepAnswer {
        note: done,
        name: Some(NameAnswer::new(&config, &project, &known)),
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
        add_rows(&tree, "", 0, &mut rows);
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
                ..Default::default()
            },
            organization: vec![node(3, vec![node(1, vec![])])],
        };
        let rows: Vec<_> = available(
            &project,
            &requirements,
            &Config::default(),
            &Known::default(),
        )
        .iter()
        .map(|row| row.r.number())
        .collect();
        assert_eq!(rows, [2, 4]);
    }
}
