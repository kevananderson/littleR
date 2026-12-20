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
//! ```
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::is_color;
use crate::error::{Error, Result};
use crate::file::read_text;
use crate::problem::{Location, Problem, Severity};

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

    /// Write the config to a file, creating its folder if needed.
    pub fn write(&self, path: &Path) -> Result<()> {
        let text = toml::to_string(self).map_err(|source| Error::TomlWrite {
            path: path.to_path_buf(),
            source,
        })?;
        let io_error = |source| Error::Io {
            path: path.to_path_buf(),
            source,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io_error)?;
        }
        std::fs::write(path, text).map_err(io_error)
    }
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
