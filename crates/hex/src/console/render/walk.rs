//! The allowlist walker: turns the comrak tree into server HTML. Only
//! the tags written here and the manifest's elements and attributes exist in
//! the output, every text is escaped, and raw HTML in a record stays text.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use comrak::nodes::{AlertType, ListType, Node, NodeLink, NodeValue};
use hex_ui::{AttrType, Directive, Manifest};

use super::super::diagram::link::check as check_link;
use super::super::diagram::model::{Link as DiagramLink, Outline};
use super::super::diagram::{Page, Request, SourceView, render_block};
use super::super::model::{Finding, Severity};
use super::choice::Choice;
use super::directive::{self, Found};
use super::ids::{Part, Spec, TargetKind, Targets};
use super::links::{self, Target};
use super::{Block, Heading, RenderCtx, blocks, code, decision, ids, review};

/// Appends formatted text to a `String`; writing to a `String` cannot fail.
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {{
        use std::fmt::Write as _;
        let _ = write!($out, $($arg)*);
    }};
}
pub(crate) use put;

/// Deepest block or inline nesting the walker follows before it stops.
const MAX_DEPTH: usize = 100;

pub(super) struct Walk<'a> {
    ctx: &'a RenderCtx,
    pub(super) lines: Vec<&'a str>,
    pub(super) findings: &'a [Finding],
    manifest: Option<&'static Manifest>,
    deadline: Instant,
    timed_out: bool,
    /// Ids claimed so far, so a generated id never repeats, and the comment
    /// targets recorded. The page-level derived cards keep their own.
    pub(super) targets: Targets,
    /// Byte offset of each source line.
    starts: Vec<usize>,
    source_len: usize,
    /// The key of the block being walked, or of the nearest target in it with
    /// an id: the base of every path-form target key.
    pub(super) base: String,
    /// Ordinals handed out so far, per base and path prefix.
    counts: BTreeMap<(String, &'static str), usize>,
    /// First and last line of the block node being walked.
    at: (usize, usize),
    /// Set once a diagram block writes a stage.
    pub(super) has_diagram: bool,
    /// Diagrams counted against the record's cap.
    drawn: usize,
    headings: Vec<Heading>,
    /// Heading ids of a first walk, so a diagram link may name a later heading.
    known: BTreeSet<String>,
    /// The anchors diagram links named that are not (yet) headings.
    missed: RefCell<BTreeSet<String>>,
    /// Text nodes of the top-level block being walked.
    pub(super) texts: Vec<String>,
    pub(super) depth: usize,
    /// The id of the top-level block being walked, when it has one.
    pub(super) anchor: Option<String>,
    pub(super) choice: Option<Choice>,
    discussion: bool,
    /// Slug of the last `##` heading.
    section: String,
    dod: u32,
    /// The fences met so far, for ids and line notes (`code.rs`).
    pub(super) code: code::CodeState,
}

/// What a walk produced.
pub(super) struct Walked {
    pub(super) blocks: Vec<Block>,
    pub(super) headings: Vec<Heading>,
    pub(super) parts: Vec<Part>,
    pub(super) has_diagram: bool,
}

/// The blocks and headings of `root`, or `None` when `deadline` passes first.
pub(super) fn walk(
    root: Node<'_>,
    source: &str,
    ctx: &RenderCtx,
    findings: &[Finding],
    deadline: Instant,
) -> Option<Walked> {
    walk_passes(root, source, ctx, findings, deadline).map(|(walked, _)| walked)
}

/// [`walk`] and the number of walks it took (1 or 2).
fn walk_passes(
    root: Node<'_>,
    source: &str,
    ctx: &RenderCtx,
    findings: &[Finding],
    deadline: Instant,
) -> Option<(Walked, u32)> {
    let (walked, missed) = pass(root, source, ctx, findings, deadline, BTreeSet::new())?;
    let known: BTreeSet<String> = walked.headings.iter().map(|h| h.id.clone()).collect();
    // Walk again only when a missed anchor is a heading further down; any other costs a walk for nothing.
    if !missed.iter().any(|anchor| known.contains(anchor)) {
        return Some((walked, 1));
    }
    // A second walk past the deadline keeps the first walk's result.
    Some(match pass(root, source, ctx, findings, deadline, known) {
        Some((again, _)) => (again, 2),
        None => (walked, 1),
    })
}

/// One walk; `known` holds the heading ids of a first walk, and the set holds
/// the anchors diagram links named outside the headings seen so far.
fn pass(
    root: Node<'_>,
    source: &str,
    ctx: &RenderCtx,
    findings: &[Finding],
    deadline: Instant,
    known: BTreeSet<String>,
) -> Option<(Walked, BTreeSet<String>)> {
    let mut walk = Walk {
        known,
        missed: RefCell::default(),
        ctx,
        lines: source.lines().collect(),
        findings,
        manifest: hex_ui::manifest().ok(),
        deadline,
        timed_out: false,
        targets: Targets::default(),
        starts: std::iter::once(0)
            .chain(source.match_indices('\n').map(|(at, _)| at + 1))
            .collect(),
        source_len: source.len(),
        base: String::new(),
        counts: BTreeMap::new(),
        at: (0, 0),
        has_diagram: false,
        drawn: 0,
        headings: Vec::new(),
        texts: Vec::new(),
        depth: 0,
        anchor: None,
        choice: None,
        discussion: source.trim_start().starts_with("# Discussion:"),
        section: String::new(),
        dod: 0,
        code: code::CodeState::default(),
    };
    let (mut blocks, mut keys) = (Vec::new(), BTreeSet::new());
    for node in root.children() {
        walk.texts.clear();
        walk.anchor = None;
        let lines = lines_of(node);
        // shortcut: a block key that `element_key` suffixes after a clash differs from
        // this base, so a path key over 160 characters could slip past; upgrade when
        // an id can exceed 100 characters.
        walk.base = ids::anon_key(lines);
        let mut html = String::new();
        walk.block(node, &mut html);
        if walk.timed_out {
            return None;
        }
        if html.is_empty() {
            continue;
        }
        let key = ids::element_key(&mut keys, walk.anchor.take(), lines);
        blocks.push(Block {
            html: mark_block(&html, &key),
            key: key.key,
            text_nodes: std::mem::take(&mut walk.texts),
            source_span: walk.span_of(lines),
        });
    }
    let missed = walk.missed.take();
    let walked = Walked {
        blocks,
        headings: walk.headings,
        parts: walk.targets.into_parts(),
        has_diagram: walk.has_diagram,
    };
    Some((walked, missed))
}

/// A `diagram-*` finding shows as a pill beside the drawing; it never
/// replaces the element by `hex-error` (the lint still reports it).
fn is_diagram(finding: &Finding) -> bool {
    finding
        .rule
        .as_deref()
        .is_some_and(|rule| rule.starts_with("diagram-"))
}

/// The first and last source line of `node`, 1-based.
fn lines_of(node: Node<'_>) -> (usize, usize) {
    let pos = node.data().sourcepos;
    (pos.start.line, pos.end.line)
}

/// Adds `attrs` to the first element of `html`, which always opens with a tag.
fn with_attrs(html: &str, attrs: &str) -> String {
    let name_end = html
        .char_indices()
        .skip(1)
        .find(|(_, c)| matches!(c, ' ' | '>' | '/'))
        .map_or(html.len(), |(at, _)| at);
    let (head, tail) = html.split_at(name_end);
    format!("{head}{attrs}{tail}")
}

fn mark_block(html: &str, key: &ids::ElementKey) -> String {
    with_attrs(html, &key.attrs())
}

/// The label of a target: its text cut for a label, else `fallback`.
fn label(fallback: &str, text: &str) -> String {
    let quoted = ids::quoted(text);
    if quoted.is_empty() {
        fallback.to_owned()
    } else {
        quoted
    }
}

/// `hex-error`: the source and one sentence, in place of what failed.
pub(crate) fn error_html(out: &mut String, line: u32, source: &str, message: &str) {
    put!(
        out,
        "<hex-error data-line=\"{line}\"{} data-proj=\"skip\"><code>{}</code><p>{}</p></hex-error>",
        ids::SKIP,
        esc(source),
        esc(message)
    );
}

/// A warning finding: a `hex-callout kind=note`, left out of comment mode.
pub(super) fn note_html(out: &mut String, message: &str) {
    put!(
        out,
        "<hex-callout kind=\"note\"{} data-proj=\"skip\"><p>{}</p></hex-callout>",
        ids::SKIP,
        esc(message)
    );
}

/// `text` with the characters HTML gives meaning escaped.
/// Escapes `text`, wrapping the status marks in a class the stylesheet colours.
fn push_marked(out: &mut String, text: &str) {
    let class = |c: char| match c {
        '\u{2713}' | '\u{2714}' => Some("mk-ok"),
        '\u{2717}' | '\u{2718}' | '\u{2715}' => Some("mk-fail"),
        '\u{26A0}' => Some("mk-warn"),
        _ => None,
    };
    let mut plain = String::new();
    for c in text.chars() {
        if let Some(class) = class(c) {
            push_esc(out, &std::mem::take(&mut plain));
            put!(out, "<span class=\"mk {class}\">{c}</span>");
        } else {
            plain.push(c);
        }
    }
    push_esc(out, &plain);
}

pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_esc(&mut out, text);
    out
}

pub(crate) fn push_esc(out: &mut String, text: &str) {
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
}

/// The text nodes and code spans under `node`, a soft break as a space.
fn plain_text(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }
    text
}

pub(super) fn value_of<'p>(pairs: &'p [(String, String)], key: &str) -> Option<&'p str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, value)| value.as_str())
}

impl Walk<'_> {
    pub(super) fn block(&mut self, node: Node<'_>, out: &mut String) {
        if self.timed_out || Instant::now() >= self.deadline {
            self.timed_out = true;
            return;
        }
        if self.depth >= MAX_DEPTH {
            let line = u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX);
            let message = "This block nests too deep to show.";
            error_html(out, line, &self.source_line(line), message);
            return;
        }
        self.depth += 1;
        self.block_inner(node, out);
        self.depth -= 1;
    }

    fn block_inner(&mut self, node: Node<'_>, out: &mut String) {
        self.at = lines_of(node);
        if let Some(found) = directive::found_at(node, &self.lines) {
            return self.directive(node, &found, out);
        }
        match &node.data().value {
            NodeValue::BlockQuote => {
                let target = self.target(node, TargetKind::Quote, "bq", None, "Quote");
                put!(out, "<blockquote{target}>");
                self.children(node, out);
                out.push_str("</blockquote>");
            }
            NodeValue::List(list) => {
                if self.line_notes(node, out) || self.trade_offs(node, out) {
                    return;
                }
                let task = node
                    .first_child()
                    .is_some_and(|c| matches!(c.data().value, NodeValue::TaskItem(_)));
                let class = if task { " class=\"tasklist\"" } else { "" };
                let target = self.target(node, TargetKind::List, "l", None, "List");
                if list.list_type == ListType::Ordered {
                    let start = if list.start == 1 {
                        String::new()
                    } else {
                        format!(" start=\"{}\"", list.start)
                    };
                    put!(out, "<ol{start}{class}{target}>");
                    self.children(node, out);
                    out.push_str("</ol>");
                } else {
                    put!(out, "<ul{class}{target}>");
                    self.children(node, out);
                    out.push_str("</ul>");
                }
            }
            NodeValue::Item(_) | NodeValue::TaskItem(_) => self.item(node, out),
            NodeValue::CodeBlock(cb) => {
                if !blocks::fence(self, node, out) {
                    self.code_block(node, &cb.info, &cb.literal, out);
                }
            }
            NodeValue::HtmlBlock(html) => {
                self.texts.push(html.literal.clone());
                let name = label("Raw HTML", &html.literal);
                let target = self.target(node, TargetKind::Html, "html", None, &name);
                put!(out, "<pre class=\"raw-html\"{target}><code>");
                push_esc(out, html.literal.trim_end());
                out.push_str("</code></pre>");
            }
            NodeValue::Paragraph if tight(node) => self.inlines(node, out),
            NodeValue::Paragraph => {
                let name = label("Paragraph", &plain_text(node));
                let target = self.target(node, TargetKind::Paragraph, "p", None, &name);
                put!(out, "<p{target}>");
                self.inlines(node, out);
                out.push_str("</p>");
            }
            NodeValue::Heading(heading) => self.heading(node, heading.level, out),
            NodeValue::ThematicBreak(_) => out.push_str("<hr>"),
            NodeValue::Table(_) => {
                if !blocks::derived_table(self, node, out) {
                    self.table(node, out);
                }
            }
            NodeValue::Alert(alert) => {
                let kind = match alert.alert_type {
                    AlertType::Tip => "tip",
                    AlertType::Important => "important",
                    AlertType::Warning => "warning",
                    AlertType::Caution => "caution",
                    _ => "note",
                };
                let title = alert.title.as_deref().filter(|t| !t.is_empty());
                let name = label(kind, title.unwrap_or_default());
                let target = self.target(node, TargetKind::Callout, "callout", None, &name);
                put!(out, "<hex-callout kind=\"{kind}\"{target}");
                if let Some(title) = title {
                    put!(out, " title=\"{}\"", esc(title));
                }
                out.push('>');
                self.children(node, out);
                out.push_str("</hex-callout>");
            }
            _ => self.children(node, out),
        }
    }

    pub(super) fn children(&mut self, node: Node<'_>, out: &mut String) {
        for child in node.children() {
            self.block(child, out);
        }
    }

    /// Byte range of the source lines `lines`, 1-based and inclusive.
    fn span_of(&self, lines: (usize, usize)) -> (usize, usize) {
        let start = self
            .starts
            .get(lines.0.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let end = self
            .starts
            .get(lines.1)
            .map_or(self.source_len, |next| next.saturating_sub(1));
        (start, end.max(start))
    }

    /// The next 1-based ordinal of `prefix` under the current base.
    fn ordinal(&mut self, prefix: &'static str) -> usize {
        let count = self.counts.entry((self.base.clone(), prefix)).or_insert(0);
        *count += 1;
        *count
    }

    /// The `data-c` attribute of the element `node` writes. A block's root is
    /// its own key; deeper, an element with no `id` is `<prefix><n>` under the
    /// base. Empty when the key is no valid target (a repeated id, 160+ characters).
    pub(super) fn target(
        &mut self,
        node: Node<'_>,
        kind: TargetKind,
        prefix: &'static str,
        id: Option<&str>,
        name: &str,
    ) -> String {
        self.target_over(lines_of(node), kind, prefix, id, name)
    }

    fn target_over(
        &mut self,
        lines: (usize, usize),
        kind: TargetKind,
        prefix: &'static str,
        id: Option<&str>,
        name: &str,
    ) -> String {
        let path = if id.is_some() || self.depth <= 1 {
            String::new()
        } else {
            format!("{prefix}{}", self.ordinal(prefix))
        };
        self.target_at(lines, kind, id, &path, name)
    }

    /// A target at an explicit `path` under the current base.
    pub(super) fn target_at(
        &mut self,
        lines: (usize, usize),
        kind: TargetKind,
        id: Option<&str>,
        path: &str,
        name: &str,
    ) -> String {
        let base = self.base.clone();
        let spec = Spec {
            base: &base,
            id,
            path,
            kind,
            label: name,
            lines: Some(lines),
            span: Some(self.span_of(lines)),
        };
        self.targets.target(&spec).unwrap_or_default()
    }

    fn wrap_inline(&mut self, node: Node<'_>, tag: &str, out: &mut String) {
        put!(out, "<{tag}>");
        self.inlines(node, out);
        put!(out, "</{tag}>");
    }

    pub(super) fn source_line(&self, line: u32) -> String {
        let at = usize::try_from(line).unwrap_or(0).saturating_sub(1);
        self.lines
            .get(at)
            .copied()
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    pub(super) fn claim(&mut self, id: String) -> String {
        self.targets.claim(id)
    }

    fn heading(&mut self, node: Node<'_>, level: u8, out: &mut String) {
        let mut inner = String::new();
        self.inlines(node, &mut inner);
        let plain = plain_text(node);
        let explicit = directive::heading_id(&plain)
            .filter(|id| !id.starts_with("hx-"))
            .map(str::to_owned);
        let text = match plain
            .rfind("{#")
            .filter(|_| directive::heading_id(&plain).is_some())
        {
            Some(cut) => plain.get(..cut).unwrap_or(&plain).trim_end().to_owned(),
            None => plain.clone(),
        };
        if let Some(id) = &explicit {
            let suffix = format!("{{#{id}}}");
            if let Some(stripped) = inner.trim_end().strip_suffix(suffix.as_str()) {
                inner = stripped.trim_end().to_owned();
            }
        }
        let base = explicit
            .or_else(|| ids::heading_kind_id(&text))
            .unwrap_or_else(|| ids::slug(&text));
        let id = self.claim(base);
        if level == 2 {
            self.section = ids::slug(&text);
            self.dod = 0;
        }
        if self.depth == 1 {
            self.anchor = Some(id.clone());
        }
        let target = self.target(
            node,
            TargetKind::Section,
            "",
            Some(&id),
            &label("Section", &text),
        );
        put!(out, "<h{level} id=\"{id}\"{target}>{inner}</h{level}>");
        self.headings.push(Heading { level, id, text });
    }

    fn item(&mut self, node: Node<'_>, out: &mut String) {
        let task = if let NodeValue::TaskItem(item) = &node.data().value {
            Some(item.symbol.is_some())
        } else {
            None
        };
        let id = self.item_id(node, task.is_some()).map(|id| self.claim(id));
        let name = label("Item", &plain_text(node));
        let kind = if id.as_deref().is_some_and(|id| id.starts_with("step-")) {
            TargetKind::Step
        } else {
            TargetKind::Item
        };
        let target = self.target(node, kind, "li", id.as_deref(), &name);
        out.push_str("<li");
        if let Some(id) = &id {
            put!(out, " id=\"{id}\"");
        }
        put!(out, "{target}>");
        if let Some(checked) = task {
            let (label, mark) = if checked {
                ("done", " checked")
            } else {
                ("not done", "")
            };
            put!(
                out,
                "<input type=\"checkbox\" disabled{mark} aria-label=\"{label}\"> "
            );
            // The space after the box is page text.
            self.texts.push(" ".to_owned());
        }
        let outer = id.map(|id| std::mem::replace(&mut self.base, id));
        self.children(node, out);
        if let Some(outer) = outer {
            self.base = outer;
        }
        out.push_str("</li>");
    }

    /// The id of a list item: a step, a goal criterion or a discussion item.
    fn item_id(&mut self, node: Node<'_>, task: bool) -> Option<String> {
        let paragraph = node
            .first_child()
            .filter(|c| matches!(c.data().value, NodeValue::Paragraph));
        let strong = paragraph
            .and_then(first_child)
            .filter(|c| matches!(c.data().value, NodeValue::Strong(_)));
        if let Some(id) = strong.and_then(|s| ids::step_id(&plain_text(s))) {
            return Some(id);
        }
        if task && self.section == "definition-of-done" {
            self.dod += 1;
            return Some(format!("dod-{}", self.dod));
        }
        if self.discussion && !task && !self.section.is_empty() {
            return paragraph.map(|p| ids::item_id(&self.section, &plain_text(p)));
        }
        None
    }

    fn table(&mut self, node: Node<'_>, out: &mut String) {
        let pipelines = node
            .first_child()
            .and_then(first_child)
            .map(|cell| plain_text(cell).trim().to_ascii_lowercase())
            .is_some_and(|head| head == "pipeline" || head == "wp");
        let target = self.target(node, TargetKind::Table, "t", None, "Table");
        put!(out, "<table{target}>");
        let mut body = false;
        for row in node.children() {
            let header = matches!(&row.data().value, NodeValue::TableRow(r) if r.header);
            let cell_tag = if header { "th" } else { "td" };
            let scope = if header { " scope=\"col\"" } else { "" };
            if header {
                out.push_str("<thead>");
            } else if !body {
                out.push_str("<tbody>");
                body = true;
            }
            out.push_str("<tr");
            let first = row.first_child().map_or_default(plain_text);
            let id = pipelines
                .then_some(())
                .filter(|()| !header)
                .and_then(|()| ids::pipeline_id(&first))
                .map(|id| self.claim(id));
            if let Some(id) = &id {
                put!(out, " id=\"{id}\"");
            }
            // No cell is a target: the size budget on a real plan spends `data-c` on
            // cells first and keeps the row as the smallest table target. The
            // header row takes an ordinal but is no target.
            let row_path = format!("tr{}", self.ordinal("tr"));
            let own = if header {
                String::new()
            } else {
                let path = if id.is_some() { "" } else { &row_path };
                let name = label("Row", &first);
                self.target_at(lines_of(row), TargetKind::Row, id.as_deref(), path, &name)
            };
            put!(out, "{own}>");
            let outer = id
                .as_ref()
                .map(|id| std::mem::replace(&mut self.base, id.clone()));
            for cell in row.children() {
                put!(out, "<{cell_tag}{scope}>");
                self.inlines(cell, out);
                put!(out, "</{cell_tag}>");
            }
            if let Some(outer) = outer {
                self.base = outer;
            }
            out.push_str("</tr>");
            if header {
                out.push_str("</thead>");
            }
        }
        if !body {
            out.push_str("<tbody>");
        }
        out.push_str("</tbody></table>");
    }

    pub(super) fn inlines(&mut self, node: Node<'_>, out: &mut String) {
        for child in node.children() {
            self.inline(child, out);
        }
    }

    fn inline(&mut self, node: Node<'_>, out: &mut String) {
        if self.depth >= MAX_DEPTH {
            push_esc(out, &plain_text(node));
            return;
        }
        self.depth += 1;
        match &node.data().value {
            NodeValue::Text(text) => {
                self.texts.push(text.to_string());
                push_marked(out, text);
            }
            // The page's text has these too, so the projection must.
            NodeValue::SoftBreak => {
                self.texts.push("\n".to_owned());
                out.push('\n');
            }
            NodeValue::LineBreak => {
                self.texts.push("\n".to_owned());
                out.push_str("<br>");
            }
            NodeValue::Code(code) => {
                self.texts.push(code.literal.clone());
                out.push_str("<code>");
                push_esc(out, &code.literal);
                out.push_str("</code>");
            }
            NodeValue::HtmlInline(html) => {
                self.texts.push(html.clone());
                push_esc(out, html);
            }
            NodeValue::Emph(_) => self.wrap_inline(node, "em", out),
            NodeValue::Strong(_) => self.wrap_inline(node, "strong", out),
            NodeValue::Strikethrough(_) => self.wrap_inline(node, "del", out),
            NodeValue::Link(link) => self.link(node, link, out),
            NodeValue::Image(link) => self.image(node, link, out),
            _ => self.inlines(node, out),
        }
        self.depth -= 1;
    }

    fn link(&mut self, node: Node<'_>, link: &NodeLink, out: &mut String) {
        let title = if link.title.is_empty() {
            String::new()
        } else {
            format!(" title=\"{}\"", esc(&link.title))
        };
        match links::classify(&link.url, &self.ctx.record, false) {
            Target::Plain => self.inlines(node, out),
            Target::Local(href) => {
                put!(out, "<a href=\"{}\"{title}>", esc(&href));
                self.inlines(node, out);
                out.push_str("</a>");
            }
            Target::External { href, host } => {
                put!(
                    out,
                    "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\"{title}>",
                    esc(&href)
                );
                self.inlines(node, out);
                // The space is page text; the host chip is the server's own, so the projection skips it.
                self.texts.push(" ".to_owned());
                put!(
                    out,
                    "</a> <span class=\"host\" data-proj=\"skip\">{}</span>",
                    esc(&host)
                );
            }
        }
    }

    /// A local image stays an image; a remote one becomes a link (no fetch from the page).
    fn image(&mut self, node: Node<'_>, link: &NodeLink, out: &mut String) {
        let alt = plain_text(node);
        match links::classify(&link.url, &self.ctx.record, true) {
            Target::Plain => {
                self.texts.push(alt.clone());
                push_esc(out, &alt);
            }
            Target::Local(src) => {
                let name = label("Image", &alt);
                let target = self.target(node, TargetKind::Image, "img", None, &name);
                put!(
                    out,
                    "<img src=\"{}\" alt=\"{}\"{target}",
                    esc(&src),
                    esc(&alt)
                );
                if !link.title.is_empty() {
                    put!(out, " title=\"{}\"", esc(&link.title));
                }
                out.push('>');
            }
            Target::External { href, host } => {
                let shown = if alt.is_empty() {
                    "image"
                } else {
                    alt.as_str()
                };
                self.texts.push(shown.to_owned());
                self.texts.push(" ".to_owned());
                put!(
                    out,
                    "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a> \
                     <span class=\"host\" data-proj=\"skip\">{}</span>",
                    esc(&href),
                    esc(shown),
                    esc(&host)
                );
            }
        }
    }

    /// The element of an embedded `relations` or `records` directive: the host
    /// of its rows.
    fn embed_host(
        &mut self,
        node: Node<'_>,
        def: &Directive,
        pairs: &[(String, String)],
        id: Option<&str>,
        out: &mut String,
    ) {
        let (kind, name) = if def.name == "relations" {
            (TargetKind::Relations, "Relations")
        } else {
            (TargetKind::Table, "Records")
        };
        let own = id.map_or_else(|| self.claim(def.name.clone()), str::to_owned);
        let target = self.target(node, kind, "embed", Some(&own), name);
        let attrs = element_attrs(def, pairs, &["id"]);
        put!(
            out,
            "<{el} id=\"{}\"{attrs}{target} data-embed=\"{}\"></{el}>",
            esc(&own),
            def.name,
            el = def.element,
        );
    }

    /// A directive that failed or is unknown: its errors replace it, its children stay.
    fn unresolved(
        &mut self,
        node: Node<'_>,
        found: &Found,
        errors: &[&Finding],
        warnings: &[&Finding],
        out: &mut String,
    ) {
        let source = self.source_line(found.line);
        for finding in errors {
            error_html(out, found.line, &source, &finding.message);
        }
        for finding in warnings {
            note_html(out, &finding.message);
        }
        if matches!(node.data().value, NodeValue::BlockDirective(_)) {
            self.children(node, out);
        }
    }

    /// One directive: its element, or `hex-error` for each finding on it.
    fn directive(&mut self, node: Node<'_>, found: &Found, out: &mut String) {
        let findings = self.findings;
        // An error replaces the element; a warning is a note beside it.
        let (warnings, errors): (Vec<&Finding>, Vec<&Finding>) = findings
            .iter()
            .filter(|f| f.line == found.line && f.directive == found.name && !is_diagram(f))
            .partition(|f| f.severity == Severity::Warning);
        let def = self
            .manifest
            .and_then(|m| m.directives.iter().find(|d| d.name == found.name));
        let (true, Some(def), Ok(attrs)) = (errors.is_empty(), def, &found.attrs) else {
            self.unresolved(node, found, &errors, &warnings, out);
            return;
        };
        let pairs = attrs.pairs.as_slice();
        let id = value_of(pairs, "id").map(|id| format!("x-{id}"));
        if let Some(id) = &id {
            self.targets.reserve(id);
            if self.depth == 1 {
                self.anchor = Some(id.clone());
            }
        }
        let outer = id
            .as_ref()
            .map(|id| std::mem::replace(&mut self.base, id.clone()));
        match def.name.as_str() {
            "button" => {
                let class = match value_of(pairs, "tone") {
                    Some("primary") => "btn btn-p",
                    Some("danger") => "btn btn-d",
                    _ => "btn",
                };
                let label = value_of(pairs, "label").unwrap_or_default();
                put!(
                    out,
                    "<{el}{attrs}><button type=\"button\" class=\"{class}\" data-act=\"press\">{}\
                     </button></{el}>",
                    esc(label),
                    el = def.element,
                    attrs = element_attrs(def, pairs, &["label"]),
                );
            }
            "pill" => {
                let data_s = value_of(pairs, "state")
                    .map_or_else(String::new, |state| format!(" data-s=\"{}\"", esc(state)));
                let label = value_of(pairs, "label").unwrap_or_default();
                put!(
                    out,
                    "<{el}{attrs}{data_s}>{}</{el}>",
                    esc(label),
                    el = def.element,
                    attrs = element_attrs(def, pairs, &["label"]),
                );
            }
            "choice" => self.choice(node, def, pairs, id.as_deref(), out),
            "option" => self.option(node, def, pairs, id.as_deref(), out),
            "diagram" => self.diagram_directive(node, found, def, pairs, id.as_deref(), out),
            "callout" => {
                let name = label("Callout", value_of(pairs, "title").unwrap_or_default());
                let target =
                    self.target(node, TargetKind::Callout, "callout", id.as_deref(), &name);
                self.element_marked(node, def, pairs, &target, out);
            }
            "decision" => {
                let name = label("Decision", value_of(pairs, "ref").unwrap_or_default());
                let target =
                    self.target(node, TargetKind::Decision, "decision", id.as_deref(), &name);
                decision::render(self.ctx.root.as_deref(), def, pairs, &target, out);
            }
            // The page resolves these from the plan, record and relation models.
            "dag" => embed(def, pairs, "", out),
            // The page fills the rows in; the host is their parent target, so it always has an id.
            "relations" | "records" => self.embed_host(node, def, pairs, id.as_deref(), out),
            "step" => {
                let reference = value_of(pairs, "ref").unwrap_or_default();
                let shell = format!("<h4><span class=\"id\">{}</span></h4>", esc(reference));
                embed(def, pairs, &shell, out);
            }
            "tabs" | "formats" | "compare" | "matrix" => {
                if !blocks::part(self, node, def, pairs, out) {
                    self.element(node, def, pairs, out);
                }
            }
            "interface-change" | "example" | "evidence" | "not-verified" => {
                if !review::part(self, node, def, pairs, out) {
                    self.element(node, def, pairs, out);
                }
            }
            _ => self.element(node, def, pairs, out),
        }
        if let Some(outer) = outer {
            self.base = outer;
        }
        for finding in warnings {
            note_html(out, &finding.message);
        }
    }

    /// The directive's element with its attributes around the walked children.
    fn element(
        &mut self,
        node: Node<'_>,
        def: &Directive,
        pairs: &[(String, String)],
        out: &mut String,
    ) {
        self.element_marked(node, def, pairs, "", out);
    }

    /// [`Self::element`] with `extra` (a `data-c`) after the attributes.
    fn element_marked(
        &mut self,
        node: Node<'_>,
        def: &Directive,
        pairs: &[(String, String)],
        extra: &str,
        out: &mut String,
    ) {
        put!(
            out,
            "<{}{}{extra}>",
            def.element,
            element_attrs(def, pairs, &[])
        );
        self.children(node, out);
        put!(out, "</{}>", def.element);
    }

    fn diagram_directive(
        &mut self,
        node: Node<'_>,
        found: &Found,
        def: &Directive,
        pairs: &[(String, String)],
        id: Option<&str>,
        out: &mut String,
    ) {
        // The body is the raw source: markdown would eat `[label]` and `-->`.
        let last = node.data().sourcepos.end.line;
        let closes = self
            .lines
            .get(last.saturating_sub(1))
            .is_some_and(|line| line.trim_start().starts_with(":::"));
        let to = if closes { last.saturating_sub(1) } else { last };
        let from = usize::try_from(found.line).unwrap_or(0);
        let source = self.lines.get(from..to).unwrap_or_default().join("\n");
        let attrs = element_attrs(def, pairs, &[]);
        let request = Request {
            source: &source,
            attrs: &attrs,
            caption: value_of(pairs, "caption"),
            takeaway: None,
            own: id,
            line: found.line,
        };
        let from = (self.texts.len(), out.len());
        self.has_diagram |= render_block(self, &request, out);
        self.project_from(from, out);
    }
}

impl Page for Walk<'_> {
    fn base(&self) -> String {
        self.anchor.clone().unwrap_or_else(|| "diagram".to_owned())
    }

    fn claim(&mut self, id: String) -> String {
        self.targets.claim(id)
    }

    fn target(&mut self, own: Option<&str>, caption: &str) -> String {
        let name = label("Diagram", caption);
        self.target_over(self.at, TargetKind::Diagram, "diagram", own, &name)
    }

    fn drawn(&mut self) -> usize {
        self.drawn += 1;
        self.drawn
    }

    fn source_view(&mut self, view: &SourceView<'_>, out: &mut String) {
        self.source_figure(view, out);
    }

    fn href(&self, link: &DiagramLink, outline: &Outline) -> Option<String> {
        let has_anchor = |anchor: &str| {
            let found = self.headings.iter().any(|h| h.id == anchor) || self.known.contains(anchor);
            if !found {
                self.missed.borrow_mut().insert(anchor.to_owned());
            }
            found
        };
        check_link(link, outline, &self.ctx.record, has_anchor)
            .is_none()
            .then_some(())?;
        match links::classify(&link.target, &self.ctx.record, false) {
            Target::Local(href) => Some(href),
            Target::External { .. } | Target::Plain => None,
        }
    }
}

/// A part the page fills in from a model: the element with its attributes,
/// `data-embed` naming the directive, and `shell` as what shows when nothing
/// resolves it. Record text cannot write the marker, so only this arm makes one.
fn embed(def: &Directive, pairs: &[(String, String)], shell: &str, out: &mut String) {
    put!(
        out,
        "<{el}{attrs} data-embed=\"{}\">{shell}</{el}>",
        def.name,
        el = def.element,
        attrs = element_attrs(def, pairs, &[]),
    );
}

fn first_child(node: Node<'_>) -> Option<Node<'_>> {
    node.first_child()
}

fn parent(node: Node<'_>) -> Option<Node<'_>> {
    node.parent()
}

/// True when `node` is a paragraph directly inside a tight list item.
fn tight(node: Node<'_>) -> bool {
    node.parent()
        .and_then(parent)
        .is_some_and(|list| matches!(&list.data().value, NodeValue::List(l) if l.tight))
}

/// The attributes of `def`'s element from `pairs`: `#id` as `x-<id>`, a true
/// bool bare, a false one omitted, `skip` left out for content to carry.
pub(super) fn element_attrs(def: &Directive, pairs: &[(String, String)], skip: &[&str]) -> String {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for (key, value) in pairs {
        let Some(attr) = def.attrs.iter().find(|a| a.name == *key) else {
            continue;
        };
        if skip.contains(&key.as_str()) || !seen.insert(key.as_str()) {
            continue;
        }
        if key == "id" {
            put!(out, " id=\"x-{}\"", esc(value));
        } else if attr.ty == AttrType::Bool {
            if value == "true" {
                put!(out, " {key}");
            }
        } else {
            put!(out, " {key}=\"{}\"", esc(value));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use comrak::{Arena, parse_document};

    use super::*;
    use crate::console::model::{FindingClass, Severity};

    const SOURCE: &str = ":::callout{kind=note title=t}\nbody\n:::\n";

    fn html_of(source: &str, findings: &[Finding]) -> String {
        let arena = Arena::new();
        let root = parse_document(&arena, source, &directive::options());
        let ctx = RenderCtx::new("docs/a.md");
        let deadline = Instant::now() + Duration::from_secs(5);
        let walked = walk(root, source, &ctx, findings, deadline).expect("within the budget");
        walked
            .blocks
            .iter()
            .map(|block| block.html.as_str())
            .collect()
    }

    fn finding(severity: Severity) -> Finding {
        Finding {
            severity,
            ..Finding::new(1, "callout", FindingClass::BadType, "Look here.".into())
        }
    }

    #[test]
    fn status_marks_get_a_class_but_code_keeps_them_plain() {
        let html = html_of("done \u{2713} bad \u{2717} <b> `\u{2713}`\n", &[]);
        assert!(
            html.contains("<span class=\"mk mk-ok\">\u{2713}</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"mk mk-fail\">\u{2717}</span>"),
            "{html}"
        );
        assert!(html.contains("<code>\u{2713}</code>"), "{html}");
    }

    #[test]
    fn block_text_holds_the_task_box_space_and_the_line_breaks_the_page_shows() {
        let source =
            "- [ ] first\n  second\n\nhard  \nbreak\n\nsee [a](https://example.com/x) end\n";
        let arena = Arena::new();
        let root = parse_document(&arena, source, &directive::options());
        let ctx = RenderCtx::new("docs/a.md");
        let deadline = Instant::now() + Duration::from_secs(5);
        let walked = walk(root, source, &ctx, &[], deadline).expect("within the budget");
        let texts: Vec<String> = walked
            .blocks
            .iter()
            .map(|b| b.text_nodes.concat())
            .collect();
        assert_eq!(texts, [" first\nsecond", "hard\nbreak", "see a  end"]);
    }

    /// The walks `source` took.
    fn passes_of(source: &str) -> u32 {
        let arena = Arena::new();
        let root = parse_document(&arena, source, &directive::options());
        let ctx = RenderCtx::new("docs/a.md");
        let deadline = Instant::now() + Duration::from_secs(5);
        walk_passes(root, source, &ctx, &[], deadline)
            .expect("within the budget")
            .1
    }

    /// A diagram link to an anchor that no heading holds does not earn a second walk;
    /// one to a later heading does.
    #[test]
    fn a_second_walk_only_for_an_anchor_that_exists() {
        let body =
            "```mermaid\nflowchart TD\n  Q[Ready?] --> A\n  %% link Q #{}\n```\n\n## Later\n";
        assert_eq!(passes_of(&body.replace("{}", "missing")), 1);
        assert_eq!(passes_of(&body.replace("{}", "later")), 2);
    }

    #[test]
    fn a_warning_is_a_note_in_place_and_keeps_the_content() {
        let html = html_of(SOURCE, &[finding(Severity::Warning)]);
        assert!(!html.contains("hex-error"), "{html}");
        assert!(html.contains("body"), "the content is kept: {html}");
        assert!(
            html.contains("<hex-callout kind=\"note\"") && html.contains("Look here."),
            "{html}"
        );
    }

    #[test]
    fn an_error_is_a_hex_error_and_drops_the_element() {
        let html = html_of(SOURCE, &[finding(Severity::Error)]);
        assert!(html.contains("<hex-error"), "{html}");
        assert!(html.contains("Look here."), "{html}");
    }
}
