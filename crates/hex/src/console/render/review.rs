//! The `interface-change`, `example`, `evidence` and `not-verified`
//! directives (C-3460, C-3461), and the [`Doc`] the lint rules, the evidence
//! model and the review view read them through.

use comrak::nodes::{Node, NodeValue};
use comrak::{Arena, parse_document};
use hex_ui::{AttrType, Directive};

use super::directive::{self, options};
use super::ids::TargetKind;
use super::rules::grammar::body_line;
use super::walk::{Walk, element_attrs, esc, put, value_of};

/// The four directives this module owns.
pub(super) const NAMES: [&str; 4] = ["interface-change", "example", "evidence", "not-verified"];

/// One review directive of a record, with its body lines read as attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The directive name.
    pub name: String,
    /// 1-based line of its opener.
    pub line: u32,
    /// The `#id`.
    pub id: Option<String>,
    /// The `[label]`.
    pub label: String,
    /// The braces first, then the body lines the braces did not set.
    pub attrs: Vec<(String, String)>,
    /// The keys of `attrs` that a body line set.
    pub body: Vec<String>,
    /// For an `example`, the index in [`Doc::entries`] of its `interface-change`.
    pub parent: Option<usize>,
    /// The heading line of the section or review record that holds it, or
    /// `None` when it stands outside both.
    pub scope: Option<u32>,
    /// A `not-verified` body holds a non-empty list.
    pub has_list: bool,
}

impl Entry {
    /// The value of attribute `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        value_of(&self.attrs, key)
    }
}

/// The review directives of one record, in document order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Doc {
    /// The line of `## Black-box review` when the record is a review record.
    pub review: Option<u32>,
    /// Lines of the `## Interface changes` headings.
    pub sections: Vec<u32>,
    /// Every review directive.
    pub entries: Vec<Entry>,
    /// The `value` of every `option` of the record.
    pub options: Vec<String>,
}

impl Doc {
    /// The entries called `name`, with their indexes.
    pub fn of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (usize, &'a Entry)> + 'a {
        self.entries
            .iter()
            .enumerate()
            .filter(move |(_, entry)| entry.name == name)
    }
}

/// The review directives of `source`.
#[must_use]
pub fn doc_of(source: &str) -> Doc {
    let arena = Arena::new();
    let root = parse_document(&arena, source, &options());
    doc_in(root, source)
}

fn heading_text(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            _ => {}
        }
    }
    text.trim().to_owned()
}

fn line_u32(node: Node<'_>) -> u32 {
    u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX)
}

/// `name: value` lines at the top of a container's first paragraph.
fn body_attrs(node: Node<'_>, def: &Directive) -> Vec<(String, String)> {
    let Some(first) = node
        .first_child()
        .filter(|c| matches!(c.data().value, NodeValue::Paragraph))
    else {
        return Vec::new();
    };
    let mut text = String::new();
    for child in first.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push('\n'),
            _ => {}
        }
    }
    text.lines()
        .map_while(|line| {
            let name = body_line(line)?;
            let value = line.split_once(':')?.1.trim().to_owned();
            let settable = def
                .attrs
                .iter()
                .any(|a| a.name == name && a.ty == AttrType::String);
            Some(settable.then_some((name, value)))
        })
        .flatten()
        .collect()
}

pub(super) fn doc_in(root: Node<'_>, source: &str) -> Doc {
    let lines: Vec<&str> = source.lines().collect();
    let review = lines
        .iter()
        .take(40)
        .position(|line| line.trim_end() == "## Black-box review")
        .and_then(|at| u32::try_from(at + 1).ok());
    let mut doc = Doc {
        review,
        ..Doc::default()
    };
    let manifest = hex_ui::manifest().ok();
    // The section a block stands in: the line of the last `## Interface changes`
    // heading, until another `##` heading follows it.
    let mut section: Option<u32> = None;
    let mut cards: Vec<(u32, usize)> = Vec::new();
    for node in root.descendants() {
        if let NodeValue::Heading(h) = &node.data().value
            && h.level == 2
            && node.parent().is_some_and(|p| p.parent().is_none())
        {
            let at = line_u32(node);
            if heading_text(node).eq_ignore_ascii_case("Interface changes") {
                doc.sections.push(at);
                section = Some(at);
            } else {
                section = None;
            }
            continue;
        }
        let Some(found) = directive::found_at(node, &lines) else {
            continue;
        };
        let Ok(attrs) = &found.attrs else {
            continue;
        };
        if found.name == "option"
            && let Some(value) = value_of(&attrs.pairs, "value")
        {
            doc.options.push(value.to_owned());
        }
        if !NAMES.contains(&found.name.as_str()) {
            continue;
        }
        let mut pairs = attrs.pairs.clone();
        let mut body = Vec::new();
        if let Some(def) = manifest.and_then(|m| m.directives.iter().find(|d| d.name == found.name))
        {
            for (key, value) in body_attrs(node, def) {
                if value_of(&pairs, &key).is_none() {
                    body.push(key.clone());
                    pairs.push((key, value));
                }
            }
        }
        let parent = node.ancestors().skip(1).find_map(|a| {
            cards
                .iter()
                .find(|(l, _)| *l == line_u32(a))
                .map(|(_, i)| *i)
        });
        let has_list = node
            .children()
            .any(|c| matches!(&c.data().value, NodeValue::List(_)) && c.first_child().is_some());
        let entry = Entry {
            name: found.name.clone(),
            line: found.line,
            id: value_of(&pairs, "id").map(str::to_owned),
            label: value_of(&pairs, "label").unwrap_or_default().to_owned(),
            attrs: pairs,
            body,
            parent: parent.filter(|_| found.name == "example"),
            scope: doc.review.or(section),
            has_list,
        };
        if found.name == "interface-change" {
            cards.push((found.line, doc.entries.len()));
        }
        doc.entries.push(entry);
    }
    doc
}

fn lines_of(node: Node<'_>) -> (usize, usize) {
    let pos = node.data().sourcepos;
    (pos.start.line, pos.end.line)
}

/// Writes the directive's element and returns true; false for any other
/// directive, and the walker writes the plain element around its children.
pub(super) fn part(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) -> bool {
    match def.name.as_str() {
        "interface-change" => change(walk, node, def, pairs, out),
        "example" => example(walk, node, def, pairs, out),
        "evidence" => evidence(walk, node, def, pairs, out),
        "not-verified" => not_verified(walk, node, def, pairs, out),
        _ => return false,
    }
    true
}

/// `side` of a child that is an `example`.
fn side_of(walk: &Walk<'_>, node: Node<'_>) -> Option<String> {
    let found = directive::found_at(node, &walk.lines).filter(|f| f.name == "example")?;
    let attrs = found.attrs.ok()?;
    Some(value_of(&attrs.pairs, "side").unwrap_or("only").to_owned())
}

fn change(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let id = value_of(pairs, "id").map(|id| format!("x-{id}"));
    let label = value_of(pairs, "label").unwrap_or("Interface change");
    let target = walk.target_at(
        lines_of(node),
        TargetKind::InterfaceChange,
        id.as_deref(),
        "",
        label,
    );
    put!(
        out,
        "<{}{}{target}><header><strong>{}</strong>",
        def.element,
        element_attrs(def, pairs, &["label", "ref"]),
        esc(label)
    );
    walk.texts.push(label.to_owned());
    if value_of(pairs, "compat") == Some("breaking") {
        out.push_str("<hex-pill state=\"failed\">breaking</hex-pill>");
    }
    for key in ["surface", "kind"] {
        if let Some(value) = value_of(pairs, key) {
            put!(out, "<span class=\"ic-{key}\">{}</span>", esc(value));
        }
    }
    if let Some(reference) = value_of(pairs, "ref") {
        put!(out, "<code class=\"ic-ref\">{}</code>", esc(reference));
    }
    out.push_str("</header>");
    let children: Vec<Node<'_>> = node.children().collect();
    let mut at = 0;
    while let Some(child) = children.get(at) {
        let paired = children.get(at + 1).is_some_and(|next| {
            side_of(walk, child).as_deref() == Some("before")
                && side_of(walk, next).as_deref() == Some("after")
        });
        if paired && let Some(next) = children.get(at + 1) {
            out.push_str("<div class=\"ex-pair\">");
            walk.block(child, out);
            walk.block(next, out);
            out.push_str("</div>");
            at += 2;
        } else {
            walk.block(child, out);
            at += 1;
        }
    }
    put!(out, "</{}>", def.element);
}

fn example(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let id = value_of(pairs, "id").map(|id| format!("x-{id}"));
    let label = value_of(pairs, "label").unwrap_or("Example");
    let ordinal = node
        .preceding_siblings()
        .filter(|s| side_of(walk, s).is_some())
        .count();
    let target = walk.target_at(
        lines_of(node),
        TargetKind::Example,
        id.as_deref(),
        &format!("ex{ordinal}"),
        label,
    );
    put!(
        out,
        "<{}{}{target}><header><strong>{}</strong>",
        def.element,
        element_attrs(def, pairs, &["label", "ev"]),
        esc(label)
    );
    walk.texts.push(label.to_owned());
    if value_of(pairs, "mode") == Some("executed") {
        put!(
            out,
            "<span class=\"ex-run\">run at <code>{}</code>, exit <code>{}</code></span>",
            esc(value_of(pairs, "at").unwrap_or("?")),
            esc(value_of(pairs, "exit").unwrap_or("?"))
        );
    } else {
        out.push_str("<hex-pill state=\"info\">illustrative, not run</hex-pill>");
    }
    out.push_str("</header>");
    walk.children(node, out);
    put!(out, "</{}>", def.element);
}

fn evidence(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let id = value_of(pairs, "id").map(|id| format!("x-{id}"));
    let label = value_of(pairs, "label").unwrap_or("Evidence");
    let target = walk.target_at(
        lines_of(node),
        TargetKind::Evidence,
        id.as_deref(),
        "",
        label,
    );
    put!(
        out,
        "<{}{}{target}><header><strong>{}</strong>",
        def.element,
        element_attrs(def, pairs, &["label"]),
        esc(label)
    );
    walk.texts.push(label.to_owned());
    for key in ["level", "source"] {
        put!(
            out,
            "<span class=\"ev-{key}\">{}</span>",
            esc(value_of(pairs, key).unwrap_or_default())
        );
    }
    let result = value_of(pairs, "result").unwrap_or("unknown");
    let state = match result {
        "pass" => "done",
        "fail" => "failed",
        "not-run" => "pending",
        _ => "parked",
    };
    put!(
        out,
        "<hex-pill state=\"{state}\">{}</hex-pill>",
        esc(result)
    );
    if let Some(at) = value_of(pairs, "at") {
        put!(out, "<code class=\"ev-at\">{}</code>", esc(at));
    }
    out.push_str("</header>");
    walk.children(node, out);
    put!(out, "</{}>", def.element);
}

fn not_verified(
    walk: &mut Walk<'_>,
    node: Node<'_>,
    def: &Directive,
    pairs: &[(String, String)],
    out: &mut String,
) {
    let id = value_of(pairs, "id").map(|id| format!("x-{id}"));
    let target = walk.target_at(
        lines_of(node),
        TargetKind::NotVerified,
        id.as_deref(),
        "nv",
        "Not verified",
    );
    put!(
        out,
        "<{}{}{target}><p class=\"nv-head\">Not verified</p>",
        def.element,
        element_attrs(def, pairs, &[])
    );
    walk.children(node, out);
    put!(out, "</{}>", def.element);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::render::{RenderCtx, render_record};

    const SOURCE: &str = "# T\n\n## Interface changes\n\n\
        ::::interface-change[POST /x]{#ic-x surface=http kind=changed compat=breaking}\n\
        :::example[Before]{#ex-b mode=pseudo side=before shape=http}\n```http\nPOST /x\n```\n:::\n\
        :::example[After]{#ex-a mode=pseudo side=after shape=http}\n```http\nPOST /x\n```\n:::\n\
        ::::\n\n\
        :::evidence[Check]{#ev-1 level=unit source=cited result=unknown covers=ic-x}\nTest: a_test_name\n:::\n\n\
        :::not-verified{#nv-1}\n- nothing ran\n:::\n";

    #[test]
    fn the_doc_lists_every_directive_with_its_body_lines_and_scope() {
        let doc = doc_of(SOURCE);
        let names: Vec<&str> = doc.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "interface-change",
                "example",
                "example",
                "evidence",
                "not-verified"
            ]
        );
        assert_eq!(doc.sections, [3]);
        assert_eq!(doc.entries[1].parent, Some(0));
        assert_eq!(doc.entries[3].get("test"), Some("a_test_name"));
        assert_eq!(doc.entries[0].label, "POST /x");
        assert!(doc.entries.iter().all(|e| e.scope == Some(3)));
        assert!(doc.entries[4].has_list);
    }

    #[test]
    fn the_cards_render_with_their_frames_and_pairs() {
        let html: String = render_record(SOURCE, &RenderCtx::new("a.md"))
            .blocks
            .iter()
            .map(|b| b.html.as_str())
            .collect();
        for want in [
            "<hex-interface-change",
            "breaking",
            "class=\"ex-pair\"",
            "illustrative, not run",
            "<hex-evidence",
            "<hex-not-verified",
            "Not verified",
        ] {
            assert!(html.contains(want), "{want}: {html}");
        }
    }
}
