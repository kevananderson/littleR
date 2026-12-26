//! The Config page, for editing the configuration, and the addresses its
//! script sends each change to.
//!
//! Every change is checked by the ORM with the requirements, written to the
//! config file, and kept under the address of the page, so Ctrl+Z on the
//! page undoes it. Each answer is the page's parts as they are now.
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use askama::Template;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use data_files::config::{same_type_name, tidy_type_name, LabelsConfig, LOWEST_PORT};
use data_files::{Config, Item, Orm, Requirements};
use serde::{Deserialize, Serialize};

use super::colors::{self, Named};
use super::edit::{self, EditError};
use super::{render, PageError};

/// The address of the page, and the scope of its changes.
pub(super) const PAGE: &str = "/config";

/// A mark of the config, without the highest indexes, that changes when the
/// config does, so that a page can tell it changed since it was shown.
pub(super) fn stamp(config: &Config) -> String {
    let mut config = config.clone();
    config.index = Default::default();
    let mut hasher = DefaultHasher::new();
    format!("{config:?}").hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[derive(Template)]
#[template(path = "config.html")]
struct ConfigPage {
    shown: Shown,
    /// The types part, as HTML.
    types: String,
    last_r: String,
    last_p: String,
}

/// What the page shows that a change can change.
#[derive(Serialize)]
struct Shown {
    /// The types part, as HTML.
    types: String,
    lower_case: bool,
    dash_only: bool,
    port: u16,
    code_path: String,
    /// Whether the code path is not a folder.
    code_path_missing: bool,
    stamp: String,
}

/// The list of types.
#[derive(Template)]
#[template(path = "config_types.html")]
struct TypesPart {
    types: Vec<TypeRow>,
    colors: Vec<Named>,
}

struct TypeRow {
    name: String,
    color: String,
    /// Whether the color is one of the named colors offered.
    named: bool,
    /// How many requirements are of the type.
    count: usize,
}

async fn shown(orm: &Orm, config: &Config) -> Result<Shown, PageError> {
    let requirements = orm.requirements().await?;
    let colors = colors::sorted();
    let types = (config.requirements.types.iter())
        .map(|name| {
            let color = config.color.kind.get(name).cloned().unwrap_or_default();
            TypeRow {
                named: colors.iter().any(|c| c.name.eq_ignore_ascii_case(&color)),
                count: (requirements.values())
                    .filter(|requirement| requirement.kind == *name)
                    .count(),
                name: name.clone(),
                color: color.to_lowercase(),
            }
        })
        .collect();
    let code_path = config.directories.code_path.clone();
    Ok(Shown {
        types: TypesPart { types, colors }.render()?,
        lower_case: config.labels.lower_case,
        dash_only: config.labels.dash_only,
        port: config.server.port,
        code_path_missing: !orm.project_folder().join(&code_path).is_dir(),
        code_path: code_path.display().to_string(),
        stamp: stamp(config),
    })
}

/// Shows the Config page.
pub(super) async fn page(State(orm): State<Orm>) -> Result<Response, PageError> {
    let config = orm.config().await?;
    let shown = shown(&orm, &config).await?;
    let index = |last: Option<String>| last.unwrap_or_else(|| "none yet".into());
    render(&ConfigPage {
        types: shown.types.clone(),
        shown,
        last_r: index(config.index.last_r.map(|r| r.to_string())),
        last_p: index(config.index.last_p.map(|p| p.to_string())),
    })
}

/// The mark of the config now, for pages to tell whether it changed.
pub(super) async fn current_stamp(State(orm): State<Orm>) -> Result<Response, PageError> {
    Ok(stamp(&orm.config().await?).into_response())
}

/// The answer to a change: the page's parts, and the name of the type it
/// named, if any.
#[derive(Serialize)]
struct Answer {
    #[serde(flatten)]
    shown: Shown,
    name: Option<String>,
}

/// Makes a change and answers with the page's parts.
async fn change<F>(
    orm: &Orm,
    headers: &HeaderMap,
    name: Option<String>,
    change: F,
) -> Result<Response, EditError>
where
    F: FnOnce(&mut Config, &mut Requirements) -> Result<(), String> + Send + 'static,
{
    edit::from_page(headers)?;
    let config = orm.change_config(PAGE, change).await?;
    let shown = shown(orm, &config).await?;
    Ok(Json(Answer { shown, name }).into_response())
}

/// The position of the type named `name`.
fn type_at(config: &Config, name: &str) -> Result<usize, String> {
    (config.requirements.types.iter())
        .position(|kind| kind == name)
        .ok_or_else(|| format!("There is no type named `{name}`."))
}

/// Adds a type, named "new type" or the first free "new type 2", "new type
/// 3"…, with the next color of the cycle.
pub(super) async fn add_type(
    State(orm): State<Orm>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let config = orm.config().await?;
    let taken =
        |name: &str| (config.requirements.types.iter()).any(|kind| same_type_name(kind, name));
    let name = (1..)
        .map(|n| match n {
            1 => "new type".to_string(),
            n => format!("new type {n}"),
        })
        .find(|name| !taken(name))
        .expect("some name is free");
    let added = name.clone();
    change(&orm, &headers, Some(name), move |config, _| {
        let color = config.new_type_color().to_string();
        config.requirements.types.push(added.clone());
        config.color.kind.insert(added, color);
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct RenameForm {
    #[serde(rename = "type")]
    kind: String,
    name: String,
}

/// Renames a type, in its requirements and its color too.
pub(super) async fn rename_type(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<RenameForm>,
) -> Result<Response, EditError> {
    let new = tidy_type_name(&form.name);
    if new.is_empty() {
        return Err(EditError::Invalid("A type needs a name.".into()));
    }
    let old = form.kind;
    change(
        &orm,
        &headers,
        Some(new.clone()),
        move |config, requirements| {
            let at = type_at(config, &old)?;
            if new == old {
                return Ok(());
            }
            config.requirements.types[at] = new.clone();
            if let Some(color) = config.color.kind.remove(&old) {
                config.color.kind.insert(new.clone(), color);
            }
            for requirement in requirements.values_mut() {
                if requirement.kind == old {
                    requirement.kind = new.clone();
                }
            }
            Ok(())
        },
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct ColorForm {
    #[serde(rename = "type")]
    kind: String,
    color: String,
}

/// Gives a type a color.
pub(super) async fn color_type(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<ColorForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _| {
        type_at(config, &form.kind)?;
        config
            .color
            .kind
            .insert(form.kind, form.color.trim().into());
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct MoveForm {
    #[serde(rename = "type")]
    kind: String,
    /// The type it goes before; last if there is none.
    before: Option<String>,
}

/// Moves a type in the list.
pub(super) async fn move_type(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<MoveForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _| {
        let at = type_at(config, &form.kind)?;
        let types = &mut config.requirements.types;
        let kind = types.remove(at);
        let to = match &form.before {
            Some(before) => (types.iter())
                .position(|other| other == before)
                .ok_or_else(|| format!("There is no type named `{before}`."))?,
            None => types.len(),
        };
        types.insert(to, kind);
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct RemoveForm {
    #[serde(rename = "type")]
    kind: String,
    /// The type its requirements are given first, if it has any.
    to: Option<String>,
}

/// Takes a type off the list, after giving its requirements another type.
pub(super) async fn remove_type(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<RemoveForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, requirements| {
        let at = type_at(config, &form.kind)?;
        if config.requirements.types.len() == 1 {
            return Err("The last type cannot be removed.".into());
        }
        if let Some(to) = form.to.filter(|to| !to.is_empty()) {
            type_at(config, &to)?;
            if to == form.kind {
                return Err("Its requirements must be given another type.".into());
            }
            for requirement in requirements.values_mut() {
                if requirement.kind == form.kind {
                    requirement.kind = to.clone();
                }
            }
        }
        config.requirements.types.remove(at);
        config.color.kind.remove(&form.kind);
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) struct LabelsForm {
    lower_case: bool,
    dash_only: bool,
}

/// Sets the label rules; every label is made to follow them.
pub(super) async fn labels(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<LabelsForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _| {
        config.labels = LabelsConfig {
            lower_case: form.lower_case,
            dash_only: form.dash_only,
        };
        Ok(())
    })
    .await
}

/// What label rules would change in the labels in use.
#[derive(Serialize)]
struct LabelChanges {
    changes: Vec<String>,
}

/// Lists the labels that the given rules would change, each as "old → new",
/// noting the ones that would become the same label.
pub(super) async fn labels_preview(
    State(orm): State<Orm>,
    Query(form): Query<LabelsForm>,
) -> Result<Response, PageError> {
    let rules = LabelsConfig {
        lower_case: form.lower_case,
        dash_only: form.dash_only,
    };
    let in_use: BTreeSet<String> = (orm.requirements().await?.into_values())
        .flat_map(|requirement| requirement.label)
        .collect();
    let mut becomes: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for label in &in_use {
        becomes.entry(rules.clean(label)).or_default().push(label);
    }
    let mut changes = Vec::new();
    for (new, olds) in &becomes {
        for old in olds.iter().filter(|old| **old != new) {
            let merged = if olds.len() > 1 { " (merged)" } else { "" };
            changes.push(format!("{old} → {new}{merged}"));
        }
    }
    Ok(Json(LabelChanges { changes }).into_response())
}

#[derive(Deserialize)]
pub(super) struct PortForm {
    port: String,
}

/// Sets the port, used the next time littleR starts.
pub(super) async fn port(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<PortForm>,
) -> Result<Response, EditError> {
    let port = form.port.trim().parse::<u16>().unwrap_or(0);
    if port < LOWEST_PORT {
        return Err(EditError::Invalid(format!(
            "The port must be a number from {LOWEST_PORT} to 65535."
        )));
    }
    change(&orm, &headers, None, move |config, _| {
        config.server.port = port;
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct CodePathForm {
    path: String,
}

/// Sets the code path. A folder that does not exist is taken, with a
/// warning on the page.
pub(super) async fn code_path(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<CodePathForm>,
) -> Result<Response, EditError> {
    let path = PathBuf::from(edit::one_line(&form.path));
    change(&orm, &headers, None, move |config, _| {
        config.directories.code_path = path;
        Ok(())
    })
    .await
}

/// The answer to an undo or a redo.
#[derive(Serialize)]
struct StepAnswer {
    note: &'static str,
    /// The page's parts as they are now, if something changed.
    shown: Option<Shown>,
}

/// Undoes the latest change made on the page.
pub(super) async fn undo(
    State(orm): State<Orm>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    edit::from_page(&headers)?;
    let now = orm.undo(PAGE).await?;
    step_answer(&orm, now, "Undone.", "Nothing to undo on this page.").await
}

/// Redoes the change undone last on the page.
pub(super) async fn redo(
    State(orm): State<Orm>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    edit::from_page(&headers)?;
    let now = orm.redo(PAGE).await?;
    step_answer(&orm, now, "Redone.", "Nothing to redo on this page.").await
}

async fn step_answer(
    orm: &Orm,
    now: Option<Item>,
    done: &'static str,
    nothing: &'static str,
) -> Result<Response, EditError> {
    let answer = match now {
        Some(Item::Config(config, _)) => StepAnswer {
            note: done,
            shown: Some(shown(orm, &config).await?),
        },
        _ => StepAnswer {
            note: nothing,
            shown: None,
        },
    };
    Ok(Json(answer).into_response())
}
