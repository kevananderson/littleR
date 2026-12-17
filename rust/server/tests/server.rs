//! Integration tests for the user interface server, using a small set of
//! data files in a temp folder.
use std::path::PathBuf;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use data_files::Orm;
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

/// Like [`orm`], with the given project files. The folder is removed again,
/// since the ORM reads its files only once.
fn orm_with(test: &str, config: &str, projects: &[(&str, &str)]) -> Orm {
    let root: PathBuf =
        std::env::temp_dir().join(format!("server-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (path, text) in [
        ("config/config.toml", config),
        (
            "requirements/service.yml",
            "\
r00000010:
  type: service
  title: Tenth
  requirement: The tenth.
r00000002:
  type: service
  title: <b>Second</b>
  requirement: The second.
  component: gui
  label:
  - menu
",
        ),
        (
            "requirements/software.yml",
            "r00000001:\n  type: software\n  title: First\n  requirement: The first.\n",
        ),
    ]
    .iter()
    .chain(projects)
    {
        let path = root.join("requirements").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let orm = Orm::open_from(&root).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    orm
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
    let content_type = response.headers()[header::CONTENT_TYPE].to_str().unwrap().to_string();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, content_type, String::from_utf8(body.to_vec()).unwrap())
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
    let place = |text: &str| page.find(text).unwrap_or_else(|| panic!("{text} not found"));
    assert!(place("r00000001") < place("r00000002"));
    assert!(place("r00000002") < place("r00000010"));
    for cell in ["<td>software</td>", "<td>First</td>", "<td>gui</td>", ">menu</span>"] {
        place(cell);
    }
}

#[tokio::test]
async fn projects_are_listed_in_index_order() {
    let (status, _, page) = get("projects", "/projects").await;
    assert_eq!(status, StatusCode::OK);
    let place = |text: &str| page.find(text).unwrap_or_else(|| panic!("{text} not found"));
    assert!(place("<td>p000001</td>") < place("<td>Gamma</td>"));
    assert!(place("<td>Gamma</td>") < place("<td>p000002</td>"));
    assert!(place("<td>p000002</td>") < place("<td>p000010</td>"));
    assert!(place("<td>p000010</td>") < place("<td>Beta</td>"));
    assert!(!page.contains("There are no projects."));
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

#[tokio::test]
async fn every_page_has_the_menu() {
    for (path, expected) in [
        ("/", StatusCode::OK),
        ("/requirements", StatusCode::OK),
        ("/projects", StatusCode::OK),
        ("/no/such/page", StatusCode::NOT_FOUND),
    ] {
        let (status, _, page) = get("menu", path).await;
        assert_eq!(status, expected, "{path}");
        assert!(page.contains(r#"href="/">littleR</a>"#), "{path}");
        assert!(page.contains(r#"href="/requirements">Requirements</a>"#), "{path}");
        assert!(page.contains(r#"href="/projects">Projects</a>"#), "{path}");
    }
}

#[tokio::test]
async fn pages_use_only_built_in_files() {
    let (_, _, page) = get("offline", "/requirements").await;
    assert!(page.contains(r#"href="/static/bootstrap.min.css""#));
    assert!(!page.contains("http://") && !page.contains("https://"));

    let (status, content_type, css) = get("css", "/static/bootstrap.min.css").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/css"));
    assert!(css.contains("Bootstrap"));
}

#[tokio::test]
async fn server_answers_on_the_local_address() {
    let server = Server::new(orm("run", "[server]\nport = 0")).await.unwrap();
    let url = server.url();
    let address = url.trim_start_matches("http://").trim_end_matches('/').to_string();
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
