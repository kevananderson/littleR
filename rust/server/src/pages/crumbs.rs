//! The breadcrumbs bar, down the left side of every page with the menu.
//!
//! The pages visited are kept newest first in a cookie, shared by every tab:
//! requirement pages and project views show as crumbs in the bar, and the
//! Requirements list, the Projects list and the page for creating a
//! requirement are kept without being shown. The server draws the bar into
//! each page as the cookies say: the width and folding of the bar are kept in
//! a second cookie. What the page does with the bar is in `static/crumbs.js`.
use askama::Template;
use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use data_files::{Orm, PIndex, RIndex};

use super::linked::Known;
use super::PageError;

/// The cookie with the pages visited, newest first.
const STACK_COOKIE: &str = "littler_crumbs";
/// The cookie with the width of the bar and whether it is folded.
const BAR_COOKIE: &str = "littler_bar";
/// The most pages kept.
const MOST: usize = 250;
/// The most projects shown in the bar; the others stay on the stack.
const SHOWN_PROJECTS: usize = 10;
/// Where a page's template puts the bar.
const MARKER: &str = "<!--littler-breadcrumbs-->";
/// The narrowest and widest the bar can be made, in pixels.
const WIDTHS: (u32, u32) = (48, 1200);

/// A page kept on the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    R(RIndex),
    P(PIndex),
    Requirements,
    Projects,
    Config,
    New,
}

impl Entry {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "requirements" => Some(Self::Requirements),
            "projects" => Some(Self::Projects),
            "config" => Some(Self::Config),
            "new" => Some(Self::New),
            _ => text
                .parse()
                .map(Self::R)
                .or_else(|_| text.parse().map(Self::P))
                .ok(),
        }
    }

    /// The page shown at `path`, if a visit to it is kept.
    fn visited(path: &str) -> Option<Self> {
        match path {
            "/requirements" => Some(Self::Requirements),
            "/projects" => Some(Self::Projects),
            "/config" => Some(Self::Config),
            "/requirement/new" => Some(Self::New),
            _ => {
                if let Some(rest) = path.strip_prefix("/requirement/") {
                    // A requirement shown as part of a project is a visit to
                    // the requirement.
                    let r = match rest.split_once('/') {
                        Some((r, p)) => p.parse::<PIndex>().is_ok().then_some(r)?,
                        None => rest,
                    };
                    r.parse().ok().map(Self::R)
                } else {
                    let rest = path.strip_prefix("/project/")?;
                    let (p, view) = rest.split_once('/').unwrap_or((rest, ""));
                    matches!(view, "" | "config" | "add-remove")
                        .then(|| p.parse().ok().map(Self::P))
                        .flatten()
                }
            }
        }
    }

    fn text(self) -> String {
        match self {
            Self::R(r) => r.to_string(),
            Self::P(p) => p.to_string(),
            Self::Requirements => "requirements".into(),
            Self::Projects => "projects".into(),
            Self::Config => "config".into(),
            Self::New => "new".into(),
        }
    }

    fn exists(self, known: &Known) -> bool {
        match self {
            Self::R(r) => known.has_r(r),
            Self::P(p) => known.has_p(p),
            _ => true,
        }
    }
}

/// The pages visited, newest first, without repeats.
#[derive(Debug, Default, PartialEq, Eq)]
struct Stack(Vec<Entry>);

impl Stack {
    /// The stack a cookie's value holds; what is not understood is left out.
    fn parse(text: &str) -> Self {
        let mut stack = Self::default();
        for entry in text.split('.').filter_map(Entry::parse) {
            if !stack.0.contains(&entry) && stack.0.len() < MOST {
                stack.0.push(entry);
            }
        }
        stack
    }

    fn text(&self) -> String {
        self.0
            .iter()
            .map(|entry| entry.text())
            .collect::<Vec<_>>()
            .join(".")
    }

    /// Puts `entry` on top, taking it from where it was.
    fn visit(&mut self, entry: Entry) {
        self.0.retain(|kept| *kept != entry);
        self.0.insert(0, entry);
        self.0.truncate(MOST);
    }
}

/// How wide the bar is, and whether it is folded.
#[derive(Debug, Default, PartialEq, Eq)]
struct Look {
    width: Option<u32>,
    folded: bool,
}

impl Look {
    /// The look a cookie's value holds: `w` and the width in pixels, and `f`
    /// if folded, separated by dots.
    fn parse(text: &str) -> Self {
        let mut look = Self::default();
        for part in text.split('.') {
            if part == "f" {
                look.folded = true;
            } else if let Some(width) = part.strip_prefix('w').and_then(|w| w.parse().ok()) {
                look.width = Some(u32::clamp(width, WIDTHS.0, WIDTHS.1));
            }
        }
        look
    }
}

/// A crumb of the bar: the address and index of a requirement or project.
struct Crumb {
    href: String,
    text: String,
}

/// The bar: the projects on the stack, newest first and at most
/// [`SHOWN_PROJECTS`], above the requirements on the stack, newest first.
#[derive(Template)]
#[template(path = "crumbs.html")]
struct Bar {
    look: Look,
    /// The mark of the config the page is drawn with (see `watch.js`).
    stamp: String,
    projects: Vec<Crumb>,
    requirements: Vec<Crumb>,
}

impl Bar {
    fn new(stack: &Stack, look: Look, stamp: String) -> Self {
        let mut projects = Vec::new();
        let mut requirements = Vec::new();
        for entry in &stack.0 {
            match entry {
                Entry::R(r) => requirements.push(Crumb {
                    href: format!("/requirement/{r}"),
                    text: r.to_string(),
                }),
                Entry::P(p) if projects.len() < SHOWN_PROJECTS => projects.push(Crumb {
                    href: format!("/project/{p}"),
                    text: p.to_string(),
                }),
                _ => {}
            }
        }
        Self {
            look,
            stamp,
            projects,
            requirements,
        }
    }
}

/// The value of the cookie `name`, if the browser sent it.
fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// Draws the bar into a page that has a place for it, and keeps a visit to
/// the page on the stack. Pages whose requirement or project no longer
/// exists are left out of the stack.
pub(super) async fn draw(State(orm): State<Orm>, request: Request, next: Next) -> Response {
    let visit = (request.method() == Method::GET)
        .then(|| Entry::visited(request.uri().path()))
        .flatten();
    let sent = cookie(request.headers(), STACK_COOKIE)
        .unwrap_or_default()
        .to_string();
    let look = Look::parse(cookie(request.headers(), BAR_COOKIE).unwrap_or_default());
    let response = next.run(request).await;
    let is_html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"));
    if !is_html {
        return response;
    }
    match with_bar(&orm, response, &sent, visit, look).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

async fn with_bar(
    orm: &Orm,
    response: Response,
    sent: &str,
    visit: Option<Entry>,
    look: Look,
) -> Result<Response, PageError> {
    let (mut parts, body) = response.into_parts();
    // Pages are made here, so their size is known to be reasonable.
    let bytes = to_bytes(body, usize::MAX)
        .await
        .map_err(|error| PageError::Body(error.to_string()))?;
    let page = String::from_utf8_lossy(&bytes);
    if !page.contains(MARKER) {
        return Ok(Response::from_parts(parts, Body::from(bytes)));
    }
    let known = Known::load(orm).await?;
    let mut stack = Stack::parse(sent);
    stack.0.retain(|entry| entry.exists(&known));
    if let Some(entry) = visit.filter(|_| parts.status == StatusCode::OK) {
        stack.visit(entry);
    }
    let stamp = super::config::stamp(&orm.config().await?);
    let page = page.replacen(MARKER, &Bar::new(&stack, look, stamp).render()?, 1);
    let kept = stack.text();
    if kept != sent {
        let cookie = format!("{STACK_COOKIE}={kept}; Path=/; Max-Age=31536000; SameSite=Strict");
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            parts.headers.append(header::SET_COOKIE, value);
        }
    }
    parts.headers.remove(header::CONTENT_LENGTH);
    Ok(Response::from_parts(parts, Body::from(page)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(number: u32) -> Entry {
        Entry::R(format!("r{number:08}").parse().unwrap())
    }

    fn p(number: u32) -> Entry {
        Entry::P(format!("p{number:06}").parse().unwrap())
    }

    #[test]
    fn visits_are_kept_for_these_pages() {
        assert_eq!(Entry::visited("/requirement/r00000012"), Some(r(12)));
        assert_eq!(Entry::visited("/requirement/new"), Some(Entry::New));
        assert_eq!(Entry::visited("/requirements"), Some(Entry::Requirements));
        assert_eq!(Entry::visited("/projects"), Some(Entry::Projects));
        assert_eq!(Entry::visited("/project/p000001"), Some(p(1)));
        assert_eq!(Entry::visited("/project/p000001/config"), Some(p(1)));
        assert_eq!(Entry::visited("/project/p000001/add-remove"), Some(p(1)));
        assert_eq!(Entry::visited("/project/p000001/summary"), None);
        assert_eq!(Entry::visited("/requirement/r00000012/summary"), None);
        assert_eq!(Entry::visited("/requirement/r12"), None);
        assert_eq!(
            Entry::visited("/requirement/r00000012/p000001"),
            Some(r(12))
        );
        assert_eq!(Entry::visited("/requirement/r00000012/text"), None);
        assert_eq!(Entry::visited("/"), None);
    }

    #[test]
    fn a_visit_goes_on_top_once() {
        let mut stack = Stack::parse("r00000001.projects.p000002");
        stack.visit(p(2));
        assert_eq!(stack.text(), "p000002.r00000001.projects");
        stack.visit(Entry::New);
        assert_eq!(stack.text(), "new.p000002.r00000001.projects");
    }

    #[test]
    fn the_stack_keeps_250_pages_without_repeats_or_nonsense() {
        let stack = Stack::parse("r00000001.junk.r00000001.p1.new");
        assert_eq!(stack.text(), "r00000001.new");
        let mut stack = Stack::parse("");
        for number in 1..=300 {
            stack.visit(r(number));
        }
        assert_eq!(stack.0.len(), MOST);
        assert_eq!(stack.0[0], r(300));
        assert_eq!(stack.0[MOST - 1], r(51));
    }

    #[test]
    fn the_look_holds_the_width_and_folding() {
        assert_eq!(Look::parse(""), Look::default());
        let look = Look::parse("w200.f");
        assert_eq!((look.width, look.folded), (Some(200), true));
        assert_eq!(Look::parse("w5").width, Some(WIDTHS.0));
        assert_eq!(Look::parse("wide").width, None);
    }

    #[test]
    fn cookies_are_found_by_name() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("other=1; littler_crumbs=r00000001.new"),
        );
        assert_eq!(cookie(&headers, STACK_COOKIE), Some("r00000001.new"));
        assert_eq!(cookie(&headers, BAR_COOKIE), None);
    }

    #[test]
    fn projects_show_apart_from_requirements() {
        let stack = Stack::parse("requirements.r00000003.new.p000001.r00000002");
        let bar = Bar::new(&stack, Look::default(), String::new());
        let shown = |crumbs: &[Crumb]| {
            crumbs
                .iter()
                .map(|crumb| crumb.href.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&bar.projects), ["/project/p000001"]);
        assert_eq!(
            shown(&bar.requirements),
            ["/requirement/r00000003", "/requirement/r00000002"]
        );
    }

    #[test]
    fn at_most_10_projects_show() {
        let mut stack = Stack::default();
        for number in 1..=12 {
            stack.visit(p(number));
        }
        let bar = Bar::new(&stack, Look::default(), String::new());
        assert_eq!(bar.projects.len(), SHOWN_PROJECTS);
        assert_eq!(bar.projects[0].text, "p000012");
        assert_eq!(stack.0.len(), 12);
    }
}
