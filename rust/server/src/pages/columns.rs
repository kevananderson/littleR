//! The columns of the requirement lists: the Requirements page and a
//! project's outline and add/remove list share the fields the config names
//! in its `columns`, in that order, after the index.
//!
//! Type, component, labels and select fields have a filter, and all but
//! labels sort. Each row gives the value of those columns in a data
//! attribute named after the column, which filter.js and requirements.js
//! read.
use std::collections::BTreeSet;

use data_files::config::Format;
use data_files::{Config, Requirement};

use super::fields::{field_id, shown_name};
use super::linked::{escape, Known};
use super::{shown_title_html, type_style};

/// One column of a list.
pub(super) struct Column {
    /// The column's name in the page: `type`, `title`, `component`, `label`
    /// for the labels, and `f-<field id>` for the other fields.
    pub(super) id: String,
    /// Its header.
    pub(super) label: String,
    /// `type`, `title`, `component`, `labels`, `select`, `text` or
    /// `long text`.
    pub(super) kind: &'static str,
    /// Whether the filter bar has a box for it.
    pub(super) filter: bool,
    /// Whether its header sorts the rows.
    pub(super) sort: bool,
    /// Its starting width, in rem.
    pub(super) width: f32,
    /// The field it shows.
    field: String,
}

/// The columns the config names, in its order.
pub(super) fn columns(config: &Config) -> Vec<Column> {
    (config.requirements.columns.iter())
        .map(|name| {
            let format = config.field_config(name).map(|field| field.format);
            let (id, kind, width) = match (name.as_str(), format) {
                ("type", _) => ("type".to_string(), "type", 9.0),
                ("title", _) => ("title".to_string(), "title", 28.0),
                ("component", _) => ("component".to_string(), "component", 10.0),
                ("labels", _) => ("label".to_string(), "labels", 22.0),
                ("requirement", _) => ("f-requirement".to_string(), "long text", 30.0),
                (_, Some(Format::Select)) => (format!("f-{}", field_id(name)), "select", 9.0),
                (_, Some(Format::LongText)) => (format!("f-{}", field_id(name)), "long text", 24.0),
                _ => (format!("f-{}", field_id(name)), "text", 16.0),
            };
            Column {
                id,
                label: shown_name(name),
                kind,
                filter: matches!(kind, "type" | "component" | "labels" | "select"),
                sort: matches!(kind, "type" | "component" | "select"),
                width,
                field: name.clone(),
            }
        })
        .collect()
}

/// The width of the columns together, in rem.
pub(super) fn total_width(columns: &[Column]) -> f32 {
    columns.iter().map(|column| column.width).sum()
}

/// One cell of a row.
pub(super) struct Cell {
    /// The column's id, for its class `c-<id>`.
    pub(super) id: String,
    /// What it shows, as HTML.
    pub(super) html: String,
    /// Whether resting the mouse on it shows the requirement's pop-up.
    pub(super) pop: bool,
    /// Whether its text keeps its lines.
    pub(super) long: bool,
}

/// The cells of a requirement's row, and the data attributes of the row for
/// the filter and the sort: each column's id and its value. A requirement
/// that does not exist has empty cells, but for its title, which says so if
/// `missing` is given.
pub(super) fn cells(
    columns: &[Column],
    requirement: Option<&Requirement>,
    config: &Config,
    known: &Known,
    missing: Option<&str>,
) -> (Vec<Cell>, Vec<(String, String)>) {
    let mut data = Vec::new();
    let cells = (columns.iter())
        .map(|column| {
            let value = requirement.map_or("", |req| req.field(&column.field));
            if column.filter && column.kind != "labels" {
                data.push((column.id.clone(), value.to_string()));
            }
            let html = match (column.kind, requirement) {
                ("title", None) => missing.unwrap_or_default().to_string(),
                (_, None) => String::new(),
                ("type", Some(_)) => format!(
                    r#"<span class="badge border text-body type-badge" style="{}">{}</span>"#,
                    escape(&type_style(&config.color, value)),
                    escape(value)
                ),
                ("title", Some(req)) => shown_title_html(req, known),
                ("labels", Some(req)) => (req.labels.iter())
                    .map(|label| {
                        format!(
                            r#"<span class="badge label-badge me-1">{}</span>"#,
                            escape(label)
                        )
                    })
                    .collect(),
                ("select", Some(_)) => escape(value),
                // The requirement names no requirement, so it is not boxed.
                (_, Some(_)) if column.field == "requirement" => escape(value),
                (_, Some(_)) => known.html(value, false),
            };
            Cell {
                id: column.id.clone(),
                html,
                pop: column.kind == "title",
                long: column.kind == "long text",
            }
        })
        .collect();
    (cells, data)
}

/// The values of one column of the filter bar.
pub(super) struct FilterColumn {
    pub(super) id: String,
    /// The values some requirement has, sorted, each with its style and the
    /// class of its badge.
    pub(super) options: Vec<(String, String)>,
    /// The class of the badges: the look of the column's values.
    pub(super) class: &'static str,
    /// Whether some requirement has no value: shown as (none).
    pub(super) none: bool,
    /// Whether the filter bar has a box for it.
    pub(super) filter: bool,
}

/// The filter bar's values for each column, from `requirements`. Columns
/// without a filter have no values.
pub(super) fn filters<'a>(
    columns: &[Column],
    requirements: impl Iterator<Item = &'a Requirement> + Clone,
    config: &Config,
) -> Vec<FilterColumn> {
    (columns.iter())
        .map(|column| {
            let mut values = BTreeSet::new();
            let mut none = false;
            if column.filter {
                for requirement in requirements.clone() {
                    if column.kind == "labels" {
                        none |= requirement.labels.is_empty();
                        values.extend(requirement.labels.iter().cloned());
                    } else {
                        let value = requirement.field(&column.field);
                        if value.is_empty() {
                            none = true;
                        } else {
                            values.insert(value.to_string());
                        }
                    }
                }
            }
            // A type always has a value; its badges have its color.
            let style = |value: &str| match column.kind {
                "type" => type_style(&config.color, value),
                _ => String::new(),
            };
            FilterColumn {
                id: column.id.clone(),
                options: (values.into_iter())
                    .map(|value| {
                        let style = style(&value);
                        (value, style)
                    })
                    .collect(),
                class: match column.kind {
                    "type" => "border text-body type-badge",
                    "labels" => "label-badge",
                    _ => "component-badge",
                },
                none: none && column.kind != "type",
                filter: column.filter,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_files::config::FieldConfig;

    #[test]
    fn columns_follow_the_config() {
        let mut config = Config::default();
        config.requirements.fields.push("priority".into());
        config.field.requirements.0.insert(
            "priority".into(),
            FieldConfig {
                format: Format::Select,
                ..FieldConfig::default()
            },
        );
        config.requirements.columns = ["labels", "priority", "title", "description"]
            .map(String::from)
            .to_vec();
        let found: Vec<_> = columns(&config)
            .iter()
            .map(|c| (c.id.clone(), c.kind, c.filter, c.sort))
            .collect();
        assert_eq!(
            found,
            [
                ("label".to_string(), "labels", true, false),
                ("f-priority".to_string(), "select", true, true),
                ("title".to_string(), "title", false, false),
                ("f-description".to_string(), "long text", false, false),
            ]
        );
    }
}
