//! The page frame every console page shares: skip link, top bar, status bar,
//! the single live region and the key sheet. Its markup follows the gallery's
//! `shell.html`; a test compares the two.

use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::inbox::InboxFilter;
use crate::console::model::{Author, ConsolePrefs, InboxItem, InboxKind, InboxState, Thread};
use crate::console::proto::SessionState;
use crate::console::records::relations::{is_active, kind_word};
use crate::console::ws::receiver;

/// The brand mark, as in the gallery frame.
const BRAND: &str = "<svg viewBox=\"0 0 64 64\" aria-hidden=\"true\" focusable=\"false\"><path class=\"mk-a mk-heavy\" d=\"M32 5 55.4 18.5v27L32 59 8.6 45.5v-27z\" stroke-linejoin=\"round\"/><path class=\"mk-a mk-light\" d=\"M32 11.5 49.8 21.75v20.5L32 52.5 14.2 42.25v-20.5z\"/><path class=\"mk-a mk-heavy\" d=\"M40 32h15.4M28 38.93 20.3 52.25M28 25.07 20.3 11.75\"/><path class=\"mk-b\" d=\"M40 32 36 38.93H28L24 32l4-6.93h8z\"/></svg>";

/// The tab icon: the brand glyph as a self-contained SVG data URI (the CSP allows
/// `data:` images), with the light and dark brand colours of `tokens.css`.
const FAVICON: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64' fill='none'%3E%3Cstyle%3E.a{stroke:%238a5800}.b{fill:%23006a80}@media (prefers-color-scheme:dark){.a{stroke:%23e3b766}.b{fill:%2355dcec}}%3C/style%3E%3Cpath class='a' stroke-width='5' stroke-linejoin='round' d='M32 5 55.4 18.5v27L32 59 8.6 45.5v-27z'/%3E%3Cpath class='a' stroke-width='5' d='M40 32h15.4M28 38.93 20.3 52.25M28 25.07 20.3 11.75'/%3E%3Cpath class='b' d='M40 32 36 38.93H28L24 32l4-6.93h8z'/%3E%3C/svg%3E";

/// The views of the top bar: key, path, label.
const NAV: [(&str, &str, &str); 4] = [
    ("home", "/", "Home"),
    ("records", "/records", "Records"),
    ("inbox", "/inbox", "Inbox"),
    ("activity", "/activity", "Activity"),
];

/// The key sheet, as in the gallery frame.
const KEY_SHEET: &str = "<dialog id=\"keys\" aria-labelledby=\"keys-title\">\n<div class=\"sheet\">\n<div class=\"sheet-head\">\n<h2 id=\"keys-title\">Keyboard shortcuts</h2>\n<button type=\"button\" class=\"btn btn-g\" data-act=\"layer.close\">Close <kbd>Esc</kbd></button>\n</div>\n<p data-keys-off hidden>Single-key shortcuts are off in your preferences. Ctrl+K and Esc still work.</p>\n<table>\n<thead><tr><th scope=\"col\">Keys</th><th scope=\"col\">Action</th><th scope=\"col\">Where</th></tr></thead>\n<tbody data-keys-rows></tbody>\n</table>\n</div>\n</dialog>\n";

/// `text` with the characters HTML gives meaning escaped.
pub(super) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// The words of the needs-you counter: one phrase for the header readout and
/// the status bar.
pub(super) fn needs_phrase(count: usize) -> String {
    match count {
        0 => "Nothing needs you".to_owned(),
        1 => "1 needs you".to_owned(),
        n => format!("{n} need you"),
    }
}

/// The decision items of the session that wait for the human: open (pending) or
/// proceeded (handed off), session-wide. Comments and presses never count, and
/// neither does a blocked step.
pub(super) fn waiting_decisions(state: &ConsoleState) -> Vec<InboxItem> {
    let filter = InboxFilter {
        state: None,
        limit: 500,
        cursor: None,
    };
    match state.inbox.list(&filter) {
        Ok(page) => page
            .items
            .into_iter()
            .filter(|item| {
                item.kind == InboxKind::DecisionAnswer
                    && matches!(item.state, InboxState::Pending | InboxState::HandedOff)
            })
            .collect(),
        Err(error) => {
            tracing::warn!(%error, "the inbox could not be counted for the needs-you readout");
            Vec::new()
        }
    }
}

/// How many decisions of the session wait for the human.
pub(super) fn needs_you(state: &ConsoleState) -> usize {
    waiting_decisions(state).len()
}

/// The escaped JSON the live overview starts from: the records that are active or carry
/// an open clarification, as `[path, kind, title, state, open, updated, active]`, and the
/// waiting decisions as `[item id, record path]`. Other records matter only once an event names them.
pub(super) fn overview_seed(state: &ConsoleState) -> String {
    let index = state.records.index();
    let mut recs: Vec<serde_json::Value> = Vec::new();
    let decisions = waiting_decisions(state);
    for rec in index.records.values() {
        let active = is_active(rec.kind, &rec.state);
        let decided = decisions.iter().any(|item| item.record == rec.path);
        if active || rec.open > 0 || decided {
            recs.push(serde_json::json!([
                rec.path,
                kind_word(rec.kind),
                rec.title,
                rec.state,
                rec.open,
                super::session::modified(state, &rec.path),
                u8::from(active),
            ]));
        }
    }
    let pairs: Vec<[&str; 2]> = decisions
        .iter()
        .map(|item| [item.id.as_str(), item.record.as_str()])
        .collect();
    esc(&serde_json::json!({ "recs": recs, "decisions": pairs }).to_string())
}

/// What the human last saw of an item is compared with this: the item's state, and the id of the
/// newest agent message of its thread. A change since the human opened the item means unread.
pub(super) fn item_sig(item: &InboxItem, thread: Option<&Thread>) -> String {
    let agent = thread
        .and_then(|t| t.events.iter().rev().find(|e| e.author == Author::Agent))
        .map_or("", |e| e.id.as_str());
    let state = serde_json::to_value(item.state)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    format!("{state}/{agent}")
}

/// The escaped JSON `[[item id, thread or "", signature], ...]` the unread badge starts from.
pub(super) fn unread_seed(state: &ConsoleState) -> String {
    let filter = InboxFilter {
        state: None,
        limit: 200,
        cursor: None,
    };
    let Ok(page) = state.inbox.list(&filter) else {
        return esc("[]");
    };
    let rows: Vec<[String; 3]> = page
        .items
        .iter()
        .filter(|item| item.state != InboxState::Withdrawn)
        .map(|item| {
            let thread = item
                .thread
                .as_deref()
                .and_then(|id| state.comments.thread(id).ok());
            [
                item.id.clone(),
                item.thread.clone().unwrap_or_default(),
                item_sig(item, thread.as_ref()),
            ]
        })
        .collect();
    esc(&serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_owned()))
}

/// The words of the serving session's state in the "Send to" list.
const fn session_word(state: SessionState) -> &'static str {
    match state {
        SessionState::Working => "working",
        SessionState::Idle => "idle",
        SessionState::Waiting => "waiting",
    }
}

/// The composer's "Send to" field: a select naming every receiver, and the
/// line that says no session is live. "This session" carries its state and
/// the rung that reads a comment of this page; "Note on the record" is
/// always there. The clone's other sessions follow, marked `data-gate-only`
/// and `hidden`: a page relayed by the gate shows the live ones, one that
/// is not never does, and an ended one stays disabled either way.
fn send_to(state: &ConsoleState) -> String {
    let held = state.session.snapshot();
    let mut out = String::from(
        "<label for=\"composer-to\">Send to</label>\n\
         <select id=\"composer-to\" name=\"to\" data-field=\"to\">\n",
    );
    let this = held.session_id.as_deref().filter(|_| held.bound);
    if let Some(id) = this {
        put!(
            out,
            "<option value=\"{}\" selected>This session {} \u{b7} {} \u{b7} read at the next tool call</option>\n",
            esc(id),
            esc(&id8(id)),
            session_word(held.state),
        );
    }
    put!(
        out,
        "<option value=\"none\"{}>Note on the record (no agent)</option>\n",
        if this.is_none() { " selected" } else { "" },
    );
    for peer in receiver::peers(&state.config.common_dir) {
        if this == Some(peer.session.as_str()) {
            continue;
        }
        let worktree = if peer.worktree.is_empty() {
            "unknown worktree"
        } else {
            &peer.worktree
        };
        let (disabled, ended) = if peer.live {
            ("", "")
        } else {
            (" disabled", " \u{b7} ended")
        };
        put!(
            out,
            "<option value=\"{}\" data-gate-only hidden{disabled}>{} \u{b7} session {}{ended}</option>\n",
            esc(&peer.session),
            esc(worktree),
            esc(&id8(&peer.session)),
        );
    }
    out.push_str("</select>\n");
    if this.is_none() {
        out.push_str(
            "<p data-field=\"no-session\">No live session. The thread stays on the record; \
             any console of this clone that opens the record shows it.</p>\n",
        );
    }
    out
}

/// The first 8 characters of a session id.
fn id8(id: &str) -> String {
    id.chars().take(8).collect()
}

/// Where the page bar's Comment switch goes, and where the status bar's chip,
/// selection button and `#cm-pos` go: `page` fills both on a page with a
/// composer and drops them on any other.
pub(super) const TOOLS_MARK: &str = "<!--comment-tools-->";
pub(super) const BAR_MARK: &str = "<!--comment-bar-->";
pub(super) const COMMENT_TOOLS: &str = "<button type=\"button\" class=\"btn btn-g\" data-act=\"comment.mode\" aria-pressed=\"false\" aria-keyshortcuts=\"c\">Comment</button>\n";
pub(super) const COMMENT_BAR: &str = "<span class=\"chip\" data-chip=\"comment-mode\" hidden>Comment mode</span>\n<button type=\"button\" class=\"btn btn-p\" data-act=\"comment.open\" hidden>Comment on selected text</button>\n<span id=\"cm-pos\" role=\"status\" aria-live=\"polite\" hidden></span>\n";

/// The page-level `hex-composer`: the bottom sheet the client opens on a
/// target. The form carries the target's trail, the quote, the line field
/// for a code part, who gets it and what the agent will read.
pub(super) fn composer(state: &ConsoleState) -> String {
    format!(
        "<hex-composer id=\"composer\" data-c-skip>\n\
<form data-act=\"comment.create\" role=\"region\" aria-label=\"Comment\" hidden>\n\
<nav aria-label=\"Target\" data-field=\"target\"><ol></ol></nav>\n\
<blockquote data-field=\"quote\"></blockquote>\n\
<label for=\"composer-body\">Comment</label>\n\
<textarea id=\"composer-body\" name=\"body\" maxlength=\"4000\"></textarea>\n\
<label for=\"composer-lines\" data-field=\"lines-label\" hidden>Line or range</label>\n\
<input id=\"composer-lines\" name=\"lines\" data-field=\"lines\" autocomplete=\"off\" hidden>\n\
{}\
<details data-field=\"agent-gets\">\n<summary>What the agent gets</summary>\n\
<p data-field=\"preview\"></p>\n</details>\n\
<p data-field=\"hint\">Select text and press c to comment on it. With nothing selected, c turns on comment mode: arrow keys move, Enter comments, Escape leaves.</p>\n\
<p data-field=\"notice\" role=\"alert\" hidden></p>\n\
<div class=\"actions\">\n\
<button type=\"submit\" class=\"btn btn-p\">Send <kbd>Ctrl</kbd> + <kbd>Enter</kbd></button>\n\
<button type=\"button\" class=\"btn btn-g\" data-act=\"comment.close\">Close</button>\n\
</div>\n</form>\n</hex-composer>\n",
        send_to(state)
    )
}

/// What a page puts into the frame.
pub(super) struct Frame<'a> {
    /// The tab title, without the product name.
    pub(super) title: &'a str,
    /// The view marked current in the top bar, by its key.
    pub(super) current: Option<&'a str>,
    /// The session-wide needs-you count.
    pub(super) needs: usize,
    /// The inbox items the unread badge starts from, as `unread_seed` writes them.
    pub(super) unread: &'a str,
    /// The live overview's starting records, as `overview_seed` writes them.
    pub(super) overview: &'a str,
    /// The content of `main`.
    pub(super) main: &'a str,
}

/// The preferences as the escaped JSON the shell reads from `data-prefs`.
pub(super) fn prefs_attr(prefs: ConsolePrefs) -> Result<String, Error> {
    serde_json::to_string(&prefs)
        .map(|json| esc(&json))
        .map_err(|error| Error::internal(format!("the preferences cannot be embedded: {error}")))
}

/// The head lines a diagram needs. A page whose `main` holds a drawn block or a
/// refusal figure links `hex-diagram.css`; every page names the asset in `template#hex-diagram-css` for
/// `hex.js` to append when a morph brings the first block, and names the module in
/// `template#hex-diagram-js` for it to import; it names the frame set in
/// `<meta name="hex-frame">`. A build without the asset links and names nothing; a
/// frame hash that is not 16 lowercase hex digits is not written.
fn diagram_head(main: &str) -> String {
    let mut out = String::new();
    if let Some(css) = hex_ui::asset_url("hex-diagram.css") {
        // The server writes both markers; author text is escaped, so it cannot forge them.
        if main.contains("<hex-diagram") || main.contains(" class=\"dg-off\"") {
            put!(out, "<link rel=\"stylesheet\" href=\"{css}\">\n");
        }
        put!(
            out,
            "<template id=\"hex-diagram-css\" data-href=\"{css}\"></template>\n"
        );
    }
    if let Some(js) = hex_ui::asset_url("hex-diagram.js") {
        put!(
            out,
            "<template id=\"hex-diagram-js\" data-href=\"{js}\"></template>\n"
        );
    }
    if let Some(hash) = crate::console::diagram::frame::frame_hash()
        && hash.len() == 16
        && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        put!(out, "<meta name=\"hex-frame\" content=\"{hash}\">\n");
    }
    out
}

/// The complete page: the frame around `frame.main`.
///
/// # Errors
/// `internal` when an embedded asset is missing.
pub(super) fn document(frame: &Frame<'_>) -> Result<String, Error> {
    let asset = |file: &str| {
        hex_ui::asset_url(file)
            .ok_or_else(|| Error::internal(format!("asset {file} is not embedded")))
    };
    let mut out = String::with_capacity(frame.main.len() + 4096);
    put!(
        out,
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{} - hex console</title>\n<link rel=\"icon\" href=\"{FAVICON}\">\n\
         <link rel=\"stylesheet\" href=\"{}\">\n{}\
         <script type=\"module\" src=\"{}\"></script>\n</head>\n\
         <body data-hex-credential=\"link\">\n<hex-shell data-ws=\"/ws/v1\" data-prefs=\"{}\">\n\
         <a class=\"skip\" href=\"#main\">Skip to content</a>\n<header class=\"top\">\n\
         <a class=\"brand\" href=\"/\">{BRAND}hex <span>console</span></a>\n\
         <nav aria-label=\"Views\">\n<ul class=\"views\">\n",
        esc(frame.title),
        asset("hex.css")?,
        diagram_head(frame.main),
        asset("hex.js")?,
        prefs_attr(crate::console::server::prefs())?,
    );
    for (key, href, label) in NAV {
        let current = if frame.current == Some(key) {
            " aria-current=\"page\""
        } else {
            ""
        };
        if key == "home" {
            put!(
                out,
                "<li><a href=\"{href}\" data-nav=\"{key}\"{current} data-records-seed=\"{}\">{label}<span class=\"nav-badge\" data-waiting-badge aria-hidden=\"true\" hidden></span><span class=\"sr-only\" data-waiting-name></span></a></li>\n",
                frame.overview
            );
            continue;
        }
        if key == "inbox" {
            put!(
                out,
                "<li><a href=\"{href}\" data-nav=\"{key}\"{current} data-unread-seed=\"{}\">{label}<span class=\"nav-badge\" data-unread-badge aria-hidden=\"true\" hidden></span><span class=\"sr-only\" data-unread-name></span></a></li>\n",
                frame.unread
            );
            continue;
        }
        put!(
            out,
            "<li><a href=\"{href}\" data-nav=\"{key}\"{current}>{label}</a></li>\n"
        );
    }
    put!(
        out,
        "</ul>\n</nav>\n<div class=\"tools\">\n<!--comment-tools-->\
         <button type=\"button\" class=\"btn btn-g\" data-act=\"theme.cycle\" aria-keyshortcuts=\"t\">Theme: <span data-theme-name>auto</span></button>\n\
         <button type=\"button\" class=\"btn btn-g btn-i\" data-act=\"keys.show\" aria-keyshortcuts=\"?\"><kbd>?</kbd><span class=\"sr-only\"> Keyboard shortcuts</span></button>\n\
         </div>\n</header>\n<div class=\"ribbon\" data-ribbon role=\"region\" aria-label=\"Active records\" hidden></div>\n<main id=\"main\" tabindex=\"-1\">\n{}\n</main>\n\
         <footer class=\"bar\">\n\
         <span class=\"glyph\" data-s=\"idle\" data-conn>No live session</span>\n\
         <span class=\"glyph\" data-s=\"idle\" data-session hidden></span>\n\
         <a href=\"/inbox\" data-needs>{}</a>\n<span data-topic=\"inbox\" hidden></span>\n<span data-topic=\"session\" hidden></span>\n<span data-topic=\"records\" hidden></span>\n<!--comment-bar-->\
         <hex-status id=\"status\" role=\"status\" aria-live=\"polite\" aria-atomic=\"true\"></hex-status>\n\
         <span class=\"hint\"><kbd>?</kbd> shortcuts</span>\n</footer>\n\
         <div class=\"toasts\" data-toasts></div>\n{KEY_SHEET}</hex-shell>\n</body>\n</html>\n",
        frame.main,
        needs_phrase(frame.needs),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::console::{Config, paths, runfiles};

    fn state() -> (tempfile::TempDir, ConsoleState) {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = ConsoleState::new(Config::new(dir.path(), dir.path()));
        (dir, state)
    }

    /// A session lock held by a server whose registration names `pid`.
    fn peer(dir: &std::path::Path, session: &str, server: &str, pid: u32, worktree: &str) {
        let lock = paths::session_lock_file(dir, session).expect("lock path");
        runfiles::create_json(&lock, &json!({"schema_version": 1, "server_id": server}))
            .expect("lock");
        let registration = paths::registration_file(dir, server).expect("registration path");
        runfiles::create_json(
            &registration,
            &json!({
                "schema_version": 1, "server_id": server, "epoch": "e", "pid": pid,
                "ancestry": [], "port": 1, "hook_secret": "s", "worktree": worktree,
                "common_dir": "", "session_id": session, "started": "2026-01-01T00:00:00Z",
                "api": {"ws": 1, "hook": 1, "gate": 1}
            }),
        )
        .expect("registration");
    }

    #[test]
    fn without_a_session_the_list_holds_the_note_and_the_line_says_so() {
        let (_dir, state) = state();
        let html = send_to(&state);
        assert!(
            html.contains("<option value=\"none\" selected>Note on the record (no agent)</option>"),
            "{html}"
        );
        assert!(!html.contains("This session"), "{html}");
        assert!(
            html.contains("No live session. The thread stays on the record; any console of this clone that opens the record shows it."),
            "{html}"
        );
    }

    #[test]
    fn this_session_leads_with_its_state_and_rung() {
        let (_dir, state) = state();
        state.session.set_session("3f2a91c0-aaaa-bbbb", true);
        let html = send_to(&state);
        assert!(
            html.contains("<option value=\"3f2a91c0-aaaa-bbbb\" selected>This session 3f2a91c0 \u{b7} idle \u{b7} read at the next tool call</option>"),
            "{html}"
        );
        assert!(!html.contains("No live session"), "{html}");
        let note = html.find("Note on the record").expect("the note");
        assert!(
            html.find("This session").expect("this session") < note,
            "{html}"
        );
    }

    #[test]
    fn other_sessions_are_gate_only_and_an_ended_one_is_disabled() {
        let (dir, state) = state();
        state.session.set_session("aaaaaaaa-1", true);
        peer(
            dir.path(),
            "aaaaaaaa-1",
            "srv-me",
            std::process::id(),
            "/w/mine",
        );
        peer(
            dir.path(),
            "bbbbbbbb-2",
            "srv-b",
            std::process::id(),
            "/w/second",
        );
        peer(dir.path(), "cccccccc-3", "srv-c", u32::MAX, "/w/third");
        let html = send_to(&state);
        assert!(
            html.contains("<option value=\"bbbbbbbb-2\" data-gate-only hidden>second \u{b7} session bbbbbbbb</option>"),
            "{html}"
        );
        assert!(
            html.contains("<option value=\"cccccccc-3\" data-gate-only hidden disabled>third \u{b7} session cccccccc \u{b7} ended</option>"),
            "{html}"
        );
        assert_eq!(
            html.matches("aaaaaaaa").count(),
            2,
            "this session once, by value and label: {html}"
        );
    }
}
