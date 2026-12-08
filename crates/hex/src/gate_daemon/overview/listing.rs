//! The list of sessions as the API and the stream carry it, and the same list
//! as page markup. Every word a session or its agent wrote is escaped and
//! boxed under the label "Written by the agent, not verified".

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::gate_daemon::control::SessionTable;

/// The label of every box of agent text.
pub(super) const AGENT_LABEL: &str = "Written by the agent, not verified";

/// What the page offers for each session.
pub(super) enum Entry<'a> {
    /// `/open/<sid>` on the gate host, which runs the device proof.
    Open,
    /// The session's own address, on a host that has no session origins.
    Direct {
        /// The loopback port of the session.
        port_of: &'a dyn Fn(&str) -> Option<u16>,
    },
}

/// Every registered session by `server_id`, with its open decisions when its
/// last summary was good.
pub(super) fn sessions(table: &SessionTable) -> Vec<Value> {
    table
        .rows()
        .into_iter()
        .map(|row| {
            let summary = table.summary(&row.server_id);
            let total = summary.as_ref().map_or(0, |summary| summary.total);
            let decisions: Vec<Value> = summary.map_or_else(Vec::new, |summary| {
                summary
                    .decisions
                    .iter()
                    .map(|decision| {
                        json!({
                            "id": decision.id,
                            "class": decision.class,
                            "title": decision.title,
                            "created": decision.created,
                        })
                    })
                    .collect()
            });
            json!({
                "server_id": row.server_id,
                "session_id": row.session_id,
                "worktree": row.worktree,
                "state": row.state,
                "total": total,
                "decisions": decisions,
            })
        })
        .collect()
}

/// The body of `GET /api/v1/sessions`.
pub(super) fn body(sessions: &[Value]) -> Value {
    json!({"schema_version": 1, "sessions": sessions})
}

/// A frame of the overview stream.
pub(super) fn frame(sessions: &[Value]) -> String {
    json!({"schema_version": 1, "type": "sessions", "sessions": sessions}).to_string()
}

/// `text` as element content or a quoted attribute value.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// One box of agent text.
fn boxed(text: &str) -> String {
    format!(
        "<div class=\"agent-box\"><small class=\"agent-label\">{AGENT_LABEL}</small>\
<span data-agent-text>{}</span></div>",
        escape(text)
    )
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The markup of the list: one article per session, and for each the way in.
pub(super) fn markup(sessions: &[Value], entry: &Entry<'_>) -> String {
    let mut out = String::from("<div id=\"sessions\" data-sessions>");
    if sessions.is_empty() {
        out.push_str("<p data-empty>No session is registered.</p>");
    }
    for session in sessions {
        let id = text(session, "server_id");
        let _ = write!(
            out,
            "<article class=\"session\" data-server=\"{}\"><h2>{}</h2><p>{} · {}</p>",
            escape(id),
            boxed(text(session, "worktree")),
            escape(id),
            escape(text(session, "state")),
        );
        out.push_str("<ul>");
        for decision in session
            .get("decisions")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            let _ = write!(
                out,
                "<li data-class=\"{}\">{}</li>",
                escape(text(decision, "class")),
                boxed(text(decision, "title")),
            );
        }
        out.push_str("</ul>");
        match entry {
            Entry::Open => {
                let _ = write!(out, "<a href=\"/open/{}\">Open</a>", escape(id));
            }
            Entry::Direct { port_of } => {
                if let Some(port) = port_of(id) {
                    let _ = write!(out, "<a href=\"http://127.0.0.1:{port}/\">Open</a>");
                }
            }
        }
        out.push_str("</article>");
    }
    out.push_str("</div>");
    if matches!(entry, Entry::Direct { .. }) {
        out.push_str(
            "<p data-direct>Session pages need the host hex-gate.localhost. This host has no \
session origins, so each session links its own address.</p>",
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_escapes_what_a_session_wrote_and_boxes_it() {
        let session = json!({
            "server_id": "a\"b",
            "state": "live",
            "worktree": "<w>",
            "decisions": [{"class": "one_way", "title": "x & 'y'"}],
        });
        let page = markup(&[session], &Entry::Open);
        assert!(page.contains("data-server=\"a&quot;b\""));
        assert!(page.contains("<span data-agent-text>&lt;w&gt;</span>"));
        assert!(page.contains("<span data-agent-text>x &amp; &#39;y&#39;</span>"));
        assert!(!page.contains("<w>"));
    }
}
