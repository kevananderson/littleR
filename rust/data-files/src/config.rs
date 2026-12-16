//! Project configuration, read from `requirements/config/config.toml`.
//!
//! ```toml
//! [directories]
//! code-path = "rust"
//!
//! [requirements]
//! types = ["service", "software", "interface"]
//!
//! [server]
//! port = 3000
//! ```
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The contents of `config.toml`.
///
/// Sections or fields missing from the file take their default values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct RequirementsConfig {
    /// The allowed requirement types. Each type is stored in its own file,
    /// `requirements/requirements/<type>.yml`.
    pub types: Vec<String>,
}

impl Default for RequirementsConfig {
    fn default() -> Self {
        Self {
            types: ["service", "software", "interface"]
                .map(String::from)
                .to_vec(),
        }
    }
}

/// The `[server]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
    /// - File missing: logs a warning and returns the default.
    /// - File cannot be opened, or is not valid config TOML: logs an error
    ///   and returns the default.
    pub fn load(path: &Path) -> Self {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                log::warn!("config file {} not found; using defaults", path.display());
                return Self::default();
            }
            Err(e) => {
                log::error!("cannot read config file {}: {e}; using defaults", path.display());
                return Self::default();
            }
        };
        match toml::from_str(&text) {
            Ok(config) => config,
            Err(e) => {
                log::error!("cannot decode config file {}: {e}; using defaults", path.display());
                Self::default()
            }
        }
    }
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
