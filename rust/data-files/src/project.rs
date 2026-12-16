//! Projects, stored in `requirements/projects/<p index>.yml`.
//!
//! Each file holds one project, such as `p000001.yml`:
//!
//! ```yaml
//! config:
//!   name: littleR
//!
//! organization:
//! - r00000001
//! - r00000006:
//!   - r00000005
//!   - r00000007
//! ```
//!
//! `organization` arranges requirements in a tree. Requirements at the same
//! level are siblings, and those listed below another are its children. A
//! requirement can be in many projects, but only once in each.
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize, Serializer};
use serde_yaml_ng::{Mapping, Value};

use crate::error::Result;
use crate::requirement::{RIndex, Requirements};
use crate::yml::{self, non_empty};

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

/// One project. Its p index is the name of its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    /// Parameters specific to the project.
    pub config: ProjectConfig,
    /// The top-level requirements, in file order.
    pub organization: Vec<Node>,
}

/// The `config` section of a project file.
///
/// Unknown parameters in the file are ignored, with a warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectConfig {
    /// The project's name. Required, and must not be empty.
    #[serde(with = "non_empty")]
    pub name: String,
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

/// A project file before its tree is checked, so that one bad item does not
/// lose the whole project.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    config: ConfigSection,
    #[serde(default)]
    organization: Option<Vec<Value>>,
}

/// The `config` section with any parameters [`ProjectConfig`] does not know.
#[derive(Deserialize)]
struct ConfigSection {
    #[serde(flatten)]
    known: ProjectConfig,
    #[serde(flatten)]
    unknown: Mapping,
}

/// Load the project from every `.yml` file in `dir`.
///
/// A file whose name is not a p index is logged as an error and skipped, as
/// is a file that [`read_file`] cannot read.
pub fn load_all(dir: &Path, requirements: &Requirements) -> Projects {
    let mut projects = Projects::new();
    for name in yml::file_names(dir) {
        let path = yml::file_path(dir, &name);
        match name.parse::<PIndex>() {
            Ok(p) => projects.extend(read_file(&path, requirements).map(|project| (p, project))),
            Err(e) => log::error!("{}: {e}; skipping file", path.display()),
        }
    }
    projects
}

/// Read one project file. `None` if it cannot be read or decoded, which is
/// logged.
///
/// An item in the tree is logged as an error and dropped if it is not a valid
/// r index, is not in `requirements`, or is already in the project. The items
/// below a dropped item take its place.
///
/// Unknown parameters in the config section are logged as a warning and
/// ignored.
pub fn read_file(path: &Path, requirements: &Requirements) -> Option<Project> {
    let file: ProjectFile = yml::read(path)?;
    for key in file.config.unknown.keys() {
        let key = key.as_str().map_or_else(|| format!("{key:?}"), String::from);
        log::warn!("{}: unknown config parameter {key:?}; ignoring it", path.display());
    }
    let mut tree = TreeReader {
        path,
        requirements,
        seen: HashSet::new(),
    };
    Some(Project {
        config: file.config.known,
        organization: tree.read_items(file.organization.unwrap_or_default()),
    })
}

/// Write a project to a file. Creates the folder if needed.
pub fn write_file(path: &Path, project: &Project) -> Result<()> {
    yml::write(path, to_yml(project))
}

/// Format a project as YAML, with a blank line between the sections.
fn to_yml(project: &Project) -> serde_yaml_ng::Result<String> {
    let text = serde_yaml_ng::to_string(project)?;
    Ok(text.replacen("\norganization:", "\n\norganization:", 1))
}

/// Builds a project's tree, dropping items that are not allowed.
struct TreeReader<'a> {
    path: &'a Path,
    requirements: &'a Requirements,
    seen: HashSet<RIndex>,
}

impl TreeReader<'_> {
    /// Read the items of one list.
    fn read_items(&mut self, items: Vec<Value>) -> Vec<Node> {
        let mut nodes = Vec::new();
        for item in items {
            match item {
                // `- r00000001:` with children listed below it.
                Value::Mapping(entries) => {
                    for (key, children) in entries {
                        nodes.extend(self.read_item(key, children));
                    }
                }
                key => nodes.extend(self.read_item(key, Value::Null)),
            }
        }
        nodes
    }

    /// Read one item: its node or, if it is dropped, the nodes below it.
    fn read_item(&mut self, key: Value, children: Value) -> Vec<Node> {
        // Check the item before its children, so the first mention is kept.
        let r = self.check(key);
        let children = match children {
            Value::Null => Vec::new(),
            Value::Sequence(items) => self.read_items(items),
            other => {
                self.log_dropped(format_args!("expected a list of r indexes, found {other:?}"));
                Vec::new()
            }
        };
        match r {
            Some(r) => vec![Node { r, children }],
            None => children,
        }
    }

    /// The item's r index, or `None` if the item must be dropped.
    fn check(&mut self, key: Value) -> Option<RIndex> {
        let text = match key {
            Value::String(text) => text,
            other => format!("{other:?}"),
        };
        let r: RIndex = match text.parse() {
            Ok(r) => r,
            Err(e) => {
                self.log_dropped(format_args!("{e}"));
                return None;
            }
        };
        if !self.requirements.contains_key(&r) {
            self.log_dropped(format_args!("requirement {r} does not exist"));
            return None;
        }
        if !self.seen.insert(r) {
            self.log_dropped(format_args!("{r} is already in this project"));
            return None;
        }
        Some(r)
    }

    fn log_dropped(&self, reason: fmt::Arguments<'_>) {
        log::error!("{}: {reason}; dropping item", self.path.display());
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
        for bad in ["", "p", "p1", "p00001", "p0000001", "P000001", "r000001", "p00000a", "p+00001"] {
            assert!(bad.parse::<PIndex>().is_err(), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn project_writes_sections_and_nested_lists() {
        let project = Project {
            config: ProjectConfig { name: "Test".into() },
            organization: vec![node(1, vec![]), node(6, vec![node(5, vec![node(7, vec![])])])],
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
        assert_eq!(to_yml(&project).unwrap(), expected);
    }

    #[test]
    fn config_needs_a_name() {
        for bad in ["{}", "name: ''"] {
            assert!(serde_yaml_ng::from_str::<ProjectConfig>(bad).is_err(), "{bad:?}");
        }
    }
}
