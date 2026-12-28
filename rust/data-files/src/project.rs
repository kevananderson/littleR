//! Projects, stored in `requirements/projects/<p index>.yml`.
//!
//! Each file holds one project, such as `p000001.yml`:
//!
//! ```yaml
//! config:
//!   name: littleR
//!   owner: Kevan
//!
//! organization:
//! - r00000001
//! - r00000006:
//!   - r00000005
//!   - r00000007
//! ```
//!
//! `config` holds the project's name and its values of the other project
//! fields of the config, in their order. `organization` arranges
//! requirements in a tree. Requirements at the same
//! level are siblings, and those listed below another are its children. A
//! requirement can be in many projects, but only once in each.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::config::{Config, Format, Owner, PROJECT_NAME};
use crate::error::Result;
use crate::index_text;
use crate::problem::{Problem, Severity};
use crate::requirement::{InvalidRIndex, RIndex, Requirements};
use crate::yml::{self, non_empty, Content, Document, Node as YmlNode, Span};

/// Projects keyed by p index.
pub type Projects = HashMap<PIndex, Project>;

/// A project's index: `p` followed by exactly 6 digits, e.g. `p000001`.
///
/// Always written in that form, whatever number it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PIndex(u32);

impl PIndex {
    /// The largest number that fits in 6 digits.
    pub const MAX: u32 = 999_999;

    /// Create an index from its number. `None` if it does not fit in 6 digits.
    pub fn new(number: u32) -> Option<Self> {
        (number <= Self::MAX).then_some(Self(number))
    }

    /// The index's number, e.g. 1 for `p000001`.
    pub fn number(self) -> u32 {
        self.0
    }
}

impl fmt::Display for PIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "p{:06}", self.0)
    }
}

/// The text is not `p` followed by exactly 6 digits.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid p index {0:?}: expected `p` followed by 6 digits, e.g. p000001")]
pub struct InvalidPIndex(pub String);

impl FromStr for PIndex {
    type Err = InvalidPIndex;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let digits = s
            .strip_prefix('p')
            .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| InvalidPIndex(s.to_string()))?;
        Ok(Self(digits.parse().expect("6 digits fit in u32")))
    }
}

impl Serialize for PIndex {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for PIndex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// One project. Its p index is the name of its file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Project {
    /// Parameters specific to the project.
    pub config: ProjectConfig,
    /// The top-level requirements, in file order.
    pub organization: Vec<Node>,
}

impl Project {
    /// The r index of every requirement in the project, in outline order.
    pub fn indexes(&self) -> Vec<RIndex> {
        fn add(nodes: &[Node], found: &mut Vec<RIndex>) {
            for node in nodes {
                found.push(node.r);
                add(&node.children, found);
            }
        }
        let mut found = Vec::new();
        add(&self.organization, &mut found);
        found
    }

    /// Write each short r or p index in the project's fields in full, such as
    /// `p12` as `p000012`.
    pub fn expand_indexes(&mut self) {
        self.config.name = index_text::expand(&self.config.name, true);
        for value in self.config.fields.values_mut() {
            *value = index_text::expand(value, true);
        }
    }

    /// The text of each of the project's fields, with its name.
    fn fields(&self) -> Vec<(&str, &String)> {
        std::iter::once((PROJECT_NAME, &self.config.name))
            .chain(
                self.config
                    .fields
                    .iter()
                    .map(|(name, value)| (name.as_str(), value)),
            )
            .collect()
    }

    /// Why the project is not valid, if it is not: its name is empty, or its
    /// organization lists a requirement not in `requirements`, or one twice.
    pub fn problem(&self, requirements: &Requirements) -> Option<String> {
        if self.config.name.trim().is_empty() {
            return Some("The project needs a name.".into());
        }
        let mut seen = HashSet::new();
        for r in self.indexes() {
            if !requirements.contains_key(&r) {
                return Some(format!("Requirement {r} does not exist."));
            }
            if !seen.insert(r) {
                return Some(format!("{r} is already in this project."));
            }
        }
        None
    }

    /// Move requirement `r`, with everything below it, to `place`.
    ///
    /// Refused if `r` or the requirement `place` names is not in the project,
    /// or if `place` is in the branch being moved.
    pub fn move_to(&mut self, r: RIndex, place: Place) -> std::result::Result<(), String> {
        let Some((list, i)) = position_mut(&mut self.organization, r) else {
            return Err(not_in(r));
        };
        let branch = &list[i];
        if let Place::Before(target) | Place::Under(target) = place {
            if target == r || branch_contains(&branch.children, target) {
                return Err(format!("{r} cannot be moved into its own branch."));
            }
            if position_mut(&mut self.organization, target).is_none() {
                return Err(not_in(target));
            }
        }
        let (list, i) = position_mut(&mut self.organization, r).expect("found above");
        let node = list.remove(i);
        match place {
            Place::End => self.organization.push(node),
            Place::Before(target) => {
                let (list, i) = position_mut(&mut self.organization, target).expect("found above");
                list.insert(i, node);
            }
            Place::Under(target) => {
                let (list, i) = position_mut(&mut self.organization, target).expect("found above");
                list[i].children.push(node);
            }
        }
        Ok(())
    }

    /// Take requirement `r` out of the project. The requirements directly
    /// below it take its place, in order.
    ///
    /// Refused if `r` is not in the project.
    pub fn remove(&mut self, r: RIndex) -> std::result::Result<(), String> {
        let (list, i) = position_mut(&mut self.organization, r).ok_or_else(|| not_in(r))?;
        let node = list.remove(i);
        list.splice(i..i, node.children);
        Ok(())
    }
}

/// Where a requirement is put in a project's organization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Just before this requirement, at its level.
    Before(RIndex),
    /// Last of the requirements directly below this one.
    Under(RIndex),
    /// Last at the top level.
    End,
}

fn not_in(r: RIndex) -> String {
    format!("{r} is not in this project.")
}

/// The list that holds requirement `r`, somewhere in `nodes`, and its place
/// in that list.
fn position_mut(nodes: &mut Vec<Node>, r: RIndex) -> Option<(&mut Vec<Node>, usize)> {
    if let Some(i) = nodes.iter().position(|node| node.r == r) {
        return Some((nodes, i));
    }
    (nodes.iter_mut()).find_map(|node| position_mut(&mut node.children, r))
}

/// Whether requirement `r` is anywhere in `nodes` or below them.
fn branch_contains(nodes: &[Node], r: RIndex) -> bool {
    (nodes.iter()).any(|node| node.r == r || branch_contains(&node.children, r))
}

/// The `config` section of a project file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ProjectConfig {
    /// The project's name. Required, and must not be empty.
    #[serde(serialize_with = "non_empty")]
    pub name: String,
    /// The values of the other project fields, by name. Empty values are not
    /// kept.
    #[serde(flatten)]
    pub fields: BTreeMap<String, String>,
}

/// A requirement's place in a project's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub r: RIndex,
    /// The requirements directly below this one, in file order.
    pub children: Vec<Node>,
}

impl Serialize for Node {
    /// Written as `r00000001`, or `r00000001: [children]` if it has any.
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        if self.children.is_empty() {
            self.r.serialize(serializer)
        } else {
            serializer.collect_map([(self.r, &self.children)])
        }
    }
}

/// Load the project from every `.yml` file in `dir`.
///
/// A file whose name is not a p index is an error and is skipped, as is a
/// file that [`read_file`] cannot read. An r or p index named in a project's
/// fields that does not exist is a warning.
pub fn load_all(
    dir: &Path,
    config: &Config,
    requirements: &Requirements,
    problems: &mut Vec<Problem>,
) -> Projects {
    let mut projects = Projects::new();
    let mut paths = Vec::new();
    for name in yml::file_names(dir, problems) {
        let path = yml::file_path(dir, &name);
        match name.parse::<PIndex>() {
            Ok(p) => {
                let project = read_file(&path, config, requirements, problems);
                if project.is_some() {
                    paths.push((p, path));
                }
                projects.extend(project.map(|project| (p, project)));
            }
            Err(InvalidPIndex(name)) => problems.push(Problem {
                severity: Severity::Error,
                title: format!("invalid p index `{name}`"),
                note: "the file is skipped; a project file is named `p` followed by 6 digits, such as p000001.yml"
                    .into(),
                path,
                location: None,
            }),
        }
    }
    // Only now is it known which projects exist.
    for (p, path) in paths {
        for (field, text) in projects[&p].fields() {
            let missing = (index_text::r_indexes(text).into_iter())
                .filter(|r| !requirements.contains_key(r))
                .map(|r| r.to_string());
            let missing_p = (index_text::p_indexes(text).into_iter())
                .filter(|named| !projects.contains_key(named))
                .map(|named| named.to_string());
            for named in missing.chain(missing_p) {
                problems.push(Problem {
                    severity: Severity::Warning,
                    title: format!("the `{field}` of {p} names {named}, which does not exist"),
                    note: "check the index".into(),
                    path: path.clone(),
                    location: None,
                });
            }
        }
    }
    projects
}

const SECTIONS_NOTE: &str =
    "the file is skipped; a project file has a `config` section and an `organization` section";
const NAME_NOTE: &str =
    "the file is skipped; the `config` section needs the project's `name`, which must not be empty";

/// Read one project file. `None` if it cannot be read or is invalid.
///
/// Problems are added to `problems`. An item in the tree is an error and is
/// dropped if it is not a valid r index, is not in `requirements`, or is
/// already in the project. The items below a dropped item take its place.
///
/// A parameter of the config section that is not one of the project fields
/// of `config` is an error. A required field without a value, or a value
/// of a select field that is not one of its options, is a warning. A
/// repeated section or parameter is a warning; the first one is used.
pub fn read_file(
    path: &Path,
    config: &Config,
    requirements: &Requirements,
    problems: &mut Vec<Problem>,
) -> Option<Project> {
    let doc = Document::read(path, problems)?;
    let no_sections = Vec::new();
    let sections = match &doc.root.content {
        Content::Null => &no_sections,
        Content::Map(sections) => sections,
        _ => {
            let title = "expected the sections of a project";
            problems.push(doc.error(doc.root.span, title.into(), SECTIONS_NOTE));
            return None;
        }
    };

    let mut project_config = None;
    let mut organization = Vec::new();
    let mut valid = true;
    let mut found = HashSet::new();
    for (key, value) in sections {
        let name = key.as_written();
        if !found.insert(name) {
            problems.push(doc.warning(
                key.span,
                format!("more than one `{name}` section"),
                "this section is dropped and the first one is used; each section can be given once",
            ));
            continue;
        }
        match (name, &value.content) {
            ("config", _) => project_config = read_config(&doc, key, value, config, problems),
            ("organization", Content::Null) => {}
            ("organization", Content::List(items)) => {
                let mut tree = TreeReader {
                    doc: &doc,
                    requirements,
                    seen: HashMap::new(),
                    problems,
                };
                organization = tree.read_items(items);
            }
            ("organization", _) => {
                problems.push(doc.error(
                    value.span,
                    "the `organization` section is not a list".into(),
                    "the file is skipped; write each r index on its own line, starting with `- `",
                ));
                valid = false;
            }
            _ => {
                problems.push(doc.error(
                    key.span,
                    format!("unknown section `{name}`"),
                    SECTIONS_NOTE,
                ));
                valid = false;
            }
        }
    }
    if !found.contains("config") {
        problems.push(doc.error(
            Span::FILE_START,
            "no `config` section".into(),
            SECTIONS_NOTE,
        ));
    }
    let config = project_config.filter(|_| valid)?;
    Some(Project {
        config,
        organization,
    })
}

/// Read the config section: the name and the values of the other project
/// fields. `None` if it is invalid.
fn read_config(
    doc: &Document,
    section: &YmlNode,
    value: &YmlNode,
    config: &Config,
    problems: &mut Vec<Problem>,
) -> Option<ProjectConfig> {
    let no_parameters = Vec::new();
    let parameters = match &value.content {
        Content::Null => &no_parameters,
        Content::Map(parameters) => parameters,
        _ => {
            let title = "the `config` section has no parameters";
            problems.push(doc.error(value.span, title.into(), NAME_NOTE));
            return None;
        }
    };
    let mut name = None;
    let mut fields = BTreeMap::new();
    let mut found = HashSet::new();
    let mut valid = true;
    for (key, value) in parameters {
        let written = key.as_written();
        if !found.insert(written) {
            problems.push(doc.warning(
                key.span,
                format!("more than one `{written}` parameter"),
                "this one is dropped and the first one is used; each parameter can be given once",
            ));
            continue;
        }
        if written == PROJECT_NAME {
            match &value.content {
                Content::Text(text) if !text.trim().is_empty() => name = Some(text.clone()),
                Content::Text(_) | Content::Null => {
                    problems.push(doc.error(
                        key.span,
                        "the project's name is empty".into(),
                        NAME_NOTE,
                    ));
                }
                _ => problems.push(doc.error(
                    value.span,
                    "the project's name is not text".into(),
                    "the file is skipped; put quotes around the name to use it as text",
                )),
            }
            continue;
        }
        let Some(table) = config.table(Owner::Projects, written) else {
            let listed = config.fields_of(Owner::Projects).join(", ");
            problems.push(doc.error(
                key.span,
                format!("unknown project field `{written}`"),
                format!("the file is skipped; the configured project fields are {listed}"),
            ));
            valid = false;
            continue;
        };
        match &value.content {
            Content::Text(text) if !text.trim().is_empty() => {
                if table.format == Format::Select && !table.options.contains(text) {
                    problems.push(doc.warning(
                        value.span,
                        format!("the project's `{written}` is `{text}`, which is not one of its options"),
                        format!("the options are: {}", table.options.join(", ")),
                    ));
                }
                fields.insert(written.to_string(), text.clone());
            }
            Content::Text(_) | Content::Null => problems.push(doc.warning(
                key.span,
                format!("the project's `{written}` is empty"),
                "fields are left out when they are empty",
            )),
            _ => {
                problems.push(doc.error(
                    value.span,
                    format!("the project's `{written}` is not text"),
                    "the file is skipped; put quotes around a number, `true` or `false` to use it as text",
                ));
                valid = false;
            }
        }
    }
    if !found.contains(PROJECT_NAME) {
        problems.push(doc.error(section.span, "the project has no name".into(), NAME_NOTE));
    }
    let name = name.filter(|_| valid)?;
    for field in config.named_fields_of(Owner::Projects) {
        if config.is_required_of(Owner::Projects, field) && !fields.contains_key(field) {
            problems.push(doc.warning(
                section.span,
                format!("the project has no value in the required field `{field}`"),
                "the configuration requires it; the server asks for it when the project is edited",
            ));
        }
    }
    Some(ProjectConfig { name, fields })
}

/// The file of the project `p` in the folder `dir`.
pub fn file_path(dir: &Path, p: PIndex) -> PathBuf {
    yml::file_path(dir, &p.to_string())
}

/// Write a project to a file, its values in the order of `fields`. Creates
/// the folder if needed.
pub fn write_file(path: &Path, project: &Project, fields: &[String]) -> Result<()> {
    yml::write(path, to_yml(project, fields))
}

/// Format a project as YAML, with a blank line between the sections: its
/// name, then its values in the order of `fields`, then any others.
fn to_yml(project: &Project, fields: &[String]) -> serde_yaml_ng::Result<String> {
    use serde_yaml_ng::{Mapping, Value};
    if project.config.name.trim().is_empty() {
        return Err(serde::ser::Error::custom("a required field is empty"));
    }
    let values = &project.config.fields;
    let mut config = Mapping::new();
    config.insert(PROJECT_NAME.into(), project.config.name.clone().into());
    let listed = (fields.iter()).filter(|name| values.contains_key(*name));
    let others = (values.keys()).filter(|name| !fields.contains(name));
    for name in listed.chain(others) {
        config.insert(name.clone().into(), values[name].clone().into());
    }
    let mut top = Mapping::new();
    top.insert("config".into(), Value::Mapping(config));
    top.insert(
        "organization".into(),
        serde_yaml_ng::to_value(&project.organization)?,
    );
    let text = serde_yaml_ng::to_string(&top)?;
    Ok(text.replacen("\norganization:", "\n\norganization:", 1))
}

/// Builds a project's tree, dropping items that are not allowed.
struct TreeReader<'a> {
    doc: &'a Document,
    requirements: &'a Requirements,
    /// The requirements in the tree so far, and where each is listed.
    seen: HashMap<RIndex, Span>,
    problems: &'a mut Vec<Problem>,
}

impl TreeReader<'_> {
    /// Read the items of one list.
    fn read_items(&mut self, items: &[YmlNode]) -> Vec<Node> {
        let mut nodes = Vec::new();
        for item in items {
            match &item.content {
                // `- r00000001:` with children listed below it.
                Content::Map(entries) => {
                    for (key, children) in entries {
                        nodes.extend(self.read_item(key, Some(children)));
                    }
                }
                _ => nodes.extend(self.read_item(item, None)),
            }
        }
        nodes
    }

    /// Read one item: its node or, if it is dropped, the nodes below it.
    fn read_item(&mut self, key: &YmlNode, children: Option<&YmlNode>) -> Vec<Node> {
        // Check the item before its children, so the first mention is kept.
        let r = self.check(key);
        let children = match children.map(|node| (node.span, &node.content)) {
            None | Some((_, Content::Null)) => Vec::new(),
            Some((_, Content::List(items))) => self.read_items(items),
            Some((span, _)) => {
                self.error(
                    span,
                    "expected a list of r indexes".into(),
                    "this is dropped; write each child on its own line, starting with `- `",
                );
                Vec::new()
            }
        };
        match r {
            Some(r) => vec![Node { r, children }],
            None => children,
        }
    }

    /// The item's r index, or `None` if the item must be dropped.
    fn check(&mut self, key: &YmlNode) -> Option<RIndex> {
        let r: RIndex = match key.as_written().parse() {
            Ok(r) => r,
            Err(InvalidRIndex(text)) => {
                // `- r00000001` without a colon, followed by its children, is
                // read as one text.
                let note = if text.contains(" - ") {
                    "these are dropped; an item with others below it must end in a colon, such as `- r00000001:`"
                } else {
                    "the item is dropped; an r index is `r` followed by 8 digits, such as r00000001"
                };
                self.error(key.span, format!("invalid r index `{text}`"), note);
                return None;
            }
        };
        if !self.requirements.contains_key(&r) {
            self.error(
                key.span,
                format!("requirement {r} does not exist"),
                "the item is dropped and those below it move up; the requirement is not in any \
                 requirement file, or was skipped because of an error",
            );
            return None;
        }
        if let Some(first) = self.seen.get(&r) {
            let note = format!(
                "the item is dropped and those below it move up; {r} is first listed at {}",
                self.doc.link(*first)
            );
            self.error(key.span, format!("{r} is already in this project"), note);
            return None;
        }
        self.seen.insert(r, key.span);
        Some(r)
    }

    fn error(&mut self, span: Span, title: String, note: impl Into<String>) {
        self.problems.push(self.doc.error(span, title, note));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(number: u32, children: Vec<Node>) -> Node {
        Node {
            r: RIndex::new(number).unwrap(),
            children,
        }
    }

    #[test]
    fn p_index_parses_and_prints_six_digits() {
        assert_eq!("p000001".parse(), Ok(PIndex(1)));
        assert_eq!(PIndex(1).to_string(), "p000001");
        assert_eq!(PIndex::new(PIndex::MAX).unwrap().to_string(), "p999999");
        assert_eq!(PIndex::new(PIndex::MAX + 1), None);
    }

    #[test]
    fn p_index_rejects_invalid_text() {
        for bad in [
            "", "p", "p1", "p00001", "p0000001", "P000001", "r000001", "p00000a", "p+00001",
        ] {
            assert!(bad.parse::<PIndex>().is_err(), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn project_writes_sections_and_nested_lists() {
        let project = Project {
            config: ProjectConfig {
                name: "Test".into(),
                ..Default::default()
            },
            organization: vec![
                node(1, vec![]),
                node(6, vec![node(5, vec![node(7, vec![])])]),
            ],
        };
        let expected = "\
config:
  name: Test

organization:
- r00000001
- r00000006:
  - r00000005:
    - r00000007
";
        assert_eq!(to_yml(&project, &[]).unwrap(), expected);
    }

    /// A project holding 1 > (2, 3 > 4), then 5.
    fn tree() -> Project {
        Project {
            config: ProjectConfig {
                name: "Test".into(),
                ..Default::default()
            },
            organization: vec![
                node(1, vec![node(2, vec![]), node(3, vec![node(4, vec![])])]),
                node(5, vec![]),
            ],
        }
    }

    fn r(n: u32) -> RIndex {
        RIndex::new(n).unwrap()
    }

    #[test]
    fn a_requirement_moves_with_its_branch() {
        let mut project = tree();
        project.move_to(r(3), Place::Before(r(1))).unwrap();
        assert_eq!(project.organization[0], node(3, vec![node(4, vec![])]));
        assert_eq!(project.organization[1], node(1, vec![node(2, vec![])]));

        let mut project = tree();
        project.move_to(r(1), Place::Under(r(5))).unwrap();
        assert_eq!(
            project.organization,
            [node(5, vec![tree().organization[0].clone()])]
        );

        let mut project = tree();
        project.move_to(r(2), Place::End).unwrap();
        assert_eq!(project.indexes(), [r(1), r(3), r(4), r(5), r(2)]);
        assert_eq!(project.organization[2], node(2, vec![]));

        // Under a requirement means last below it.
        let mut project = tree();
        project.move_to(r(5), Place::Under(r(1))).unwrap();
        assert_eq!(project.indexes(), [r(1), r(2), r(3), r(4), r(5)]);
        assert_eq!(project.organization[0].children[2], node(5, vec![]));
    }

    #[test]
    fn a_requirement_cannot_move_into_its_own_branch() {
        let mut project = tree();
        for place in [
            Place::Before(r(1)),
            Place::Under(r(1)),
            Place::Under(r(4)),
            Place::Before(r(2)),
        ] {
            let err = project.move_to(r(1), place).unwrap_err();
            assert_eq!(err, "r00000001 cannot be moved into its own branch.");
        }
        assert_eq!(
            project.move_to(r(9), Place::End).unwrap_err(),
            "r00000009 is not in this project."
        );
        assert_eq!(
            project.move_to(r(2), Place::Under(r(9))).unwrap_err(),
            "r00000009 is not in this project."
        );
        assert_eq!(project, tree());
    }

    #[test]
    fn a_removed_requirement_leaves_its_children_in_its_place() {
        let mut project = tree();
        project.remove(r(1)).unwrap();
        assert_eq!(
            project.organization,
            [
                node(2, vec![]),
                node(3, vec![node(4, vec![])]),
                node(5, vec![])
            ]
        );
        project.remove(r(4)).unwrap();
        assert_eq!(project.organization[1], node(3, vec![]));
        assert_eq!(
            project.remove(r(4)).unwrap_err(),
            "r00000004 is not in this project."
        );
    }
}
