//! The session pages: home, the inbox with its item pages, and activity.
//! Their markup follows the gallery fragments `hex-inbox.html` and
//! `parts.html`; the pages are server HTML and the socket patches the rows.

use std::collections::BTreeMap;

use super::Html;
use super::shell::{Frame, document, esc, needs_phrase, needs_you};
use super::typed::pill;
use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::inbox::InboxFilter;
use crate::console::model::{InboxItem, InboxKind, InboxState};
use crate::console::proto::{ActivityEvent, SessionState, ToolPhase};
use crate::console::render::{Card, card};
use crate::queue::store;

/// Items the inbox page lists; the store holds at most 200 pending ones.
const LIST_LIMIT: usize = 200;
/// Files listed per record folder on the home page.
const RECORDS_PER_FOLDER: usize = 50;
/// Tool events the activity page lists.
const EVENTS_SHOWN: usize = 100;
/// Tool events the home page lists.
const EVENTS_ON_HOME: usize = 5;

/// Record folders of the home page: path under the worktree, heading.
const RECORD_FOLDERS: [(&str, &str); 6] = [
    (".agents/plans", "Plans"),
    (".agents/adrs", "Decisions"),
    (".agents/discussions", "Discussions"),
    (".agents/specs", "Specs"),
    (".agents/research", "Research"),
    (".agents/reviews", "Reviews"),
];

/// The filter tabs of the inbox: key, label, states it holds, list label, empty text.
const TABS: [(&str, &str, &str, &str, &str); 2] = [
    (
        "open",
        "Open",
        "open proceeded",
        "Open decisions",
        "Nothing needs you. Next step: ask the agent to continue the plan.",
    ),
    (
        "answered",
        "Answered",
        "answered expired",
        "Answered decisions",
        "Nothing is answered yet. Next step: answer an open decision.",
    ),
];

/// `raw` as a URL path: everything but unreserved characters and `/` escaped.
fn pct(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            put!(out, "%{byte:02X}");
        }
    }
    out
}

fn record_href(record: &str, anchor: Option<&str>) -> String {
    let mut href = format!("/r/{}", pct(record));
    if let Some(anchor) = anchor {
        put!(href, "#{}", pct(anchor));
    }
    esc(&href)
}

/// The row state and the word an item shows for its life stage.
const fn stage(state: InboxState) -> (&'static str, &'static str) {
    match state {
        InboxState::Pending => ("open", "Open"),
        InboxState::HandedOff => ("proceeded", "Proceeded"),
        InboxState::Acknowledged => ("answered", "Answered"),
        InboxState::Expired => ("expired", "Expired"),
        InboxState::Withdrawn => ("expired", "Withdrawn"),
    }
}

const fn kind_word(kind: InboxKind) -> &'static str {
    match kind {
        InboxKind::Comment => "comment",
        InboxKind::Reply => "reply",
        InboxKind::Press => "press",
        InboxKind::Choice => "choice",
        InboxKind::DecisionAnswer => "decision_answer",
    }
}

/// The pill and the sentence for the agent session.
fn session_line(state: &ConsoleState) -> String {
    let snap = state.session.snapshot();
    let (key, word) = match snap.state {
        SessionState::Working => ("active", "Working"),
        SessionState::Waiting => ("pending", "Waiting for input"),
        SessionState::Idle => ("info", "Idle"),
    };
    let detail = match (&snap.session_id, &snap.last_hook_seen) {
        (Some(id), Some(seen)) => format!("Session {}, last heard {}.", esc(id), esc(seen)),
        (Some(id), None) => format!("Session {}.", esc(id)),
        _ => "No agent session has reported to this console yet.".to_owned(),
    };
    format!("<p>{} {detail}</p>\n", pill(key, word))
}

fn frame(state: &ConsoleState, title: &str, current: &str, main: &str) -> Result<Html, Error> {
    document(&Frame {
        title,
        current: Some(current),
        needs: needs_you(state),
        main,
    })
    .map(Html)
}

fn record_list(state: &ConsoleState, folder: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(state.config.worktree.join(folder))
        .into_iter()
        .flatten()
        .flatten()
        // `file_type` does not follow links, so a symlink is never listed.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .collect();
    names.sort();
    names.truncate(RECORDS_PER_FOLDER);
    names
}

/// `/`: the session, what needs the human, the records and the latest tool calls.
///
/// # Errors
/// `internal` when an embedded asset is missing.
pub(super) fn home(state: &ConsoleState) -> Result<Html, Error> {
    let mut main = String::from(
        "<h1>Session</h1>\n<p>This console serves the records of this worktree.</p>\n\
         <section aria-labelledby=\"home-session\">\n<h2 id=\"home-session\">Agent session</h2>\n",
    );
    main.push_str(&session_line(state));
    put!(
        main,
        "<p><a href=\"/inbox\">{}</a></p>\n</section>\n",
        needs_phrase(needs_you(state))
    );
    main.push_str(
        "<section aria-labelledby=\"home-records\">\n<h2 id=\"home-records\">Records</h2>\n",
    );
    let mut listed = false;
    for (folder, heading) in RECORD_FOLDERS {
        let names = record_list(state, folder);
        if names.is_empty() {
            continue;
        }
        listed = true;
        put!(main, "<h3>{heading}</h3>\n<ul>\n");
        for name in names {
            put!(
                main,
                "<li><a href=\"{}\">{}</a></li>\n",
                record_href(&format!("{folder}/{name}"), None),
                esc(&name)
            );
        }
        main.push_str("</ul>\n");
    }
    if !listed {
        main.push_str(
            "<p>No plans, decisions or research files were found under .agents. \
             Ask the agent for a link with hex_console_link to open a record.</p>\n",
        );
    }
    main.push_str(
        "</section>\n<section aria-labelledby=\"home-activity\">\n\
         <h2 id=\"home-activity\">Recent activity</h2>\n",
    );
    let events = state.activity.ring(EVENTS_ON_HOME);
    if events.is_empty() {
        main.push_str("<p>No tool calls yet. They appear after the agent's first hook call.</p>\n");
    } else {
        main.push_str("<ul>\n");
        for event in events.iter().rev() {
            put!(
                main,
                "<li>{}: {} {}</li>\n",
                esc(event.agent_id.as_deref().unwrap_or("main")),
                esc(&event.tool_name),
                esc(&event.summary)
            );
        }
        main.push_str("</ul>\n");
    }
    main.push_str("<p><a href=\"/activity\">All activity</a></p>\n</section>\n");
    frame(state, "Session", "home", &main)
}

fn row(item: &InboxItem, current: bool) -> String {
    let (key, word) = stage(item.state);
    let id = esc(&item.id);
    let mut out = format!(
        "<li id=\"inbox-row-{id}\" data-c=\"\" data-key=\"{id}\" data-s=\"{key}\"><a href=\"#inbox-detail-{id}\" \
         data-act=\"inbox.select\"{}><span class=\"glyph\" data-s=\"{key}\" data-field=\"state\">{word}</span> \
         <span data-field=\"kind\">{}</span> <span data-field=\"record\">{}</span>",
        if current {
            " aria-current=\"true\""
        } else {
            ""
        },
        kind_word(item.kind),
        esc(&item.record)
    );
    for (field, value) in [
        ("anchor_id", &item.anchor_id),
        ("control", &item.control),
        ("decision", &item.decision),
    ] {
        if let Some(value) = value {
            put!(out, " <span data-field=\"{field}\">{}</span>", esc(value));
        }
    }
    put!(
        out,
        " <span data-field=\"created\">{}</span></a></li>\n",
        esc(&item.created)
    );
    out
}

/// What the item is, as one line with its record linked.
fn subject(item: &InboxItem) -> String {
    let link = format!(
        "<a href=\"{}\">{}</a>",
        record_href(&item.record, item.anchor_id.as_deref()),
        esc(&item.record)
    );
    match (&item.decision, item.kind) {
        (Some(decision), InboxKind::DecisionAnswer) => {
            format!("Decision {} on {link}", esc(decision))
        }
        _ => format!("{} on {link}", kind_word(item.kind)),
    }
}

/// The card of the decision `item` answers when it was raised with
/// `--source`: the options of the version asked about, with the answer.
/// `None` for a decision raised without a source or one the queue lost.
fn sourced_card(state: &ConsoleState, item: &InboxItem, decision: &str) -> Option<String> {
    let queue = store::read_queue(&state.config.common_dir).ok()??;
    let question = queue
        .records
        .into_iter()
        .map(|stored| stored.question)
        .find(|question| question.id == decision && question.source.is_some())?;
    let id = format!("inbox-decision-{}", item.id);
    let attrs = format!(" ref=\"{}\"", esc(decision));
    let answer = item.body.lines().next();
    let mut out = String::new();
    // The gate's confirm link and the fallback line come from the gate's health,
    // which the console does not read yet: a one-way card shows its options and no button.
    card(
        Some(&state.config.worktree),
        &Card {
            question: &question,
            state: "answered",
            answer,
            id: &id,
            attrs: &attrs,
            gate_link: None,
            fallback: None,
        },
        &mut out,
    );
    Some(out)
}

fn detail(state: &ConsoleState, item: &InboxItem) -> String {
    let (key, word) = stage(item.state);
    let id = esc(&item.id);
    let mut out = format!("<div id=\"inbox-detail-{id}\" tabindex=\"-1\" data-detail=\"{id}\">\n");
    let question = format!(
        "<p id=\"inbox-q-{id}\"><span class=\"glyph\" data-s=\"{key}\">{word}</span> {}</p>\n",
        subject(item)
    );
    let answer = || {
        let mut text = format!("<p data-field=\"answer\">Answer: {}</p>\n", esc(&item.body));
        if item.proposal == Some(true) {
            text.push_str("<p>This answer is an unattested proposal.</p>\n");
        }
        text
    };
    let sourced = match (item.kind, &item.decision) {
        (InboxKind::DecisionAnswer, Some(decision)) => sourced_card(state, item, decision),
        _ => None,
    };
    if let Some(card) = sourced {
        out.push_str(&card);
        if item.proposal == Some(true) {
            out.push_str("<p>This answer is an unattested proposal.</p>\n");
        }
    } else if let (InboxKind::DecisionAnswer, Some(decision)) = (item.kind, &item.decision) {
        put!(
            out,
            "<hex-decision id=\"inbox-decision-{id}\" ref=\"{}\" data-s=\"{key}\">\n{question}{}</hex-decision>\n",
            esc(decision),
            answer()
        );
    } else {
        out.push_str(&question);
        if !item.body.is_empty() {
            put!(out, "<p data-field=\"body\">{}</p>\n", esc(&item.body));
        }
        if let Some(values) = &item.values {
            put!(
                out,
                "<p data-field=\"values\">Chosen: {}</p>\n",
                esc(&values.join(", "))
            );
        }
    }
    if matches!(item.state, InboxState::Pending | InboxState::HandedOff) {
        for (act, label) in [
            ("inbox.withdraw", "Withdraw"),
            ("inbox.reassign", "Reassign"),
        ] {
            put!(
                out,
                "<button type=\"button\" class=\"btn btn-g\" data-act=\"{act}\" data-key=\"{id}\">{label}</button>\n"
            );
        }
    }
    out.push_str("</div>\n");
    out
}

/// `/inbox` and `/inbox/<id>`: every item that has not been withdrawn, the
/// one named by `selected` marked current.
///
/// # Errors
/// `not_found` for an unknown `selected`, `unavailable` when the store cannot be read.
pub(super) fn inbox(state: &ConsoleState, selected: Option<&str>) -> Result<Html, Error> {
    let chosen = selected.map(|id| state.inbox.get(id)).transpose()?;
    let page = state.inbox.list(&InboxFilter {
        state: None,
        limit: LIST_LIMIT,
        cursor: None,
    })?;
    let items: Vec<&InboxItem> = page
        .items
        .iter()
        .filter(|item| item.state != InboxState::Withdrawn)
        .collect();
    let current = chosen
        .as_ref()
        .map(|item| item.id.as_str())
        .or_else(|| items.first().map(|item| item.id.as_str()));
    let mut main = String::from(
        "<h1>Inbox</h1>\n<p>Decisions and comments waiting for the agent.</p>\n\
         <div class=\"panel\" id=\"inbox-panel\">\n<div class=\"panel-head\"><h2>Items</h2></div>\n\
         <hex-inbox id=\"inbox\">\n<div class=\"tabs\">\n<div role=\"tablist\" aria-label=\"Inbox filter\">\n",
    );
    let in_tab =
        |states: &str, item: &InboxItem| states.split(' ').any(|s| s == stage(item.state).0);
    for (at, (key, label, states, _, _)) in TABS.iter().enumerate() {
        let count = items.iter().filter(|item| in_tab(states, item)).count();
        put!(
            main,
            "<button type=\"button\" role=\"tab\" id=\"inbox-tab-{key}\" aria-selected=\"{}\" \
             aria-controls=\"inbox-panel-{key}\"{} data-act=\"tab\">{label} <span class=\"badge\">{count}</span></button>\n",
            at == 0,
            if at == 0 { "" } else { " tabindex=\"-1\"" }
        );
    }
    main.push_str("</div>\n");
    for (key, _, states, list_label, empty) in TABS {
        put!(
            main,
            "<div role=\"tabpanel\" id=\"inbox-panel-{key}\" aria-labelledby=\"inbox-tab-{key}\" data-states=\"{states}\">\n\
             <ul aria-label=\"{list_label}\">\n"
        );
        let mut rows = 0;
        for item in items.iter().filter(|item| in_tab(states, item)) {
            main.push_str(&row(item, current == Some(item.id.as_str())));
            rows += 1;
        }
        put!(
            main,
            "</ul>\n<p data-empty{}>{empty}</p>\n</div>\n",
            if rows == 0 { "" } else { " hidden" }
        );
    }
    main.push_str(
        "</div>\n<template id=\"inbox-row-template\"><li data-s=\"open\"><a href=\"#inbox\" data-act=\"inbox.select\">\
         <span class=\"glyph\" data-s=\"open\" data-field=\"state\">Open</span> <span data-field=\"kind\"></span> \
         <span data-field=\"record\"></span> <span data-field=\"anchor_id\"></span> \
         <span data-field=\"control\"></span> <span data-field=\"decision\"></span> \
         <span data-field=\"created\"></span></a></li></template>\n",
    );
    for item in &items {
        main.push_str(&detail(state, item));
    }
    main.push_str("</hex-inbox>\n</div>\n");
    if page.truncated {
        put!(
            main,
            "<p>Showing the first {LIST_LIMIT} of {} items.</p>\n",
            page.total
        );
    }
    if let Some(item) = chosen.filter(|item| item.state == InboxState::Withdrawn) {
        put!(
            main,
            "<p>Item {} was withdrawn. It concerned {}.</p>\n",
            esc(&item.id),
            subject(&item)
        );
    }
    frame(state, "Inbox", "inbox", &main)
}

const fn phase(phase: ToolPhase) -> (&'static str, &'static str) {
    match phase {
        ToolPhase::Started => ("active", "Running"),
        ToolPhase::Finished => ("done", "Done"),
        ToolPhase::Failed => ("failed", "Failed"),
    }
}

/// `/activity`: one badge per agent, then the latest tool calls, newest first.
///
/// # Errors
/// `internal` when an embedded asset is missing.
pub(super) fn activity(state: &ConsoleState) -> Result<Html, Error> {
    let mut main =
        String::from("<h1>Activity</h1>\n<p>What the agents of this session are doing.</p>\n");
    main.push_str(&session_line(state));
    // The badges follow the session lane of the activity topic, which has no key.
    main.push_str("<span data-topic=\"activity\" hidden></span>\n");
    let events = state.activity.ring(EVENTS_SHOWN);
    if events.is_empty() {
        main.push_str("<p>No tool calls yet. They appear after the agent's first hook call.</p>\n");
        return frame(state, "Activity", "activity", &main);
    }
    let mut latest: BTreeMap<&str, &ActivityEvent> = BTreeMap::new();
    for event in &events {
        latest.insert(event.agent_id.as_deref().unwrap_or(""), event);
    }
    main.push_str(
        "<section aria-labelledby=\"act-agents\">\n<h2 id=\"act-agents\">Agents</h2>\n<ul>\n",
    );
    for (agent, event) in latest {
        let (key, _) = phase(event.phase);
        let (badge, tool) = match event.phase {
            ToolPhase::Finished => ("idle", "idle".to_owned()),
            _ => (
                key,
                if event.summary.is_empty() {
                    event.tool_name.clone()
                } else {
                    event.summary.clone()
                },
            ),
        };
        put!(
            main,
            "<li><hex-activity data-s=\"{badge}\" data-agent=\"{}\"><span data-field=\"agent\">{}</span> \
             <span data-field=\"tool\">{}</span></hex-activity></li>\n",
            esc(agent),
            esc(if agent.is_empty() { "main" } else { agent }),
            esc(&tool)
        );
    }
    main.push_str(
        "</ul>\n</section>\n<section aria-labelledby=\"act-events\">\n<h2 id=\"act-events\">Recent tool calls</h2>\n\
         <div class=\"scroll\"><table class=\"tbl\">\n\
         <thead><tr><th scope=\"col\">Agent</th><th scope=\"col\">Step</th><th scope=\"col\">Tool</th>\
         <th scope=\"col\">State</th><th scope=\"col\">What</th></tr></thead>\n<tbody>\n",
    );
    for event in events.iter().rev() {
        let (key, word) = phase(event.phase);
        put!(
            main,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td><span class=\"glyph\" data-s=\"{key}\">{word}</span></td><td>{}</td></tr>\n",
            esc(event.agent_id.as_deref().unwrap_or("main")),
            esc(event.step.as_deref().unwrap_or("")),
            esc(&event.tool_name),
            esc(&event.summary)
        );
    }
    main.push_str("</tbody>\n</table></div>\n</section>\n");
    frame(state, "Activity", "activity", &main)
}
