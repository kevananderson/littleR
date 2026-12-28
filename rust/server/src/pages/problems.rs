//! The problems landing page. If problems were found when the files were
//! opened, every other page leads here until the user acknowledges that
//! saving from the user interface will overwrite them.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use askama::Template;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use data_files::{Orm, Problem, Severity};

use super::{render, AppState, PageError};

/// The address of the problems page.
pub(super) const PAGE: &str = "/problems";
/// The address the acknowledge button sends to.
pub(super) const ACKNOWLEDGE: &str = "/problems/acknowledge";

/// Whether the problems have been acknowledged, shared by every request until
/// the server stops.
#[derive(Clone, Default)]
pub(super) struct Acknowledged(Arc<AtomicBool>);

impl Acknowledged {
    /// Whether the rest of the user interface can be used: the problems were
    /// acknowledged, or there are none.
    async fn allows_use(&self, orm: &Orm) -> Result<bool, PageError> {
        if self.0.load(Ordering::Relaxed) {
            return Ok(true);
        }
        let none = orm.problems().await?.is_empty();
        if none {
            self.0.store(true, Ordering::Relaxed);
        }
        Ok(none)
    }
}

/// Sends every request to the problems page until the problems are
/// acknowledged. The problems page itself, the built-in files and Exit are
/// always served.
pub(super) async fn require_acknowledgment(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, PageError> {
    let path = request.uri().path();
    let always =
        path == PAGE || path == ACKNOWLEDGE || path == super::EXIT || path.starts_with("/static/");
    if always || state.acknowledged.allows_use(&state.orm).await? {
        return Ok(next.run(request).await);
    }
    if request.method() == Method::GET {
        return Ok(Redirect::to(PAGE).into_response());
    }
    // An edit from a page opened before the server was restarted.
    let refusal = "The problems in the files must be acknowledged first. Reload the page.";
    Ok((StatusCode::CONFLICT, refusal).into_response())
}

#[derive(Template)]
#[template(path = "problems.html")]
struct ProblemsPage {
    problems: Vec<ShownProblem>,
    summary: String,
    /// Shows the acknowledge button and hides the menu.
    must_acknowledge: bool,
}

/// A problem as lint prints it, with its place made into a link that opens
/// the file in VS Code.
struct ShownProblem {
    before: String,
    link: String,
    editor_link: String,
    after: String,
}

impl ShownProblem {
    fn new(problem: &Problem) -> Self {
        let text = problem.to_string();
        let link = problem.link();
        // The place is always in the text, after the title.
        let (before, after) = text.split_once(&link).unwrap_or((&text, ""));
        Self {
            before: before.to_string(),
            editor_link: editor_link(&link),
            link,
            after: after.to_string(),
        }
    }
}

/// A `vscode://` link that opens a place (`path:line:column`) in VS Code.
fn editor_link(place: &str) -> String {
    let place = place
        .replace('\\', "/")
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23");
    let place = place.strip_prefix('/').unwrap_or(&place);
    format!("vscode://file/{place}")
}

/// Shows the problems found when the files were opened.
pub(super) async fn page(State(state): State<AppState>) -> Result<Response, PageError> {
    let problems = state.orm.problems().await?;
    let must_acknowledge = !state.acknowledged.allows_use(&state.orm).await?;
    render(&ProblemsPage {
        summary: summary(&problems),
        problems: problems.iter().map(ShownProblem::new).collect(),
        must_acknowledge,
    })
}

/// Writes the missing default files, such as a missing config file, and lets
/// the user into the rest of the user interface until the server stops.
pub(super) async fn acknowledge(State(state): State<AppState>) -> Result<Redirect, PageError> {
    for path in state.orm.init().await? {
        log::info!("created {}", path.display());
    }
    let cleaned = state.orm.clean_values().await?;
    if cleaned > 0 {
        log::info!("made {cleaned} requirements and projects follow the formatting rules");
    }
    state.acknowledged.0.store(true, Ordering::Relaxed);
    Ok(Redirect::to("/"))
}

/// The number of errors and warnings, as lint shows it.
fn summary(problems: &[Problem]) -> String {
    if problems.is_empty() {
        return "No problems found.".into();
    }
    let count = |severity, name: &str| {
        let n = problems.iter().filter(|p| p.severity == severity).count();
        format!("{n} {name}{}", if n == 1 { "" } else { "s" })
    };
    format!(
        "{} and {} found.",
        count(Severity::Error, "error"),
        count(Severity::Warning, "warning")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_links_use_forward_slashes_and_escape_spaces() {
        assert_eq!(
            editor_link(r"D:\My Project\requirements\a.yml:3:5"),
            "vscode://file/D:/My%20Project/requirements/a.yml:3:5"
        );
        assert_eq!(
            editor_link("/home/me/a.yml:1:1"),
            "vscode://file/home/me/a.yml:1:1"
        );
    }
}
