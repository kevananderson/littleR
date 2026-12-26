//! Project configuration, read from `requirements/config/config.toml`.
//!
//! ```toml
//! [directories]
//! code-path = "rust"
//!
//! [requirements]
//! types = ["service", "software", "interface", "environment"]
//!
//! [server]
//! port = 3000
//!
//! [labels]
//! lower-case = false
//! dash-only = false
//!
//! [color.type]
//! environment = "honeydew"
//! interface = "lavender"
//! service = "lightgoldenrodyellow"
//! software = "azure"
//!
//! [index]
//! last-r = "r00000232"
//! last-p = "p000001"
//! ```
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::is_color;
use crate::error::{Error, Result};
use crate::file::read_text;
use crate::problem::{Location, Problem, Severity};
use crate::project::PIndex;
use crate::requirement::{RIndex, Requirements};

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
    /// The `[server]` section.
    pub server: ServerConfig,
    /// The `[labels]` section.
    pub labels: LabelsConfig,
    /// The `[color]` section.
    pub color: ColorConfig,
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
}

impl Default for RequirementsConfig {
    fn default() -> Self {
        Self {
            types: ["service", "software", "interface", "environment"]
                .map(String::from)
                .to_vec(),
        }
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

/// The `[labels]` section of `config.toml`: rules every label follows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct LabelsConfig {
    /// Labels are kept in lower case.
    pub lower_case: bool,
    /// Labels hold only letters, digits, spaces and dashes.
    pub dash_only: bool,
}

impl LabelsConfig {
    /// The label as these rules keep it: in lower case if `lower_case`, and
    /// with every character other than a letter, digit, space or dash turned
    /// into a dash if `dash_only`.
    pub fn clean(&self, label: &str) -> String {
        let label = if self.lower_case {
            label.to_lowercase()
        } else {
            label.to_string()
        };
        if !self.dash_only {
            return label;
        }
        let allowed = |c: char| c.is_alphanumeric() || c == ' ' || c == '-';
        label
            .chars()
            .map(|c| if allowed(c) { c } else { '-' })
            .collect()
    }

    /// Each of `labels` as these rules keep it. Labels that become the same
    /// are kept once.
    pub fn clean_all(&self, labels: &BTreeSet<String>) -> BTreeSet<String> {
        labels.iter().map(|label| self.clean(label)).collect()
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
        config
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
    pub fn problem(&self, requirements: &Requirements) -> Option<String> {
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

    /// Write the config to a file, creating its folder if needed.
    pub fn write(&self, path: &Path) -> Result<()> {
        let text = toml::to_string(self).map_err(|source| Error::TomlWrite {
            path: path.to_path_buf(),
            source,
        })?;
        write_text(path, &text)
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
    fn labels_follow_the_rules_that_are_on() {
        let rules = |lower_case, dash_only| LabelsConfig {
            lower_case,
            dash_only,
        };
        let label = "Menu/GUI: v2-b ok";
        assert_eq!(rules(false, false).clean(label), label);
        assert_eq!(rules(true, false).clean(label), "menu/gui: v2-b ok");
        assert_eq!(rules(false, true).clean(label), "Menu-GUI- v2-b ok");
        assert_eq!(rules(true, true).clean(label), "menu-gui- v2-b ok");
        assert_eq!(rules(true, true).clean("Été"), "été");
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
        assert_eq!(config.problem(&requirements), None);
        config.requirements.types.retain(|kind| kind != "service");
        assert_eq!(
            config.problem(&requirements).unwrap(),
            "2 requirements are of the type `service`, which would not be in the list."
        );
        let mut config = Config::default();
        config.requirements.types.push("Service".into());
        assert_eq!(
            config.problem(&requirements).unwrap(),
            "There is already a type named `Service`."
        );
        let mut config = Config::default();
        config.requirements.types.push("a/b".into());
        assert!(config
            .problem(&requirements)
            .unwrap()
            .starts_with("`a/b` is not a type name"));
        let mut config = Config::default();
        config.requirements.types.clear();
        assert!(config.problem(&Requirements::new()).is_some());
        let mut config = Config::default();
        config.server.port = 0;
        assert_eq!(config.problem(&requirements), None);
        let mut config = Config::default();
        config.color.kind.insert("service".into(), "nope".into());
        assert!(config.problem(&requirements).is_some());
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
    fn parses_labels_and_colors() {
        let config: Config =
            toml::from_str("[labels]\nlower-case = true\n\n[color.type]\nservice = \"#ffee88\"\n")
                .unwrap();
        assert!(config.labels.lower_case && !config.labels.dash_only);
        assert_eq!(
            config.color.kind,
            BTreeMap::from([("service".into(), "#ffee88".into())])
        );
        let default = Config::default();
        assert_eq!(default.labels, LabelsConfig::default());
        assert_eq!(default.color.kind["service"], "lightgoldenrodyellow");
    }
}
