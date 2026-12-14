//! Project configuration, read from `requirements/config/config.toml`.
//!
//! ```toml
//! [directories]
//! code-path = "rust"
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
    pub directories: Directories,
}

/// The `[directories]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Directories {
    /// Path to the source code the requirements describe (`code-path` in the file).
    pub code_path: PathBuf,
}

impl Default for Directories {
    fn default() -> Self {
        Self {
            code_path: PathBuf::from("rust"),
        }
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
