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
//! related indexes.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_yaml_ng::{Mapping, Value};

use crate::error::{Error, Result};

/// File extension of requirement files.
pub const FILE_EXTENSION: &str = "yml";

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// The requirement's type; also the name of the file it is stored in.
    /// Must be one of the types listed in the config.
    #[serde(rename = "type")]
    pub kind: String,
    /// Short summary.
    #[serde(default)]
    pub title: String,
    /// What the system must do.
    #[serde(default)]
    pub requirement: String,
    /// Extra information.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Assumptions made when writing the requirement.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assumptions: String,
    /// The part of the system the requirement applies to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub component: String,
    /// Labels for sorting and filtering.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub label: BTreeSet<String>,
}

/// Path of the file that holds requirements of type `kind`.
pub fn file_path(dir: &Path, kind: &str) -> PathBuf {
    dir.join(format!("{kind}.{FILE_EXTENSION}"))
}

/// Load the requirements of every type in `types` from `dir`.
///
/// Problems are logged and the affected file or entry is skipped:
/// - a type's file is missing: warning;
/// - a file cannot be read or is not valid YAML: error, file skipped;
/// - an entry has an invalid r index, bad fields, a type not in `types`,
///   a type that does not match its file, or an r index already loaded
///   from another file: error, entry skipped.
pub fn load_all(dir: &Path, types: &[String]) -> Requirements {
    let mut all = Requirements::new();
    for kind in types {
        for (r, req) in read_file(&file_path(dir, kind), kind, types) {
            if all.contains_key(&r) {
                log::error!("{r} in {kind}.{FILE_EXTENSION} is already defined in another file; skipping");
                continue;
            }
            all.insert(r, req);
        }
    }
    all
}

/// Read one requirement file. `kind` is the type the file holds; `types`
/// are all allowed types. Problems are logged as described in [`load_all`].
pub fn read_file(path: &Path, kind: &str, types: &[String]) -> Requirements {
    let shown = path.display();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            log::warn!("requirement file {shown} not found");
            return Requirements::new();
        }
        Err(e) => {
            log::error!("cannot read requirement file {shown}: {e}");
            return Requirements::new();
        }
    };

    // Parse loosely first, so one bad entry does not lose the whole file.
    let entries: Mapping = match serde_yaml_ng::from_str::<Option<Mapping>>(&text) {
        Ok(Some(entries)) => entries,
        Ok(None) => return Requirements::new(), // empty file
        Err(e) => {
            log::error!("cannot decode requirement file {shown}: {e}");
            return Requirements::new();
        }
    };

    let mut requirements = Requirements::new();
    for (key, value) in entries {
        let key = match key {
            Value::String(key) => key,
            other => format!("{other:?}"),
        };
        let r: RIndex = match key.parse() {
            Ok(r) => r,
            Err(e) => {
                log::error!("{shown}: {e}; skipping entry");
                continue;
            }
        };
        let req: Requirement = match serde_yaml_ng::from_value(value) {
            Ok(req) => req,
            Err(e) => {
                log::error!("{shown}: {r}: {e}; skipping entry");
                continue;
            }
        };
        if !types.contains(&req.kind) {
            log::error!("{shown}: {r}: type {:?} is not in the config; skipping entry", req.kind);
            continue;
        }
        if req.kind != kind {
            log::error!("{shown}: {r}: type {:?} does not match the file; skipping entry", req.kind);
            continue;
        }
        requirements.insert(r, req);
    }
    requirements
}

/// Write requirements to a file, sorted by r index, with a blank line
/// between entries. Creates the folder if needed.
pub fn write_file(path: &Path, requirements: &Requirements) -> Result<()> {
    let io_error = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    let text = to_yml(requirements).map_err(|source| Error::Yaml {
        path: path.to_path_buf(),
        source,
    })?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    std::fs::write(path, text).map_err(io_error)
}

/// Format requirements as YAML, with a blank line between entries.
fn to_yml(requirements: &Requirements) -> std::result::Result<String, serde_yaml_ng::Error> {
    if requirements.is_empty() {
        return Ok(String::new());
    }
    let sorted: BTreeMap<&RIndex, &Requirement> = requirements.iter().collect();
    let text = serde_yaml_ng::to_string(&sorted)?;
    let mut out = String::with_capacity(text.len() + requirements.len());
    for (i, line) in text.lines().enumerate() {
        // Top-level keys (the r indexes) start in the first column.
        if i > 0 && !line.starts_with([' ', '-']) {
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
        for bad in ["", "r", "r1", "r0000001", "r000000001", "R00000001", "x00000001", "r0000000a", "new1", "r+0000001"] {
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
        assert_eq!(serde_yaml_ng::from_str::<Vec<RIndex>>(&yaml).unwrap(), vec![r(7)]);
    }

    #[test]
    fn requirement_writes_fields_in_order_and_skips_empty_ones() {
        let req = Requirement {
            kind: "service".into(),
            title: "Title".into(),
            requirement: String::new(),
            description: String::new(),
            assumptions: String::new(),
            component: String::new(),
            label: BTreeSet::from(["b".to_string(), "a".to_string()]),
        };
        let yaml = to_yml(&Requirements::from([(r(10), req.clone()), (r(2), req)])).unwrap();
        let entry = "  type: service\n  title: Title\n  requirement: ''\n  label:\n  - a\n  - b\n";
        assert_eq!(yaml, format!("r00000002:\n{entry}\nr00000010:\n{entry}"));
    }

    #[test]
    fn requirement_defaults_missing_fields() {
        let req: Requirement = serde_yaml_ng::from_str("type: service").unwrap();
        assert!(req.title.is_empty() && req.label.is_empty());
    }

    #[test]
    fn requirement_rejects_unknown_fields_and_missing_type() {
        assert!(serde_yaml_ng::from_str::<Requirement>("type: service\nextra: 1").is_err());
        assert!(serde_yaml_ng::from_str::<Requirement>("title: x").is_err());
    }

    #[test]
    fn requirement_rejects_removed_fields() {
        // No links to other requirements, and no `enabled` flag.
        // Each value would have been valid when the field existed.
        for extra in [
            "parent_idx:\n- r00000001",
            "child_idx:\n- r00000001",
            "related_idx:\n- r00000001",
            "enabled: true",
        ] {
            let yaml = format!("type: service\n{extra}");
            assert!(serde_yaml_ng::from_str::<Requirement>(&yaml).is_err(), "{extra:?} should be rejected");
        }
    }
}
