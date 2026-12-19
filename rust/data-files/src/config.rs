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
//! ```
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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

impl Config {
    /// Read and parse a config file, falling back to the default config.
    ///
    /// Problems are added to `problems`:
    /// - file missing: warning;
    /// - file cannot be opened, or is not valid config TOML: error.
    pub fn load(path: &Path, problems: &mut Vec<Problem>) -> Self {
        let Some(text) = read_text(path, DEFAULTS_NOTE, problems) else {
            return Self::default();
        };
        toml::from_str(&text).unwrap_or_else(|e| {
            problems.push(Problem {
                severity: Severity::Error,
                title: format!("invalid configuration: {}", e.message().replace('\n', ", ")),
                note: DEFAULTS_NOTE.into(),
                path: path.to_path_buf(),
                location: e.span().map(|span| {
                    Location::new(
                        &text,
                        position(&text, span.start),
                        position(&text, span.end),
                    )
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
}
