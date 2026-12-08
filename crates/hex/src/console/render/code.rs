//! The code part of the walker: a fenced block as `figure.code` with a
//! caption, a scroller of numbered lines and a fold, the line notes bound to
//! it, and a `mermaid` fence as a diagram.
//!
//! Every added element sits under `data-proj="skip"` or holds no text, so the
//! projection of a fence stays its literal text.

use std::collections::BTreeMap;

use comrak::nodes::{Node, NodeValue};

use super::super::diagram::{Request, SourceView, render_block};
use super::choice::projected;
use super::directive;
use super::highlight::{self, Outcome, Plain};
use super::ids::{self, Spec, TargetKind};
use super::langs::{self, Line, Piece};
use super::rules::Level;
use super::rules::code as lint;
use super::walk::{Walk, esc, put, value_of};

/// Lines shown before the rest folds, unless the fence says `fold`.
const FOLD: usize = 30;

/// The fences met so far, for the ids of the line notes that follow them.
#[derive(Default)]
pub(super) struct CodeState {
    count: usize,
    fences: BTreeMap<usize, Bound>,
    /// True while a `formats` fence draws its panels: each panel re-reads the one fence, whose id the host element owns.
    pub(super) panel: bool,
}

/// A rendered fence, keyed by its opening source line.
struct Bound {
    id: String,
    lines: usize,
}

/// How a fence is drawn, apart from its settings and lines.
struct Shape {
    lang: String,
    /// The target attributes of the fence's outermost element.
    target: String,
    /// `Some(levels open)` for a `tree` that is drawn nested.
    tree: Option<usize>,
    raw: String,
    /// Error findings as `(rule slug, message)`, drawn inline.
    faults: Vec<(String, String)>,
}

/// What each line of one fence needs from the fence.
struct Layout {
    id: String,
    opener: usize,
    set: Settings,
    notes: Vec<(usize, usize)>,
}

/// A class-name-safe language word from a code fence's info string.
fn language(info: &str) -> String {
    // `{attrs}` open the settings, so a fence with no language word has none.
    info.trim()
        .split(|c: char| c.is_whitespace() || c == '{')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#' | '.'))
        .collect()
}

/// The 1-based lines `(first, last)` a span of a code block's text covers.
/// `start` and `end` are UTF-16 offsets into `text`, the block's projection.
#[must_use]
pub fn lines_of_span(text: &str, start: u32, end: u32) -> Option<(u32, u32)> {
    let mut units = 0_u32;
    let (mut line, mut first, mut last) = (1_u32, None, None);
    for c in text.chars() {
        let width = u32::try_from(c.len_utf16()).unwrap_or(1);
        if units == start {
            first = Some(line);
        }
        if end > start && units.saturating_add(width) == end {
            last = Some(line);
        }
        if c == '\n' {
            line += 1;
        }
        units = units.saturating_add(width);
    }
    if units == start {
        first = Some(line);
    }
    if end == start || units == end && last.is_none() {
        last = first;
    }
    let (first, last) = (first?, last.or(first)?);
    (start <= end && end <= units).then_some((first, last))
}

/// What a fence's attributes say, with their defaults.
struct Settings {
    title: String,
    start: usize,
    fold: usize,
    copy: bool,
    hl: Vec<(usize, usize)>,
    id: Option<String>,
}

fn settings(pairs: &[(String, String)]) -> Settings {
    let number = |key: &str, default: usize| {
        value_of(pairs, key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    Settings {
        title: value_of(pairs, "title").unwrap_or_default().to_owned(),
        start: number("start", 1).max(1),
        fold: number("fold", FOLD),
        copy: value_of(pairs, "copy") != Some("false"),
        hl: value_of(pairs, "hl")
            .and_then(|v| lint::hl_ranges(v).ok())
            .unwrap_or_default(),
        id: authored_id(pairs),
    }
}

/// The ids of an element's `id` grammar: a lowercase letter, then lowercase
/// letters, digits and `-`, at most 64 characters.
fn id_grammar(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && id.len() <= 64
}

/// `x-<id>` for the `id` of `pairs`, or `None` when it is absent or outside
/// the id grammar: a refused id never reaches an `id` or `href` attribute.
pub(super) fn authored_id(pairs: &[(String, String)]) -> Option<String> {
    value_of(pairs, "id")
        .filter(|id| id_grammar(id))
        .map(|id| format!("x-{id}"))
}

/// What the highlighter's answer shows: one HTML string per line, and the chip, if any.
fn lines_html(outcome: Outcome, lines: &[&str], lang: &str) -> (Vec<String>, Option<String>) {
    let plain = || lines.iter().map(|line| esc(line)).collect();
    match outcome {
        Outcome::Lines(html) if html.len() == lines.len() => (html, None),
        Outcome::Lines(_) => (plain(), None),
        Outcome::Plain(Plain::NoGrammar) => {
            (plain(), Some(format!("Plain text: no grammar for {lang}")))
        }
        Outcome::Plain(reason) => (plain(), reason.chip().map(str::to_owned)),
    }
}

/// An inline `hex-error`: the source and one sentence, kept out of the projection.
fn fault_html(out: &mut String, line: usize, source: &str, slug: &str, message: &str) {
    put!(
        out,
        "<hex-error data-line=\"{line}\" data-rule=\"{slug}\"{} data-proj=\"skip\"><code>{}</code><p>{}</p></hex-error>",
        ids::SKIP,
        esc(source),
        esc(message)
    );
}

/// What the caption shows besides the settings.
struct Head<'a> {
    id: &'a str,
    src: &'a str,
    lang: &'a str,
    /// `request` or `response` of an `http` fence, else empty.
    label: &'a str,
    count: usize,
    chips: &'a [String],
    caution: bool,
}

/// The caption: title, language, line count, chip and the two buttons.
fn caption(out: &mut String, set: &Settings, head: &Head<'_>) {
    let noun = if head.count == 1 { "line" } else { "lines" };
    out.push_str("<figcaption data-proj=\"skip\">");
    if !set.title.is_empty() {
        put!(out, "<span class=\"title\">{}</span> ", esc(&set.title));
    }
    if !head.lang.is_empty() {
        put!(out, "<span class=\"lang\">{}</span> ", esc(head.lang));
    }
    if !head.label.is_empty() {
        put!(out, "<span class=\"part\">{}</span> ", esc(head.label));
    }
    put!(out, "<span class=\"count\">{} {noun}</span>", head.count);
    for chip in head.chips {
        put!(out, " {chip}");
    }
    if head.caution {
        out.push_str(" <span class=\"err\">Error</span>");
    }
    if set.copy {
        put!(
            out,
            " <button type=\"button\" class=\"btn\" data-act=\"copy\" data-copy=\"{}\">Copy</button>",
            esc(head.src)
        );
    }
    put!(
        out,
        " <button type=\"button\" class=\"btn\" data-act=\"comment.code\" data-key=\"{}\">Comment on this code</button>",
        esc(head.id)
    );
    out.push_str("</figcaption>");
}

/// The lines of the fence as HTML, and the chip when it renders as plain text.
fn highlighted(lang: &str, literal: &str, lines: &[&str]) -> (Vec<String>, Option<String>) {
    let outcome = if lang.is_empty()
        || lint::own_language(lang)
        || lint::plain_language(lang)
        || lines.is_empty()
    {
        Outcome::Plain(Plain::Cold)
    } else if highlight::knows_language(lang) {
        highlight::current().highlight(lang, literal)
    } else {
        Outcome::Plain(Plain::NoGrammar)
    };
    lines_html(outcome, lines, lang)
}

impl Walk<'_> {
    /// The fence `node`: a diagram for `mermaid`, else `figure.code`.
    pub(super) fn code_block(
        &mut self,
        node: Node<'_>,
        info: &str,
        literal: &str,
        out: &mut String,
    ) {
        let lang = language(info);
        if lang == "mermaid" {
            let opener = node.data().sourcepos.start.line;
            let line_text = self.source_line(u32::try_from(opener).unwrap_or(u32::MAX));
            let raw = directive::fence_info(&line_text).unwrap_or_default();
            let pairs = directive::parse_info(raw).map_or_else(|_| Vec::new(), |(_, a)| a.pairs);
            // `render=false` is source only: the ordinary code block, no pill.
            if value_of(&pairs, "render") != Some("false") {
                // The id-less fallback shares the ordinary fence's `code-<k>` counter.
                self.code.count += 1;
                let authored = authored_id(&pairs);
                let wanted = authored
                    .clone()
                    .unwrap_or_else(|| format!("x-code-{}", self.code.count));
                let own = self.targets.claim(wanted);
                if authored.is_some() && self.depth == 1 {
                    self.anchor = Some(own.clone());
                }
                let request = Request {
                    source: literal,
                    attrs: "",
                    caption: value_of(&pairs, "title"),
                    takeaway: value_of(&pairs, "desc"),
                    own: Some(&own),
                    line: u32::try_from(opener).unwrap_or(u32::MAX),
                };
                let from = (self.texts.len(), out.len());
                self.has_diagram |= render_block(self, &request, out);
                self.project_from(from, out);
                return;
            }
        }
        self.figure(node, &lang, literal, out);
    }

    /// The source of a diagram that is not drawn: a `figure.code` of the
    /// `mermaid` language under the id the block claimed for it.
    pub(super) fn source_figure(&mut self, view: &SourceView<'_>, out: &mut String) {
        let lines = langs::split(view.text);
        let json = |body: &[&str]| highlighted("json", &body.join("\n"), body).0;
        let mut pieces =
            langs::render("mermaid", view.text, &[], &json).map_or_else(Vec::new, |own| own.pieces);
        let row = view
            .error
            .and_then(|n| usize::try_from(n).ok()?.checked_sub(1))
            .and_then(|n| pieces.first_mut()?.lines.get_mut(n));
        if let Some(row) = row {
            row.class = "err";
        }
        let opener = usize::try_from(view.opener).unwrap_or(usize::MAX);
        let span = (opener, opener.saturating_add(lines.len()));
        let target = self.target_of(view.id, TargetKind::Code, "Diagram source", span);
        let layout = Layout {
            id: view.id.to_owned(),
            opener,
            set: settings(&[]),
            notes: Vec::new(),
        };
        let shape = Shape {
            lang: "mermaid".to_owned(),
            target,
            tree: None,
            raw: String::new(),
            faults: Vec::new(),
        };
        self.emit(out, &layout, &shape, &pieces, view.text);
    }

    /// A diagram block's text is what the browser projects from the markup
    /// written since `from` (text nodes, markup length): the chrome under
    /// `data-proj="skip"` is no text of the block, and a line of its source
    /// view is a selection like any code line.
    pub(super) fn project_from(&mut self, from: (usize, usize), out: &str) {
        let (texts_from, html_from) = from;
        self.texts.truncate(texts_from);
        self.texts
            .push(projected(out.get(html_from..).unwrap_or_default()));
    }

    fn figure(&mut self, node: Node<'_>, lang: &str, literal: &str, out: &mut String) {
        let sourcepos = node.data().sourcepos;
        let opener = sourcepos.start.line;
        let fenced = matches!(&node.data().value, NodeValue::CodeBlock(cb) if cb.fenced);
        let line_text = self.source_line(u32::try_from(opener).unwrap_or(u32::MAX));
        let raw = if fenced {
            directive::fence_info(&line_text).unwrap_or_default()
        } else {
            ""
        };
        let pairs = directive::parse_info(raw).map_or_else(|_| Vec::new(), |(_, a)| a.pairs);
        let mut set = settings(&pairs);
        let lines = langs::split(literal);
        // A tree with bad indentation keeps its source as an ordinary fence.
        let tree = lang == "tree" && lint::tree_indent_fault(literal).is_none();
        let json = |body: &[&str]| highlighted("json", &body.join("\n"), body).0;
        let own = langs::render(lang, literal, &pairs, &json);
        if let Some(fold) = own.as_ref().and_then(|own| own.fold)
            && value_of(&pairs, "fold").is_none()
        {
            set.fold = fold;
        }

        self.code.count += 1;
        let id = match &set.id {
            Some(id) if self.code.panel => self.targets.claim(format!("{id}-code")),
            // A second fence with one authored id gets a suffixed id, never a repeated one.
            Some(id) => self.targets.claim(id.clone()),
            None => self.targets.claim(format!("code-{}", self.code.count)),
        };
        if set.id.is_some() && !self.code.panel && self.depth == 1 {
            self.anchor = Some(id.clone());
        }
        self.code.fences.insert(
            opener,
            Bound {
                id: id.clone(),
                lines: lines.len(),
            },
        );
        let name = if set.title.is_empty() {
            format!("Code ({})", if lang.is_empty() { "text" } else { lang })
        } else {
            ids::quoted(&set.title)
        };
        let kind = if tree {
            TargetKind::Tree
        } else {
            TargetKind::Code
        };
        let target = self.target_of(&id, kind, &name, (opener, sourcepos.end.line));
        let pieces = own.map_or_else(
            || {
                let (html, chip) = highlighted(lang, literal, &lines);
                vec![Piece {
                    label: "",
                    lines: html.into_iter().map(Line::plain).collect(),
                    caution: false,
                    chips: chip
                        .map(|text| langs::chip("info", &text))
                        .into_iter()
                        .collect(),
                }]
            },
            |own| own.pieces,
        );
        let faults = lint::fence_faults(raw, literal)
            .into_iter()
            .filter(|(rule, _)| rule.level == Level::Error)
            .map(|(rule, message)| (rule.slug.to_owned(), message))
            .collect();
        let open = value_of(&pairs, "open")
            .and_then(|v| v.parse().ok())
            .unwrap_or(2);
        let shape = Shape {
            lang: lang.to_owned(),
            target,
            tree: tree.then_some(open),
            raw: raw.to_owned(),
            faults,
        };
        let layout = Layout {
            id,
            opener,
            set,
            notes: node
                .next_sibling()
                .and_then(lint::bound_notes)
                .unwrap_or_default(),
        };
        self.emit(out, &layout, &shape, &pieces, literal);
        self.texts.push(literal.to_owned());
    }

    /// The figures of one fence: one, or a pair inside `div.code-pair` for `http`.
    fn emit(
        &mut self,
        out: &mut String,
        layout: &Layout,
        shape: &Shape,
        pieces: &[Piece],
        literal: &str,
    ) {
        let id = layout.id.as_str();
        let paired = pieces.len() > 1;
        let data_lang = if shape.lang.is_empty() {
            String::new()
        } else {
            format!(" data-lang=\"{}\"", esc(&shape.lang))
        };
        if paired {
            put!(
                out,
                "<div class=\"code-pair\" id=\"{}\"{}{data_lang}>",
                esc(id),
                shape.target
            );
        }
        let mut first_line = 0;
        for (index, piece) in pieces.iter().enumerate() {
            let (own_id, target) = if paired {
                (self.targets.claim(format!("{id}-p{}", index + 1)), "")
            } else {
                (id.to_owned(), shape.target.as_str())
            };
            let src = self.targets.claim(format!("{own_id}-src"));
            let head = Head {
                id,
                src: &src,
                lang: &shape.lang,
                label: piece.label,
                count: piece.lines.len(),
                chips: &piece.chips,
                caution: piece.caution,
            };
            let class = match (shape.tree.is_some(), piece.caution) {
                (true, _) => "code tree",
                (_, true) => "code caution",
                _ => "code",
            };
            put!(
                out,
                "<figure class=\"{class}\" id=\"{}\"{target}",
                esc(&own_id)
            );
            if !paired {
                out.push_str(&data_lang);
            }
            out.push('>');
            caption(out, &layout.set, &head);
            if index == 0 {
                for (slug, message) in &shape.faults {
                    fault_html(out, layout.opener, &shape.raw, slug, message);
                }
            }
            match shape.tree {
                Some(open) => self.tree_body(out, layout, &head, literal, open),
                None => self.scroller(out, layout, &head, &piece.lines, first_line),
            }
            out.push_str("</figure>");
            first_line += piece.lines.len();
        }
        if paired {
            out.push_str("</div>");
        }
    }

    /// A `tree`: the nested view, skipped by the projection, over the literal in a hidden `pre`.
    fn tree_body(
        &mut self,
        out: &mut String,
        layout: &Layout,
        head: &Head<'_>,
        literal: &str,
        open: usize,
    ) {
        put!(
            out,
            "<div class=\"tree-view\" data-proj=\"skip\">{}</div>",
            langs::tree::view(literal, open)
        );
        put!(
            out,
            "<pre hidden id=\"{}\"><code class=\"language-tree\">",
            esc(head.src)
        );
        for (index, line) in langs::split(literal).iter().enumerate() {
            self.line(out, layout, index + 1, "", &esc(line));
        }
        out.push_str("</code></pre>");
    }

    /// The scroller: the lines, folded after `fold` of them. `first` counts the
    /// lines of the figures before this one, so numbers run on across a pair.
    fn scroller(
        &mut self,
        out: &mut String,
        layout: &Layout,
        head: &Head<'_>,
        rows: &[Line],
        first: usize,
    ) {
        let set = &layout.set;
        let noun = if head.count == 1 { "line" } else { "lines" };
        let size = format!("{} {noun}", head.count);
        let label = [set.title.as_str(), head.lang, head.label, size.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        put!(
            out,
            "<div class=\"scroll\" id=\"{}\" role=\"region\" tabindex=\"0\" aria-label=\"Code: {}\">",
            esc(head.src),
            esc(&label)
        );
        let fold_at = if set.fold == 0 || rows.len() <= set.fold {
            rows.len()
        } else {
            set.fold
        };
        let class = if head.lang.is_empty() {
            String::new()
        } else {
            format!(" class=\"language-{}\"", esc(head.lang))
        };
        put!(out, "<pre><code{class}>");
        for (index, row) in rows.iter().enumerate() {
            if index == fold_at {
                let more = rows.len() - fold_at;
                put!(
                    out,
                    "</code></pre><details><summary data-proj=\"skip\">Show {more} more lines</summary><pre><code{class}>"
                );
            }
            self.line(out, layout, first + index + 1, row.class, &row.html);
        }
        out.push_str("</code></pre>");
        if fold_at < rows.len() {
            out.push_str("</details>");
        }
        out.push_str("</div>");
    }

    /// One `span.l`: its id and target, its gutter links, its text and the newline.
    fn line(&mut self, out: &mut String, layout: &Layout, number: usize, class: &str, html: &str) {
        let Layout {
            id,
            opener,
            set,
            notes,
        } = layout;
        let lit = set
            .hl
            .iter()
            .any(|(from, to)| (*from..=*to).contains(&number));
        let line_id = format!("{id}-l{number}");
        let source = opener + number;
        let spec = Spec {
            base: "",
            id: Some(&line_id),
            path: "",
            kind: TargetKind::Lines,
            label: &format!("Line {number}"),
            lines: Some((source, source)),
            span: None,
        };
        let target = self.targets.target(&spec).unwrap_or_default();
        let shown = if set.start > 1 {
            format!(" data-n=\"{}\"", set.start.saturating_add(number) - 1)
        } else {
            String::new()
        };
        put!(
            out,
            "<span class=\"l{}{}\" id=\"{}\"{shown}{target}>",
            if class.is_empty() {
                String::new()
            } else {
                format!(" {class}")
            },
            if lit { " hl" } else { "" },
            esc(&line_id)
        );
        for (index, (from, _)) in notes.iter().enumerate() {
            if *from == number {
                let k = index + 1;
                put!(
                    out,
                    "<a class=\"gn\" href=\"#{}-n{k}\" aria-label=\"Line note {k}\"></a>",
                    esc(id)
                );
            }
        }
        if lit {
            out.push_str("<span class=\"sr-only\" data-proj=\"skip\">Highlighted: </span>");
        }
        if class == "err" {
            out.push_str("<span class=\"sr-only\" data-proj=\"skip\">Error on this line: </span>");
        }
        out.push_str(html);
        out.push_str("\n</span>");
    }

    /// A target element of `kind` whose id is `id`; empty when the key is no valid target.
    fn target_of(
        &mut self,
        id: &str,
        kind: TargetKind,
        name: &str,
        lines: (usize, usize),
    ) -> String {
        let spec = Spec {
            base: "",
            id: Some(id),
            path: "",
            kind,
            label: name,
            lines: Some(lines),
            span: None,
        };
        self.targets.target(&spec).unwrap_or_default()
    }

    /// An ordered list of `L<n>:` items right after a fence renders as its line
    /// notes. Returns false when `list` is no bound list.
    pub(super) fn line_notes(&mut self, list: Node<'_>, out: &mut String) -> bool {
        let Some(notes) = lint::bound_notes(list) else {
            return false;
        };
        let Some(fence) = list.previous_sibling() else {
            return false;
        };
        let Some(bound) = self.code.fences.get(&fence.data().sourcepos.start.line) else {
            return false;
        };
        let (id, lines) = (bound.id.clone(), bound.lines);
        let list_id = self.targets.claim(format!("{id}-notes"));
        let target = self.target_of(
            &list_id,
            TargetKind::List,
            "Line notes",
            (
                list.data().sourcepos.start.line,
                list.data().sourcepos.end.line,
            ),
        );
        put!(
            out,
            "<ol class=\"line-notes\" id=\"{}\"{target}>",
            esc(&list_id)
        );
        for (index, item) in list.children().enumerate() {
            let k = index + 1;
            let range = notes.get(index).copied().unwrap_or((0, 0));
            let item_id = format!("{id}-n{k}");
            let span = item.data().sourcepos;
            let item_target = self.target_of(
                &item_id,
                TargetKind::Item,
                &format!("Note {k}"),
                (span.start.line, span.end.line),
            );
            put!(out, "<li id=\"{}\"{item_target}>", esc(&item_id));
            let mut body = String::new();
            for child in item.children() {
                match &child.data().value {
                    NodeValue::Paragraph => self.inlines(child, &mut body),
                    _ => self.block(child, &mut body),
                }
            }
            let (lead, rest) = body.split_once(':').unwrap_or(("", &body));
            put!(
                out,
                "<a class=\"to\" href=\"#{}-l{}\">{lead}:</a>{rest}",
                esc(&id),
                range.0.max(1)
            );
            if let Some(message) = lint::note_fault(range, lines) {
                fault_html(
                    out,
                    span.start.line,
                    &format!("L{}", range.0),
                    "line-note-range",
                    &message,
                );
            }
            out.push_str("</li>");
        }
        out.push_str("</ol>");
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::super::highlight::{Failed, Highlight, Highlighter, Readiness, with_highlighter};
    use super::super::{RenderCtx, render_record};
    use super::*;

    /// A worker that never returns from `run`.
    struct Never;

    impl Highlight for Never {
        fn readiness(&self, _lang: &str) -> Readiness {
            Readiness::Warm
        }

        fn run(&self, _lang: &str, _text: &str) -> Result<Vec<String>, Failed> {
            loop {
                thread::park();
            }
        }
    }

    fn html_of(source: &str) -> String {
        render_record(source, &RenderCtx::new("a.md"))
            .blocks
            .iter()
            .map(|block| block.html.as_str())
            .collect()
    }

    /// The stub never returns, so the fence is plain text with the time-limit chip
    /// and its text survives byte for byte.
    #[test]
    fn a_worker_that_never_returns_leaves_a_plain_fence_with_the_chip() {
        let source = include_str!("../../../tests/fixtures/t10/code/hostile-1999.md");
        let stub = Arc::new(Highlighter::new(Arc::new(Never)));
        let html = with_highlighter(stub, || html_of(source));
        assert!(html.contains("Not highlighted: time limit"), "{html}");
        let literal = source
            .lines()
            .find(|line| line.len() == 1999)
            .unwrap_or_default();
        assert!(html.contains(&esc(literal)), "the fence text survives");
    }

    #[test]
    fn a_fence_is_numbered_lines_in_a_named_scroller() {
        let html = html_of(
            "```toml {#cfg title=\"hex.md › console\" hl=\"2\"}\na = 1\nb = 2\nc = 3\n```\n",
        );
        for want in [
            "<figure data-block=\"x-cfg\" class=\"code\" id=\"x-cfg\"",
            "id=\"x-cfg-l1\"",
            "id=\"x-cfg-l3\"",
            "<span class=\"l hl\" id=\"x-cfg-l2\"",
            "aria-label=\"Code: hex.md › console, toml, 3 lines\"",
            "Highlighted: ",
            "Comment on this code",
            "data-copy=\"x-cfg-src\"",
        ] {
            assert!(html.contains(want), "{want} in {html}");
        }
        assert!(!html.contains("x-cfg-l4"));
    }

    #[test]
    fn a_fence_without_an_id_is_code_k_and_the_rest_fold() {
        let body = "l\n".repeat(40);
        let html = html_of(&format!(
            "```\none\n```\n\n```text {{fold=10}}\n{body}```\n"
        ));
        assert!(html.contains("id=\"code-1\""), "{html}");
        assert!(html.contains("id=\"code-2-l40\""), "{html}");
        assert!(html.contains("Show 30 more lines"), "{html}");
        let never = html_of(&format!("```text {{fold=0}}\n{body}```\n"));
        assert!(!never.contains("more lines"));
    }

    #[test]
    fn a_bad_attribute_renders_an_error_and_keeps_the_code() {
        let html = html_of("```toml {hl=\"9\"}\na = 1\n```\n");
        assert!(html.contains("<hex-error"), "{html}");
        assert!(html.contains("a = 1"), "{html}");
    }

    #[test]
    fn an_unknown_language_is_plain_text_with_a_chip() {
        let html = html_of("```foo\nx < y\n```\n");
        assert!(html.contains("Plain text: no grammar for foo"), "{html}");
        assert!(html.contains("x &lt; y"), "{html}");
    }

    #[test]
    fn line_notes_bind_to_the_fence_above_and_link_both_ways() {
        let html =
            html_of("```toml {#cfg}\na\nb\nc\n```\n\n1. L2: the *b* line\n2. L1-3: all of it\n");
        for want in [
            "class=\"line-notes\" id=\"x-cfg-notes\"",
            "href=\"#x-cfg-n1\"",
            "href=\"#x-cfg-n2\"",
            "<li id=\"x-cfg-n1\"",
            "<a class=\"to\" href=\"#x-cfg-l2\">L2:</a>",
        ] {
            assert!(html.contains(want), "{want} in {html}");
        }
        assert!(!html.contains("hex-error"), "{html}");
    }

    #[test]
    fn a_note_outside_the_fence_is_an_inline_error_and_the_list_stays() {
        let html = html_of("```toml {#cfg}\na\n```\n\n1. L9: why this line is not there\n");
        assert!(html.contains("hex-error"), "{html}");
        assert!(html.contains("why this line is not there"), "{html}");
    }

    #[test]
    fn a_list_after_something_else_is_an_ordinary_list() {
        let html = html_of("text\n\n1. L1: not a note\n");
        assert!(!html.contains("line-notes"), "{html}");
    }

    #[test]
    fn spans_map_to_lines_in_utf16() {
        let text = "ab\nc›d\nef";
        assert_eq!(lines_of_span(text, 0, 2), Some((1, 1)));
        assert_eq!(lines_of_span(text, 3, 7), Some((2, 2)));
        assert_eq!(lines_of_span(text, 1, 9), Some((1, 3)));
        assert_eq!(lines_of_span(text, 4, 4), Some((2, 2)));
        assert_eq!(lines_of_span(text, 5, 99), None);
        assert_eq!(lines_of_span(text, 6, 3), None);
    }

    #[test]
    fn outcomes_become_lines_and_chips() {
        let lines = ["a < b", "c"];
        let (html, chip) = lines_html(Outcome::Plain(Plain::TooLarge), &lines, "rust");
        assert_eq!(html, ["a &lt; b", "c"]);
        assert_eq!(chip.as_deref(), Some("Not highlighted: too large"));
        let (html, chip) = lines_html(Outcome::Lines(vec!["x".into(), "y".into()]), &lines, "rust");
        assert_eq!((html, chip), (vec!["x".to_owned(), "y".to_owned()], None));
        let (_, chip) = lines_html(Outcome::Plain(Plain::NoGrammar), &lines, "foo");
        assert_eq!(chip.as_deref(), Some("Plain text: no grammar for foo"));
        let (_, chip) = lines_html(Outcome::Plain(Plain::Cold), &lines, "go");
        assert_eq!(chip, None);
    }
}
