//! The session pages: home, the inbox with its item pages, and activity.
//! Their markup follows the gallery fragments `hex-inbox.html` and
//! `parts.html`; the pages are server HTML and the socket patches the rows.

use std::collections::BTreeMap;

use super::Html;
use super::record::TEMPLATES;
use super::shell::{Frame, document, esc, needs_phrase, needs_you};
use super::threads::{Placed, thread_html};
use super::typed::pill;
use crate::console::ConsoleState;
use crate::console::anchor::resolve_indexed;
use crate::console::error::Error;
use crate::console::inbox::InboxFilter;
use crate::console::model::{AnchorState, InboxItem, InboxKind, InboxState, Thread};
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
/// Tool calls each agent box lists.
const CALLS_PER_AGENT: usize = 10;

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

/// A stamp as `2026-12-08 18:03 UTC`: the no-JS text of a `<hex-time>`.
fn plain_time(stamp: &str) -> String {
    match stamp.strip_suffix('Z').and_then(|body| body.get(..16)) {
        Some(head) => format!("{} UTC", head.replacen('T', " ", 1)),
        None => stamp.to_owned(),
    }
}

/// The agent session as a key/value table; its pill and last-heard stamp
/// follow the `session` topic through `data-session-pill` and `data-last-heard`.
fn session_line(state: &ConsoleState) -> String {
    let snap = state.session.snapshot();
    let (key, word) = match snap.state {
        SessionState::Working => ("active", "Working"),
        SessionState::Waiting => ("pending", "Waiting for input"),
        SessionState::Idle => ("info", "Idle"),
    };
    let session = match &snap.session_id {
        Some(id) => format!("<code>{}</code>", esc(id)),
        None => "No agent session has reported to this console yet.".to_owned(),
    };
    let heard = match &snap.last_hook_seen {
        Some(seen) => format!(
            "<hex-time data-last-heard datetime=\"{0}\">{1}</hex-time>",
            esc(seen),
            esc(&plain_time(seen))
        ),
        None => "<hex-time data-last-heard datetime=\"\">Not yet</hex-time>".to_owned(),
    };
    let pill = format!("<span data-session-pill>{}</span>", pill(key, word));
    format!(
        "<table class=\"kv\">\n<tbody>\n\
         <tr><th scope=\"row\">State</th><td>{pill}</td></tr>\n\
         <tr><th scope=\"row\">Session</th><td>{session}</td></tr>\n\
         <tr><th scope=\"row\">Last heard</th><td>{heard}</td></tr>\n\
         </tbody>\n</table>\n"
    )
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

fn row(item: &InboxItem, pane: &str, current: bool) -> String {
    let (key, word) = stage(item.state);
    let id = esc(&item.id);
    let pane = esc(pane);
    let mut out = format!(
        "<li id=\"inbox-row-{id}\" data-c=\"\" data-key=\"{id}\" data-pane=\"{pane}\" data-s=\"{key}\"><a href=\"#inbox-detail-{pane}\" \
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
    item_actions(item, &mut out);
    out.push_str("</div>\n");
    out
}

/// Withdraw and reassign, for an item that has not been answered.
fn item_actions(item: &InboxItem, out: &mut String) {
    if matches!(item.state, InboxState::Pending | InboxState::HandedOff) {
        let id = esc(&item.id);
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
}

/// The pane of a comment thread, shared by every inbox item of the thread:
/// the anchored quote and the messages from the record's own `hex-thread`
/// (so reply and resolve are the record page's actions), and a link to the
/// anchor in the record.
fn thread_pane(state: &ConsoleState, item: &InboxItem, thread: &Thread) -> String {
    let pane = esc(&thread.id);
    let number = state
        .comments
        .threads(&thread.record)
        .ok()
        .and_then(|all| all.iter().position(|other| other.id == thread.id))
        .map_or(1, |at| at + 1);
    let anchor = thread.events.iter().find_map(|event| event.anchor.as_ref());
    let resolved = anchor.and_then(|anchor| {
        let (_, indexed) = state.comments.indexed(&thread.record).ok()?;
        Some(resolve_indexed(anchor, &indexed))
    });
    let mark = match resolved.as_ref().map(|resolved| resolved.state) {
        Some(AnchorState::Anchored | AnchorState::Fuzzy) => "anchor",
        _ => "thread",
    };
    let place = anchor
        .and_then(|anchor| anchor.part.as_ref())
        .map(|part| match part.lines {
            Some((from, to)) if from != to => format!("{}, lines {from}-{to}", part.label),
            Some((line, _)) => format!("{}, line {line}", part.label),
            None => part.label.clone(),
        });
    let mut out =
        format!("<div id=\"inbox-detail-{pane}\" tabindex=\"-1\" data-detail=\"{pane}\">\n");
    put!(out, "<p>{}", subject(item));
    if let Some(place) = place {
        put!(out, ", {}", esc(&place));
    }
    put!(
        out,
        ". <a class=\"btn btn-g\" data-field=\"context\" href=\"{}\">Go to context</a></p>\n",
        record_href(&thread.record, Some(&format!("{mark}-{}", thread.id)))
    );
    out.push_str(&thread_html(&Placed {
        number,
        thread,
        resolved,
    }));
    item_actions(item, &mut out);
    out.push_str("</div>\n");
    out
}

/// The tab buttons and one panel of rows per tab, onto `main`.
fn inbox_tabs(
    main: &mut String,
    items: &[&InboxItem],
    pane_of: &dyn Fn(&InboxItem) -> String,
    current: Option<&str>,
) {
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
            main.push_str(&row(
                item,
                &pane_of(item),
                current == Some(item.id.as_str()),
            ));
            rows += 1;
        }
        put!(
            main,
            "</ul>\n<p data-empty{}>{empty}</p>\n</div>\n",
            if rows == 0 { "" } else { " hidden" }
        );
    }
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
    let mut threads: BTreeMap<&str, Thread> = BTreeMap::new();
    for thread in items.iter().filter_map(|item| item.thread.as_deref()) {
        if let Ok(loaded) = state.comments.thread(thread) {
            threads.insert(thread, loaded);
        }
    }
    let pane_of = |item: &InboxItem| -> String {
        item.thread
            .as_deref()
            .filter(|thread| threads.contains_key(thread))
            .unwrap_or(&item.id)
            .to_owned()
    };
    let current = chosen
        .as_ref()
        .map(|item| item.id.as_str())
        .or_else(|| items.first().map(|item| item.id.as_str()));
    let mut main = String::from(
        "<h1>Inbox</h1>\n<p>Decisions and comments waiting for the agent.</p>\n\
         <div class=\"panel\" id=\"inbox-panel\">\n<div class=\"panel-head\"><h2>Items</h2></div>\n\
         <hex-inbox id=\"inbox\">\n<div class=\"tabs\">\n<div role=\"tablist\" aria-label=\"Inbox filter\">\n",
    );
    inbox_tabs(&mut main, &items, &pane_of, current);
    main.push_str(
        "</div>\n<template id=\"inbox-row-template\"><li data-s=\"open\"><a href=\"#inbox\" data-act=\"inbox.select\">\
         <span class=\"glyph\" data-s=\"open\" data-field=\"state\">Open</span> <span data-field=\"kind\"></span> \
         <span data-field=\"record\"></span> <span data-field=\"anchor_id\"></span> \
         <span data-field=\"control\"></span> <span data-field=\"decision\"></span> \
         <span data-field=\"created\"></span></a></li></template>\n",
    );
    let mut shown: Vec<String> = Vec::new();
    for item in &items {
        let owner = pane_of(item);
        if shown.contains(&owner) {
            continue;
        }
        match threads.get(owner.as_str()) {
            Some(thread) => main.push_str(&thread_pane(state, item, thread)),
            None => main.push_str(&detail(state, item)),
        }
        shown.push(owner);
    }
    // Live comment events patch the threads of the panes; they need the page's thread templates.
    if !threads.is_empty() {
        main.push_str(TEMPLATES);
        let mut records: Vec<&str> = threads
            .values()
            .map(|thread| thread.record.as_str())
            .collect();
        records.sort_unstable();
        records.dedup();
        for record in records {
            put!(
                main,
                "<span data-topic=\"comments\" data-key=\"{}\" hidden></span>\n",
                esc(record)
            );
        }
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

/// `/activity`: one box per agent with its running tool and its last tool calls,
/// newest first. The `hex-ui` agent board patches the boxes from live events.
///
/// # Errors
/// `internal` when an embedded asset is missing.
pub(super) fn activity(state: &ConsoleState) -> Result<Html, Error> {
    let mut main =
        String::from("<h1>Activity</h1>\n<p>What the agents of this session are doing.</p>\n");
    main.push_str(&session_line(state));
    // The boxes follow the session lane of the activity topic, which has no key.
    main.push_str("<span data-topic=\"activity\" hidden></span>\n");
    let events = state.activity.ring(EVENTS_SHOWN);
    // One entry per tool call: its latest event replaces the earlier ones in place.
    let mut agents: BTreeMap<&str, Vec<&ActivityEvent>> = BTreeMap::new();
    for event in &events {
        let calls = agents
            .entry(event.agent_id.as_deref().unwrap_or(""))
            .or_default();
        match calls
            .iter_mut()
            .find(|c| c.tool_use_id == event.tool_use_id)
        {
            Some(slot) => *slot = event,
            None => calls.push(event),
        }
    }
    main.push_str("<section aria-labelledby=\"act-agents\">\n<h2 id=\"act-agents\">Agents</h2>\n");
    if agents.is_empty() {
        main.push_str(
            "<p data-agent-empty>No tool calls yet. They appear after the agent's first hook call.</p>\n",
        );
    }
    main.push_str("<ul class=\"agent-board\" data-agent-board>\n");
    for (agent, calls) in &agents {
        main.push_str(&agent_card(agent, calls));
    }
    main.push_str("</ul>\n</section>\n");
    frame(state, "Activity", "activity", &main)
}

/// One agent box: the badge with the running tool, then up to [`CALLS_PER_AGENT`] calls.
fn agent_card(agent: &str, calls: &[&ActivityEvent]) -> String {
    let running = calls.iter().rev().find(|c| c.phase == ToolPhase::Started);
    let (badge, shown) = match (running, calls.last()) {
        (Some(call), _) => ("active", Some(call)),
        (None, Some(call)) if call.phase == ToolPhase::Failed => ("failed", Some(call)),
        _ => ("idle", None),
    };
    let tool = shown.map_or("idle", |c| {
        if c.summary.is_empty() {
            &c.tool_name
        } else {
            &c.summary
        }
    });
    let name = if agent.is_empty() { "main" } else { agent };
    let mut out = String::new();
    put!(
        out,
        "<li data-agent-card=\"{id}\"><details{open}><summary>\
         <hex-activity data-s=\"{badge}\" data-agent=\"{id}\"><span data-field=\"agent\">{name}</span> \
         <span data-field=\"tool\">{tool}</span></hex-activity> \
         <span data-field=\"elapsed\"></span></summary>\n\
         <ol class=\"agent-hist\" tabindex=\"0\" aria-label=\"Recent tool calls of {name}\">\n",
        id = esc(agent),
        open = if badge == "idle" { "" } else { " open" },
        name = esc(name),
        tool = esc(tool),
    );
    for call in calls.iter().rev().take(CALLS_PER_AGENT) {
        let (key, _) = phase(call.phase);
        put!(
            out,
            "<li data-call=\"{}\"><span class=\"glyph\" data-s=\"{key}\"></span> <b>{}</b> <span>{}</span></li>\n",
            esc(&call.tool_use_id),
            esc(&call.tool_name),
            esc(&call.summary)
        );
    }
    out.push_str("</ol></details></li>\n");
    out
}
