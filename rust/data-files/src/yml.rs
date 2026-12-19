//! Reading and writing `.yml` files, shared by the data file modules.
mod node;

use std::path::{Path, PathBuf};

use serde::Serializer;

use crate::error::{Error, Result};
use crate::file::{io_problem, read_text};
use crate::problem::{link, Location, Problem, Severity};

pub use node::{Content, Node, Span};

/// File ending of the data files.
pub const FILE_EXTENSION: &str = "yml";

/// Path of the `.yml` file called `name` in `dir`.
pub fn file_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{FILE_EXTENSION}"))
}

/// Names (without the ending) of the `.yml` files in `dir`, sorted so files
/// always load in the same order. A missing folder is a warning; one that
/// cannot be read is an error.
pub fn file_names(dir: &Path, problems: &mut Vec<Problem>) -> Vec<String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            problems.push(io_problem(
                dir,
                "folder",
                &e,
                "nothing is loaded from this folder",
            ));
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

/// A parsed file.
pub struct Document {
    path: PathBuf,
    text: String,
    pub root: Node,
}

impl Document {
    /// Read and parse a file. `None` if that fails: a missing file is a
    /// warning, anything else an error.
    pub fn read(path: &Path, problems: &mut Vec<Problem>) -> Option<Self> {
        let text = read_text(path, "nothing is loaded from this file", problems)?;
        // Some Windows editors start files with a byte order mark.
        let text = text.trim_start_matches('\u{feff}').to_string();
        let mut document = Self {
            path: path.to_path_buf(),
            text,
            root: Node {
                content: Content::Null,
                span: Span::FILE_START,
            },
        };
        match node::parse(&document.text) {
            Ok(root) => {
                document.root = root;
                Some(document)
            }
            Err(e) => {
                problems.push(document.error(
                    e.span,
                    format!("invalid YML: {}", e.message),
                    "the whole file is skipped, because its contents cannot be understood from here on",
                ));
                None
            }
        }
    }

    /// An error at a place in this file.
    pub fn error(&self, span: Span, title: String, note: impl Into<String>) -> Problem {
        self.problem(Severity::Error, span, title, note.into())
    }

    /// A warning at a place in this file.
    pub fn warning(&self, span: Span, title: String, note: impl Into<String>) -> Problem {
        self.problem(Severity::Warning, span, title, note.into())
    }

    fn problem(&self, severity: Severity, span: Span, title: String, note: String) -> Problem {
        Problem {
            severity,
            title,
            note,
            path: self.path.clone(),
            location: Some(Location::new(&self.text, span.start, span.end)),
        }
    }

    /// A place in this file as `path:line:column`.
    pub fn link(&self, span: Span) -> String {
        link(&self.path, span.start.0, span.start.1)
    }

    /// Whether there is a blank line above `line`. Comments in between are
    /// part of what follows them.
    pub fn blank_line_above(&self, line: usize) -> bool {
        let above: Vec<&str> = self.text.lines().take(line - 1).collect();
        above
            .iter()
            .rev()
            .find(|text| !text.starts_with('#'))
            .is_some_and(|text| text.trim().is_empty())
    }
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

/// Serde support for required text: writing empty or blank text is an error.
/// Use with `#[serde(serialize_with = "non_empty")]`.
pub fn non_empty<S: Serializer>(text: &str, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    if text.trim().is_empty() {
        return Err(serde::ser::Error::custom("a required field is empty"));
    }
    serializer.serialize_str(text)
}
