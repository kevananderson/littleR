//! The page that shows one project, with its requirements as a numbered
//! outline.
use askama::Template;
use axum::extract::{Path, State};
use axum::response::Response;
use data_files::project::Node;
use data_files::{Orm, PIndex, Project, RIndex, Requirements};

use super::{not_found, render, shown_title, PageError};

#[derive(Template)]
#[template(path = "project.html")]
struct ProjectPage {
    p: PIndex,
    project: Project,
    outline: Vec<OutlineRow>,
}

/// One requirement of the outline.
struct OutlineRow {
    /// Its place in the outline, such as `1.2`.
    number: String,
    /// How deep it is; 0 at the top.
    depth: usize,
    r: RIndex,
    /// Its title, or its requirement when it has none. Empty if the
    /// requirement does not exist.
    text: String,
}

/// Shows the project at `/project/<p index>`.
pub(super) async fn page(
    State(orm): State<Orm>,
    Path(p): Path<String>,
) -> Result<Response, PageError> {
    let Ok(p) = p.parse::<PIndex>() else {
        return not_found().await;
    };
    let Some(project) = orm.project(p).await? else {
        return not_found().await;
    };
    let requirements = orm.requirements().await?;
    let mut outline = Vec::new();
    add_rows(&project.organization, "", 0, &requirements, &mut outline);
    render(&ProjectPage {
        p,
        project,
        outline,
    })
}

/// Add the rows for `nodes` and everything below them, numbered after
/// `prefix`.
fn add_rows(
    nodes: &[Node],
    prefix: &str,
    depth: usize,
    requirements: &Requirements,
    rows: &mut Vec<OutlineRow>,
) {
    for (i, node) in nodes.iter().enumerate() {
        let number = format!("{prefix}{}", i + 1);
        rows.push(OutlineRow {
            number: number.clone(),
            depth,
            r: node.r,
            text: requirements.get(&node.r).map(shown_title).unwrap_or_default(),
        });
        add_rows(&node.children, &format!("{number}."), depth + 1, requirements, rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_numbered_as_an_outline() {
        let node = |n, children| Node {
            r: RIndex::new(n).unwrap(),
            children,
        };
        let tree = [node(1, vec![node(2, vec![]), node(3, vec![node(4, vec![])])]), node(5, vec![])];
        let mut rows = Vec::new();
        add_rows(&tree, "", 0, &Requirements::new(), &mut rows);
        let numbers: Vec<_> = rows.iter().map(|row| (row.number.as_str(), row.depth)).collect();
        assert_eq!(numbers, [("1", 0), ("1.1", 1), ("1.2", 1), ("1.2.1", 2), ("2", 0)]);
    }
}
