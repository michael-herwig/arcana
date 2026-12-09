//! The session pages: home, the inbox with its item pages, and activity.
//! Their markup follows the gallery fragments `hex-inbox.html` and
//! `parts.html`; the pages are server HTML and the socket patches the rows.

use std::collections::BTreeMap;

use super::Html;
use super::record::TEMPLATES;
use super::shell::{
    Frame, document, esc, item_sig, needs_phrase, needs_you, overview_seed, unread_seed,
    waiting_decisions,
};
use super::threads::{Placed, thread_html};
use super::typed::pill;
use crate::console::ConsoleState;
use crate::console::anchor::resolve_indexed;
use crate::console::error::Error;
use crate::console::inbox::InboxFilter;
use crate::console::model::{AnchorState, InboxItem, InboxKind, InboxState, Thread, excerpt};
use crate::console::proto::{ActivityEvent, SessionState, ToolPhase};
use crate::console::records::relations::{Index, is_active, kind_word as rec_kind};
use crate::console::render::{Card, card};
use crate::queue::store;

/// Items the inbox page lists; the store holds at most 200 pending ones.
const LIST_LIMIT: usize = 200;
/// Tool events the activity page lists.
const EVENTS_SHOWN: usize = 100;
/// Tool events the home page lists.
const EVENTS_ON_HOME: usize = 10;
/// Records the tables list at most.
const MAX_OVERVIEW_ROWS: usize = 1000;

/// Folders whose Markdown files the home table lists even when the records
/// index does not type them: path under the worktree and the type a file
/// there reads as without its content.
const RECORD_FOLDERS: [(&str, &str); 6] = [
    (".agents/plans", "plan"),
    (".agents/adrs", "adr"),
    (".agents/discussions", "discussion"),
    (".agents/specs", "spec"),
    (".agents/research", "research"),
    (".agents/reviews", "review"),
];

/// One row of the home table.
struct Item {
    path: String,
    kind: &'static str,
    title: String,
    state: String,
    open: usize,
    stamp: String,
    active: bool,
}

/// The indexed records, then the other Markdown files of the folders, as rows
/// newest first. An unindexed file keeps its file name as title and its
/// folder's type, which is a fallback, not a detection.
fn overview_items(state: &ConsoleState, index: &Index) -> Vec<Item> {
    let mut items: Vec<Item> = index
        .records
        .values()
        .map(|rec| Item {
            path: rec.path.clone(),
            kind: rec_kind(rec.kind),
            title: rec.title.clone(),
            state: rec.state.clone(),
            open: rec.open,
            stamp: String::new(),
            active: is_active(rec.kind, &rec.state),
        })
        .collect();
    for (folder, kind) in RECORD_FOLDERS {
        let Ok(dir) = std::fs::read_dir(state.config.worktree.join(folder)) else {
            continue;
        };
        for entry in dir.flatten() {
            // `file_type` does not follow links, so a symlink is never listed.
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let is_md = std::path::Path::new(&name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
            let path = format!("{folder}/{name}");
            if is_md
                && entry.file_type().is_ok_and(|t| t.is_file())
                && !index.records.contains_key(&path)
            {
                items.push(Item {
                    title: name.trim_end_matches(".md").to_owned(),
                    path,
                    kind,
                    state: String::new(),
                    open: 0,
                    stamp: String::new(),
                    active: false,
                });
            }
        }
    }
    items.truncate(MAX_OVERVIEW_ROWS);
    for item in &mut items {
        item.stamp = modified(state, &item.path);
    }
    items.sort_by(|a, b| b.stamp.cmp(&a.stamp).then_with(|| a.path.cmp(&b.path)));
    items
}
/// Tool calls each agent box lists.
const CALLS_PER_AGENT: usize = 10;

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
        unread: &unread_seed(state),
        overview: &overview_seed(state),
        main,
    })
    .map(Html)
}

/// `/`: the session, what is active and what waits for a decision, the newest
/// records and the latest tool calls.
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
    let index = state.records.index();
    let rows = overview_items(state, &index);
    main.push_str(&attention(state, &rows));
    main.push_str(&records_table(&rows, &Table::Recent));
    main.push_str(&recent_activity(state, &index));
    frame(state, "Session", "home", &main)
}

/// `/records`: every record in one table; `type` preselects the type chips.
///
/// # Errors
/// `internal` when an embedded asset is missing.
pub(super) fn records_page(state: &ConsoleState, query: &str) -> Result<Html, Error> {
    let index = state.records.index();
    let rows = overview_items(state, &index);
    let types: Vec<&str> = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("type="))
        .map_or_else(Vec::new, |value| {
            value.split(',').filter(|t| TYPES.contains(t)).collect()
        });
    let main = format!(
        "<h1>Records</h1>\n<p><a href=\"/records?status=open\">Open work grouped by program</a></p>\n{}",
        records_table(&rows, &Table::All(&types))
    );
    frame(state, "Records", "records", &main)
}

/// The record types a table filters by, in the order of its chips.
const TYPES: [&str; 7] = [
    "discussion",
    "adr",
    "plan",
    "spec",
    "research",
    "goal",
    "review",
];

/// Rows of the recent-records table on the home page.
const RECENT_ROWS: usize = 8;

/// Which records table to draw.
enum Table<'a> {
    /// The newest few rows, no toolbar, and a link to the whole table.
    Recent,
    /// Every row with the toolbar; the types are the chips pressed at load.
    All(&'a [&'a str]),
}

/// One `<li>` of the Active and Waiting lists; `note` says why a record waits.
fn overview_li(item: &Item, note: &str) -> String {
    let when = if item.stamp.is_empty() {
        String::new()
    } else {
        format!(
            "<hex-time datetime=\"{0}\">{1}</hex-time>",
            esc(&item.stamp),
            esc(&plain_time(&item.stamp))
        )
    };
    let title = if item.title.is_empty() {
        item.path.rsplit('/').next().unwrap_or(&item.path)
    } else {
        &item.title
    };
    let note = if note.is_empty() {
        String::new()
    } else {
        format!(" <span class=\"ov-note\">{}</span>", esc(note))
    };
    format!(
        "<li data-path=\"{p}\"><span class=\"ro-badge\" data-type=\"{k}\">{k}</span> \
         <a href=\"{href}\">{t}</a> {pill}{note} {when}</li>\n",
        p = esc(&item.path),
        k = item.kind,
        t = esc(title),
        href = record_href(&item.path, None),
        pill = rec_pill(&item.state),
    )
}

/// The words of why a record waits: its open clarifications and its pending decisions.
pub(super) fn waiting_note(open: usize, decisions: usize) -> String {
    let mut parts = Vec::new();
    if open > 0 {
        parts.push(format!("{open} to clarify"));
    }
    if decisions > 0 {
        parts.push(if decisions == 1 {
            "1 decision".to_owned()
        } else {
            format!("{decisions} decisions")
        });
    }
    parts.join(", ")
}

/// The "Active" and "Waiting for your decision" sections. The lists carry
/// `data-ov` so `records-live.ts` redraws them from the records topic.
fn attention(state: &ConsoleState, rows: &[Item]) -> String {
    let decisions = waiting_decisions(state);
    let decided = |path: &str| decisions.iter().filter(|d| d.record == path).count();
    let mut out = String::new();
    let sections = [
        (
            "active",
            "Active",
            "Nothing is active. Plans in execution and open discussions show here.",
        ),
        (
            "waiting",
            "Waiting for your decision",
            "Nothing waits for you.",
        ),
    ];
    for (key, title, empty) in sections {
        put!(
            out,
            "<section aria-labelledby=\"home-{key}\">\n<h2 id=\"home-{key}\">{title}</h2>\n<ul class=\"ov-list\" data-ov=\"{key}\">\n"
        );
        let mut any = false;
        for item in rows {
            let (n, d) = (item.open, decided(&item.path));
            let note = waiting_note(n, d);
            let keep = if key == "active" {
                item.active
            } else {
                n > 0 || d > 0
            };
            if keep {
                any = true;
                out.push_str(&overview_li(item, if key == "active" { "" } else { &note }));
            }
        }
        // A decision on a record the index does not list still waits.
        if key == "waiting" {
            let mut seen: Vec<&str> = Vec::new();
            for d in &decisions {
                if rows.iter().any(|r| r.path == d.record) || seen.contains(&d.record.as_str()) {
                    continue;
                }
                seen.push(&d.record);
                any = true;
                let item = Item {
                    path: d.record.clone(),
                    kind: "record",
                    title: String::new(),
                    state: String::new(),
                    open: 0,
                    stamp: String::new(),
                    active: false,
                };
                out.push_str(&overview_li(&item, &waiting_note(0, decided(&d.record))));
            }
        }
        put!(
            out,
            "</ul>\n<p data-ov-empty{}>{empty}</p>\n</section>\n",
            if any { " hidden" } else { "" }
        );
    }
    out
}

/// The search box, the type chips and the count; `pressed` types start on.
fn toolbar(all: &[Item], pressed: &[&str]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for item in all {
        *counts.entry(item.kind).or_default() += 1;
    }
    let mut out = String::new();
    out.push_str(
        "<div class=\"ro-bar\" data-ro-bar hidden>\n\
             <label class=\"ro-search\"><span>Search records</span>\
             <input type=\"search\" data-act=\"ro.filter\" data-ro-q placeholder=\"Title or path\" \
             autocomplete=\"off\" spellcheck=\"false\"></label>\n\
             <div class=\"ro-chips\" role=\"group\" aria-label=\"Filter by type\">\n",
    );
    for kind in TYPES {
        put!(
            out,
            "<button type=\"button\" class=\"ro-chip\" data-type=\"{kind}\" data-act=\"ro.type\" \
                 aria-pressed=\"{}\"><span class=\"ro-badge\" data-type=\"{kind}\">{kind}</span> \
                 <span data-ro-n>{}</span></button>\n",
            pressed.contains(&kind),
            counts.get(kind).copied().unwrap_or(0)
        );
    }
    put!(
        out,
        "</div>\n<p class=\"ro-count\" data-ro-count>{} records</p>\n</div>\n",
        all.len()
    );
    out
}

/// One row of the records table.
fn table_row(item: &Item) -> String {
    let Item {
        path,
        kind,
        title,
        state,
        open,
        stamp,
        ..
    } = item;
    let mut out = String::new();
    let title = if title.is_empty() {
        path.rsplit('/').next().unwrap_or(path)
    } else {
        title
    };
    let when = if stamp.is_empty() {
        String::new()
    } else {
        format!(
            "<hex-time datetime=\"{0}\">{1}</hex-time>",
            esc(stamp),
            esc(&plain_time(stamp))
        )
    };
    let open = if *open == 0 {
        String::new()
    } else {
        open.to_string()
    };
    put!(
        out,
        "<tr data-type=\"{kind}\" data-title=\"{t}\" data-path=\"{p}\" data-state=\"{st}\" \
         data-open=\"{open}\" data-updated=\"{u}\">\
         <td><span class=\"ro-badge\" data-type=\"{kind}\">{kind}</span></td>\
         <td><a href=\"{href}\">{t}</a></td><td>{pill}</td>\
         <td class=\"ro-path\" title=\"{p}\">{p}</td>\
         <td class=\"ro-num\">{open}</td><td class=\"ro-when\">{when}</td></tr>\n",
        t = esc(title),
        p = esc(path),
        st = esc(state),
        u = esc(stamp),
        href = record_href(path, None),
        pill = rec_pill(state),
    );
    out
}

/// The `.agents` records as one table: a row per record, sorted by file
/// date, newest first. The toolbar is hidden until `records-table.ts` runs,
/// so the page works without script.
fn records_table(all: &[Item], table: &Table<'_>) -> String {
    let recent = matches!(table, Table::Recent);
    let title = if recent {
        "Recent records"
    } else {
        "All records"
    };
    let mut out = format!(
        "<section aria-labelledby=\"home-records\">\n<h2 id=\"home-records\">{title}</h2>\n"
    );
    if all.is_empty() {
        out.push_str(
            "<p>No plans, decisions or research files were found under .agents. \
             Ask the agent for a link with hex_console_link to open a record.</p>\n</section>\n",
        );
        return out;
    }
    let rows = if recent {
        all.get(..RECENT_ROWS).unwrap_or(all)
    } else {
        all
    };
    let pressed: &[&str] = match table {
        Table::All(types) => types,
        Table::Recent => &[],
    };
    let limit = if recent {
        format!(" data-ro-limit=\"{RECENT_ROWS}\"")
    } else {
        String::new()
    };
    put!(out, "<div class=\"ro\" data-ro{limit}>\n");
    if !recent {
        out.push_str(&toolbar(all, pressed));
    }
    out.push_str(
        "<table class=\"ro-table\">\n<thead><tr>\
         <th scope=\"col\" data-key=\"type\">Type</th>\
         <th scope=\"col\" data-key=\"title\">Title</th>\
         <th scope=\"col\" data-key=\"state\">Status</th>\
         <th scope=\"col\" data-key=\"path\">Path</th>\
         <th scope=\"col\" data-key=\"open\">Open</th>\
         <th scope=\"col\" data-key=\"updated\" aria-sort=\"descending\">Updated</th>\
         </tr></thead>\n<tbody data-ro-rows>\n",
    );
    for item in rows {
        out.push_str(&table_row(item));
    }
    out.push_str("</tbody>\n</table>\n");
    if recent {
        put!(
            out,
            "<p><a href=\"/records\">All {} records</a></p>\n</div>\n</section>\n",
            all.len()
        );
    } else {
        out.push_str(
            "<p data-ro-empty hidden>No records match. Clear the search or a type filter.</p>\n</div>\n</section>\n",
        );
    }
    out
}

/// A state pill for the table, empty for no state.
fn rec_pill(state: &str) -> String {
    if state.is_empty() {
        return String::new();
    }
    let key = match state.to_ascii_lowercase().as_str() {
        "accepted" | "done" | "merged" | "complete" | "completed" | "current" | "approved" => {
            "done"
        }
        "executing" | "active" | "review" | "in" => "active",
        "proposed" | "draft" | "pending" | "planned" => "pending",
        "superseded" | "archived" | "parked" | "deprecated" | "expired" | "abandoned" => "parked",
        "failed" | "rejected" => "failed",
        _ => "info",
    };
    pill(key, &esc(state))
}

/// The file's modification time as a UTC stamp; empty when it cannot be read.
pub(super) fn modified(state: &ConsoleState, rel: &str) -> String {
    std::fs::metadata(state.config.worktree.join(rel))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| jiff::Timestamp::try_from(time).ok())
        .map_or_else(String::new, |ts| {
            ts.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
        })
}

/// The newest tool calls in the shared call table, with an agent column and
/// a link when the summary names a record. Static: the home page follows no
/// activity topic.
fn recent_activity(state: &ConsoleState, index: &Index) -> String {
    let calls = collapse(&state.activity.ring(EVENTS_SHOWN));
    let mut out = String::from(
        "<section aria-labelledby=\"home-activity\">\n<h2 id=\"home-activity\">Recent activity</h2>\n",
    );
    if calls.is_empty() {
        out.push_str("<p>No tool calls yet. They appear after the agent's first hook call.</p>\n");
    } else {
        put!(
            out,
            "<div class=\"act-wrap\">\n<table class=\"act-table\" data-agents>\n{}<tbody>\n",
            call_head(true)
        );
        let root = state.config.worktree.to_string_lossy().into_owned();
        for (call, start) in calls.iter().rev().take(EVENTS_ON_HOME) {
            let rel = call
                .summary
                .strip_prefix(&root)
                .map_or(call.summary.as_str(), |rest| rest.trim_start_matches('/'));
            let listed = index.records.contains_key(rel)
                || (std::path::Path::new(rel)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
                    && RECORD_FOLDERS
                        .iter()
                        .any(|(dir, _)| rel.starts_with(&format!("{dir}/")))
                    && state.config.worktree.join(rel).is_file());
            let href = listed.then(|| record_href(rel, None));
            out.push_str(&call_row(
                call,
                start.as_deref(),
                Some(call.agent_id.as_deref().unwrap_or("main")),
                href.as_deref(),
            ));
        }
        out.push_str("</tbody>\n</table>\n</div>\n");
    }
    out.push_str("<p><a href=\"/activity\">All activity</a></p>\n</section>\n");
    out
}

/// One call per tool call id, newest state, in order of first appearance,
/// with the time of the call's first event.
fn collapse(events: &[ActivityEvent]) -> Vec<(ActivityEvent, Option<String>)> {
    let mut calls: Vec<(ActivityEvent, Option<String>)> = Vec::new();
    for event in events {
        match calls
            .iter_mut()
            .find(|(c, _)| c.tool_use_id == event.tool_use_id)
        {
            Some((slot, _)) => slot.clone_from(event),
            None => calls.push((event.clone(), event.at.clone())),
        }
    }
    calls
}

/// The words and look class of a tool: shell, read, write, agent, mcp or other.
/// `web/parts/agent-board.ts` `toolClass` is the same table.
fn tool_class(tool: &str) -> &'static str {
    match tool {
        "Bash" => "shell",
        "Read" | "Grep" | "Glob" | "LS" | "NotebookRead" => "read",
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => "write",
        "Agent" | "Task" => "agent",
        t if t.starts_with("mcp__") => "mcp",
        _ => "other",
    }
}

/// Milliseconds between two stamps as text, as `durationText` in `agent-board.ts`.
fn took(start: Option<&str>, end: Option<&str>) -> String {
    let parse = |s: Option<&str>| s.and_then(|s| s.parse::<jiff::Timestamp>().ok());
    let (Some(from), Some(to)) = (parse(start), parse(end)) else {
        return String::new();
    };
    let ms = to.duration_since(from).as_millis().max(0);
    if ms < 1000 {
        return format!("{ms}ms");
    }
    let secs = ms.div_euclid(1000);
    match (secs.div_euclid(60), secs.div_euclid(3600)) {
        (0, _) => format!("{secs}s"),
        (mins, 0) => format!("{mins}m {:02}s", secs % 60),
        (mins, hours) => format!("{hours}h {:02}m", mins % 60),
    }
}

/// The header row of the call table; `agents` adds the agent column.
fn call_head(agents: bool) -> String {
    format!(
        "<thead><tr><th scope=\"col\">State</th>{}<th scope=\"col\">Tool</th>\
         <th scope=\"col\">Command or path</th><th scope=\"col\">Time</th>\
         <th scope=\"col\">Took</th></tr></thead>\n",
        if agents {
            "<th scope=\"col\">Agent</th>"
        } else {
            ""
        }
    )
}

/// One row of the call table: the one markup the board's live append in
/// `agent-board.ts` repeats. The summary is all the hook keeps of the tool
/// input: a path or the first command line, redacted and cut.
fn call_row(
    call: &ActivityEvent,
    start: Option<&str>,
    agent: Option<&str>,
    href: Option<&str>,
) -> String {
    let (key, word) = phase(call.phase);
    let class = tool_class(&call.tool_name);
    let summary = esc(&call.summary);
    let inner = match class {
        "shell" => format!("<code class=\"act-code\" title=\"{summary}\">{summary}</code>"),
        "read" | "write" => {
            format!("<code class=\"act-path\" title=\"{summary}\">{summary}</code>")
        }
        _ => format!("<span class=\"act-text\" title=\"{summary}\">{summary}</span>"),
    };
    let inner = match href {
        Some(href) => format!("<a href=\"{href}\">{inner}</a>"),
        None => inner,
    };
    let at = start.unwrap_or_default();
    let when = if at.is_empty() {
        String::new()
    } else {
        format!(
            "<hex-time datetime=\"{0}\">{1}</hex-time>",
            esc(at),
            esc(&plain_time(at))
        )
    };
    let dur = if call.phase == ToolPhase::Started {
        String::new()
    } else {
        took(start, call.at.as_deref())
    };
    let who = agent.map_or(String::new(), |a| {
        format!("<td class=\"act-agent\">{}</td>", esc(a))
    });
    format!(
        "<tr class=\"act-row\" data-call=\"{id}\" data-s=\"{key}\" data-at=\"{at}\">\
         <td class=\"act-state\"><span class=\"glyph\" data-s=\"{key}\">{word}</span></td>{who}\
         <td><span class=\"act-tool\" data-tool=\"{class}\">{tool}</span></td>\
         <td class=\"act-cmd\">{inner}</td><td class=\"act-time\">{when}</td>\
         <td class=\"act-dur\" data-field=\"dur\">{dur}</td></tr>\n",
        id = esc(&call.tool_use_id),
        at = esc(at),
        tool = esc(&call.tool_name),
    )
}

fn row(item: &InboxItem, pane: &str, sig: &str, current: bool) -> String {
    let (key, word) = stage(item.state);
    let id = esc(&item.id);
    let pane = esc(pane);
    let record = esc(&item.record);
    let mut out = format!(
        "<li id=\"inbox-row-{id}\" data-c=\"\" data-key=\"{id}\" data-pane=\"{pane}\" data-s=\"{key}\" data-sig=\"{}\"><a href=\"#inbox-detail-{pane}\" \
         data-act=\"inbox.select\"{}><span class=\"sr-only\" data-unread-label hidden>Unread. </span>\
         <span class=\"irow-top\"><span class=\"tag\" data-field=\"kind\">{}</span> \
         <span class=\"glyph\" data-s=\"{key}\" data-field=\"state\">{word}</span> \
         <hex-time class=\"irow-time\" data-field=\"created\" datetime=\"{}\">{}</hex-time></span>\
         <span class=\"irow-rec\" data-field=\"record\" title=\"{record}\">{record}</span>",
        esc(sig),
        if current {
            " aria-current=\"true\""
        } else {
            ""
        },
        kind_word(item.kind),
        esc(&item.created),
        esc(&plain_time(&item.created)),
    );
    for (field, value) in [
        ("anchor_id", &item.anchor_id),
        ("control", &item.control),
        ("decision", &item.decision),
    ] {
        if let Some(value) = value {
            put!(
                out,
                " <span class=\"irow-meta\" data-field=\"{field}\">{}</span>",
                esc(value)
            );
        }
    }
    let excerpt = match item.kind {
        InboxKind::Comment | InboxKind::Reply => excerpt(&item.body),
        _ => String::new(),
    };
    put!(
        out,
        "<span class=\"irow-ex\" data-field=\"excerpt\">{}</span></a></li>\n",
        esc(&excerpt)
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
    sig_of: &dyn Fn(&InboxItem) -> String,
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
                &sig_of(item),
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
    let sig_of = |item: &InboxItem| -> String {
        item_sig(item, item.thread.as_deref().and_then(|t| threads.get(t)))
    };
    inbox_tabs(&mut main, &items, &pane_of, &sig_of, current);
    main.push_str(
        "</div>\n<template id=\"inbox-row-template\"><li data-s=\"open\"><a href=\"#inbox\" data-act=\"inbox.select\">\
         <span class=\"sr-only\" data-unread-label hidden>Unread. </span>\
         <span class=\"irow-top\"><span class=\"tag\" data-field=\"kind\"></span> \
         <span class=\"glyph\" data-s=\"open\" data-field=\"state\">Open</span> \
         <hex-time class=\"irow-time\" data-field=\"created\" datetime=\"\"></hex-time></span>\
         <span class=\"irow-rec\" data-field=\"record\"></span> \
         <span class=\"irow-meta\" data-field=\"anchor_id\"></span> <span class=\"irow-meta\" data-field=\"control\"></span> \
         <span class=\"irow-meta\" data-field=\"decision\"></span>\
         <span class=\"irow-ex\" data-field=\"excerpt\"></span></a></li></template>\n",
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
    // One entry per tool call: its latest event replaces the earlier ones in place.
    let mut agents: BTreeMap<String, Vec<(ActivityEvent, Option<String>)>> = BTreeMap::new();
    let calls = collapse(&state.activity.ring(EVENTS_SHOWN));
    for call in calls {
        agents
            .entry(call.0.agent_id.clone().unwrap_or_default())
            .or_default()
            .push(call);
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
fn agent_card(agent: &str, calls: &[(ActivityEvent, Option<String>)]) -> String {
    let running = calls
        .iter()
        .rev()
        .find(|(c, _)| c.phase == ToolPhase::Started);
    let (badge, shown) = match (running, calls.last()) {
        (Some((call, _)), _) => ("active", Some(call)),
        (None, Some((call, _))) if call.phase == ToolPhase::Failed => ("failed", Some(call)),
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
         <div class=\"agent-hist\" tabindex=\"0\" role=\"region\" aria-label=\"Recent tool calls of {name}\">\n\
         <table class=\"act-table\">\n{head}<tbody data-calls>\n",
        id = esc(agent),
        open = if badge == "idle" { "" } else { " open" },
        name = esc(name),
        tool = esc(tool),
        head = call_head(false),
    );
    for (call, start) in calls.iter().rev().take(CALLS_PER_AGENT) {
        out.push_str(&call_row(call, start.as_deref(), None, None));
    }
    out.push_str("</tbody>\n</table>\n</div></details></li>\n");
    out
}
