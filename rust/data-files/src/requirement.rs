//! Requirements, stored in `requirements/requirements/<type>.yml`.
//!
//! Each file holds every requirement of one type, keyed by its r index:
//!
//! ```yaml
//! r00000001:
//!   type: service
//!   title: Requirements captured in human readable format.
//!   requirement: The requirements shall be captured in YAML.
//!   label:
//!   - data storage
//! ```
//!
//! Requirements do not link to one another: there are no parent, child or
//! related indexes. Projects arrange them; see [`crate::project`].
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::config::LabelsConfig;
use crate::error::Result;
use crate::index_text;
use crate::problem::Problem;
use crate::yml::{self, non_empty, Content, Document, Node, Span};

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
/// reading and when writing. The other fields are optional and are left out of
/// the file when empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Requirement {
    /// The requirement's type; also the name of the file it is stored in.
    /// Should be one of the types listed in the config, but is loaded anyway.
    #[serde(rename = "type", serialize_with = "non_empty")]
    pub kind: String,
    /// Short summary.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// What the system must do.
    #[serde(serialize_with = "non_empty")]
    pub requirement: String,
    /// Extra information.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Assumptions made when writing the requirement.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assumptions: String,
    /// The part of the system the requirement applies to.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub component: String,
    /// Labels for sorting and filtering.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub label: BTreeSet<String>,
}

impl Requirement {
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
        [
            &self.kind,
            &self.title,
            &self.requirement,
            &self.description,
            &self.assumptions,
            &self.component,
        ]
        .into_iter()
        .chain(&self.label)
    }

    /// Write each short r index in full, such as `r12` as `r00000012`, in
    /// every field but the requirement, which cannot name a requirement, and
    /// in the labels.
    pub fn expand_indexes(&mut self) {
        for field in [
            &mut self.title,
            &mut self.description,
            &mut self.assumptions,
            &mut self.component,
        ] {
            *field = index_text::expand(field, false);
        }
        self.label = (self.label.iter())
            .map(|label| index_text::expand(label, false))
            .collect();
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
pub fn load_all(dir: &Path, types: &[String], problems: &mut Vec<Problem>) -> Requirements {
    load_all_with_rules(dir, types, &LabelsConfig::default(), problems)
}

/// Like [`load_all`], also warning about each label that does not follow
/// `labels`, the label rules of the config. Such a label is loaded as it is.
pub fn load_all_with_rules(
    dir: &Path,
    types: &[String],
    labels: &LabelsConfig,
    problems: &mut Vec<Problem>,
) -> Requirements {
    let mut kinds = types.to_vec();
    let names = yml::file_names(dir, problems);
    kinds.extend(names.into_iter().filter(|name| !types.contains(name)));

    let mut loaded = Loaded {
        labels: labels.clone(),
        ..Loaded::default()
    };
    for kind in &kinds {
        loaded.read_file(&file_path(dir, kind), kind, types, problems);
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
    let mut loaded = Loaded::default();
    loaded.read_file(path, kind, types, problems);
    loaded.requirements
}

/// The requirements loaded so far, and where each was found.
#[derive(Default)]
struct Loaded {
    requirements: Requirements,
    /// The place of each requirement, as a link.
    places: HashMap<RIndex, String>,
    /// The label rules of the config.
    labels: LabelsConfig,
    /// The r indexes named in the requirements, each with the warning to give
    /// if it is not loaded.
    references: Vec<(RIndex, Problem)>,
}

impl Loaded {
    fn read_file(
        &mut self,
        path: &Path,
        kind: &str,
        types: &[String],
        problems: &mut Vec<Problem>,
    ) {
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
                types,
                labels: &self.labels,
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

const FIELDS_NOTE: &str = "the entry is skipped; a requirement can have the fields type, title, \
    requirement, description, assumptions, component and label";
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
    /// The types in the config.
    types: &'a [String],
    /// The label rules of the config.
    labels: &'a LabelsConfig,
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
                self.error(value.span, format!("{r} has no fields"), FIELDS_NOTE);
                return None;
            }
        };

        let mut requirement = Requirement::default();
        let mut valid = true;
        let mut found = HashSet::new();
        for (name_node, value) in fields {
            let name = name_node.as_written();
            if !found.insert(name) {
                self.warn(
                    name_node.span,
                    format!("{r} has more than one `{name}` field"),
                    "this field is dropped and the first one is used; each field can be given once",
                );
                continue;
            }
            let (field, required) = match name {
                "type" => (&mut requirement.kind, true),
                "title" => (&mut requirement.title, false),
                "requirement" => (&mut requirement.requirement, true),
                "description" => (&mut requirement.description, false),
                "assumptions" => (&mut requirement.assumptions, false),
                "component" => (&mut requirement.component, false),
                "label" => {
                    valid &= self.read_labels(name_node, value, &mut requirement.label);
                    continue;
                }
                _ => {
                    let title = format!("{r} has an unknown field `{name}`");
                    self.error(name_node.span, title, FIELDS_NOTE);
                    valid = false;
                    continue;
                }
            };
            valid &= self.read_text(name_node, value, field, required);
            if name == "type" && !requirement.kind.is_empty() {
                self.check_type(value.span, &requirement.kind);
            }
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
            self.check_indexes(fields);
        }
        valid.then_some(requirement)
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
                    format!("the `label` field of {r} is not a list"),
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
            let clean = self.labels.clean(label);
            if clean != *label {
                self.warn(
                    item.span,
                    format!("the label `{label}` of {r} does not follow the label rules"),
                    format!(
                        "it becomes `{clean}` when the problems are accepted in the server; the \
                         [labels] section of the config asks for {}",
                        self.rules()
                    ),
                );
            }
            previous = Some(label);
        }
        valid
    }

    /// The label rules that are on, in words.
    fn rules(&self) -> &'static str {
        match (self.labels.lower_case, self.labels.dash_only) {
            (true, true) => "lower case, and only letters, digits, spaces and dashes",
            (true, false) => "lower case",
            _ => "only letters, digits, spaces and dashes",
        }
    }

    fn check_type(&mut self, span: Span, found: &str) {
        let r = self.r;
        if !self.types.iter().any(|kind| kind == found) {
            self.warn(
                span,
                format!("the type `{found}` of {r} is not in the configuration"),
                format!("the configured types are: {}", self.types.join(", ")),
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
/// between entries. Creates the folder if needed.
pub fn write_file(path: &Path, requirements: &Requirements) -> Result<()> {
    yml::write(path, to_yml(requirements))
}

/// Format requirements as YAML, with a blank line between entries.
fn to_yml(requirements: &Requirements) -> serde_yaml_ng::Result<String> {
    if requirements.is_empty() {
        return Ok(String::new());
    }
    let sorted: BTreeMap<&RIndex, &Requirement> = requirements.iter().collect();
    let text = serde_yaml_ng::to_string(&sorted)?;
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

    #[test]
    fn requirement_writes_fields_in_order_and_skips_empty_ones() {
        let req = Requirement {
            kind: "service".into(),
            title: "Title".into(),
            requirement: "Text".into(),
            description: String::new(),
            assumptions: String::new(),
            component: String::new(),
            label: BTreeSet::from(["b".to_string(), "a".to_string()]),
        };
        let yaml = to_yml(&Requirements::from([(r(10), req.clone()), (r(2), req)])).unwrap();
        let entry =
            "  type: service\n  title: Title\n  requirement: Text\n  label:\n  - a\n  - b\n";
        assert_eq!(yaml, format!("r00000002:\n{entry}\nr00000010:\n{entry}"));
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
        let req = Requirement {
            kind: "service".into(),
            requirement: "x".into(),
            ..Requirement::default()
        };
        assert_eq!(
            serde_yaml_ng::to_string(&req).unwrap(),
            "type: service\nrequirement: x\n"
        );
    }
}
