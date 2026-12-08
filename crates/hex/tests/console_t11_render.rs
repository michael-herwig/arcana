//! Contract tests of the diagram block's markup, from `adr_0035`: the stage,
//! the toolbar, the ids, the draw budget per family and the morph stability
//! of an unchanged block. Exact markup is asserted only over the strings and
//! fixtures of this file.
//!
//! Contracts: C-3540, C-3521, C-3574 (markup half), C-3592.

#![expect(
    clippy::string_slice,
    reason = "tests slice markup they just rendered; a bad index is the failure they report"
)]

use std::fs;
use std::path::Path;

use hex::console::diagram::model::BlockFacts;
use hex::console::diagram::types::{DrawBudget, TABLE};
use hex::console::diagram::{preflight, reader};
use hex::console::render::{RenderCtx, Rendered, render_record};

fn render(source: &str) -> Rendered {
    render_record(source, &RenderCtx::new("docs/a.md"))
}

fn html(rendered: &Rendered) -> String {
    rendered.blocks.iter().map(|b| b.html.as_str()).collect()
}

fn budget_fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/t11/render/budget")
        .join(format!("{name}.mmd"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn fence(source: &str) -> String {
    format!("```mermaid\n{source}\n```\n")
}

/// The weight of a source as the draw budget reads it.
fn weight(source: &str) -> u32 {
    let preflighted = preflight::preflight(source).unwrap_or_else(|e| panic!("preflight: {e:?}"));
    BlockFacts::of(&reader::read(&preflighted)).weight
}

/// The value of the first `name="..."` attribute after `from` in `html`.
fn attr<'a>(html: &'a str, from: &str, name: &str) -> &'a str {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("no {from} in {html}"));
    let rest = &html[start..];
    let key = format!(" {name}=\"");
    let at = rest
        .find(&key)
        .unwrap_or_else(|| panic!("no {name} after {from}: {rest}"))
        + key.len();
    let tail = &rest[at..];
    &tail[..tail
        .find('"')
        .unwrap_or_else(|| panic!("no closing quote: {tail}"))]
}

fn ids(html: &str) -> Vec<&str> {
    html.split(" id=\"")
        .skip(1)
        .filter_map(|part| part.split('"').next())
        .collect()
}

const EXAMPLES: [(&str, &str); 5] = [
    ("flowchart", "flowchart TD\n  A --> B\n"),
    ("sequence", "sequenceDiagram\n  A->>B: hi\n"),
    ("state", "stateDiagram-v2\n  [*] --> S\n  S --> [*]\n"),
    (
        "class",
        "classDiagram\n  class A {\n    +int x\n  }\n  A --> B\n",
    ),
    ("er", "erDiagram\n  A ||--o{ B : has\n"),
];

/// S-3501, server half: every release 1 example is written as a stage and the
/// page learns it holds a diagram.
#[test]
fn r1_examples_render() {
    for (family, source) in EXAMPLES {
        let rendered = render(&fence(source));
        let html = html(&rendered);
        assert!(html.contains("<hex-diagram"), "{family}: {html}");
        assert!(html.contains("data-draw=\"auto\""), "{family}: {html}");
        assert!(!html.contains("hex-error"), "{family}: {html}");
        assert!(rendered.has_diagram, "{family}");
    }
}

/// S-3504: a refused source gives the same block as a fence and as a
/// container, and neither is a `hex-error`.
#[test]
fn fence_and_container_fail_alike() {
    let body = "gantt\n  title x\n";
    let from_fence = render(&fence(body));
    let from_container = render(&format!(":::diagram\n{body}:::\n"));
    // The block key is a hash of the block's position and text.
    let strip = |html: String| {
        let at = html.find(" data-block=\"").expect("a block key");
        let end = at + 13 + html[at + 13..].find('"').expect("end") + 1;
        format!("{}{}", &html[..at], &html[end..])
    };
    // An id-less fence is `x-code-<k>`, an id-less container `x-diagram`.
    let (a, b) = (
        strip(html(&from_fence)).replace("x-code-1", "x-diagram"),
        strip(html(&from_container)),
    );
    assert_eq!(a, b);
    assert!(
        !a.contains("hex-error") && !a.contains("<hex-diagram"),
        "{a}"
    );
    assert!(!from_fence.has_diagram && !from_container.has_diagram);
}

/// S-3521: every id of a block is issued through the page's `claim()`, so two
/// blocks under one heading and a heading of the same name never collide, and
/// every reference lands on an id of the page.
#[test]
fn diagram_ids_claimed() {
    let one = "flowchart TD\n  A --> B\n";
    let source = format!(
        "## X diagram\n\n{}\n{}\n:::diagram{{#d2 caption=\"Two\"}}\n{one}:::\n",
        fence(one),
        fence(&format!("%% accTitle: Second\n{one}")),
    );
    let page = html(&render(&source));
    let all = ids(&page);
    let mut sorted = all.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), all.len(), "duplicate ids {all:?}");
    // C-3410's `code-<k>` fallback: the two fences are code blocks 1 and 2.
    for name in ["x-code-1", "x-code-2", "x-d2", "x-d2-cap"] {
        assert!(all.contains(&name), "{name} in {all:?}");
    }
    for reference in page.split(" aria-labelledby=\"").skip(1) {
        let target = reference.split('"').next().expect("value");
        assert!(all.contains(&target), "{target} in {all:?}");
    }
}

/// C-3521: a fence's `#id` is claimed like a container's, so an id-less fence
/// beside it and a second fence of the same `#id` never repeat an id.
#[test]
fn fence_id_is_claimed() {
    let one = "flowchart TD\n  A --> B\n";
    for (name, source, want) in [
        (
            "id-less after #diagram",
            format!("```mermaid {{#diagram}}\n{one}```\n\n{}", fence(one)),
            vec!["x-diagram", "x-code-2"],
        ),
        (
            "same #id twice",
            format!("```mermaid {{#d}}\n{one}```\n\n```mermaid {{#d}}\n{one}```\n"),
            vec!["x-d"],
        ),
    ] {
        let page = html(&render(&source));
        let all = ids(&page);
        let mut sorted = all.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len(), "{name}: duplicate ids {all:?}");
        for id in want {
            assert!(all.contains(&id), "{name}: {id} in {all:?}");
        }
    }
}

/// C-3012 and C-3543: a node row id is the block id and the node id in the id
/// form, page-unique; `data-n` stays the ordinal and the names stay in the row text.
#[test]
fn node_row_ids_take_the_id_form() {
    let page = html(&render(&fence("flowchart TD\n  P1 --> p1\n  P1 --> a_b\n")));
    let form = regex::Regex::new(r"^[a-z][a-z0-9-]*$").expect("regex");
    let rows: Vec<&str> = ids(&page)
        .into_iter()
        .filter(|id| id.starts_with("x-code-1--"))
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    for id in &rows {
        assert!(form.is_match(id), "{id}");
    }
    let mut sorted = rows.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 3, "{rows:?}");
    // data-n is the ordinal (record: `data-n=<ordinal>`); the names stay in the rows' text.
    assert!(page.contains(">P1") && page.contains(">p1"), "{page}");
    assert!(
        page.contains("data-n=\"1\"") && page.contains("data-n=\"2\""),
        "{page}"
    );
}

/// C-3592 as amended: the stage names its region, `div.pic` carries the
/// counts and the draw mode, the toolbar waits `hidden`, and the server writes
/// no frame, no drawing and no button.
#[test]
fn stage_markup() {
    let source = ":::diagram{#d caption=\"Hand off\"}\nflowchart TD\n  A --> B\n  B --> C\n:::\n";
    let page = html(&render(source));
    assert!(page.contains("<hex-diagram"), "{page}");
    assert!(page.contains("<figure"), "{page}");
    assert!(
        page.contains("<figcaption id=\"x-d-cap\" data-proj=\"skip\">Hand off</figcaption>"),
        "{page}"
    );
    assert!(
        page.contains(
            "<div class=\"stage\" data-proj=\"skip\" role=\"region\" tabindex=\"0\" \
             aria-label=\"Hand off, diagram, scrollable\">"
        ),
        "{page}"
    );
    let pic = "<div class=\"pic\"";
    assert_eq!(attr(&page, pic, "role"), "img");
    assert_eq!(attr(&page, pic, "aria-labelledby"), "x-d-cap");
    assert_eq!(attr(&page, pic, "data-nodes"), "3");
    assert_eq!(attr(&page, pic, "data-edges"), "2");
    assert_eq!(attr(&page, pic, "data-draw"), "auto");
    let tools = &page[at(&page, "<div class=\"tools\"")..];
    let tools = &tools[..at(tools, ">")];
    assert!(tools.ends_with(" hidden"), "{tools}");
    for label in ["Full view", "Zoom out", "Zoom in", "Fit", "Copy source"] {
        assert!(page.contains(label), "{label} in {page}");
    }
    let toolbar_at = page.find("role=\"group\"").expect("toolbar");
    assert!(
        toolbar_at < page.find("class=\"stage\"").expect("stage"),
        "{page}"
    );
    for forbidden in ["<iframe", "<svg", "<img", "Draw diagram", "<script"] {
        assert!(!page.contains(forbidden), "{forbidden} in {page}");
    }
    let pre = &page[at(&page, "<pre class=\"src\" data-proj=\"skip\" hidden>")..];
    let pre = &pre[..at(pre, "</pre>")];
    assert!(pre.contains("A --&gt; B"), "{pre}");
}

/// C-3588, C-3589: `data-nodes` and `data-edges` of a state block are the
/// counts of Mermaid's parsed model (the oracle's `node_count` and
/// `edge_count`), which hold the root document only; what a composite nests
/// is not in them, so the frame's `model` message agrees with the block.
#[test]
fn state_block_counts_are_mermaids() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/diagrams");
    let expected = [
        ("note/state-01.mmd", "6", "6"),
        (
            "repo/agents-adrs-adr-0013-system-design-793.mmd",
            "17",
            "18",
        ),
        ("docs/state-01.mmd", "5", "6"),
        ("docs/state-02.mmd", "6", "6"),
        ("docs/state-03.mmd", "1", "0"),
        ("docs/state-04.mmd", "1", "0"),
        ("docs/state-05.mmd", "1", "0"),
        ("docs/state-06.mmd", "2", "1"),
        ("docs/state-07.mmd", "2", "1"),
        ("docs/state-08.mmd", "3", "2"),
        ("docs/state-09.mmd", "3", "2"),
        ("docs/state-10.mmd", "2", "1"),
        ("docs/state-11.mmd", "4", "3"),
        ("docs/state-12.mmd", "5", "4"),
        ("docs/state-13.mmd", "7", "7"),
        ("docs/state-14.mmd", "2", "1"),
        ("docs/state-15.mmd", "2", "1"),
        ("docs/state-16.mmd", "5", "4"),
        ("docs/state-17.mmd", "5", "6"),
    ];
    for (file, nodes, edges) in expected {
        let text = fs::read_to_string(corpus.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let page = html(&render(&fence(&text)));
        let pic = "<div class=\"pic\"";
        assert_eq!(attr(&page, pic, "data-nodes"), nodes, "{file}");
        assert_eq!(attr(&page, pic, "data-edges"), edges, "{file}");
    }
}

/// C-3540, no caption: the figure still renders, with no `figcaption`, a
/// region named "diagram, scrollable" and a picture that is not announced.
#[test]
fn stage_markup_without_a_caption() {
    let page = html(&render(&fence("flowchart TD\n  A --> B\n")));
    // The source view's code block keeps its own `figcaption`.
    assert!(!page.contains("<figcaption id="), "{page}");
    assert!(!page.contains("-cap\""), "{page}");
    assert!(
        page.contains("aria-label=\"diagram, scrollable\""),
        "{page}"
    );
    let pic = "<div class=\"pic\"";
    assert!(attr(&page, pic, "aria-hidden") == "true", "{page}");
    let pic_tag = &page[page.find(pic).expect("pic")..];
    let pic_tag = &pic_tag[..pic_tag.find('>').expect("end")];
    assert!(
        !pic_tag.contains("role=") && !pic_tag.contains("aria-labelledby"),
        "{pic_tag}"
    );
}

/// The takeaway of an `accDescr` line is the `p` the picture is described by.
#[test]
fn stage_markup_with_a_takeaway() {
    let source = "flowchart TD\n  accTitle: Flow\n  accDescr: One step.\n  A --> B\n";
    let page = html(&render(&fence(source)));
    let id = attr(&page, "<div class=\"pic\"", "aria-describedby");
    assert!(
        page.contains(&format!("<p id=\"{id}\" data-proj=\"skip\">One step.</p>")),
        "{page}"
    );
    assert!(page.contains(">Flow</figcaption>"), "{page}");
}

/// S-3575, Rust half: a fixture at its family's budget weight is `auto`, one
/// above it `click`, and a sequence diagram at its caps is `auto`.
#[test]
fn draw_budget_per_family() {
    let mut checked = 0;
    for entry in TABLE {
        let name = entry.key.as_str();
        let DrawBudget::Auto(limit) = entry.budget else {
            panic!("{name}: the table holds no other budget today");
        };
        let at = budget_fixture(&format!("{name}-at"));
        match limit {
            Some(limit) => {
                assert_eq!(weight(&at), limit, "{name}-at");
                let over = budget_fixture(&format!("{name}-over"));
                assert_eq!(weight(&over), limit + 1, "{name}-over");
                assert!(
                    html(&render(&fence(&over))).contains("data-draw=\"click\""),
                    "{name}-over"
                );
            }
            None => assert_eq!(weight(&at), 170, "{name}-at is the caps: 20 + 150"),
        }
        assert!(
            html(&render(&fence(&at))).contains("data-draw=\"auto\""),
            "{name}-at"
        );
        for shape in ["nested", "labelled"] {
            let Ok(text) = fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/t11/render/budget")
                    .join(format!("{name}-{shape}.mmd")),
            ) else {
                continue;
            };
            assert_eq!(weight(&text), limit.unwrap_or(170), "{name}-{shape}");
            assert!(
                html(&render(&fence(&text))).contains("data-draw=\"auto\""),
                "{name}-{shape}"
            );
            checked += 1;
        }
    }
    assert!(checked >= 5, "nested and labelled fixtures: {checked}");
}

/// S-3520, server half: an edit elsewhere in the record leaves the block's
/// bytes unchanged, and so does rendering it again.
#[test]
fn diagram_morph_stability() {
    let block = fence("flowchart TD\n  A --> B\n");
    let before = render(&format!("## Flow\n\nfirst text\n\n{block}\nlast\n"));
    let after = render(&format!(
        "## Flow\n\nfirst text, edited\n\n{block}\nlast, too\n"
    ));
    let pick = |r: &Rendered| {
        r.blocks
            .iter()
            .find(|b| b.html.contains("<hex-diagram"))
            .map(|b| b.html.clone())
            .expect("a diagram block")
    };
    assert_eq!(pick(&before), pick(&after));
    // A paragraph inserted above moves the lines of a block with an id, not its bytes.
    let own = ":::diagram{#d caption=\"Flow\"}\nflowchart TD\n  A --> B\n:::\n";
    let kept = |text: &str| pick(&render(&format!("## Flow\n\n{text}{own}\nlast\n")));
    assert_eq!(
        kept("first text\n\n"),
        kept("new paragraph\n\nfirst text\n\n")
    );
    assert_eq!(
        pick(&before),
        pick(&render(&format!(
            "## Flow\n\nfirst text\n\n{block}\nlast\n"
        )))
    );
}

/// The text of `html` with its tags dropped.
fn visible(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// The pill of a block that is not drawn.
fn pill(html: &str) -> String {
    let at = html
        .find("<hex-pill state=\"info\" data-s=\"info\">")
        .unwrap_or_else(|| panic!("no pill in {html}"));
    let rest = &html[at..];
    let from = rest
        .find('>')
        .unwrap_or_else(|| panic!("no tag end: {rest}"))
        + 1;
    let end = rest[from..]
        .find("</hex-pill>")
        .unwrap_or_else(|| panic!("no pill end: {rest}"));
    rest[from..end + from].to_owned()
}

/// S-3503: a type outside `TABLE` shows its source under a pill that names it
/// and carries the pointer; a `plantuml` fence is a code block, not a diagram.
#[test]
fn unsupported_types_pill() {
    for (source, pointer) in [
        ("gantt\n  title x\n", Some("use the plan `dag` directive")),
        ("pie\n  \"a\" : 1\n", None),
        ("C4Container\n  title x\n", None),
    ] {
        let rendered = render(&fence(source));
        let page = html(&rendered);
        let name = source.split_whitespace().next().expect("a word");
        assert!(
            !page.contains("<hex-diagram") && !rendered.has_diagram,
            "{page}"
        );
        assert!(!page.contains("hex-error"), "{page}");
        let text = pill(&page);
        assert!(
            text.starts_with(&format!("diagram not rendered: `{name}` is not supported")),
            "{text}"
        );
        if let Some(pointer) = pointer {
            assert!(text.contains(pointer), "{text}");
        }
        // The projection scanners obey the marker, so only the exact string pins it.
        assert!(
            page.contains(
                " class=\"dg-off\" id=\"x-code-1\"><figcaption id=\"x-code-1-cap\" \
                 data-proj=\"skip\"><hex-pill state=\"info\" data-s=\"info\">diagram not rendered:"
            ),
            "{page}"
        );
        assert!(page.contains("id=\"x-code-1-src\""), "{page}");
        assert!(page.contains("data-act=\"copy\""), "{page}");
    }
    let page = html(&render("```plantuml\nA -> B\n```\n"));
    assert!(page.contains("language-plantuml"), "{page}");
    assert!(
        !page.contains("hex-pill state=\"info\" data-s=\"info\">diagram"),
        "{page}"
    );
}

/// S-3502: `fork1x` is a normal node, and a `@{` shape is refused at its line.
#[test]
fn activity_fork_join_and_shape_refusal() {
    let page = html(&render(&fence("flowchart TD\n  A --> fork1x\n")));
    assert!(page.contains("<hex-diagram"), "{page}");
    let page = html(&render(&fence("flowchart TD\n  F@{ shape: fork }\n")));
    assert!(!page.contains("<hex-diagram"), "{page}");
    assert_eq!(
        pill(&page),
        "diagram refused, line 3 (diagram line 2): `@{` shape syntax is not allowed"
    );
}

/// S-3506: a source over a cap is "too large" with the cap in the words; a
/// reserved id is a refusal.
#[test]
fn caps_and_ir_check() {
    let lines = format!("flowchart TD\n{}", "  A --> B\n".repeat(300));
    let text = pill(&html(&render(&fence(&lines))));
    assert!(text.starts_with("diagram too large"), "{text}");
    assert!(text.contains("more than 300 lines"), "{text}");
    let nodes = (0..101)
        .map(|k| format!("  n{k}\n"))
        .collect::<Vec<_>>()
        .concat();
    let text = pill(&html(&render(&fence(&format!("flowchart TD\n{nodes}")))));
    assert!(
        text.contains("diagram too large") && text.contains("more than 100 nodes"),
        "{text}"
    );
    let text = pill(&html(&render(&fence("flowchart TD\n  __x --> B\n"))));
    assert!(text.starts_with("diagram refused, line 3"), "{text}");
}

/// S-3519: the 33rd diagram of a record shows its source and a pill.
#[test]
fn diagram_count_cap() {
    let one = fence("flowchart TD\n  A --> B\n");
    let page = html(&render(&one.repeat(33)));
    assert_eq!(page.matches("<hex-diagram").count(), 32, "{page}");
    let words = "diagram not rendered: more than 32 diagrams in this record";
    assert_eq!(page.matches(words).count(), 1, "{page}");
    assert!(page.rfind(words) > page.rfind("<hex-diagram"), "{page}");
}

/// C-3505: a block refused after the reader ran (a check, the count cap)
/// keeps the text alternative; a preflight refusal has no outline, so none.
#[test]
fn a_refusal_after_the_reader_keeps_the_text_alternative() {
    let text = "<summary>Diagram as text</summary>";
    let one = fence("flowchart TD\n  A --> B\n");
    let page = html(&render(&one.repeat(33)));
    let off = &page[page.rfind("class=\"dg-off\"").expect("a refused block")..];
    assert!(off.contains(text), "{off}");
    let nodes = (0..101)
        .map(|k| format!("  n{k}\n"))
        .collect::<Vec<_>>()
        .concat();
    let checked = html(&render(&fence(&format!("flowchart TD\n{nodes}"))));
    assert!(
        checked.contains("class=\"dg-off\"") && checked.contains(text),
        "{checked}"
    );
    let early = html(&render(&fence("flowchart TD\n  click A x\n")));
    assert!(early.contains("class=\"dg-off\""), "{early}");
    assert!(!early.contains("Diagram as text"), "{early}");
}

/// The preflight order holds in the pill (a cap before a statement), and a
/// fence and a container name the same file line.
#[test]
fn preflight_order_and_refusals_render() {
    let big = format!("flowchart TD\n  click A x\n{}", "  A --> B\n".repeat(300));
    let text = pill(&html(&render(&fence(&big))));
    assert!(text.starts_with("diagram too large"), "{text}");
    let body = "flowchart TD\n  click A x\n";
    let from_fence = html(&render(&format!("para\n\n```mermaid\n{body}```\n")));
    let from_container = html(&render(&format!(
        "para\n\n:::diagram{{#d caption=\"Cap\"}}\n{body}:::\n"
    )));
    let line = "diagram refused, line 5 (diagram line 2): `click` statement is not allowed";
    assert_eq!(pill(&from_fence), line);
    assert_eq!(pill(&from_container), line);
    assert!(
        from_container.contains("<figcaption id=\"x-d-cap\" data-proj=\"skip\">Cap"),
        "{from_container}"
    );
    assert!(
        from_container.contains("id=\"x-d-src\""),
        "{from_container}"
    );
}

/// S-3535: the source view is highlighted by the `mermaid` language with line
/// numbers and Copy, the failing line carries `span.l.err` and its sr-only
/// words, and a `render=false` fence is the same view with no pill.
#[test]
fn diagram_source_highlight() {
    let source = "flowchart TD\n  subgraph S\n    A[One] --> B\n    click A x\n  end\n  %% done\n";
    let page = html(&render(&fence(source)));
    assert!(
        page.contains("<span class=\"t-keyword\">flowchart</span>"),
        "{page}"
    );
    assert!(
        page.contains("<span class=\"t-keyword\">subgraph</span>"),
        "{page}"
    );
    assert!(
        page.contains("<span class=\"t-punct\">--&gt;</span>"),
        "{page}"
    );
    assert!(page.contains("t-string"), "{page}");
    assert!(
        page.contains("<span class=\"t-comment\">%% done</span>"),
        "{page}"
    );
    assert_eq!(page.matches("class=\"l err\"").count(), 1, "{page}");
    let err = &page[page.find("class=\"l err\"").expect("err line")..];
    let err = &err[..err.find("</span>\n</span>").unwrap_or(err.len())];
    assert!(
        err.contains("Error on this line:") && err.contains("click"),
        "{err}"
    );
    assert!(page.contains("id=\"x-code-1-src-l4\""), "{page}");
    assert!(
        page.contains("data-act=\"copy\"") && page.contains("6 lines"),
        "{page}"
    );
    assert_eq!(
        visible(&page).matches("click A x").count(),
        1,
        "the source appears once: {page}"
    );

    let off = html(&render(
        "```mermaid {render=false}\nflowchart TD\n  A --> B\n```\n",
    ));
    assert!(
        !off.contains("<hex-diagram") && !off.contains("hex-pill") && !off.contains("hex-error"),
        "{off}"
    );
    assert!(
        off.contains("<span class=\"t-keyword\">flowchart</span>"),
        "{off}"
    );
    assert!(
        off.contains("data-act=\"copy\"") && !off.contains("l err"),
        "{off}"
    );
}

/// The "Diagram as text" details of a block, as HTML.
fn alt(html: &str) -> &str {
    let at = html
        .find("<details class=\"dg-text\"")
        .unwrap_or_else(|| panic!("no text alternative in {html}"));
    let rest = &html[at..];
    &rest[..rest
        .find("</details>")
        .unwrap_or_else(|| panic!("no end of details: {rest}"))]
}

/// `rows` without the `a.cm` comment marks, which end every node row: what
/// is left holds the `%% link` anchors alone.
fn links(rows: &str) -> String {
    let mut out = String::new();
    let mut rest = rows;
    while let Some(open) = rest.find("<a class=\"cm\"") {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        rest = tail.find("</a>").map_or("", |end| &tail[end + 4..]);
    }
    out.push_str(rest);
    out
}

/// The text alternative of `source` as visible text, one row per line.
fn alt_text(source: &str) -> String {
    let page = html(&render(&fence(source)));
    visible(&alt(&page).replace("</li>", "\n"))
}

/// The position of `needle` in `text`, which must hold it.
fn at(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("no {needle:?} in {text}"))
}

/// S-3536, flowchart: steps in source order, a decision's question and one
/// sentence per outgoing edge; "return to" for an earlier step; the one
/// unlabelled edge "Otherwise", the further ones "Or". Red first: the stub
/// wrote no details at all.
#[test]
fn text_alternative_per_type() {
    let text =
        alt_text("flowchart TD\n  A[Start] --> Q{Signed?}\n  Q -->|yes| C[Ship]\n  Q -->|no| A\n");
    for part in [
        "Step 1: Start",
        "Step 2, question: Signed?",
        "If yes, go to step 3",
        "If no, return to step 1",
        "Step 3: Ship",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(
        at(&text, "Step 1:") < at(&text, "Step 2,") && at(&text, "Step 2,") < at(&text, "Step 3:")
    );

    let text = alt_text("flowchart TD\n  Q{Ok?}\n  Q -->|yes| A\n  Q --> B\n");
    assert!(text.contains("If yes, go to step 2"), "{text}");
    assert!(text.contains("Otherwise, go to step 3"), "{text}");
    let text = alt_text("flowchart TD\n  Q{Which?}\n  Q --> A\n  Q --> B\n  Q --> C\n");
    assert!(
        at(&text, "Otherwise, go to step 2") < at(&text, "Or go to step 3"),
        "{text}"
    );
    assert!(text.contains("Or go to step 4"), "{text}");
    // An arrowless edge is not read as directed.
    let text = alt_text("flowchart TD\n  A --- B\n");
    assert!(
        text.contains("Linked to step 2") && !text.contains("go to step 2"),
        "{text}"
    );

    let text = alt_text(
        "sequenceDiagram\n  participant B as Browser\n  participant G as Gate\n  B->>G: GET /form\n  G-->>B: 200\n  B->>G: POST /answer\n",
    );
    assert!(text.contains("3. Browser to Gate: POST /answer"), "{text}");
    assert!(at(&text, "1. Browser to Gate: GET /form") < at(&text, "2. Gate to Browser: 200"));

    let text = alt_text(
        "stateDiagram-v2\n  [*] --> pending\n  pending --> active : claimed\n  active --> done\n  done --> [*]\n",
    );
    for part in [
        "From pending on claimed to active",
        "From active to done",
        "Starts at pending",
        "Ends after done",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }

    let text = alt_text(
        "classDiagram\n  class Block {\n    +int size\n    +grow()\n  }\n  Block <|.. Decision\n  Record --* Block\n",
    );
    assert!(text.contains("Decision implements Block"), "{text}");
    assert!(
        text.contains("Block has Record") || text.contains("Record has Block"),
        "{text}"
    );
    assert!(
        text.contains("+int size") && text.contains("+grow()"),
        "{text}"
    );

    let text = alt_text(
        "erDiagram\n  RECORD ||--o{ THREAD : has\n  RECORD {\n    string id PK\n    string title\n  }\n",
    );
    assert!(text.contains("RECORD has zero or more THREAD"), "{text}");
    assert!(text.contains("string id") && text.contains("PK"), "{text}");
}

/// Each node row is `li#x-<id>--<node id>[data-n]`, in source order.
#[test]
fn text_alternative_rows() {
    let page = html(&render(&fence("flowchart TD\n  A --> B\n  B --> C\n")));
    for (n, id) in ["A", "B", "C"].iter().enumerate() {
        let row = format!(
            "<li id=\"x-code-1--{}\" data-n=\"{}\"",
            id.to_lowercase(),
            n + 1
        );
        assert!(alt(&page).contains(&row), "{row} in {page}");
    }
    let all = ids(&page);
    let mut sorted = all.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), all.len(), "duplicate ids {all:?}");
}

/// A sequence note says it is a note and which participants it sits over or
/// beside; a plain message is not a note.
#[test]
fn sequence_note_rows() {
    let text = alt_text(
        "sequenceDiagram\n  participant B as Browser\n  participant G as Gate\n  Note over B,G: hand off\n  Note left of B: waits\n  Note right of G: logs\n  B->>G: hi\n",
    );
    assert!(
        text.contains("1. Note over Browser, Gate: hand off"),
        "{text}"
    );
    assert!(text.contains("2. Note left of Browser: waits"), "{text}");
    assert!(text.contains("3. Note right of Gate: logs"), "{text}");
    assert!(
        text.contains("4. Browser to Gate: hi") && !text.contains("Note: hi"),
        "{text}"
    );
}

/// C-3543 lists a class row's members and then the relations; the reader
/// keeps no annotation, so `<<interface>>` is not shown. Red first: no rows.
#[test]
fn class_annotation_not_shown() {
    let text = alt_text("classDiagram\n  class Shape {\n    <<interface>>\n    +area()\n  }\n");
    assert!(text.contains("Shape") && text.contains("+area()"), "{text}");
    assert!(!text.contains("interface"), "{text}");
}

/// S-3531: a legend only for `:::human`, `:::agent` or both line styles.
#[test]
fn diagram_legend() {
    let page = html(&render(&fence(
        "flowchart TD\n  A:::human --> B\n  B -.-> C:::agent\n",
    )));
    let legend = &page[at(&page, "<ul class=\"legend\"")..];
    let legend = &legend[..at(legend, "</ul>")];
    for part in [
        "brass outline: human",
        "cyan outline: agent",
        "dotted line: wait or return",
    ] {
        assert!(legend.contains(part), "{part} in {legend}");
    }
    assert!(
        at(&page, "<ul class=\"legend\"") < at(&page, "class=\"tools\""),
        "{page}"
    );
    // The legend and the toolbar are chrome: the text projection skips both.
    assert!(
        page.contains("<ul class=\"legend\" data-proj=\"skip\">"),
        "{page}"
    );
    assert!(
        page.contains("<div class=\"tools\" data-proj=\"skip\" role=\"group\""),
        "{page}"
    );
    assert!(alt(&page).contains("human"), "the chip word stays: {page}");

    let human = html(&render(&fence("flowchart TD\n  A:::human --> B\n")));
    assert!(
        human.contains("brass outline: human") && !human.contains("dotted line"),
        "{human}"
    );
    let dotted = html(&render(&fence("flowchart TD\n  A --> B\n  B -.-> C\n")));
    assert!(dotted.contains("dotted line: wait or return"), "{dotted}");
    let only_dotted = html(&render(&fence("flowchart TD\n  A -.-> B\n")));
    assert!(!only_dotted.contains("class=\"legend\""), "{only_dotted}");
    let none = html(&render(&fence("flowchart TD\n  A --> B\n")));
    assert!(!none.contains("class=\"legend\""), "{none}");
}

/// S-3529, render half: a valid `%% link` is a link in its row, one that
/// names no node, a scheme, `//`, a climb, `%2e%2e` or a missing anchor is not.
#[test]
fn diagram_links() {
    let source = "## Release steps\n\n```mermaid\nflowchart TD\n  Q[Ready?] --> A\n  %% link Q #release-steps\n  %% link A ../plans/x.md\n```\n";
    let page = html(&render(source));
    let rows = alt(&page);
    let q = &rows[at(rows, "id=\"x-code-1--q\"")..];
    assert!(
        q[..at(q, "</li>")].contains("<a href=\"#release-steps\""),
        "{rows}"
    );
    let a = &rows[at(rows, "id=\"x-code-1--a\"")..];
    assert!(
        a[..at(a, "</li>")].contains("<a href=\"/r/plans/x.md\""),
        "{rows}"
    );

    for bad in [
        "javascript:x",
        "//evil",
        "../../../../etc/passwd",
        "%2e%2e/x",
        "#missing",
    ] {
        let page = html(&render(&fence(&format!(
            "flowchart TD\n  A --> B\n  %% link A {bad}\n"
        ))));
        assert!(!links(alt(&page)).contains("<a "), "{bad}: {page}");
    }
    let page = html(&render(&fence("flowchart TD\n  A --> B\n  %% link Z #a\n")));
    assert!(!links(alt(&page)).contains("<a "), "{page}");
}

/// C-3540 item 5: a drawn block holds a closed "Diagram source" `details`
/// with the source as the nested highlighted code block `x-<id>-src`, before
/// "Diagram as text".
#[test]
fn diagram_source_details() {
    let page = html(&render(&fence("flowchart TD\n  A --> B")));
    let open = "<details class=\"dg-src\"><summary data-proj=\"skip\">Diagram source</summary>";
    assert!(page.contains(open), "{page}");
    let src = &page[at(&page, open)..];
    let src = &src[..at(src, "</details>")];
    assert!(src.contains("id=\"x-code-1-src\""), "{src}");
    assert!(src.contains("t-keyword"), "{src}");
    assert!(
        at(&page, open) < at(&page, "<details class=\"dg-text\""),
        "{page}"
    );
}

/// S-3529: a `%% link` to a heading below the diagram is a link; a missing
/// anchor still is not.
#[test]
fn diagram_link_to_a_later_heading() {
    let body = "```mermaid\nflowchart TD\n  Q[Ready?] --> A\n  %% link Q #{}\n```\n\n## Later\n";
    let page = html(&render(&body.replace("{}", "later")));
    let rows = alt(&page);
    assert!(rows.contains("<a href=\"#later\""), "{rows}");
    let page = html(&render(&body.replace("{}", "missing")));
    assert!(!links(alt(&page)).contains("<a "), "{page}");
}

/// C-3543: a class relation with a cardinality says it ("Record has many Block").
#[test]
fn class_relation_cardinality() {
    let text = alt_text("classDiagram\n  Record \"1\" *-- \"*\" Block\n");
    assert!(text.contains("Record has many Block"), "{text}");
    let text = alt_text("classDiagram\n  Record \"1\" *-- \"0..1\" Block\n");
    assert!(text.contains("Record has zero or one Block"), "{text}");
    let text = alt_text("classDiagram\n  Record *-- Block\n");
    assert!(text.contains("Record has Block"), "{text}");
}

/// C-3543 amendment: a block with unread lines says which, by file line.
#[test]
fn reader_unread_lines_render() {
    let page = html(&render(&fence(
        "flowchart TD\n  A --> B\n  wibble wobble ???\n  B --> C\n  another ???\n",
    )));
    assert!(
        alt(&page).contains("The console could not read lines 4, 6; the source shows them."),
        "{page}"
    );
    let clean = html(&render(&fence("flowchart TD\n  A --> B\n")));
    assert!(!alt(&clean).contains("could not read"), "{clean}");
}

/// S-3540, render half: with no caption the figure has no `figcaption` and
/// the text alternative carries the content.
#[test]
fn lint_diagram_no_alt_render() {
    let page = html(&render(&fence("flowchart TD\n  A[Draft] --> B[Publish]\n")));
    assert!(!page.contains("<figcaption id="), "{page}");
    assert!(
        page.contains("aria-label=\"diagram, scrollable\""),
        "{page}"
    );
    let text = visible(&alt(&page).replace("</li>", "\n"));
    assert!(
        text.contains("Step 1: Draft") && text.contains("Step 2: Publish"),
        "{text}"
    );
    assert!(
        alt(&page).contains("<summary>Diagram as text</summary>"),
        "{page}"
    );
}

/// S-3514: a label of 90 columns is complete in its row.
#[test]
fn diagram_label_columns() {
    let label = "w".repeat(89) + "x";
    assert_eq!(label.len(), 90);
    let text = alt_text(&format!("flowchart TD\n  A[\"{label}\"] --> B\n"));
    assert!(text.contains(&format!("Step 1: {label}")), "{text}");
}

/// The text alternative of `source` as HTML.
fn alt_html(source: &str) -> String {
    alt(&html(&render(&fence(source)))).to_owned()
}

/// Every `ul` and `li` the text alternative opens it also closes.
fn assert_balanced(markup: &str) {
    for (open, close) in [("<ul", "</ul>"), ("<li", "</li>")] {
        assert_eq!(
            markup.matches(open).count(),
            markup.matches(close).count(),
            "{markup}"
        );
    }
}

/// C-3543: a flowchart group is a headed sublist holding its steps.
#[test]
fn text_alternative_flowchart_group() {
    let markup = alt_html("flowchart TD\n  subgraph G[Group]\n    A --> B\n  end\n  B --> C\n");
    assert!(markup.contains("<li>Group<ul>"), "{markup}");
    let group = &markup[at(&markup, "<li>Group<ul>")..];
    let (inside, after) = group.split_at(at(group, "</ul></li><li id=\"x-code-1--c\""));
    assert!(
        inside.contains("Step 1: A") && inside.contains("Step 2: B"),
        "{inside}"
    );
    assert!(after.contains("Step 3: C"), "{after}");
    assert_balanced(&markup);
}

/// C-3543: sequence frames are headed sublists, nested ones nest, an empty
/// trailing frame still closes, and the lists stay balanced.
#[test]
fn text_alternative_sequence_frames() {
    let markup = alt_html(
        "sequenceDiagram\n  participant A\n  participant B\n  alt ok\n    A->>B: one\n  else bad\n    A->>B: two\n    loop each\n      loop inner\n        B->>A: three\n      end\n    end\n  end\n  opt empty\n  end\n",
    );
    assert_balanced(&markup);
    let text = visible(&markup.replace("</li>", "\n"));
    for part in [
        "Alternative: ok",
        "1. A to B: one",
        "Otherwise: bad",
        "2. A to B: two",
        "Loop: each",
        "Loop: inner",
        "3. B to A: three",
        "Optional: empty",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let order = [
        "Alternative: ok",
        "Otherwise: bad",
        "Loop: each",
        "Loop: inner",
        "3. B to A: three",
        "Optional: empty",
    ];
    for pair in order.windows(2) {
        assert!(
            at(&text, pair[0]) < at(&text, pair[1]),
            "{pair:?} in {text}"
        );
    }
    // The inner loop sits inside the outer one.
    let outer = &markup[at(&markup, "Loop: each")..];
    assert!(
        outer[..at(outer, "Loop: inner")].matches("<ul>").count() == 1,
        "{markup}"
    );
}

/// C-3543: an entity row lists its attributes with their keys.
#[test]
fn text_alternative_er_keys() {
    let text = alt_text(
        "erDiagram\n  RECORD {\n    string id PK\n    string owner FK\n    string note\n  }\n",
    );
    assert_eq!(text.matches("PK").count(), 1, "{text}");
    assert_eq!(text.matches("FK").count(), 1, "{text}");
    assert!(text.contains("string id PK\n"), "{text}");
    assert!(text.contains("string owner FK\n"), "{text}");
    assert!(text.contains("string note\n"), "{text}");
}

/// C-3543: start and end read as sentences, composite states included.
#[test]
fn text_alternative_state_start_end_composite() {
    let markup = alt_html(
        "stateDiagram-v2\n  [*] --> Active\n  state Active {\n    [*] --> Inner\n    Inner --> [*]\n  }\n  Active --> [*]\n",
    );
    assert_balanced(&markup);
    let text = visible(&markup.replace("</li>", "\n"));
    for part in [
        "Starts at Active",
        "Starts at Inner",
        "Ends after Inner",
        "Ends after Active",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains("[*]"), "{text}");
}

/// S-3526, server-HTML half (C-3526): every fixture of the hostile corpus
/// renders a server pill or a block whose HTML holds no `script`, no `on*`
/// attribute, no `iframe`, no `svg`, and only escaped label text: every `<`
/// opens a tag the server writes, never one the source wrote.
#[test]
fn ghsa_and_hostile_corpus_render() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/diagrams/hostile");
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "mmd"))
        .collect();
    names.sort();
    assert!(
        names.len() >= 30,
        "{} fixtures in {}",
        names.len(),
        dir.display()
    );
    for path in names {
        let source = String::from_utf8_lossy(&fs::read(&path).expect("fixture")).into_owned();
        let page = html(&render(&format!("````````mermaid\n{source}\n````````\n")));
        let name = path.file_name().expect("name").to_string_lossy();
        assert!(
            page.contains("<hex-diagram") || page.contains("<hex-pill"),
            "{name}: {page}"
        );
        assert_server_markup(&name, &page);
    }
}

/// `page` holds no banned element, no `on*` attribute, and only tags the
/// server writes: every `<` opens one, never a tag the source wrote.
fn assert_server_markup(name: &str, page: &str) {
    let opens =
        regex::Regex::new(r"<(/?)([A-Za-z][A-Za-z0-9-]*)").unwrap_or_else(|e| panic!("{e}"));
    // An `on*=` after a space outside a quoted value, or glued to a quote: text
    // inside an escaped, quoted value (`&lt;img onerror=x&gt;`) is inert.
    let on_attr = regex::Regex::new(
        r#"(?i)<[a-z][^>"']*(?:(?:"[^"]*"|'[^']*')[^>"']*)*\son[a-z]+\s*=|["']on[a-z]+\s*="#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let server_tags = [
        "hex-diagram",
        "hex-pill",
        "figure",
        "figcaption",
        "p",
        "div",
        "button",
        "ul",
        "li",
        "details",
        "summary",
        "pre",
        "code",
        "span",
        "a",
        "section",
        "h4",
    ];
    for banned in [
        "<script",
        "<iframe",
        "<svg",
        "<img",
        "<style",
        "<foreignobject",
    ] {
        assert!(
            !page.to_ascii_lowercase().contains(banned),
            "{name}: {banned} in {page}"
        );
    }
    assert!(!on_attr.is_match(page), "{name}: on* attribute in {page}");
    for tag in opens.captures_iter(page) {
        let tag = tag[2].to_ascii_lowercase();
        assert!(
            server_tags.contains(&tag.as_str()),
            "{name}: <{tag}> in {page}"
        );
    }
}

fn escape_fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/t11/render/escape")
        .join(format!("{name}.mmd"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// S-3526, escaping half: markup and quotes in labels, `accTitle`,
/// `accDescr`, a container caption, a `%% link` target, class members, ER keys
/// and sequence frame labels reach the page only as text: `<` is `&lt;`, a `"`
/// never ends an attribute value, and the page holds no source-written tag.
#[test]
fn hostile_text_is_escaped() {
    // The fence path writes `title` and `desc` in three places.
    let hostile = "q \\\" <zz> <img onerror=x>";
    let shown = "q &quot; &lt;zz&gt; &lt;img onerror=x&gt;";
    let page = html(&render(&format!(
        "```mermaid {{#fd title=\"{hostile}\" desc=\"{hostile}\"}}\nflowchart TD\n  A --> B\n```\n"
    )));
    assert!(page.contains("<hex-diagram"), "{page}");
    assert_server_markup("fence", &page);
    assert!(
        page.contains(&format!(
            "<figcaption id=\"x-fd-cap\" data-proj=\"skip\">{shown}</figcaption>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<p id=\"x-fd-desc\" data-proj=\"skip\">{shown}</p>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!("aria-label=\"{shown}, diagram, scrollable\"")),
        "{page}"
    );

    for name in ["flowchart", "sequence", "class", "er", "state"] {
        let source = escape_fixture(name);
        let page = html(&render(&fence(&source)));
        assert!(page.contains("<hex-diagram"), "{name}: {page}");
        assert_server_markup(name, &page);
        assert!(page.contains("&lt;"), "{name}: {page}");
        assert!(!page.contains("<zz"), "{name}: {page}");
        assert!(
            page.contains("&lt;zz") || page.contains("&lt;img"),
            "{name}: {page}"
        );
    }
    let page = html(&render(&fence(&escape_fixture("flowchart"))));
    assert!(page.contains("&lt;img onerror=x&gt;"), "{page}");
    assert!(page.contains("&quot;hi&quot;"), "{page}");
    let link = alt(&page);
    assert!(link.contains("href=\"/r/x%22onmouseover=y.md\""), "{link}");
    assert!(!page.contains("\"onmouseover"), "{page}");
    let cap = "Cap \\\"q\\\" <zz>";
    for body in [
        escape_fixture("flowchart"),
        "flowchart TD\n  click A x\n".to_owned(),
    ] {
        let page = html(&render(&format!(
            ":::diagram{{#d caption=\"{cap}\"}}\n{body}:::\n"
        )));
        assert_server_markup("caption", &page);
        assert!(!page.contains("<zz"), "{page}");
        assert!(page.contains("Cap &quot;q&quot; &lt;zz&gt;"), "{page}");
    }
}

/// C-3550: a fence's `title` is the caption, its `desc` the takeaway the
/// picture is described by, and its `#id` the block id, as a container's is.
#[test]
fn fence_attributes_reach_the_markup() {
    let body = "flowchart TD\n  A --> B\n";
    let source = format!("```mermaid {{#fd title=\"Hand off\" desc=\"Two steps.\"}}\n{body}```\n");
    let page = html(&render(&source));
    assert!(
        page.contains("<figcaption id=\"x-fd-cap\" data-proj=\"skip\">Hand off</figcaption>"),
        "{page}"
    );
    assert!(
        page.contains("<p id=\"x-fd-desc\" data-proj=\"skip\">Two steps.</p>"),
        "{page}"
    );
    assert_eq!(
        attr(&page, "<div class=\"pic\"", "aria-describedby"),
        "x-fd-desc"
    );
    assert_eq!(attr(&page, "<hex-diagram", "id"), "x-fd");
}

/// C-3550 precedence: a fence attribute beats `accTitle` and `accDescr`.
#[test]
fn fence_attributes_win_over_acc_lines() {
    let body = "flowchart TD\n  accTitle: Lifted\n  accDescr: Lifted text.\n  A --> B\n";
    let source = format!("```mermaid {{title=\"Authored\" desc=\"Authored text.\"}}\n{body}```\n");
    let page = html(&render(&source));
    assert!(page.contains(">Authored</figcaption>"), "{page}");
    assert!(page.contains(">Authored text.</p>"), "{page}");
    assert!(!page.contains(">Lifted</figcaption>"), "{page}");
    assert!(!page.contains(">Lifted text.</p>"), "{page}");
}

/// C-3550: a container has no `desc`; the attribute is refused, never a takeaway.
#[test]
fn container_desc_is_no_takeaway() {
    let source =
        ":::diagram{#d caption=\"Cap\" desc=\"Not a takeaway.\"}\nflowchart TD\n  A --> B\n:::\n";
    let page = html(&render(source));
    assert!(
        page.contains("`diagram` has no attribute `desc`."),
        "{page}"
    );
    assert!(!page.contains("<hex-diagram"), "{page}");
    let ok = ":::diagram{#d caption=\"Cap\"}\nflowchart TD\n  A --> B\n:::\n";
    let page = html(&render(ok));
    assert!(!page.contains("<p id=\"x-d-desc\""), "{page}");
}
