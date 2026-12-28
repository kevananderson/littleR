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
use data_files::config::{
    is_keyword, same_type_name, tidy_type_name, Case, FieldConfig, FieldValues, Format, Owner,
    Rules, LOWEST_PORT,
};
use data_files::{Config, Item, Orm, Projects, Requirements};
use serde::{Deserialize, Serialize};

use super::colors::{self, Named};
use super::edit::{self, EditError};
use super::fields::{field_id, shown_name};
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
    last_r: String,
    last_p: String,
}

/// What the page shows that a change can change.
#[derive(Serialize)]
struct Shown {
    /// The types part, as HTML.
    types: String,
    /// The fields part, and the options of each select field, as HTML: of
    /// the requirements, then of the projects.
    fields: String,
    options: String,
    project_fields: String,
    project_options: String,
    /// The checklists of the columns and the pop-up, as HTML.
    columns: String,
    pop_up: String,
    project_columns: String,
    project_pop_up: String,
    /// The tables of the formatting rules, as HTML.
    requirement_rules: String,
    project_rules: String,
    keyword: String,
    port: u16,
    code_path: String,
    /// Whether the code path is not a folder.
    code_path_missing: bool,
    stamp: String,
}

/// The cases a rule can keep, each with its name as shown.
const CASES: [(Case, &str); 4] = [
    (Case::AsTyped, "As typed"),
    (Case::Lower, "Lower"),
    (Case::TitleAll, "Title All"),
    (Case::TitleButSmall, "Title but Small"),
];

/// How one of `owner` is called on the page.
fn noun(owner: Owner) -> &'static str {
    match owner {
        Owner::Requirements => "requirement",
        Owner::Projects => "project",
    }
}

/// `owner` as sent by the page.
fn owner_name(owner: Owner) -> &'static str {
    match owner {
        Owner::Requirements => "requirements",
        Owner::Projects => "projects",
    }
}

/// The start of the ids of `owner`'s parts, so that the requirements' and
/// the projects' do not clash.
fn id_prefix(owner: Owner) -> &'static str {
    match owner {
        Owner::Requirements => "",
        Owner::Projects => "project-",
    }
}

/// The values of the requirements or of the projects.
fn values<'a>(
    owner: Owner,
    requirements: &'a Requirements,
    projects: &'a Projects,
) -> Vec<&'a dyn FieldValues> {
    match owner {
        Owner::Requirements => (requirements.values())
            .map(|r| r as &dyn FieldValues)
            .collect(),
        Owner::Projects => projects.values().map(|p| p as &dyn FieldValues).collect(),
    }
}

/// The values of the requirements or of the projects, to change.
fn values_mut<'a>(
    owner: Owner,
    requirements: &'a mut Requirements,
    projects: &'a mut Projects,
) -> Vec<&'a mut dyn FieldValues> {
    match owner {
        Owner::Requirements => (requirements.values_mut())
            .map(|r| r as &mut dyn FieldValues)
            .collect(),
        Owner::Projects => (projects.values_mut())
            .map(|p| p as &mut dyn FieldValues)
            .collect(),
    }
}

/// A table of the formatting rules of the requirement or the project
/// fields.
#[derive(Template)]
#[template(path = "config_rules.html")]
struct RulesPart {
    /// `requirements` or `projects`.
    table: &'static str,
    rows: Vec<RuleRow>,
    cases: Vec<(&'static str, &'static str)>,
}

/// One field's rules.
struct RuleRow {
    name: String,
    label: String,
    case: &'static str,
    no_end_punctuation: bool,
    dash_only: bool,
}

impl RulesPart {
    /// A row for each field of `owner` that can have rules, in order.
    fn new(config: &Config, owner: Owner) -> Self {
        Self {
            table: owner_name(owner),
            rows: (config.fields_of(owner).iter())
                .filter(|name| config.can_have_rules_of(owner, name))
                .map(|name| {
                    let rules = config.rules_of(owner, name);
                    RuleRow {
                        name: name.clone(),
                        label: shown_name(name),
                        case: rules.case.name(),
                        no_end_punctuation: rules.no_end_punctuation,
                        dash_only: rules.dash_only,
                    }
                })
                .collect(),
            cases: CASES.map(|(case, shown)| (case.name(), shown)).into(),
        }
    }
}

/// The list of types.
#[derive(Template)]
#[template(path = "config_types.html")]
struct TypesPart {
    types: Vec<TypeRow>,
    colors: Vec<Named>,
}

/// The list of fields, each with its options if it is a select field.
#[derive(Template)]
#[template(path = "config_fields.html")]
struct FieldsPart {
    fields: Vec<FieldRow>,
    /// The formats a field can have, as named in the config file.
    formats: Vec<&'static str>,
    /// How one of the owners is called, and the start of the ids.
    noun: &'static str,
    prefix: &'static str,
}

struct FieldRow {
    name: String,
    /// The name made fit for an HTML id.
    id: String,
    /// The name shown, with a capital first letter.
    label: String,
    /// Whether it is one of the fixed fields.
    fixed: bool,
    /// Its format's name, or for a fixed field what it holds.
    format: String,
    required: bool,
    /// Whether it is fixed and always required.
    always: bool,
    /// How many requirements or projects have a value in it.
    count: usize,
}

/// A subsection for each select field, in the order of the fields, listing
/// its options.
#[derive(Template)]
#[template(path = "config_options.html")]
struct OptionsPart {
    sections: Vec<OptionSection>,
    noun: &'static str,
    prefix: &'static str,
}

struct OptionSection {
    name: String,
    id: String,
    label: String,
    /// The default option, or empty if there is none.
    default: String,
    options: Vec<OptionRow>,
}

struct OptionRow {
    name: String,
    /// How many requirements or projects have it.
    count: usize,
    default: bool,
}

fn option_sections(
    config: &Config,
    owner: Owner,
    values: &[&dyn FieldValues],
) -> Vec<OptionSection> {
    (config.named_fields_of(owner))
        .filter_map(|name| {
            let table = config.table(owner, name)?;
            if table.format != Format::Select {
                return None;
            }
            let default = table.default.clone().unwrap_or_default();
            let count = |option: &String| {
                (values.iter())
                    .filter(|values| values.value(name) == option)
                    .count()
            };
            Some(OptionSection {
                name: name.to_string(),
                id: field_id(name),
                label: shown_name(name),
                options: (table.options.iter())
                    .map(|option| OptionRow {
                        name: option.clone(),
                        count: count(option),
                        default: *option == default,
                    })
                    .collect(),
                default,
            })
        })
        .collect()
}

/// A checklist of the fields: those checked, in their order, then the others
/// in the order of the fields.
#[derive(Template)]
#[template(path = "config_checklist.html")]
struct ChecklistPart {
    /// The start of the ids of the check boxes.
    prefix: String,
    /// The rows: each field's name, id, shown name and whether it is checked.
    rows: Vec<(String, String, String, bool)>,
}

impl ChecklistPart {
    fn new(config: &Config, owner: Owner, prefix: &str, checked: &[String]) -> Self {
        let row =
            |name: &String, checked| (name.clone(), field_id(name), shown_name(name), checked);
        let rows = (checked.iter())
            .map(|name| row(name, true))
            .chain(
                (config.fields_of(owner).iter())
                    .filter(|name| !checked.contains(name))
                    .map(|name| row(name, false)),
            )
            .collect();
        Self {
            prefix: format!("{}{prefix}", id_prefix(owner)),
            rows,
        }
    }
}

/// How many requirements or projects have a value in a field.
fn count_values(values: &[&dyn FieldValues], name: &str) -> usize {
    (values.iter())
        .filter(|values| !values.value(name).is_empty())
        .count()
}

/// The rows of `owner`'s fields; `labelled` is how many requirements have
/// labels.
fn field_rows(
    config: &Config,
    owner: Owner,
    values: &[&dyn FieldValues],
    labelled: usize,
) -> Vec<FieldRow> {
    (config.fields_of(owner).iter())
        .map(|name| {
            let table = config.table(owner, name).cloned().unwrap_or_default();
            let fixed = owner.is_fixed(name);
            let format = match (owner, name.as_str()) {
                (Owner::Requirements, "type") => "select, from the types".to_string(),
                (Owner::Requirements, "requirement") => "long text".to_string(),
                (Owner::Requirements, "component") => "text".to_string(),
                (Owner::Requirements, "labels") => "labels".to_string(),
                _ if fixed => "text".to_string(),
                _ => table.format.name().to_string(),
            };
            let required = config.is_required_of(owner, name);
            FieldRow {
                id: field_id(name),
                label: shown_name(name),
                fixed,
                format,
                required,
                always: fixed && required,
                count: match (owner, name.as_str()) {
                    (Owner::Requirements, "labels") => labelled,
                    _ => count_values(values, name),
                },
                name: name.clone(),
            }
        })
        .collect()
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
    let projects = orm.projects().await?;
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
    let labelled = (requirements.values())
        .filter(|requirement| !requirement.labels.is_empty())
        .count();
    let fields = |owner| {
        let values = values(owner, &requirements, &projects);
        let fields = FieldsPart {
            fields: field_rows(config, owner, &values, labelled),
            formats: Format::ALL.iter().map(|format| format.name()).collect(),
            noun: noun(owner),
            prefix: id_prefix(owner),
        };
        let options = OptionsPart {
            sections: option_sections(config, owner, &values),
            noun: noun(owner),
            prefix: id_prefix(owner),
        };
        Ok::<_, askama::Error>((fields.render()?, options.render()?))
    };
    let (requirement_fields, requirement_options) = fields(Owner::Requirements)?;
    let (project_fields, project_options) = fields(Owner::Projects)?;
    let checklist = |owner, prefix, checked: &[String]| {
        ChecklistPart::new(config, owner, prefix, checked).render()
    };
    let code_path = config.directories.code_path.clone();
    Ok(Shown {
        types: TypesPart { types, colors }.render()?,
        fields: requirement_fields,
        options: requirement_options,
        project_fields,
        project_options,
        columns: checklist(Owner::Requirements, "column", &config.requirements.columns)?,
        pop_up: checklist(Owner::Requirements, "pop-up", &config.requirements.pop_up)?,
        project_columns: checklist(Owner::Projects, "column", &config.projects.columns)?,
        project_pop_up: checklist(Owner::Projects, "pop-up", &config.projects.pop_up)?,
        requirement_rules: RulesPart::new(config, Owner::Requirements).render()?,
        project_rules: RulesPart::new(config, Owner::Projects).render()?,
        keyword: config.requirements.keyword.clone(),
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
        shown,
        last_r: index(config.index.last_r.map(|r| r.to_string())),
        last_p: index(config.index.last_p.map(|p| p.to_string())),
    })
}

/// The page's parts as they are now, at `/config/shown`, for the page to
/// put back what a change it did not send left on it.
pub(super) async fn shown_now(State(orm): State<Orm>) -> Result<Response, PageError> {
    let config = orm.config().await?;
    Ok(Json(shown(&orm, &config).await?).into_response())
}

/// The mark of the config now, for pages to tell whether it changed.
pub(super) async fn current_stamp(State(orm): State<Orm>) -> Result<Response, PageError> {
    Ok(stamp(&orm.config().await?).into_response())
}

/// The answer to a change: the page's parts, and the name of the type, field or
/// option it named, if any.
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
    F: FnOnce(&mut Config, &mut Requirements, &mut Projects) -> Result<(), String> + Send + 'static,
{
    edit::from_page(headers)?;
    let config = orm.change_config(PAGE, change).await?;
    let shown = shown(orm, &config).await?;
    Ok(Json(Answer { shown, name }).into_response())
}

/// A type name as typed, made tidy and put in line with the rules of the
/// type field.
fn type_name(config: &Config, text: &str) -> String {
    tidy_type_name(&config.rules("type").clean(&tidy_type_name(text)))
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
            1 => type_name(&config, "new type"),
            n => type_name(&config, &format!("new type {n}")),
        })
        .find(|name| !taken(name))
        .expect("some name is free");
    let added = name.clone();
    change(&orm, &headers, Some(name), move |config, _, _| {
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
    let new = type_name(&orm.config().await?, &form.name);
    if new.is_empty() {
        return Err(EditError::Invalid("A type needs a name.".into()));
    }
    let old = form.kind;
    change(
        &orm,
        &headers,
        Some(new.clone()),
        move |config, requirements, _| {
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
    change(&orm, &headers, None, move |config, _, _| {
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
    change(&orm, &headers, None, move |config, _, _| {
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
    change(&orm, &headers, None, move |config, requirements, _| {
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

/// The position of a field of `owner` named `name`, which must not be fixed.
fn field_at(config: &Config, owner: Owner, name: &str) -> Result<usize, String> {
    if owner.is_fixed(name) {
        return Err(format!("The field `{name}` is fixed."));
    }
    (config.fields_of(owner).iter())
        .position(|field| field == name)
        .ok_or_else(|| format!("There is no field named `{name}`."))
}

/// The first of `base`, `base 2`, `base 3`… that `taken` does not take.
fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| match n {
            1 => base.to_string(),
            n => format!("{base} {n}"),
        })
        .find(|name| !taken(name))
        .expect("some name is free")
}

#[derive(Deserialize)]
pub(super) struct OwnerForm {
    #[serde(default)]
    owner: Owner,
}

/// Adds a text field at the end, named "new field" or the first free "new
/// field 2", "new field 3"….
pub(super) async fn add_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<OwnerForm>,
) -> Result<Response, EditError> {
    let owner = form.owner;
    let config = orm.config().await?;
    let name = free_name("new field", |name| {
        (config.fields_of(owner).iter()).any(|field| same_type_name(field, name))
    });
    let added = name.clone();
    change(&orm, &headers, Some(name), move |config, _, _| {
        let [fields, _, _] = config.lists_mut(owner);
        fields.push(added.clone());
        (config.tables_mut(owner).0).insert(added, FieldConfig::default());
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct FieldNameForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    name: String,
}

/// Renames a field, in the lists and in every requirement or project too.
pub(super) async fn rename_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldNameForm>,
) -> Result<Response, EditError> {
    let new = tidy_type_name(&form.name);
    if new.is_empty() {
        return Err(EditError::Invalid("A field needs a name.".into()));
    }
    let (owner, old) = (form.owner, form.field);
    change(
        &orm,
        &headers,
        Some(new.clone()),
        move |config, requirements, projects| {
            let at = field_at(config, owner, &old)?;
            if new == old {
                return Ok(());
            }
            let [fields, columns, pop_up] = config.lists_mut(owner);
            fields[at] = new.clone();
            for list in [columns, pop_up] {
                for name in list.iter_mut().filter(|name| **name == old) {
                    *name = new.clone();
                }
            }
            let tables = &mut config.tables_mut(owner).0;
            if let Some(table) = tables.remove(&old) {
                tables.insert(new.clone(), table);
            }
            for values in values_mut(owner, requirements, projects) {
                let values = values.named_values_mut();
                if let Some(value) = values.remove(&old) {
                    values.insert(new.clone(), value);
                }
            }
            Ok(())
        },
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct FormatForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    format: String,
}

/// The format named as in the config file.
fn format_named(name: &str) -> Result<Format, String> {
    Format::ALL
        .into_iter()
        .find(|format| format.name() == name)
        .ok_or_else(|| format!("`{name}` is not a format."))
}

/// Changes a field's format. A field made a select field takes the values in
/// use as its options; text made one line has its lines joined.
pub(super) async fn format_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FormatForm>,
) -> Result<Response, EditError> {
    let format = format_named(&form.format).map_err(EditError::Invalid)?;
    let owner = form.owner;
    change(
        &orm,
        &headers,
        None,
        move |config, requirements, projects| {
            field_at(config, owner, &form.field)?;
            let name = form.field;
            let table = (config.tables_mut(owner).0)
                .entry(name.clone())
                .or_default();
            if table.format == format {
                return Ok(());
            }
            table.format = format;
            let mut values = values_mut(owner, requirements, projects);
            match format {
                Format::Select => {
                    let in_use: BTreeSet<String> = (values.iter())
                        .map(|values| values.value(&name).to_string())
                        .filter(|value| !value.is_empty())
                        .collect();
                    table.options = in_use.into_iter().collect();
                }
                Format::Text | Format::LongText => {
                    table.options.clear();
                    table.default = None;
                }
            }
            if format == Format::Text {
                for values in values.iter_mut() {
                    let joined = join_lines(values.value(&name));
                    values.set_value(&name, joined);
                }
            }
            Ok(())
        },
    )
    .await
}

/// Text with its lines joined into one, with a space between each.
fn join_lines(value: &str) -> String {
    (value.lines().map(str::trim))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a change of format would change: how many values have several lines,
/// which text of one line joins.
#[derive(Serialize)]
struct FormatPreview {
    joined: usize,
}

/// Says how many values a change of a field to the given format would join
/// into one line.
pub(super) async fn format_preview(
    State(orm): State<Orm>,
    Query(form): Query<FormatForm>,
) -> Result<Response, PageError> {
    let joined = if form.format == Format::Text.name() {
        let (requirements, projects) = (orm.requirements().await?, orm.projects().await?);
        (values(form.owner, &requirements, &projects).iter())
            .filter(|values| values.value(&form.field).contains('\n'))
            .count()
    } else {
        0
    };
    Ok(Json(FormatPreview { joined }).into_response())
}

#[derive(Deserialize)]
pub(super) struct RequiredForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    required: bool,
}

/// Makes a field required or not. Requirements and projects without a value
/// keep none.
pub(super) async fn required_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<RequiredForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _, _| {
        field_at(config, form.owner, &form.field)?;
        (config.tables_mut(form.owner).0)
            .entry(form.field)
            .or_default()
            .required = form.required;
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct FieldForm {
    #[serde(default)]
    owner: Owner,
    field: String,
}

/// The requirements or projects that have no value in a field.
#[derive(Serialize)]
struct MissingValues {
    /// Each as its index and title or name, in index order.
    missing: Vec<String>,
}

/// Lists the requirements or projects with no value in a field, for the
/// page to show before the field is made required.
pub(super) async fn required_preview(
    State(orm): State<Orm>,
    Query(form): Query<FieldForm>,
) -> Result<Response, PageError> {
    let empty = |values: &dyn FieldValues| values.value(&form.field).is_empty();
    let named = |index: String, name: &str| match name {
        "" => index,
        name => format!("{index} {name}"),
    };
    let missing = match form.owner {
        Owner::Requirements => {
            let requirements = orm.requirements().await?;
            let mut missing: Vec<_> = (requirements.iter())
                .filter(|(_, requirement)| empty(*requirement))
                .collect();
            missing.sort_by_key(|(r, _)| **r);
            (missing.into_iter())
                .map(|(r, requirement)| named(r.to_string(), requirement.title()))
                .collect()
        }
        Owner::Projects => {
            let projects = orm.projects().await?;
            let mut missing: Vec<_> = (projects.iter())
                .filter(|(_, project)| empty(*project))
                .collect();
            missing.sort_by_key(|(p, _)| **p);
            (missing.into_iter())
                .map(|(p, project)| named(p.to_string(), &project.config.name))
                .collect()
        }
    };
    Ok(Json(MissingValues { missing }).into_response())
}

#[derive(Deserialize)]
pub(super) struct FieldMoveForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    /// The field it goes before; last if there is none.
    before: Option<String>,
}

/// Moves a field in the list. Fixed fields move too.
pub(super) async fn move_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldMoveForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _, _| {
        let [fields, _, _] = config.lists_mut(form.owner);
        let at = (fields.iter())
            .position(|field| *field == form.field)
            .ok_or_else(|| format!("There is no field named `{}`.", form.field))?;
        let field = fields.remove(at);
        let to = match &form.before {
            Some(before) => (fields.iter())
                .position(|other| other == before)
                .ok_or_else(|| format!("There is no field named `{before}`."))?,
            None => fields.len(),
        };
        fields.insert(to, field);
        Ok(())
    })
    .await
}

/// Removes a field, and its value from every requirement or project.
pub(super) async fn remove_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldForm>,
) -> Result<Response, EditError> {
    let owner = form.owner;
    change(
        &orm,
        &headers,
        None,
        move |config, requirements, projects| {
            let at = field_at(config, owner, &form.field)?;
            let [fields, columns, pop_up] = config.lists_mut(owner);
            let name = fields.remove(at);
            columns.retain(|other| *other != name);
            pop_up.retain(|other| *other != name);
            config.tables_mut(owner).0.remove(&name);
            for values in values_mut(owner, requirements, projects) {
                values.named_values_mut().remove(&name);
            }
            Ok(())
        },
    )
    .await
}

/// The table of a select field, to change its options.
fn select_table<'a>(
    config: &'a mut Config,
    owner: Owner,
    name: &str,
) -> Result<&'a mut FieldConfig, String> {
    field_at(config, owner, name)?;
    match config.tables_mut(owner).0.get_mut(name) {
        Some(table) if table.format == Format::Select => Ok(table),
        _ => Err(format!("`{name}` is not a select field.")),
    }
}

/// The position of an option in a list of options.
fn option_at(options: &[String], name: &str) -> Result<usize, String> {
    (options.iter())
        .position(|option| option == name)
        .ok_or_else(|| format!("There is no option `{name}`."))
}

/// Gives every requirement or project whose value in `field` is `from` the
/// value `to`; with `from` empty, those with no value.
fn replace_values(
    owner: Owner,
    requirements: &mut Requirements,
    projects: &mut Projects,
    field: &str,
    from: &str,
    to: &str,
) {
    for values in values_mut(owner, requirements, projects) {
        if values.value(field) == from {
            values.set_value(field, to.to_string());
        }
    }
}

/// Adds an option at the end of a select field's options, named "new
/// option" or the first free "new option 2"….
pub(super) async fn add_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldForm>,
) -> Result<Response, EditError> {
    let config = orm.config().await?;
    let owner = form.owner;
    let taken =
        (config.table(owner, &form.field)).map_or(Vec::new(), |table| table.options.clone());
    let rules = config.rules_of(owner, &form.field);
    let name = free_name(&rules.clean("new option"), |name| {
        taken.iter().any(|option| option == name)
    });
    let added = name.clone();
    change(&orm, &headers, Some(name), move |config, _, _| {
        select_table(config, owner, &form.field)?
            .options
            .push(added);
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct OptionNameForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    option: String,
    name: String,
}

/// Renames an option, in every requirement or project that has it too.
pub(super) async fn rename_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<OptionNameForm>,
) -> Result<Response, EditError> {
    let owner = form.owner;
    let rules = orm.config().await?.rules_of(owner, &form.field);
    let new = rules.clean(&edit::one_line(&form.name)).trim().to_string();
    if new.is_empty() {
        return Err(EditError::Invalid("An option needs a name.".into()));
    }
    change(
        &orm,
        &headers,
        Some(new.clone()),
        move |config, requirements, projects| {
            let table = select_table(config, owner, &form.field)?;
            let at = option_at(&table.options, &form.option)?;
            if new == form.option {
                return Ok(());
            }
            if table.options.contains(&new) {
                return Err(format!("There is already an option `{new}`."));
            }
            table.options[at] = new.clone();
            if table.default.as_ref() == Some(&form.option) {
                table.default = Some(new.clone());
            }
            replace_values(
                owner,
                requirements,
                projects,
                &form.field,
                &form.option,
                &new,
            );
            Ok(())
        },
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct OptionMoveForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    option: String,
    before: Option<String>,
}

/// Moves an option in its list.
pub(super) async fn move_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<OptionMoveForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _, _| {
        let table = select_table(config, form.owner, &form.field)?;
        let options = &mut table.options;
        let option = options.remove(option_at(options, &form.option)?);
        let to = match &form.before {
            Some(before) => option_at(options, before)?,
            None => options.len(),
        };
        options.insert(to, option);
        if table.default.is_some() && table.default.as_ref() != table.options.first() {
            return Err("The default option is always first.".into());
        }
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct OptionRemoveForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    option: String,
    /// The option the requirements or projects that have it are given; none
    /// if empty.
    to: Option<String>,
}

/// Removes an option, after giving the requirements or projects that have
/// it another option, or none.
pub(super) async fn remove_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<OptionRemoveForm>,
) -> Result<Response, EditError> {
    let owner = form.owner;
    change(
        &orm,
        &headers,
        None,
        move |config, requirements, projects| {
            let table = select_table(config, owner, &form.field)?;
            let at = option_at(&table.options, &form.option)?;
            let to = form.to.unwrap_or_default();
            if to == form.option {
                return Err(format!(
                    "Its {}s must be given another option.",
                    noun(owner)
                ));
            }
            if !to.is_empty() && !table.options.contains(&to) {
                return Err(format!("There is no option `{to}`."));
            }
            table.options.remove(at);
            if table.default.as_ref() == Some(&form.option) {
                table.default = None;
            }
            replace_values(
                owner,
                requirements,
                projects,
                &form.field,
                &form.option,
                &to,
            );
            Ok(())
        },
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct DefaultForm {
    #[serde(default)]
    owner: Owner,
    field: String,
    /// The new default; none if empty.
    option: Option<String>,
}

/// Makes an option the default of its field, listed first, and gives it to
/// every requirement or project with no value in the field; or, with no
/// option, leaves the field with no default.
pub(super) async fn default_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<DefaultForm>,
) -> Result<Response, EditError> {
    let owner = form.owner;
    change(
        &orm,
        &headers,
        None,
        move |config, requirements, projects| {
            let table = select_table(config, owner, &form.field)?;
            let option = form.option.unwrap_or_default();
            if option.is_empty() {
                table.default = None;
                return Ok(());
            }
            let moved = table.options.remove(option_at(&table.options, &option)?);
            table.options.insert(0, moved);
            table.default = Some(option.clone());
            replace_values(owner, requirements, projects, &form.field, "", &option);
            Ok(())
        },
    )
    .await
}

/// The owner and the field names of a checklist sent: `owner` once, if it
/// is the projects', and each field as `name`, in order.
fn checked(form: Vec<(String, String)>) -> Result<(Owner, Vec<String>), EditError> {
    let mut owner = Owner::Requirements;
    let mut names = Vec::new();
    for (key, value) in form {
        match key.as_str() {
            "owner" => {
                owner = match value.as_str() {
                    "requirements" => Owner::Requirements,
                    "projects" => Owner::Projects,
                    _ => return Err(EditError::Invalid(format!("`{value}` has no fields."))),
                }
            }
            _ => names.push(value),
        }
    }
    Ok((owner, names))
}

/// Sets the columns of the lists: the fields sent, each as `name`, in order.
pub(super) async fn columns(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> Result<Response, EditError> {
    let (owner, names) = checked(form)?;
    change(&orm, &headers, None, move |config, _, _| {
        let [_, columns, _] = config.lists_mut(owner);
        *columns = names;
        Ok(())
    })
    .await
}

/// Sets the fields of the pop-up: those sent, each as `name`, in order.
pub(super) async fn pop_up(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> Result<Response, EditError> {
    let (owner, names) = checked(form)?;
    change(&orm, &headers, None, move |config, _, _| {
        let [_, _, pop_up] = config.lists_mut(owner);
        *pop_up = names;
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) struct RulesForm {
    /// `requirements` or `projects`.
    table: Owner,
    field: String,
    case: String,
    #[serde(default)]
    no_end_punctuation: bool,
    #[serde(default)]
    dash_only: bool,
}

impl RulesForm {
    fn rules(&self) -> Result<Rules, String> {
        Ok(Rules {
            case: Case::named(&self.case)
                .ok_or_else(|| format!("`{}` is not a case.", self.case))?,
            no_end_punctuation: self.no_end_punctuation,
            dash_only: self.dash_only,
        })
    }
}

/// Set the rules of a field. The rules of `type` rename the types, and
/// those of a select field its options, along with the requirements or
/// projects that have them; the ORM puts the other values in line.
fn set_rules(
    config: &mut Config,
    requirements: &mut Requirements,
    projects: &mut Projects,
    form: &RulesForm,
) -> Result<(), String> {
    let rules = form.rules()?;
    let (owner, name) = (form.table, &form.field);
    if !config.fields_of(owner).contains(name) {
        return Err(format!("There is no field named `{name}`."));
    }
    if !config.can_have_rules_of(owner, name) {
        return Err(format!("`{name}` cannot have formatting rules."));
    }
    let tables = &mut config.tables_mut(owner).0;
    tables.entry(name.clone()).or_default().set_rules(rules);
    if owner.is_fixed(name) && rules.is_none() {
        tables.remove(name);
    }
    if owner == Owner::Requirements && name == "type" {
        rename_types(config, requirements, rules)?;
    } else if config.is_select(owner, name) {
        rename_options(config, owner, requirements, projects, name, rules)?;
    }
    Ok(())
}

/// Put the type names in line with `rules`, in the colors and the
/// requirements too. Refused if two types would become the same.
fn rename_types(
    config: &mut Config,
    requirements: &mut Requirements,
    rules: Rules,
) -> Result<(), String> {
    let old = config.requirements.types.clone();
    let new: Vec<String> = (old.iter())
        .map(|kind| tidy_type_name(&rules.clean(kind)))
        .collect();
    for (i, name) in new.iter().enumerate() {
        if let Some(j) = new[..i]
            .iter()
            .position(|other| same_type_name(other, name))
        {
            return Err(format!(
                "The rule would make the types `{}` and `{}` the same.",
                old[j], old[i]
            ));
        }
    }
    for (old, new) in old.iter().zip(&new).filter(|(old, new)| old != new) {
        if let Some(color) = config.color.kind.remove(old) {
            config.color.kind.insert(new.clone(), color);
        }
        for requirement in requirements.values_mut() {
            if requirement.kind == *old {
                requirement.kind = new.clone();
            }
        }
    }
    config.requirements.types = new;
    Ok(())
}

/// Put the options of a select field in line with `rules`, in its default
/// and the requirements or projects too. Refused if two options would
/// become the same.
fn rename_options(
    config: &mut Config,
    owner: Owner,
    requirements: &mut Requirements,
    projects: &mut Projects,
    field: &str,
    rules: Rules,
) -> Result<(), String> {
    let table = select_table(config, owner, field)?;
    let old = table.options.clone();
    let new: Vec<String> = (old.iter())
        .map(|option| rules.clean(option).trim().to_string())
        .collect();
    for (i, name) in new.iter().enumerate() {
        if name.is_empty() {
            return Err(format!(
                "The rule would leave the option `{}` with no name.",
                old[i]
            ));
        }
        if let Some(j) = new[..i].iter().position(|other| other == name) {
            return Err(format!(
                "The rule would make the options `{}` and `{}` the same.",
                old[j], old[i]
            ));
        }
    }
    if let Some(at) = (table.default.as_ref()).and_then(|d| old.iter().position(|o| o == d)) {
        table.default = Some(new[at].clone());
    }
    table.options = new.clone();
    for (old, new) in old.iter().zip(&new).filter(|(old, new)| old != new) {
        replace_values(owner, requirements, projects, field, old, new);
    }
    Ok(())
}

/// Sets the formatting rules of a field; the values they change are
/// changed too.
pub(super) async fn formatting(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<RulesForm>,
) -> Result<Response, EditError> {
    change(
        &orm,
        &headers,
        None,
        move |config, requirements, projects| set_rules(config, requirements, projects, &form),
    )
    .await
}

/// What rules would change, or why they cannot be set.
#[derive(Serialize)]
struct RuleChanges {
    /// Each value that would change, as "old → new".
    changes: Vec<String>,
    refused: Option<String>,
}

/// Lists the values that the given rules would change, each as "old →
/// new", noting the values that would become the same value.
pub(super) async fn formatting_preview(
    State(orm): State<Orm>,
    Query(form): Query<RulesForm>,
) -> Result<Response, PageError> {
    let config = orm.config().await?;
    let requirements = orm.requirements().await?;
    let projects = orm.projects().await?;
    let refused = |reason| {
        Json(RuleChanges {
            changes: Vec::new(),
            refused: Some(reason),
        })
    };
    let tried = set_rules(
        &mut config.clone(),
        &mut requirements.clone(),
        &mut projects.clone(),
        &form,
    );
    if let Err(reason) = tried {
        return Ok(refused(reason).into_response());
    }
    let rules = form.rules().unwrap_or_default();
    let (owner, name) = (form.table, form.field.as_str());
    let in_use: BTreeSet<String> = match (owner, name) {
        (Owner::Requirements, "type") => config.requirements.types.iter().cloned().collect(),
        (Owner::Requirements, "labels") => (requirements.values())
            .flat_map(|requirement| requirement.labels.iter().cloned())
            .collect(),
        _ => match config.table(owner, name) {
            Some(table) if table.format == Format::Select => {
                table.options.iter().cloned().collect()
            }
            _ => (values(owner, &requirements, &projects).iter())
                .map(|values| values.value(name).to_string())
                .filter(|value| !value.is_empty())
                .collect(),
        },
    };
    let clean = |value: &str| match (owner, name) {
        (Owner::Requirements, "type") => tidy_type_name(&rules.clean(value)),
        _ => rules.clean(value),
    };
    let mut becomes: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for value in &in_use {
        becomes.entry(clean(value)).or_default().push(value);
    }
    let mut changes = Vec::new();
    for (new, olds) in &becomes {
        for old in olds.iter().filter(|old| **old != new) {
            let merged = if olds.len() > 1 { " (merged)" } else { "" };
            changes.push(format!("{old} → {new}{merged}"));
        }
    }
    Ok(Json(RuleChanges {
        changes,
        refused: None,
    })
    .into_response())
}

#[derive(Deserialize)]
pub(super) struct KeywordForm {
    keyword: String,
}

/// Sets the word every requirement field should contain; blank for none.
pub(super) async fn keyword(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<KeywordForm>,
) -> Result<Response, EditError> {
    let keyword = form.keyword.trim().to_string();
    if !keyword.is_empty() && !is_keyword(&keyword) {
        return Err(EditError::Invalid(
            "The keyword is one word, such as shall.".into(),
        ));
    }
    change(&orm, &headers, None, move |config, _, _| {
        config.requirements.keyword = keyword;
        Ok(())
    })
    .await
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
    change(&orm, &headers, None, move |config, _, _| {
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
    change(&orm, &headers, None, move |config, _, _| {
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
        Some(Item::Config(config, _, _)) => StepAnswer {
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
