//! The context envelope of an inbox item: what the server knew of the record
//! and the view when the human commented, stored with the item, and its
//! rendering as the lines of a frame's context block. Every value in a block
//! is single-line and escaped, so none can start a line or imitate a field.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::console::anchor::{Indexed, PartEntry, RECORD_TOP};

/// Version of the envelope.
const VERSION: u32 = 1;
/// Characters the context block of a frame holds, each line's newline counted.
pub(super) const BLOCK_CHARS: usize = 1_500;
/// Bytes the stored envelope holds once serialised.
const STORED_BYTES: usize = 8 * 1024;
/// Characters of a seen value.
const SEEN_VALUE: usize = 80;
/// Keys of `seen` the item keeps.
const SEEN_KEYS: usize = 16;
/// Characters of the record's source an element carries.
const SOURCE_CHARS: usize = 400;
/// Characters of a neighbour's line.
const NEIGHBOUR_CHARS: usize = 120;
/// Characters of a label, a title, a status or a branch.
const FIELD_CHARS: usize = 80;
/// Characters of the server's state sentence.
const STATE_CHARS: usize = 200;
/// Characters of a route.
const ROUTE_CHARS: usize = 200;

/// The `seen` keys of record views.
const SEEN_RECORD: [&str; 10] = [
    "tab",
    "format",
    "compare",
    "diff_base",
    "fold",
    "mode",
    "scroll_section",
    "shown",
    "picked",
    "via",
];
const SEEN_RECORDS: [&str; 6] = ["kinds", "status", "group", "q", "limit", "rows"];
const SEEN_REVIEW: [&str; 3] = ["group", "fold", "via"];
const SEEN_INBOX: [&str; 2] = ["filter", "item"];

/// Kinds of directive whose parts the index does not split.
const WHOLE_DIRECTIVES: [&str; 3] = ["callout", "diagram", "html"];

/// The record an item concerns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordInfo {
    /// Repo-relative path.
    pub path: String,
    /// The record's type word.
    pub kind: String,
    /// The first heading.
    pub title: String,
    /// The status line, when the record has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// One ancestor of the element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrailItem {
    /// The ancestor's key.
    pub key: String,
    /// What it is.
    pub kind: String,
    /// At most 80 characters.
    pub label: String,
}

/// The element commented on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementInfo {
    /// The part key.
    pub key: String,
    /// What it is.
    pub kind: String,
    /// At most 80 characters.
    pub label: String,
    /// Place among its siblings of the kind, as "2 of 3".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<String>,
    /// First and last source line at the record's revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<(usize, usize)>,
    /// True for a comment on the element, false for a selection inside it.
    pub whole: bool,
}

/// A sibling of the element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Neighbour {
    /// The sibling's key.
    pub key: String,
    /// At most 80 characters.
    pub label: String,
    /// Its source lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<(usize, usize)>,
}

/// The envelope stored in an item's `context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    /// Version of the envelope.
    pub v: u32,
    /// The browser's route, when it names a page of the console.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// The kind of page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// The record.
    pub record: RecordInfo,
    /// The record's revision, 64 hex digits.
    pub rev: String,
    /// The worktree's directory name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub worktree: String,
    /// The branch.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    /// Who wrote the record, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_by: Option<String>,
    /// The ancestors of the element, record first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trail: Vec<TrailItem>,
    /// The element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<ElementInfo>,
    /// The element's source, newlines kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The sibling before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Neighbour>,
    /// The sibling after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Neighbour>,
    /// What the server knows of the element's state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_state: Option<String>,
    /// What the page showed, unverified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<BTreeMap<String, String>>,
    /// Why the element is the finest target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub granularity: Option<String>,
    /// True when a cut dropped something.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// What the server read to build an envelope.
pub struct Facts<'a> {
    /// The record's repo-relative path.
    pub path: &'a str,
    /// The record's type word.
    pub kind: &'a str,
    /// The record's text.
    pub source: &'a str,
    /// The record's revision.
    pub rev: &'a str,
    /// The worktree's directory name.
    pub worktree: &'a str,
    /// The branch.
    pub branch: &'a str,
    /// The parts index of that revision.
    pub indexed: &'a Indexed,
    /// The key of the element.
    pub key: &'a str,
    /// True for a comment on the element.
    pub whole: bool,
    /// Open threads already on the element.
    pub other_threads: usize,
    /// The browser's route.
    pub route: Option<&'a str>,
    /// The browser's `seen` values.
    pub seen: Option<&'a BTreeMap<String, String>>,
}

/// The route without its query string; the grammar names pages, not queries.
fn without_query(route: &str) -> &str {
    route.split_once('?').map_or(route, |(page, _)| page)
}

/// The page kind a route names, or `None` outside the grammar.
fn route_view(route: &str, own_kind: &str) -> Option<(String, Option<String>)> {
    if route.chars().count() > ROUTE_CHARS || route.chars().any(char::is_control) {
        return None;
    }
    let route = without_query(route);
    match route {
        "/records" => return Some(("records".to_owned(), None)),
        "/inbox" => return Some(("inbox".to_owned(), None)),
        _ => {}
    }
    let path = route.strip_prefix("/r/")?;
    let safe = |p: &str| {
        !p.is_empty()
            && !p.contains("..")
            && !p.starts_with('/')
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
    };
    if let Some(record) = path.strip_suffix("/review") {
        return safe(record).then(|| ("review".to_owned(), Some(record.to_owned())));
    }
    safe(path).then(|| {
        let view = match own_kind {
            "adr" | "plan" => own_kind,
            _ => "record",
        };
        (view.to_owned(), Some(path.to_owned()))
    })
}

fn allowed_seen(view: &str) -> &'static [&'static str] {
    match view {
        "records" => &SEEN_RECORDS,
        "review" => &SEEN_REVIEW,
        "inbox" => &SEEN_INBOX,
        _ => &SEEN_RECORD,
    }
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The value of the first line of a record's head that starts with a label.
fn labelled(source: &str, labels: &[&str]) -> Option<String> {
    source.lines().take(60).find_map(|line| {
        let plain = line.trim().trim_start_matches(['-', '*', ' ']);
        let rest = labels.iter().find_map(|label| plain.strip_prefix(label))?;
        let value = rest.trim().trim_matches('*').trim();
        (!value.is_empty()).then(|| clip(value, FIELD_CHARS))
    })
}

/// The first status or state line of a record.
#[must_use]
pub fn status_of(source: &str) -> Option<String> {
    labelled(source, &["**Status:**", "Status:", "**State:**", "State:"])
}

/// A track report's `Agent:` and `Branch:` lines, joined, a value of `none` left out; `None` for any other record.
/// A plan step's owner is not read: steps carry no owner field.
#[must_use]
pub fn written_by_of(source: &str) -> Option<String> {
    let agent = labelled(source, &["**Agent:**", "Agent:"]);
    let branch = labelled(source, &["**Branch:**", "Branch:"]);
    let both: Vec<String> = agent
        .into_iter()
        .chain(branch)
        .filter(|value| !value.eq_ignore_ascii_case("none"))
        .collect();
    (!both.is_empty()).then(|| clip(&both.join(", "), 120))
}

fn neighbour(entry: &PartEntry) -> Neighbour {
    Neighbour {
        key: entry.key.clone(),
        label: clip(&entry.label, FIELD_CHARS),
        lines: entry.lines,
    }
}

/// The source lines `first..=last` of `source`, newlines kept.
fn lines_of(source: &str, (first, last): (usize, usize)) -> String {
    source
        .lines()
        .skip(first.saturating_sub(1))
        .take(last.saturating_sub(first) + 1)
        .collect::<Vec<_>>()
        .join("\n")
}

fn server_state(indexed: &Indexed, entry: &PartEntry, other_threads: usize) -> String {
    let mut known = Vec::new();
    let mut at = entry.parent.as_deref();
    while let Some(key) = at {
        let Some(parent) = indexed.part(key) else {
            break;
        };
        if matches!(parent.kind.as_str(), "choice" | "decision" | "step" | "dag") {
            known.push(format!("{} {} open", parent.kind, parent.key));
            break;
        }
        at = parent.parent.as_deref();
    }
    if matches!(entry.kind.as_str(), "choice" | "decision" | "step") {
        known.push(format!("{} {} open", entry.kind, entry.key));
    }
    if known.is_empty() {
        known.push("no pending state".to_owned());
    }
    let threads = match other_threads {
        0 => "0 other open threads on this element".to_owned(),
        1 => "1 other open thread on this element".to_owned(),
        n => format!("{n} other open threads on this element"),
    };
    clip(
        &format!("{} \u{b7} {threads}", known.join(" \u{b7} ")),
        STATE_CHARS,
    )
}

/// The envelope for a comment on `facts.key`; `None` when the index has no such part.
#[must_use]
pub fn build(facts: &Facts<'_>) -> Option<Envelope> {
    let entry = facts.indexed.part(facts.key)?;
    let top = facts.indexed.part(RECORD_TOP);
    let routed = facts.route.and_then(|route| route_view(route, facts.kind));
    let (view, route) = match routed {
        Some((view, _)) => (view, facts.route.map(|r| without_query(r).to_owned())),
        None => (
            match facts.kind {
                "adr" | "plan" => facts.kind.to_owned(),
                _ => "record".to_owned(),
            },
            None,
        ),
    };
    let seen = facts.seen.map(|seen| {
        seen.iter()
            .filter(|(key, _)| allowed_seen(&view).contains(&key.as_str()))
            .take(SEEN_KEYS)
            .map(|(key, value)| (key.clone(), clip(value, SEEN_VALUE)))
            .collect::<BTreeMap<_, _>>()
    });
    let trail: Vec<TrailItem> = crate::console::anchor::trail_of(&facts.indexed.parts, entry)
        .into_iter()
        .map(|t| TrailItem {
            key: t.key,
            kind: t.kind,
            label: clip(&t.label, FIELD_CHARS),
        })
        .collect();
    let siblings: Vec<&PartEntry> = facts
        .indexed
        .parts
        .iter()
        .filter(|p| p.parent == entry.parent && p.kind == entry.kind)
        .collect();
    let at = siblings.iter().position(|p| p.key == entry.key);
    let (before, after) = match at {
        Some(at) if entry.key != RECORD_TOP => (
            at.checked_sub(1)
                .and_then(|i| siblings.get(i))
                .map(|p| neighbour(p)),
            siblings.get(at + 1).map(|p| neighbour(p)),
        ),
        _ => (None, None),
    };
    let source = match entry.lines {
        Some(lines) => lines_of(facts.source, lines),
        None if entry.key == RECORD_TOP => format!(
            "kind {} \u{b7} status {}",
            facts.kind,
            status_of(facts.source).unwrap_or_else(|| "none".to_owned())
        ),
        None => entry.text.clone(),
    };
    let granularity = WHOLE_DIRECTIVES
        .contains(&entry.kind.as_str())
        .then(|| format!("whole directive (no part index for {})", entry.kind));
    Some(Envelope {
        v: VERSION,
        route,
        view: Some(view),
        record: RecordInfo {
            path: facts.path.to_owned(),
            kind: facts.kind.to_owned(),
            title: top.map_or_default(|t| clip(&t.label, FIELD_CHARS)),
            status: status_of(facts.source),
        },
        rev: facts.rev.to_owned(),
        worktree: clip(facts.worktree, FIELD_CHARS),
        branch: clip(facts.branch, FIELD_CHARS),
        written_by: written_by_of(facts.source),
        trail,
        element: Some(ElementInfo {
            key: entry.key.clone(),
            kind: entry.kind.clone(),
            label: clip(&entry.label, FIELD_CHARS),
            ordinal: (entry.key != RECORD_TOP)
                .then(|| entry.ordinal.map(|(n, of)| format!("{n} of {of}")))
                .flatten(),
            lines: entry.lines,
            whole: facts.whole,
        }),
        source: Some(clip(&source, SOURCE_CHARS)).filter(|s| !s.is_empty()),
        before,
        after,
        server_state: Some(server_state(facts.indexed, entry, facts.other_threads)),
        seen: seen.filter(|seen| !seen.is_empty()),
        granularity,
        truncated: false,
    })
}

// --- rendering --------------------------------------------------------------------------

pub(super) fn is_hostile(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}'
                | '\u{2029}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{061c}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

/// `c`, or `\u{XXXX}` when it is a control or bidi mark.
pub(super) fn show(c: char) -> String {
    if is_hostile(c) {
        format!("\\u{{{:04X}}}", u32::from(c))
    } else {
        c.to_string()
    }
}

/// `text` as one line of at most `max` characters: controls and bidi marks as
/// `\u{XXXX}`, the block fence marks neutralised. The cut counts the escaped form.
#[must_use]
pub fn one_line(text: &str, max: usize) -> String {
    let flat = text
        .replace("<<<", "\u{2039}\u{2039}\u{2039}")
        .replace(">>>", "\u{203a}\u{203a}\u{203a}");
    let pieces: Vec<String> = flat.chars().map(show).collect();
    let total: usize = pieces.iter().map(|p| p.chars().count()).sum();
    if total <= max {
        return pieces.concat();
    }
    // The cut text and its ellipsis together stay within `max` characters.
    let mut out = String::new();
    let mut count = 0;
    for piece in &pieces {
        let width = piece.chars().count();
        if count + width + 1 > max {
            break;
        }
        out.push_str(piece);
        count += width;
    }
    out.push('\u{2026}');
    out
}

fn lines_word((a, b): (usize, usize)) -> String {
    format!("{a}-{b}")
}

fn neighbour_line(name: &str, kind: &str, n: &Neighbour) -> String {
    let lines = n
        .lines
        .map_or_else(String::new, |l| format!(" (lines {})", lines_word(l)));
    let line = format!(
        "{name}: {kind} {} \"{}\"{lines}",
        one_line(&n.key, 160),
        one_line(&n.label, FIELD_CHARS)
    );
    clip(&line, NEIGHBOUR_CHARS)
}

/// What the block shows besides the envelope.
pub struct Now<'a> {
    /// The anchor's state now, when it differs by revision.
    pub moved: Option<(&'a str, &'a str)>,
    /// The session that verified a routed item.
    pub routed_from: Option<&'a str>,
}

/// The lines of the context block, with the cuts that fit it to
/// [`BLOCK_CHARS`]; the flag is true when a cut dropped something.
#[must_use]
pub fn block_lines(envelope: &Envelope, now: &Now<'_>, item: &str) -> (Vec<String>, bool) {
    let mut shown = envelope.clone();
    let mut cut = envelope.truncated;
    for step in 0..=CUTS {
        let lines = lines(&shown, now, cut.then_some(item));
        let chars: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
        if chars <= BLOCK_CHARS || step == CUTS {
            return (lines, cut);
        }
        apply_cut(&mut shown, step);
        cut = true;
    }
    (Vec::new(), cut)
}

/// Cuts after which the block always fits.
const CUTS: usize = 11;

fn apply_cut(e: &mut Envelope, step: usize) {
    match step {
        0 => {
            for n in [&mut e.before, &mut e.after].into_iter().flatten() {
                n.label = clip(&n.label, 40);
            }
        }
        1 => e.source = e.source.take().map(|s| clip(&s, 200)),
        2 => {
            if e.trail.len() > 2 {
                let last = e.trail.len() - 1;
                for t in e.trail.iter_mut().take(last).skip(1) {
                    "\u{2026}".clone_into(&mut t.label);
                }
            }
        }
        3 => {
            if let Some(seen) = e.seen.as_mut() {
                let keep: Vec<String> = seen.keys().take(8).cloned().collect();
                seen.retain(|k, _| keep.contains(k));
            }
        }
        4 => (e.source, e.before, e.after) = (None, None, None),
        5 => e.seen = None,
        6 => {
            let last = e.trail.pop();
            e.trail = last.into_iter().collect();
        }
        7 => e.written_by = None,
        8 => (e.worktree, e.branch) = (String::new(), String::new()),
        9 => e.record.title = clip(&e.record.title, 40),
        _ => {
            if e.granularity.is_some() {
                e.granularity = Some("whole directive".to_owned());
            }
        }
    }
}

fn lines(e: &Envelope, now: &Now<'_>, truncated_item: Option<&str>) -> Vec<String> {
    let rev12 = clip(&e.rev, 12);
    let mut out = vec![format!("context as of rev {rev12}")];
    if let Some((state, rev)) = now.moved {
        out.push(format!(
            "now: {} at rev {}",
            one_line(state, 16),
            one_line(&clip(rev, 12), 12)
        ));
    }
    if let (Some(route), Some(view)) = (&e.route, &e.view)
        && !own_page(route, &e.record.path)
    {
        out.push(format!(
            "view: {} ({})",
            one_line(route, ROUTE_CHARS),
            one_line(view, 16)
        ));
    }
    if let Some(session) = now.routed_from {
        out.push(format!(
            "routed from: session {}, which verified this input; this session did not",
            one_line(&clip(session, 8), 8)
        ));
    }
    let status = e.record.status.as_deref().map_or_else(String::new, |s| {
        format!(" \u{b7} status {}", one_line(s, FIELD_CHARS))
    });
    let place = if e.worktree.is_empty() && e.branch.is_empty() {
        String::new()
    } else {
        format!(
            " \u{b7} worktree {} \u{b7} branch {}",
            one_line(&e.worktree, FIELD_CHARS),
            one_line(&e.branch, FIELD_CHARS)
        )
    };
    out.push(format!(
        "record: {} \"{}\"{status}{place}",
        one_line(&e.record.kind, 24),
        one_line(&e.record.title, FIELD_CHARS)
    ));
    if let Some(by) = &e.written_by {
        out.push(format!("written by: {}", one_line(by, 120)));
    }
    if !e.trail.is_empty() {
        let trail: Vec<String> = e
            .trail
            .iter()
            .map(|t| {
                format!(
                    "{} {} \"{}\"",
                    one_line(&t.kind, 24),
                    one_line(&t.key, 160),
                    one_line(&t.label, FIELD_CHARS)
                )
            })
            .collect();
        out.push(format!("trail: {}", trail.join(" \u{203a} ")));
    }
    if let Some(el) = &e.element {
        element_lines(e, el, &mut out);
    }
    if let Some(state) = &e.server_state {
        out.push(format!("state: {}", one_line(state, STATE_CHARS)));
    }
    if let Some(seen) = &e.seen {
        let pairs: Vec<String> = seen
            .iter()
            .map(|(k, v)| format!("{}={}", one_line(k, 32), one_line(v, SEEN_VALUE)))
            .collect();
        if !pairs.is_empty() {
            out.push(format!("as seen: {}", pairs.join(" \u{b7} ")));
        }
    }
    if let Some(g) = &e.granularity {
        out.push(format!("granularity: {}", one_line(g, 80)));
    }
    if let Some(item) = truncated_item {
        out.push(format!(
            "(context truncated; full: hex_inbox id={})",
            one_line(item, 128)
        ));
    }
    out
}

/// The lines about the element a comment is on: what it is, its source and its neighbours.
fn element_lines(e: &Envelope, el: &ElementInfo, out: &mut Vec<String>) {
    let ordinal = el
        .ordinal
        .as_deref()
        .map_or_else(String::new, |o| format!(" \u{b7} {}", one_line(o, 16)));
    let scope = if el.whole {
        "whole element"
    } else {
        "selected text inside it"
    };
    out.push(format!(
        "element: {} {} \"{}\"{ordinal} \u{b7} {scope}",
        one_line(&el.kind, 24),
        one_line(&el.key, 160),
        one_line(&el.label, FIELD_CHARS)
    ));
    if let Some(source) = &e.source {
        let place = el
            .lines
            .map_or_else(String::new, |l| format!(" (lines {})", lines_word(l)));
        let flat = source.replace("\r\n", " / ").replace(['\n', '\r'], " / ");
        out.push(format!("source{place}: {}", one_line(&flat, SOURCE_CHARS)));
    }
    if let Some(n) = &e.before {
        out.push(neighbour_line("before", &el.kind, n));
    }
    if let Some(n) = &e.after {
        out.push(neighbour_line("after", &el.kind, n));
    }
}

/// True when `route` is the page of `record`.
fn own_page(route: &str, record: &str) -> bool {
    route.strip_prefix("/r/") == Some(record)
}

/// `envelope` cut until it serialises to at most 8 KiB.
#[must_use]
pub fn fit_stored(mut envelope: Envelope) -> Envelope {
    for step in 0..=CUTS {
        let size = serde_json::to_vec(&envelope).map_or(usize::MAX, |bytes| bytes.len());
        if size <= STORED_BYTES {
            break;
        }
        apply_cut(&mut envelope, step);
        envelope.truncated = true;
    }
    envelope
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_stays_on_one_line_and_cannot_close_a_block() {
        let out = one_line("a\nb\u{202e}c <<< d >>>", 80);
        assert!(!out.contains('\n') && !out.contains('\u{202e}'));
        assert!(out.contains("\\u{000A}") && out.contains("\\u{202E}"));
        assert!(!out.contains("<<<") && !out.contains(">>>"));
    }

    #[test]
    fn the_cut_counts_the_escaped_form() {
        let out = one_line(&"\u{202e}".repeat(80), 80);
        assert!(out.chars().count() <= 80, "{}", out.chars().count());
    }

    #[test]
    fn routes_outside_the_grammar_are_dropped() {
        assert!(route_view("/etc/passwd", "adr").is_none());
        assert!(route_view("/r/../x.md", "adr").is_none());
        assert_eq!(
            route_view("/r/a/b.md", "adr").map(|(v, _)| v),
            Some("adr".to_owned())
        );
        assert_eq!(
            route_view("/inbox", "adr").map(|(v, _)| v),
            Some("inbox".to_owned())
        );
    }

    #[test]
    fn a_query_string_is_cut_before_the_grammar_check() {
        assert_eq!(
            route_view("/r/a/b.md?x=1", "adr").map(|(v, _)| v),
            Some("adr".to_owned())
        );
        assert_eq!(
            route_view("/records?state=open", "adr").map(|(v, _)| v),
            Some("records".to_owned())
        );
        assert_eq!(
            route_view("/r/a/b.md/review?x=1", "adr").map(|(v, _)| v),
            Some("review".to_owned())
        );
        assert!(route_view("/etc/passwd?x=1", "adr").is_none());
        assert_eq!(without_query("/r/a/b.md?x=1"), "/r/a/b.md");
    }

    #[test]
    fn a_track_report_names_its_writer() {
        let report = "# Report\n\n**Agent:** t10g3\n**Branch:** hex/x--t10g3\n\ntext\n";
        assert_eq!(
            written_by_of(report).as_deref(),
            Some("t10g3, hex/x--t10g3")
        );
        assert_eq!(written_by_of("Agent: solo\n").as_deref(), Some("solo"));
        assert_eq!(written_by_of("# Plain record\n"), None);
        assert_eq!(
            written_by_of("Agent: none\nBranch: hex/x\n").as_deref(),
            Some("hex/x")
        );
        assert_eq!(written_by_of("Agent: None\nBranch: none\n"), None);
    }

    #[test]
    fn a_status_line_is_read_in_either_spelling() {
        assert_eq!(
            status_of("# T\n\n**Status:** Accepted\n").as_deref(),
            Some("Accepted")
        );
        assert_eq!(
            status_of("State: executing\n").as_deref(),
            Some("executing")
        );
        assert_eq!(status_of("nothing"), None);
    }
}
