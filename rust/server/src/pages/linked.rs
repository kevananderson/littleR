//! Text shown on a page with the indexes written in it as boxed links: gray
//! for an r index, a lighter gray for a p index, and a pale red box with a
//! line through it, which is not a link, for an index that does not exist.
use std::collections::HashSet;

use data_files::index_text::{self, Piece};
use data_files::{Orm, PIndex, RIndex};

use super::PageError;

/// The indexes that exist.
#[derive(Default)]
pub(super) struct Known {
    r: HashSet<RIndex>,
    p: HashSet<PIndex>,
}

impl Known {
    pub(super) async fn load(orm: &Orm) -> Result<Self, PageError> {
        Ok(Self {
            r: orm.requirements().await?.into_keys().collect(),
            p: orm.projects().await?.into_keys().collect(),
        })
    }

    /// Whether the requirement `r` exists.
    pub(super) fn has_r(&self, r: RIndex) -> bool {
        self.r.contains(&r)
    }

    /// Whether the project `p` exists.
    pub(super) fn has_p(&self, p: PIndex) -> bool {
        self.p.contains(&p)
    }

    /// The r indexes that exist, sorted and separated by spaces, for a
    /// page's script.
    pub(super) fn r_list(&self) -> String {
        let mut r: Vec<_> = self.r.iter().collect();
        r.sort();
        r.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The p indexes that exist, as [`Known::r_list`] gives the r indexes.
    pub(super) fn p_list(&self) -> String {
        let mut p: Vec<_> = self.p.iter().collect();
        p.sort();
        p.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// `text` as HTML, with its r indexes boxed, and its p indexes too if
    /// `with_p`, as the text of a project can name projects and a
    /// requirement's cannot.
    pub(super) fn html(&self, text: &str, with_p: bool) -> String {
        let mut html = String::new();
        for piece in index_text::pieces(text, with_p) {
            match piece {
                Piece::Text(text) => html.push_str(&escape(text)),
                Piece::R(r) if self.r.contains(&r) => html.push_str(&format!(
                    r#"<a href="/requirement/{r}" class="badge index-badge">{r}</a>"#
                )),
                Piece::P(p) if self.p.contains(&p) => html.push_str(&format!(
                    r#"<a href="/project/{p}" class="badge index-badge p-index-badge">{p}</a>"#
                )),
                Piece::R(r) => html.push_str(&missing(&r.to_string(), "requirement")),
                Piece::P(p) => html.push_str(&missing(&p.to_string(), "project")),
            }
        }
        html
    }
}

/// The box of an index that does not exist.
fn missing(index: &str, what: &str) -> String {
    format!(
        r#"<span class="badge index-badge index-missing" title="No such {what}">{index}</span>"#
    )
}

/// `text` with the characters that mean something in HTML written as entities,
/// as the page templates write them.
pub(super) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&#38;"),
            '<' => escaped.push_str("&#60;"),
            '>' => escaped.push_str("&#62;"),
            '"' => escaped.push_str("&#34;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known {
            r: [RIndex::new(1).unwrap()].into(),
            p: [PIndex::new(1).unwrap()].into(),
        }
    }

    #[test]
    fn indexes_become_boxes() {
        assert_eq!(
            known().html("<b> r00000001, r00000002", false),
            r#"&#60;b&#62; <a href="/requirement/r00000001" class="badge index-badge">r00000001</a>, <span class="badge index-badge index-missing" title="No such requirement">r00000002</span>"#
        );
        assert_eq!(known().html("p000001", false), "p000001");
        assert_eq!(
            known().html("p000001 p000002", true),
            r#"<a href="/project/p000001" class="badge index-badge p-index-badge">p000001</a> <span class="badge index-badge index-missing" title="No such project">p000002</span>"#
        );
    }
}
