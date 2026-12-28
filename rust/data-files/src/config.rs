//! Project configuration, read from `requirements/config/config.toml`.
//!
//! ```toml
//! [directories]
//! code-path = "rust"
//!
//! [requirements]
//! types = ["service", "software", "interface", "environment"]
//! fields = ["type", "title", "requirement", "description", "component", "labels"]
//! columns = ["type", "title", "component", "labels"]
//! pop-up = ["type", "title", "requirement"]
//! keyword = "shall"
//!
//! [projects]
//! fields = ["name"]
//!
//! [server]
//! port = 3000
//!
//! [color.type]
//! environment = "honeydew"
//! interface = "lavender"
//! service = "lightgoldenrodyellow"
//! software = "azure"
//!
//! [field.requirements.title]
//! format = "text"
//! case = "title-but-small"
//! no-end-punctuation = true
//!
//! [field.requirements.description]
//! format = "long text"
//!
//! [field.requirements.labels]
//! case = "lower"
//! dash-only = true
//!
//! [field.projects.name]
//! case = "title-all"
//!
//! [index]
//! last-r = "r00000232"
//! last-p = "p000001"
//! ```
//!
//! The fields `type`, `requirement`, `component` and `labels` are fixed: they
//! are always in the list of fields, and their tables, if they have them,
//! hold only formatting rules. Every other field in the list has a table. A
//! select field may name one of its options as its `default`, which new
//! requirements start with; it is listed first.
//!
//! The formatting rules `case`, `no-end-punctuation` and `dash-only` keep the
//! values of a field tidy. Every field but the long text ones and
//! `requirement` can have them; those of `type` apply to the type names and
//! those of a select field to its options.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::is_color;
use crate::error::{Error, Result};
use crate::file::read_text;
use crate::problem::{Location, Problem, Severity};
use crate::project::{PIndex, Project, Projects};
use crate::requirement::{RIndex, Requirement, Requirements};

/// The colors a new requirement type is given, in turn: the first one no
/// type has yet, or, once every one is taken, the next in the cycle.
pub const NEW_TYPE_COLORS: [&str; 6] = [
    "lightyellow",
    "honeydew",
    "azure",
    "aliceblue",
    "lavender",
    "lavenderblush",
];

/// The lowest port the server may be set to; those below are for the system.
pub const LOWEST_PORT: u16 = 1024;

/// The fields every requirement has, which cannot be renamed or removed and
/// whose tables hold only formatting rules: `type` and `requirement` are always required,
/// `component` is one line of text, and `labels` is a set of labels.
pub const FIXED_FIELDS: [&str; 4] = ["type", "requirement", "component", "labels"];

/// The key labels were written under before they were `labels`; still read.
pub const OLD_LABELS_KEY: &str = "label";

/// Whether `name` is one of the [`FIXED_FIELDS`].
pub fn is_fixed_field(name: &str) -> bool {
    FIXED_FIELDS.contains(&name)
}

const DEFAULTS_NOTE: &str = "the default configuration is used instead of this file";

/// The contents of `config.toml`.
///
/// Sections or fields missing from the file take their default values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The `[directories]` section.
    pub directories: DirectoriesConfig,
    /// The `[requirements]` section.
    pub requirements: RequirementsConfig,
    /// The `[projects]` section.
    pub projects: ProjectsConfig,
    /// The `[server]` section.
    pub server: ServerConfig,
    /// The `[color]` section.
    pub color: ColorConfig,
    /// The `[field.requirements.<name>]` and `[field.projects.<name>]`
    /// tables.
    pub field: FieldSections,
    /// The `[index]` section.
    #[serde(skip_serializing_if = "IndexConfig::is_empty")]
    pub index: IndexConfig,
}

/// The `[directories]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct DirectoriesConfig {
    /// Path to the source code the requirements describe (`code-path` in the file).
    pub code_path: PathBuf,
}

impl Default for DirectoriesConfig {
    fn default() -> Self {
        Self {
            code_path: PathBuf::from("rust"),
        }
    }
}

/// The `[requirements]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct RequirementsConfig {
    /// The allowed requirement types. Each type is stored in its own file,
    /// `requirements/requirements/<type>.yml`.
    pub types: Vec<String>,
    /// The fields of a requirement, in the order they are shown on the
    /// requirement pages and written in the files.
    pub fields: Vec<String>,
    /// The fields shown as columns of the Requirements list and a project's
    /// outline, in order, after the index.
    pub columns: Vec<String>,
    /// The fields the pop-up of a requirement shows, in order.
    pub pop_up: Vec<String>,
    /// The word every requirement field should contain, such as `shall`;
    /// empty for none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub keyword: String,
}

impl Default for RequirementsConfig {
    fn default() -> Self {
        let strings = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        Self {
            types: strings(&["service", "software", "interface", "environment"]),
            fields: strings(&DEFAULT_FIELDS.map(|(name, _)| name)),
            columns: strings(&["type", "title", "component", "labels"]),
            pop_up: strings(&["type", "title", "requirement"]),
            keyword: String::new(),
        }
    }
}

/// The fields of the default config, each with its format; `None` for a
/// fixed field.
const DEFAULT_FIELDS: [(&str, Option<Format>); 6] = [
    ("type", None),
    ("title", Some(Format::Text)),
    ("requirement", None),
    ("description", Some(Format::LongText)),
    ("component", None),
    ("labels", None),
];

/// How a field is written in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Format {
    /// One of a list of options.
    #[serde(rename = "select")]
    Select,
    /// One line of text.
    #[default]
    #[serde(rename = "text")]
    Text,
    /// Text of any number of lines.
    #[serde(rename = "long text")]
    LongText,
}

impl Format {
    /// The name of the format, as in the config file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Text => "text",
            Self::LongText => "long text",
        }
    }

    /// Every format, in the order they are offered.
    pub const ALL: [Format; 3] = [Format::Text, Format::LongText, Format::Select];
}

/// The `[projects]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct ProjectsConfig {
    /// The fields of a project, in the order of its page and its file.
    pub fields: Vec<String>,
    /// The fields shown as columns of the Projects list, after the index.
    pub columns: Vec<String>,
    /// The fields the pop-up of a project shows, in order, before how many
    /// requirements it holds.
    pub pop_up: Vec<String>,
}

impl Default for ProjectsConfig {
    fn default() -> Self {
        let name = || vec![PROJECT_NAME.to_string()];
        Self {
            fields: name(),
            columns: name(),
            pop_up: name(),
        }
    }
}

/// The fixed field of a project: always there, and always required.
pub const PROJECT_NAME: &str = "name";

/// Whose fields: the requirements' or the projects'.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    #[default]
    Requirements,
    Projects,
}

impl Owner {
    /// The fields that cannot be renamed or removed.
    pub fn fixed(self) -> &'static [&'static str] {
        match self {
            Self::Requirements => &FIXED_FIELDS,
            Self::Projects => &[PROJECT_NAME],
        }
    }

    /// Whether `name` is one of the fixed fields.
    pub fn is_fixed(self, name: &str) -> bool {
        self.fixed().contains(&name)
    }

    /// How one of its fields is called in a message.
    fn field_word(self) -> &'static str {
        match self {
            Self::Requirements => "field",
            Self::Projects => "project field",
        }
    }

    /// How its tables are called in a message.
    fn section(self) -> &'static str {
        match self {
            Self::Requirements => "[field]",
            Self::Projects => "[field.projects]",
        }
    }

    /// How its columns and pop-up are called in a message.
    fn lists_word(self) -> [&'static str; 2] {
        match self {
            Self::Requirements => ["columns", "pop-up"],
            Self::Projects => ["project columns", "project pop-up"],
        }
    }
}

/// The values of a requirement or a project, by field name.
pub trait FieldValues {
    /// The value of a field; empty if it has none.
    fn value(&self, name: &str) -> &str;
    /// Set the value of a field; an empty one is not kept.
    fn set_value(&mut self, name: &str, value: String);
    /// The values of the fields that are not fixed, by name.
    fn named_values(&self) -> &BTreeMap<String, String>;
    fn named_values_mut(&mut self) -> &mut BTreeMap<String, String>;
}

impl FieldValues for Requirement {
    fn value(&self, name: &str) -> &str {
        self.field(name)
    }
    fn set_value(&mut self, name: &str, value: String) {
        self.set_field(name, value);
    }
    fn named_values(&self) -> &BTreeMap<String, String> {
        &self.fields
    }
    fn named_values_mut(&mut self) -> &mut BTreeMap<String, String> {
        &mut self.fields
    }
}

impl FieldValues for Project {
    fn value(&self, name: &str) -> &str {
        match name {
            PROJECT_NAME => &self.config.name,
            _ => self.config.fields.get(name).map_or("", String::as_str),
        }
    }
    fn set_value(&mut self, name: &str, value: String) {
        match name {
            PROJECT_NAME => self.config.name = value,
            _ if value.is_empty() => {
                self.config.fields.remove(name);
            }
            _ => {
                self.config.fields.insert(name.to_string(), value);
            }
        }
    }
    fn named_values(&self) -> &BTreeMap<String, String> {
        &self.config.fields
    }
    fn named_values_mut(&mut self) -> &mut BTreeMap<String, String> {
        &mut self.config.fields
    }
}

/// Put the values of `names` in line with the rules each has.
fn clean_values(values: &mut dyn FieldValues, names: &[String], rules: impl Fn(&str) -> Rules) {
    for name in names {
        let value = values.value(name);
        if value.is_empty() {
            continue;
        }
        let clean = rules(name).clean(value);
        if clean != value {
            values.set_value(name, clean);
        }
    }
}

/// How a formatting rule writes the letters of a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Case {
    /// As typed.
    #[default]
    AsTyped,
    /// All in lower case.
    Lower,
    /// The first letter of every word in upper case.
    TitleAll,
    /// The first letter of every word in upper case but the small words
    /// after the first.
    TitleButSmall,
}

impl Case {
    /// The name of the case, as in the config file.
    pub fn name(self) -> &'static str {
        match self {
            Self::AsTyped => "as-typed",
            Self::Lower => "lower",
            Self::TitleAll => "title-all",
            Self::TitleButSmall => "title-but-small",
        }
    }

    /// The case of a name, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|case| case.name() == name)
    }

    /// Whether the case is as typed: no rule.
    pub fn is_as_typed(&self) -> bool {
        *self == Self::AsTyped
    }

    /// Every case, in the order they are offered.
    pub const ALL: [Case; 4] = [
        Case::AsTyped,
        Case::Lower,
        Case::TitleAll,
        Case::TitleButSmall,
    ];
}

/// The words Title but Small keeps in lower case, unless one is the first.
const SMALL_WORDS: [&str; 17] = [
    "a", "an", "the", "and", "but", "or", "nor", "for", "so", "yet", "of", "to", "in", "on", "at",
    "by", "as",
];

/// The formatting rules of a field, which keep its values tidy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Rules {
    #[serde(skip_serializing_if = "Case::is_as_typed")]
    pub case: Case,
    /// Periods, commas, semicolons, colons, exclamation marks and question
    /// marks are taken off the end.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_end_punctuation: bool,
    /// Only letters, digits, spaces and dashes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dash_only: bool,
}

impl Rules {
    /// Whether no rule is on.
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// A value as these rules keep it: without punctuation at its end, in
    /// its case, and with every character other than a letter, digit, space
    /// or dash turned into a dash.
    pub fn clean(&self, text: &str) -> String {
        let mut text = text.to_string();
        if self.no_end_punctuation {
            let end = text
                .trim_end_matches(|c: char| c.is_whitespace() || ".,;:!?".contains(c))
                .len();
            text.truncate(end);
        }
        text = match self.case {
            Case::AsTyped => text,
            Case::Lower => text.to_lowercase(),
            Case::TitleAll => title_case(&text, false),
            Case::TitleButSmall => title_case(&text, true),
        };
        if self.dash_only {
            let allowed = |c: char| c.is_alphanumeric() || c == ' ' || c == '-';
            text = text
                .chars()
                .map(|c| if allowed(c) { c } else { '-' })
                .collect();
        }
        text
    }

    /// Each of `labels` as these rules keep it. Labels that become the same
    /// are kept once.
    pub fn clean_all(&self, labels: &BTreeSet<String>) -> BTreeSet<String> {
        labels.iter().map(|label| self.clean(label)).collect()
    }

    /// The rules that are on, in words.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        match self.case {
            Case::AsTyped => {}
            Case::Lower => parts.push("lower case"),
            Case::TitleAll => parts.push("Title All"),
            Case::TitleButSmall => parts.push("Title but Small"),
        }
        if self.no_end_punctuation {
            parts.push("no punctuation at the end");
        }
        if self.dash_only {
            parts.push("only letters, digits, spaces and dashes");
        }
        parts.join(", ")
    }
}

/// `text` with the first letter of each word in upper case, and the rest as
/// typed; with `small`, the small words after the first in lower case.
fn title_case(text: &str, small: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut first = true;
    let mut rest = text;
    while !rest.is_empty() {
        let space = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..space]);
        rest = &rest[space..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end];
        rest = &rest[end..];
        if word.is_empty() {
            continue;
        }
        if small && !first && SMALL_WORDS.contains(&word.to_lowercase().as_str()) {
            out.push_str(&word.to_lowercase());
        } else {
            let mut chars = word.chars();
            if let Some(c) = chars.next() {
                out.extend(c.to_uppercase());
                out.push_str(chars.as_str());
            }
        }
        first = false;
    }
    out
}

/// A `[field.requirements.<name>]` table. A fixed field's table holds only
/// the formatting rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct FieldConfig {
    #[serde(default)]
    pub format: Format,
    /// The options of a select field, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Whether every requirement must have a value in the field.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// The option a select field's new requirements start with. It is
    /// always the first option.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The formatting rules: see [`Rules`].
    #[serde(default, skip_serializing_if = "Case::is_as_typed")]
    pub case: Case,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_end_punctuation: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dash_only: bool,
}

impl FieldConfig {
    /// The formatting rules of the field.
    pub fn rules(&self) -> Rules {
        Rules {
            case: self.case,
            no_end_punctuation: self.no_end_punctuation,
            dash_only: self.dash_only,
        }
    }

    /// Set the formatting rules of the field.
    pub fn set_rules(&mut self, rules: Rules) {
        self.case = rules.case;
        self.no_end_punctuation = rules.no_end_punctuation;
        self.dash_only = rules.dash_only;
    }
}

/// The `[field]` section: the tables of the requirement fields and of the
/// project fields.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct FieldSections {
    /// The `[field.requirements.<name>]` tables.
    pub requirements: FieldTables,
    /// The `[field.projects.<name>]` tables, the same kind of table.
    #[serde(skip_serializing_if = "FieldTables::is_empty")]
    pub projects: FieldTables,
}

impl Default for FieldSections {
    fn default() -> Self {
        Self {
            requirements: FieldTables::default(),
            projects: FieldTables(BTreeMap::new()),
        }
    }
}

/// The `[field.requirements.<name>]` tables, by field name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct FieldTables(pub BTreeMap<String, FieldConfig>);

impl FieldTables {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Default for FieldTables {
    fn default() -> Self {
        Self(
            (DEFAULT_FIELDS.iter())
                .filter_map(|(name, format)| {
                    let format = (*format)?;
                    Some((
                        name.to_string(),
                        FieldConfig {
                            format,
                            ..FieldConfig::default()
                        },
                    ))
                })
                .collect(),
        )
    }
}

/// The `[server]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct ServerConfig {
    /// The port the user interface is served on. 0 means any free port.
    pub port: u16,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self { port: 3000 }
    }
}

/// The `[color]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorConfig {
    /// The `[color.type]` table: the background color of each requirement
    /// type, as an HTML color name or a color hash such as `#ffee88`.
    #[serde(rename = "type")]
    pub kind: BTreeMap<String, String>,
}

impl Default for ColorConfig {
    fn default() -> Self {
        let colors = [
            ("service", "lightgoldenrodyellow"),
            ("environment", "honeydew"),
            ("interface", "lavender"),
            ("software", "azure"),
        ];
        Self {
            kind: colors
                .map(|(kind, color)| (kind.to_string(), color.to_string()))
                .into(),
        }
    }
}

/// The `[index]` section of `config.toml`: the highest indexes ever used, so
/// that the indexes of deleted requirements and projects are not used again.
///
/// When the files are opened, each is raised to the highest index in the
/// files, if that is higher. It is written when a requirement is deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct IndexConfig {
    /// The highest r index ever used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_r: Option<RIndex>,
    /// The highest p index ever used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_p: Option<PIndex>,
}

impl IndexConfig {
    /// Whether no index is kept.
    pub fn is_empty(&self) -> bool {
        self.last_r.is_none() && self.last_p.is_none()
    }

    /// Write this section into the config file, leaving the rest of the file
    /// as it is, so that a file with problems is not replaced by the config
    /// that was used instead. A missing file is created.
    ///
    /// Fails, writing nothing, if the file cannot be read or is not TOML.
    pub fn write_into(&self, path: &Path) -> Result<()> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_path_buf(),
                    source,
                })
            }
        };
        let mut table: toml::Table = toml::from_str(&text).map_err(|source| Error::Toml {
            path: path.to_path_buf(),
            source,
        })?;
        let to_toml = |source| Error::TomlWrite {
            path: path.to_path_buf(),
            source,
        };
        table.insert(
            "index".into(),
            toml::Value::try_from(self).map_err(to_toml)?,
        );
        write_text(path, &toml::to_string(&table).map_err(to_toml)?)
    }
}

impl Config {
    /// Read and parse a config file, falling back to the default config.
    ///
    /// Problems are added to `problems`:
    /// - file missing: warning;
    /// - file cannot be opened, or is not valid config TOML: error;
    /// - a color is not a color: error, and that color is not used.
    pub fn load(path: &Path, problems: &mut Vec<Problem>) -> Self {
        let Some(text) = read_text(path, DEFAULTS_NOTE, problems) else {
            return Self::default();
        };
        let mut config = Self::parse(path, &text, problems);
        config.drop_bad_colors(path, &text, problems);
        // A file without [field] tables has those of the default config for
        // the fields it lists.
        // A file without tables for the fields that are not fixed has those
        // of the default config for the fields it lists; tables of formatting
        // rules for fixed fields do not count.
        let has_tables = toml::from_str::<toml::Table>(&text).is_ok_and(|table| {
            (table
                .get("field")
                .and_then(|field| field.get("requirements")))
            .and_then(|tables| tables.as_table())
            .is_some_and(|tables| tables.keys().any(|name| !is_fixed_field(name)))
        });
        if !has_tables {
            let fields = config.requirements.fields.clone();
            let tables = &mut config.field.requirements.0;
            for (name, table) in FieldTables::default().0 {
                tables.entry(name).or_insert(table);
            }
            tables.retain(|name, _| fields.contains(name));
        }
        for reason in config.tidy_fields() {
            problems.push(Problem {
                severity: Severity::Error,
                title: reason.trim_end_matches('.').to_string(),
                note: "the configuration is used with this put right".into(),
                path: path.to_path_buf(),
                location: None,
            });
        }
        config
    }

    /// The table of a requirement field that is not fixed, if it has one.
    pub fn field_config(&self, name: &str) -> Option<&FieldConfig> {
        self.table(Owner::Requirements, name)
    }

    /// The table of a field of `owner` that is not fixed, if it has one.
    pub fn table(&self, owner: Owner, name: &str) -> Option<&FieldConfig> {
        (!owner.is_fixed(name))
            .then(|| self.tables(owner).0.get(name))
            .flatten()
    }

    /// The `[field.requirements]` or `[field.projects]` tables.
    pub fn tables(&self, owner: Owner) -> &FieldTables {
        match owner {
            Owner::Requirements => &self.field.requirements,
            Owner::Projects => &self.field.projects,
        }
    }

    pub fn tables_mut(&mut self, owner: Owner) -> &mut FieldTables {
        match owner {
            Owner::Requirements => &mut self.field.requirements,
            Owner::Projects => &mut self.field.projects,
        }
    }

    /// The fields of `owner`, in order.
    pub fn fields_of(&self, owner: Owner) -> &Vec<String> {
        match owner {
            Owner::Requirements => &self.requirements.fields,
            Owner::Projects => &self.projects.fields,
        }
    }

    /// The fields, the columns and the pop-up of `owner`, to change.
    pub fn lists_mut(&mut self, owner: Owner) -> [&mut Vec<String>; 3] {
        match owner {
            Owner::Requirements => {
                let lists = &mut self.requirements;
                [&mut lists.fields, &mut lists.columns, &mut lists.pop_up]
            }
            Owner::Projects => {
                let lists = &mut self.projects;
                [&mut lists.fields, &mut lists.columns, &mut lists.pop_up]
            }
        }
    }

    /// The columns of `owner`'s list, in order.
    pub fn columns_of(&self, owner: Owner) -> &Vec<String> {
        match owner {
            Owner::Requirements => &self.requirements.columns,
            Owner::Projects => &self.projects.columns,
        }
    }

    /// The fields of `owner`'s pop-up, in order.
    pub fn pop_up_of(&self, owner: Owner) -> &Vec<String> {
        match owner {
            Owner::Requirements => &self.requirements.pop_up,
            Owner::Projects => &self.projects.pop_up,
        }
    }

    /// The formatting rules of a requirement field.
    pub fn rules(&self, name: &str) -> Rules {
        self.rules_of(Owner::Requirements, name)
    }

    /// The formatting rules of a project field.
    pub fn project_rules(&self, name: &str) -> Rules {
        self.rules_of(Owner::Projects, name)
    }

    /// The formatting rules of a field of `owner`.
    pub fn rules_of(&self, owner: Owner, name: &str) -> Rules {
        (self.tables(owner).0.get(name)).map_or_else(Rules::default, FieldConfig::rules)
    }

    /// Whether a requirement field can have formatting rules: every field
    /// but `requirement` and the long text ones.
    pub fn can_have_rules(&self, name: &str) -> bool {
        self.can_have_rules_of(Owner::Requirements, name)
    }

    /// Whether a field of `owner` can have formatting rules: every field but
    /// a requirement's `requirement` and the long text ones.
    pub fn can_have_rules_of(&self, owner: Owner, name: &str) -> bool {
        match (owner, name) {
            (Owner::Requirements, "requirement") => false,
            _ if owner.is_fixed(name) => true,
            _ => self
                .table(owner, name)
                .is_some_and(|table| table.format != Format::LongText),
        }
    }

    /// Whether a field of `owner` is a select field, other than `type`.
    pub fn is_select(&self, owner: Owner, name: &str) -> bool {
        self.table(owner, name)
            .is_some_and(|table| table.format == Format::Select)
    }

    /// The fields of `owner` that are not fixed and are one line of text.
    fn text_fields(&self, owner: Owner) -> Vec<String> {
        (self.named_fields_of(owner))
            .filter(|name| {
                self.table(owner, name)
                    .is_some_and(|t| t.format == Format::Text)
            })
            .cloned()
            .collect()
    }

    /// Put a requirement's values in line with the formatting rules: its
    /// labels, its component and its text fields. Type and select values are
    /// names whose rules apply where they are named.
    pub fn clean_requirement(&self, requirement: &mut Requirement) {
        requirement.labels = self.rules("labels").clean_all(&requirement.labels);
        let mut names = vec!["component".to_string()];
        names.extend(self.text_fields(Owner::Requirements));
        clean_values(requirement, &names, |name| self.rules(name));
    }

    /// Put a project's values in line with the formatting rules: its name
    /// and its text fields.
    pub fn clean_project(&self, project: &mut Project) {
        let mut names = vec![PROJECT_NAME.to_string()];
        names.extend(self.text_fields(Owner::Projects));
        clean_values(project, &names, |name| self.project_rules(name));
    }

    /// Whether a requirement field has the keyword, if there is one: as a
    /// whole word, ignoring case.
    pub fn has_keyword(&self, requirement: &str) -> bool {
        let keyword = self.requirements.keyword.to_lowercase();
        keyword.is_empty()
            || (requirement.to_lowercase())
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word == keyword)
    }

    /// Whether a requirement field must have a value.
    pub fn is_required(&self, name: &str) -> bool {
        self.is_required_of(Owner::Requirements, name)
    }

    /// Whether a field must have a value: always for `type`, `requirement`
    /// and a project's `name`, never for `component` and `labels`, and for
    /// the others as their table says.
    pub fn is_required_of(&self, owner: Owner, name: &str) -> bool {
        match (owner, name) {
            (Owner::Requirements, "type" | "requirement") | (Owner::Projects, PROJECT_NAME) => true,
            (Owner::Requirements, "component" | "labels") => false,
            _ => self.table(owner, name).is_some_and(|field| field.required),
        }
    }

    /// The requirement fields that are not fixed, in order: those whose
    /// values a requirement keeps by name.
    pub fn named_fields(&self) -> impl Iterator<Item = &String> {
        self.named_fields_of(Owner::Requirements)
    }

    /// The fields of `owner` that are not fixed, in order: those whose values
    /// are kept by name.
    pub fn named_fields_of(&self, owner: Owner) -> impl Iterator<Item = &String> {
        (self.fields_of(owner).iter()).filter(move |name| !owner.is_fixed(name))
    }

    /// Put the fields right, returning why each change was needed: field
    /// names are like type names and used once ignoring case, the fixed
    /// fields are listed, every other listed field has a table and no other
    /// field has one, only select fields have options, each once, and the
    /// columns and pop-up name listed fields, each once. So for the project
    /// fields too, and the keyword is one word.
    pub fn tidy_fields(&mut self) -> Vec<String> {
        let mut reasons = Vec::new();
        for owner in [Owner::Requirements, Owner::Projects] {
            self.tidy_fields_of(owner, &mut reasons);
        }
        let keyword = self.requirements.keyword.trim().to_string();
        if !keyword.is_empty() && !is_keyword(&keyword) {
            reasons.push(format!("The keyword `{keyword}` is not one word."));
            self.requirements.keyword.clear();
        } else {
            self.requirements.keyword = keyword;
        }
        reasons
    }

    fn tidy_fields_of(&mut self, owner: Owner, reasons: &mut Vec<String>) {
        // How a field of the owner is named in a reason.
        let field = owner.field_word();
        let section = owner.section();
        let [list, _, _] = self.lists_mut(owner);
        let listed = std::mem::take(list);
        for name in listed {
            if owner == Owner::Requirements && name == OLD_LABELS_KEY {
                reasons.push(format!(
                    "`{name}` cannot name a field: older files keep their labels under it."
                ));
            } else if !is_type_name(&name) {
                reasons.push(format!(
                    "`{name}` is not a {field} name: use letters, digits, dashes and single spaces."
                ));
            } else if list.iter().any(|other| same_type_name(other, &name)) {
                reasons.push(format!("There is already a {field} named `{name}`."));
            } else {
                list.push(name);
            }
        }
        for fixed in owner.fixed() {
            if !list.iter().any(|name| name == fixed) {
                reasons.push(format!(
                    "The {field} `{fixed}` must be in the list of {field}s."
                ));
                list.push(fixed.to_string());
            }
        }
        let fields = list.clone();
        let tables = &mut self.tables_mut(owner).0;
        tables.retain(|name, table| {
            if owner.is_fixed(name) {
                let mut only_rules = FieldConfig::default();
                only_rules.set_rules(table.rules());
                if *table != only_rules {
                    reasons.push(format!(
                        "The {field} `{name}` is fixed, so its table holds only formatting rules."
                    ));
                    *table = only_rules;
                }
                true
            } else if !fields.contains(name) {
                reasons.push(format!(
                    "`{name}` has a {section} table, but is not in the list of {field}s."
                ));
                false
            } else {
                true
            }
        });
        for name in fields.iter().filter(|name| !owner.is_fixed(name)) {
            if !tables.contains_key(name) {
                reasons.push(format!("The {field} `{name}` has no {section} table."));
                tables.insert(name.clone(), FieldConfig::default());
            }
        }
        for (name, table) in tables.iter_mut() {
            let no_rules = (owner == Owner::Requirements && name == "requirement")
                || table.format == Format::LongText;
            if no_rules && !table.rules().is_none() {
                reasons.push(format!(
                    "`{name}` cannot have formatting rules: long text and the requirement are kept as written."
                ));
                table.set_rules(Rules::default());
            }
            if table.format != Format::Select && !table.options.is_empty() {
                reasons.push(format!(
                    "Only select fields have options, and `{name}` is not one."
                ));
                table.options.clear();
            }
            let options = std::mem::take(&mut table.options);
            for option in options {
                if !is_option(&option) {
                    reasons.push(format!(
                        "`{option}` is not an option of `{name}`: an option is one line of text."
                    ));
                } else if table.options.contains(&option) {
                    reasons.push(format!(
                        "`{name}` has the option `{option}` more than once."
                    ));
                } else {
                    table.options.push(option);
                }
            }
            if let Some(default) = table.default.take() {
                match table.options.iter().position(|option| *option == default) {
                    Some(at) => {
                        // The default is always listed first.
                        let option = table.options.remove(at);
                        table.options.insert(0, option);
                        table.default = Some(default);
                    }
                    None => reasons.push(format!(
                        "The default of `{name}`, `{default}`, is not one of its options."
                    )),
                }
            }
        }
        // A fixed field's table with no rules says nothing.
        tables.retain(|name, table| !owner.is_fixed(name) || !table.rules().is_none());
        let [_, columns, pop_up] = self.lists_mut(owner);
        let what = owner.lists_word();
        for (list, what) in [(columns, what[0]), (pop_up, what[1])] {
            let names = std::mem::take(list);
            for name in names {
                if !fields.contains(&name) {
                    reasons.push(format!("The {what} name `{name}`, which is not a {field}."));
                } else if list.contains(&name) {
                    reasons.push(format!("The {what} name `{name}` more than once."));
                } else {
                    list.push(name);
                }
            }
        }
    }

    /// Remove the type colors that are not colors, reporting each.
    fn drop_bad_colors(&mut self, path: &Path, text: &str, problems: &mut Vec<Problem>) {
        let colors = &mut self.color.kind;
        let bad: Vec<_> = (colors.iter())
            .filter(|(_, color)| !is_color(color))
            .map(|(kind, color)| (kind.clone(), color.clone()))
            .collect();
        for (kind, color) in bad {
            colors.remove(&kind);
            // Point at the value, written in quotes after the table's header.
            let table = text.find("[color.type]").unwrap_or(0);
            let quoted = format!("\"{color}\"");
            let location = text[table..].find(&quoted).map(|at| {
                let start = table + at;
                Location::new(
                    text,
                    position(text, start),
                    position(text, start + quoted.len()),
                )
            });
            problems.push(Problem {
                severity: Severity::Error,
                title: format!("`{color}` is not a color, for the type `{kind}`"),
                note: "the type has no color; use an HTML color name, such as lavender, or a \
                       color hash, such as #ffee88"
                    .into(),
                path: path.to_path_buf(),
                location,
            });
        }
    }

    /// Parse the text of a config file, falling back to the default config.
    fn parse(path: &Path, text: &str, problems: &mut Vec<Problem>) -> Self {
        if let Some(title) = old_form(text) {
            problems.push(Problem {
                severity: Severity::Error,
                title,
                note: DEFAULTS_NOTE.into(),
                path: path.to_path_buf(),
                location: None,
            });
            return Self::default();
        }
        toml::from_str(text).unwrap_or_else(|e| {
            problems.push(Problem {
                severity: Severity::Error,
                title: format!("invalid configuration: {}", e.message().replace('\n', ", ")),
                note: DEFAULTS_NOTE.into(),
                path: path.to_path_buf(),
                location: e.span().map(|span| {
                    Location::new(text, position(text, span.start), position(text, span.end))
                }),
            });
            Self::default()
        })
    }

    /// Why the config is not valid with these requirements, if it is not:
    /// there must be a type, each named with letters, digits, dashes and
    /// single spaces, no two the same ignoring case, every requirement of a
    /// type in the list and every color a color. The port is not checked
    /// here, so a port set by hand below [`LOWEST_PORT`] does not stop other
    /// changes.
    pub fn problem(&self, requirements: &Requirements, projects: &Projects) -> Option<String> {
        if let Some(reason) = self.clone().tidy_fields().into_iter().next() {
            return Some(reason);
        }
        let requirements_values = requirements.values().map(|r| r as &dyn FieldValues);
        if let Some(reason) = self.values_problem(Owner::Requirements, requirements_values) {
            return Some(reason);
        }
        let projects = projects.values().map(|p| p as &dyn FieldValues);
        if let Some(reason) = self.values_problem(Owner::Projects, projects) {
            return Some(reason);
        }
        let types = &self.requirements.types;
        if types.is_empty() {
            return Some("There must be at least one requirement type.".into());
        }
        for (i, kind) in types.iter().enumerate() {
            if !is_type_name(kind) {
                return Some(format!(
                    "`{kind}` is not a type name: use letters, digits, dashes and single spaces."
                ));
            }
            if types[..i].iter().any(|other| same_type_name(other, kind)) {
                return Some(format!("There is already a type named `{kind}`."));
            }
        }
        let mut missing: BTreeMap<&str, usize> = BTreeMap::new();
        for requirement in requirements.values() {
            if !types.contains(&requirement.kind) {
                *missing.entry(&requirement.kind).or_default() += 1;
            }
        }
        if let Some((kind, count)) = missing.into_iter().next() {
            let what = if count == 1 {
                "requirement is"
            } else {
                "requirements are"
            };
            return Some(format!(
                "{count} {what} of the type `{kind}`, which would not be in the list."
            ));
        }
        if let Some((kind, color)) = (self.color.kind.iter()).find(|(_, color)| !is_color(color)) {
            return Some(format!("`{color}` is not a color, for the type `{kind}`."));
        }
        None
    }

    /// Why a requirement, as a change makes it from `before` or as it is
    /// created, does not fit the fields, if it does not: every value is in a
    /// field, a select field's value changed to one of its options, and no
    /// required field is left empty that had a value or is being created.
    pub fn requirement_problem(
        &self,
        before: Option<&Requirement>,
        after: &Requirement,
    ) -> Option<String> {
        let before = before.map(|b| b as &dyn FieldValues);
        self.change_problem(Owner::Requirements, before, after)
    }

    /// Why a project, as a change makes it from `before`, does not fit the
    /// project fields, if it does not; as for a requirement.
    pub fn project_problem(&self, before: Option<&Project>, after: &Project) -> Option<String> {
        let before = before.map(|b| b as &dyn FieldValues);
        self.change_problem(Owner::Projects, before, after)
    }

    fn change_problem(
        &self,
        owner: Owner,
        before: Option<&dyn FieldValues>,
        after: &dyn FieldValues,
    ) -> Option<String> {
        let field = owner.field_word();
        let unknown = (after.named_values().keys()).find(|name| self.table(owner, name).is_none());
        if let Some(name) = unknown {
            return Some(format!("There is no {field} named `{name}`."));
        }
        for name in self.named_fields_of(owner) {
            let value = after.value(name);
            let had = before.map(|before| before.value(name));
            if value.is_empty() {
                if self.is_required_of(owner, name) && had != Some("") {
                    return Some(format!("The {field} `{name}` is required."));
                }
                continue;
            }
            let Some(table) = self.table(owner, name) else {
                continue;
            };
            if table.format == Format::Select
                && had != Some(value)
                && !table.options.iter().any(|option| option == value)
            {
                return Some(format!("`{value}` is not one of the options of `{name}`."));
            }
        }
        None
    }

    /// Why the values of the requirements or the projects do not fit the
    /// fields, if they do not: every value is in a listed field, and every
    /// value of a select field is one of its options.
    fn values_problem<'a>(
        &self,
        owner: Owner,
        all: impl Iterator<Item = &'a dyn FieldValues>,
    ) -> Option<String> {
        let mut unlisted: BTreeMap<&str, usize> = BTreeMap::new();
        let mut not_options: BTreeMap<&str, usize> = BTreeMap::new();
        for values in all {
            for (name, value) in values.named_values() {
                match self.table(owner, name) {
                    None => *unlisted.entry(name).or_default() += 1,
                    Some(field) if field.format == Format::Select => {
                        if !field.options.contains(value) {
                            *not_options.entry(name).or_default() += 1;
                        }
                    }
                    Some(_) => {}
                }
            }
        }
        let thing = match owner {
            Owner::Requirements => "requirement",
            Owner::Projects => "project",
        };
        let some = |count: usize| {
            if count == 1 {
                format!("1 {thing} has")
            } else {
                format!("{count} {thing}s have")
            }
        };
        let field = owner.field_word();
        if let Some((name, count)) = unlisted.into_iter().next() {
            return Some(format!(
                "{} a value in `{name}`, which would not be a {field}.",
                some(count)
            ));
        }
        if let Some((name, count)) = not_options.into_iter().next() {
            return Some(format!(
                "{} a value in `{name}` that would not be one of its options.",
                some(count)
            ));
        }
        None
    }

    /// The color for a new type: the first of [`NEW_TYPE_COLORS`] that no
    /// type has, or the next in the cycle once every one is taken.
    pub fn new_type_color(&self) -> &'static str {
        let used = |color: &&str| {
            (self.requirements.types.iter()).any(|kind| {
                self.color
                    .kind
                    .get(kind)
                    .is_some_and(|c| c.eq_ignore_ascii_case(color))
            })
        };
        NEW_TYPE_COLORS
            .iter()
            .find(|color| !used(color))
            .copied()
            .unwrap_or(NEW_TYPE_COLORS[self.requirements.types.len() % NEW_TYPE_COLORS.len()])
    }

    /// Write the config to a file, creating its folder if needed. The
    /// `[field]` tables are written in the order of the fields.
    pub fn write(&self, path: &Path) -> Result<()> {
        let to_toml = |source| Error::TomlWrite {
            path: path.to_path_buf(),
            source,
        };
        let mut table = toml::Table::try_from(self).map_err(to_toml)?;
        for (owner, key) in [
            (Owner::Requirements, "requirements"),
            (Owner::Projects, "projects"),
        ] {
            let tables = (table
                .get_mut("field")
                .and_then(|field| field.as_table_mut()))
            .and_then(|field| field.get_mut(key))
            .and_then(|tables| tables.as_table_mut());
            let Some(tables) = tables else {
                continue;
            };
            let mut ordered = toml::Table::new();
            for name in self.fields_of(owner) {
                if let Some(mut value) = tables.remove(name) {
                    // A fixed field's table holds only its rules.
                    if let (true, Some(rules)) = (owner.is_fixed(name), value.as_table_mut()) {
                        rules.remove("format");
                    }
                    ordered.insert(name.clone(), value);
                }
            }
            ordered.extend(std::mem::take(tables));
            *tables = ordered;
        }
        write_text(path, &toml::to_string(&table).map_err(to_toml)?)
    }
}

/// A type name as typed, made tidy: without spaces at either end, and with
/// one space wherever there were several.
pub fn tidy_type_name(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `name` can name a type, and so its file: letters, digits, dashes
/// and single spaces, starting and ending with something other than a space.
pub fn is_type_name(name: &str) -> bool {
    !name.is_empty()
        && name == tidy_type_name(name)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == ' ')
}

/// Whether `text` can be an option of a select field: one line, not blank,
/// without spaces at either end.
pub fn is_option(text: &str) -> bool {
    !text.trim().is_empty() && text.trim() == text && !text.contains(['\n', '\r'])
}

/// Whether `text` can be the keyword: one word of letters, digits and dashes.
pub fn is_keyword(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '-')
}

/// What is wrong with a config file written in the form used before the
/// formatting rules, if it is: a `[labels]` section, or a `[field.<name>]`
/// table not under `requirements` or `projects`.
fn old_form(text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    if table.contains_key("labels") {
        return Some(
            "the [labels] section is the old form: write its rules in [field.requirements.labels]"
                .into(),
        );
    }
    let field = table.get("field")?.as_table()?;
    let name = field
        .keys()
        .find(|name| !matches!(name.as_str(), "requirements" | "projects"))?;
    Some(format!(
        "[field.{name}] is the old form: write it as [field.requirements.{name}]"
    ))
}

/// Whether two type names are the same, ignoring case, as file names are on
/// some systems.
pub fn same_type_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Write a file, creating its folder if needed.
fn write_text(path: &Path, text: &str) -> Result<()> {
    let io_error = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    std::fs::write(path, text).map_err(io_error)
}

/// The line and column, both starting at 1, of a byte in `text`.
fn position(text: &str, byte: usize) -> (usize, usize) {
    let before = text.get(..byte).unwrap_or(text);
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_code_path() {
        let config: Config = toml::from_str("[directories]\ncode-path = \"src\"").unwrap();
        assert_eq!(config.directories.code_path, PathBuf::from("src"));
    }

    #[test]
    fn parses_requirement_types() {
        let config: Config = toml::from_str("[requirements]\ntypes = [\"a\", \"b\"]").unwrap();
        assert_eq!(config.requirements.types, vec!["a", "b"]);
    }

    #[test]
    fn parses_server_port() {
        let config: Config = toml::from_str("[server]\nport = 8080").unwrap();
        assert_eq!(config.server.port, 8080);
        assert_eq!(Config::default().server.port, 3000);
        assert!(toml::from_str::<Config>("[server]\nport = 70000").is_err());
    }

    #[test]
    fn missing_values_use_defaults() {
        assert_eq!(toml::from_str::<Config>("").unwrap(), Config::default());
        assert_eq!(
            toml::from_str::<Config>("[directories]").unwrap(),
            Config::default()
        );
    }

    #[test]
    fn rejects_unknown_field() {
        assert!(toml::from_str::<Config>("[directories]\nother = 1").is_err());
        assert!(toml::from_str::<Config>("[other]").is_err());
    }

    #[test]
    fn values_follow_the_rules_that_are_on() {
        let rules = |case, no_end_punctuation, dash_only| Rules {
            case,
            no_end_punctuation,
            dash_only,
        };
        let label = "Menu/GUI: v2-b ok";
        assert_eq!(rules(Case::AsTyped, false, false).clean(label), label);
        assert_eq!(
            rules(Case::Lower, false, false).clean(label),
            "menu/gui: v2-b ok"
        );
        assert_eq!(
            rules(Case::AsTyped, false, true).clean(label),
            "Menu-GUI- v2-b ok"
        );
        assert_eq!(
            rules(Case::Lower, false, true).clean(label),
            "menu-gui- v2-b ok"
        );
        assert_eq!(rules(Case::Lower, false, true).clean("Été"), "été");
        // Punctuation goes before dashes are made, so it is not left as one.
        assert_eq!(rules(Case::AsTyped, true, true).clean("Done?! "), "Done");
        assert_eq!(rules(Case::AsTyped, true, false).clean("a, b."), "a, b");
        let title = "the art of GUI  design: a guide";
        assert_eq!(
            rules(Case::TitleAll, false, false).clean(title),
            "The Art Of GUI  Design: A Guide"
        );
        assert_eq!(
            rules(Case::TitleButSmall, false, false).clean(title),
            "The Art of GUI  Design: a Guide"
        );
        assert_eq!(
            rules(Case::TitleButSmall, false, false).clean("Of mice"),
            "Of Mice"
        );
        assert!(rules(Case::AsTyped, false, false).is_none());
    }

    #[test]
    fn requirements_and_projects_are_cleaned() {
        let mut config: Config = toml::from_str(
            "[requirements]\nkeyword = \"shall\"\n\n\
             [field.requirements.title]\nformat = \"text\"\ncase = \"title-all\"\nno-end-punctuation = true\n\n\
             [field.requirements.description]\nformat = \"long text\"\n\n\
             [field.requirements.labels]\ncase = \"lower\"\n\n\
             [field.requirements.component]\ndash-only = true\n\n\
             [field.projects.name]\ncase = \"title-but-small\"\n",
        )
        .unwrap();
        assert!(config.tidy_fields().is_empty());
        let mut requirement = Requirement {
            kind: "service".into(),
            requirement: "It Shall go.".into(),
            component: "a/b".into(),
            labels: ["GUI".to_string(), "gui".to_string()].into(),
            ..Requirement::default()
        };
        requirement.set_field("title", "the end.".into());
        requirement.set_field("description", "kept. as is".into());
        config.clean_requirement(&mut requirement);
        assert_eq!(requirement.field("title"), "The End");
        assert_eq!(requirement.field("description"), "kept. as is");
        assert_eq!(requirement.component, "a-b");
        assert_eq!(requirement.labels, ["gui".to_string()].into());
        assert_eq!(requirement.requirement, "It Shall go.");
        let mut project = Project::default();
        project.set_value(PROJECT_NAME, "the tool of a team".into());
        config.clean_project(&mut project);
        assert_eq!(project.config.name, "The Tool of a Team");
        assert!(config.has_keyword("It Shall go.") && !config.has_keyword("It shallow."));
        config.requirements.keyword.clear();
        assert!(config.has_keyword("anything"));
        // Long text and the requirement have no rules; a fixed table holds
        // only rules; a keyword is one word.
        config
            .field
            .requirements
            .0
            .get_mut("description")
            .unwrap()
            .dash_only = true;
        config
            .field
            .requirements
            .0
            .get_mut("labels")
            .unwrap()
            .required = true;
        config.requirements.keyword = "must not".into();
        config.projects.fields.push("owner".into());
        config.projects.columns.push("nope".into());
        (config.field.projects.0).insert("gone".into(), FieldConfig::default());
        assert_eq!(
            config.tidy_fields(),
            [
                "The field `labels` is fixed, so its table holds only formatting rules.",
                "`description` cannot have formatting rules: long text and the requirement are kept as written.",
                "`gone` has a [field.projects] table, but is not in the list of project fields.",
                "The project field `owner` has no [field.projects] table.",
                "The project columns name `nope`, which is not a project field.",
                "The keyword `must not` is not one word.",
            ]
        );
        assert!(config.is_required_of(Owner::Projects, "name"));
        assert!(!config.is_required_of(Owner::Projects, "owner"));
        assert!(config.can_have_rules("labels") && config.can_have_rules("title"));
        assert!(!config.can_have_rules("requirement") && !config.can_have_rules("description"));
    }

    #[test]
    fn the_old_form_is_refused() {
        let mut problems = Vec::new();
        let config = Config::parse(
            Path::new("c"),
            "[labels]\nlower-case = true\n",
            &mut problems,
        );
        assert_eq!(config, Config::default());
        assert!(problems[0]
            .title
            .starts_with("the [labels] section is the old form"));
        problems.clear();
        Config::parse(
            Path::new("c"),
            "[field.title]\nformat = \"text\"\n",
            &mut problems,
        );
        assert_eq!(
            problems[0].title,
            "[field.title] is the old form: write it as [field.requirements.title]"
        );
    }

    #[test]
    fn a_fixed_table_is_written_without_a_format() {
        let mut config = Config::default();
        (config.field.requirements.0).insert(
            "labels".into(),
            FieldConfig {
                case: Case::Lower,
                ..FieldConfig::default()
            },
        );
        let dir = std::env::temp_dir().join(format!("littler-fixed-{}", std::process::id()));
        let path = dir.join("config.toml");
        config.write(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("[field.requirements.labels]\ncase = \"lower\"\n"),
            "{written}"
        );
        assert!(
            written.contains("[projects]\nfields = [\"name\"]\n"),
            "{written}"
        );
        let mut problems = Vec::new();
        assert_eq!(Config::load(&path, &mut problems), config);
        assert!(problems.is_empty(), "{problems:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_and_writes_the_highest_indexes() {
        let config: Config =
            toml::from_str("[index]\nlast-r = \"r00000012\"\nlast-p = \"p000003\"\n").unwrap();
        assert_eq!(config.index.last_r, RIndex::new(12));
        assert_eq!(config.index.last_p, PIndex::new(3));
        assert!(toml::from_str::<Config>("[index]\nlast-r = \"12\"").is_err());
        // No [index] section is written while there is nothing in it.
        assert!(!toml::to_string(&Config::default())
            .unwrap()
            .contains("[index]"));
    }

    #[test]
    fn the_index_section_is_written_into_the_file_as_it_is() {
        let dir = std::env::temp_dir().join(format!("littler-index-{}", std::process::id()));
        let path = dir.join("config.toml");
        let index = IndexConfig {
            last_r: RIndex::new(7),
            last_p: PIndex::new(2),
        };
        // A color that is not a color stays, and the sections keep their order.
        let text = "[server]\nport = 1\n\n[color.type]\nservice = \"nope\"\n";
        write_text(&path, text).unwrap();
        index.write_into(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.starts_with("[server]\nport = 1\n"), "{written}");
        assert!(written.contains("service = \"nope\""), "{written}");
        assert!(
            written.ends_with("[index]\nlast-r = \"r00000007\"\nlast-p = \"p000002\"\n"),
            "{written}"
        );
        // A file that is not TOML is left alone.
        write_text(&path, "[server\n").unwrap();
        assert!(index.write_into(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[server\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn type_names_are_tidy_and_safe() {
        assert_eq!(tidy_type_name("  test   case "), "test case");
        assert!(is_type_name("test-case 2"));
        assert!(is_type_name("Service"));
        assert!(!is_type_name(""));
        assert!(!is_type_name(" a"));
        assert!(!is_type_name("a  b"));
        assert!(!is_type_name("a/b"));
        assert!(!is_type_name("a.b"));
        assert!(same_type_name("Service", "service"));
    }

    #[test]
    fn a_config_is_checked_with_its_requirements() {
        use crate::requirement::Requirement;
        let requirement = |kind: &str| Requirement {
            kind: kind.into(),
            ..Requirement::default()
        };
        let requirements: Requirements = [
            (RIndex::new(1).unwrap(), requirement("service")),
            (RIndex::new(2).unwrap(), requirement("service")),
        ]
        .into();
        let mut config = Config::default();
        assert_eq!(config.problem(&requirements, &Projects::new()), None);
        config.requirements.types.retain(|kind| kind != "service");
        assert_eq!(
            config.problem(&requirements, &Projects::new()).unwrap(),
            "2 requirements are of the type `service`, which would not be in the list."
        );
        let mut config = Config::default();
        config.requirements.types.push("Service".into());
        assert_eq!(
            config.problem(&requirements, &Projects::new()).unwrap(),
            "There is already a type named `Service`."
        );
        let mut config = Config::default();
        config.requirements.types.push("a/b".into());
        assert!(config
            .problem(&requirements, &Projects::new())
            .unwrap()
            .starts_with("`a/b` is not a type name"));
        let mut config = Config::default();
        config.requirements.types.clear();
        assert!(config
            .problem(&Requirements::new(), &Projects::new())
            .is_some());
        let mut config = Config::default();
        config.server.port = 0;
        assert_eq!(config.problem(&requirements, &Projects::new()), None);
        let mut config = Config::default();
        config.color.kind.insert("service".into(), "nope".into());
        assert!(config.problem(&requirements, &Projects::new()).is_some());
    }

    #[test]
    fn new_types_take_the_next_color_in_the_cycle() {
        let mut config = Config::default();
        config.requirements.types = vec!["a".into()];
        config.color.kind = [("a".to_string(), "LightYellow".to_string())].into();
        assert_eq!(config.new_type_color(), "honeydew");
        for (i, kind) in ["b", "c", "d", "e", "f"].iter().enumerate() {
            config.requirements.types.push(kind.to_string());
            config
                .color
                .kind
                .insert(kind.to_string(), NEW_TYPE_COLORS[i + 1].into());
        }
        // Every color is taken: the cycle starts again.
        assert_eq!(config.new_type_color(), NEW_TYPE_COLORS[0]);
    }

    #[test]
    fn parses_rules_and_colors() {
        let config: Config = toml::from_str(
            "[field.requirements.labels]\ncase = \"lower\"\n\n[color.type]\nservice = \"#ffee88\"\n",
        )
        .unwrap();
        assert_eq!(config.rules("labels").case, Case::Lower);
        assert!(!config.rules("labels").dash_only);
        assert_eq!(
            config.color.kind,
            BTreeMap::from([("service".into(), "#ffee88".into())])
        );
        let default = Config::default();
        assert!(default.rules("labels").is_none());
        assert_eq!(default.color.kind["service"], "lightgoldenrodyellow");
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn parses_fields_with_their_tables() {
        let config: Config = toml::from_str(
            "[requirements]\nfields = [\"type\", \"requirement\", \"due date\", \"priority\", \"component\", \"labels\"]\n\
             columns = [\"priority\"]\npop-up = [\"type\"]\n\n\
             [field.requirements.\"due date\"]\nformat = \"text\"\n\n\
             [field.requirements.priority]\nformat = \"select\"\noptions = [\"high\", \"low\"]\nrequired = true\n",
        )
        .unwrap();
        assert_eq!(
            config.field_config("due date").unwrap().format,
            Format::Text
        );
        let priority = config.field_config("priority").unwrap();
        assert_eq!(priority.format, Format::Select);
        assert_eq!(priority.options, names(&["high", "low"]));
        assert!(config.is_required("priority") && !config.is_required("due date"));
        assert!(config.is_required("type") && !config.is_required("labels"));
        assert_eq!(config.clone().tidy_fields(), Vec::<String>::new());
        assert_eq!(
            config.named_fields().collect::<Vec<_>>(),
            ["due date", "priority"]
        );
        assert!(toml::from_str::<Config>("[field.requirements.x]\nformat = \"long\"").is_err());
    }

    #[test]
    fn fields_are_put_right() {
        let mut config = Config::default();
        config.requirements.fields =
            names(&["type", "title", "Title", "a/b", "label", "requirement"]);
        config.requirements.columns = names(&["title", "nope", "title"]);
        config.field.requirements.0.insert(
            "type".into(),
            FieldConfig {
                required: true,
                ..FieldConfig::default()
            },
        );
        config
            .field
            .requirements
            .0
            .insert("gone".into(), FieldConfig::default());
        config.field.requirements.0.remove("title");
        config.field.requirements.0.insert(
            "title".into(),
            FieldConfig {
                options: names(&["a"]),
                ..FieldConfig::default()
            },
        );
        let reasons = config.tidy_fields();
        assert_eq!(
            reasons,
            [
                "There is already a field named `Title`.",
                "`a/b` is not a field name: use letters, digits, dashes and single spaces.",
                "`label` cannot name a field: older files keep their labels under it.",
                "The field `component` must be in the list of fields.",
                "The field `labels` must be in the list of fields.",
                "`description` has a [field] table, but is not in the list of fields.",
                "`gone` has a [field] table, but is not in the list of fields.",
                "The field `type` is fixed, so its table holds only formatting rules.",
                "Only select fields have options, and `title` is not one.",
                "The columns name `nope`, which is not a field.",
                "The columns name `title` more than once.",
            ]
        );
        assert_eq!(
            config.requirements.fields,
            names(&["type", "title", "requirement", "component", "labels"])
        );
        assert_eq!(
            config.field.requirements.0.keys().collect::<Vec<_>>(),
            ["title"]
        );
        assert!(config.tidy_fields().is_empty());
        // A listed field with no table is given one.
        config.requirements.fields.push("notes".into());
        assert_eq!(
            config.tidy_fields(),
            ["The field `notes` has no [field] table."]
        );
        assert_eq!(config.field_config("notes"), Some(&FieldConfig::default()));
    }

    #[test]
    fn a_default_is_one_of_the_options_and_listed_first() {
        let mut config = Config::default();
        config.requirements.fields.push("priority".into());
        let select = |options: &[&str], default: &str| FieldConfig {
            format: Format::Select,
            options: names(options),
            default: Some(default.into()),
            ..FieldConfig::default()
        };
        config
            .field
            .requirements
            .0
            .insert("priority".into(), select(&["high", "low"], "low"));
        assert!(config.tidy_fields().is_empty());
        assert_eq!(
            config.field.requirements.0["priority"].options,
            ["low", "high"]
        );
        config
            .field
            .requirements
            .0
            .insert("priority".into(), select(&["high"], "mid"));
        assert_eq!(
            config.tidy_fields(),
            ["The default of `priority`, `mid`, is not one of its options."]
        );
        assert_eq!(config.field.requirements.0["priority"].default, None);
    }

    #[test]
    fn a_requirement_is_checked_with_the_fields() {
        let mut config = Config::default();
        config.requirements.fields.push("priority".into());
        config.field.requirements.0.insert(
            "priority".into(),
            FieldConfig {
                format: Format::Select,
                options: names(&["high", "low"]),
                required: true,
                ..FieldConfig::default()
            },
        );
        let mut before = Requirement::default();
        let mut after = before.clone();
        // Created without the required field: refused.
        assert_eq!(
            config.requirement_problem(None, &after).unwrap(),
            "The field `priority` is required."
        );
        // Already without it: other changes go on.
        assert_eq!(config.requirement_problem(Some(&before), &after), None);
        after.set_field("priority", "mid".into());
        assert_eq!(
            config.requirement_problem(Some(&before), &after).unwrap(),
            "`mid` is not one of the options of `priority`."
        );
        after.set_field("priority", "high".into());
        assert_eq!(config.requirement_problem(None, &after), None);
        // Emptying it is refused.
        before = after.clone();
        after.set_field("priority", String::new());
        assert!(config.requirement_problem(Some(&before), &after).is_some());
        after.set_field("other", "x".into());
        assert_eq!(
            config.requirement_problem(Some(&before), &after).unwrap(),
            "There is no field named `other`."
        );
    }

    #[test]
    fn values_must_fit_the_fields_of_a_changed_config() {
        let mut requirement = Requirement {
            kind: "service".into(),
            ..Requirement::default()
        };
        requirement.set_field("description", "d".into());
        let requirements: Requirements = [(RIndex::new(1).unwrap(), requirement)].into();
        let mut config = Config::default();
        assert_eq!(config.problem(&requirements, &Projects::new()), None);
        config
            .field
            .requirements
            .0
            .get_mut("description")
            .unwrap()
            .format = Format::Select;
        assert_eq!(
            config.problem(&requirements, &Projects::new()).unwrap(),
            "1 requirement has a value in `description` that would not be one of its options."
        );
        config
            .requirements
            .fields
            .retain(|name| name != "description");
        config.field.requirements.0.remove("description");
        assert_eq!(
            config.problem(&requirements, &Projects::new()).unwrap(),
            "1 requirement has a value in `description`, which would not be a field."
        );
    }
}
