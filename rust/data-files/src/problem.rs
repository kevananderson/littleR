//! Problems found while reading the data files.
//!
//! A [`Problem`] is displayed in the style of the Rust compiler:
//!
//! ```text
//! error: r00000005 has an unknown field `surprise`
//!   --> D:\project\requirements\requirements\service.yml:20:3
//!    |
//! 20 |   surprise: field
//!    |   ^^^^^^^^
//!    |
//!    = note: the entry is skipped; ...
//! ```
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

/// How serious a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Some data was not loaded.
    Error,
    /// The data was loaded, but the file should be corrected.
    Warning,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        })
    }
}

/// The place in a file that has a problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// Line number, starting at 1.
    pub line: usize,
    /// Column number in characters, starting at 1.
    pub column: usize,
    /// How many characters to underline.
    pub length: usize,
    /// The line of the file.
    pub text: String,
}

impl Location {
    /// The place in `text` from `start` up to `end`, which are lines and
    /// columns that start at 1. Only the first line is underlined.
    pub(crate) fn new(text: &str, start: (usize, usize), end: (usize, usize)) -> Self {
        // A file that ends too early is reported after its last line.
        let last_line = text.lines().count().max(1);
        let line = start.0.clamp(1, last_line);
        let text = text.lines().nth(line - 1).unwrap_or_default().to_string();
        let width = text.trim_end().chars().count();
        let column = if start.0 > last_line {
            width + 1
        } else {
            start.1.max(1)
        };
        let end_column = if end.0 == line { end.1 } else { width + 1 };
        Self {
            line,
            column,
            length: end_column.saturating_sub(column).max(1),
            text,
        }
    }
}

/// One problem found while reading the data files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub severity: Severity,
    /// What is wrong.
    pub title: String,
    /// Why it is a problem, and what happens because of it.
    pub note: String,
    /// The file or folder that has the problem.
    pub path: PathBuf,
    /// The place in the file, or `None` if the problem is the file itself.
    pub location: Option<Location>,
}

impl Problem {
    /// The problem's place as `path:line:column`, which editors turn into a link.
    pub fn link(&self) -> String {
        match &self.location {
            Some(at) => link(&self.path, at.line, at.column),
            None => shown_path(&self.path),
        }
    }

    /// Write the problem to the log.
    pub(crate) fn log(&self) {
        let level = match self.severity {
            Severity::Error => log::Level::Error,
            Severity::Warning => log::Level::Warn,
        };
        log::log!(level, "{}: {}", self.link(), self.title);
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}: {}", self.severity, self.title)?;
        // The bars line up to the right of the line number.
        let number = self
            .location
            .as_ref()
            .map(|at| at.line.to_string())
            .unwrap_or_default();
        let gutter = " ".repeat(number.len().max(1));
        writeln!(f, "{gutter}--> {}", self.link())?;
        writeln!(f, "{gutter} |")?;
        if let Some(at) = &self.location {
            // Keep tabs, so that the underline stays below the text.
            let indent: String = at
                .text
                .chars()
                .take(at.column - 1)
                .map(|c| if c == '\t' { '\t' } else { ' ' })
                .collect();
            writeln!(f, "{number} | {}", at.text)?;
            writeln!(f, "{gutter} | {indent}{}", "^".repeat(at.length))?;
            writeln!(f, "{gutter} |")?;
        }
        writeln!(f, "{gutter} = note: {}", self.note)
    }
}

/// A place in a file as `path:line:column`.
pub(crate) fn link(path: &Path, line: usize, column: usize) -> String {
    format!("{}:{line}:{column}", shown_path(path))
}

/// A path as a problem shows it: with forward slashes only, so that a
/// folder typed with them and the files found in it read the same.
fn shown_path(path: &Path) -> String {
    let shown = path.display().to_string();
    if cfg!(windows) {
        shown.replace('\\', "/")
    } else {
        shown
    }
}

/// Print every problem, then a summary, to the standard output.
pub(crate) fn print_report(problems: &[Problem]) {
    let mut out = std::io::stdout().lock();
    // Nobody is reading if writing fails, so there is nobody to tell.
    let _ = write_report(&mut out, problems);
}

fn write_report(out: &mut impl Write, problems: &[Problem]) -> std::io::Result<()> {
    for problem in problems {
        writeln!(out, "{problem}")?;
    }
    if problems.is_empty() {
        return writeln!(out, "littler lint passed: no problems found");
    }
    let count = |severity, name: &str| {
        let n = problems.iter().filter(|p| p.severity == severity).count();
        format!("{n} {name}{}", if n == 1 { "" } else { "s" })
    };
    writeln!(
        out,
        "littler lint failed: {} and {} found",
        count(Severity::Error, "error"),
        count(Severity::Warning, "warning"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(location: Option<Location>) -> Problem {
        Problem {
            severity: Severity::Error,
            title: "wrong".into(),
            note: "because".into(),
            path: "a.yml".into(),
            location,
        }
    }

    #[test]
    fn shows_the_line_and_underlines_the_place() {
        let text = "x\n".repeat(9) + "  key: value\n";
        let at = Location::new(&text, (10, 3), (10, 6));
        let expected = "\
error: wrong
  --> a.yml:10:3
   |
10 |   key: value
   |   ^^^
   |
   = note: because
";
        assert_eq!(problem(Some(at)).to_string(), expected);
    }

    #[test]
    fn shows_only_the_path_without_a_location() {
        let expected = "error: wrong\n --> a.yml\n  |\n  = note: because\n";
        assert_eq!(problem(None).to_string(), expected);
    }

    #[test]
    fn location_stays_inside_the_file() {
        // Text over several lines is underlined to the end of the first line.
        let at = Location::new("ab cd\r\nef\r\n", (1, 4), (2, 3));
        assert_eq!((at.line, at.column, at.length), (1, 4, 2));
        // After the end of the file.
        let at = Location::new("ab: [cd\n", (2, 1), (2, 1));
        assert_eq!((at.line, at.column, at.length), (1, 8, 1));
        let at = Location::new("", (1, 1), (1, 1));
        assert_eq!((at.line, at.column, at.length), (1, 1, 1));
    }

    #[test]
    fn report_ends_with_a_summary() {
        let report = |problems: &[Problem]| {
            let mut out = Vec::new();
            write_report(&mut out, problems).unwrap();
            String::from_utf8(out).unwrap()
        };
        assert_eq!(report(&[]), "littler lint passed: no problems found\n");
        let text = report(&[problem(None)]);
        assert!(
            text.ends_with("\n\nlittler lint failed: 1 error and 0 warnings found\n"),
            "{text}"
        );
    }
}
