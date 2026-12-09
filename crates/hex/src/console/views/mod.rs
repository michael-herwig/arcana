//! Views: the pages of the console, composed from the renderer, the layout,
//! the records and the comment store into server HTML.

/// Appends formatted text to a `String`; writing to a `String` cannot fail.
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {{
        use std::fmt::Write as _;
        let _ = write!($out, $($arg)*);
    }};
}

mod adr;
mod plan;
mod record;
mod records;
mod review;
mod session;
mod shell;
mod threads;
mod topic;
mod typed;

#[cfg(test)]
mod tests;

use super::ConsoleState;
use super::error::Error;
use super::routes::Route;
use shell::{Frame, document, esc, needs_you, overview_seed, unread_seed};

pub use topic::register;

pub(crate) use plan::has_graph;

/// A complete HTML page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Html(pub String);

/// The page for `route`.
///
/// # Errors
/// `not_found` for a missing record, thread or item, `policy` for a forbidden path.
pub fn page(route: Route, state: &ConsoleState) -> Result<Html, Error> {
    let bare = matches!(
        route,
        Route::Records { .. } | Route::RecordReview { .. } | Route::Inbox | Route::InboxItem { .. }
    );
    let Html(html) = routed(route, state)?;
    let html = if html.contains(record::COMPOSER) {
        html.replace(record::COMPOSER, &shell::composer(state))
    } else if bare && let Some(at) = html.find("</main>") {
        // The pages without a record of their own take the composer at the end of `main`.
        let mut out = html;
        out.insert_str(at, &shell::composer(state));
        out
    } else {
        html
    };
    // The Comment switch and the status bar's comment controls belong to pages that have a composer.
    let (tools, bar) = if html.contains("<hex-composer id=\"composer\"") {
        (shell::COMMENT_TOOLS, shell::COMMENT_BAR)
    } else {
        ("", "")
    };
    Ok(Html(
        html.replace(shell::TOOLS_MARK, tools)
            .replace(shell::BAR_MARK, bar),
    ))
}

fn routed(route: Route, state: &ConsoleState) -> Result<Html, Error> {
    match route {
        Route::Record { path } => record_page(state, &decode(&path)?),
        Route::RecordThreads { path } => threads_page(state, &decode(&path)?),
        Route::RecordDag { path } => framed(state, &plan::dag_page(state, &decode(&path)?, None)?),
        Route::RecordStep { path, step } => framed(
            state,
            &plan::step_page(state, &decode(&path)?, &decode(&step)?)?,
        ),
        Route::RecordReview { path } => review::page(state, &decode(&path)?),
        Route::Records { query } => records::page(state, &query),
        Route::Home => session::home(state),
        Route::Inbox => session::inbox(state, None),
        Route::InboxItem { id } => session::inbox(state, Some(&decode(&id)?)),
        Route::Activity => session::activity(state),
        Route::Gallery { ws } if state.config.gallery || cfg!(debug_assertions) => {
            hex_ui::gallery_html(ws)
                .map(Html)
                .map_err(|error| Error::internal(format!("the gallery cannot be built: {error}")))
        }
        _ => Err(Error::not_found("this path has no page")),
    }
}

/// Decodes a request path once. The HTTP layer has already refused links,
/// ignored files and traversal; a path that cannot be a record path is
/// refused again here because `page` is also called without it.
fn decode(raw: &str) -> Result<String, Error> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut rest = raw.as_bytes().iter().copied();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let hi = rest.next().and_then(|b| char::from(b).to_digit(16));
            let lo = rest.next().and_then(|b| char::from(b).to_digit(16));
            let (Some(hi), Some(lo)) = (hi, lo) else {
                return Err(Error::invalid_input("the path has a broken %-escape"));
            };
            bytes.push(u8::try_from(hi * 16 + lo).unwrap_or(b'/'));
        } else {
            bytes.push(byte);
        }
    }
    let path =
        String::from_utf8(bytes).map_err(|_| Error::invalid_input("the path is not UTF-8"))?;
    if path.contains(['\\', '\0']) || path.split('/').any(|part| part.is_empty() || part == "..") {
        return Err(Error::invalid_input("the path is not a record path"));
    }
    Ok(path)
}

/// The date of the file's last change, `YYYY-MM-DD` in UTC; empty when unknown.
fn updated(state: &ConsoleState, path: &str) -> String {
    let modified =
        std::fs::metadata(state.config.worktree.join(path)).and_then(|meta| meta.modified());
    let stamp = modified
        .ok()
        .and_then(|time| jiff::Timestamp::try_from(time).ok());
    stamp.map_or_else(String::new, |stamp| {
        jiff::tz::TimeZone::UTC
            .to_datetime(stamp)
            .date()
            .to_string()
    })
}

fn record_page(state: &ConsoleState, path: &str) -> Result<Html, Error> {
    let built = record::build(state, path)?;
    let needs = needs_you(state);
    let main = if built.model.detected.record_type == super::model::RecordType::Adr {
        adr::page(state, &built, &updated(state, path), needs)
    } else {
        format!(
            "{}{}{}{}",
            record::article(&built, &updated(state, path), needs),
            record::margin(&built),
            record::COMPOSER,
            record::TEMPLATES,
        )
    };
    document(&Frame {
        title: &built.title,
        current: None,
        needs,
        unread: &unread_seed(state),
        overview: &overview_seed(state),
        main: &main,
    })
    .map(Html)
}

fn threads_page(state: &ConsoleState, path: &str) -> Result<Html, Error> {
    let built = record::build(state, path)?;
    let main = format!(
        "<h1>Comments on {}</h1>\n<p><a href=\"/r/{}\">Back to the record</a></p>\n{}{}",
        esc(&built.title),
        esc(path),
        record::margin(&built),
        record::TEMPLATES,
    );
    document(&Frame {
        title: &format!("Comments on {}", built.title),
        current: None,
        needs: needs_you(state),
        unread: &unread_seed(state),
        overview: &overview_seed(state),
        main: &main,
    })
    .map(Html)
}

fn framed(state: &ConsoleState, page: &plan::Page) -> Result<Html, Error> {
    document(&Frame {
        title: &page.title,
        current: None,
        needs: needs_you(state),
        unread: &unread_seed(state),
        overview: &overview_seed(state),
        main: &page.main,
    })
    .map(Html)
}
