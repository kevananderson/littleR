//! Reading text files, shared by the data file modules.
use std::io::ErrorKind;
use std::path::Path;

use crate::problem::{Problem, Severity};

/// Read a file. `None` if that fails: a missing file is a warning, anything
/// else an error. `note` tells the user what happens without the file.
pub fn read_text(path: &Path, note: &str, problems: &mut Vec<Problem>) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) => {
            problems.push(io_problem(path, "file", &e, note));
            None
        }
    }
}

/// The problem for a file or folder (`what`) that cannot be read.
pub fn io_problem(path: &Path, what: &str, e: &std::io::Error, note: &str) -> Problem {
    let (severity, title) = match e.kind() {
        ErrorKind::NotFound => (Severity::Warning, format!("{what} not found")),
        _ => (Severity::Error, format!("cannot read {what}: {e}")),
    };
    Problem {
        severity,
        title,
        note: note.into(),
        path: path.to_path_buf(),
        location: None,
    }
}
