//! Reading and writing `.yml` files, shared by the data file modules.
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::error::{Error, Result};

/// File ending of the data files.
pub const FILE_EXTENSION: &str = "yml";

/// Path of the `.yml` file called `name` in `dir`.
pub fn file_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{FILE_EXTENSION}"))
}

/// Names (without the ending) of the `.yml` files in `dir`, sorted so files
/// always load in the same order. Logs a warning if the folder is missing and
/// an error if it cannot be read.
pub fn file_names(dir: &Path) -> Vec<String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            log::warn!("folder {} not found", dir.display());
            return Vec::new();
        }
        Err(e) => {
            log::error!("cannot list folder {}: {e}", dir.display());
            return Vec::new();
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == FILE_EXTENSION))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
        .collect();
    names.sort();
    names
}

/// Read and decode a file. `None` if that fails: a missing file is logged as
/// a warning, anything else as an error.
pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let shown = path.display();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            log::warn!("file {shown} not found");
            return None;
        }
        Err(e) => {
            log::error!("cannot read file {shown}: {e}");
            return None;
        }
    };
    serde_yaml_ng::from_str(&text)
        .map_err(|e| log::error!("cannot decode file {shown}: {e}"))
        .ok()
}

/// Write encoded text to a file, creating the folder if needed. If encoding
/// failed, the file is left as it was.
pub fn write(path: &Path, encoded: serde_yaml_ng::Result<String>) -> Result<()> {
    let io_error = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    let text = encoded.map_err(|source| Error::Yaml {
        path: path.to_path_buf(),
        source,
    })?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    std::fs::write(path, text).map_err(io_error)
}

/// Serde support for required text: empty or blank text is an error.
/// Use with `#[serde(with = "non_empty")]`.
pub mod non_empty {
    use serde::{Deserialize, Deserializer, Serializer};

    const MESSAGE: &str = "a required field is empty";

    pub fn serialize<S: Serializer>(text: &str, serializer: S) -> Result<S::Ok, S::Error> {
        if text.trim().is_empty() {
            return Err(serde::ser::Error::custom(MESSAGE));
        }
        serializer.serialize_str(text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.trim().is_empty() {
            return Err(serde::de::Error::custom(MESSAGE));
        }
        Ok(text)
    }
}
