//! Requirements, stored in `requirements/requirements/<type>.yml`.
//!
//! Each file holds every requirement of one type, keyed by its r index:
//!
//! ```yaml
//! r00000001:
//!   type: service
//!   title: Requirements captured in human readable format.
//!   requirement: The requirements shall be captured in YAML.
//!   labels:
//!   - data storage
//! ```
//!
//! The fields are those of the config, written in its order. Labels were
//! once written under `label`, which is still read.
//!
//! Requirements do not link to one another: there are no parent, child or
//! related indexes. Projects arrange them; see [`crate::project`].
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_yaml_ng::{Mapping, Value};

use crate::config::{Config, Format, OLD_LABELS_KEY};
use crate::error::Result;
use crate::index_text;
use crate::problem::Problem;
use crate::yml::{self, Content, Document, Node, Span};

/// Requirements keyed by r index. Not ordered; files are written sorted.
pub type Requirements = HashMap<RIndex, Requirement>;

/// A requirement's index: `r` followed by exactly 8 digits, e.g. `r00000001`.
///
/// Always written in that form, whatever number it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RIndex(u32);

impl RIndex {
    /// The largest number that fits in 8 digits.
    pub const MAX: u32 = 99_999_999;

    /// Create an index from its number. `None` if it does not fit in 8 digits.
    pub fn new(number: u32) -> Option<Self> {
        (number <= Self::MAX).then_some(Self(number))
    }

    /// The index's number, e.g. 1 for `r00000001`.
    pub fn number(self) -> u32 {
        self.0
    }
}

impl fmt::Display for RIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "r{:08}", self.0)
    }
}

/// The text is not `r` followed by exactly 8 digits.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid r index {0:?}: expected `r` followed by 8 digits, e.g. r00000001")]
pub struct InvalidRIndex(pub String);

impl FromStr for RIndex {
    type Err = InvalidRIndex;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let digits = s
            .strip_prefix('r')
            .filter(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| InvalidRIndex(s.to_string()))?;
        // 8 ASCII digits always fit in a u32.
        Ok(Self(digits.parse().expect("8 digits fit in u32")))
    }
}

impl Serialize for RIndex {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for RIndex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// One requirement. Its r index is the key it is stored under.
///
/// `type` and `requirement` are required and must not be empty, both when
/// reading and when writing. The other fields are left out of the file when
/// empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Requirement {
    /// The requirement's type; also the name of the file it is stored in.
    /// Should be one of the types listed in the config, but is loaded anyway.
    pub kind: String,
    /// What the system must do.
    pub requirement: String,
    /// The part of the system the requirement applies to.
    pub component: String,
    /// Labels for sorting and filtering.
    pub labels: BTreeSet<String>,
    /// The values of the other fields, such as title and description, by
    /// field name. Empty values are not kept.
    pub fields: BTreeMap<String, String>,
}

impl Requirement {
    /// The value of a text field: `type`, `requirement`, `component` or a
    /// field kept by name. Empty if it has none.
    pub fn field(&self, name: &str) -> &str {
        match name {
            "type" => &self.kind,
            "requirement" => &self.requirement,
            "component" => &self.component,
            _ => self.fields.get(name).map_or("", String::as_str),
        }
    }

    /// Set the value of a text field, as [`Requirement::field`] names it. An
    /// empty value of a field kept by name removes it.
    pub fn set_field(&mut self, name: &str, value: String) {
        match name {
            "type" => self.kind = value,
            "requirement" => self.requirement = value,
            "component" => self.component = value,
            _ if value.is_empty() => {
                self.fields.remove(name);
            }
            _ => {
                self.fields.insert(name.to_string(), value);
            }
        }
    }

    /// The title, empty if it has none.
    pub fn title(&self) -> &str {
        self.field("title")
    }

    /// Why the requirement is not valid, or `None` if it is: `type` and
    /// `requirement` must not be empty, the requirement must not name a
    /// requirement, and no text may name a project.
    pub fn problem(&self) -> Option<&'static str> {
        if self.kind.trim().is_empty() {
            Some("The type must not be empty.")
        } else if self.requirement.trim().is_empty() {
            Some("The requirement must not be empty.")
        } else if !index_text::r_indexes(&self.requirement).is_empty() {
            Some(R_IN_REQUIREMENT)
        } else if self
            .texts()
            .any(|text| !index_text::p_indexes(text).is_empty())
        {
            Some(P_IN_REQUIREMENT)
        } else {
            None
        }
    }

    /// Every text of the requirement: its fields and its labels.
    fn texts(&self) -> impl Iterator<Item = &String> {
        [&self.kind, &self.requirement, &self.component]
            .into_iter()
            .chain(self.fields.values())
            .chain(&self.labels)
    }

    /// Write each short r index in full, such as `r12` as `r00000012`, in
    /// every field but the type and the requirement, which cannot name a
    /// requirement, and in the labels.
    pub fn expand_indexes(&mut self) {
        self.component = index_text::expand(&self.component, false);
        for value in self.fields.values_mut() {
            *value = index_text::expand(value, false);
        }
        self.labels = (self.labels.iter())
            .map(|label| index_text::expand(label, false))
            .collect();
    }

    /// The requirement as YML, its fields in the order of `fields`. Fields
    /// with a value that `fields` does not name come last.
    fn to_mapping(&self, fields: &[String]) -> std::result::Result<Mapping, String> {
        if self.kind.trim().is_empty() || self.requirement.trim().is_empty() {
            return Err("a required field is empty".into());
        }
        let mut names: Vec<&str> = fields.iter().map(String::as_str).collect();
        for fixed in crate::config::FIXED_FIELDS {
            if !names.contains(&fixed) {
                names.push(fixed);
            }
        }
        names.extend(
            (self.fields.keys())
                .map(String::as_str)
                .filter(|name| !fields.iter().any(|field| field == name)),
        );
        let mut mapping = Mapping::new();
        for name in names {
            let value = if name == "labels" {
                if self.labels.is_empty() {
                    continue;
                }
                Value::Sequence(self.labels.iter().cloned().map(Value::String).collect())
            } else {
                let text = self.field(name);
                if text.is_empty() {
                    continue;
                }
                Value::String(text.to_string())
            };
            mapping.insert(Value::String(name.to_string()), value);
        }
        Ok(mapping)
    }
}

/// Why a requirement naming a requirement in its requirement field is refused.
pub const R_IN_REQUIREMENT: &str =
    "The requirement text must not name a requirement; name it in the description instead.";
/// Why a requirement naming a project is refused.
pub const P_IN_REQUIREMENT: &str =
    "A requirement must not name a project; p indexes belong in project fields.";

/// Path of the file that holds requirements of type `kind`.
pub fn file_path(dir: &Path, kind: &str) -> PathBuf {
    yml::file_path(dir, kind)
}

/// Load the requirements from every `.yml` file in `dir`.
///
/// Every entry that parses is loaded, whatever its type. Problems are added to
/// `problems`:
/// - the file of a type in `types` is missing: warning;
/// - an entry's type is not in `types` or does not match its file, or the
///   entry is not laid out as [`write_file`] does it: warning, entry still
///   loaded;
/// - an entry has a field more than once: warning, the first one is used;
/// - a file cannot be read or is not valid YML: error, file skipped;
/// - an entry has an invalid r index, bad fields, or an r index already
///   loaded: error, entry skipped;
/// - an entry's requirement field names an r index: error, entry still loaded;
/// - an entry names a p index anywhere: warning, entry still loaded;
/// - an entry names, in another field or a label, an r index that is not
///   loaded: warning.
///
/// The fields are those of the default config.
pub fn load_all(dir: &Path, types: &[String], problems: &mut Vec<Problem>) -> Requirements {
    load_all_with_config(dir, &config_with_types(types), problems)
}

/// The default config with these types.
fn config_with_types(types: &[String]) -> Config {
    let mut config = Config::default();
    config.requirements.types = types.to_vec();
    config
}

/// Like [`load_all`], with the types, fields and formatting rules of `config`:
/// - a field the config does not list: error, entry skipped;
/// - labels under the old key `label`: warning;
/// - a required field missing or empty: warning;
/// - a value of a select field that is not one of its options: warning;
/// - a value that does not follow the formatting rules, or a requirement
///   without the keyword: warning, the value loaded as it is.
pub fn load_all_with_config(
    dir: &Path,
    config: &Config,
    problems: &mut Vec<Problem>,
) -> Requirements {
    let types = &config.requirements.types;
    let mut kinds = types.to_vec();
    let names = yml::file_names(dir, problems);
    kinds.extend(names.into_iter().filter(|name| !types.contains(name)));

    let mut loaded = Loaded {
        config: config.clone(),
        ..Loaded::default()
    };
    for kind in &kinds {
        loaded.read_file(&file_path(dir, kind), kind, problems);
    }
    // Only now is it known which requirements exist.
    let Loaded {
        requirements,
        references,
        ..
    } = loaded;
    problems.extend(
        (references.into_iter())
            .filter(|(r, _)| !requirements.contains_key(r))
            .map(|(_, problem)| problem),
    );
    requirements
}

/// Read one requirement file. `kind` is the type the file holds; `types`
/// are the types in the config. Problems are handled as described in
/// [`load_all`].
pub fn read_file(
    path: &Path,
    kind: &str,
    types: &[String],
    problems: &mut Vec<Problem>,
) -> Requirements {
    let mut loaded = Loaded {
        config: config_with_types(types),
        ..Loaded::default()
    };
    loaded.read_file(path, kind, problems);
    loaded.requirements
}

/// The requirements loaded so far, and where each was found.
#[derive(Default)]
struct Loaded {
    requirements: Requirements,
    /// The place of each requirement, as a link.
    places: HashMap<RIndex, String>,
    /// The config: its types, fields and formatting rules.
    config: Config,
    /// The r indexes named in the requirements, each with the warning to give
    /// if it is not loaded.
    references: Vec<(RIndex, Problem)>,
}

impl Loaded {
    fn read_file(&mut self, path: &Path, kind: &str, problems: &mut Vec<Problem>) {
        let Some(doc) = Document::read(path, problems) else {
            return;
        };
        let entries = match &doc.root.content {
            Content::Null => return,
            Content::Map(entries) => entries,
            _ => {
                problems.push(doc.error(
                    doc.root.span,
                    "expected requirements stored under r indexes".into(),
                    "the file is skipped; each requirement starts with its r index, such as `r00000001:`",
                ));
                return;
            }
        };

        let mut previous: Option<RIndex> = None;
        for (i, (key, value)) in entries.iter().enumerate() {
            if i > 0 && !doc.blank_line_above(key.span.start.0) {
                problems.push(doc.warning(
                    key.span,
                    format!("no blank line before {}", key.as_written()),
                    "requirement files have a blank line between entries",
                ));
            }
            let r: RIndex = match key.as_written().parse() {
                Ok(r) => r,
                Err(InvalidRIndex(text)) => {
                    problems.push(doc.error(
                        key.span,
                        format!("invalid r index `{text}`"),
                        "the entry is skipped; an r index is `r` followed by 8 digits, such as r00000001",
                    ));
                    continue;
                }
            };
            if let Some(previous) = previous.filter(|previous| r < *previous) {
                problems.push(doc.warning(
                    key.span,
                    format!("{r} is not in order"),
                    format!("it comes after {previous}; requirement files are sorted by r index"),
                ));
            }
            previous = Some(r);

            let requirement = EntryReader {
                doc: &doc,
                r,
                kind,
                config: &self.config,
                problems,
                references: &mut self.references,
            }
            .read(key, value);
            if let Some(first) = self.places.get(&r) {
                problems.push(doc.error(
                    key.span,
                    format!("{r} is already defined"),
                    format!("the entry is skipped; {r} is first defined at {first}"),
                ));
            } else if let Some(requirement) = requirement {
                self.places.insert(r, doc.link(key.span));
                self.requirements.insert(r, requirement);
            }
        }
    }
}

const REQUIRED_NOTE: &str =
    "the entry is skipped; `type` and `requirement` are required and must not be empty";
const QUOTES_NOTE: &str =
    "the entry is skipped; put quotes around a number, `true` or `false` to use it as text";

/// Reads one entry of a requirement file, reporting every problem in it.
struct EntryReader<'a> {
    doc: &'a Document,
    r: RIndex,
    /// The type the file holds.
    kind: &'a str,
    /// The config: its types, fields and formatting rules.
    config: &'a Config,
    problems: &'a mut Vec<Problem>,
    /// The r indexes named, each with the warning to give if it is not loaded.
    references: &'a mut Vec<(RIndex, Problem)>,
}

impl EntryReader<'_> {
    /// The requirement, or `None` if it has an error.
    fn read(&mut self, key: &Node, value: &Node) -> Option<Requirement> {
        let r = self.r;
        let no_fields = Vec::new();
        let fields = match &value.content {
            Content::Null => &no_fields,
            Content::Map(fields) => fields,
            _ => {
                let note = self.fields_note();
                self.error(value.span, format!("{r} has no fields"), &note);
                return None;
            }
        };

        let mut requirement = Requirement::default();
        let mut valid = true;
        let mut found = HashSet::new();
        for (name_node, value) in fields {
            let written = name_node.as_written();
            let name = if written == OLD_LABELS_KEY {
                self.warn(
                    name_node.span,
                    format!("the labels of {r} are under `{OLD_LABELS_KEY}`"),
                    "labels are now written under `labels`; it is written so the next time the file is written",
                );
                "labels"
            } else {
                written
            };
            if !found.insert(name) {
                self.warn(
                    name_node.span,
                    format!("{r} has more than one `{name}` field"),
                    "this field is dropped and the first one is used; each field can be given once",
                );
                continue;
            }
            if name == "labels" {
                valid &= self.read_labels(name_node, value, &mut requirement.labels);
                continue;
            }
            let required = matches!(name, "type" | "requirement");
            if !required && name != "component" && !self.config.named_fields().any(|f| f == name) {
                let title = format!("{r} has an unknown field `{name}`");
                let note = self.fields_note();
                self.error(name_node.span, title, &note);
                valid = false;
                continue;
            }
            let mut text = String::new();
            valid &= self.read_text(name_node, value, &mut text, required);
            if name == "type" && !text.is_empty() {
                self.check_type(value.span, &text);
            }
            if !text.is_empty() {
                self.check_option(value.span, name, &text);
                self.check_rules(value.span, name, &text);
            }
            requirement.set_field(name, text);
        }
        for name in ["type", "requirement"] {
            if !found.contains(name) {
                self.error(
                    key.span,
                    format!("{r} has no `{name}` field"),
                    REQUIRED_NOTE,
                );
                valid = false;
            }
        }
        if valid {
            self.check_required(key.span, &requirement);
            self.check_indexes(fields);
        }
        valid.then_some(requirement)
    }

    /// The note of an unknown field: the fields the config lists.
    fn fields_note(&self) -> String {
        format!(
            "the entry is skipped; the configured fields are {}",
            self.config.requirements.fields.join(", ")
        )
    }

    /// Warn about each required field the requirement has no value in.
    fn check_required(&mut self, span: Span, requirement: &Requirement) {
        let r = self.r;
        let missing: Vec<String> = (self.config.named_fields())
            .filter(|name| self.config.is_required(name) && requirement.field(name).is_empty())
            .cloned()
            .collect();
        for name in missing {
            self.warn(
                span,
                format!("{r} has no value in the required field `{name}`"),
                "the configuration requires it; the server asks for it when the requirement is edited",
            );
        }
    }

    /// Warn if a value of a select field is not one of its options.
    fn check_option(&mut self, span: Span, name: &str, value: &str) {
        let Some(field) = self.config.field_config(name) else {
            return;
        };
        if field.format != Format::Select || field.options.iter().any(|option| option == value) {
            return;
        }
        let r = self.r;
        let options = field.options.join(", ");
        self.warn(
            span,
            format!("the `{name}` field of {r} is `{value}`, which is not one of its options"),
            format!("the options are: {options}"),
        );
    }

    /// Report the indexes named in the fields and labels: an r index in the
    /// requirement field and any p index are reported now; the other r
    /// indexes are kept to be checked once every requirement is loaded.
    fn check_indexes(&mut self, fields: &[(Node, Node)]) {
        let r = self.r;
        let mut texts = Vec::new();
        for (name, value) in fields {
            match &value.content {
                Content::Text(text) => texts.push((name.as_written(), value.span, text)),
                Content::List(items) => {
                    texts.extend(items.iter().filter_map(|item| match &item.content {
                        Content::Text(text) => Some((name.as_written(), item.span, text)),
                        _ => None,
                    }))
                }
                _ => {}
            }
        }
        for (name, span, text) in texts {
            for p in index_text::p_indexes(text) {
                self.warn(
                    span,
                    format!("the `{name}` field of {r} names the project {p}"),
                    "p indexes belong in project fields; the change is refused in the server until it is removed",
                );
            }
            let named = index_text::r_indexes(text);
            if name == "requirement" {
                if let Some(first) = named.first() {
                    self.error(
                        span,
                        format!("the requirement field of {r} names {first}"),
                        "the requirement is loaded; name requirements in the description instead",
                    );
                }
                continue;
            }
            for named in named {
                let problem = self.doc.warning(
                    span,
                    format!("the `{name}` field of {r} names {named}, which does not exist"),
                    "check the r index",
                );
                self.references.push((named, problem));
            }
        }
    }

    /// Read a text field into `field`. Returns whether it is valid.
    fn read_text(&mut self, name: &Node, value: &Node, field: &mut String, required: bool) -> bool {
        let title = format!(
            "the `{}` field of {} is not text",
            name.as_written(),
            self.r
        );
        match &value.content {
            Content::Text(text) if !text.trim().is_empty() => {
                field.clone_from(text);
                true
            }
            Content::Text(_) | Content::Null if required => {
                let title = format!("the `{}` field of {} is empty", name.as_written(), self.r);
                self.error(name.span, title, REQUIRED_NOTE);
                false
            }
            Content::Text(_) | Content::Null => {
                self.warn_empty(name);
                true
            }
            Content::NotText(_) => {
                self.error(value.span, title, QUOTES_NOTE);
                false
            }
            Content::List(_) | Content::Map(_) => {
                self.error(
                    value.span,
                    title,
                    "the entry is skipped; a list or nested fields cannot be used here",
                );
                false
            }
        }
    }

    /// Read the labels into `labels`. Returns whether they are valid.
    fn read_labels(&mut self, name: &Node, value: &Node, labels: &mut BTreeSet<String>) -> bool {
        let r = self.r;
        let no_items = Vec::new();
        let items = match &value.content {
            Content::Null => &no_items,
            Content::List(items) => items,
            _ => {
                self.error(
                    value.span,
                    format!("the `labels` field of {r} is not a list"),
                    "the entry is skipped; write each label on its own line, starting with `- `",
                );
                return false;
            }
        };
        if items.is_empty() {
            self.warn_empty(name);
        }
        let mut valid = true;
        let mut previous: Option<&String> = None;
        for item in items {
            let Content::Text(label) = &item.content else {
                self.error(
                    item.span,
                    format!("a label of {r} is not text"),
                    QUOTES_NOTE,
                );
                valid = false;
                continue;
            };
            if !labels.insert(label.clone()) {
                self.warn(
                    item.span,
                    format!("{r} has the label `{label}` more than once"),
                    "the repeated label is ignored",
                );
            } else if let Some(previous) = previous.filter(|previous| label < *previous) {
                self.warn(
                    item.span,
                    format!("the label `{label}` of {r} is not in order"),
                    format!("it comes after `{previous}`; labels are sorted"),
                );
            }
            let rules = self.config.rules("labels");
            let clean = rules.clean(label);
            if clean != *label {
                self.warn(
                    item.span,
                    format!("the label `{label}` of {r} does not follow the formatting rules"),
                    format!(
                        "it becomes `{clean}` when the problems are accepted in the server; the \
                         config asks for {}",
                        rules.describe()
                    ),
                );
            }
            previous = Some(label);
        }
        valid
    }

    /// Warn if a text value does not follow its field's formatting rules,
    /// or a requirement field lacks the keyword.
    fn check_rules(&mut self, span: Span, name: &str, value: &str) {
        let r = self.r;
        if name == "requirement" {
            if !self.config.has_keyword(value) {
                let keyword = &self.config.requirements.keyword;
                self.warn(
                    span,
                    format!("the requirement field of {r} does not contain `{keyword}`"),
                    "the config names it as the keyword every requirement contains",
                );
            }
            return;
        }
        let text = name == "component"
            || (self.config.field_config(name)).is_some_and(|t| t.format == Format::Text);
        if !text {
            return;
        }
        let rules = self.config.rules(name);
        let clean = rules.clean(value);
        if clean != value {
            self.warn(
                span,
                format!("the `{name}` field of {r} does not follow the formatting rules"),
                format!(
                    "it becomes `{clean}` when the problems are accepted in the server; the \
                     config asks for {}",
                    rules.describe()
                ),
            );
        }
    }

    fn check_type(&mut self, span: Span, found: &str) {
        let r = self.r;
        let types = &self.config.requirements.types;
        if !types.iter().any(|kind| kind == found) {
            self.warn(
                span,
                format!("the type `{found}` of {r} is not in the configuration"),
                format!("the configured types are: {}", types.join(", ")),
            );
        }
        if found != self.kind {
            self.warn(
                span,
                format!("the type `{found}` of {r} does not match its file"),
                format!("requirements of this type are stored in {found}.yml"),
            );
        }
    }

    fn warn_empty(&mut self, name: &Node) {
        self.warn(
            name.span,
            format!("the `{}` field of {} is empty", name.as_written(), self.r),
            "optional fields are left out when they are empty",
        );
    }

    fn error(&mut self, span: Span, title: String, note: &str) {
        self.problems.push(self.doc.error(span, title, note));
    }

    fn warn(&mut self, span: Span, title: String, note: impl Into<String>) {
        self.problems.push(self.doc.warning(span, title, note));
    }
}

/// Write requirements to a file, sorted by r index, with a blank line
/// between entries and the fields in the order of `fields`. Creates the
/// folder if needed.
pub fn write_file(path: &Path, requirements: &Requirements, fields: &[String]) -> Result<()> {
    yml::write(path, to_yml(requirements, fields))
}

/// Format requirements as YAML, with a blank line between entries.
fn to_yml(requirements: &Requirements, fields: &[String]) -> serde_yaml_ng::Result<String> {
    if requirements.is_empty() {
        return Ok(String::new());
    }
    let sorted: BTreeMap<&RIndex, &Requirement> = requirements.iter().collect();
    let mut entries = Mapping::new();
    for (r, requirement) in sorted {
        let mapping = requirement
            .to_mapping(fields)
            .map_err(<serde_yaml_ng::Error as serde::ser::Error>::custom)?;
        entries.insert(Value::String(r.to_string()), Value::Mapping(mapping));
    }
    let text = serde_yaml_ng::to_string(&entries)?;
    let mut out = String::with_capacity(text.len() + requirements.len());
    for line in text.lines() {
        // Top-level keys (the r indexes) start in the first column. Empty
        // lines are part of a text; after one, adding another would change
        // the text.
        let is_key = !line.is_empty() && !line.starts_with([' ', '-']);
        if is_key && !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(n: u32) -> RIndex {
        RIndex::new(n).unwrap()
    }

    #[test]
    fn r_index_parses_valid_text() {
        assert_eq!("r00000001".parse(), Ok(r(1)));
        assert_eq!("r99999999".parse(), Ok(r(RIndex::MAX)));
    }

    #[test]
    fn r_index_rejects_invalid_text() {
        for bad in [
            "",
            "r",
            "r1",
            "r0000001",
            "r000000001",
            "R00000001",
            "x00000001",
            "r0000000a",
            "new1",
            "r+0000001",
        ] {
            assert!(bad.parse::<RIndex>().is_err(), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn r_index_always_prints_eight_digits() {
        assert_eq!(r(1).to_string(), "r00000001");
        assert_eq!(r(12345).to_string(), "r00012345");
        assert_eq!(RIndex::new(RIndex::MAX + 1), None);
    }

    #[test]
    fn r_index_round_trips_through_serde() {
        let yaml = serde_yaml_ng::to_string(&vec![r(7)]).unwrap();
        assert_eq!(yaml, "- r00000007\n");
        assert_eq!(
            serde_yaml_ng::from_str::<Vec<RIndex>>(&yaml).unwrap(),
            vec![r(7)]
        );
    }

    fn default_fields() -> Vec<String> {
        Config::default().requirements.fields
    }

    #[test]
    fn requirement_writes_fields_in_order_and_skips_empty_ones() {
        let mut req = Requirement {
            kind: "service".into(),
            requirement: "Text".into(),
            labels: BTreeSet::from(["b".to_string(), "a".to_string()]),
            ..Requirement::default()
        };
        req.set_field("title", "Title".into());
        req.set_field("description", String::new());
        let yaml = to_yml(
            &Requirements::from([(r(10), req.clone()), (r(2), req.clone())]),
            &default_fields(),
        )
        .unwrap();
        let entry =
            "  type: service\n  title: Title\n  requirement: Text\n  labels:\n  - a\n  - b\n";
        assert_eq!(yaml, format!("r00000002:\n{entry}\nr00000010:\n{entry}"));
        // Another order of fields; one the order leaves out comes last.
        req.set_field("notes", "N".into());
        let order: Vec<String> = ["labels", "requirement", "title", "type", "component"]
            .map(String::from)
            .to_vec();
        let yaml = to_yml(&Requirements::from([(r(1), req)]), &order).unwrap();
        assert_eq!(
            yaml,
            "r00000001:\n  labels:\n  - a\n  - b\n  requirement: Text\n  title: Title\n  type: service\n  notes: N\n"
        );
    }

    #[test]
    fn requirement_needs_type_and_requirement() {
        let mut req = Requirement {
            kind: "service".into(),
            requirement: "x".into(),
            ..Requirement::default()
        };
        assert_eq!(req.problem(), None);
        req.requirement = " ".into();
        assert!(req.problem().is_some());
        req.requirement = "x".into();
        req.kind.clear();
        assert!(req.problem().is_some());
    }

    #[test]
    fn requirement_leaves_out_empty_fields_when_written() {
        let mut req = Requirement {
            kind: "service".into(),
            requirement: "x".into(),
            ..Requirement::default()
        };
        let yaml = to_yml(
            &Requirements::from([(r(1), req.clone())]),
            &default_fields(),
        );
        assert_eq!(
            yaml.unwrap(),
            "r00000001:\n  type: service\n  requirement: x\n"
        );
        req.requirement.clear();
        assert!(to_yml(&Requirements::from([(r(1), req)]), &default_fields()).is_err());
    }

    #[test]
    fn an_empty_value_is_not_kept() {
        let mut req = Requirement::default();
        req.set_field("title", "T".into());
        assert_eq!(req.title(), "T");
        req.set_field("title", String::new());
        assert!(req.fields.is_empty());
        req.set_field("component", "c".into());
        assert_eq!(req.field("component"), "c");
    }
}
