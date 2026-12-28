//! Integration tests for the user interface server, using a small set of
//! data files in a temp folder.
use std::path::PathBuf;

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use data_files::{Config, Orm, RIndex};
use server::{router, Error, Server};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tower::ServiceExt;

/// Three projects, whose names are not in the same order as their p indexes.
const PROJECTS: [(&str, &str); 3] = [
    ("projects/p000010.yml", "config:\n  name: Beta\n"),
    ("projects/p000002.yml", "config:\n  name: <i>Alpha</i>\n"),
    ("projects/p000001.yml", "config:\n  name: Gamma\n"),
];

/// An ORM on a fresh project folder holding three requirements, the
/// [`PROJECTS`] and the given config.
fn orm(test: &str, config: &str) -> Orm {
    orm_with(test, config, &PROJECTS)
}

/// The temp folder of a test. It is left behind, since the ORM may still
/// write to it when the test ends, and is emptied when the test runs again.
fn root(test: &str) -> PathBuf {
    std::env::temp_dir().join(format!("littler-server-test-{test}"))
}

/// Like [`orm`], with the given project files.
fn orm_with(test: &str, config: &str, projects: &[(&str, &str)]) -> Orm {
    let root = root(test);
    let _ = std::fs::remove_dir_all(&root);
    for (path, text) in [
        ("config/config.toml", config),
        (
            "requirements/service.yml",
            "\
r00000002:
  type: service
  title: <b>Second</b>
  requirement: The second.
  component: gui
  labels:
  - menu

r00000010:
  type: service
  title: Tenth
  requirement: The tenth.
",
        ),
        (
            "requirements/software.yml",
            "r00000001:\n  type: software\n  title: First\n  requirement: The first.\n",
        ),
        ("requirements/interface.yml", ""),
        ("requirements/environment.yml", ""),
    ]
    .iter()
    .chain(projects)
    {
        let path = root.join("requirements").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::create_dir_all(root.join("requirements/projects")).unwrap();
    Orm::open_from(&root).unwrap()
}

/// An ORM whose files have one error and one warning.
fn orm_with_problems(test: &str) -> Orm {
    orm_with(
        test,
        "",
        &[(
            "projects/p000001.yml",
            "config:\n  name: Test\n  name: Again\norganization:\n- r00000099\n",
        )],
    )
}

/// Request a page from `router`, which keeps whether the problems were
/// acknowledged between requests.
async fn send(router: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, String::from_utf8(body.to_vec()).unwrap())
}

fn get_request(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

/// Request a page without using the network.
async fn get(test: &str, path: &str) -> (StatusCode, String, String) {
    get_from(orm(test, ""), path).await
}

/// Like [`get`], with the given ORM.
async fn get_from(orm: Orm, path: &str) -> (StatusCode, String, String) {
    let request = Request::get(path).body(Body::empty()).unwrap();
    let response = router(orm).oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_string();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        content_type,
        String::from_utf8(body.to_vec()).unwrap(),
    )
}

#[tokio::test]
async fn index_shows_the_name_and_counts() {
    let (status, _, page) = get("index", "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("<h1>littleR</h1>"));
    assert!(page.contains("Requirements: 3"));
    assert!(page.contains("Projects: 3"));
}

#[tokio::test]
async fn requirements_are_listed_in_index_order() {
    let (status, _, page) = get("requirements", "/requirements").await;
    assert_eq!(status, StatusCode::OK);
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found"))
    };
    assert!(place("r00000001") < place("r00000002"));
    assert!(place("r00000002") < place("r00000010"));
    for cell in [
        r#"<td class="c-type"><span class="badge border text-body type-badge" style="background-color: azure">software</span></td>"#,
        r#"<td class="c-title has-pop">First</td>"#,
        r#"<td class="c-component">gui</td>"#,
        ">menu</span>",
    ] {
        place(cell);
    }
}

#[tokio::test]
async fn the_requirements_page_has_no_submenu() {
    let (_, _, page) = get("requirements-no-submenu", "/requirements").await;
    assert!(!page.contains("Requirements views"));
    for path in ["/requirements/filter", "/requirements/list"] {
        let (status, _, _) = get("requirements-no-views", path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn the_filter_bar_is_between_the_title_and_the_column_headers() {
    let (_, _, page) = get("requirements-filter-bar", "/requirements").await;
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    // Three rows, each with a cell for every column.
    assert_eq!(page.matches(r#"<tr class="filter-bar">"#).count(), 3);
    let bar = &page[place(r#"<tr class="filter-bar">"#)..place(r#"data-sort="r">Index"#)];
    assert_eq!(bar.matches("<td>").count(), 15, "{bar}");
    assert!(place("<h1>Requirements</h1>") < place(r#"<tr class="filter-bar">"#));
    // The top row holds the values of Type, Component and Labels; the second
    // row the chosen values, empty at first; the third row the filter in
    // words.
    let order = [
        "filter-type",
        "filter-component",
        "filter-label",
        "chosen-type",
        "chosen-component",
        "chosen-label",
        "english-type",
        "english-component",
        "english-label",
    ]
    .map(|id| place(&format!(r#"id="{id}""#)));
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(order[8] < place(r#"data-sort="r">Index"#));
    for id in ["chosen-type", "chosen-component", "chosen-label"] {
        place(&format!(r#"<div class="filter-box" id="{id}"></div>"#));
    }
    for id in ["english-type", "english-component", "english-label"] {
        place(&format!(r#"<div class="filter-english" id="{id}"></div>"#));
    }
    // Clear all, in orange, is in the second row above Index, hidden until
    // a value is chosen.
    let clear = place(
        r#"<td><button type="button" class="btn btn-sm clear-all d-none" id="clear-all">clear all</button></td>"#,
    );
    assert!(order[2] < clear && clear < order[3]);
    place(".clear-all { background-color: orange;");
    // Values joined with Ctrl are boxed in black.
    place(".filter-group { display: inline-flex;");
    place("border: 1px solid #000; border-radius: var(--bs-border-radius); cursor: pointer; }");
    let [types, components, labels, ..] = order;
    // The types in use, alphabetically, in their colored boxes, as buttons.
    let service = place(
        r#"<button type="button" class="badge border text-body type-badge filter-option" style="background-color: lightgoldenrodyellow" data-column="type" data-value="service" data-order="1">service</button>"#,
    );
    let software =
        place(r#"data-column="type" data-value="software" data-order="2">software</button>"#);
    assert!(types < service && service < software && software < components);
    assert!(!page.contains(">interface</button>"));
    // The components in black outlined boxes, then (none) since some
    // requirements have no component.
    let gui = place(
        r#"class="badge component-badge filter-option" data-column="component" data-value="gui" data-order="1">gui</button>"#,
    );
    let none = place(
        r#"class="badge none-badge filter-option" data-column="component" data-value="" data-order="2">(none)</button>"#,
    );
    assert!(components < gui && gui < none && none < labels);
    place(
        ".component-badge { color: #000; background-color: transparent; border: 1px solid #000; }",
    );
    // The labels in their blue boxes, then (none).
    let menu = place(
        r#"class="badge label-badge filter-option" data-column="label" data-value="menu" data-order="1">menu</button>"#,
    );
    let none = place(r#"data-column="label" data-value="" data-order="2">(none)</button>"#);
    assert!(labels < menu && menu < none);
    // Chosen values are green or red, with white text.
    place(".filter-option.include { background-color: var(--bs-success) !important;");
    place(".filter-option.exclude { background-color: var(--bs-danger) !important;");
    // The values wrap within their column, with no outline around them.
    place(".filter-box { display: flex; flex-wrap: wrap; gap: 0.25rem; }");
    assert!(!page.contains("border: 1px solid var(--bs-border-color); border-radius"));
    place(
        r#"<p id="none-shown" class="text-body-secondary d-none">No requirement matches the filter.</p>"#,
    );
}

/// The columns have set starting widths that add up to the width of the
/// table, and each header has an edge to drag.
#[tokio::test]
async fn the_columns_start_with_set_widths_and_can_be_resized() {
    let (_, _, page) = get("requirements-widths", "/requirements").await;
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    let widths = [
        ("r", 8),
        ("type", 9),
        ("title", 28),
        ("component", 10),
        ("label", 22),
    ];
    let cols: Vec<_> = (widths.iter())
        .map(|(column, rem)| {
            place(&format!(
                r#"<col data-column="{column}" style="width: {rem}rem">"#
            ))
        })
        .collect();
    assert!(cols.windows(2).all(|pair| pair[0] < pair[1]));
    let total: i32 = widths.iter().map(|(_, rem)| rem).sum();
    place(&format!(
        r#"<table class="table table-striped table-hover" id="requirements" style="width: {total}rem">"#
    ));
    place("#requirements { table-layout: fixed; border-collapse: separate; border-spacing: 0; }");
    assert_eq!(page.matches(r#"<span class="resize""#).count(), 5);
    let (_, _, script) = get("requirements-widths-js", "/static/requirements.js").await;
    assert!(script.contains("littler:widths:requirements"));
}

/// On the Requirements page only the list scrolls: the page is as tall as
/// the window, and the filter bar and column headers stay at the top.
#[tokio::test]
async fn only_the_requirements_list_scrolls() {
    let (_, _, page) = get("requirements-scroll", "/requirements").await;
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    place(r#"<body class="fixed-top-page">"#);
    place("body.fixed-top-page { height: 100vh; height: 100dvh; display: flex; flex-direction: column; }");
    place("#requirements-scroll { flex: 1; min-height: 0; overflow: auto; }");
    place("#requirements thead { position: sticky; top: 0; z-index: 2; }");
    // The table and the note are inside the scrolling area.
    let area = place(r#"<div id="requirements-scroll">"#);
    assert!(area < place(r#"<table class="table table-striped table-hover" id="requirements" "#));
    assert!(area < place(r#"<p id="none-shown""#));
    // Other pages scroll as a whole.
    let (_, _, projects) = get("projects-scroll", "/projects").await;
    assert!(projects.contains("<body>"));
}

/// Boxes are the size and weight of the text around them, on every page.
#[tokio::test]
async fn boxes_are_the_size_and_weight_of_the_text() {
    let rule = ".badge { --bs-badge-font-size: 1em; --bs-badge-font-weight: normal; --bs-badge-padding-y: 0.1em; --bs-badge-padding-x: 0.4em; }";
    for path in ["/requirements", "/requirement/r00000002", "/projects"] {
        let (_, _, page) = get("boxes-size", path).await;
        assert!(page.contains(rule), "{path}");
    }
}

#[tokio::test]
async fn the_index_type_and_component_headers_sort() {
    let (_, _, page) = get("requirements-sort", "/requirements").await;
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    // At first the rows are sorted by index, A to Z.
    place(r#"<th scope="col" aria-sort="ascending"><button type="button""#);
    assert!(
        place(r#"data-sort="r">Index <span class="sort-arrow">&#9650;</span>"#)
            < place(r#"data-sort="type">Type"#)
    );
    assert!(
        place(r#"data-sort="type">Type"#) < place(r#"<th scope="col">Title<span class="resize""#)
    );
    place(r#"<script src="/static/requirements.js"></script>"#);
    assert!(
        place(r#"<th scope="col">Title<span class="resize""#)
            < place(r#"data-sort="component">Component"#)
    );
    place(r#"<th scope="col">Labels<span class="resize""#);
    assert_eq!(page.matches(r#"class="sort-arrow""#).count(), 3);
    // The rows carry the values they are sorted by.
    place(r#"<tr data-r="r00000002" data-type="service" data-component="gui">"#);
    place(r#"<tr data-r="r00000001" data-type="software" data-component="">"#);

    let (status, content_type, script) =
        get("requirements-sort-js", "/static/requirements.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/javascript"));
    assert!(script.contains("littler:sort:requirements"));
}

/// Labels are shown in dodgerblue, with white text, on both pages.
#[tokio::test]
async fn labels_are_dodgerblue_with_white_text() {
    let label = r#"<span class="badge label-badge me-1">menu"#;
    for path in ["/requirements", "/requirement/r00000002"] {
        let (_, _, page) = get("labels-blue", path).await;
        assert!(page.contains(label), "{path}: {page}");
        assert!(
            page.contains(".label-badge { background-color: dodgerblue; color: #fff; }"),
            "{path}"
        );
        assert!(!page.contains("text-bg-secondary"), "{path}");
    }
}

#[tokio::test]
async fn projects_are_listed_in_index_order() {
    let (status, _, page) = get("projects", "/projects").await;
    assert_eq!(status, StatusCode::OK);
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found"))
    };
    let link = |p: &str| {
        format!(
            r#"<td><a href="/project/{p}" class="badge index-badge p-index-badge">{p}</a></td>"#
        )
    };
    let gamma = r#"<td class="project-cell">Gamma</td>"#;
    assert!(place(&link("p000001")) < place(gamma));
    assert!(place(gamma) < place(&link("p000002")));
    assert!(place(&link("p000002")) < place(&link("p000010")));
    assert!(place(&link("p000010")) < place(r#"<td class="project-cell">Beta</td>"#));
    assert!(!page.contains("There are no projects."));
    // The p indexes are boxed like the r indexes, in a lighter gray.
    assert!(page.contains(".p-index-badge, .p-index-badge:visited, .p-index-badge:hover, .p-index-badge:focus { background-color: gainsboro; }"));
}

#[tokio::test]
async fn project_page_shows_the_requirements_as_a_numbered_outline() {
    let project = "config:\n  name: Outline\n\norganization:\n- r00000010:\n  - r00000001:\n    - r00000002\n";
    let orm = orm_with("project-page", "", &[("projects/p000003.yml", project)]);
    let (status, _, page) = get_from(orm, "/project/p000003").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains(
            r#"<h1 id="project" data-undo="/project/p000003/undo" data-redo="/project/p000003/redo"><span id="project-name">Outline</span></h1>"#
        ),
        "{page}"
    );
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    // Only the number is indented; the index and the title are in their own
    // columns, the same for every row.
    let rows = [
        ("1", "r00000010", "Tenth", "0rem"),
        ("1.1", "r00000001", "First", "1rem"),
        (
            "1.1.1",
            "r00000002",
            "&#60;b&#62;Second&#60;/b&#62;",
            "2rem",
        ),
    ];
    let mut last = 0;
    for (number, r, text, indent) in rows {
        let number = format!(
            r#"<span class="outline-number" style="padding-left: {indent}">{number}</span>"#
        );
        let number_at = page[last..].find(&number).unwrap() + last;
        let link = format!(
            r#"<div class="c-r"><a href="/requirement/{r}/p000003" class="badge index-badge has-pop">{r}</a></div>"#
        );
        let link_at = page[number_at..].find(&link).unwrap() + number_at;
        let title = format!(r#"<div class="c-title has-pop">{text}</div>"#);
        let text_at = page[link_at..].find(&title).unwrap() + link_at;
        last = text_at;
    }
    // Projects are part of the Projects menu.
    assert!(place(r#"nav-link active" href="/projects""#) > 0);
}

#[tokio::test]
async fn project_page_for_an_unknown_index_is_not_found() {
    for path in ["/project/p000099", "/project/p1", "/project/"] {
        let (status, _, page) = get("project-missing", path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(page.contains("Page not found"), "{path}");
    }
}

#[tokio::test]
async fn an_empty_project_says_so() {
    let (_, _, page) = get("project-empty", "/project/p000001").await;
    assert!(
        page.contains("This project has no requirements yet."),
        "{page}"
    );
}

#[tokio::test]
async fn projects_page_says_when_there_are_none() {
    let (status, _, page) = get_from(orm_with("no-projects", "", &[]), "/projects").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("There are no projects."));
    assert!(!page.contains("<table"));
}

#[tokio::test]
async fn text_from_the_files_is_not_treated_as_html() {
    let (_, _, page) = get("escape", "/requirements").await;
    assert!(page.contains("Second"));
    assert!(!page.contains("<b>Second</b>"));

    let (_, _, page) = get("escape-project", "/projects").await;
    assert!(page.contains("Alpha"));
    assert!(!page.contains("<i>Alpha</i>"));
}

/// Send an edit without using the network, as the requirement page's script
/// does. Returns the status and the answer.
async fn post(orm: &Orm, path: &str, form: &str, from_page: bool) -> (StatusCode, String) {
    let mut request =
        Request::post(path).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if from_page {
        request = request.header("x-littler-edit", "1");
    }
    let request = request.body(Body::from(form.to_string())).unwrap();
    let response = router(orm.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

const TEXT_FORM: &str = "type=software&title=New+%3Ctitle%3E&requirement=Line+one%0D%0ALine+two\
    &description=+&component=+cli+";

#[tokio::test]
async fn requirement_indexes_link_to_their_pages() {
    let (_, _, page) = get("index-links", "/requirements").await;
    assert!(
        page.contains(
            r#"<td><a href="/requirement/r00000001" class="badge index-badge has-pop">r00000001</a></td>"#
        ),
        "{page}"
    );
    assert!(!page.contains(r#"">First</a>"#), "{page}");
}

/// Requirement indexes are links in a lightgray box with a black outline.
#[tokio::test]
async fn requirement_indexes_are_in_gray_boxes() {
    let style = ".index-badge, .index-badge:visited, .index-badge:hover, .index-badge:focus { background-color: lightgray; color: #000; border: 1px solid #000; text-decoration: none; }";
    let (_, _, page) = get("index-boxes", "/requirements").await;
    assert!(page.contains(style), "{page}");
    assert!(page.contains(r#"<a href="/requirement/r00000001" class="badge index-badge has-pop">"#));
    // The project lists are checked in the tests of the project views.
}

#[tokio::test]
async fn requirement_page_shows_the_requirement() {
    let (status, _, page) = get("requirement-page", "/requirement/r00000002").await;
    assert_eq!(status, StatusCode::OK);
    // The second menu names the requirement, which is not a link; there is
    // no heading.
    assert!(page.contains(
        r#"<li class="nav-item submenu-name">Requirement <span id="index">r00000002</span></li>"#
    ));
    assert!(!page.contains("<h1"));
    // Changes are sent as they are made, and problems shown in a floating box.
    assert!(!page.contains("type=\"submit\" class=\"btn btn-primary\""));
    assert!(page.contains(r#"id="problem""#) && page.contains("position-fixed bottom-0"));
    // The title is escaped inside the box.
    assert!(
        page.contains(r#"value="&#60;b&#62;Second&#60;/b&#62;""#),
        "{page}"
    );
    assert!(page.contains(">The second.</textarea>"));
    // Each type, and the box, have the color of the type.
    assert!(page.contains(r#"<select id="type" name="type" form="text-form" class="form-select field-select" style="background-color: lightgoldenrodyellow" data-required>"#), "{page}");
    assert!(page.contains(
        r#"<option value="service" style="background-color: lightgoldenrodyellow" selected>"#
    ));
    assert!(page.contains(r#"<option value="interface" style="background-color: lavender">"#));
    assert!(page.contains(r#"<input type="hidden" name="label" value="menu">"#));
    assert!(page.contains(r#"<script src="/static/requirement.js"></script>"#));
    // Editing is from the Requirements part of the menu.
    assert!(page.contains(r#"nav-link active" href="/requirements""#));
}

#[tokio::test]
async fn requirement_page_for_an_unknown_index_is_not_found() {
    for path in ["/requirement/r00000099", "/requirement/r1", "/requirement/"] {
        let (status, _, page) = get("requirement-missing", path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(page.contains("Page not found"), "{path}");
    }
}

#[tokio::test]
async fn text_edits_change_the_requirement() {
    let orm = orm("edit-text", "");
    let (status, answer) = post(&orm, "/requirement/r00000002/text", TEXT_FORM, true).await;
    assert_eq!((status, answer.as_str()), (StatusCode::OK, ""));

    let r = "r00000002".parse().unwrap();
    let changed = orm.requirement(r).await.unwrap().unwrap();
    assert_eq!(changed.kind, "software");
    assert_eq!(changed.title(), "New <title>");
    assert_eq!(changed.requirement, "Line one\nLine two");
    assert_eq!(changed.field("description"), "");
    assert_eq!(changed.component, "cli");
    // The labels are a separate part.
    assert!(changed.labels.contains("menu"));

    let (_, _, page) = get_from(orm, "/requirements").await;
    assert!(page.contains("New &#60;title&#62;"), "{page}");
}

#[tokio::test]
async fn text_edits_are_written_to_the_files() {
    let orm = orm("edit-write", "");
    post(&orm, "/requirement/r00000002/text", TEXT_FORM, true).await;
    orm.write_changes().await.unwrap();
    // The type changed, so both files are written.
    let files = root("edit-write").join("requirements/requirements");
    let service = std::fs::read_to_string(files.join("service.yml")).unwrap();
    let software = std::fs::read_to_string(files.join("software.yml")).unwrap();
    assert!(
        !service.contains("r00000002") && service.contains("r00000010"),
        "{service}"
    );
    assert!(
        software.contains("r00000002:\n  type: software\n  title: New <title>\n"),
        "{software}"
    );
}

#[tokio::test]
async fn the_type_must_be_configured() {
    let orm = orm("edit-type", "");
    let (status, answer) = post(&orm, "/requirement/r00000002/text", "type=other", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The type `other` is not configured."
        )
    );
}

#[tokio::test]
async fn only_the_fields_sent_are_changed() {
    let orm = orm("edit-some", "");
    let r = "r00000002".parse().unwrap();
    let before = orm.requirement(r).await.unwrap().unwrap();
    let (status, _) = post(
        &orm,
        "/requirement/r00000002/text",
        "title=+Only+this+",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let after = orm.requirement(r).await.unwrap().unwrap();
    assert_eq!(after.title(), "Only this");
    assert_eq!(
        (after.kind, after.requirement, after.labels),
        (before.kind, before.requirement, before.labels)
    );

    // Nothing sent, nothing changed.
    let (status, _) = post(&orm, "/requirement/r00000002/text", "", true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        orm.requirement(r)
            .await
            .unwrap()
            .unwrap()
            .title()
            .to_string(),
        "Only this"
    );
}

#[tokio::test]
async fn invalid_text_edits_change_nothing() {
    let orm = orm("edit-invalid", "");
    let r = "r00000002".parse().unwrap();
    let before = orm.requirement(r).await.unwrap();
    for (form, expected) in [
        (
            "title=New&requirement=+%0D%0A",
            "The requirement must not be empty.",
        ),
        ("type=+", "The type must not be empty."),
    ] {
        let (status, answer) = post(&orm, "/requirement/r00000002/text", form, true).await;
        assert_eq!(
            (status, answer.as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, expected)
        );
    }
    assert_eq!(orm.requirement(r).await.unwrap(), before);
}

#[tokio::test]
async fn labels_are_added_and_removed() {
    let orm = orm("edit-labels", "");
    let add = "/requirement/r00000002/labels/add";
    let (status, part) = post(&orm, add, "label=+alpha+", true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        part.contains(r#"value="alpha""#) && part.contains(r#"value="menu""#),
        "{part}"
    );
    assert!(!part.contains("<html"));

    let (status, answer) = post(&orm, add, "label=menu", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The requirement already has this label."
        )
    );
    let (status, _) = post(&orm, add, "label=+", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let remove = "/requirement/r00000002/labels/remove";
    post(&orm, remove, "label=menu", true).await;
    let (status, part) = post(&orm, remove, "label=alpha", true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(part.contains("No labels."), "{part}");
    let r = "r00000002".parse().unwrap();
    assert!(orm.requirement(r).await.unwrap().unwrap().labels.is_empty());
}

#[tokio::test]
async fn edits_only_come_from_the_page() {
    let orm = orm("edit-header", "");
    let r = "r00000002".parse().unwrap();
    let before = orm.requirement(r).await.unwrap();
    for (path, form) in [
        ("/requirement/r00000002/text", TEXT_FORM),
        ("/requirement/r00000002/labels/add", "label=x"),
        ("/requirement/r00000002/labels/remove", "label=menu"),
    ] {
        let (status, _) = post(&orm, path, form, false).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(orm.requirement(r).await.unwrap(), before);
}

#[tokio::test]
async fn edits_to_an_unknown_requirement_are_not_found() {
    let orm = orm("edit-missing", "");
    for (path, form) in [
        ("/requirement/r00000099/text", TEXT_FORM),
        ("/requirement/r9/labels/add", "label=x"),
    ] {
        let (status, _) = post(&orm, path, form, true).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn pages_lead_to_the_problems_until_they_are_acknowledged() {
    let router = router(orm_with_problems("acknowledge"));
    for path in [
        "/",
        "/requirements",
        "/requirement/r00000001",
        "/projects",
        "/no/such/page",
    ] {
        let (status, headers, _) = send(&router, get_request(path)).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{path}");
        assert_eq!(headers[header::LOCATION], "/problems", "{path}");
    }
    // Edits are refused, with a message the page's script can show.
    let edit = Request::post("/requirement/r00000001/labels/add")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header("x-littler-edit", "1")
        .body(Body::from("label=x"))
        .unwrap();
    let (status, _, answer) = send(&router, edit).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(answer.contains("acknowledged"));
    // The built-in files still load.
    let (status, _, _) = send(&router, get_request("/static/bootstrap.min.css")).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, page) = send(&router, get_request("/problems")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("error: requirement r00000099 does not exist"),
        "{page}"
    );
    assert!(
        page.contains("warning: more than one `name` parameter"),
        "{page}"
    );
    assert!(page.contains("1 error and 1 warning found."));
    assert!(page.contains(r#"<a href="vscode://file/"#));
    assert!(page.contains("p000001.yml:5:3</a>"), "{page}");
    assert!(page.contains(r#"action="/problems/acknowledge""#));
    assert!(page.contains(">I understand these problems may be overwritten.</button>"));
    // No way around the page.
    assert!(!page.contains(r#"href="/requirements""#));

    let (status, headers, _) = send(
        &router,
        Request::post("/problems/acknowledge")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers[header::LOCATION], "/");
    for path in ["/", "/requirements", "/requirement/r00000001", "/projects"] {
        let (status, _, _) = send(&router, get_request(path)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    // The problems can still be read, now with the menu and no button.
    let (_, _, page) = send(&router, get_request("/problems")).await;
    assert!(page.contains("1 error and 1 warning found."));
    assert!(page.contains(r#"href="/requirements""#));
    assert!(!page.contains("/problems/acknowledge"));
}

#[tokio::test]
async fn acknowledging_writes_the_missing_default_files() {
    let router = router(orm_with_problems("acknowledge-writes"));
    let folder = root("acknowledge-writes").join("requirements");
    let config = folder.join("config/config.toml");
    let environment = folder.join("requirements/environment.yml");
    let service = folder.join("requirements/service.yml");
    std::fs::remove_file(&config).unwrap();
    std::fs::remove_file(&environment).unwrap();
    std::fs::write(&service, "kept").unwrap();

    send(
        &router,
        Request::post("/problems/acknowledge")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let written = std::fs::read_to_string(&config).unwrap();
    assert!(written.contains("[server]\nport = 3000\n"), "{written}");
    assert_eq!(std::fs::read_to_string(&environment).unwrap(), "");
    // Files that exist are not changed.
    assert_eq!(std::fs::read_to_string(&service).unwrap(), "kept");
}

#[tokio::test]
async fn pages_open_straight_away_without_problems() {
    let (status, _, page) = get("no-problems", "/problems").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("No problems found."));
    assert!(!page.contains("/problems/acknowledge"));
}

#[tokio::test]
async fn every_page_has_the_menu() {
    for (path, expected) in [
        ("/", StatusCode::OK),
        ("/requirements", StatusCode::OK),
        ("/projects", StatusCode::OK),
        ("/requirement/r00000001", StatusCode::OK),
        ("/no/such/page", StatusCode::NOT_FOUND),
    ] {
        let (status, _, page) = get("menu", path).await;
        assert_eq!(status, expected, "{path}");
        assert!(
            page.contains(
                r#"<a class="navbar-brand" href="/" title="littleR"><img src="/static/logo.png" alt="littleR"></a>"#
            ),
            "{path}"
        );
        assert!(
            page.contains(r#"<link rel="icon" type="image/png" href="/static/logo.png">"#),
            "{path}"
        );
        assert!(
            page.contains(r#"href="/requirements">Requirements</a>"#),
            "{path}"
        );
        assert!(page.contains(r#"href="/projects">Projects</a>"#), "{path}");
    }
}

#[tokio::test]
async fn pages_use_only_built_in_files() {
    for path in ["/requirements", "/requirement/r00000001"] {
        let (_, _, page) = get("offline", path).await;
        assert!(page.contains(r#"href="/static/bootstrap.min.css""#));
        assert!(
            !page.contains("http://") && !page.contains("https://"),
            "{path}"
        );
    }
    let (_, _, page) = get("offline", "/requirements").await;
    assert!(page.contains(r#"href="/static/bootstrap.min.css""#));
    assert!(!page.contains("http://") && !page.contains("https://"));

    // The logo is a PNG image, the one the Python littleR used.
    let router = router(orm("logo", ""));
    let response = router
        .oneshot(get_request("/static/logo.png"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    let logo = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(logo.starts_with(b"\x89PNG\r\n\x1a\n"));

    let (status, content_type, css) = get("css", "/static/bootstrap.min.css").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/css"));
    assert!(css.contains("Bootstrap"));

    let (status, content_type, script) = get("js", "/static/requirement.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/javascript"));
    assert!(script.contains("x-littler-edit"));
}

#[tokio::test]
async fn server_answers_on_the_local_address() {
    let server = Server::new(orm("run", "[server]\nport = 0")).await.unwrap();
    let url = server.url();
    let address = url
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    tokio::spawn(server.run());

    let mut stream = tokio::net::TcpStream::connect(&address).await.unwrap();
    let request = format!("GET / HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK"));
    assert!(response.contains("<h1>littleR</h1>"));
}

#[tokio::test]
async fn server_uses_the_configured_port_and_reports_it_taken() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap();
    let config = format!("[server]\nport = {}", address.port());
    match Server::new(orm("taken", &config)).await {
        Err(Error::Bind { address: tried, .. }) => assert_eq!(tried, address),
        Err(e) => panic!("unexpected error: {e}"),
        Ok(_) => panic!("the port should be taken"),
    }
}

#[tokio::test]
async fn undo_and_redo_work_on_the_page_they_are_sent_from() {
    let orm = orm("undo", "");
    post(&orm, "/requirement/r00000002/text", "title=One", true).await;
    post(&orm, "/requirement/r00000001/text", "title=Elsewhere", true).await;
    post(
        &orm,
        "/requirement/r00000002/labels/add",
        "label=alpha",
        true,
    )
    .await;

    let (status, answer) = post(&orm, "/requirement/r00000002/undo", "", true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(answer.contains(r#""note":"Undone.""#), "{answer}");
    assert!(
        answer.contains(r#""type":"service""#) && answer.contains(r#""title":"One""#),
        "{answer}"
    );
    assert!(
        !answer.contains("alpha") && answer.contains(r#"value=\"menu\""#),
        "{answer}"
    );

    let (_, answer) = post(&orm, "/requirement/r00000002/undo", "", true).await;
    assert!(answer.contains(r#""title":"<b>Second</b>""#), "{answer}");
    let (_, answer) = post(&orm, "/requirement/r00000002/undo", "", true).await;
    assert_eq!(
        answer,
        r#"{"note":"Nothing to undo on this page.","fields":null,"labels":null}"#
    );
    // The change made on another page stays.
    let first = orm
        .requirement("r00000001".parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.title(), "Elsewhere");

    let (_, answer) = post(&orm, "/requirement/r00000002/redo", "", true).await;
    assert!(
        answer.contains(r#""note":"Redone.""#) && answer.contains(r#""title":"One""#),
        "{answer}"
    );
    post(&orm, "/requirement/r00000002/text", "title=Two", true).await;
    let (_, answer) = post(&orm, "/requirement/r00000002/redo", "", true).await;
    assert!(answer.contains("Nothing to redo on this page."), "{answer}");

    // Like edits, undo only comes from the page.
    let (status, _) = post(&orm, "/requirement/r00000002/undo", "", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn requirement_page_explains_undo() {
    let (_, _, page) = get("undo-page", "/requirement/r00000002").await;
    assert!(
        page.contains(r#"data-undo="/requirement/r00000002/undo""#),
        "{page}"
    );
    assert!(page.contains(r#"data-redo="/requirement/r00000002/redo""#));
    assert!(page.contains("Ctrl+Z undoes a change made on this page"));
    // What an undo changed is purple, and what it removed deep red.
    assert!(page.contains(".undo-added { color: #6f42c1; }"));
    assert!(page.contains(".undo-removed { color: #8b0000; text-decoration: line-through; }"));
}

/// A project holding only r00000010, as p000003.
fn orm_with_one_requirement(test: &str) -> Orm {
    let project = "config:\n  name: Small\n\norganization:\n- r00000010\n";
    orm_with(test, "", &[("projects/p000003.yml", project)])
}

#[tokio::test]
async fn project_views_are_chosen_in_a_submenu() {
    let views = [
        ("/project/p000003", "Organize"),
        ("/project/p000003/config", "Config"),
        ("/project/p000003/add-remove", "Add/Remove"),
    ];
    for (path, label) in views {
        let (status, _, page) = get_from(orm_with_one_requirement("views"), path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        // Each view is a link of the submenu, and the one shown is marked.
        for (other, other_label) in views {
            let marked = if other == path {
                r#" active" aria-current="page""#
            } else {
                "\""
            };
            let link = format!(r#"<a class="nav-link{marked} href="{other}">{other_label}</a>"#);
            assert!(page.contains(&link), "{path}: {link} not found in {page}");
        }
        // The outline is on every view.
        assert!(
            page.contains(r#"<a href="/requirement/r00000010/p000003""#),
            "{path}"
        );
        let editing = page.contains(
            r#"<input id="config-name" name="name" form="config-form" class="form-control" value="Small" data-indexes="rp" data-required data-refuse="empty">"#,
        );
        assert_eq!(editing, label == "Config", "{path}");
        let adding = page.contains(r#"<div id="available""#);
        assert_eq!(adding, label == "Add/Remove", "{path}");
    }
}

#[tokio::test]
async fn the_add_remove_view_has_two_lists_with_the_filter_bar_between() {
    let (_, _, page) = get_from(
        orm_with_one_requirement("add-view"),
        "/project/p000003/add-remove",
    )
    .await;
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    // The page fills the window: the requirements in the project, the line
    // that shares the room, the filter bar, and the requirements not in it.
    place(r#"<body class="fixed-top-page">"#);
    let order = [
        r#"<div id="in-area" class="list-area">"#,
        r#"<div id="outline" class="removing""#,
        r#"<div id="splitter""#,
        r#"<div id="filter-bar""#,
        r#"<div id="out-area" class="list-area">"#,
        r#"<div id="available" data-add="/project/p000003/add-remove">"#,
    ]
    .map(&place);
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    let (top, bottom) = page.split_at(order[3]);
    let (bar, bottom) = bottom.split_at(order[4] - order[3]);
    // Each list has its own column headers, both with labels.
    assert_eq!(top.matches(r#"<div class="pgrid pheader"#).count(), 1);
    assert_eq!(bottom.matches(r#"<div class="pgrid pheader"#).count(), 1);
    assert!(top.contains(r#"<div class="c-label">Labels"#));
    assert!(bottom.contains(r#"<div class="c-label">Labels"#));
    // Only the upper list's headers say Number.
    assert!(top.contains(r#"<div class="c-number">Number<span class="resize""#));
    assert!(bottom.contains(r#"<div class="c-number"><span class="resize""#));
    // The requirements not in the project have a handle, to drag them into
    // the project.
    assert!(bottom.contains(r#"<div class="c-handle"><span class="outline-handle" title="Drag into the project to add it there""#));
    // The requirements in the project have a minus.
    assert!(top.contains(r#"<a href="/requirement/r00000010/p000003""#));
    assert!(top.contains(r#"aria-label="Remove r00000010 from the project">&minus;</button>"#));
    // The filter bar holds the values of every requirement, also those in the
    // project: r00000010 is the only one with no component.
    for value in [
        r#"data-value="service""#,
        r#"data-value="software""#,
        r#"data-value="gui""#,
        r#"data-value="menu""#,
    ] {
        assert!(bar.contains(value), "{value}");
    }
    assert!(bar.contains(r#"data-column="component" data-value="" data-order="2">(none)</button>"#));
    assert!(bar.contains(r#"<div class="c-clear"><button type="button" class="btn btn-sm clear-all d-none" id="clear-all">clear all</button></div>"#));
    assert!(page.contains(".c-clear { grid-column: 1 / span 4; }"));
    // The requirements not in the project, sorted by r index, each with a
    // plus and what the filter needs.
    assert!(!bottom.contains("r00000010"), "{bottom}");
    let at = |text: &str| {
        bottom
            .find(text)
            .unwrap_or_else(|| panic!("{text} not found in {bottom}"))
    };
    assert!(
        at(
            r#"<div class="available-row pgrid prow" data-r="r00000001" data-type="software" data-component="">"#
        ) < at(r#"data-r="r00000002" data-type="service" data-component="gui">"#)
    );
    assert!(
        at(r#"aria-label="Add r00000001 to the project">+</button>"#)
            < at(
                r#"<a href="/requirement/r00000001" class="badge index-badge has-pop">r00000001</a>"#
            )
    );
    at(
        r#"<div class="c-type"><span class="badge border text-body type-badge" style="background-color: azure">software</span></div>"#,
    );
    at(r#"<div class="c-title has-pop">First</div>"#);
    place(".prow > .c-title { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; overflow-wrap: normal; }");
    at("&#60;b&#62;Second&#60;/b&#62;");
    at(r#"<div class="c-label"><span class="badge label-badge me-1">menu</span></div>"#);
    place(r#"<script src="/static/filter.js"></script>"#);
    let (status, content_type, script) = get("filter-js", "/static/filter.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/javascript"));
    assert!(script.contains("function setupFilterBar"));
    // The filter in words shows the values as bold words, not boxes.
    assert!(script.contains(r#"document.createElement("strong")"#));
}

#[tokio::test]
async fn an_unknown_project_view_is_not_found() {
    for path in [
        "/project/p000003/other",
        "/project/p000003/edit",
        "/project/p000003/add",
        "/project/p000099/config",
        "/project/p000099/add-remove",
    ] {
        let (status, _, _) = get_from(orm_with_one_requirement("view-missing"), path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn the_project_name_is_edited_and_written() {
    let test = "project-name";
    let orm = orm_with_one_requirement(test);
    let (status, _) = post(&orm, "/project/p000003/config", "name=+New+name+", true).await;
    assert_eq!(status, StatusCode::OK);
    let (status, answer) = post(&orm, "/project/p000003/config", "name=+", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The project needs a name."
        )
    );
    let (status, _) = post(&orm, "/project/p000003/config", "name=Other", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, answer) = post(&orm, "/project/p000099/config", "name=Other", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (StatusCode::NOT_FOUND, "The project does not exist.")
    );

    orm.write_changes().await.unwrap();
    let file =
        std::fs::read_to_string(root(test).join("requirements/projects/p000003.yml")).unwrap();
    assert_eq!(
        file,
        "config:\n  name: New name\n\norganization:\n- r00000010\n"
    );
}

#[tokio::test]
async fn a_requirement_is_added_at_the_end_of_the_project() {
    let test = "project-add";
    let orm = orm_with_one_requirement(test);
    let (status, answer) = post(&orm, "/project/p000003/add-remove", "r=r00000002", true).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    // The answer has the outline, now ending with it, and the list without it.
    let (outline, available) = answer.split_once(r#""available":"#).unwrap();
    assert!(
        outline.find("r00000010").unwrap() < outline.find("r00000002").unwrap(),
        "{outline}"
    );
    assert!(outline.contains(">2<"), "{outline}");
    assert!(
        available.contains("r00000001") && !available.contains("r00000002"),
        "{available}"
    );

    let (status, answer) = post(&orm, "/project/p000003/add-remove", "r=r00000002", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "r00000002 is already in this project."
        )
    );
    let (status, _) = post(&orm, "/project/p000003/add-remove", "r=r00000099", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = post(&orm, "/project/p000003/add-remove", "r=r00000001", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A requirement dragged into the outline is added where it was dropped,
    // in one change.
    let (status, answer) = post(
        &orm,
        "/project/p000003/add-remove",
        "r=r00000001&under=r00000010",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        answer.contains(r#"padding-left: 1rem\">1.1</span>"#),
        "{answer}"
    );
    orm.write_changes().await.unwrap();
    assert!(
        std::fs::read_to_string(root(test).join("requirements/projects/p000003.yml"))
            .unwrap()
            .ends_with("organization:\n- r00000010:\n  - r00000001\n- r00000002\n")
    );
    post(&orm, "/project/p000003/undo", "", true).await;

    // Once every requirement is in, the list says so.
    let (_, answer) = post(&orm, "/project/p000003/add-remove", "r=r00000001", true).await;
    assert!(
        answer.contains("Every requirement is in this project."),
        "{answer}"
    );

    orm.write_changes().await.unwrap();
    let file =
        std::fs::read_to_string(root(test).join("requirements/projects/p000003.yml")).unwrap();
    assert!(
        file.ends_with("organization:\n- r00000010\n- r00000002\n- r00000001\n"),
        "{file}"
    );
}

#[tokio::test]
async fn project_changes_are_undone_on_any_view_of_the_project() {
    let orm = orm_with_one_requirement("project-undo");
    post(&orm, "/project/p000003/config", "name=Renamed", true).await;
    post(&orm, "/project/p000003/add-remove", "r=r00000001", true).await;
    // A change to a requirement is on another page.
    post(&orm, "/requirement/r00000002/text", "title=Elsewhere", true).await;

    let (status, answer) = post(&orm, "/project/p000003/undo", "", true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        answer.contains(r#""note":"Undone.""#) && answer.contains(r#""name":"Renamed""#),
        "{answer}"
    );
    assert!(
        !answer
            .split_once(r#""available":"#)
            .unwrap()
            .0
            .contains("r00000001"),
        "{answer}"
    );
    let (_, answer) = post(&orm, "/project/p000003/undo", "", true).await;
    assert!(answer.contains(r#""name":"Small""#), "{answer}");
    let (_, answer) = post(&orm, "/project/p000003/undo", "", true).await;
    assert_eq!(
        answer,
        r#"{"note":"Nothing to undo on this project.","name":null,"parts":null}"#
    );
    let second = orm
        .requirement("r00000002".parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second.title(), "Elsewhere");

    let (_, answer) = post(&orm, "/project/p000003/redo", "", true).await;
    assert!(
        answer.contains(r#""note":"Redone.""#) && answer.contains(r#""name":"Renamed""#),
        "{answer}"
    );
    let (status, _) = post(&orm, "/project/p000003/undo", "", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn project_page_explains_undo_and_has_its_script() {
    let (_, _, page) = get_from(
        orm_with_one_requirement("project-undo-page"),
        "/project/p000003",
    )
    .await;
    assert!(
        page.contains(r#"data-undo="/project/p000003/undo""#),
        "{page}"
    );
    assert!(page.contains(r#"data-redo="/project/p000003/redo""#));
    assert!(page.contains("Ctrl+Z undoes a change made on this project's views"));
    assert!(page.contains(r#"<script src="/static/project.js"></script>"#));
    let (status, content_type, script) = get("project-js", "/static/project.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/javascript"));
    assert!(script.contains("x-littler-edit"));
}

/// A project p000004 holding r00000010 > r00000001, then r00000002.
fn orm_with_a_branch(test: &str) -> Orm {
    let project =
        "config:\n  name: Branch\n\norganization:\n- r00000010:\n  - r00000001\n- r00000002\n";
    orm_with(test, "", &[("projects/p000004.yml", project)])
}

fn project_file(test: &str) -> String {
    std::fs::read_to_string(root(test).join("requirements/projects/p000004.yml")).unwrap()
}

#[tokio::test]
async fn each_view_has_its_own_outline_controls() {
    for (path, organizing, removing) in [
        ("/project/p000004", true, false),
        ("/project/p000004/config", false, false),
        ("/project/p000004/add-remove", false, true),
    ] {
        let (_, _, page) = get_from(orm_with_a_branch("controls"), path).await;
        let class = match (organizing, removing) {
            (true, _) => r#" class="organizing""#,
            (_, true) => r#" class="removing""#,
            _ => "",
        };
        assert!(
            page.contains(&format!(
                r#"<div id="outline"{class} data-project="p000004""#
            )),
            "{path}"
        );
        // The rows carry what the script needs, in the order shown: the
        // minus and the chevron share the first column, then the number,
        // then the handle in its own column, not indented.
        let place = |text: &str| {
            page.find(text)
                .unwrap_or_else(|| panic!("{text} not found in {path}"))
        };
        let row = place(r#"data-r="r00000010" data-depth="0""#);
        let find = |text: &str| {
            row + page[row..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} not found in {path}"))
        };
        let toggle = find(r#"class="outline-toggle""#);
        let handle = find(
            r#"<div class="c-handle"><span class="outline-handle" title="Drag to move" aria-hidden="true">&#9776;</span></div>"#,
        );
        let minus = find(r#"outline-remove remove-only"#);
        let number = find(r#"<span class="outline-number" style="padding-left: 0rem">1</span>"#);
        let link = find(r#"<a href="/requirement/r00000010/p000004""#);
        let title = find(r#"<div class="c-title has-pop">Tenth</div>"#);
        let kind = find(
            r#"<div class="c-type"><span class="badge border text-body type-badge" style="background-color: lightgoldenrodyellow">service</span></div>"#,
        );
        let component = find(r#"<div class="c-component"></div>"#);
        assert!(
            minus < toggle && toggle < number && number < handle,
            "{path}"
        );
        assert!(
            handle < link && link < kind && kind < title && title < component,
            "{path}"
        );
        // There is no remove button with text any more.
        assert!(!page.contains(">remove</button>"), "{path}");
        // Only a row with requirements below it can be collapsed.
        let leaf = place(r#"data-r="r00000002""#);
        assert!(page[leaf..].contains(r#"class="outline-toggle" disabled"#));
        let child = place(r#"data-r="r00000001""#);
        assert!(!page[row..child].contains(" disabled"));
    }
}

#[tokio::test]
async fn a_requirement_is_moved_with_its_branch() {
    let test = "project-move";
    let orm = orm_with_a_branch(test);
    let (status, answer) = post(
        &orm,
        "/project/p000004/move",
        "r=r00000010&before=r00000002",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (status, answer) = post(
        &orm,
        "/project/p000004/move",
        "r=r00000002&before=r00000010",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    // The answer is the new outline.
    assert!(
        answer.find("r00000002").unwrap() < answer.find("r00000010").unwrap(),
        "{answer}"
    );
    orm.write_changes().await.unwrap();
    assert!(
        project_file(test).ends_with("- r00000002\n- r00000010:\n  - r00000001\n"),
        "{}",
        project_file(test)
    );

    post(
        &orm,
        "/project/p000004/move",
        "r=r00000002&under=r00000001",
        true,
    )
    .await;
    post(&orm, "/project/p000004/move", "r=r00000001", true).await;
    orm.write_changes().await.unwrap();
    assert!(
        project_file(test).ends_with("- r00000010\n- r00000001:\n  - r00000002\n"),
        "{}",
        project_file(test)
    );

    // Not into its own branch, and only with the edit header.
    let (status, answer) = post(
        &orm,
        "/project/p000004/move",
        "r=r00000001&under=r00000002",
        true,
    )
    .await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "r00000001 cannot be moved into its own branch."
        )
    );
    let (status, _) = post(
        &orm,
        "/project/p000004/move",
        "r=r00000001&before=r00000010&under=r00000010",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = post(&orm, "/project/p000004/move", "r=r00000001", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A move is undone like any change.
    let (_, answer) = post(&orm, "/project/p000004/undo", "", true).await;
    assert!(answer.contains(r#""note":"Undone.""#), "{answer}");
    let project = orm
        .project("p000004".parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        project
            .indexes()
            .iter()
            .map(|r| r.number())
            .collect::<Vec<_>>(),
        [10, 1, 2]
    );
}

#[tokio::test]
async fn a_removed_requirement_leaves_the_ones_below_it() {
    let test = "project-remove";
    let orm = orm_with_a_branch(test);
    let (status, answer) = post(&orm, "/project/p000004/remove", "r=r00000010", true).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    orm.write_changes().await.unwrap();
    assert!(
        project_file(test).ends_with("organization:\n- r00000001\n- r00000002\n"),
        "{}",
        project_file(test)
    );
    // It stays a requirement; it is only out of the project.
    assert!(orm
        .requirement("r00000010".parse().unwrap())
        .await
        .unwrap()
        .is_some());
    let (status, answer) = post(&orm, "/project/p000004/remove", "r=r00000010", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "r00000010 is not in this project."
        )
    );
}

const LABEL_RULES: &str = "[field.requirements.labels]\ncase = \"lower\"\ndash-only = true\n";

#[tokio::test]
async fn new_labels_follow_the_label_rules() {
    let orm = orm("label-rules", LABEL_RULES);
    let (status, answer) = post(
        &orm,
        "/requirement/r00000002/labels/add",
        "label=Big+Deal%21",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(answer.contains(r#"value="big deal-""#), "{answer}");
    // A label that only differs in what the rules change is already there.
    let (status, answer) = post(
        &orm,
        "/requirement/r00000002/labels/add",
        "label=MENU",
        true,
    )
    .await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The requirement already has this label."
        )
    );
}

#[tokio::test]
async fn accepting_the_problems_makes_old_labels_follow_the_rules() {
    let test = "label-rules-accept";
    let interface =
        "r00000020:\n  type: interface\n  requirement: Twenty.\n  labels:\n  - Web/GUI\n";
    let orm = orm_with(
        test,
        LABEL_RULES,
        &[("requirements/interface.yml", interface)],
    );
    let label_warning = "the label `Web/GUI` of r00000020 does not follow the formatting rules";
    assert!(orm
        .problems()
        .await
        .unwrap()
        .iter()
        .any(|p| p.title == label_warning));
    let router = router(orm.clone());
    send(
        &router,
        Request::post("/problems/acknowledge")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    orm.write_changes().await.unwrap();
    let written =
        std::fs::read_to_string(root(test).join("requirements/requirements/interface.yml"))
            .unwrap();
    assert!(written.ends_with("  labels:\n  - web-gui\n"), "{written}");
}

#[tokio::test]
async fn pages_are_loaded_again_when_going_back() {
    let orm = orm("no-store", "");
    for path in [
        "/",
        "/requirements",
        "/projects",
        "/project/p000001",
        "/requirement/r00000001",
        "/no/such/page",
    ] {
        let (_, headers, page) = send(&router(orm.clone()), get_request(path)).await;
        assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{path}");
        assert!(
            page.contains("if (event.persisted) location.reload();"),
            "{path}"
        );
    }
}

/// The requirement page has a Delete button, which names the projects that
/// hold the requirement, for the confirmation.
#[tokio::test]
async fn a_requirement_page_has_a_delete_button() {
    let (_, _, page) = get_from(orm_with_a_branch("delete-button"), "/requirement/r00000010").await;
    assert!(page.contains(
        r#"<button type="button" id="delete" class="btn btn-sm delete-button" data-delete="/requirement/r00000010/delete" data-projects="p000004 Branch">Delete</button>"#
    ), "{page}");
    let (_, _, page) = get_from(orm_with("delete-none", "", &[]), "/requirement/r00000010").await;
    assert!(
        page.contains(r#"data-projects="">Delete</button>"#),
        "{page}"
    );
    let (_, _, script) = get("delete-script", "/static/requirement.js").await;
    assert!(script.contains("if (!confirm(message)) return;"));
    assert!(script.contains(
        r#"location.href = window.littlerCrumbs?.forget(index.textContent) ?? "/requirements";"#
    ));
}

/// Deleting takes the requirement out of its file and its projects, and
/// records the highest indexes ever used in the config file.
#[tokio::test]
async fn a_requirement_is_deleted() {
    let test = "delete";
    let orm = orm_with_a_branch(test);
    let path = "/requirement/r00000010/delete";
    let (status, _) = post(&orm, path, "", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post(&orm, path, "", true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = get_from(orm.clone(), "/requirement/r00000010").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, answer) = post(&orm, path, "", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (StatusCode::NOT_FOUND, "The requirement does not exist.")
    );
    // The requirement below it takes its place in the project.
    orm.write_changes().await.unwrap();
    assert_eq!(
        project_file(test),
        "config:\n  name: Branch\n\norganization:\n- r00000001\n- r00000002\n"
    );
    let config =
        std::fs::read_to_string(root(test).join("requirements/config/config.toml")).unwrap();
    assert!(
        config.ends_with("[index]\nlast-r = \"r00000010\"\nlast-p = \"p000004\"\n"),
        "{config}"
    );
}

/// The rNew item of the top menu, after Projects, opens the page for
/// creating a requirement, and is active there.
#[tokio::test]
async fn the_menu_has_an_r_new_item() {
    let item = |active: &str| {
        format!(
            r#"href="/config">Config</a>
        </li>
        <li class="nav-item">
          <a class="nav-link{active}" href="/requirement/new">rNew</a>"#
        )
    };
    for path in ["/", "/requirements", "/projects", "/requirement/r00000001"] {
        let (_, _, page) = get("r-new", path).await;
        assert!(page.contains(&item("")), "{path}: {page}");
    }
    let (_, _, page) = get("r-new", "/requirement/new").await;
    assert!(page.contains(&item(" active")), "{page}");
}

/// The page for creating a requirement has the fields of a requirement, the
/// first configured type chosen, the labels as on the requirement page, and a
/// Create button grayed out until the requirement is typed.
#[tokio::test]
async fn the_new_requirement_page_has_an_empty_form() {
    let (status, _, page) = get("new-page", "/requirement/new").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>New Requirement - littleR</title>"),
        "{page}"
    );
    assert!(page.contains("<h1>New Requirement</h1>"), "{page}");
    assert!(page.contains(r#"<option value="service" style="background-color: lightgoldenrodyellow" selected>service</option>"#), "{page}");
    assert!(page
        .contains(r#"<option value="software" style="background-color: azure">software</option>"#));
    for name in ["title", "requirement", "description", "component"] {
        assert!(page.contains(&format!(r#"name="{name}""#)), "{name}");
    }
    // The requirement is marked as required, and Create is grayed out at first.
    assert!(
        page.contains(r#"Requirement <span class="text-danger" title="Required">*</span></label>"#)
    );
    assert!(page.contains(r#"<button type="submit" form="new-requirement" id="create" class="btn btn-success" disabled>Create</button>"#));
    // Labels are added as on the requirement page.
    assert!(page.contains(r#"<div class="field-label">Labels</div>"#));
    assert!(page.contains(
        r#"<input id="new-label" class="form-control" placeholder="New label" data-indexes="r">"#
    ));
    assert!(!page.contains("unmet"));
    assert!(page.contains(r#"<script src="/static/new_requirement.js"></script>"#));
    let (status, content_type, script) = get("new-page", "/static/new_requirement.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/javascript"));
    assert!(script.contains("create.disabled = required.some((box) => !box.value.trim());"));
    assert!(script.contains(r#"body.set("labels", labels.join("\n"));"#));
}

/// Create adds the requirement with the next r index, and answers with it.
#[tokio::test]
async fn a_requirement_is_created() {
    let orm = orm("create", "");
    let form = "type=software&title=New&requirement=The+new+one.&labels=gui%0Aundo";
    let (status, _) = post(&orm, "/requirement/new", form, false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, answer) = post(
        &orm,
        "/requirement/new",
        "type=software&requirement=+",
        true,
    )
    .await;
    assert_eq!(
        (status, answer.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "Type the requirement.")
    );
    let (status, answer) = post(
        &orm,
        "/requirement/new",
        "type=other&requirement=One.",
        true,
    )
    .await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The type `other` is not configured."
        )
    );
    // The highest r index in the files is r00000010.
    let (status, answer) = post(&orm, "/requirement/new", form, true).await;
    assert_eq!((status, answer.as_str()), (StatusCode::OK, "r00000011"));
    let created = orm
        .requirement("r00000011".parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            created.kind.as_str(),
            created.title(),
            created.requirement.as_str()
        ),
        ("software", "New", "The new one.")
    );
    assert_eq!(
        created.labels,
        ["gui".to_string(), "undo".to_string()].into()
    );
    let (_, answer) = post(&orm, "/requirement/new", form, true).await;
    assert_eq!(answer, "r00000012");
}

/// The menus stay at the top of the window, and the top menu's item for the
/// current page is a darker band.
#[tokio::test]
async fn the_menus_stay_at_the_top() {
    let (_, _, page) = get("menus-stay", "/requirement/new").await;
    assert!(page.contains("body > header { position: sticky; top: 0; z-index: 1020; }"));
    assert!(page.contains(
        ".main-menu .navbar-nav .nav-link.active { background-color: var(--bs-secondary-bg); }"
    ));
    assert!(page.contains(
        r#"<nav class="navbar navbar-expand bg-body-tertiary border-bottom main-menu">"#
    ));
    assert!(page.contains(r#"setProperty("--menu-height""#));
}

/// The project page's second menu names the project, then Organize,
/// Add/Remove and Config; the heading holds only the name.
#[tokio::test]
async fn the_project_menu_names_the_project() {
    let (_, _, page) = get_from(orm_with_a_branch("project-menu"), "/project/p000004").await;
    let place = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} not found in {page}"))
    };
    let order = [
        r#"<li class="nav-item submenu-name">Project p000004</li>"#,
        r#"<li class="vr my-2" aria-hidden="true"></li>"#,
        r#"href="/project/p000004">Organize</a>"#,
        r#"href="/project/p000004/add-remove">Add/Remove</a>"#,
        r#"href="/project/p000004/config">Config</a>"#,
        r#"<span id="project-name">Branch</span></h1>"#,
    ]
    .map(place);
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(!page.contains("gainsboro\">p000004"));
}

/// The outline shows the labels on the organize and add/remove views; the
/// config view shows only the top level, without labels or chevrons. The
/// chevron is always shown, and turns down when its row is open.
#[tokio::test]
async fn the_outline_shows_labels_and_chevrons() {
    let project = "config:\n  name: Labels\n\norganization:\n- r00000010:\n  - r00000002\n";
    let orm = orm_with("outline-labels", "", &[("projects/p000003.yml", project)]);
    let (_, _, page) = get_from(orm, "/project/p000003").await;
    assert!(
        page.contains(
            r#"<div class="c-label"><span class="badge label-badge me-1">menu</span></div>"#
        ),
        "{page}"
    );
    assert!(page.contains(">&rsaquo;</button>"));
    assert!(
        page.contains(".outline-row:not(.collapsed) .outline-toggle { transform: rotate(90deg); }")
    );
    assert!(page
        .contains(r#"#lists.mode-config .outline-row:not([data-depth="0"]) { display: none; }"#));
    assert!(page.contains("#lists.mode-config .c-label { display: none; }"));
    assert!(page.contains("#lists.mode-config .outline-toggle { display: none; }"));
    assert!(page.contains(".outline-remove { margin-right: 1rem; }"));
    assert!(page.contains(":root { --c-ctl: 5.5rem;"));
    assert!(page.contains(r#"<script src="/static/popup.js"></script>"#));
    let (_, _, script) = get("project-js-chevron", "/static/project.js").await;
    assert!(script.contains("if (!organizing && !removing) return;"));
    // The drop line spans the whole row.
    assert!(script.contains(r#"dropLine.style.left = "0px";"#));
}

/// Resting on a title or an r index shows a pop-up with the type, the title
/// and the requirement.
#[tokio::test]
async fn titles_and_indexes_have_a_pop_up() {
    let (_, _, page) = get("pop-up", "/requirements").await;
    assert!(
        page.contains(r#"<td class="c-title has-pop">First</td>"#),
        "{page}"
    );
    assert!(page.contains(r#"<script src="/static/popup.js"></script>"#));
    let (status, content_type, script) = get("pop-up-js", "/static/popup.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/javascript; charset=utf-8");
    assert!(script.contains("const POPUP_DELAY_MS = 500;"));
    assert!(script.contains(r#"closest?.(".has-pop, a.index-badge")"#));
}

/// Delete is a faint button at the right end of the requirement page.
#[tokio::test]
async fn the_delete_button_is_faint_and_on_the_right() {
    let (_, _, page) = get("delete-faint", "/requirement/r00000002").await;
    assert!(page.contains(r#"<div class="mt-5 mb-3 d-flex justify-content-end">"#));
    assert!(page.contains("--bs-btn-color: lightcoral; --bs-btn-border-color: mistyrose;"));
}

/// On the add/remove view, the two lists and the filter bar scroll sideways
/// together.
#[tokio::test]
async fn the_add_remove_lists_scroll_sideways_together() {
    let (_, _, page) = get_from(
        orm_with_a_branch("scroll-together"),
        "/project/p000004/add-remove",
    )
    .await;
    assert!(page.contains("#lists.mode-add-remove #filter-bar { flex: none; overflow-x: hidden; }"));
    let (_, _, script) = get("scroll-together-js", "/static/project.js").await;
    assert!(script.contains(r#"["in-area", "filter-bar", "out-area"]"#));
    assert!(script.contains("other.scrollLeft = area.scrollLeft"));
}

/// Every page has an orange Exit button at the right end of the menu.
#[tokio::test]
async fn the_menu_has_an_exit_button() {
    let (_, _, page) = get("exit-button", "/requirements").await;
    assert!(page.contains(
        r#"<button type="button" id="exit" class="btn btn-sm exit-button" title="Stop littleR and close this tab">Exit</button>"#
    ));
    assert!(page.contains(
        ".exit-button { --bs-btn-bg: orange; --bs-btn-border-color: orange; --bs-btn-color: #000;"
    ));
    assert!(page.contains(r#"<script src="/static/exit.js"></script>"#));
    let (status, content_type, script) = get("exit-js", "/static/exit.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/javascript; charset=utf-8");
    assert!(script.contains("await window.littlerFlush?.();"));
    assert!(script.contains("window.close();"));
    assert!(script.contains("littleR has stopped."));
    // The editing pages send what they have not sent yet.
    for path in ["/static/requirement.js", "/static/project.js"] {
        let (_, _, script) = get("exit-flush", path).await;
        assert!(script.contains("window.littlerFlush = () => {"), "{path}");
    }
}

/// Exit is only taken from a littleR page, and stops the server, which
/// writes its changes first.
#[tokio::test]
async fn exit_stops_the_server() {
    let orm = orm("exit-run", "[server]\nport = 0");
    let (status, _) = post(&orm, "/exit", "", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let server = Server::new(orm).await.unwrap();
    let address = server
        .url()
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string();
    let running = tokio::spawn(server.run());
    let mut stream = tokio::net::TcpStream::connect(&address).await.unwrap();
    let request = format!(
        "POST /exit HTTP/1.1\r\nHost: {address}\r\nx-littler-edit: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 204"), "{response}");
    let stopped = tokio::time::timeout(std::time::Duration::from_secs(5), running).await;
    assert!(matches!(stopped, Ok(Ok(Ok(())))));
}

/// The rNew page keeps its draft for one run of the server.
#[tokio::test]
async fn the_new_requirement_page_keeps_a_draft() {
    let (_, _, page) = get("draft", "/requirement/new").await;
    let run = page
        .split(r#"data-run=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap()
        .to_string();
    assert!(!run.is_empty());
    let (_, _, other) = get("draft-other", "/requirement/new").await;
    assert!(!other.contains(&format!(r#"data-run="{run}""#)));
    let (_, _, script) = get("draft-js", "/static/new_requirement.js").await;
    assert!(script.contains(r#"const DRAFT_KEY = "littler:new-requirement";"#));
    assert!(script.contains("if (draft.run !== form.dataset.run) {"));
    assert!(script.contains("forgetDraft();\n      location.href"));
}

/// A requirement may not name a requirement in its requirement field, nor a
/// project anywhere; short r indexes in its other fields are written in full.
#[tokio::test]
async fn indexes_in_requirement_edits() {
    let orm = orm("named-indexes", "");
    let path = "/requirement/r00000002/text";
    let (status, message) = post(&orm, path, "requirement=See+r00000001.", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        message,
        "The requirement text must not name a requirement; name it in the description instead."
    );
    let (status, message) = post(&orm, path, "description=Part+of+p000001.", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        message,
        "A requirement must not name a project; p indexes belong in project fields."
    );
    let (status, _) = post(
        &orm,
        "/requirement/r00000002/labels/add",
        "label=p000001",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = post(
        &orm,
        "/requirement/new",
        "type=service&requirement=In+p000001.",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = post(&orm, path, "title=Like+r1+and+r99", true).await;
    assert_eq!(status, StatusCode::OK);
    let r2 = orm
        .requirement("r00000002".parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r2.title(), "Like r00000001 and r00000099");
}

/// The editing pages list the indexes typed in a box beside it.
#[tokio::test]
async fn editing_pages_list_indexes_beside_the_boxes() {
    for path in ["/requirement/r00000002", "/requirement/new"] {
        let (_, _, page) = get("index-columns", path).await;
        for field in ["title", "description", "component"] {
            assert!(
                page.contains(&format!(
                    r#"<div class="index-links" data-for="{field}"></div>"#
                )),
                "{path} {field}"
            );
        }
        assert!(!page.contains(r#"data-for="requirement""#), "{path}");
        assert!(
            page.contains(r#"<textarea id="requirement" name="requirement" form="#),
            "{path}"
        );
        assert!(page.contains(r#"<div id="known-indexes" data-r="r00000001 r00000002 r00000010" data-p="p000001 p000002 p000010" hidden></div>"#), "{path}");
        assert!(
            page.contains(r#"<script src="/static/indexes.js"></script>"#),
            "{path}"
        );
    }
    let (_, _, page) = get_from(orm_with_a_branch("name-column"), "/project/p000004/config").await;
    assert!(page.contains(r#"data-indexes="rp""#));
    assert!(page.contains(r#"<div class="index-links" data-for="config-name"></div>"#));
    let (status, content_type, script) = get("indexes-js", "/static/indexes.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/javascript; charset=utf-8");
    assert!(script.contains("window.littlerExpandNow = (box) => {"));
    assert!(script.contains(".index-links[data-for="));
    let (_, _, page) = get("index-missing-style", "/requirements").await;
    assert!(page.contains("background-color: mistyrose; border-color: lightcoral; color: #000; text-decoration: line-through; cursor: default; }"));
    assert!(page.contains(".index-links { flex: none; width: 14rem;"));
}

/// Where text is shown, its r indexes are boxed links, or red boxes if they
/// do not exist; a project's text also boxes p indexes.
#[tokio::test]
async fn shown_text_boxes_its_indexes() {
    let orm = orm_with_a_branch("shown-indexes");
    let (status, _) = post(
        &orm,
        "/requirement/r00000001/text",
        "title=After+r2+and+r9&component=r10",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let link = |r: &str| format!(r#"<a href="/requirement/{r}" class="badge index-badge">{r}</a>"#);
    let missing = r#"<span class="badge index-badge index-missing" title="No such requirement">r00000009</span>"#;
    let title = format!(r#"After {} and {missing}"#, link("r00000002"));
    let (_, _, page) = get_from(orm.clone(), "/requirements").await;
    assert!(
        page.contains(&format!(r#"<td class="c-title has-pop">{title}</td>"#)),
        "{page}"
    );
    assert!(page.contains(&format!(
        r#"<td class="c-component">{}</td>"#,
        link("r00000010")
    )));
    let (_, _, page) = get_from(orm.clone(), "/project/p000004").await;
    assert!(
        page.contains(&format!(r#"<div class="c-title has-pop">{title}</div>"#)),
        "{page}"
    );
    // The pop-up gets the title as HTML.
    let (_, _, answer) = get_from(orm.clone(), "/requirement/r00000001/summary").await;
    assert!(
        answer.contains(r#""html":"After <a href=\"/requirement/r00000002\" class=\"badge index-badge\">r00000002</a>"#),
        "{answer}"
    );
    let (_, answer) = post(&orm, "/project/p000004/config", "name=Branch+p4+r1", true).await;
    assert!(
        answer.contains(r#""name":"Branch p000004 r00000001""#),
        "{answer}"
    );
    let (_, _, page) = get_from(orm.clone(), "/projects").await;
    assert!(page.contains(r#"<td class="project-cell">Branch <a href="/project/p000004" class="badge index-badge p-index-badge">p000004</a> <a href="/requirement/r00000001" class="badge index-badge">r00000001</a></td>"#), "{page}");
    let (_, _, page) = get_from(orm, "/project/p000004").await;
    assert!(page.contains(r#"<span id="project-name">Branch <a href="/project/p000004""#));
}

/// Resting on any boxed link shows a pop-up: the server answers what it
/// shows of a requirement or a project.
#[tokio::test]
async fn boxed_links_have_a_pop_up_everywhere() {
    let orm = orm_with_a_branch("summaries");
    let (status, content_type, answer) =
        get_from(orm.clone(), "/requirement/r00000002/summary").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "application/json");
    assert_eq!(
        answer,
        r#"{"style":"background-color: lightgoldenrodyellow","fields":[{"kind":"type","label":"Type","text":"service","html":"service"},{"kind":"title","label":"Title","text":"<b>Second</b>","html":"&#60;b&#62;Second&#60;/b&#62;"},{"kind":"requirement","label":"Requirement","text":"The second.","html":"The second."}]}"#
    );
    let (_, _, answer) = get_from(orm.clone(), "/project/p000004/summary").await;
    assert_eq!(
        answer,
        r#"{"fields":[{"kind":"title","label":"Name","text":"Branch","html":"Branch"}],"count":3}"#
    );
    for path in [
        "/requirement/r00000099/summary",
        "/project/p000099/summary",
        "/requirement/x/summary",
    ] {
        let (status, _, _) = get_from(orm.clone(), path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    // The pop-up is on every page.
    for path in [
        "/requirement/r00000002",
        "/requirement/new",
        "/projects",
        "/requirements",
        "/project/p000004",
    ] {
        let (_, _, page) = get_from(orm.clone(), path).await;
        assert_eq!(
            page.matches(r#"<script src="/static/popup.js"></script>"#)
                .count(),
            1,
            "{path}"
        );
    }
    let (_, _, script) = get("popup-summary", "/static/popup.js").await;
    assert!(script.contains("`/${found[1]}/summary`"));
    // The type and select fields are boxes, those next to each other on one line.
    assert!(script.contains(r#"field.kind === "type" || field.kind === "select""#));
    assert!(script.contains(r#"badge.className = "badge component-badge";"#));
    // A missing index keeps its look under the cursor.
    let (_, _, page) = get("missing-hover", "/requirements").await;
    assert!(page.contains(
        ".index-missing, .index-missing:hover, .index-missing:focus { background-color: mistyrose;"
    ));
}

/// A box whose text would be refused has a red border.
#[tokio::test]
async fn refused_text_has_a_red_border() {
    let (_, _, page) = get("red-borders", "/requirement/r00000002").await;
    assert!(
        page.contains(r#"rows="3" data-required data-refuse="r p empty">The second.</textarea>"#)
    );
    assert_eq!(
        page.matches(r#"data-indexes="r" data-refuse="p""#).count(),
        3
    );
    assert!(page.contains(".refused-text, .refused-text:focus { border-color: var(--bs-danger); }"));
    let (_, _, page) = get("red-borders-new", "/requirement/new").await;
    assert!(page.contains(r#"data-refuse="r p typed-empty"></textarea>"#));
    assert_eq!(
        page.matches(r#"data-indexes="r" data-refuse="p""#).count(),
        3
    );
    let (_, _, script) = get("red-borders-js", "/static/indexes.js").await;
    assert!(script.contains(r#"box.classList.toggle("refused-text", refused(box));"#));
}

/// A page requested with the given cookies.
async fn get_with_cookies(orm: &Orm, path: &str, cookies: &str) -> (StatusCode, HeaderMap, String) {
    let router = router(orm.clone());
    let request = Request::get(path)
        .header(header::COOKIE, cookies)
        .body(Body::empty())
        .unwrap();
    send(&router, request).await
}

/// The stack the server keeps in its cookie, if it changed it.
fn crumbs_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap().to_string())
        .find(|value| value.starts_with("littler_crumbs="))
}

/// A visit goes on top of the stack, pages that no longer exist leave it, and
/// the bar shows the requirements and projects, newest first.
#[tokio::test]
async fn the_breadcrumbs_bar_shows_the_pages_visited() {
    let orm = orm("crumbs-visit", "");
    let (status, headers, page) = get_with_cookies(
        &orm,
        "/requirement/r00000010",
        "other=1; littler_crumbs=p000001.requirements.r00000099.r00000010",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        crumbs_cookie(&headers).as_deref(),
        Some("littler_crumbs=r00000010.p000001.requirements; Path=/; Max-Age=31536000; SameSite=Strict")
    );
    assert!(page.contains(
        r#"<div class="crumb-list"><div class="crumb-item"><a href="/project/p000001" class="badge index-badge p-index-badge crumb" draggable="false">p000001</a></div></div>"#
    ), "{page}");
    assert!(page.contains(
        r#"<div class="crumb-list"><div class="crumb-item"><a href="/requirement/r00000010" class="badge index-badge crumb" draggable="false">r00000010</a></div></div>"#
    ), "{page}");
    assert!(!page.contains("r00000099"));
    // The bar is below the menus, beside the page.
    let bar = page.find(r#"<aside id="crumbs""#).unwrap();
    assert!(page.find("</header>").unwrap() < bar && bar < page.find("<main").unwrap());

    // Each view of a project, and the lists, are visits.
    for (path, top) in [
        ("/project/p000002/config", "p000002"),
        ("/project/p000002/add-remove", "p000002"),
        ("/projects", "projects"),
        ("/requirement/new", "new"),
    ] {
        let (_, headers, _) = get_with_cookies(&orm, path, "littler_crumbs=r00000001").await;
        let cookie = crumbs_cookie(&headers).unwrap();
        assert!(
            cookie.starts_with(&format!("littler_crumbs={top}.r00000001;")),
            "{cookie}"
        );
    }
}

/// A page that is not a visit, or that does not exist, leaves the stack as
/// it was.
#[tokio::test]
async fn other_pages_leave_the_breadcrumbs_as_they_were() {
    let orm = orm("crumbs-other", "");
    for path in ["/", "/requirement/r00000099", "/project/p000099"] {
        let (_, headers, page) = get_with_cookies(&orm, path, "littler_crumbs=r00000001").await;
        assert_eq!(crumbs_cookie(&headers), None, "{path}");
        assert!(page.contains(r#"<aside id="crumbs""#), "{path}");
    }
}

/// The bar is drawn as wide as the user made it, and folded if they folded it.
#[tokio::test]
async fn the_breadcrumbs_bar_keeps_its_width_and_folding() {
    let orm = orm("crumbs-look", "");
    let (_, _, page) = get_with_cookies(&orm, "/", "").await;
    assert!(
        page.contains(r#"<aside id="crumbs" class="crumbs" data-config=""#),
        "{page}"
    );
    let (_, _, page) = get_with_cookies(&orm, "/", "littler_bar=w200.f").await;
    assert!(page.contains(
        r#"<aside id="crumbs" class="crumbs folded" style="--crumbs-width: 200px" data-config=""#
    ), "{page}");
    assert!(page.contains(r#"<button type="button" id="crumbs-fold""#));
    assert!(page.contains(r#"<div id="crumbs-resize""#));
}

/// The problems page has no bar while the problems must be acknowledged.
#[tokio::test]
async fn the_problems_page_has_no_breadcrumbs_bar() {
    let (_, _, page) = get_from(orm_with_problems("crumbs-problems"), "/problems").await;
    assert!(!page.contains("<aside"), "{page}");
    assert!(!page.contains("littler-breadcrumbs"));
}

/// The bar's script: clicks and drags, and drops on the bar and into a
/// project's outline.
#[tokio::test]
async fn the_breadcrumbs_bar_has_its_script() {
    let (_, _, page) = get("crumbs-script", "/requirements").await;
    assert!(page.contains(r#"<script src="/static/crumbs.js"></script>"#));
    let (status, content_type, script) = get("crumbs-script", "/static/crumbs.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/javascript; charset=utf-8");
    assert!(script.contains("const DRAG_PX = 5;"));
    assert!(script.contains("const MOST = 250;"));
    let (_, _, script) = get("crumbs-script", "/static/project.js").await;
    assert!(script.contains("window.littlerCrumbDrop = {"));
    assert!(script.contains("was not added: a project cannot be part of a project."));
    let (_, _, page) = get("crumbs-script", "/project/p000001").await;
    assert!(page.contains(r#"data-add="/project/p000001/add-remove""#));
}

/// Projects show above the requirements, each under a heading, and a group
/// with nothing in it is not shown. Pages without a second menu keep its
/// room at the top of the bar, so that the crumbs do not move.
#[tokio::test]
async fn the_breadcrumbs_bar_shows_projects_apart() {
    let orm = orm("crumbs-groups", "");
    let (_, _, page) = get_with_cookies(&orm, "/", "littler_crumbs=r00000001.p000002").await;
    let projects = page.find(r#"<div id="crumb-projects" class="crumb-group crumb-projects">"#);
    let requirements =
        page.find(r#"<div id="crumb-requirements" class="crumb-group crumb-requirements">"#);
    assert!(projects.unwrap() < requirements.unwrap(), "{page}");
    assert!(page.contains(r#"<div class="crumb-heading">Projects</div>"#));
    assert!(page.contains(r#"<div class="crumb-heading">Requirements</div>"#));
    let (_, _, page) = get_with_cookies(&orm, "/", "littler_crumbs=r00000001").await;
    assert!(
        page.contains(r#"<div id="crumb-projects" class="crumb-group crumb-projects" hidden>"#),
        "{page}"
    );
    assert!(page.contains(
        "body > header:not(:has(.submenu)) + .page-body > .crumbs { padding-top: var(--submenu-height); }"
    ));
    assert!(page.contains(".submenu { height: var(--submenu-height); overflow: hidden; }"));
    for path in ["/requirement/r00000001", "/project/p000001"] {
        let (_, _, page) = get("crumbs-groups-menu", path).await;
        assert!(
            page.contains(r#"<nav class="submenu bg-body-tertiary"#),
            "{path}"
        );
    }
    let (_, _, script) = get("crumbs-groups-script", "/static/crumbs.js").await;
    assert!(script.contains("const SHOWN_PROJECTS = 10;"));
}

/// A requirement shown as part of a project: the second menu names the
/// project, the requirement's number and line in it, and has Previous and
/// Next, grayed out at the ends.
#[tokio::test]
async fn a_requirement_can_be_shown_as_part_of_a_project() {
    let orm = orm_with_a_branch("in-project");
    let (status, _, page) = get_from(orm.clone(), "/requirement/r00000001/p000004").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(r#"<a href="/project/p000004" class="link-body-emphasis text-decoration-none">Project p000004</a>"#), "{page}");
    assert!(page.contains(r#"Requirement <span id="index">r00000001</span>"#));
    assert!(page.contains(r#"title="Number in the project">1.1</li>"#));
    assert!(page.contains(r#"title="Line in the project, of how many">2/3</li>"#));
    assert!(page.contains(r#"<a id="previous" class="btn btn-sm btn-outline-secondary py-0" href="/requirement/r00000010/p000004""#));
    assert!(page.contains(r#"<a id="next" class="btn btn-sm btn-outline-secondary py-0" href="/requirement/r00000002/p000004""#));

    let (_, _, page) = get_from(orm.clone(), "/requirement/r00000010/p000004").await;
    assert!(page.contains(r#"<span id="previous" class="btn btn-sm btn-outline-secondary py-0 disabled" aria-disabled="true">Previous</span>"#));
    let (_, _, page) = get_from(orm.clone(), "/requirement/r00000002/p000004").await;
    assert!(page.contains(r#"<span id="next" class="btn btn-sm btn-outline-secondary py-0 disabled" aria-disabled="true">Next</span>"#));

    // The plain page has none of it.
    let (_, _, page) = get_from(orm.clone(), "/requirement/r00000001").await;
    assert!(!page.contains("Project p000004</a>"));
    assert!(!page.contains(r#"id="previous""#));
}

/// A requirement not in the project, or a project that does not exist, leads
/// to the requirement's own page.
#[tokio::test]
async fn a_requirement_not_in_the_project_opens_its_own_page() {
    let router = router(orm_with_a_branch("not-in-project"));
    for path in [
        "/requirement/r00000001/p000001",
        "/requirement/r00000001/p000099",
        "/requirement/r00000001/p1",
    ] {
        let (status, headers, _) = send(&router, get_request(path)).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{path}");
        assert_eq!(
            headers[header::LOCATION],
            "/requirement/r00000001",
            "{path}"
        );
    }
    let (status, _, _) = send(&router, get_request("/requirement/r00000099/p000004")).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
}

/// The index boxes of a project's outline open the requirement as part of the
/// project, which counts as a visit to the requirement; F9 and F10 step.
#[tokio::test]
async fn the_outline_opens_requirements_as_part_of_the_project() {
    let orm = orm_with_a_branch("outline-in-project");
    for view in ["", "/add-remove", "/config"] {
        let (_, _, page) = get_from(orm.clone(), &format!("/project/p000004{view}")).await;
        assert!(page.contains(r#"<a href="/requirement/r00000001/p000004" class="badge index-badge has-pop">r00000001</a>"#), "{view}");
    }
    let (_, headers, _) = get_with_cookies(&orm, "/requirement/r00000001/p000004", "").await;
    assert!(crumbs_cookie(&headers)
        .unwrap()
        .starts_with("littler_crumbs=r00000001;"));
    // F9 and F10 open Previous and Next on any page that has them.
    let (_, _, page) = get("in-project-script", "/requirements").await;
    assert!(page.contains(r#"const step = { F9: "previous", F10: "next" }[event.key];"#));
}

/// A page left with changes still on their way says so, and the next page
/// loads again once they have arrived, so that it shows them.
#[tokio::test]
async fn the_page_after_leaving_with_changes_shows_them() {
    let (_, _, page) = get("left-with-changes", "/requirements").await;
    assert!(page.contains(
        r#"window.littlerLeftWithChanges = () => sessionStorage.setItem(SENT_ON_LEAVING, "1");"#
    ));
    assert!(page.contains("setTimeout(() => location.reload(), 200);"));
    for script in ["/static/requirement.js", "/static/project.js"] {
        let (_, _, script) = get("left-with-changes-script", script).await;
        assert!(script.contains("if (unanswered > 0) window.littlerLeftWithChanges?.();"));
    }
}

/// The answer to a config change, as JSON.
fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("not JSON: {text}"))
}

/// Config is in the menu, between Projects and rNew, and its page has a
/// second menu leading to each section.
#[tokio::test]
async fn the_config_page_has_its_sections() {
    let (status, _, page) = get("config-page", "/config").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains(r#"<a class="nav-link active" href="/config">Config</a>"#),
        "{page}"
    );
    let projects = page.find(r#"href="/projects">Projects</a>"#).unwrap();
    let config = page.find(r#"href="/config">Config</a>"#).unwrap();
    let new = page.find(r#"href="/requirement/new">rNew</a>"#).unwrap();
    assert!(projects < config && config < new);
    let mut last = 0;
    for (id, label) in [
        ("requirements", "Requirements"),
        ("projects", "Projects"),
        ("formatting", "Formatting"),
        ("server", "Server"),
        ("directories", "Directories"),
        ("indices", "Indices"),
    ] {
        assert!(page.contains(&format!(
            r##"<a class="nav-link" href="#{id}">{label}</a>"##
        )));
        let at = page
            .find(&format!(r#"<section id="{id}" class="config-section">"#))
            .unwrap();
        assert!(at > last, "{id}");
        last = at;
    }
    // Each type, with its color chosen, how many requirements are of it, and
    // Remove; the colors lightest first.
    assert!(page.contains(r#"<div class="type-row" data-type="service" data-count="2">"#));
    assert!(page.contains(r#"<option value="lightgoldenrodyellow" style="background-color: lightgoldenrodyellow; color: #000" selected>"#));
    assert!(page.contains("2 requirements</span>"));
    assert!(page.contains("1 requirement</span>"));
    assert!(
        page.find(r#"<option value="white""#).unwrap()
            < page.find(r#"<option value="black""#).unwrap()
    );
    assert!(page.contains(r#"<option value="navy" style="background-color: navy; color: #fff""#));
    // The highest indexes are shown, not edited.
    assert!(page.contains(r#"<dd class="col-auto" id="last-r">r00000010</dd>"#));
    assert!(page.contains(r#"<script src="/static/config.js"></script>"#));
}

/// Types are added with the next color of the cycle, renamed with their
/// requirements, moved, given colors, and removed, their requirements given
/// another type first. Each change can be undone.
#[tokio::test]
async fn types_are_edited_on_the_config_page() {
    let orm = orm("config-types", "");
    let (status, answer) = post(&orm, "/config/types/add", "", true).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer = json(&answer);
    assert_eq!(answer["name"], "new type");
    let config = orm.config().await.unwrap();
    assert_eq!(config.requirements.types.last().unwrap(), "new type");
    assert_eq!(config.color.kind["new type"], "lightyellow");

    let (status, answer) = post(
        &orm,
        "/config/types/rename",
        "type=service&name=++Business+++need+",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(json(&answer)["name"], "Business need");
    assert_eq!(
        orm.requirement(RIndex::new(2).unwrap())
            .await
            .unwrap()
            .unwrap()
            .kind,
        "Business need"
    );
    let (status, answer) = post(
        &orm,
        "/config/types/rename",
        "type=software&name=business+NEED",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer, "There is already a type named `business NEED`.");

    post(
        &orm,
        "/config/types/move",
        "type=new+type&before=Business+need",
        true,
    )
    .await;
    assert_eq!(
        orm.config().await.unwrap().requirements.types[0],
        "new type"
    );
    post(
        &orm,
        "/config/types/color",
        "type=new+type&color=thistle",
        true,
    )
    .await;
    assert_eq!(
        orm.config().await.unwrap().color.kind["new type"],
        "thistle"
    );

    let (status, answer) = post(&orm, "/config/types/remove", "type=Business+need", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        answer,
        "2 requirements are of the type `Business need`, which would not be in the list."
    );
    let (status, _) = post(
        &orm,
        "/config/types/remove",
        "type=Business+need&to=software",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        orm.requirement(RIndex::new(2).unwrap())
            .await
            .unwrap()
            .unwrap()
            .kind,
        "software"
    );

    let (status, answer) = post(&orm, "/config/undo", "", true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&answer)["note"], "Undone.");
    assert_eq!(
        orm.requirement(RIndex::new(2).unwrap())
            .await
            .unwrap()
            .unwrap()
            .kind,
        "Business need"
    );
    let (_, answer) = post(&orm, "/config/redo", "", true).await;
    assert_eq!(json(&answer)["note"], "Redone.");
    // Edits only come from the page.
    let (status, _) = post(&orm, "/config/types/add", "", false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// The formatting rules list what they would change, and change it; those
/// of type and select fields rename the types and options, and are refused
/// when two would become the same.
#[tokio::test]
async fn formatting_rules_are_set_on_the_config_page() {
    let orm = orm("config-formatting", FIELDS_CONFIG);
    let (_, _, page) = get_from(orm.clone(), "/config").await;
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} in {page}"))
    };
    // A row for each field with rules, in field order: not the requirement
    // nor long text.
    assert!(
        at(r#"<h2>Formatting</h2>"#)
            < at(r#"id="requirement-rules-heading">Requirement fields</h3>"#)
    );
    assert!(
        at(r#"<tr class="rule-row" data-table="requirements" data-field="type">"#)
            < at(r#"<tr class="rule-row" data-table="requirements" data-field="title">"#)
    );
    assert!(!page.contains(r#"data-table="requirements" data-field="requirement""#));
    assert!(page.contains(r#"<tr class="rule-row" data-table="projects" data-field="name">"#));
    assert!(page.contains(r#"<option value="title-but-small">Title but Small</option>"#));
    assert!(at(r#"id="keyword""#) < at(r#"id="project-rules-heading">Project fields</h3>"#));

    let preview = |query: &str| {
        let orm = orm.clone();
        let path = format!("/config/formatting/preview?{query}");
        async move { json(&get_from(orm, &path).await.2) }
    };
    // r00000002 has the label menu; title all would make it Menu.
    let answer = preview("table=requirements&field=labels&case=title-all").await;
    assert!(
        answer["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "menu → Menu"),
        "{answer}"
    );
    assert!(answer["refused"].is_null());
    let answer = preview("table=requirements&field=requirement&case=lower").await;
    assert_eq!(
        answer["refused"],
        "`requirement` cannot have formatting rules."
    );

    let (status, answer) = post(
        &orm,
        "/config/formatting",
        "table=requirements&field=labels&case=title-all&no-end-punctuation=false&dash-only=false",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(json(&answer)["requirement_rules"]
        .as_str()
        .unwrap()
        .contains(r#"<option value="title-all" selected>"#));
    let r2 = RIndex::new(2).unwrap();
    let labels = orm.requirement(r2).await.unwrap().unwrap().labels;
    assert!(labels.contains("Menu"), "{labels:?}");

    // Type names follow the type's rules, as do new ones.
    let (status, answer) = post(
        &orm,
        "/config/formatting",
        "table=requirements&field=type&case=title-all",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let config = orm.config().await.unwrap();
    assert_eq!(
        config.requirements.types,
        ["Service", "Software", "Interface", "Environment"]
    );
    assert_eq!(orm.requirement(r2).await.unwrap().unwrap().kind, "Service");
    let (_, answer) = post(&orm, "/config/types/add", "", true).await;
    assert_eq!(json(&answer)["name"], "New Type");

    // Options follow their field's rules; two becoming the same is refused.
    orm.change_requirement(r2, "test", |req| {
        req.set_field("priority", "high".into());
        Ok(())
    })
    .await
    .unwrap();
    let (status, answer) = post(
        &orm,
        "/config/formatting",
        "table=requirements&field=priority&case=title-all",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let config = orm.config().await.unwrap();
    assert_eq!(
        config.field.requirements.0["priority"].options,
        ["High", "Low"]
    );
    assert_eq!(
        orm.requirement(r2)
            .await
            .unwrap()
            .unwrap()
            .field("priority"),
        "High"
    );
    let (_, answer) = post(&orm, "/config/fields/options/add", "field=priority", true).await;
    assert_eq!(json(&answer)["name"], "New Option");
    post(
        &orm,
        "/config/fields/options/rename",
        "field=priority&option=New+Option&name=high!",
        true,
    )
    .await;
    let answer =
        preview("table=requirements&field=priority&case=title-all&no-end-punctuation=true").await;
    assert_eq!(
        answer["refused"],
        "The rule would make the options `High` and `High!` the same."
    );

    // The project name.
    let (status, answer) = post(
        &orm,
        "/config/formatting",
        "table=projects&field=name&case=lower",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let projects = orm.projects().await.unwrap();
    assert!(projects
        .values()
        .all(|p| p.config.name == p.config.name.to_lowercase()));
    assert_eq!(
        orm.config().await.unwrap().project_rules("name").case,
        data_files::config::Case::Lower
    );

    // The keyword: one word, shown as data-keyword on the requirement box.
    let (status, answer) = post(&orm, "/config/keyword", "keyword=must+not", true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The keyword is one word, such as shall."
        )
    );
    let (status, answer) = post(&orm, "/config/keyword", "keyword=+shall+", true).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(json(&answer)["keyword"], "shall");
    let (_, _, page) = get_from(orm.clone(), "/requirement/r00000002").await;
    assert!(
        page.contains(r#"data-refuse="r p empty" data-keyword="shall">"#),
        "{page}"
    );
    let (_, _, script) = get_from(orm.clone(), "/static/indexes.js").await;
    assert!(script.contains("!hasWord(text, box.dataset.keyword)"));

    // Undo takes back the project names too.
    post(&orm, "/config/undo", "", true).await;
    post(&orm, "/config/undo", "", true).await;
    assert!(orm.config().await.unwrap().project_rules("name").is_none());
}

/// The port and code path are set, and checked.
#[tokio::test]
async fn the_port_and_code_path_are_set_on_the_config_page() {
    let orm = orm("config-server", "");
    let (status, answer) = post(&orm, "/config/port", "port=80", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer, "The port must be a number from 1024 to 65535.");
    let (status, answer) = post(&orm, "/config/port", "port=abc", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer, "The port must be a number from 1024 to 65535.");
    let (status, answer) = post(&orm, "/config/port", "port=4321", true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&answer)["port"], 4321);

    let (_, answer) = post(&orm, "/config/code-path", "path=+nowhere+", true).await;
    let answer = json(&answer);
    assert_eq!(answer["code_path"], "nowhere");
    assert_eq!(answer["code_path_missing"], true);
    let (_, answer) = post(&orm, "/config/code-path", "path=requirements", true).await;
    assert_eq!(json(&answer)["code_path_missing"], false);
}

/// Pages carry the mark of the config they were drawn with, and the mark
/// changes when the config does, so that they can tell (watch.js).
#[tokio::test]
async fn pages_can_tell_the_config_changed() {
    let orm = orm("config-stamp", "");
    let router = router(orm.clone());
    let (_, _, stamp) = send(&router, get_request("/config/stamp")).await;
    let (_, _, page) = send(&router, get_request("/requirements")).await;
    assert!(
        page.contains(&format!(r#"data-config="{stamp}""#)),
        "{stamp}"
    );
    assert!(page.contains(r#"<script src="/static/watch.js"></script>"#));
    post(&orm, "/config/port", "port=4321", true).await;
    let (_, _, changed) = send(&router, get_request("/config/stamp")).await;
    assert_ne!(stamp, changed);
    let (_, _, script) = send(&router, get_request("/static/watch.js")).await;
    assert!(script.contains("const CHECK_MS = 30000;"));
    // A visit to Config is kept on the breadcrumbs, not shown.
    let (_, headers, _) = get_with_cookies(&orm, "/config", "").await;
    assert!(crumbs_cookie(&headers)
        .unwrap()
        .starts_with("littler_crumbs=config;"));
}

/// A config with a select field, priority, between the title and the
/// requirement, and labels before the component. Priority is made required
/// by [`fields_orm`], as the files would have problems if it were required
/// when they are opened.
const FIELDS_CONFIG: &str = "\
[requirements]
fields = [\"type\", \"title\", \"priority\", \"requirement\", \"due date\", \"labels\", \"component\"]

[field.requirements.title]
format = \"text\"

[field.requirements.priority]
format = \"select\"
options = [\"high\", \"low\"]

[field.requirements.\"due date\"]
format = \"long text\"
";

/// An ORM with [`FIELDS_CONFIG`], with priority made required.
async fn fields_orm(test: &str) -> Orm {
    let orm = orm(test, FIELDS_CONFIG);
    orm.change_config("test", |config, _, _| {
        config
            .field
            .requirements
            .0
            .get_mut("priority")
            .unwrap()
            .required = true;
        Ok(())
    })
    .await
    .unwrap();
    orm
}

/// The editing pages show the fields of the config, in its order.
#[tokio::test]
async fn editing_pages_show_the_configured_fields_in_order() {
    let orm = fields_orm("fields-pages").await;
    for path in ["/requirement/r00000002", "/requirement/new"] {
        let (_, _, page) = get_from(orm.clone(), path).await;
        let at = |text: &str| page.find(text).unwrap_or_else(|| panic!("{path}: {text}"));
        let order = [
            r#"id="type""#,
            r#"id="title""#,
            r#"id="priority""#,
            r#"id="requirement""#,
            r#"id="due_date""#,
            r#"id="labels""#,
            r#"id="component""#,
        ]
        .map(at);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{path}");
        assert!(!page.contains(r#"id="description""#), "{path}");
        assert!(page
            .contains(r#"Priority <span class="text-danger" title="Required">*</span></label>"#));
        assert!(
            page.contains(r#"<option value="high">high</option>"#),
            "{path}"
        );
        assert!(
            page.contains(r#"<textarea id="due_date" name="due date""#),
            "{path}"
        );
    }
    // r00000002 has no priority, so emptying it is no change and not red.
    let (_, _, page) = get_from(orm.clone(), "/requirement/r00000002").await;
    assert!(page.contains(r#"<select id="priority" name="priority" form="text-form" class="form-select field-select" data-required>"#), "{page}");
    let (_, _, page) = get_from(orm.clone(), "/requirement/new").await;
    assert!(page.contains(r#"<select id="priority" name="priority" form="new-requirement" class="form-select field-select" data-required data-refuse="typed-empty">"#), "{page}");

    // On every editing page the names are beside their boxes, in a grid,
    // and the text boxes share a width the script lets the user drag.
    for path in [
        "/requirement/r00000002",
        "/requirement/new",
        "/project/p000001/config",
    ] {
        let (_, _, page) = get_from(orm.clone(), path).await;
        assert!(page.contains(r#"<div class="field-grid"#), "{path}");
        assert!(
            page.contains(r#"class="field-label">Title</label>"#) || path.starts_with("/project"),
            "{path}"
        );
        assert!(
            page.contains(r#"<script src="/static/field_width.js"></script>"#),
            "{path}"
        );
    }
    let (_, _, page) = get_from(orm.clone(), "/requirement/r00000002").await;
    assert!(page.contains(r#"<div class="text-size"><input id="title" name="title" form="text-form" class="form-control""#), "{page}");
    assert!(page.contains(r#"<textarea id="requirement" name="requirement" form="text-form" class="form-control text-size" rows="3""#), "{page}");
    let (status, content_type, script) = get_from(orm, "/static/field_width.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/javascript"));
    assert!(script.contains("littler:text-width"));
}

/// A configured field is edited and created like the others, and checked.
#[tokio::test]
async fn configured_fields_are_edited_and_checked() {
    let orm = fields_orm("fields-edit").await;
    let r = "r00000002".parse().unwrap();
    let path = "/requirement/r00000002/text";
    let (status, _) = post(
        &orm,
        path,
        "due+date=Line+one%0D%0ALine+two&priority=+high+",
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let changed = orm.requirement(r).await.unwrap().unwrap();
    assert_eq!(changed.field("due date"), "Line one\nLine two");
    assert_eq!(changed.field("priority"), "high");
    for (form, reason) in [
        (
            "priority=mid",
            "`mid` is not one of the options of `priority`.",
        ),
        ("priority=", "The field `priority` is required."),
        ("description=x", "There is no field named `description`."),
    ] {
        assert_eq!(
            post(&orm, path, form, true).await,
            (StatusCode::UNPROCESSABLE_ENTITY, reason.to_string()),
            "{form}"
        );
    }
    // Undo answers with the fields by name; both were one change.
    let (_, answer) = post(&orm, "/requirement/r00000002/undo", "", true).await;
    assert_eq!(json(&answer)["fields"]["priority"], "");
    assert_eq!(json(&answer)["fields"]["due date"], "");
    // A new requirement needs the required field.
    let new = "type=service&requirement=New&labels=a%0Ab";
    let (status, answer) = post(&orm, "/requirement/new", new, true).await;
    assert_eq!(
        (status, answer.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "The field `priority` is required."
        )
    );
    let (status, answer) = post(
        &orm,
        "/requirement/new",
        &format!("{new}&priority=low"),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let created = orm
        .requirement(answer.parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.field("priority"), "low");
    assert_eq!(created.labels.len(), 2);
}

/// The lists show the columns of the config, and the pop-up its fields.
#[tokio::test]
async fn lists_and_the_pop_up_show_the_configured_fields() {
    let config = FIELDS_CONFIG.replace(
        "[field.requirements.title]",
        "columns = [\"priority\", \"labels\", \"title\"]\npop-up = [\"priority\", \"title\"]\n\n[field.requirements.title]",
    );
    let orm = orm("fields-lists", &config);
    let r = "r00000002".parse().unwrap();
    orm.change_requirement(r, "test", |req| {
        req.set_field("priority", "high".into());
        req.set_field("title", String::new());
        Ok(())
    })
    .await
    .unwrap();
    let (_, _, page) = get_from(orm.clone(), "/requirements").await;
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} in {page}"))
    };
    assert!(at(r#"<col data-column="f-priority""#) < at(r#"<col data-column="label""#));
    assert!(at(r#"<col data-column="label""#) < at(r#"<col data-column="title""#));
    assert!(!page.contains(r#"data-column="type""#));
    at(r#"data-sort="f-priority">Priority"#);
    at(r#"<div class="filter-box" id="filter-f-priority">"#);
    at(r#"data-column="f-priority" data-value="high""#);
    at(r#"<tr data-r="r00000002" data-f-priority="high">"#);
    at(r#"<td class="c-f-priority">high</td>"#);
    // A title left empty shows the requirement.
    at(r#"<td class="c-title has-pop">The second.</td>"#);
    let (_, _, page) = get_from(orm.clone(), "/project/p000001").await;
    assert!(
        page.contains(" var(--c-f-priority) var(--c-label) var(--c-title);"),
        "{page}"
    );
    let (_, _, answer) = get_from(orm.clone(), "/requirement/r00000002/summary").await;
    assert_eq!(
        answer,
        r#"{"style":"background-color: lightgoldenrodyellow","fields":[{"kind":"select","label":"Priority","text":"high","html":"high"},{"kind":"title","label":"Title","text":"","html":"The second."}]}"#
    );
}

/// The Config page lists the fields, with the options of select fields, and
/// the checklists of the lists and the pop-up.
#[tokio::test]
async fn the_config_page_shows_the_fields() {
    let orm = orm("config-fields-page", FIELDS_CONFIG);
    let (_, _, page) = get_from(orm, "/config").await;
    let at = |text: &str| {
        page.find(text)
            .unwrap_or_else(|| panic!("{text} in {page}"))
    };
    assert!(
        at(r##"<a class="nav-link" href="#requirements">Requirements</a>"##)
            < at(r##"<a class="nav-link" href="#formatting">"##)
    );
    for id in ["types", "fields", "lists", "pop-up"] {
        assert!(!page.contains(&format!(r##"href="#{id}""##)), "{id}");
    }
    assert!(at(r#"id="fields">Fields</h3>"#) < at(r#"id="lists">Lists</h3>"#));
    assert!(at(r#"id="lists">Lists</h3>"#) < at(r#"id="pop-up">Pop-up</h3>"#));
    assert!(at(r#"id="pop-up">Pop-up</h3>"#) < at(r#"<h2>Formatting</h2>"#));
    assert!(at(r#"data-field="title""#) < at(r#"data-field="priority""#));
    assert!(
        at(r#"<h3 class="h5 mt-3" id="fields">Fields</h3>"#)
            < at(r#"<h3 class="h5 mt-4" id="types">Type</h3>"#)
    );
    // Each select field's options have a subsection after Type.
    assert!(at(r#"id="types">Type</h3>"#) < at(r#"id="options-priority">Priority</h3>"#));
    assert!(at(r#"id="options-priority">Priority</h3>"#) < at(r#"id="lists">Lists</h3>"#));
    assert!(!page.contains(r#"id="options-due_date""#));
    at(r#"<span class="field-format ps-2">Format</span>"#);
    at(r#"<div class="type-row field-row fixed">"#);
    at(r#"<span class="field-fixed-name">Type</span>"#);
    at(r#"<span class="text-body-secondary">always</span>"#);
    at(r#"<input type="text" class="form-control form-control-sm field-name" value="due date""#);
    at(r#"<option value="long text" selected>long text</option>"#);
    at(r#"<div class="type-row option-row" data-option="high" data-count="0">"#);
    // The columns checked come first, in their order.
    at(r#"id="column-type" checked>"#);
    at(r#"<input class="form-check-input check-field" type="checkbox" id="column-priority">"#);
    at(r#"id="pop-up-requirement" checked>"#);
}

/// Fields are added, renamed with their values, given formats, made
/// required, moved and removed, and their options edited like the types.
#[tokio::test]
async fn fields_are_edited_on_the_config_page() {
    let orm = orm("config-fields", FIELDS_CONFIG);
    let r = "r00000002".parse().unwrap();
    orm.change_requirement(r, "test", |req| {
        req.set_field("priority", "high".into());
        req.set_field("due date", "a\nb".into());
        Ok(())
    })
    .await
    .unwrap();
    let ok = |(status, answer): (StatusCode, String)| {
        assert_eq!(status, StatusCode::OK, "{answer}");
        json(&answer)
    };
    let refused = |(status, answer): (StatusCode, String)| {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer
    };
    let answer = ok(post(&orm, "/config/fields/add", "", true).await);
    assert_eq!(answer["name"], "new field");
    assert!(answer["fields"]
        .as_str()
        .unwrap()
        .contains(r#"data-field="new field""#));
    let config = orm.config().await.unwrap();
    assert_eq!(config.requirements.fields.last().unwrap(), "new field");

    ok(post(
        &orm,
        "/config/fields/rename",
        "field=due+date&name=+deadline+",
        true,
    )
    .await);
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("deadline"),
        "a\nb"
    );
    assert_eq!(
        refused(
            post(
                &orm,
                "/config/fields/rename",
                "field=deadline&name=Type",
                true
            )
            .await
        ),
        "There is already a field named `Type`."
    );
    assert_eq!(
        refused(post(&orm, "/config/fields/rename", "field=type&name=kind", true).await),
        "The field `type` is fixed."
    );

    let (_, _, preview) = get_from(
        orm.clone(),
        "/config/fields/format/preview?field=deadline&format=text",
    )
    .await;
    assert_eq!(json(&preview)["joined"], 1);
    ok(post(
        &orm,
        "/config/fields/format",
        "field=deadline&format=text",
        true,
    )
    .await);
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("deadline"),
        "a b"
    );
    ok(post(
        &orm,
        "/config/fields/format",
        "field=deadline&format=select",
        true,
    )
    .await);
    assert_eq!(
        orm.config().await.unwrap().field.requirements.0["deadline"].options,
        ["a b"]
    );

    let (_, _, preview) = get_from(
        orm.clone(),
        "/config/fields/required/preview?field=priority",
    )
    .await;
    let missing = json(&preview)["missing"].clone();
    assert!(
        missing
            .as_array()
            .unwrap()
            .contains(&"r00000010 Tenth".into()),
        "{missing}"
    );
    assert!(!missing.to_string().contains("r00000002"));
    ok(post(
        &orm,
        "/config/fields/required",
        "field=priority&required=true",
        true,
    )
    .await);
    assert!(orm.config().await.unwrap().is_required("priority"));

    ok(post(
        &orm,
        "/config/fields/move",
        "field=priority&before=type",
        true,
    )
    .await);
    assert_eq!(
        orm.config().await.unwrap().requirements.fields[0],
        "priority"
    );
    assert_eq!(
        refused(post(&orm, "/config/fields/remove", "field=labels", true).await),
        "The field `labels` is fixed."
    );

    let answer = ok(post(&orm, "/config/fields/options/add", "field=priority", true).await);
    assert_eq!(answer["name"], "new option");
    ok(post(
        &orm,
        "/config/fields/options/rename",
        "field=priority&option=high&name=top",
        true,
    )
    .await);
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("priority"),
        "top"
    );
    assert_eq!(
        refused(
            post(
                &orm,
                "/config/fields/options/rename",
                "field=priority&option=top&name=low",
                true
            )
            .await
        ),
        "There is already an option `low`."
    );
    ok(post(
        &orm,
        "/config/fields/options/move",
        "field=priority&option=low&before=top",
        true,
    )
    .await);
    assert_eq!(
        orm.config().await.unwrap().field.requirements.0["priority"].options,
        ["low", "top", "new option"]
    );
    // A default is listed first and given to the requirements with none.
    ok(post(
        &orm,
        "/config/fields/options/default",
        "field=priority&option=low",
        true,
    )
    .await);
    let config = orm.config().await.unwrap();
    assert_eq!(
        config.field.requirements.0["priority"].default.as_deref(),
        Some("low")
    );
    assert_eq!(config.field.requirements.0["priority"].options[0], "low");
    let ten = "r00000010".parse().unwrap();
    assert_eq!(
        orm.requirement(ten)
            .await
            .unwrap()
            .unwrap()
            .field("priority"),
        "low"
    );
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("priority"),
        "top"
    );
    assert_eq!(
        refused(
            post(
                &orm,
                "/config/fields/options/move",
                "field=priority&option=top&before=low",
                true
            )
            .await
        ),
        "The default option is always first."
    );
    let (_, _, page) = get_from(orm.clone(), "/requirement/new").await;
    assert!(
        page.contains(r#"<option value="low" selected>low</option>"#),
        "{page}"
    );
    ok(post(&orm, "/config/undo", "", true).await);
    assert_eq!(
        orm.requirement(ten)
            .await
            .unwrap()
            .unwrap()
            .field("priority"),
        ""
    );
    ok(post(
        &orm,
        "/config/fields/options/remove",
        "field=priority&option=top&to=low",
        true,
    )
    .await);
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("priority"),
        "low"
    );

    ok(post(&orm, "/config/columns", "name=title&name=priority", true).await);
    ok(post(&orm, "/config/pop-up", "name=priority", true).await);
    let config = orm.config().await.unwrap();
    assert_eq!(config.requirements.columns, ["title", "priority"]);
    assert_eq!(config.requirements.pop_up, ["priority"]);
    refused(post(&orm, "/config/columns", "name=nothing", true).await);

    // Removing a field takes it from the lists and the requirements.
    ok(post(&orm, "/config/fields/remove", "field=priority", true).await);
    let config = orm.config().await.unwrap();
    assert!(!config.requirements.fields.contains(&"priority".to_string()));
    assert_eq!(config.requirements.columns, ["title"]);
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("priority"),
        ""
    );
    ok(post(&orm, "/config/undo", "", true).await);
    assert_eq!(
        orm.requirement(r).await.unwrap().unwrap().field("priority"),
        "low"
    );
}

/// The project fields are edited on the Config page like the requirement
/// fields, and their values on the project's config view, in the Projects
/// list and in the pop-up.
#[tokio::test]
async fn project_fields_are_edited_and_shown() {
    let orm = orm_with_a_branch("project-fields");
    let p = "p000004".parse().unwrap();
    let ok = |(status, answer): (StatusCode, String)| {
        assert_eq!(status, StatusCode::OK, "{answer}");
        json(&answer)
    };
    let refused = |(status, answer): (StatusCode, String)| {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer
    };
    let value = |orm: Orm, name: &'static str| async move {
        let project = orm.project(p).await.unwrap().unwrap();
        project.config.fields.get(name).cloned().unwrap_or_default()
    };

    // Added, renamed and filled in.
    let answer = ok(post(&orm, "/config/fields/add", "owner=projects", true).await);
    assert_eq!(answer["name"], "new field");
    assert!(answer["project_fields"]
        .as_str()
        .unwrap()
        .contains(r#"data-field="new field""#));
    assert!(!answer["fields"]
        .as_str()
        .unwrap()
        .contains(r#"data-field="new field""#));
    ok(post(
        &orm,
        "/config/fields/rename",
        "owner=projects&field=new+field&name=phase",
        true,
    )
    .await);
    assert_eq!(
        orm.config().await.unwrap().projects.fields,
        ["name", "phase"]
    );
    assert_eq!(
        refused(
            post(
                &orm,
                "/config/fields/rename",
                "owner=projects&field=name&name=title",
                true
            )
            .await
        ),
        "The field `name` is fixed."
    );
    let (status, _) = post(&orm, "/project/p000004/config", "phase=Design+", true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value(orm.clone(), "phase").await, "Design");
    let (status, answer) = post(&orm, "/project/p000004/config", "nope=x", true).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    let (_, _, page) = get_from(orm.clone(), "/project/p000004/config").await;
    assert!(
        page.contains(r#"<input id="config-phase" name="phase" form="config-form" class="form-control" value="Design" data-indexes="rp">"#),
        "{page}"
    );

    // Made a select field, whose options are edited with the values.
    ok(post(
        &orm,
        "/config/fields/format",
        "owner=projects&field=phase&format=select",
        true,
    )
    .await);
    let config = orm.config().await.unwrap();
    assert_eq!(config.field.projects.0["phase"].options, ["Design"]);
    let answer = ok(post(
        &orm,
        "/config/fields/options/rename",
        "owner=projects&field=phase&option=Design&name=Build",
        true,
    )
    .await);
    assert!(answer["project_options"]
        .as_str()
        .unwrap()
        .contains(r#"id="project-options-phase""#));
    assert!(answer["project_options"]
        .as_str()
        .unwrap()
        .contains("1 project<"));
    assert_eq!(value(orm.clone(), "phase").await, "Build");
    let (_, _, missing) = get_from(
        orm.clone(),
        "/config/fields/required/preview?owner=projects&field=phase",
    )
    .await;
    assert_eq!(json(&missing)["missing"], serde_json::json!([]));

    // Shown in the Projects list and the pop-up.
    ok(post(
        &orm,
        "/config/columns",
        "owner=projects&name=name&name=phase",
        true,
    )
    .await);
    ok(post(&orm, "/config/pop-up", "owner=projects&name=phase", true).await);
    let config = orm.config().await.unwrap();
    assert_eq!(config.projects.columns, ["name", "phase"]);
    assert_eq!(config.projects.pop_up, ["phase"]);
    assert_eq!(
        config.requirements.pop_up,
        Config::default().requirements.pop_up
    );
    let (_, _, page) = get_from(orm.clone(), "/projects").await;
    assert!(page.contains(r#"<th scope="col">Phase</th>"#), "{page}");
    assert!(
        page.contains(r#"<td class="project-cell">Build</td>"#),
        "{page}"
    );
    let (_, _, answer) = get_from(orm.clone(), "/project/p000004/summary").await;
    assert_eq!(
        answer,
        r#"{"fields":[{"kind":"select","label":"Phase","text":"Build","html":"Build"}],"count":3}"#
    );

    // A rule renames the options and the values.
    let (_, _, preview) = get_from(
        orm.clone(),
        "/config/formatting/preview?table=projects&field=phase&case=lower",
    )
    .await;
    assert_eq!(
        json(&preview)["changes"],
        serde_json::json!(["Build → build"])
    );
    let answer = ok(post(
        &orm,
        "/config/formatting",
        "table=projects&field=phase&case=lower",
        true,
    )
    .await);
    assert!(answer["project_rules"]
        .as_str()
        .unwrap()
        .contains(r#"data-table="projects" data-field="phase""#));
    assert_eq!(value(orm.clone(), "phase").await, "build");
    orm.write_changes().await.unwrap();
    assert!(
        project_file("project-fields").contains("config:\n  name: Branch\n  phase: build\n"),
        "{}",
        project_file("project-fields")
    );

    // Removed with its values, and put back by an undo.
    ok(post(
        &orm,
        "/config/fields/remove",
        "owner=projects&field=phase",
        true,
    )
    .await);
    assert_eq!(value(orm.clone(), "phase").await, "");
    assert_eq!(orm.config().await.unwrap().projects.columns, ["name"]);
    let answer = ok(post(&orm, "/config/undo", "", true).await);
    assert_eq!(answer["note"], "Undone.");
    assert_eq!(value(orm.clone(), "phase").await, "build");
}

/// Before the problems are acknowledged, the problems page has only the logo
/// and Exit in its menu, and a button that reads the files again once they
/// are fixed by hand. After acknowledging, the button is gone and refused.
#[tokio::test]
async fn files_fixed_by_hand_are_read_again() {
    let test = "reread";
    let router = router(orm_with_problems(test));
    let (_, _, page) = send(&router, get_request("/problems")).await;
    assert!(
        page.contains(r#"<button type="button" id="exit""#),
        "{page}"
    );
    assert!(page.contains(r#"<script src="/static/exit.js"></script>"#));
    assert!(page.contains(r#"<img src="/static/logo.png" alt="littleR">"#));
    assert!(!page.contains(r#"href="/requirements""#));
    assert!(page.contains(r#"<form action="/problems/reread" method="post">"#));
    assert!(page.contains(">I have manually fixed the issues, restart the server.</button>"));

    // Still there after reading the files again, if they were not fixed.
    let reread = || {
        Request::post("/problems/reread")
            .body(Body::empty())
            .unwrap()
    };
    let (status, headers, _) = send(&router, reread()).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers[header::LOCATION], "/problems");
    let (_, _, page) = send(&router, get_request("/problems")).await;
    assert!(page.contains("1 error and 1 warning found."), "{page}");

    // Fixed by hand: no problems are left, and the other pages open.
    std::fs::write(
        root(test).join("requirements/projects/p000001.yml"),
        "config:\n  name: Test\norganization:\n- r00000001\n",
    )
    .unwrap();
    let (status, _, _) = send(&router, reread()).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (_, _, page) = send(&router, get_request("/problems")).await;
    assert!(page.contains("No problems found."), "{page}");
    assert!(!page.contains("/problems/reread"));
    let (status, _, _) = send(&router, get_request("/requirements")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, answer) = send(&router, reread()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(answer.contains("acknowledged"), "{answer}");
}
