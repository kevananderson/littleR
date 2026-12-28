//! The pages of the user interface. Their HTML is in the `templates` folder.
use askama::Template;
use axum::extract::{FromRef, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use data_files::config::ColorConfig;
use data_files::{Orm, PIndex, RIndex, Requirement};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

mod colors;
mod columns;
mod config;
mod crumbs;
mod edit;
mod fields;
mod linked;
mod new_requirement;
mod problems;
mod project;
mod requirement;

/// Bootstrap, built into the program so that pages work offline.
const BOOTSTRAP_CSS: &str = include_str!("../static/bootstrap.min.css");
/// The littleR logo, in the corner of the main menu and as the tab icon.
const LOGO_PNG: &[u8] = include_bytes!("../static/logo.png");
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
/// The Exit button of the menu, on every page.
const EXIT_JS: &str = include_str!("../static/exit.js");
/// What the editing pages do with indexes typed in their boxes: write short
/// ones in full, and list them as links beside the box.
const INDEXES_JS: &str = include_str!("../static/indexes.js");
/// The shared width of the text boxes of the editing pages.
const FIELD_WIDTH_JS: &str = include_str!("../static/field_width.js");

/// The script of the Config page.
const CONFIG_JS: &str = include_str!("../static/config.js");
/// What tells a page that the configuration changed, on every page.
const WATCH_JS: &str = include_str!("../static/watch.js");
/// The breadcrumbs bar, on every page with the menu.
const CRUMBS_JS: &str = include_str!("../static/crumbs.js");

/// The address the Exit button sends to.
const EXIT: &str = "/exit";

/// What every page can use: the data, and whether its problems were
/// acknowledged.
#[derive(Clone)]
struct AppState {
    orm: Orm,
    acknowledged: problems::Acknowledged,
    /// Told when the Exit button is pressed, to stop the server.
    exit: Arc<Notify>,
    /// Different each time the server starts, so that what a page keeps in
    /// the browser can be kept for one run of the server only.
    run: Arc<str>,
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
    router_with_exit(orm, Arc::new(Notify::new()))
}

/// The routes of the user interface, as [`router`] makes them; `exit` is
/// told when the Exit button is pressed.
pub(crate) fn router_with_exit(orm: Orm, exit: Arc<Notify>) -> Router {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let state = AppState {
        orm,
        acknowledged: problems::Acknowledged::default(),
        exit,
        run: format!("{:x}", started.as_nanos()).into(),
    };
    Router::new()
        .route("/", get(index))
        .route(problems::PAGE, get(problems::page))
        .route(problems::ACKNOWLEDGE, post(problems::acknowledge))
        .route(problems::REREAD, post(problems::reread))
        .route("/requirements", get(requirements))
        .route(
            new_requirement::PAGE,
            get(new_requirement::page).post(new_requirement::create),
        )
        .route("/requirement/{r}", get(requirement::page))
        .route("/requirement/{r}/{p}", get(requirement::page_in_project))
        .route("/requirement/{r}/summary", get(requirement_summary))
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
        .route(config::PAGE, get(config::page))
        .route("/config/stamp", get(config::current_stamp))
        .route("/config/types/add", post(config::add_type))
        .route("/config/types/rename", post(config::rename_type))
        .route("/config/types/color", post(config::color_type))
        .route("/config/types/move", post(config::move_type))
        .route("/config/types/remove", post(config::remove_type))
        .route("/config/fields/add", post(config::add_field))
        .route("/config/fields/rename", post(config::rename_field))
        .route("/config/fields/format", post(config::format_field))
        .route("/config/fields/format/preview", get(config::format_preview))
        .route("/config/fields/required", post(config::required_field))
        .route(
            "/config/fields/required/preview",
            get(config::required_preview),
        )
        .route("/config/fields/move", post(config::move_field))
        .route("/config/fields/remove", post(config::remove_field))
        .route("/config/fields/options/add", post(config::add_option))
        .route("/config/fields/options/rename", post(config::rename_option))
        .route("/config/fields/options/move", post(config::move_option))
        .route("/config/fields/options/remove", post(config::remove_option))
        .route(
            "/config/fields/options/default",
            post(config::default_option),
        )
        .route("/config/columns", post(config::columns))
        .route("/config/pop-up", post(config::pop_up))
        .route("/config/shown", get(config::shown_now))
        .route("/config/formatting", post(config::formatting))
        .route(
            "/config/formatting/preview",
            get(config::formatting_preview),
        )
        .route("/config/keyword", post(config::keyword))
        .route("/config/port", post(config::port))
        .route("/config/code-path", post(config::code_path))
        .route("/config/undo", post(config::undo))
        .route("/config/redo", post(config::redo))
        .route("/project/{p}", get(project::organize))
        .route("/project/{p}/summary", get(project_summary))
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
        .route(EXIT, post(exit_server))
        .route("/static/bootstrap.min.css", get(bootstrap_css))
        .route("/static/logo.png", get(logo_png))
        .route("/static/requirement.js", get(requirement_js))
        .route("/static/new_requirement.js", get(new_requirement_js))
        .route("/static/project.js", get(project_js))
        .route("/static/requirements.js", get(requirements_js))
        .route("/static/filter.js", get(filter_js))
        .route("/static/popup.js", get(popup_js))
        .route("/static/exit.js", get(exit_js))
        .route("/static/indexes.js", get(indexes_js))
        .route("/static/field_width.js", get(field_width_js))
        .route("/static/crumbs.js", get(crumbs_js))
        .route("/static/config.js", get(config_js))
        .route("/static/watch.js", get(watch_js))
        .fallback(not_found)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crumbs::draw,
        ))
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
    /// The columns after the index, as the config names them.
    columns: Vec<columns::Column>,
    /// The width of the table, in rem.
    width: f32,
    /// The values of the filter bar, for each column.
    filters: Vec<columns::FilterColumn>,
    /// Sorted by r index.
    requirements: Vec<ListRow>,
}

/// One requirement of the Requirements list.
struct ListRow {
    r: RIndex,
    /// The cells of the columns.
    cells: Vec<columns::Cell>,
    /// The values for the filter and the sort, by column.
    data: Vec<(String, String)>,
}

async fn requirements(State(orm): State<Orm>) -> Result<Response, PageError> {
    let config = orm.config().await?;
    let known = linked::Known::load(&orm).await?;
    let all = orm.requirements().await?;
    let columns = columns::columns(&config);
    let mut requirements: Vec<_> = (all.iter())
        .map(|(r, requirement)| {
            let (cells, data) = columns::cells(&columns, Some(requirement), &config, &known, None);
            ListRow { r: *r, cells, data }
        })
        .collect();
    requirements.sort_by_key(|row| row.r);
    let filters = columns::filters(&columns, all.values(), &config);
    render(&RequirementsPage {
        width: INDEX_WIDTH + columns::total_width(&columns),
        columns,
        filters,
        requirements,
    })
}

/// The starting width of the index column, in rem.
const INDEX_WIDTH: f32 = 8.0;

/// The style that gives a requirement type its color from the config, as a
/// background. Empty if the type has no color.
fn type_style(colors: &ColorConfig, kind: &str) -> String {
    (colors.kind.get(kind))
        .map(|color| format!("background-color: {color}"))
        .unwrap_or_default()
}

/// The most characters of a requirement shown in place of a missing title.
const SHOWN_TITLE_LENGTH: usize = 80;

/// [`shown_title`] as HTML, with the r indexes of a title boxed. The
/// requirement text shown in place of a missing title cannot name a
/// requirement, so it is left as it is.
fn shown_title_html(requirement: &Requirement, known: &linked::Known) -> String {
    let shown = shown_title(requirement);
    if requirement.title().is_empty() {
        linked::escape(&shown)
    } else {
        known.html(&shown, false)
    }
}

/// The text shown as a requirement's title: its title, or, if it has none,
/// the requirement itself on one line, shortened if it is long.
fn shown_title(requirement: &Requirement) -> String {
    if !requirement.title().is_empty() {
        return requirement.title().to_string();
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
    /// The names of the columns after the index, as shown.
    columns: Vec<String>,
    /// Sorted by p index, each with its values in the columns as HTML, their
    /// indexes boxed.
    projects: Vec<(PIndex, Vec<String>)>,
}

/// A project's value in a field as HTML: a select field's as it is, the
/// others with their indexes boxed.
fn project_value_html(
    config: &data_files::Config,
    project: &data_files::Project,
    name: &str,
    known: &linked::Known,
) -> String {
    use data_files::config::{FieldValues, Owner};
    let text = project.value(name);
    if config.is_select(Owner::Projects, name) {
        linked::escape(text)
    } else {
        known.html(text, true)
    }
}

async fn projects(State(orm): State<Orm>) -> Result<Response, PageError> {
    let known = linked::Known::load(&orm).await?;
    let config = orm.config().await?;
    let names = &config.projects.columns;
    let mut projects: Vec<_> = (orm.projects().await?.into_iter())
        .map(|(p, project)| {
            let cells = (names.iter())
                .map(|name| project_value_html(&config, &project, name, &known))
                .collect();
            (p, cells)
        })
        .collect();
    projects.sort_by_key(|(p, _)| *p);
    render(&ProjectsPage {
        columns: names.iter().map(|name| fields::shown_name(name)).collect(),
        projects,
    })
}

/// What the pop-up of a requirement shows: the fields the config's pop-up
/// names, in its order.
#[derive(serde::Serialize)]
struct RequirementSummary {
    /// The style of its type's color.
    style: String,
    fields: Vec<SummaryField>,
}

/// One field of a requirement's pop-up.
#[derive(serde::Serialize)]
struct SummaryField {
    /// `type`, `title`, `requirement`, `labels`, `select` or `text`.
    kind: &'static str,
    /// The field's name as shown.
    label: String,
    /// Its value as text.
    text: String,
    /// Its value as HTML, with its r indexes boxed.
    html: String,
}

/// The fields of a requirement's pop-up. A title that is empty shows the
/// start of the requirement, unless the pop-up shows the requirement too.
fn summary_fields(
    config: &data_files::Config,
    requirement: &Requirement,
    known: &linked::Known,
) -> Vec<SummaryField> {
    let names = &config.requirements.pop_up;
    let shows_requirement = names.iter().any(|name| name == "requirement");
    (names.iter())
        .map(|name| {
            let text = requirement.field(name).to_string();
            let (kind, html) = match name.as_str() {
                "type" => ("type", linked::escape(&text)),
                "title" if text.is_empty() && !shows_requirement => {
                    ("title", shown_title_html(requirement, known))
                }
                "title" => ("title", known.html(&text, false)),
                "requirement" => ("requirement", linked::escape(&text)),
                "labels" => (
                    "labels",
                    (requirement.labels.iter())
                        .map(|label| {
                            let label = linked::escape(label);
                            format!(r#"<span class="badge label-badge me-1">{label}</span>"#)
                        })
                        .collect(),
                ),
                _ if (config.field_config(name))
                    .is_some_and(|table| table.format == data_files::config::Format::Select) =>
                {
                    ("select", linked::escape(&text))
                }
                _ => ("text", known.html(&text, false)),
            };
            SummaryField {
                kind,
                label: fields::shown_name(name),
                text,
                html,
            }
        })
        .collect()
}

/// Answers what the pop-up shows of a requirement, at
/// `/requirement/<r index>/summary`.
async fn requirement_summary(
    State(orm): State<Orm>,
    axum::extract::Path(r): axum::extract::Path<String>,
) -> Result<Response, PageError> {
    let requirement = match r.parse::<RIndex>() {
        Ok(r) => orm.requirement(r).await?,
        Err(_) => None,
    };
    let Some(requirement) = requirement else {
        return Ok((StatusCode::NOT_FOUND, "No such requirement.").into_response());
    };
    let config = orm.config().await?;
    let known = linked::Known::load(&orm).await?;
    Ok(axum::Json(RequirementSummary {
        style: type_style(&config.color, &requirement.kind),
        fields: summary_fields(&config, &requirement, &known),
    })
    .into_response())
}

/// What the pop-up over a boxed p index shows of its project: the fields
/// the config's project pop-up names, in its order, then how many
/// requirements it holds.
#[derive(serde::Serialize)]
struct ProjectSummary {
    fields: Vec<SummaryField>,
    /// How many requirements it holds.
    count: usize,
}

/// Answers what the pop-up shows of a project, at
/// `/project/<p index>/summary`.
async fn project_summary(
    State(orm): State<Orm>,
    axum::extract::Path(p): axum::extract::Path<String>,
) -> Result<Response, PageError> {
    let project = match p.parse::<PIndex>() {
        Ok(p) => orm.project(p).await?,
        Err(_) => None,
    };
    let Some(project) = project else {
        return Ok((StatusCode::NOT_FOUND, "No such project.").into_response());
    };
    use data_files::config::{FieldValues, Owner, PROJECT_NAME};
    let known = linked::Known::load(&orm).await?;
    let config = orm.config().await?;
    let fields = (config.projects.pop_up.iter())
        .map(|name| SummaryField {
            kind: match name.as_str() {
                PROJECT_NAME => "title",
                _ if config.is_select(Owner::Projects, name) => "select",
                _ => "text",
            },
            label: fields::shown_name(name),
            text: project.value(name).to_string(),
            html: project_value_html(&config, &project, name, &known),
        })
        .collect();
    Ok(axum::Json(ProjectSummary {
        fields,
        count: project.indexes().len(),
    })
    .into_response())
}

/// Stops the server once it has answered, after writing every change to the
/// files. Answers with no text.
async fn exit_server(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, edit::EditError> {
    edit::from_page(&headers)?;
    state.exit.notify_one();
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn bootstrap_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        BOOTSTRAP_CSS,
    )
}

async fn logo_png() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/png")], LOGO_PNG)
}

async fn field_width_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        FIELD_WIDTH_JS,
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

async fn exit_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        EXIT_JS,
    )
}

async fn indexes_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        INDEXES_JS,
    )
}

async fn config_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        CONFIG_JS,
    )
}

async fn watch_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        WATCH_JS,
    )
}

async fn crumbs_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        CRUMBS_JS,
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
    #[error("cannot read the page: {0}")]
    Body(String),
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
        let mut requirement = Requirement {
            requirement: text.into(),
            ..Requirement::default()
        };
        requirement.set_field("title", title.into());
        requirement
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
