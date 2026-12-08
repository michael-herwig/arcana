//! Contract tests of the node comment targets, from `adr_0035` C-3545 and
//! `adr_0034` C-3434 as amended: the server issues `<block key>/n-<node id>`
//! on the rows of "Diagram as text", the parts index lists them, and the
//! resolution ladder places them.
//!
//! Contracts: C-3545, C-3434 as amended, C-007.

use hex::console::anchor::{self, Indexed};
use hex::console::diagram::comments;
use hex::console::diagram::model::{Accent, Node, NodeKind};
use hex::console::model::{Anchor, AnchorState, Pos, Quote};
use hex::console::render::{RenderCtx, render_record};

fn node(id: &str, label: &str, kind: NodeKind) -> Node {
    Node {
        ordinal: 1,
        id: id.to_owned(),
        label: vec![label.to_owned()],
        kind,
        accent: Accent::Human,
        line: 2,
    }
}

fn render(source: &str) -> (String, Indexed) {
    let rendered = render_record(source, &RenderCtx::new("docs/a.md"));
    let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
    (html, anchor::index(&rendered, "rev-1"))
}

const PAIR: &str = "# Answer\n\n```mermaid {#pair title=\"Answer path\" desc=\"Two steps.\"}\n\
flowchart TD\n  G{Signed?} -->|yes| D[Done]\n  G -->|no| R[Redo]\n```\n";

/// S-3537, Rust half: the row of each kind of target carries
/// `data-c="n-<node id>"` with the real id, and the index lists the key.
#[test]
fn node_comment_keys() {
    let gate = node("G", "Signed?", NodeKind::Decision);
    let target =
        comments::node_target(&gate, "x-pair").unwrap_or_else(|| panic!("a node takes a comment"));
    assert_eq!(target, "data-c=\"n-G\"");

    let (html, indexed) = render(PAIR);
    assert!(html.contains("data-c=\"n-G\""), "{html}");
    let keys: Vec<&str> = indexed.parts.iter().map(|p| p.key.as_str()).collect();
    for want in ["x-pair", "x-pair/n-G", "x-pair/n-D", "x-pair/n-R"] {
        assert!(keys.contains(&want), "{want} in {keys:?}");
    }
    let entry = indexed
        .part("x-pair/n-G")
        .unwrap_or_else(|| panic!("no entry for x-pair/n-G"));
    assert_eq!(entry.parent.as_deref(), Some("x-pair"));
    assert_eq!(entry.kind, "diagram");
    assert_eq!(
        entry.label, "Signed?",
        "the label is the node's, not the row's"
    );
    assert!(entry.text.contains("Signed?"), "{}", entry.text);
    assert!(entry.block.starts_with("x-pair"), "{}", entry.block);

    let families = [
        (
            "stateDiagram-v2\n  [*] --> Pending\n  Pending --> [*]\n",
            "n-Pending",
        ),
        (
            "classDiagram\n  class Block\n  Block --> Record\n",
            "n-Block",
        ),
        ("erDiagram\n  RECORD ||--o{ THREAD : has\n", "n-RECORD"),
        ("sequenceDiagram\n  Browser->>Gate: POST\n", "n-Browser"),
    ];
    for (source, want) in families {
        let record = format!("```mermaid {{#fam title=\"Family\" desc=\"One.\"}}\n{source}```\n");
        let (html, indexed) = render(&record);
        assert!(
            html.contains(&format!("data-c=\"{want}\"")),
            "{want}: {html}"
        );
        let key = format!("x-fam/{want}");
        assert!(indexed.part(&key).is_some(), "{key}");
    }
    // The pseudostate row does not exist, and so has no button.
    let (html, _) =
        render("```mermaid {#st title=\"S\" desc=\"One.\"}\nstateDiagram-v2\n  [*] --> A\n```\n");
    assert!(
        !html.contains("n-[*]") && !html.contains("n-start"),
        "{html}"
    );
}

/// C-3545: the button is an `a.cm` named with the node's label and the
/// caption, at the end of its row, outside the projection and the targets.
#[test]
fn node_comment_button_is_named() {
    let (html, _) = render(PAIR);
    assert!(
        html.contains(
            "aria-label=\"Comment on node &quot;Signed?&quot; in diagram &quot;Answer path&quot;\""
        ),
        "{html}"
    );
    let (_, after) = html
        .split_once("<a class=\"cm\"")
        .unwrap_or_else(|| panic!("no a.cm in {html}"));
    let (tag, _) = after.split_once('>').unwrap_or_default();
    assert!(
        tag.contains("data-proj=\"skip\"") && tag.contains("data-c-skip"),
        "{tag}"
    );
    assert!(!tag.contains("data-c=\""), "{tag}");
    assert_eq!(html.matches("<a class=\"cm\"").count(), 3, "{html}");
}

/// C-3545: pseudostates, fork and join bars, choices and notes are no target.
#[test]
fn node_targets_exclude_pseudostates() {
    for kind in [
        NodeKind::Start,
        NodeKind::End,
        NodeKind::Fork,
        NodeKind::Join,
        NodeKind::Choice,
        NodeKind::Note,
    ] {
        assert_eq!(
            comments::node_target(&node("X", "x", kind), "x-d"),
            None,
            "{kind:?}"
        );
    }
    for kind in [
        NodeKind::Process,
        NodeKind::Rounded,
        NodeKind::Stadium,
        NodeKind::Decision,
        NodeKind::Database,
        NodeKind::Circle,
        NodeKind::Composite,
        NodeKind::Class,
        NodeKind::Entity,
    ] {
        assert!(
            comments::node_target(&node("X", "x", kind), "x-d").is_some(),
            "{kind:?}"
        );
    }
}

/// C-007: any id but one with `/`, whitespace or a control character; the
/// attribute is escaped, so a quote in an id cannot leave it.
#[test]
fn node_key_grammar() {
    let odd = node("Größe", "名前", NodeKind::Process);
    assert_eq!(
        comments::node_target(&odd, "x-d").as_deref(),
        Some("data-c=\"n-Größe\"")
    );
    let quote = node("a\"b", "x", NodeKind::Process);
    assert_eq!(
        comments::node_target(&quote, "x-d").as_deref(),
        Some("data-c=\"n-a&quot;b\"")
    );
    for bad in ["a/b", "a b", "a\tb", "a\u{7}b", ""] {
        assert_eq!(
            comments::node_target(&node(bad, "x", NodeKind::Process), "x-d"),
            None,
            "{bad:?}"
        );
    }
    assert_eq!(
        comments::node_target(&node(&"a".repeat(200), "x", NodeKind::Process), "x-d"),
        None
    );
}

/// An anchor on `key` made against `indexed`.
fn anchor_on(indexed: &Indexed, key: &str) -> Anchor {
    let entry = indexed
        .part(key)
        .unwrap_or_else(|| panic!("no entry for {key}"));
    let start = entry.offset().unwrap_or(0);
    Anchor {
        rev: indexed.projection.rev.clone(),
        proj_version: indexed.projection.proj_version,
        block: entry.block.clone(),
        quote: Quote {
            exact: entry.text.clone(),
            prefix: String::new(),
            suffix: String::new(),
        },
        pos: Pos { start, end: start },
        part: Some(anchor::anchor_part(&indexed.parts, entry, true)),
    }
}

/// C-3545 with T10's ladder: a node key resolves to its row; an id that is
/// renamed with the same row text follows the text; a node that is gone is
/// orphaned on the diagram that survives.
#[test]
fn node_anchor_resolves_by_the_ladder() {
    let (_, v1) = render(PAIR);
    let stored = anchor_on(&v1, "x-pair/n-G");

    let same = anchor::resolve_indexed(&stored, &v1);
    assert_eq!(same.state, AnchorState::Anchored);
    assert_eq!(same.part.as_deref(), Some("x-pair/n-G"));

    // Same row text under a new id: found by kind and text (rung 3).
    let (_, edited) = render(&PAIR.replace('G', "Q"));
    let moved = anchor::resolve_indexed(&stored, &edited);
    assert_ne!(moved.state, AnchorState::Orphaned, "{moved:?}");
    assert_eq!(moved.part.as_deref(), Some("x-pair/n-Q"));

    // The node and its words are gone: orphaned on the diagram.
    let gone = "# Answer\n\n```mermaid {#pair title=\"Answer path\" desc=\"Two steps.\"}\n\
flowchart TD\n  P[Prepare] --> W[Wrap]\n```\n";
    let (_, v3) = render(gone);
    let lost = anchor::resolve_indexed(&stored, &v3);
    assert_eq!(lost.state, AnchorState::Orphaned, "{lost:?}");
    assert_eq!(lost.part.as_deref(), Some("x-pair"));
}

/// A fence without an id still gives its nodes keys, under the key of the
/// block the renderer lists.
#[test]
fn an_id_less_block_lists_its_nodes() {
    let (_, indexed) =
        render("# T\n\n```mermaid {title=\"Plain\" desc=\"One.\"}\nflowchart TD\n  A --> B\n```\n");
    let node = indexed
        .parts
        .iter()
        .find(|p| p.key.ends_with("/n-A"))
        .unwrap_or_else(|| panic!("no node A in {:?}", indexed.parts));
    let owner = node.parent.as_deref().unwrap_or_default();
    let owner = indexed
        .part(owner)
        .unwrap_or_else(|| panic!("no owner {owner} of {}", node.key));
    assert_eq!(owner.kind, "diagram", "{owner:?}");
}

/// The text between the first `open` and the next `close` in `html`.
fn between<'a>(html: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = html.split_once(open)?;
    rest.split_once(close).map(|(inside, _)| inside)
}

/// Every `data-c` of the page outside "Diagram as text" is a block's own, never a node's.
#[test]
fn node_keys_stay_in_the_text_rows() {
    let record = "```mermaid {#st title=\"S\" desc=\"One.\"}\nstateDiagram-v2\n  [*] --> A\n  A --> B\n  B --> [*]\n```\n";
    let (html, indexed) = render(record);
    let rows = between(&html, "<details class=\"dg-text\"", "</details>")
        .unwrap_or_else(|| panic!("no text alternative in {html}"));
    let node_rows = rows.matches("data-c=\"n-").count();
    assert_eq!(node_rows, 2, "A and B, not the [*] pseudostates: {rows}");
    assert_eq!(html.matches("data-c=\"n-").count(), node_rows, "{html}");
    assert_eq!(rows.matches("<a class=\"cm\"").count(), node_rows, "{rows}");
    let listed = indexed
        .parts
        .iter()
        .filter(|p| p.key.starts_with("x-st/n-"))
        .count();
    assert_eq!(listed, node_rows, "{:?}", indexed.parts);
    for (open, close) in [
        ("<svg", "</svg>"),
        ("<ul class=\"labels\"", "</ul>"),
        ("<div class=\"tools\"", "</div>"),
    ] {
        if let Some(inside) = between(&html, open, close) {
            assert!(!inside.contains("data-c"), "{open}: {inside}");
        }
    }
}

/// C-3545: the key is validated whole, `<block key>/n-<id>`: an id that the
/// grammar takes alone but that makes the key pass 160 characters is no target.
#[test]
fn node_key_length_counts_the_block_key() {
    let id = "a".repeat(152);
    let record = format!(
        "```mermaid {{#pair title=\"P\" desc=\"One.\"}}\nflowchart TD\n  {id}[Long] --> B[Short]\n```\n"
    );
    let (html, indexed) = render(&record);
    assert!(!html.contains(&format!("data-c=\"n-{id}\"")), "{html}");
    assert!(html.contains("data-c=\"n-B\""), "{html}");
    assert_eq!(html.matches("<a class=\"cm\"").count(), 1, "{html}");
    assert!(indexed.parts.iter().all(|p| p.key.len() <= 160));
}

/// The mark is one escaped attribute whatever the label, caption or id says.
#[test]
fn node_mark_escapes_what_the_record_says() {
    let hostile = node("a<b'c", "\"><img src=x onerror=1>", NodeKind::Process);
    let mark = comments::node_mark(&hostile, "x-d--a-b-c", Some("a\"b<c&d"));
    assert!(
        !mark.contains("<img") && !mark.contains("onerror=1>"),
        "{mark}"
    );
    let (_, label) = mark
        .split_once(" aria-label=\"")
        .unwrap_or_else(|| panic!("no aria-label in {mark}"));
    let (value, tail) = label.split_once('"').unwrap_or_default();
    assert_eq!(tail, ">Comment</a>", "the attribute ends once: {mark}");
    assert!(
        value.contains("&quot;&gt;&lt;img") && value.contains("a&quot;b&lt;c&amp;d"),
        "{value}"
    );
    let target = comments::node_target(&hostile, "x-d")
        .unwrap_or_else(|| panic!("a < and a ' are no reason to refuse"));
    assert_eq!(target, "data-c=\"n-a&lt;b&#39;c\"");
    let all = node("a\"b'c<d>e&f", "L", NodeKind::Process);
    assert_eq!(
        comments::node_target(&all, "x-d").as_deref(),
        Some("data-c=\"n-a&quot;b&#39;c&lt;d&gt;e&amp;f\"")
    );
    let mark = comments::node_mark(&all, "x-d--a", None);
    assert_eq!(mark.matches('"').count() % 2, 0, "{mark}");
    assert!(!mark.contains("a\"b") && !mark.contains("c<d"), "{mark}");

    let plain = comments::node_mark(&node("A", "Step", NodeKind::Process), "x-d--a", None);
    assert!(
        plain.contains("aria-label=\"Comment on node &quot;Step&quot;\""),
        "{plain}"
    );
    assert!(!plain.contains("in diagram"), "{plain}");
    let blank = comments::node_mark(&node("A", "Step", NodeKind::Process), "x-d--a", Some("  "));
    assert!(!blank.contains("in diagram"), "{blank}");
}

/// The text of `html` under `contracts/projection.md`: text nodes decoded,
/// `br` a newline, `data-proj="skip"` subtrees and `template` content left out.
fn dom_text(html: &str) -> String {
    const VOID: [&str; 8] = ["br", "hr", "img", "input", "meta", "link", "source", "wbr"];
    let decode = |text: &str| {
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    };
    let (mut out, mut stack, mut rest) = (String::new(), Vec::<(String, bool)>::new(), html);
    while !rest.is_empty() {
        let skipping = stack.iter().any(|(_, skip)| *skip);
        let Some(open) = rest.find('<') else {
            if !skipping {
                out.push_str(&decode(rest));
            }
            break;
        };
        let (text, tail) = rest.split_at(open);
        if !skipping {
            out.push_str(&decode(text));
        }
        let (mut quote, mut end) = (None, tail.len());
        for (at, c) in tail.char_indices().skip(1) {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if c == q => quote = None,
                (None, '>') => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        let tag = tail.get(1..end).unwrap_or_default();
        rest = tail.get(end + 1..).unwrap_or_default();
        if let Some(name) = tag.strip_prefix('/') {
            if let Some(at) = stack.iter().rposition(|(open, _)| open == name.trim()) {
                stack.truncate(at);
            }
            continue;
        }
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if name == "br" && !skipping {
            out.push('\n');
        }
        if !VOID.contains(&name.as_str()) && !tag.ends_with('/') {
            let skip = tag.contains("data-proj=\"skip\"") || name == "template";
            stack.push((name, skip));
        }
    }
    out
}

/// A line comment on a diagram's source view is checked against the block's
/// projection, so the block's DOM text must be the text nodes the server holds.
/// The caption, takeaway, legend, stage, toolbar, hidden source copy and the
/// "Diagram source" summary are skipped; the projection is the source lines of
/// the nested code figure plus the "Diagram as text" summary and rows.
#[test]
fn diagram_block_text_is_its_projection() {
    let fixture = format!(
        "{}/tests/fixtures/console-t11/plan_diagrams.md",
        env!("CARGO_MANIFEST_DIR")
    );
    let source = std::fs::read_to_string(&fixture).unwrap_or_else(|e| panic!("{fixture}: {e}"));
    let refused = "# R\n\n```mermaid {#nope title=\"Nope\"}\ngantt\n  title x\n```\n";
    // The container form reaches `project_from` through the walker, not the code renderer.
    let container = "# C\n\n:::diagram{#cd caption=\"Hand off\"}\nflowchart TD\n  A --> B\n:::\n";
    let container_refused = "# C\n\n:::diagram{#cr caption=\"Nope\"}\ngantt\n  title x\n:::\n";
    for source in [source.as_str(), refused, container, container_refused] {
        let rendered = render_record(source, &RenderCtx::new("docs/a.md"));
        let mut diagrams = rendered
            .blocks
            .iter()
            .filter(|b| b.html.contains("<hex-diagram") || b.html.contains("dg-off"))
            .peekable();
        assert!(diagrams.peek().is_some(), "the record has a diagram block");
        for block in diagrams {
            assert_eq!(
                dom_text(&block.html),
                block.text_nodes.concat(),
                "{}",
                block.html
            );
        }
    }
}

/// C-3545: a block refused after the reader ran (a check, the 33rd block) keeps
/// the text alternative, so every node row names a part the index lists under a
/// block part of the same diagram: the refused figure carries the block target.
#[test]
fn a_refused_block_with_node_rows_has_a_block_target() {
    let nodes = (0..101)
        .map(|k| format!("  n{k}\n"))
        .collect::<Vec<_>>()
        .concat();
    let checked = format!("```mermaid {{#chk title=\"Big\"}}\nflowchart TD\n{nodes}```\n");
    let one = "```mermaid\nflowchart TD\n  A --> B\n```\n\n";
    let over = one.repeat(33);
    for (source, last) in [(checked, "x-chk"), (over, "x-code-33")] {
        let (html, indexed) = render(&source);
        let (_, off) = html
            .rsplit_once("class=\"dg-off\"")
            .unwrap_or_else(|| panic!("no refused block in {html}"));
        let (head, rows) = off.split_once('>').unwrap_or_default();
        assert!(head.contains("data-c=\"\""), "{head}");
        assert!(rows.contains("data-c=\"n-"), "{rows}");
        let block = indexed
            .part(last)
            .unwrap_or_else(|| panic!("no block part {last} in {:?}", indexed.parts));
        assert_eq!(block.kind, "diagram", "{block:?}");
        let nodes: Vec<_> = indexed
            .parts
            .iter()
            .filter(|p| p.key.starts_with(&format!("{last}/n-")))
            .collect();
        assert!(!nodes.is_empty(), "{:?}", indexed.parts);
        assert!(
            nodes.iter().all(|p| p.parent.as_deref() == Some(last)),
            "{nodes:?}"
        );
    }
}
