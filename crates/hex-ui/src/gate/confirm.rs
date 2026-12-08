//! The confirm view of one consent question.

use super::{PageError, frame};

/// The page at `GET /confirm/<sid>/<decision>`.
///
/// # Errors
/// [`PageError::Asset`] when the stylesheet or the script is not embedded.
pub fn confirm_page() -> Result<String, PageError> {
    frame(
        "Confirm an answer",
        Some("gate-confirm.js"),
        "<h1>Confirm an answer</h1>",
    )
}
