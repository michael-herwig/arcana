//! The overview of the registered sessions.

use super::{PageError, frame};

/// The page at `GET /` of a paired browser, and the frame of `/open`. The
/// daemon adds its `hex-mode` meta and the session list before `</main>`.
///
/// # Errors
/// [`PageError::Asset`] when the stylesheet or the script is not embedded.
pub fn overview_page() -> Result<String, PageError> {
    frame(
        "hex sessions",
        Some("gate-overview.js"),
        "<h1>hex sessions</h1><p id=\"status\" role=\"status\"></p>",
    )
}
