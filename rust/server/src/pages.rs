//! The pages of the user interface. Their HTML is in the `templates` folder.
use askama::Template;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use data_files::{Orm, PIndex, Project, RIndex, Requirement};

/// Bootstrap, built into the program so that pages work offline.
const BOOTSTRAP_CSS: &str = include_str!("../static/bootstrap.min.css");

/// The routes of the user interface.
pub fn router(orm: Orm) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/requirements", get(requirements))
        .route("/projects", get(projects))
        .route("/static/bootstrap.min.css", get(bootstrap_css))
        .fallback(not_found)
        .with_state(orm)
}

#[derive(Template)]
#[template(path = "index.html")]
struct IndexPage {
    requirement_count: usize,
    project_count: usize,
}

async fn index(State(orm): State<Orm>) -> Result<Response, PageError> {
    render(&IndexPage {
        requirement_count: orm.requirements().await?.len(),
        project_count: orm.projects().await?.len(),
    })
}

#[derive(Template)]
#[template(path = "requirements.html")]
struct RequirementsPage {
    /// Sorted by r index.
    requirements: Vec<(RIndex, Requirement)>,
}

async fn requirements(State(orm): State<Orm>) -> Result<Response, PageError> {
    let mut requirements: Vec<_> = orm.requirements().await?.into_iter().collect();
    requirements.sort_by_key(|(r, _)| *r);
    render(&RequirementsPage { requirements })
}

#[derive(Template)]
#[template(path = "projects.html")]
struct ProjectsPage {
    /// Sorted by p index.
    projects: Vec<(PIndex, Project)>,
}

async fn projects(State(orm): State<Orm>) -> Result<Response, PageError> {
    let mut projects: Vec<_> = orm.projects().await?.into_iter().collect();
    projects.sort_by_key(|(p, _)| *p);
    render(&ProjectsPage { projects })
}

async fn bootstrap_css() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], BOOTSTRAP_CSS)
}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage {
    title: &'static str,
    message: &'static str,
}

async fn not_found() -> Result<Response, PageError> {
    let page = render(&ErrorPage {
        title: "Page not found",
        message: "There is no page at this address.",
    })?;
    Ok((StatusCode::NOT_FOUND, page).into_response())
}

fn render(page: &impl Template) -> Result<Response, PageError> {
    Ok(Html(page.render()?).into_response())
}

/// A problem that prevents a page from being shown.
#[derive(Debug, thiserror::Error)]
enum PageError {
    #[error(transparent)]
    Data(#[from] data_files::Error),
    #[error("cannot render the page: {0}")]
    Render(#[from] askama::Error),
}

impl IntoResponse for PageError {
    /// Logs the details and shows the user a general message.
    fn into_response(self) -> Response {
        log::error!("{self}");
        let page = ErrorPage {
            title: "Something went wrong",
            message: "The page could not be shown. See the log for details.",
        };
        let body = page.render().unwrap_or_else(|_| page.message.to_string());
        (StatusCode::INTERNAL_SERVER_ERROR, Html(body)).into_response()
    }
}
