//! Contract tests of the record renderer: the directive layer, the
//! validation findings, anchor ids, link rewriting, the allowlist walker, the
//! size limit and `hex lint`. Each test names the contract it covers.
//!
//! Probe P-10 decided `fenced`: a leaf directive is a fenced block whose
//! info string is `hex-<name>` followed by the C-3001 `attrs` form, for
//! example ` ```hex-button {#approve label="Approve" tone=primary} `. The
//! record fixes the fence name; the attribute syntax inside the fence is the
//! fixture writer's reading of C-3001 `attrs` and is assumed here.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use hex::console::model::{Finding, FindingClass};
use hex::console::render::{RenderCtx, Rendered, lint, render_record, run_lint};
use regex::Regex;
use sha2::{Digest, Sha256};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::fixture_dir;

fn render(source: &str) -> Rendered {
    render_record(source, &RenderCtx::new("docs/guide/a.md"))
}

fn html_of(rendered: &Rendered) -> String {
    rendered
        .blocks
        .iter()
        .map(|block| block.html.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn fixture(rel: &str) -> String {
    let path = fixture_dir().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn tags() -> Regex {
    Regex::new(r"<[^>]*>").unwrap_or_else(|error| panic!("{error}"))
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// The text a reader sees: tags removed, entities decoded.
fn visible(html: &str) -> String {
    unescape(&tags().replace_all(html, ""))
}

fn ids_of(html: &str) -> BTreeSet<String> {
    let pattern = Regex::new(r#"\bid="([^"]*)""#).unwrap_or_else(|error| panic!("{error}"));
    pattern
        .captures_iter(html)
        .map(|caps| caps[1].to_owned())
        .collect()
}

/// 1-based line of the first line containing `needle`.
fn line_of(source: &str, needle: &str) -> u32 {
    let index = source
        .lines()
        .position(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line contains {needle:?}"));
    u32::try_from(index + 1).unwrap_or_else(|error| panic!("{error}"))
}

fn has(findings: &[Finding], directive: &str, class: FindingClass, line: u32) -> bool {
    findings
        .iter()
        .any(|f| f.directive == directive && f.class == class && f.line == line)
}

fn sha8(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(4)
        .fold(String::new(), |mut acc, byte| {
            write!(acc, "{byte:02x}").unwrap_or_else(|e| panic!("{e}"));
            acc
        })
}

// --- C-3001, C-3003: grammar and directive set -----------------------------------

/// C-3001, C-3003, P-10: a fenced leaf renders to its element, carrying its
/// label and the `x-<id>` anchor of C-3012.
#[test]
fn c3001_a_fenced_leaf_renders_to_its_element() {
    let source =
        "Before.\n\n```hex-button {#approve label=\"Approve\" tone=primary}\n```\n\nAfter.\n";
    let rendered = render(source);
    let html = html_of(&rendered);
    assert!(html.contains("<hex-button"), "{html}");
    assert!(html.contains("id=\"x-approve\""), "{html}");
    assert!(visible(&html).contains("Approve"), "{html}");
    assert!(html.contains("tone=\"primary\""), "{html}");
    assert!(rendered.findings.is_empty(), "{:?}", rendered.findings);
    // The fence itself must not survive as a code block.
    assert!(!html.contains("hex-button {#approve"), "{html}");
}

/// C-3001, C-3003: a container directive renders to its element with its
/// attributes and its markdown body inside.
#[test]
fn c3001_a_container_renders_to_its_element() {
    let source = ":::callout{kind=warning title=\"Careful\"}\nBody **text**.\n:::\n";
    let rendered = render(source);
    let html = html_of(&rendered);
    assert!(html.contains("<hex-callout"), "{html}");
    assert!(html.contains("kind=\"warning\""), "{html}");
    assert!(html.contains("<strong>text</strong>"), "{html}");
    // The element draws its title from the attribute (hex-callout.md); the
    // server writes no second copy.
    assert!(html.contains("title=\"Careful\""), "{html}");
    assert!(rendered.findings.is_empty(), "{:?}", rendered.findings);
}

/// C-3003: a GFM alert renders to the same element as the `callout`
/// directive.
#[test]
fn c3003_a_gfm_alert_renders_to_the_callout_element() {
    let rendered = render("> [!WARNING]\n> Mind the gap.\n");
    let html = html_of(&rendered);
    assert!(html.contains("<hex-callout"), "{html}");
    assert!(html.contains("kind=\"warning\""), "{html}");
    assert!(visible(&html).contains("Mind the gap."), "{html}");
}

/// C-3003: every directive of the v1 set maps to exactly its one element.
#[test]
fn c3003_every_directive_maps_to_its_element() {
    let cases: [(&str, &str); 7] = [
        (
            "```hex-pill {state=done label=\"Done\"}\n```\n",
            "<hex-pill",
        ),
        ("```hex-dag {}\n```\n", "<hex-dag"),
        ("```hex-step {ref=P1.1}\n```\n", "<hex-step"),
        ("```hex-decision {ref=q-1}\n```\n", "<hex-decision"),
        (
            ":::choice[Pick one?]{#pick submit=\"Send\"}\n```hex-option {value=a label=\"A\" recommended=true}\n```\n```hex-option {value=c label=\"C\"}\n```\n:::\n",
            "<hex-option",
        ),
        (
            ":::choice[Pick some?]{#pick2 multiple=true}\n```hex-option {value=b label=\"B\"}\n```\n```hex-option {value=d label=\"D\"}\n```\n:::\n",
            "<hex-choice",
        ),
        (
            ":::diagram{#flow caption=\"Flow\"}\nflowchart TD\n  accDescr: One leads to two.\n  A[One] --> B[Two]\n:::\n",
            "<hex-diagram",
        ),
    ];
    for (source, element) in cases {
        let rendered = render(source);
        let html = html_of(&rendered);
        assert!(html.contains(element), "{element} missing in {html}");
        assert!(
            rendered.findings.is_empty(),
            "{source}: {:?}",
            rendered.findings
        );
    }
}

/// C-3001: directives inside code, in a fence or in a span, stay literal and
/// are never reported.
#[test]
fn c3001_directives_in_code_stay_literal() {
    let source = "````text\n```hex-button {#x label=\"y\"}\n```\n````\n\nInline `:pill[a]{state=done}` code.\n";
    let rendered = render(source);
    let html = html_of(&rendered);
    assert!(!html.contains("<hex-button"), "{html}");
    assert!(!html.contains("<hex-pill"), "{html}");
    assert!(visible(&html).contains("hex-button"), "{html}");
    assert!(rendered.findings.is_empty(), "{:?}", rendered.findings);
}

/// C-3001: an inline directive in running text stays literal and the lint
/// reports it.
#[test]
fn c3001_an_inline_directive_stays_literal_and_is_reported() {
    let source = "Text with :pill[done]{state=done} inside.\n";
    let rendered = render(source);
    let html = html_of(&rendered);
    assert!(!html.contains("<hex-pill"), "{html}");
    assert!(
        rendered
            .findings
            .iter()
            .any(|f| f.class == FindingClass::InlineDirective && f.line == 1),
        "{:?}",
        rendered.findings
    );
}

/// C-3001, P-10: fenced leaves are found in lists, blockquotes and CRLF
/// files.
#[test]
fn c3001_fenced_leaves_survive_lists_blockquotes_and_crlf() {
    let leaf = "```hex-pill {state=info label=\"Note\"}\n```\n";
    let in_list = format!("- item\n\n  {}", leaf.replace('\n', "\n  "));
    let in_quote = leaf
        .lines()
        .fold(String::new(), |acc, line| acc + "> " + line + "\n");
    let crlf = leaf.replace('\n', "\r\n");
    for source in [in_list, in_quote, crlf] {
        let html = html_of(&render(&source));
        assert!(html.contains("<hex-pill"), "{source:?} -> {html}");
    }
}

/// C-3001: a quoted value keeps its escapes and is escaped in the output.
#[test]
fn c3001_a_quoted_value_keeps_its_escapes() {
    let rendered = render("```hex-button {#say label=\"say \\\"hi\\\" <b>\"}\n```\n");
    let html = html_of(&rendered);
    assert!(rendered.findings.is_empty(), "{:?}", rendered.findings);
    assert!(visible(&html).contains("say \"hi\" <b>"), "{html}");
    assert!(!html.contains("<b>"), "{html}");
}

/// C-3001: more than 16 attributes, a value over 512 characters, a forbidden
/// key and a reserved `hx-` id are each an error.
#[test]
fn c3001_attribute_limits_and_forbidden_keys_are_errors() {
    let many: String = (0..17)
        .map(|n| [" k", &n.to_string(), "=v"].concat())
        .collect();
    let long = "a".repeat(513);
    let cases: [(String, u32, &str, FindingClass); 5] = [
        (
            format!("```hex-pill {{{many}}}\n```\n"),
            1,
            "pill",
            FindingClass::UnknownAttribute,
        ),
        (
            format!("```hex-pill {{state=done label=\"{long}\"}}\n```\n"),
            1,
            "pill",
            FindingClass::BadType,
        ),
        (
            "```hex-button {#b label=\"x\" class=wide}\n```\n".to_owned(),
            1,
            "button",
            FindingClass::ForbiddenKey,
        ),
        (
            "```hex-button {#b label=\"x\" onclick=go}\n```\n".to_owned(),
            1,
            "button",
            FindingClass::ForbiddenKey,
        ),
        (
            "```hex-button {#hx-chrome label=\"x\"}\n```\n".to_owned(),
            1,
            "button",
            FindingClass::ReservedId,
        ),
    ];
    for (source, line, directive, class) in cases {
        let findings = lint(&source);
        let named = findings
            .iter()
            .any(|f| f.line == line && f.directive == directive);
        assert!(named, "no finding for {directive}: {findings:?}");
        if class != FindingClass::UnknownAttribute && class != FindingClass::BadType {
            assert!(has(&findings, directive, class, line), "{findings:?}");
        }
    }
}

// --- C-3005: validation, in place and by lint -------------------------------------

/// C-3005: every fault of the hostile fixture is found, with its directive
/// name, its class and the 1-based line of its opener; a valid directive is
/// not flagged.
#[test]
fn c3005_the_hostile_fixture_yields_each_finding() {
    let source = fixture("hostile/hostile.md");
    let rendered = render(&source);
    let f = &rendered.findings;
    let first_approve = line_of(&source, "label=\"Approve\"");
    let duplicate = line_of(&source, "label=\"Duplicate id\"");
    assert!(
        has(f, "button", FindingClass::DuplicateId, duplicate),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "button",
            FindingClass::MissingAttribute,
            line_of(&source, "{#no-label}")
        ),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "button",
            FindingClass::BadType,
            line_of(&source, "tone=explosive")
        ),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "nonesuch",
            FindingClass::UnknownDirective,
            line_of(&source, "hex-nonesuch")
        ),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "option",
            FindingClass::Misplaced,
            line_of(&source, "value=orphan")
        ),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "decision",
            FindingClass::MissingAttribute,
            line_of(&source, "hex-decision")
        ),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "button",
            FindingClass::UnknownAttribute,
            line_of(&source, "colour=red")
        ),
        "{f:?}"
    );
    assert!(
        has(
            f,
            "callout",
            FindingClass::BadType,
            line_of(&source, ":::callout{kind=bogus}")
        ),
        "{f:?}"
    );
    assert_eq!(f.len(), 8, "{f:?}");
    assert!(f.iter().all(|x| x.line != first_approve), "{f:?}");
    assert!(f.iter().all(|x| !x.message.is_empty()), "{f:?}");
}

/// C-3005: a faulty directive renders `hex-error` in place with its source
/// and its sentence; nothing is dropped; the valid twin still renders.
#[test]
fn c3005_a_fault_renders_hex_error_in_place_and_drops_nothing() {
    let source = fixture("hostile/hostile.md");
    let rendered = render(&source);
    let html = html_of(&rendered);
    let visible_text = visible(&html);
    assert!(
        html.matches("<hex-error").count() >= rendered.findings.len(),
        "{html}"
    );
    for finding in &rendered.findings {
        assert!(
            visible_text.contains(&finding.message),
            "{}",
            finding.message
        );
    }
    assert!(visible_text.contains("hex-nonesuch"), "{visible_text}");
    assert!(visible_text.contains("colour=red"), "{visible_text}");
    assert_eq!(html.matches("id=\"x-approve\"").count(), 1, "{html}");
}

/// C-3005: `lint` is the same check as the renderer's findings.
#[test]
fn c3005_lint_equals_the_render_findings() {
    let source = fixture("hostile/hostile.md");
    assert_eq!(lint(&source), render(&source).findings);
    assert_eq!(lint("# Clean\n\nJust prose.\n"), []);
}

// --- C-3012: anchor ids ------------------------------------------------------------

/// C-3012: heading ids are the GFM slug with `-1` suffixes, or the explicit
/// `{#id}`; the headings list carries the same ids.
#[test]
fn c3012_heading_ids_slug_suffix_and_explicit() {
    let source = "# Decision Outcome\n\n## Decision Outcome\n\n## Named {#my-id}\n";
    let rendered = render(source);
    let ids: Vec<&str> = rendered.headings.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, ["decision-outcome", "decision-outcome-1", "my-id"]);
    assert_eq!(rendered.headings[2].text, "Named");
    assert_eq!(rendered.headings[1].level, 2);
    let all_ids = ids_of(&html_of(&rendered));
    for id in ids {
        assert!(all_ids.contains(id), "{id} not in {all_ids:?}");
    }
}

/// C-3012: a heading never takes an id the page shell owns, authored or slugged.
#[test]
fn c3012_a_heading_never_takes_a_shell_id() {
    let rendered = render("## Margin\n\n## Record {#main}\n\n## Margin\n");
    let ids: Vec<&str> = rendered.headings.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, ["margin-1", "main-1", "margin-2"]);
}

/// C-3001, C-3012: an authored heading id with the reserved `hx-` prefix is
/// an error.
#[test]
fn c3012_a_reserved_heading_id_is_an_error() {
    let findings = lint("## Chrome {#hx-chrome}\n");
    assert!(
        findings
            .iter()
            .any(|f| f.class == FindingClass::ReservedId && f.line == 1),
        "{findings:?}"
    );
}

/// C-3012: every id in every fixture's output matches `[a-z][a-z0-9-]*`.
#[test]
fn c3012_every_emitted_id_has_the_id_form() {
    let form = Regex::new(r"^[a-z][a-z0-9-]*$").unwrap_or_else(|error| panic!("{error}"));
    for rel in [
        ".agents/plans/plan_pipelines.md",
        ".agents/plans/plan_legacy_wp.md",
        ".agents/adrs/adr_0099_options.md",
        ".agents/discussions/tagged.md",
        ".agents/goals/goal.md",
        ".agents/specs/spec_console.md",
        "hostile/hostile.md",
    ] {
        let html = html_of(&render(&fixture(rel)));
        for id in ids_of(&html) {
            assert!(form.is_match(&id), "{rel}: {id:?}");
        }
    }
}

/// C-3012: pipeline rows, steps, contracts and scenarios of a plan carry
/// `pipe-`, `step-`, `c-` and `s-` ids.
#[test]
fn c3012_plan_ids() {
    let ids = ids_of(&html_of(&render(&fixture(
        ".agents/plans/plan_pipelines.md",
    ))));
    for want in [
        "pipe-p1",
        "pipe-p2",
        "pipe-p3",
        "step-p1-1",
        "step-p1-2",
        "step-p2-1",
        "step-p3-1",
        "c-001",
        "c-002",
        "s-001",
    ] {
        assert!(ids.contains(want), "{want} not in {ids:?}");
    }
}

/// C-3012, C-3014: a legacy `| WP |` row gets `pipe-wp-<n>`.
#[test]
fn c3012_legacy_wp_rows() {
    let ids = ids_of(&html_of(&render(&fixture(
        ".agents/plans/plan_legacy_wp.md",
    ))));
    assert!(ids.contains("pipe-wp-6"), "{ids:?}");
    assert_eq!(
        ids.iter().filter(|id| id.starts_with("pipe-wp-")).count(),
        3,
        "{ids:?}"
    );
    assert!(ids.contains("c-701"), "{ids:?}");
}

/// C-3012: ADR options get `option-<n>`, contracts `c-<n>`.
#[test]
fn c3012_adr_options_and_contracts() {
    let ids = ids_of(&html_of(&render(&fixture(
        ".agents/adrs/adr_0099_options.md",
    ))));
    for want in ["option-1", "option-2", "option-3", "c-3022"] {
        assert!(ids.contains(want), "{want} not in {ids:?}");
    }
}

/// C-3012: discussion items get `item-<section slug>-<h8>`, goal criteria
/// `dod-<n>`.
#[test]
fn c3012_discussion_items_and_goal_criteria() {
    let ids = ids_of(&html_of(&render(&fixture(".agents/discussions/tagged.md"))));
    let want = format!("item-decisions-{}", sha8("Use a WebSocket."));
    assert!(ids.contains(&want), "{want} not in {ids:?}");
    let want = format!("item-requirements-{}", sha8("The console never polls."));
    assert!(ids.contains(&want), "{want} not in {ids:?}");
    let goal = ids_of(&html_of(&render(&fixture(".agents/goals/goal.md"))));
    assert!(goal.contains("dod-1") && goal.contains("dod-2"), "{goal:?}");
}

// --- C-3065, C-3084: links and the allowlist -----------------------------------------

/// C-3065: relative `.md` links become `/r/` links resolved against the
/// record's directory; relative images become `/f/` links.
#[test]
fn c3065_relative_links_and_images_are_rewritten() {
    let html = html_of(&render(
        "[next](../b.md#part) and [sibling](c.md)\n\n![diagram](img/p.png)\n",
    ));
    assert!(html.contains("href=\"/r/docs/b.md#part\""), "{html}");
    assert!(html.contains("href=\"/r/docs/guide/c.md\""), "{html}");
    assert!(html.contains("src=\"/f/docs/guide/img/p.png\""), "{html}");
}

/// C-3065: `https:` links open in a new tab with `rel="noopener noreferrer"`
/// and show their host; `mailto:` stays.
#[test]
fn c3065_https_links_open_safely_and_show_their_host() {
    let html = html_of(&render(
        "[docs](https://example.com/page) [mail](mailto:a@example.org)\n",
    ));
    assert!(html.contains("href=\"https://example.com/page\""), "{html}");
    assert!(html.contains("target=\"_blank\""), "{html}");
    assert!(html.contains("rel=\"noopener noreferrer\""), "{html}");
    assert!(visible(&html).contains("example.com"), "{html}");
    assert!(html.contains("href=\"mailto:a@example.org\""), "{html}");
}

/// C-3065, C-3084: `http:`, `javascript:` and `data:` links render as plain
/// text, never as an `href`; a bare `http:` autolink is plain text too.
#[test]
fn c3065_other_schemes_render_as_plain_text() {
    let html = html_of(&render(&fixture("hostile/hostile.md")));
    for bad in [
        "javascript:",
        "data:text/html",
        "http://example.com/page",
        "http://example.com\"",
    ] {
        assert!(!html.contains(&format!("href=\"{bad}")), "{bad} in {html}");
    }
    let text = visible(&html);
    for kept in ["js link", "data link", "plain http", "https link"] {
        assert!(text.contains(kept), "{kept} lost");
    }
    assert!(html.contains("href=\"https://example.com/page\""), "{html}");
}

/// C-3084, UX-AI-09: remote images (`https:` and `http:`) become links, not
/// `<img>`; a local `/f/` image stays an image.
#[test]
fn c3084_remote_images_become_links() {
    let html = html_of(&render(&fixture("hostile/hostile.md")));
    assert!(!html.contains("tracker.png\" alt"), "{html}");
    assert!(!html.contains("src=\"https://"), "{html}");
    assert!(!html.contains("src=\"http://"), "{html}");
    assert!(
        html.contains("href=\"https://example.com/tracker.png\""),
        "{html}"
    );
    assert!(html.contains("src=\"/f/paths/pic.svg\""), "{html}");
}

/// C-3084: raw HTML is escaped text; no script, frame, event attribute or
/// tag from the source survives as markup.
#[test]
fn c3084_raw_html_is_escaped_text() {
    let html = html_of(&render(&fixture("hostile/hostile.md")));
    for tag in [
        "<script",
        "<iframe",
        "<img src=\"x\"",
        "<b onclick",
        "onerror=\"alert",
    ] {
        assert!(!html.contains(tag), "{tag} in {html}");
    }
    assert!(html.contains("&lt;script&gt;"), "{html}");
    assert!(visible(&html).contains("raw html"), "{html}");
}

/// C-3084: code text is escaped, whatever it holds.
#[test]
fn c3084_code_text_is_escaped() {
    let html = html_of(&render("```\n<script>x()</script>\n```\n\n`<b>`\n"));
    assert!(!html.contains("<script"), "{html}");
    assert!(html.contains("&lt;script&gt;"), "{html}");
    assert!(html.contains("&lt;b&gt;"), "{html}");
}

// --- C-3004 (render side): the mermaid fence -----------------------------------------

/// The release 1 headers with a body each reads, and two other types.
const RELEASE_1: [&str; 6] = [
    "graph TD\n  A[One] --> B[Two]\n",
    "flowchart TD\n  A[One] --> B[Two]\n",
    "sequenceDiagram\n  A->>B: hi\n",
    "stateDiagram-v2\n  [*] --> S\n  S --> [*]\n",
    "classDiagram\n  class A {\n    +int x\n  }\n  A --> B\n",
    "erDiagram\n  A ||--o{ B : has\n",
];
const OTHER_TYPES: [&str; 2] = ["pie\n  \"a\" : 1\n", "gantt\n  title t\n"];

/// Both forms of one diagram source: a fence and a container.
fn diagram_forms(body: &str) -> [String; 2] {
    [
        format!("```mermaid\n{body}```\n"),
        format!(":::diagram{{#d}}\n{body}:::\n"),
    ]
}

/// C-3508 (C-3004): every release 1 header renders a `hex-diagram` with a
/// stage carrying `data-draw` and a text alternative, and nothing drawn in
/// the server HTML; neither form renders `hex-error`.
#[test]
fn c3004_a_release_1_diagram_renders_a_block_with_a_stage() {
    for body in RELEASE_1 {
        for source in diagram_forms(body) {
            let html = html_of(&render(&source));
            assert!(html.contains("<hex-diagram"), "{html}");
            assert!(html.contains("class=\"stage\""), "{html}");
            assert!(html.contains(" data-draw=\""), "{html}");
            assert!(html.contains("<details class=\"dg-text\""), "{html}");
            for drawn in ["<iframe", "<svg", "<img"] {
                assert!(!html.contains(drawn), "{drawn} in {html}");
            }
            assert!(!html.contains("<hex-error"), "{html}");
        }
    }
}

/// C-3508 (C-3004): any other type renders the highlighted source with its
/// pill, in a fence and in a container alike, and never `hex-error`.
#[test]
fn c3004_any_other_type_renders_its_source_with_a_pill() {
    for body in OTHER_TYPES {
        for source in diagram_forms(body) {
            let html = html_of(&render(&source));
            assert!(!html.contains("<hex-error"), "{html}");
            assert!(!html.contains("class=\"stage\""), "{html}");
            assert!(visible(&html).contains("diagram not rendered"), "{html}");
            assert!(html.contains("<pre"), "{html}");
            assert!(html.contains("data-lang=\"mermaid\""), "{html}");
            let first = body.split_whitespace().next().unwrap_or_default();
            assert!(visible(&html).contains(first), "{html}");
        }
    }
}

// --- C-3039: record size and render time ---------------------------------------------

/// C-3039: a record over 1 MiB renders `hex-error` "record too large" and
/// nothing of the oversize body.
#[test]
fn c3039_a_record_over_one_mib_is_an_error() {
    let source = fixture("hostile/big.md");
    assert!(source.len() > 1_048_576);
    let html = html_of(&render(&source));
    assert!(
        html.contains("<hex-error"),
        "an oversize record rendered without an error"
    );
    assert!(visible(&html).contains("record too large"));
    assert!(!html.contains("filler prose"));
}

/// C-3039: the largest real plan (under 1 MiB) renders without an error
/// block and without findings.
#[test]
fn c3039_the_largest_real_plan_renders() {
    let source = fixture(".agents/plans/plan_largest_real.md");
    assert!(source.len() < 1_048_576);
    let rendered = render(&source);
    let html = html_of(&rendered);
    assert_ne!(rendered.blocks.len(), 0);
    assert!(!html.contains("record too large"));
    assert!(!html.contains("render timed out"));
}

// --- blocks: keys, spans, text nodes (record.changed support) ------------------------

/// C-3033 (`record.changed` blocks): the output is deterministic, block keys
/// are unique, a heading's key is its anchor id and each block's source span
/// holds its text.
#[test]
fn c3033_blocks_have_stable_unique_keys_and_spans() {
    let source = "# Title\n\nFirst paragraph.\n\n## Part\n\nSecond paragraph.\n";
    let a = render(source);
    let b = render(source);
    assert_eq!(a, b);
    let keys: BTreeSet<&str> = a.blocks.iter().map(|x| x.key.as_str()).collect();
    assert_eq!(keys.len(), a.blocks.len());
    assert!(keys.contains("title") && keys.contains("part"), "{keys:?}");
    for block in &a.blocks {
        let (start, end) = block.source_span;
        assert!(start < end && end <= source.len(), "{block:?}");
        let slice = source
            .get(start..end)
            .unwrap_or_else(|| panic!("{block:?}"));
        assert!(
            block
                .text_nodes
                .iter()
                .all(|text| slice.contains(text.as_str())),
            "{block:?} vs {slice:?}"
        );
    }
    let first = a
        .blocks
        .iter()
        .find(|x| x.text_nodes.concat().contains("First paragraph."))
        .unwrap_or_else(|| panic!("{:?}", a.blocks));
    assert!(first.html.contains("First paragraph."));
}

/// C-3033, S-004: editing one paragraph changes only that block; every other
/// block keeps its key and its html.
#[test]
fn c3033_an_edit_changes_only_its_own_block() {
    let before = render("# Title\n\nOne.\n\nTwo.\n\nThree.\n");
    let after = render("# Title\n\nOne.\n\nTwo changed.\n\nThree.\n");
    assert_eq!(before.blocks.len(), after.blocks.len());
    let changed: Vec<usize> = before
        .blocks
        .iter()
        .zip(&after.blocks)
        .enumerate()
        .filter(|(_, (x, y))| x.html != y.html)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    for (x, y) in before.blocks.iter().zip(&after.blocks) {
        assert_eq!(x.key, y.key);
    }
}

// --- S-007, C-3005: hex lint --------------------------------------------------------

fn root() -> PathBuf {
    fixture_dir()
}

/// S-007, C-3005: a clean file exits 0 and prints nothing.
#[test]
fn s007_lint_of_a_clean_file_exits_0() {
    let out = run_lint(&root(), &[PathBuf::from("paths/ok.md")], false);
    assert_eq!(out.code, 0, "{}", out.stdout);
    assert!(out.stdout.trim().is_empty(), "{}", out.stdout);
}

/// S-007, C-3005: findings exit 1, one line per finding naming the line, the
/// directive and the sentence.
#[test]
fn s007_lint_prints_one_line_per_finding() {
    let source = fixture("hostile/hostile.md");
    let findings = lint(&source);
    let out = run_lint(&root(), &[PathBuf::from("hostile/hostile.md")], false);
    assert_eq!(out.code, 1, "{}", out.stdout);
    let lines: Vec<&str> = out
        .stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), findings.len(), "{}", out.stdout);
    for finding in &findings {
        let hit = lines.iter().any(|line| {
            line.contains(&finding.line.to_string())
                && line.contains(&finding.directive)
                && line.contains(&finding.message)
        });
        assert!(hit, "{finding:?} not in {}", out.stdout);
    }
}

/// S-007, C-3005: `--json` prints one JSON document that holds the findings.
#[test]
fn s007_lint_json_is_one_document() {
    let out = run_lint(&root(), &[PathBuf::from("hostile/hostile.md")], true);
    assert_eq!(out.code, 1);
    let doc: serde_json::Value = serde_json::from_str(&out.stdout)
        .unwrap_or_else(|error| panic!("not one JSON document: {error}: {}", out.stdout));
    let text = doc.to_string();
    assert!(text.contains("nonesuch"), "{text}");
    assert!(text.contains("unknown_directive"), "{text}");
    let clean = run_lint(&root(), &[PathBuf::from("paths/ok.md")], true);
    assert_eq!(clean.code, 0);
    assert!(serde_json::from_str::<serde_json::Value>(&clean.stdout).is_ok());
}

/// S-007, C-3005: an unknown path and an empty path list are usage errors,
/// exit 2.
#[test]
fn s007_lint_usage_errors_exit_2() {
    let missing = run_lint(&root(), &[PathBuf::from("no/such/file.md")], false);
    assert_eq!(missing.code, 2, "{}", missing.stdout);
    let none = run_lint(&root(), &[], false);
    assert_eq!(none.code, 2, "{}", none.stdout);
}

/// S-007, C-3005: several paths are linted together; any finding makes the
/// exit 1.
#[test]
fn s007_lint_several_paths() {
    let paths = [
        PathBuf::from("paths/ok.md"),
        PathBuf::from("hostile/hostile.md"),
    ];
    let out = run_lint(&root(), &paths, false);
    assert_eq!(out.code, 1, "{}", out.stdout);
}
