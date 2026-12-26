//! What the pages that make changes share: the header their scripts send,
//! how sent text is cleaned up, and why a change was not made.
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use super::PageError;

/// Header the page scripts send with every edit. Other websites cannot make a
/// browser send it to this server, so they cannot make edits.
pub(super) const EDIT_HEADER: &str = "x-littler-edit";

/// Checks that the edit came from a littleR page.
pub(super) fn from_page(headers: &HeaderMap) -> Result<(), EditError> {
    if headers.contains_key(EDIT_HEADER) {
        Ok(())
    } else {
        Err(EditError::NotFromPage)
    }
}

/// Text from a text area, with the line endings browsers send changed to the
/// ones in the files. Blank text becomes empty.
pub(super) fn text(value: &str) -> String {
    let value = value.replace("\r\n", "\n");
    if value.trim().is_empty() {
        String::new()
    } else {
        value
    }
}

/// Text from a one-line box, without spaces at either end.
pub(super) fn one_line(value: &str) -> String {
    value.trim().to_string()
}

/// Why an edit was not made. Shown by the page's script as plain text.
#[derive(Debug, thiserror::Error)]
pub(super) enum EditError {
    #[error("Edits can only be made from the littleR page.")]
    NotFromPage,
    /// What does not exist.
    #[error("{0}")]
    NotFound(&'static str),
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Failed(#[from] PageError),
}

/// The message for a requirement that does not exist.
pub(super) const NO_REQUIREMENT: &str = "The requirement does not exist.";
/// The message for a project that does not exist.
pub(super) const NO_PROJECT: &str = "The project does not exist.";

impl From<data_files::Error> for EditError {
    fn from(e: data_files::Error) -> Self {
        use data_files::Error;
        match e {
            Error::RequirementNotFound(_) => Self::NotFound(NO_REQUIREMENT),
            Error::ProjectNotFound(_) => Self::NotFound(NO_PROJECT),
            Error::InvalidRequirement { reason, .. }
            | Error::InvalidProject { reason, .. }
            | Error::InvalidConfig { reason } => Self::Invalid(reason),
            e => Self::Failed(e.into()),
        }
    }
}

impl IntoResponse for EditError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::NotFromPage => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Failed(e) => {
                log::error!("{e}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The change could not be made. See the log for details.",
                )
                    .into_response();
            }
        };
        (status, self.to_string()).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_uses_the_line_endings_of_the_files() {
        assert_eq!(text("a\r\nb\r\n"), "a\nb\n");
        assert_eq!(text(" \r\n "), "");
        assert_eq!(one_line("  a b "), "a b");
    }
}
