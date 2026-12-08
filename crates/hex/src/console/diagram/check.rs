//! The checks on an `Outline`: reserved ids, classes, the caps and the cost
//! estimate. The reader keeps at most one entry past each cap, so a count
//! over its cap is reported as "more than" the cap.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::model::{BlockFacts, Outline, Refusal, RefusalKind};
use super::types::{CAPS, Key};
use crate::py::re;

/// A label line break, as the reader splits labels.
static BREAK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)<br\s*/?>"));

/// The words that open a statement preflight refuses, matched in unread
/// text as substrings without regard to case.
const REFUSED_WORDS: [&str; 10] = [
    "click",
    "href",
    "call",
    "callback",
    "link",
    "links",
    "style",
    "classdef",
    "linkstyle",
    "cssclass",
];

/// The refusals `outline` earns: gate refusals in line order, then one size
/// refusal per cap exceeded. A refusal's `line` is the diagram line; the
/// caller maps it to the record's file line.
#[must_use]
pub fn check(outline: &Outline) -> Vec<Refusal> {
    let mut found = gates(outline);
    found.extend(sizes(outline));
    found.extend(depth(outline));
    found.extend(members(outline));
    found.extend(labels(outline));
    found
}

fn refusal(kind: RefusalKind, line: Option<u32>, what: String) -> Refusal {
    Refusal { kind, line, what }
}

fn len(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Each read id starting `__` once, at its first line, and each unread
/// statement holding text Mermaid could read as such an id, a class or
/// styling. The reader reads only `human` and `agent` as classes.
fn gates(outline: &Outline) -> Vec<Refusal> {
    let ends = |from: &str, to: &str, line: u32| [(from.to_owned(), line), (to.to_owned(), line)];
    let named = outline
        .nodes
        .iter()
        .map(|n| (n.id.clone(), n.line))
        .chain(
            outline
                .edges
                .iter()
                .flat_map(|e| ends(&e.from, &e.to, e.line)),
        )
        .chain(outline.groups.iter().map(|g| (g.id.clone(), g.line)))
        .chain(outline.participants.iter().map(|p| (p.id.clone(), p.line)))
        .chain(
            outline
                .messages
                .iter()
                .flat_map(|m| ends(&m.from, &m.to, m.line)),
        )
        .filter(|(id, _)| id.starts_with("__"));
    let mut reserved: BTreeMap<String, u32> = BTreeMap::new();
    for (id, line) in named {
        let first = reserved.entry(id).or_insert(line);
        *first = (*first).min(line);
    }
    let mut found: Vec<Refusal> = reserved
        .into_iter()
        .map(|(id, line)| refusal(RefusalKind::Gate, Some(line), format!("id `{id}`")))
        .collect();
    // Unread text reaches Mermaid as written; any reading of it by word or
    // quote state has missed a form Mermaid applies, so it is matched by
    // substring and a false refusal only falls back to text.
    for unread in &outline.unread {
        if let Some(needle) = unread_offence(&unread.text, outline.family) {
            let what = format!("`{needle}` in a statement the reader leaves unread");
            found.push(refusal(RefusalKind::Gate, Some(unread.line), what));
        }
    }
    found.sort_by_key(|found| found.line);
    found
}

/// The first of `__`, `:::`, `class` and the preflight-refused words that
/// `text` holds, without regard to case. A class diagram's `class`
/// declares a box, so there `class` alone is no offence.
fn unread_offence(text: &str, family: Key) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    let class = (family != Key::Class).then_some("class");
    ["__", ":::"]
        .into_iter()
        .chain(class)
        .chain(REFUSED_WORDS)
        .find(|needle| lower.contains(needle))
}

/// The count caps, under the count rule of `BlockFacts`; frames are groups.
fn sizes(outline: &Outline) -> Vec<Refusal> {
    let facts = BlockFacts::of(outline);
    let groups = len(outline.groups.len()).saturating_add(len(outline.frames.len()));
    let counts = [
        (u64::from(facts.nodes), u64::from(CAPS.nodes), "nodes"),
        (u64::from(facts.edges), u64::from(CAPS.edges), "edges"),
        (facts.cost, CAPS.cost, "nodes × edges"),
        (
            len(outline.participants.len()),
            u64::from(CAPS.participants),
            "participants",
        ),
        (
            len(outline.messages.len()),
            u64::from(CAPS.messages),
            "messages",
        ),
        (groups, u64::from(CAPS.groups), "groups"),
    ];
    counts
        .into_iter()
        .filter(|(count, cap, _)| count > cap)
        .map(|(_, cap, unit)| refusal(RefusalKind::Size, None, format!("more than {cap} {unit}")))
        .collect()
}

/// The first group or frame nested past the depth cap.
fn depth(outline: &Outline) -> Option<Refusal> {
    let line = outline
        .groups
        .iter()
        .map(|g| (g.depth, g.line))
        .chain(outline.frames.iter().map(|f| (f.depth, f.line)))
        .filter(|(depth, _)| *depth > CAPS.group_depth)
        .map(|(_, line)| line)
        .min()?;
    let what = format!("more than {} group levels", CAPS.group_depth);
    Some(refusal(RefusalKind::Size, Some(line), what))
}

/// The first row past the per-box cap, at its line, naming its box.
fn members(outline: &Outline) -> Option<Refusal> {
    let mut kept: BTreeMap<&str, u32> = BTreeMap::new();
    let over = outline.members.iter().find(|row| {
        let count = kept.entry(row.owner.as_str()).or_default();
        *count = count.saturating_add(1);
        *count > CAPS.members
    })?;
    let unit = if outline.family == Key::Er {
        "attributes"
    } else {
        "members"
    };
    let what = format!("more than {} {unit} in `{}`", CAPS.members, over.owner);
    Some(refusal(RefusalKind::Size, Some(over.line), what))
}

/// The first text with a line past the label cap: labels, titles, message
/// texts and member rows, each split at `<br>`.
fn labels(outline: &Outline) -> Option<Refusal> {
    let texts = outline
        .nodes
        .iter()
        .flat_map(|n| n.label.iter().map(move |label| (n.line, label.as_str())))
        .chain(
            outline
                .edges
                .iter()
                .filter_map(|e| Some((e.line, e.label.as_deref()?))),
        )
        .chain(outline.groups.iter().map(|g| (g.line, g.title.as_str())))
        .chain(
            outline
                .participants
                .iter()
                .map(|p| (p.line, p.label.as_str())),
        )
        .chain(outline.messages.iter().map(|m| (m.line, m.text.as_str())))
        .chain(outline.frames.iter().map(|f| (f.line, f.label.as_str())))
        .chain(outline.members.iter().map(|m| (m.line, m.text.as_str())));
    let line = texts
        .filter(|(_, text)| {
            BREAK
                .split(text)
                .any(|line| line.trim().len() > CAPS.label_bytes)
        })
        .map(|(line, _)| line)
        .min()?;
    let what = format!("more than {} bytes in a label line", CAPS.label_bytes);
    Some(refusal(RefusalKind::Size, Some(line), what))
}
