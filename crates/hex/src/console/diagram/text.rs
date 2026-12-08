//! "Diagram as text" (C-3543): the text alternative of a block, written from
//! its `Outline` in source order, so it exists without script and without the
//! drawing. Every node row is `li#x-<id>--<node id>[data-n]` (the node id in
//! the id form of C-3012, page-unique) with its full
//! label, its `%% link` and the comment attributes `comments` gives it.
//!
//! The class derivation lists a class's members and then the relations, as
//! C-3543 says; the reader keeps no `<<annotation>>`, so none is shown, but it
//! keeps a relation's cardinality, which the relation row words.

use std::collections::BTreeMap;

use super::comments;
use super::model::{
    Accent, Edge, Head, LineStyle, Member, Message, Node, NodeKind, NoteSide, Outline, Participant,
};
use super::types::Key;
use crate::console::render::{esc, push_esc, put, slug};

/// What the rows take from the block around them.
pub(super) struct Rows<'a> {
    /// The block's id, the front of every row id.
    pub(super) block: &'a str,
    /// Claims an id on the page.
    pub(super) claim: &'a mut dyn FnMut(String) -> String,
    /// The href of the `%% link` of a node id, when it has an allowed one.
    pub(super) href: &'a dyn Fn(&str) -> Option<String>,
    /// The file lines of the statements the reader did not read.
    pub(super) unread: &'a [u32],
    /// The authored caption, which names a node's comment mark.
    pub(super) caption: Option<&'a str>,
}

/// The body of the "Diagram as text" details of `outline`, as HTML.
pub(super) fn alternative(outline: &Outline, rows: &mut Rows<'_>) -> String {
    let mut out = String::new();
    match outline.family {
        Key::Flowchart => flow(outline, rows, &mut out),
        Key::Sequence => sequence(outline, rows, &mut out),
        Key::State => state(outline, rows, &mut out),
        Key::Class => class(outline, rows, &mut out),
        Key::Er => er(outline, rows, &mut out),
    }
    if !rows.unread.is_empty() {
        let lines: Vec<String> = rows.unread.iter().map(u32::to_string).collect();
        put!(
            out,
            "<p class=\"dg-unread\">The console could not read lines {}; the source shows them.</p>",
            lines.join(", ")
        );
    }
    out
}

/// The label of a node as one line, the id when it has none.
pub(super) fn label_of(node: &Node) -> String {
    let text = node.label.join(" ");
    if text.trim().is_empty() {
        node.id.clone()
    } else {
        text
    }
}

/// Opens the row `li` of `node` with `body` (HTML), the accent chip and the
/// link; the caller writes what follows and the `</li>`.
fn open_row(node: &Node, body: &str, rows: &mut Rows<'_>, out: &mut String) {
    let id = (rows.claim)(format!("{}--{}", rows.block, slug(&node.id)));
    put!(out, "<li id=\"{}\" data-n=\"{}\"", esc(&id), node.ordinal);
    let target = comments::node_target(node, rows.block);
    if let Some(attr) = &target {
        put!(out, " {attr}");
    }
    out.push('>');
    out.push_str(body);
    let chip = match node.accent {
        Accent::None => None,
        Accent::Human => Some("human"),
        Accent::Agent => Some("agent"),
    };
    if let Some(chip) = chip {
        put!(out, " <span class=\"chip\">{chip}</span>");
    }
    if let Some(href) = (rows.href)(&node.id) {
        put!(out, " <a href=\"{}\">link</a>", esc(&href));
    }
    if target.is_some() {
        put!(out, " {}", comments::node_mark(node, &id, rows.caption));
    }
}

/// The nodes of a flowchart as numbered steps, groups as headed sublists.
fn flow(outline: &Outline, rows: &mut Rows<'_>, out: &mut String) {
    let steps: BTreeMap<&str, usize> = outline
        .nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.id.as_str(), at + 1))
        .collect();
    let grouped: Vec<&str> = outline
        .groups
        .iter()
        .flat_map(|group| group.members.iter().map(String::as_str))
        .collect();
    let mut items: Vec<(u32, Item)> = outline
        .nodes
        .iter()
        .filter(|node| !grouped.contains(&node.id.as_str()))
        .map(|node| (node.ordinal, Item::Node(node.ordinal)))
        .collect();
    for (at, group) in outline.groups.iter().enumerate() {
        if group.depth <= 1 {
            items.push((first_node(outline, at), Item::Group(at)));
        }
    }
    items.sort_by_key(|(key, _)| *key);
    out.push_str("<ul>");
    for (_, item) in items {
        item.write(outline, &steps, rows, out);
    }
    out.push_str("</ul>");
}

/// A step list entry: a node by ordinal, or a group by index.
#[derive(Clone, Copy)]
enum Item {
    Node(u32),
    Group(usize),
}

impl Item {
    fn write(
        self,
        outline: &Outline,
        steps: &BTreeMap<&str, usize>,
        rows: &mut Rows<'_>,
        out: &mut String,
    ) {
        match self {
            Self::Node(ordinal) => {
                if let Some(node) = outline.nodes.iter().find(|node| node.ordinal == ordinal) {
                    step(outline, node, steps, rows, out);
                }
            }
            Self::Group(at) => {
                let Some(group) = outline.groups.get(at) else {
                    return;
                };
                let title = if group.title.is_empty() {
                    &group.id
                } else {
                    &group.title
                };
                put!(out, "<li>{}<ul>", esc(title));
                let mut items: Vec<(u32, Item)> = outline
                    .nodes
                    .iter()
                    .filter(|node| group.members.contains(&node.id))
                    .map(|node| (node.ordinal, Item::Node(node.ordinal)))
                    .collect();
                for child in children(outline, at) {
                    items.push((first_node(outline, child), Item::Group(child)));
                }
                items.sort_by_key(|(key, _)| *key);
                for (_, item) in items {
                    item.write(outline, steps, rows, out);
                }
                out.push_str("</ul></li>");
            }
        }
    }
}

/// The groups directly inside group `at`: the following groups one level
/// deeper, up to the next group at its own level or above.
fn children(outline: &Outline, at: usize) -> Vec<usize> {
    let Some(group) = outline.groups.get(at) else {
        return Vec::new();
    };
    outline
        .groups
        .iter()
        .enumerate()
        .skip(at + 1)
        .take_while(|(_, other)| other.depth > group.depth)
        .filter(|(_, other)| other.depth == group.depth + 1)
        .map(|(child, _)| child)
        .collect()
}

/// The lowest node ordinal inside group `at`, nested groups included.
fn first_node(outline: &Outline, at: usize) -> u32 {
    let own = outline.groups.get(at).map_or(u32::MAX, |group| {
        outline
            .nodes
            .iter()
            .filter(|node| group.members.contains(&node.id))
            .map(|node| node.ordinal)
            .min()
            .unwrap_or(u32::MAX)
    });
    children(outline, at)
        .into_iter()
        .map(|child| first_node(outline, child))
        .fold(own, u32::min)
}

/// One numbered step and the sentences for the edges that leave it.
fn step(
    outline: &Outline,
    node: &Node,
    steps: &BTreeMap<&str, usize>,
    rows: &mut Rows<'_>,
    out: &mut String,
) {
    let number = steps.get(node.id.as_str()).copied().unwrap_or_default();
    let leaving: Vec<&Edge> = outline
        .edges
        .iter()
        .filter(|edge| edge.from == node.id)
        .collect();
    let target = |edge: &Edge| {
        steps
            .get(edge.to.as_str())
            .map_or_else(|| esc(&edge.to), |to| format!("step {to}"))
    };
    let body = match node.kind {
        NodeKind::Fork => {
            let all: Vec<String> = leaving
                .iter()
                .map(|edge| {
                    steps
                        .get(edge.to.as_str())
                        .map_or_else(|| esc(&edge.to), ToString::to_string)
                })
                .collect();
            let list = match all.split_last() {
                Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
                Some((last, _)) => last.clone(),
                None => String::new(),
            };
            format!("Step {number}: in parallel, steps {list}")
        }
        NodeKind::Decision => format!("Step {number}, question: {}", esc(&label_of(node))),
        _ => format!("Step {number}: {}", esc(&label_of(node))),
    };
    open_row(node, &body, rows, out);
    if node.kind != NodeKind::Fork && !leaving.is_empty() {
        let labelled = leaving.iter().any(|edge| edge.label.is_some());
        let first = if node.kind == NodeKind::Decision || labelled {
            "Otherwise, go to"
        } else {
            "Then go to"
        };
        let mut unlabelled = 0;
        out.push_str("<ul>");
        for edge in leaving {
            let to = target(edge);
            let undirected = edge.head == Head::None && edge.tail == Head::None;
            out.push_str("<li>");
            if undirected {
                put!(out, "Linked to {to}");
            } else if let Some(label) = &edge.label {
                let back = steps.get(edge.to.as_str()).is_some_and(|&n| n < number);
                let verb = if back { "return to" } else { "go to" };
                put!(out, "If {}, {verb} {to}", esc(label));
            } else {
                let lead = if unlabelled == 0 { first } else { "Or go to" };
                unlabelled += 1;
                put!(out, "{lead} {to}");
            }
            out.push_str("</li>");
        }
        out.push_str("</ul>");
    }
    out.push_str("</li>");
}

/// Participants as rows, then the messages and notes in order, frames as
/// headed sublists.
fn sequence(outline: &Outline, rows: &mut Rows<'_>, out: &mut String) {
    let names: BTreeMap<&str, &str> = outline
        .participants
        .iter()
        .map(|part| (part.id.as_str(), part.label.as_str()))
        .collect();
    let name = |id: &str| esc(names.get(id).copied().unwrap_or(id));
    out.push_str("<ul class=\"dg-parts\">");
    for part in &outline.participants {
        let node = participant_node(part);
        let kind = if part.actor { "Actor" } else { "Participant" };
        open_row(&node, &format!("{kind}: {}", esc(&part.label)), rows, out);
        out.push_str("</li>");
    }
    out.push_str("</ul><ul class=\"dg-seq\">");
    let mut open: Vec<u32> = Vec::new();
    let mut next = 0;
    for message in &outline.messages {
        loop {
            while open.last().is_some_and(|&last| last < message.ordinal) {
                open.pop();
                out.push_str("</ul></li>");
            }
            // By line: an empty frame has no message range to place it by.
            let Some(frame) = outline.frames.get(next).filter(|f| f.line <= message.line) else {
                break;
            };
            next += 1;
            let depth = usize::try_from(frame.depth).unwrap_or(usize::MAX);
            while open.len() >= depth && !open.is_empty() {
                open.pop();
                out.push_str("</ul></li>");
            }
            open.push(frame.last);
            open_frame(frame.kind, &frame.label, out);
        }
        out.push_str("<li>");
        write_message(message, &name, out);
        out.push_str("</li>");
    }
    for frame in outline.frames.iter().skip(next) {
        let depth = usize::try_from(frame.depth).unwrap_or(usize::MAX);
        while open.len() >= depth && !open.is_empty() {
            open.pop();
            out.push_str("</ul></li>");
        }
        open.push(frame.last);
        open_frame(frame.kind, &frame.label, out);
    }
    for _ in open {
        out.push_str("</ul></li>");
    }
    out.push_str("</ul>");
}

/// A participant as the node its row and comment target are made from.
fn participant_node(part: &Participant) -> Node {
    Node {
        ordinal: part.ordinal,
        id: part.id.clone(),
        label: vec![part.label.clone()],
        kind: NodeKind::Process,
        accent: Accent::None,
        line: part.line,
    }
}

fn open_frame(kind: super::model::FrameKind, label: &str, out: &mut String) {
    use super::model::FrameKind as K;
    let word = match kind {
        K::Alt => "Alternative",
        K::Opt => "Optional",
        K::Loop => "Loop",
        K::Par => "In parallel",
        K::Else => "Otherwise",
        K::And => "And in parallel",
        K::Critical => "Critical",
        K::Option => "Option",
        K::Break => "Break",
    };
    out.push_str("<li class=\"dg-frame\">");
    out.push_str(word);
    if !label.is_empty() {
        out.push_str(": ");
        push_esc(out, label);
    }
    out.push_str("<ul>");
}

/// `3. Browser to Gate: POST /answer`, or `1. Note over Browser, Gate: text`.
fn write_message(message: &Message, name: &dyn Fn(&str) -> String, out: &mut String) {
    put!(out, "{}. ", message.ordinal);
    if let Some(side) = message.note {
        let (words, both) = match side {
            NoteSide::Left => ("left of", false),
            NoteSide::Right => ("right of", false),
            NoteSide::Over => ("over", message.from != message.to),
        };
        put!(out, "Note {words} {}", name(&message.from));
        if both {
            put!(out, ", {}", name(&message.to));
        }
    } else {
        put!(out, "{} to {}", name(&message.from), name(&message.to));
    }
    if !message.text.is_empty() {
        put!(out, ": {}", esc(&message.text));
    }
}

/// Rows of the states, then one sentence per transition.
fn state(outline: &Outline, rows: &mut Rows<'_>, out: &mut String) {
    let by_id: BTreeMap<&str, &Node> = outline.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let name = |id: &str| by_id.get(id).map_or_else(|| id.to_owned(), |n| label_of(n));
    out.push_str("<ul class=\"dg-states\">");
    for node in outline
        .nodes
        .iter()
        .filter(|n| !matches!(n.kind, NodeKind::Start | NodeKind::End))
    {
        open_row(node, &format!("State: {}", esc(&label_of(node))), rows, out);
        out.push_str("</li>");
    }
    out.push_str("</ul><ul class=\"dg-moves\">");
    for edge in &outline.edges {
        let kind = |id: &str| by_id.get(id).map(|n| n.kind);
        out.push_str("<li>");
        if kind(&edge.from) == Some(NodeKind::Start) {
            put!(out, "Starts at {}", esc(&name(&edge.to)));
        } else if kind(&edge.to) == Some(NodeKind::End) {
            put!(out, "Ends after {}", esc(&name(&edge.from)));
        } else if let Some(label) = &edge.label {
            put!(
                out,
                "From {} on {} to {}",
                esc(&name(&edge.from)),
                esc(label),
                esc(&name(&edge.to))
            );
        } else {
            put!(
                out,
                "From {} to {}",
                esc(&name(&edge.from)),
                esc(&name(&edge.to))
            );
        }
        out.push_str("</li>");
    }
    out.push_str("</ul>");
}

/// The members of `owner`, in source order.
fn members<'a>(outline: &'a Outline, owner: &'a str) -> impl Iterator<Item = &'a Member> {
    outline
        .members
        .iter()
        .filter(move |member| member.owner == owner)
}

/// One row per class with its members, then the relations.
fn class(outline: &Outline, rows: &mut Rows<'_>, out: &mut String) {
    let by_id: BTreeMap<&str, &Node> = outline.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let name = |id: &str| esc(&by_id.get(id).map_or_else(|| id.to_owned(), |n| label_of(n)));
    out.push_str("<ul class=\"dg-classes\">");
    for node in &outline.nodes {
        open_row(node, &format!("Class {}", esc(&label_of(node))), rows, out);
        let mut list = members(outline, &node.id).peekable();
        if list.peek().is_some() {
            out.push_str("<ul>");
            for member in list {
                out.push_str("<li>");
                push_esc(out, &member.text);
                out.push_str("</li>");
            }
            out.push_str("</ul>");
        }
        out.push_str("</li>");
    }
    out.push_str("</ul><ul class=\"dg-moves\">");
    for edge in &outline.edges {
        out.push_str("<li>");
        class_relation(edge, &name, out);
        out.push_str("</li>");
    }
    out.push_str("</ul>");
}

/// A class cardinality in words, with its trailing space; one Mermaid does
/// not list is shown as written.
fn cardinality_words(count: &str) -> String {
    let words = match count.trim() {
        "1" => "one",
        "*" | "n" => "many",
        "0..1" => "zero or one",
        "0..*" | "0..n" => "zero or more",
        "1..*" | "1..n" => "one or more",
        other => return format!("{} ", esc(other)),
    };
    format!("{words} ")
}

/// `Decision implements Block`: the relation of a class edge in words. Only the
/// far end's count is worded, so `Record "1" *-- "*" Block` reads "Record has
/// many Block"; the near end's count is not shown.
fn class_relation(edge: &Edge, name: &dyn Fn(&str) -> String, out: &mut String) {
    let dotted = edge.style == LineStyle::Dotted;
    let (from, to) = (name(&edge.from), name(&edge.to));
    let (subject, verb, object, to_is_object) = match (edge.tail, edge.head) {
        (Head::Triangle, _) => (
            to,
            if dotted { "implements" } else { "extends" },
            from,
            false,
        ),
        (_, Head::Triangle) => (
            from,
            if dotted { "implements" } else { "extends" },
            to,
            true,
        ),
        (Head::DiamondFilled | Head::DiamondOpen, _) => (from, "has", to, true),
        (_, Head::DiamondFilled | Head::DiamondOpen) => (to, "has", from, false),
        (Head::Arrow | Head::Open, _) => {
            (to, if dotted { "depends on" } else { "uses" }, from, false)
        }
        (_, Head::Arrow | Head::Open) => {
            (from, if dotted { "depends on" } else { "uses" }, to, true)
        }
        _ => (
            from,
            if dotted {
                "is loosely linked to"
            } else {
                "is linked to"
            },
            to,
            true,
        ),
    };
    let count = if to_is_object {
        &edge.to_count
    } else {
        &edge.from_count
    };
    let count = count.as_deref().map_or_else(String::new, cardinality_words);
    put!(out, "{subject} {verb} {count}{object}");
    if let Some(label) = &edge.label {
        put!(out, ": {}", esc(label));
    }
}

/// One row per entity with its attributes and keys, then the relationships.
fn er(outline: &Outline, rows: &mut Rows<'_>, out: &mut String) {
    let by_id: BTreeMap<&str, &Node> = outline.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let name = |id: &str| esc(&by_id.get(id).map_or_else(|| id.to_owned(), |n| label_of(n)));
    out.push_str("<ul class=\"dg-entities\">");
    for node in &outline.nodes {
        open_row(node, &format!("Entity {}", esc(&label_of(node))), rows, out);
        let mut list = members(outline, &node.id).peekable();
        if list.peek().is_some() {
            out.push_str("<ul>");
            for member in list {
                out.push_str("<li>");
                // The reader keeps the row as written, keys included.
                push_esc(out, &member.text);
                out.push_str("</li>");
            }
            out.push_str("</ul>");
        }
        out.push_str("</li>");
    }
    out.push_str("</ul><ul class=\"dg-moves\">");
    for edge in &outline.edges {
        let count = match edge.head {
            Head::ZeroOrOne => " zero or one",
            Head::ExactlyOne => " exactly one",
            Head::ZeroOrMore => " zero or more",
            Head::OneOrMore => " one or more",
            _ => "",
        };
        let verb = edge.label.as_deref().unwrap_or("relates to");
        put!(
            out,
            "<li>{} {}{count} {}</li>",
            name(&edge.from),
            esc(verb),
            name(&edge.to)
        );
    }
    out.push_str("</ul>");
}

#[cfg(test)]
mod tests {
    use super::super::{preflight, reader};
    use super::*;

    /// A flowchart reads no fork shape in release 1, so a node is turned into
    /// one after the read to reach the fork sentence of C-3543.
    #[test]
    fn a_fork_reads_in_parallel_steps() {
        let preflighted = preflight::preflight("flowchart TD\n  A --> B\n  A --> C\n").expect("ok");
        let mut outline = reader::read(&preflighted);
        outline.nodes[0].kind = NodeKind::Fork;
        let mut claim = |id: String| id;
        let href = |_: &str| None;
        let mut rows = Rows {
            block: "x-d",
            claim: &mut claim,
            href: &href,
            unread: &[],
            caption: None,
        };
        let html = alternative(&outline, &mut rows);
        assert!(
            html.contains("Step 1: in parallel, steps 2 and 3"),
            "{html}"
        );
        assert!(!html.contains("go to"), "{html}");
    }
}
