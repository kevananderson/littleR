//! The boxes of a requirement's fields, in the order of the config, shared
//! by the requirement page and the New Requirement page; and the boxes of a
//! project's fields, for the config view of its page.
use data_files::config::{is_fixed_field, FieldValues, Format, Owner, PROJECT_NAME};
use data_files::{Config, Project, Requirement};

use super::type_style;

/// One field of the form, as `fields.html` shows it.
pub(super) struct FieldBox {
    /// The name the form sends it under: the field's name.
    pub(super) name: String,
    /// The element's id, which has no spaces.
    pub(super) id: String,
    /// The name shown above it.
    pub(super) label: String,
    /// `select`, `text`, `long text` or `labels`.
    pub(super) kind: &'static str,
    pub(super) value: String,
    /// The choices of a select box: each value, with the style of its color.
    pub(super) options: Vec<(String, String)>,
    /// The style of the box itself: the color of the type chosen.
    pub(super) style: String,
    /// Whether it is marked with a red * and must be filled in.
    pub(super) required: bool,
    /// Whether short indexes are written in full and listed beside it.
    pub(super) indexes: bool,
    /// The kinds of index written in full, for `data-indexes`: `r`, or `rp`.
    pub(super) index_kinds: &'static str,
    /// What makes its text refused, for `data-refuse`: see indexes.js.
    pub(super) refuse: String,
    /// The word its text should contain, for `data-keyword`; empty for none.
    pub(super) keyword: String,
}

/// The boxes of every field, in the order of the config, holding the
/// values of `requirement`, or empty for a new requirement. A new
/// requirement's type is the first configured one, and its select fields
/// start at their defaults.
pub(super) fn boxes(config: &Config, requirement: Option<&Requirement>) -> Vec<FieldBox> {
    let new = requirement.is_none();
    let value = |name: &str| requirement.map_or("", |req| req.field(name)).to_string();
    (config.requirements.fields.iter())
        .map(|name| {
            let mut field = FieldBox {
                name: name.clone(),
                id: field_id(name),
                label: shown_name(name),
                kind: "text",
                value: value(name),
                options: Vec::new(),
                style: String::new(),
                required: config.is_required(name),
                indexes: true,
                index_kinds: "r",
                refuse: "p".into(),
                keyword: String::new(),
            };
            // A required field is red when emptied; on the New Requirement
            // page only once something has been typed in it.
            let empty = if new { " typed-empty" } else { " empty" };
            match name.as_str() {
                "type" => {
                    let mut types = config.requirements.types.clone();
                    if !new && !types.contains(&field.value) {
                        types.push(field.value.clone());
                    }
                    if new {
                        field.value = types.first().cloned().unwrap_or_default();
                    }
                    field.kind = "select";
                    field.indexes = false;
                    field.refuse = String::new();
                    field.style = type_style(&config.color, &field.value);
                    field.options = (types.into_iter())
                        .map(|kind| {
                            let style = type_style(&config.color, &kind);
                            (kind, style)
                        })
                        .collect();
                }
                "requirement" => {
                    field.kind = "long text";
                    field.indexes = false;
                    field.refuse = format!("r p{empty}");
                    field.keyword = config.requirements.keyword.clone();
                }
                "labels" => field.kind = "labels",
                "component" => {}
                _ => {
                    let table = config.field_config(name).cloned().unwrap_or_default();
                    field.kind = table.format.name();
                    if table.format == Format::Select {
                        field.indexes = false;
                        field.refuse = String::new();
                        if new {
                            field.value = table.default.clone().unwrap_or_default();
                        }
                        let mut options = table.options;
                        if !field.value.is_empty() && !options.contains(&field.value) {
                            options.push(field.value.clone());
                        }
                        field.options = std::iter::once(String::new())
                            .chain(options)
                            .map(|option| (option, String::new()))
                            .collect();
                    }
                    // Emptying a required field that is empty already is
                    // no change, so only a filled one is red once emptied.
                    if field.required && (new || !field.value.is_empty()) {
                        field.refuse.push_str(empty);
                    }
                    field.refuse = field.refuse.trim().to_string();
                }
            }
            debug_assert!(is_fixed_field(name) || config.field_config(name).is_some());
            field
        })
        .collect()
}

/// The boxes of a project's fields, in the order of the config, holding its
/// values. Its name and its text fields can name requirements and projects.
pub(super) fn project_boxes(config: &Config, project: &Project) -> Vec<FieldBox> {
    (config.projects.fields.iter())
        .map(|name| {
            let value = project.value(name).to_string();
            let table = (config.table(Owner::Projects, name).cloned()).unwrap_or_default();
            let required = config.is_required_of(Owner::Projects, name);
            let select = name != PROJECT_NAME && table.format == Format::Select;
            let options = if select {
                let mut options = table.options;
                if !value.is_empty() && !options.contains(&value) {
                    options.push(value.clone());
                }
                std::iter::once(String::new())
                    .chain(options)
                    .map(|option| (option, String::new()))
                    .collect()
            } else {
                Vec::new()
            };
            FieldBox {
                name: name.clone(),
                id: format!("config-{}", field_id(name)),
                label: shown_name(name),
                kind: match name.as_str() {
                    PROJECT_NAME => "text",
                    _ => table.format.name(),
                },
                // Emptying a required field that is empty already is no
                // change, so only a filled one is red once emptied.
                refuse: if required && !value.is_empty() {
                    "empty".into()
                } else {
                    String::new()
                },
                value,
                options,
                style: String::new(),
                required,
                indexes: !select,
                index_kinds: "rp",
                keyword: String::new(),
            }
        })
        .collect()
}

/// The id of a field's box: its name, with `_` for each space, as field
/// names have no `_` of their own.
pub(super) fn field_id(name: &str) -> String {
    name.replace(' ', "_")
}

/// A field's name as shown: with a capital first letter.
pub(super) fn shown_name(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_files::config::FieldConfig;

    #[test]
    fn boxes_follow_the_fields_of_the_config() {
        let mut config = Config::default();
        config.requirements.fields.insert(2, "due date".into());
        config.field.requirements.0.insert(
            "due date".into(),
            FieldConfig {
                format: Format::Select,
                options: vec!["May".into()],
                required: true,
                ..FieldConfig::default()
            },
        );
        let boxes = boxes(&config, None);
        let names: Vec<_> = boxes.iter().map(|b| (b.name.as_str(), b.kind)).collect();
        assert_eq!(
            names,
            [
                ("type", "select"),
                ("title", "text"),
                ("due date", "select"),
                ("requirement", "long text"),
                ("description", "long text"),
                ("component", "text"),
                ("labels", "labels"),
            ]
        );
        let due = &boxes[2];
        assert_eq!(
            (due.id.as_str(), due.label.as_str()),
            ("due_date", "Due date")
        );
        assert!(due.required);
        assert_eq!(due.options[0].0, "");
        assert_eq!(boxes[0].value, "service");
        assert_eq!(boxes[3].refuse, "r p typed-empty");
        assert!(!boxes[1].required);
    }
}
