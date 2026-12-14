//! Project configuration, read from `requirements/config/config.toml`.
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};

/// The contents of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Config {
    /// Path to the source code the requirements describe (`code-path` in the file).
    pub code_path: PathBuf,
}

impl Config {
    /// Read and parse a config file.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| Error::Toml {
            path: path.to_path_buf(),
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_code_path() {
        let config: Config = toml::from_str(r#"code-path = "src""#).unwrap();
        assert_eq!(config.code_path, PathBuf::from("src"));
    }

    #[test]
    fn rejects_missing_code_path() {
        assert!(toml::from_str::<Config>("").is_err());
    }

    #[test]
    fn rejects_unknown_field() {
        assert!(toml::from_str::<Config>("code-path = \"src\"\nother = 1").is_err());
    }
}
