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
    is_fixed_field, same_type_name, tidy_type_name, FieldConfig, Format, LabelsConfig, LOWEST_PORT,
};
use data_files::{Config, Item, Orm, Requirement, Requirements};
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
    /// The parts, as HTML.
    types: String,
    fields: String,
    options: String,
    columns: String,
    pop_up: String,
    last_r: String,
    last_p: String,
}

/// What the page shows that a change can change.
#[derive(Serialize)]
struct Shown {
    /// The types part, as HTML.
    types: String,
    /// The fields part, and the options of each select field, as HTML.
    fields: String,
    options: String,
    /// The checklists of the columns and the pop-up, as HTML.
    columns: String,
    pop_up: String,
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

/// The list of fields, each with its options if it is a select field.
#[derive(Template)]
#[template(path = "config_fields.html")]
struct FieldsPart {
    fields: Vec<FieldRow>,
    /// The formats a field can have, as named in the config file.
    formats: Vec<&'static str>,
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
    /// How many requirements have a value in it.
    count: usize,
}

/// A subsection for each select field, in the order of the fields, listing
/// its options.
#[derive(Template)]
#[template(path = "config_options.html")]
struct OptionsPart {
    sections: Vec<OptionSection>,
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
    /// How many requirements have it.
    count: usize,
    default: bool,
}

fn option_sections(config: &Config, requirements: &Requirements) -> Vec<OptionSection> {
    (config.named_fields())
        .filter_map(|name| {
            let table = config.field_config(name)?;
            if table.format != Format::Select {
                return None;
            }
            let default = table.default.clone().unwrap_or_default();
            let count = |option: &String| {
                (requirements.values())
                    .filter(|requirement| requirement.field(name) == option)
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
    prefix: &'static str,
    /// The rows: each field's name, id, shown name and whether it is checked.
    rows: Vec<(String, String, String, bool)>,
}

impl ChecklistPart {
    fn new(config: &Config, prefix: &'static str, checked: &[String]) -> Self {
        let row =
            |name: &String, checked| (name.clone(), field_id(name), shown_name(name), checked);
        let rows = (checked.iter())
            .map(|name| row(name, true))
            .chain(
                (config.requirements.fields.iter())
                    .filter(|name| !checked.contains(name))
                    .map(|name| row(name, false)),
            )
            .collect();
        Self { prefix, rows }
    }
}

/// How many requirements have a value in a field.
fn count_values(requirements: &Requirements, name: &str) -> usize {
    (requirements.values())
        .filter(|requirement| match name {
            "labels" => !requirement.labels.is_empty(),
            _ => !requirement.field(name).is_empty(),
        })
        .count()
}

fn field_rows(config: &Config, requirements: &Requirements) -> Vec<FieldRow> {
    (config.requirements.fields.iter())
        .map(|name| {
            let table = config.field_config(name).cloned().unwrap_or_default();
            let fixed = is_fixed_field(name);
            let format = match name.as_str() {
                "type" => "select, from the types".to_string(),
                "requirement" => "long text".to_string(),
                "component" => "text".to_string(),
                "labels" => "labels".to_string(),
                _ => table.format.name().to_string(),
            };
            FieldRow {
                id: field_id(name),
                label: shown_name(name),
                fixed,
                format,
                required: config.is_required(name),
                count: count_values(requirements, name),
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
        fields: FieldsPart {
            fields: field_rows(config, &requirements),
            formats: Format::ALL.iter().map(|format| format.name()).collect(),
        }
        .render()?,
        options: OptionsPart {
            sections: option_sections(config, &requirements),
        }
        .render()?,
        columns: ChecklistPart::new(config, "column", &config.requirements.columns).render()?,
        pop_up: ChecklistPart::new(config, "pop-up", &config.requirements.pop_up).render()?,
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
        fields: shown.fields.clone(),
        options: shown.options.clone(),
        columns: shown.columns.clone(),
        pop_up: shown.pop_up.clone(),
        shown,
        last_r: index(config.index.last_r.map(|r| r.to_string())),
        last_p: index(config.index.last_p.map(|p| p.to_string())),
    })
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

/// The position of the field named `name`, which must not be fixed.
fn field_at(config: &Config, name: &str) -> Result<usize, String> {
    if is_fixed_field(name) {
        return Err(format!("The field `{name}` is fixed."));
    }
    (config.requirements.fields.iter())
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

/// Adds a text field at the end, named "new field" or the first free "new
/// field 2", "new field 3"….
pub(super) async fn add_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
) -> Result<Response, EditError> {
    let config = orm.config().await?;
    let name = free_name("new field", |name| {
        (config.requirements.fields.iter()).any(|field| same_type_name(field, name))
    });
    let added = name.clone();
    change(&orm, &headers, Some(name), move |config, _| {
        config.requirements.fields.push(added.clone());
        config.field.0.insert(added, FieldConfig::default());
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct FieldNameForm {
    field: String,
    name: String,
}

/// Renames a field, in the lists and in every requirement too.
pub(super) async fn rename_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldNameForm>,
) -> Result<Response, EditError> {
    let new = tidy_type_name(&form.name);
    if new.is_empty() {
        return Err(EditError::Invalid("A field needs a name.".into()));
    }
    let old = form.field;
    change(
        &orm,
        &headers,
        Some(new.clone()),
        move |config, requirements| {
            let at = field_at(config, &old)?;
            if new == old {
                return Ok(());
            }
            let lists = &mut config.requirements;
            lists.fields[at] = new.clone();
            for list in [&mut lists.columns, &mut lists.pop_up] {
                for name in list.iter_mut().filter(|name| **name == old) {
                    *name = new.clone();
                }
            }
            if let Some(table) = config.field.0.remove(&old) {
                config.field.0.insert(new.clone(), table);
            }
            for requirement in requirements.values_mut() {
                if let Some(value) = requirement.fields.remove(&old) {
                    requirement.fields.insert(new.clone(), value);
                }
            }
            Ok(())
        },
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct FormatForm {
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
    change(&orm, &headers, None, move |config, requirements| {
        field_at(config, &form.field)?;
        let name = form.field;
        let table = config.field.0.entry(name.clone()).or_default();
        if table.format == format {
            return Ok(());
        }
        table.format = format;
        match format {
            Format::Select => {
                let in_use: BTreeSet<String> = (requirements.values())
                    .map(|requirement| requirement.field(&name).to_string())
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
            for requirement in requirements.values_mut() {
                let joined = join_lines(requirement.field(&name));
                requirement.set_field(&name, joined);
            }
        }
        Ok(())
    })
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
        (orm.requirements().await?.values())
            .filter(|requirement| requirement.field(&form.field).contains('\n'))
            .count()
    } else {
        0
    };
    Ok(Json(FormatPreview { joined }).into_response())
}

#[derive(Deserialize)]
pub(super) struct RequiredForm {
    field: String,
    required: bool,
}

/// Makes a field required or not. Requirements without a value keep none.
pub(super) async fn required_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<RequiredForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, _| {
        field_at(config, &form.field)?;
        config.field.0.entry(form.field).or_default().required = form.required;
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct FieldForm {
    field: String,
}

/// The requirements that have no value in a field.
#[derive(Serialize)]
struct MissingValues {
    /// Each as its r index and title, in index order.
    missing: Vec<String>,
}

/// Lists the requirements with no value in a field, for the page to show
/// before the field is made required.
pub(super) async fn required_preview(
    State(orm): State<Orm>,
    Query(form): Query<FieldForm>,
) -> Result<Response, PageError> {
    let requirements = orm.requirements().await?;
    let mut missing: Vec<_> = (requirements.iter())
        .filter(|(_, requirement)| requirement.field(&form.field).is_empty())
        .collect();
    missing.sort_by_key(|(r, _)| **r);
    let missing = (missing.into_iter())
        .map(|(r, requirement)| named(r, requirement))
        .collect();
    Ok(Json(MissingValues { missing }).into_response())
}

/// A requirement as its r index and title.
fn named(r: &data_files::RIndex, requirement: &Requirement) -> String {
    match requirement.title() {
        "" => r.to_string(),
        title => format!("{r} {title}"),
    }
}

#[derive(Deserialize)]
pub(super) struct FieldMoveForm {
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
    change(&orm, &headers, None, move |config, _| {
        let fields = &mut config.requirements.fields;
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

/// Removes a field, and its value from every requirement.
pub(super) async fn remove_field(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, requirements| {
        let at = field_at(config, &form.field)?;
        let name = config.requirements.fields.remove(at);
        config.field.0.remove(&name);
        let lists = &mut config.requirements;
        lists.columns.retain(|other| *other != name);
        lists.pop_up.retain(|other| *other != name);
        for requirement in requirements.values_mut() {
            requirement.fields.remove(&name);
        }
        Ok(())
    })
    .await
}

/// The table of a select field, to change its options.
fn select_table<'a>(config: &'a mut Config, name: &str) -> Result<&'a mut FieldConfig, String> {
    field_at(config, name)?;
    match config.field.0.get_mut(name) {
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

/// Adds an option at the end of a select field's options, named "new
/// option" or the first free "new option 2"….
pub(super) async fn add_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<FieldForm>,
) -> Result<Response, EditError> {
    let config = orm.config().await?;
    let taken =
        (config.field_config(&form.field)).map_or(Vec::new(), |table| table.options.clone());
    let name = free_name("new option", |name| {
        taken.iter().any(|option| option == name)
    });
    let added = name.clone();
    change(&orm, &headers, Some(name), move |config, _| {
        select_table(config, &form.field)?.options.push(added);
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct OptionNameForm {
    field: String,
    option: String,
    name: String,
}

/// Renames an option, in every requirement that has it too.
pub(super) async fn rename_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<OptionNameForm>,
) -> Result<Response, EditError> {
    let new = edit::one_line(&form.name);
    if new.is_empty() {
        return Err(EditError::Invalid("An option needs a name.".into()));
    }
    change(
        &orm,
        &headers,
        Some(new.clone()),
        move |config, requirements| {
            let table = select_table(config, &form.field)?;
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
            for requirement in requirements.values_mut() {
                if requirement.field(&form.field) == form.option {
                    requirement.set_field(&form.field, new.clone());
                }
            }
            Ok(())
        },
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct OptionMoveForm {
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
    change(&orm, &headers, None, move |config, _| {
        let table = select_table(config, &form.field)?;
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
    field: String,
    option: String,
    /// The option the requirements that have it are given; none if empty.
    to: Option<String>,
}

/// Removes an option, after giving the requirements that have it another
/// option, or none.
pub(super) async fn remove_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<OptionRemoveForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, requirements| {
        let table = select_table(config, &form.field)?;
        let at = option_at(&table.options, &form.option)?;
        let to = form.to.unwrap_or_default();
        if to == form.option {
            return Err("Its requirements must be given another option.".into());
        }
        if !to.is_empty() && !table.options.contains(&to) {
            return Err(format!("There is no option `{to}`."));
        }
        table.options.remove(at);
        if table.default.as_ref() == Some(&form.option) {
            table.default = None;
        }
        for requirement in requirements.values_mut() {
            if requirement.field(&form.field) == form.option {
                requirement.set_field(&form.field, to.clone());
            }
        }
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct DefaultForm {
    field: String,
    /// The new default; none if empty.
    option: Option<String>,
}

/// Makes an option the default of its field, listed first, and gives it to
/// every requirement with no value in the field; or, with no option, leaves
/// the field with no default.
pub(super) async fn default_option(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<DefaultForm>,
) -> Result<Response, EditError> {
    change(&orm, &headers, None, move |config, requirements| {
        let table = select_table(config, &form.field)?;
        let option = form.option.unwrap_or_default();
        if option.is_empty() {
            table.default = None;
            return Ok(());
        }
        let moved = table.options.remove(option_at(&table.options, &option)?);
        table.options.insert(0, moved);
        table.default = Some(option.clone());
        for requirement in requirements.values_mut() {
            if requirement.field(&form.field).is_empty() {
                requirement.set_field(&form.field, option.clone());
            }
        }
        Ok(())
    })
    .await
}

/// Sets the columns of the lists: the fields sent, each as `name`, in order.
pub(super) async fn columns(
    State(orm): State<Orm>,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> Result<Response, EditError> {
    let names: Vec<String> = form.into_iter().map(|(_, name)| name).collect();
    change(&orm, &headers, None, move |config, _| {
        config.requirements.columns = names;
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
    let names: Vec<String> = form.into_iter().map(|(_, name)| name).collect();
    change(&orm, &headers, None, move |config, _| {
        config.requirements.pop_up = names;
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
        .flat_map(|requirement| requirement.labels)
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
