//! The block's markup: `hex-diagram > figure` with the caption, the takeaway,
//! the hidden toolbar and the stage the browser draws into. The server writes
//! no drawing; `data-draw` says whether the draw waits for a click.

use std::collections::BTreeMap;

use super::model::{Accent, BlockFacts, LineStyle, Outline, Preflighted, Refusal, RefusalKind};
use super::types::{self, DrawBudget, Key, MAX_BLOCKS};
use super::{Page, Request, SourceView, check, preflight, reader, text};
use crate::console::render::{esc, push_esc, put};

/// The toolbar button labels, in order.
const TOOLS: [&str; 5] = ["Full view", "Zoom out", "Zoom in", "Fit", "Copy source"];

/// Writes the block of `request` into `out`; false: no stage is written.
pub(super) fn render(page: &mut dyn Page, request: &Request<'_>, out: &mut String) -> bool {
    write(page, request, out, |key| types::entry(key).budget)
}

/// [`render`] with the family budgets as a parameter, so a test can name one
/// that `TABLE` does not hold.
fn write(
    page: &mut dyn Page,
    request: &Request<'_>,
    out: &mut String,
    budget_of: impl Fn(Key) -> DrawBudget,
) -> bool {
    let first_line = request.line.saturating_add(1);
    let mut preflighted = match preflight::preflight_at(request.source, first_line) {
        Ok(preflighted) => preflighted,
        Err(refusal) => {
            let shown = Shown::new(request.caption, &refusal, first_line);
            not_rendered(page, request, &shown, None, out);
            return false;
        }
    };
    preflight::resolve_forms(&mut preflighted, request.caption, request.takeaway);
    let outline = reader::read(&preflighted);
    if let Some(found) = check::check(&outline).into_iter().next() {
        // The checks count diagram lines; the pill and the source view want file lines.
        let line = found.line.and_then(|k| preflighted.file_line(k));
        let refusal = Refusal { line, ..found };
        let shown = Shown::new(preflighted.caption.as_deref(), &refusal, first_line);
        not_rendered(page, request, &shown, Some((&preflighted, &outline)), out);
        return false;
    }
    if page.drawn() > MAX_BLOCKS {
        let shown = Shown {
            caption: preflighted.caption.clone(),
            pill: format!("diagram not rendered: more than {MAX_BLOCKS} diagrams in this record"),
            error: None,
        };
        not_rendered(page, request, &shown, Some((&preflighted, &outline)), out);
        return false;
    }
    let facts = BlockFacts::of(&outline);
    let budget = budget_of(outline.family);
    let caption = preflighted.caption.as_deref();

    // One id per part, each claimed so no heading or block can take it again.
    // The walker hands a container's own id over already as `x-<id>`.
    let block = request
        .own
        .map_or_else(|| page.claim(format!("x-{}", page.base())), str::to_owned);
    let cap = caption.map(|_| page.claim(format!("{block}-cap")));
    let desc = preflighted
        .takeaway
        .as_ref()
        .map(|_| page.claim(format!("{block}-desc")));
    let id = if request.attrs.contains(" id=\"") {
        String::new()
    } else {
        format!(" id=\"{}\"", esc(&block))
    };
    let target = page.target(request.own, caption.unwrap_or_default());
    put!(out, "<hex-diagram{}{id}{target}><figure>", request.attrs);
    if let (Some(cap), Some(text)) = (&cap, caption) {
        put!(
            out,
            "<figcaption id=\"{}\" data-proj=\"skip\">{}</figcaption>",
            esc(cap),
            esc(text)
        );
    }
    if let (Some(desc), Some(text)) = (&desc, &preflighted.takeaway) {
        put!(
            out,
            "<p id=\"{}\" data-proj=\"skip\">{}</p>",
            esc(desc),
            esc(text)
        );
    }
    // A `Source` budget keeps the source and the text alternative, no stage.
    let staged = !matches!(budget, DrawBudget::Source);
    if staged {
        legend(&outline, out);
        toolbar(caption, out);
        let draw = if budget.within(facts.weight) {
            "auto"
        } else {
            "click"
        };
        let ids = (cap.as_deref(), desc.as_deref());
        stage(caption, ids, (&facts, draw), &preflighted.text, out);
    }
    let src = page.claim(format!("{block}-src"));
    out.push_str("<details class=\"dg-src\"><summary data-proj=\"skip\">Diagram source</summary>");
    page.source_view(
        &SourceView {
            id: &src,
            text: request.source.trim_end_matches('\n'),
            opener: request.line,
            error: None,
        },
        out,
    );
    out.push_str("</details>");
    text_details(page, &preflighted, &outline, &block, out);
    out.push_str("</figure></hex-diagram>");
    staged
}

/// The closed "Diagram as text" `details` of C-3543.
fn text_details(
    page: &mut dyn Page,
    preflighted: &Preflighted,
    outline: &Outline,
    block: &str,
    out: &mut String,
) {
    let mut hrefs: BTreeMap<&str, String> = BTreeMap::new();
    for link in &preflighted.links {
        if let Some(href) = page.href(link, outline) {
            hrefs.entry(link.node.as_str()).or_insert(href);
        }
    }
    let mut unread: Vec<u32> = outline
        .unread
        .iter()
        .filter_map(|item| preflighted.file_line(item.line))
        .collect();
    unread.sort_unstable();
    unread.dedup();
    let href = |node: &str| hrefs.get(node).cloned();
    let mut claim = |id: String| page.claim(id);
    let mut rows = text::Rows {
        block,
        claim: &mut claim,
        href: &href,
        unread: &unread,
        caption: preflighted.caption.as_deref(),
    };
    out.push_str("<details class=\"dg-text\"><summary>Diagram as text</summary>");
    out.push_str(&text::alternative(outline, &mut rows));
    out.push_str("</details>");
}

/// The `ul.legend` of C-3532: the marks the drawing uses only by colour or
/// line style, named in words. Written only for an accent, or for a flowchart
/// that mixes dotted and solid edges.
fn legend(outline: &Outline, out: &mut String) {
    let has = |accent| outline.nodes.iter().any(|node| node.accent == accent);
    let mut items = Vec::new();
    if has(Accent::Human) {
        items.push("brass outline: human");
    }
    if has(Accent::Agent) {
        items.push("cyan outline: agent");
    }
    let edge = |style| outline.edges.iter().any(|edge| edge.style == style);
    if outline.family == Key::Flowchart && edge(LineStyle::Dotted) && edge(LineStyle::Solid) {
        items.push("dotted line: wait or return");
    }
    if items.is_empty() {
        return;
    }
    out.push_str("<ul class=\"legend\" data-proj=\"skip\">");
    for item in items {
        put!(out, "<li>{item}</li>");
    }
    out.push_str("</ul>");
}

/// The stage the browser draws into and the hidden source it reads. `ids` are
/// the caption and takeaway ids; `draw` is the facts and the `data-draw` word.
fn stage(
    caption: Option<&str>,
    ids: (Option<&str>, Option<&str>),
    draw: (&BlockFacts, &str),
    source: &str,
    out: &mut String,
) {
    let name = caption.map_or_else(String::new, |text| format!("{text}, "));
    put!(
        out,
        "<div class=\"stage\" data-proj=\"skip\" role=\"region\" tabindex=\"0\" aria-label=\"{}diagram, scrollable\">",
        esc(&name)
    );
    if let (Some(cap), desc) = ids {
        put!(
            out,
            "<div class=\"pic\" role=\"img\" aria-labelledby=\"{}\"",
            esc(cap)
        );
        if let Some(desc) = desc {
            put!(out, " aria-describedby=\"{}\"", esc(desc));
        }
    } else {
        out.push_str("<div class=\"pic\" aria-hidden=\"true\"");
    }
    let (facts, mode) = draw;
    put!(
        out,
        " data-nodes=\"{}\" data-edges=\"{}\" data-draw=\"{mode}\"></div></div>",
        facts.model_nodes,
        facts.model_edges
    );
    // A leading newline after `<pre>` is dropped by the parser, so one is written
    // to keep a source that starts with a blank line whole.
    out.push_str("<pre class=\"src\" data-proj=\"skip\" hidden>\n");
    push_esc(out, source);
    out.push_str("</pre>");
}

/// The controls, `hidden` until script connects.
fn toolbar(caption: Option<&str>, out: &mut String) {
    let label = caption.map_or_else(
        || "Diagram controls".to_owned(),
        |text| format!("Controls for {text}"),
    );
    put!(
        out,
        "<div class=\"tools\" data-proj=\"skip\" role=\"group\" aria-label=\"{}\" hidden>",
        esc(&label)
    );
    for text in TOOLS {
        put!(
            out,
            "<button class=\"btn btn-g\" type=\"button\">{text}</button>"
        );
    }
    out.push_str("</div>");
}

/// What a block that is not drawn says: its caption, the pill, and the line
/// of the source the refusal stands on (counted from 1 in the source).
struct Shown {
    caption: Option<String>,
    pill: String,
    error: Option<u32>,
}

impl Shown {
    fn new(caption: Option<&str>, refusal: &Refusal, first_line: u32) -> Self {
        let place = refusal.line.map_or_else(String::new, |line| {
            format!(", {}", preflight::line_label(line, first_line))
        });
        let what = &refusal.what;
        let pill = match refusal.kind {
            RefusalKind::Unsupported => format!("diagram not rendered: {what}"),
            RefusalKind::Size => format!("diagram too large{place}: {what}"),
            RefusalKind::Gate if what.contains("not allowed") => {
                format!("diagram refused{place}: {what}")
            }
            RefusalKind::Gate => format!("diagram refused{place}: {what} is not allowed"),
        };
        let error = refusal
            .line
            .filter(|line| *line >= first_line)
            .map(|line| line - first_line + 1);
        let caption = caption
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        Self {
            caption,
            pill,
            error,
        }
    }
}

/// A source the block cannot draw: the caption and the pill, then the source
/// as the nested code block `x-<id>-src`, then the text alternative when the
/// reader built an outline (C-3505, C-3542, C-3543).
fn not_rendered(
    page: &mut dyn Page,
    request: &Request<'_>,
    shown: &Shown,
    read: Option<(&Preflighted, &Outline)>,
    out: &mut String,
) {
    let block = request
        .own
        .map_or_else(|| page.claim(format!("x-{}", page.base())), str::to_owned);
    let cap = page.claim(format!("{block}-cap"));
    let src = page.claim(format!("{block}-src"));
    // The block target (C-3545) the node rows of the text alternative hang under.
    let target = if read.is_some() {
        page.target(request.own, shown.caption.as_deref().unwrap_or_default())
    } else {
        String::new()
    };
    put!(
        out,
        "<figure class=\"dg-off\" id=\"{}\"{target}><figcaption id=\"{}\" data-proj=\"skip\">",
        esc(&block),
        esc(&cap)
    );
    if let Some(text) = &shown.caption {
        put!(out, "{} ", esc(text));
    }
    put!(
        out,
        "<hex-pill state=\"info\" data-s=\"info\">{}</hex-pill></figcaption>",
        esc(&shown.pill)
    );
    // A fence body ends in a newline and a container body does not.
    let view = SourceView {
        id: &src,
        text: request.source.trim_end_matches('\n'),
        opener: request.line,
        error: shown.error,
    };
    page.source_view(&view, out);
    if let Some((preflighted, outline)) = read {
        text_details(page, preflighted, outline, &block, out);
    }
    out.push_str("</figure>");
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Stub(Vec<String>);

    impl Page for Stub {
        fn base(&self) -> String {
            "diagram".to_owned()
        }
        fn claim(&mut self, id: String) -> String {
            self.0.push(id.clone());
            id
        }
        fn target(&mut self, _own: Option<&str>, _caption: &str) -> String {
            " data-c=\"\"".to_owned()
        }
        fn drawn(&mut self) -> usize {
            1
        }
        fn source_view(&mut self, _view: &SourceView<'_>, _out: &mut String) {}
        fn href(&self, _link: &super::super::model::Link, _outline: &Outline) -> Option<String> {
            None
        }
    }

    fn request(source: &str) -> Request<'_> {
        Request {
            source,
            attrs: "",
            caption: None,
            takeaway: None,
            own: None,
            line: 0,
        }
    }

    /// C-3574 item 2: a family whose budget is `Source` is written without a
    /// legend, a stage or a toolbar, but with its source and text alternative,
    /// and the page loads no assets for it.
    #[test]
    fn a_source_budget_writes_no_stage() {
        let mut out = String::new();
        let mut page = Stub(Vec::new());
        let drawn = write(
            &mut page,
            &request("flowchart TD\n  A --> B\n"),
            &mut out,
            |_| DrawBudget::Source,
        );
        assert!(!drawn);
        for part in ["class=\"stage\"", "class=\"tools\"", "<pre", "data-draw"] {
            assert!(!out.contains(part), "{part} in {out}");
        }
        assert!(out.starts_with("<hex-diagram"), "{out}");
        for part in [
            "<summary data-proj=\"skip\">Diagram source</summary>",
            "<summary>Diagram as text</summary>",
        ] {
            assert!(out.contains(part), "{part} in {out}");
        }
    }

    /// C-3574 item 3: a `Click` family writes `data-draw="click"` at any weight.
    #[test]
    fn a_click_budget_writes_click() {
        let mut out = String::new();
        let mut page = Stub(Vec::new());
        let drawn = write(
            &mut page,
            &request("flowchart TD\n  A --> B\n"),
            &mut out,
            |_| DrawBudget::Click,
        );
        assert!(drawn);
        assert!(out.contains("data-draw=\"click\""), "{out}");
    }
}
