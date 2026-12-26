//! Error type for the data-files crate.
use std::path::PathBuf;
use thiserror::Error as ThisError;

/// Errors that can occur while reading or accessing data files.
#[derive(Debug, ThisError)]
pub enum Error {
    /// No `requirements` folder was found in the start directory or any parent.
    #[error("no requirements folder found in {start} or any parent directory")]
    RequirementsNotFound { start: PathBuf },

    /// The folder given as the requirements folder does not exist.
    #[error("folder not found: {path}")]
    FolderNotFound { path: PathBuf },

    /// A file could not be read.
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A TOML file could not be parsed.
    #[error("failed to parse {path}: {source}")]
    Toml {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    /// The config could not be converted to TOML.
    #[error("failed to write TOML for {path}: {source}")]
    TomlWrite {
        path: PathBuf,
        #[source]
        source: toml::ser::Error,
    },

    /// Data could not be converted to YML.
    #[error("failed to write YML for {path}: {source}")]
    Yaml {
        path: PathBuf,
        #[source]
        source: serde_yaml_ng::Error,
    },

    /// There is no requirement with this r index.
    #[error("requirement {0} does not exist")]
    RequirementNotFound(crate::RIndex),

    /// A requirement was not changed, because the change would make it invalid.
    #[error("{r} cannot be changed: {reason}")]
    InvalidRequirement { r: crate::RIndex, reason: String },

    /// There is no project with this p index.
    #[error("project {0} does not exist")]
    ProjectNotFound(crate::PIndex),

    /// A project was not changed, because the change would make it invalid.
    #[error("{p} cannot be changed: {reason}")]
    InvalidProject { p: crate::PIndex, reason: String },

    /// The config was not changed, because the change would make it invalid.
    #[error("the configuration cannot be changed: {reason}")]
    InvalidConfig { reason: String },

    /// Every r index is used, so a new requirement cannot be added.
    #[error("no r index is left for a new requirement")]
    NoIndexLeft,

    /// The ORM actor has stopped and can no longer answer requests.
    #[error("the ORM actor has shut down")]
    ActorClosed,
}

/// Result type used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
