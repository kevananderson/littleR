//! A small sample requirements folder, built into the program, for a folder
//! to try things in, such as the sandbox of this project.
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// The files of the sample, by their path inside the requirements folder.
const FILES: [(&str, &str); 6] = [
    (
        "config/config.toml",
        include_str!("../sample/config/config.toml"),
    ),
    (
        "requirements/service.yml",
        include_str!("../sample/requirements/service.yml"),
    ),
    (
        "requirements/software.yml",
        include_str!("../sample/requirements/software.yml"),
    ),
    (
        "requirements/interface.yml",
        include_str!("../sample/requirements/interface.yml"),
    ),
    (
        "requirements/environment.yml",
        include_str!("../sample/requirements/environment.yml"),
    ),
    (
        "projects/p000001.yml",
        include_str!("../sample/projects/p000001.yml"),
    ),
];

/// Creates `folder` as a requirements folder holding the sample, and gives
/// the files it wrote. If `folder` exists already, nothing is changed and
/// `None` is given.
pub fn create(folder: &Path) -> Result<Option<Vec<PathBuf>>> {
    if folder.exists() {
        return Ok(None);
    }
    let mut created = Vec::new();
    for (name, text) in FILES {
        let path = folder.join(name);
        let io = |source| Error::Io {
            path: path.clone(),
            source,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        std::fs::write(&path, text).map_err(io)?;
        created.push(path);
    }
    Ok(Some(created))
}
