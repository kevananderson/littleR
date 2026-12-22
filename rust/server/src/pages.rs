//! The pages of the user interface. Their HTML is in the `templates` folder.
use askama::Template;
use axum::extract::{FromRef, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use data_files::config::ColorConfig;
use data_files::{Orm, PIndex, Project, RIndex, Requirement};
use std::collections::BTreeSet;

mod edit;
mod new_requirement;
mod problems;
mod project;
mod requirement;

/// Bootstrap, built into the program so that pages work offline.
const BOOTSTRAP_CSS: &str = include_str!("../static/bootstrap.min.css");
/// The script of the requirement page.
const REQUIREMENT_JS: &str = include_str!("../static/requirement.js");
/// The script of the page for creating a requirement.
const NEW_REQUIREMENT_JS: &str = include_str!("../static/new_requirement.js");
/// The script of the project page.
const PROJECT_JS: &str = include_str!("../static/project.js");
/// The script of the Requirements page.
const REQUIREMENTS_JS: &str = include_str!("../static/requirements.js");
/// The script of the filter bar, on the Requirements page and the add/remove
/// view of a project.
const FILTER_JS: &str = include_str!("../static/filter.js");
/// The pop-up shown over a requirement's title or r index, on the
/// Requirements page and the project page.
const POPUP_JS: &str = include_str!("../static/popup.js");

/// What every page can use: the data, and whether its problems were
/// acknowledged.
#[derive(Clone)]
struct AppState {
    orm: Orm,
    acknowledged: problems::Acknowledged,
}

impl FromRef<AppState> for Orm {
    fn from_ref(state: &AppState) -> Self {
        state.orm.clone()
    }
}

/// The routes of the user interface.
///
/// If problems were found when the files were opened, every page leads to the
/// problems page until the user acknowledges them.
pub fn router(orm: Orm) -> Router {
    let state = AppState {
        orm,
        acknowledged: problems::Acknowledged::default(),
    };
    Router::new()
        .route("/", get(index))
        .route(problems::PAGE, get(problems::page))
        .route(problems::ACKNOWLEDGE, post(problems::acknowledge))
        .route("/requirements", get(requirements))
        .route(
            new_requirement::PAGE,
            get(new_requirement::page).post(new_requirement::create),
        )
        .route("/requirement/{r}", get(requirement::page))
        .route("/requirement/{r}/text", post(requirement::edit_text))
        .route("/requirement/{r}/labels/add", post(requirement::add_label))
        .route(
            "/requirement/{r}/labels/remove",
            post(requirement::remove_label),
        )
        .route("/requirement/{r}/undo", post(requirement::undo))
        .route("/requirement/{r}/redo", post(requirement::redo))
        .route("/requirement/{r}/delete", post(requirement::delete))
        .route("/projects", get(projects))
        .route("/project/{p}", get(project::organize))
        .route(
            "/project/{p}/config",
            get(project::config).post(project::edit_config),
        )
        .route(
            "/project/{p}/add-remove",
            get(project::add_remove).post(project::add_requirement),
        )
        .route("/project/{p}/move", post(project::move_requirement))
        .route("/project/{p}/remove", post(project::remove_requirement))
        .route("/project/{p}/undo", post(project::undo))
        .route("/project/{p}/redo", post(project::redo))
        .route("/static/bootstrap.min.css", get(bootstrap_css))
        .route("/static/requirement.js", get(requirement_js))
        .route("/static/new_requirement.js", get(new_requirement_js))
        .route("/static/project.js", get(project_js))
        .route("/static/requirements.js", get(requirements_js))
        .route("/static/filter.js", get(filter_js))
        .route("/static/popup.js", get(popup_js))
        .fallback(not_found)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            problems::require_acknowledgment,
        ))
        .with_state(state)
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
    /// The options shown in the filter bar.
    filters: FilterBar,
    /// Sorted by r index, each with the text shown as its title and the
    /// style of its type.
    requirements: Vec<(RIndex, Requirement, String, String)>,
}

/// The options of a filter bar: the values some requirement has in each
/// column, sorted alphabetically.
#[derive(Debug, Default, PartialEq)]
struct FilterBar {
    /// The types, each with its style.
    pub(super) types: Vec<(String, String)>,
    pub(super) components: Vec<String>,
    pub(super) labels: Vec<String>,
    /// Whether some requirement has no component.
    pub(super) no_component: bool,
    /// Whether some requirement has no labels.
    pub(super) no_label: bool,
}

impl FilterBar {
    pub(super) fn new<'a>(
        requirements: impl Iterator<Item = &'a Requirement>,
        colors: &ColorConfig,
    ) -> Self {
        let mut types = BTreeSet::new();
        let mut components = BTreeSet::new();
        let mut labels = BTreeSet::new();
        let mut bar = FilterBar::default();
        for requirement in requirements {
            types.insert(requirement.kind.clone());
            if requirement.component.is_empty() {
                bar.no_component = true;
            } else {
                components.insert(requirement.component.clone());
            }
            bar.no_label |= requirement.label.is_empty();
            labels.extend(requirement.label.iter().cloned());
        }
        bar.types = (types.into_iter())
            .map(|kind| {
                let style = type_style(colors, &kind);
                (kind, style)
            })
            .collect();
        bar.components = components.into_iter().collect();
        bar.labels = labels.into_iter().collect();
        bar
    }
}

async fn requirements(State(orm): State<Orm>) -> Result<Response, PageError> {
    let colors = orm.config().await?.color;
    let mut requirements: Vec<_> = (orm.requirements().await?.into_iter())
        .map(|(r, requirement)| {
            let shown = shown_title(&requirement);
            let style = type_style(&colors, &requirement.kind);
            (r, requirement, shown, style)
        })
        .collect();
    requirements.sort_by_key(|(r, _, _, _)| *r);
    let filters = FilterBar::new(requirements.iter().map(|(_, req, _, _)| req), &colors);
    render(&RequirementsPage {
        filters,
        requirements,
    })
}

/// The style that gives a requirement type its color from the config, as a
/// background. Empty if the type has no color.
fn type_style(colors: &ColorConfig, kind: &str) -> String {
    (colors.kind.get(kind))
        .map(|color| format!("background-color: {color}"))
        .unwrap_or_default()
}

/// The most characters of a requirement shown in place of a missing title.
const SHOWN_TITLE_LENGTH: usize = 80;

/// The text shown as a requirement's title: its title, or, if it has none,
/// the requirement itself on one line, shortened if it is long.
fn shown_title(requirement: &Requirement) -> String {
    if !requirement.title.is_empty() {
        return requirement.title.clone();
    }
    let text = requirement
        .requirement
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() <= SHOWN_TITLE_LENGTH {
        return text;
    }
    let short: String = text.chars().take(SHOWN_TITLE_LENGTH - 1).collect();
    format!("{}…", short.trim_end())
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
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        BOOTSTRAP_CSS,
    )
}

async fn new_requirement_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        NEW_REQUIREMENT_JS,
    )
}

async fn requirement_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        REQUIREMENT_JS,
    )
}

async fn project_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        PROJECT_JS,
    )
}

async fn requirements_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        REQUIREMENTS_JS,
    )
}

async fn filter_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        FILTER_JS,
    )
}

async fn popup_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        POPUP_JS,
    )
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

/// The page as HTML. The browser is told not to keep it, so going back to a
/// page asks for it again and shows the changes made since.
fn render(page: &impl Template) -> Result<Response, PageError> {
    let html = Html(page.render()?);
    Ok(([(header::CACHE_CONTROL, "no-store")], html).into_response())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn requirement(title: &str, text: &str) -> Requirement {
        Requirement {
            title: title.into(),
            requirement: text.into(),
            ..Requirement::default()
        }
    }

    #[test]
    fn the_filter_bar_has_the_values_in_use_sorted() {
        let mut first = requirement("", "");
        first.kind = "software".into();
        first.component = "server".into();
        first.label = ["web".into(), "gui".into()].into();
        let mut second = requirement("", "");
        second.kind = "interface".into();
        let mut third = requirement("", "");
        third.kind = "software".into();
        third.component = "cli".into();
        third.label = ["gui".into()].into();
        let colors = ColorConfig::default();
        let bar = FilterBar::new([&first, &second, &third].into_iter(), &colors);
        let kinds: Vec<_> = bar.types.iter().map(|(kind, _)| kind.as_str()).collect();
        assert_eq!(kinds, ["interface", "software"]);
        assert_eq!(bar.types[1].1, "background-color: azure");
        assert_eq!(bar.components, ["cli", "server"]);
        assert_eq!(bar.labels, ["gui", "web"]);
        assert!(bar.no_component && bar.no_label);

        let bar = FilterBar::new([&first, &third].into_iter(), &colors);
        assert!(!bar.no_component && !bar.no_label);
    }

    #[test]
    fn the_requirement_is_shown_when_there_is_no_title() {
        assert_eq!(shown_title(&requirement("Title", "Text.")), "Title");
        assert_eq!(shown_title(&requirement("", "Two\nlines.")), "Two lines.");
        let long = "word ".repeat(30);
        let shown = shown_title(&requirement("", &long));
        assert_eq!(shown.chars().count(), SHOWN_TITLE_LENGTH);
        assert!(shown.ends_with("word…"), "{shown}");
    }
}
