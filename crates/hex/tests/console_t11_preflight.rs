//! Contract tests of preflight and `%% link` checks.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use hex::console::diagram::model::{
    Accent, Group, Link, Node, NodeKind, Outline, Participant, Preflighted, Refusal, RefusalKind,
};
use hex::console::diagram::{link, preflight};

fn fixture(dir: &str, name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", dir, name]
        .iter()
        .collect();
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    String::from_utf8(bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn hostile(name: &str) -> String {
    fixture("diagrams/hostile", name)
}

fn passed(source: &str) -> Preflighted {
    preflight::preflight(source).unwrap_or_else(|refusal| panic!("{source:.40?}: {refusal:?}"))
}

fn refused(source: &str) -> Refusal {
    let outcome = preflight::preflight(source);
    assert!(
        outcome.is_err(),
        "the source is refused: {} bytes",
        source.len()
    );
    outcome
        .err()
        .unwrap_or_else(|| unreachable!("asserted above"))
}

/// Each forbidden byte is a gate refusal at its line,
/// and the first offence in the text wins.
#[test]
fn preflight_order_and_refusals() {
    let cases = [
        ("NUL", "flowchart TD\n  A-->B\u{0}\n", 2, "NUL"),
        (
            "lone CR",
            "flowchart TD\n  A-->B\r  B-->C\n",
            2,
            "carriage return",
        ),
        (
            "CR at the end",
            "flowchart TD\n  A-->B\r",
            2,
            "carriage return",
        ),
        ("U+2028", "flowchart TD\n\n  A[a\u{2028}b]\n", 3, "U+2028"),
        ("U+2029", "flowchart TD\n  A[a\u{2029}b]\n", 2, "U+2029"),
        (
            "bidi U+202E",
            "flowchart TD\n  A[a\u{202e}b]-->B\n",
            2,
            "U+202E",
        ),
        (
            "bidi U+202A",
            "flowchart TD\n  A\u{202a}-->B\n",
            2,
            "U+202A",
        ),
        (
            "bidi U+2066",
            "flowchart TD\n  A-->B\u{2066}\n",
            2,
            "U+2066",
        ),
        (
            "bidi U+2069",
            "flowchart TD\n  A-->B\u{2069}\n",
            2,
            "U+2069",
        ),
        (
            "mid BOM",
            "flowchart TD\n  A-->B\u{feff}\n",
            2,
            "byte-order mark",
        ),
        (
            "second BOM",
            "\u{feff}\u{feff}flowchart TD\n",
            1,
            "byte-order mark",
        ),
        ("C0 BEL", "flowchart TD\n  A-->B\u{7}\n", 2, "U+0007"),
        ("C0 ESC", "flowchart TD\n  A-->B\u{1b}\n", 2, "U+001B"),
        ("C1 NEL", "flowchart TD\n  A-->B\u{85}\n", 2, "U+0085"),
        ("C1 APC", "flowchart TD\n  A-->B\u{9f}\n", 2, "U+009F"),
        (
            "first offence wins",
            "flowchart TD\n  A\u{7}\n  B\u{0}\n",
            2,
            "U+0007",
        ),
    ];
    for (name, source, line, what) in cases {
        let refusal = refused(source);
        assert_eq!(refusal.kind, RefusalKind::Gate, "{name}");
        assert_eq!(refusal.line, Some(line), "{name}");
        assert!(refusal.what.contains(what), "{name}: {}", refusal.what);
    }
}

/// The byte rules run before the caps: a source that breaks a gate and a cap
/// is refused as the gate, at the gate's line.
#[test]
fn preflight_gate_before_caps() {
    let source = format!("flowchart TD\n  A\u{0}\n{}", "  A-->B\n".repeat(400));
    let refusal = refused(&source);
    assert_eq!(refusal.kind, RefusalKind::Gate);
    assert_eq!(refusal.line, Some(2));
}

/// What stays legal passes, with CRLF turned into LF, one
/// leading BOM stripped, and every other byte left as it was.
#[test]
fn preflight_normalises_and_passes() {
    let cases = [
        ("flowchart TD\r\n  A-->B\r\n", "flowchart TD\n  A-->B\n"),
        ("\u{feff}flowchart TD\n  A-->B\n", "flowchart TD\n  A-->B\n"),
        ("flowchart TD\n\tA-->B\n", "flowchart TD\n\tA-->B\n"),
        ("classDiagram\n  class Foo\n", "classDiagram\n  class Foo\n"),
        (
            "stateDiagram-v2\n  state f <<fork>>\n",
            "stateDiagram-v2\n  state f <<fork>>\n",
        ),
        (
            "flowchart TD\n  A[a<br/>b]\n",
            "flowchart TD\n  A[a<br/>b]\n",
        ),
        (
            "flowchart TD\n  A[<img onerror=x>]\n",
            "flowchart TD\n  A[<img onerror=x>]\n",
        ),
        (
            "flowchart TD\n  A[\u{5b57}\u{1f44d}]\n",
            "flowchart TD\n  A[\u{5b57}\u{1f44d}]\n",
        ),
    ];
    for (source, text) in cases {
        assert_eq!(passed(source).text, text, "{source:?}");
    }
}

/// The `title`, `desc` and `caption` attributes are held to
/// the same byte rules as the source, at the line of their element.
#[test]
fn attribute_controls_refused() {
    for name in ["title", "desc", "caption"] {
        for (value, what) in [
            ("a\u{202e}b", "U+202E"),
            ("a\u{0}b", "NUL"),
            ("a\rb", "carriage return"),
            ("a\u{2028}b", "U+2028"),
            ("a\u{85}b", "U+0085"),
            ("a\u{feff}b", "byte-order mark"),
        ] {
            let outcome = preflight::check_attribute(name, value, 10);
            let refusal = outcome
                .err()
                .unwrap_or_else(|| panic!("{name} {value:?} passed"));
            assert_eq!(refusal.kind, RefusalKind::Gate, "{name} {value:?}");
            assert_eq!(refusal.line, Some(10), "{name} {value:?}");
            assert!(refusal.what.contains(name), "{}", refusal.what);
            assert!(refusal.what.contains(what), "{}", refusal.what);
        }
        for clean in [
            "Pairing flow",
            "tab\there",
            "two\nlines",
            "crlf\r\nline",
            "\u{5b57}",
        ] {
            assert!(
                preflight::check_attribute(name, clean, 10).is_ok(),
                "{clean:?}"
            );
        }
    }
}

/// The byte rules and caps over the hostile corpus the Rust side shares with the
/// oracle: CRLF passes, a lone CR or NUL is a gate, nesting and a 16 KiB
/// token are size refusals.
#[test]
fn hostile_fixtures_preflight() {
    for name in ["crlf-all.mmd", "crlf-sequence.mmd"] {
        assert!(!passed(&hostile(name)).text.contains('\r'), "{name}");
    }
    let gates = [
        ("crlf-mixed-with-lone-cr.mmd", 3),
        ("lone-cr-between-statements.mmd", 1),
        ("lone-cr-in-label.mmd", 2),
        ("nul-in-label.mmd", 2),
        ("nul-leading.mmd", 1),
        ("nul-trailing.mmd", 3),
    ];
    for (name, line) in gates {
        let refusal = refused(&hostile(name));
        assert_eq!(refusal.kind, RefusalKind::Gate, "{name}");
        assert_eq!(refusal.line, Some(line), "{name}");
    }
    let sizes = [
        ("nesting-9-flowchart.mmd", 2, "nesting"),
        ("nesting-64-flowchart.mmd", 2, "nesting"),
        ("nesting-64-class.mmd", 3, "nesting"),
        ("nesting-1000-flowchart.mmd", 2, "nesting"),
        ("one-token-16kib-er.mmd", 2, "2048 bytes"),
        ("one-token-16kib-flowchart.mmd", 2, "2048 bytes"),
        ("one-token-16kib-sequence.mmd", 2, "2048 bytes"),
    ];
    for (name, line, unit) in sizes {
        let refusal = refused(&hostile(name));
        assert_eq!(refusal.kind, RefusalKind::Size, "{name}");
        assert_eq!(refusal.line, Some(line), "{name}");
        assert!(refusal.what.contains(unit), "{name}: {}", refusal.what);
    }
}

/// A source of exactly `total` bytes in short lines, one token per line.
fn bytes_source(total: usize) -> String {
    let mut text = String::from("flowchart TD\n");
    while text.len() + 1001 <= total {
        text.push_str(&"E".repeat(1000));
        text.push('\n');
    }
    text.push_str(&"E".repeat(total - text.len()));
    assert_eq!(text.len(), total);
    text
}

/// A source of exactly `total` lines.
fn lines_source(total: usize) -> String {
    let mut text = String::from("flowchart TD\n");
    text.push_str(&"  A-->B\n".repeat(total - 1));
    text
}

/// A source with a second line of exactly `bytes` bytes.
fn line_source(bytes: usize) -> String {
    format!("flowchart TD\n{}\n", "E".repeat(bytes))
}

/// A source of exactly `total` tokens in lines of a hundred.
fn tokens_source(total: usize) -> String {
    let mut text = String::from("flowchart TD\n");
    let mut left = total - 2;
    while left > 0 {
        let row = left.min(100);
        text.push_str(&vec!["a"; row].join(" "));
        text.push('\n');
        left -= row;
    }
    text
}

/// A source whose second line nests `depth` brackets.
fn nesting_source(depth: usize) -> String {
    format!(
        "flowchart TD\n  A{}x{}\n",
        "[".repeat(depth),
        "]".repeat(depth)
    )
}

fn cap_sources() -> [(&'static str, String, String, u32, &'static str); 5] {
    let lines = |source: &str| u32::try_from(source.lines().count()).unwrap_or(u32::MAX);
    let over_bytes = bytes_source(16 * 1024 + 1);
    let over_tokens = tokens_source(4097);
    [
        (
            "bytes",
            bytes_source(16 * 1024),
            over_bytes.clone(),
            lines(&over_bytes),
            "16384 bytes",
        ),
        (
            "lines",
            lines_source(300),
            lines_source(301),
            301,
            "300 lines",
        ),
        (
            "line bytes",
            line_source(2048),
            line_source(2049),
            2,
            "2048 bytes",
        ),
        (
            "tokens",
            tokens_source(4096),
            over_tokens.clone(),
            lines(&over_tokens),
            "4096 tokens",
        ),
        (
            "nesting",
            nesting_source(8),
            nesting_source(9),
            2,
            "nesting",
        ),
    ]
}

/// One source at each cap passes; one past it is a
/// `Size` refusal naming its unit, at the line where the cap is crossed.
#[test]
fn caps_preflight() {
    for (cap, at, over, line, unit) in cap_sources() {
        preflight::preflight(&at).unwrap_or_else(|refusal| panic!("{cap} at cap: {refusal:?}"));
        let refusal = refused(&over);
        assert_eq!(refusal.kind, RefusalKind::Size, "{cap}");
        assert_eq!(refusal.line, Some(line), "{cap}");
        assert!(refusal.what.contains(unit), "{cap}: {}", refusal.what);
    }
}

/// The at-cap sources the oracle package checks pass preflight.
#[test]
fn at_cap_fixtures_preflight() {
    for name in ["class", "er", "flowchart", "sequence", "state"] {
        let source = fixture("t11/at-cap", &format!("{name}.mmd"));
        let preflighted = preflight::preflight(&source).unwrap_or_else(|refusal| {
            panic!("{name}: {refusal:?}");
        });
        assert_eq!(preflighted.text, source, "{name}");
    }
}

/// Each cap source, at the cap and past it, and each at-cap fixture
/// takes at most 50 ms.
#[test]
fn timing_preflight_at_caps() {
    let mut sources: Vec<(String, String)> = Vec::new();
    for (cap, at, over, _, _) in cap_sources() {
        sources.push((format!("{cap} at cap"), at));
        sources.push((format!("{cap} over cap"), over));
    }
    for name in ["class", "er", "flowchart", "sequence", "state"] {
        sources.push((
            name.to_owned(),
            fixture("t11/at-cap", &format!("{name}.mmd")),
        ));
    }
    for (name, source) in sources {
        let start = Instant::now();
        let _ = preflight::preflight(&source);
        let took = start.elapsed();
        assert!(took <= Duration::from_millis(50), "{name}: {took:?}");
    }
}

fn assert_gate(name: &str, source: &str, line: u32, what: &str) {
    let refusal = refused(source);
    assert_eq!(refusal.kind, RefusalKind::Gate, "{name}");
    assert_eq!(refusal.line, Some(line), "{name}");
    assert!(refusal.what.contains(what), "{name}: {}", refusal.what);
}

/// A directive anywhere, front matter after blank lines, `$$` and
/// `javascript:` in any case are gate refusals at their line.
#[test]
fn directive_front_matter_and_url_refusals() {
    let cases = [
        (
            "directive first",
            "%%{init: {}}%%\nflowchart TD\n",
            1,
            "%%{",
        ),
        (
            "directive mid-line",
            "flowchart TD\n  A-->B %%{init: {}}%%\n",
            2,
            "%%{",
        ),
        (
            "directive in a label",
            "flowchart TD\n  A[\"x %%{init}\"]\n",
            2,
            "%%{",
        ),
        (
            "front matter",
            "---\ntitle: x\n---\nflowchart TD\n",
            1,
            "front matter",
        ),
        (
            "front matter after a blank line",
            "\n  \n---\ntitle: x\n---\nflowchart TD\n",
            3,
            "front matter",
        ),
        ("dollars", "flowchart TD\n  A[\"$$x$$\"]\n", 2, "$$"),
        (
            "javascript in a label",
            "flowchart TD\n  A[JavaScript:alert]\n",
            2,
            "javascript:",
        ),
        (
            "javascript upper case",
            "sequenceDiagram\n  A->>B: JAVASCRIPT:x\n",
            2,
            "javascript:",
        ),
        (
            "javascript in a comment",
            "flowchart TD\n%% see javascript:x\n  A-->B\n",
            2,
            "javascript:",
        ),
        (
            "a link-like word is no link line",
            "flowchart TD\n  A[linkjavascript:x]\n",
            2,
            "javascript:",
        ),
    ];
    for (name, source, line, what) in cases {
        assert_gate(name, source, line, what);
    }
}

/// Each refused statement word is refused wherever a
/// statement starts: a line, after `;`, in any case, after indentation.
#[test]
fn statement_refusals() {
    for word in [
        "click",
        "href",
        "call",
        "callback",
        "link",
        "links",
        "style",
        "classDef",
        "linkStyle",
        "cssClass",
    ] {
        for (name, source) in [
            ("own line", format!("flowchart TD\n  A-->B\n  {word} A x\n")),
            (
                "after a semicolon",
                format!("flowchart TD\n  A-->B; {word} A x\n"),
            ),
            (
                "upper case",
                format!("flowchart TD\n  A-->B\n  {} A x\n", word.to_uppercase()),
            ),
            ("tab", format!("flowchart TD\n  A-->B\n\t{word}\tA x\n")),
        ] {
            assert_gate(
                &format!("{word} {name}"),
                &source,
                if name == "after a semicolon" { 2 } else { 3 },
                &word.to_lowercase(),
            );
        }
    }
}

/// `class` is a statement to refuse in a flowchart or state diagram and a
/// declaration to keep in a class diagram.
#[test]
fn class_statement_by_type() {
    for (name, source) in [
        ("flowchart", "flowchart TD\n  A-->B\n  class A foo\n"),
        ("graph", "graph LR\n  A-->B\n  class A foo\n"),
        (
            "flowchart after a semicolon",
            "flowchart TD\n  A-->B; class A foo\n",
        ),
        ("state", "stateDiagram-v2\n  [*] --> A\n  class A foo\n"),
        ("state v1", "stateDiagram\n  [*] --> A\n  class A foo\n"),
        ("after a comment", "%% c\nflowchart TD\n  class A foo\n"),
        (
            "after accTitle",
            "accTitle: t\nflowchart TD\n class A foo\n",
        ),
        (
            "after accDescr",
            "accDescr: d\nflowchart TD\n class A foo\n",
        ),
        (
            "after an accDescr block",
            "accDescr {\n  x\n}\nflowchart TD\n class A foo\n",
        ),
        (
            "after an upper-case accTitle",
            "ACCTITLE: t\nflowchart TD\n class A foo\n",
        ),
    ] {
        let refusal = refused(source);
        assert_eq!(refusal.kind, RefusalKind::Gate, "{name}");
        assert!(refusal.what.contains("class"), "{name}: {}", refusal.what);
    }
    passed("classDiagram\n  class Foo\n  class Bar {\n    +x\n  }\n");
}

/// `@{` is refused wherever it stands.
#[test]
fn shape_refusal_preflight() {
    assert_gate(
        "shape",
        "flowchart TD\n  F@{ shape: fork }\n  F-->B\n",
        2,
        "@{",
    );
    assert_gate("in a label", "flowchart TD\n  A[\"a @{ b\"]\n", 2, "@{");
    assert_gate("in a comment", "flowchart TD\n%% @{\n  A-->B\n", 2, "@{");
}

/// What stays legal passes unchanged: the state markers, `<br>`,
/// a link line holding `javascript:` (the link checks judge its target), a comment,
/// and ordinary words that merely start with a refused word.
#[test]
fn legal_sources_pass_unchanged() {
    for source in [
        "stateDiagram-v2\n  state f <<fork>>\n  state j <<join>>\n  state c <<choice>>\n",
        "classDiagram\n  class Foo\n  <<interface>> Foo\n",
        "flowchart TD\n  A[a<br>b<BR />c]\n  A-->B\n",
        "flowchart TD\n%% click A; style B\n  A-->B\n",
        "flowchart TD\n  clicker-->styled\n  A[click here]\n",
        "flowchart TD\n  A[\"a-b---c\"]\n  A---B\n",
        "\n\nflowchart TD\n  A-->B\n",
        "flowchart TD\n  A[$5 and $6]\n",
    ] {
        assert_eq!(passed(source).text, source, "{source:?}");
    }
    // A link line holding `javascript:` passes the refusals and is lifted, its
    // target left to the link checks.
    for source in [
        "flowchart TD\n%% link A javascript:x\n  A-->B\n",
        "flowchart TD\n  %%   LINK A JavaScript:x\n  A-->B\n",
    ] {
        let preflighted = passed(source);
        assert_eq!(preflighted.text, "flowchart TD\n\n  A-->B\n", "{source:?}");
        assert_eq!(preflighted.links.len(), 1, "{source:?}");
    }
}

fn a_link(node: &str, target: &str, line: u32) -> Link {
    Link {
        node: node.to_owned(),
        target: target.to_owned(),
        line,
    }
}

/// Each lifted line becomes one empty line, a braced block one
/// per line it spanned, so every other line keeps its number.
#[test]
fn lifted_lines_keep_numbers() {
    let source = "accTitle: Pairing flow\naccDescr: One sentence.\nflowchart TD\n  A-->B\n\
                  %% link A docs/x.md#top\n  B-->C\n";
    let preflighted = passed(source);
    assert_eq!(preflighted.text, "\n\nflowchart TD\n  A-->B\n\n  B-->C\n");
    assert_eq!(preflighted.title.as_deref(), Some("Pairing flow"));
    assert_eq!(preflighted.descr.as_deref(), Some("One sentence."));
    assert_eq!(preflighted.links, [a_link("A", "docs/x.md#top", 5)]);
    assert_eq!(preflighted.line_map, [1, 2, 3, 4, 5, 6]);

    let block = passed("flowchart TD\n  accDescr {\n  line one\n\n  line two  \n}\n  A-->B\n");
    assert_eq!(block.text, "flowchart TD\n\n\n\n\n\n  A-->B\n");
    assert_eq!(block.descr.as_deref(), Some("line one\nline two"));

    let inline = passed("flowchart TD\naccDescr { all in one }\n  A-->B\n");
    assert_eq!(inline.text, "flowchart TD\n\n  A-->B\n");
    assert_eq!(inline.descr.as_deref(), Some("all in one"));

    let crlf = passed("accTitle: t\r\nflowchart TD\r\n  A-->B\r\n");
    assert_eq!(crlf.text, "\nflowchart TD\n  A-->B\n");

    // Last write wins, as in Mermaid; a blank value lifts to nothing.
    let twice = passed("accTitle: one\naccTitle: two\naccDescr:\nflowchart TD\n");
    assert_eq!(twice.title.as_deref(), Some("two"));
    assert_eq!(twice.descr, None);
    assert_eq!(twice.text, "\n\n\nflowchart TD\n");
}

/// What is not a lift stays in the text for Mermaid: a comment, a word that
/// only starts with the keyword, an unterminated or trailing-text block.
#[test]
fn unliftable_lines_stay() {
    for source in [
        "flowchart TD\n%% accTitle: no\n  A-->B\n",
        "flowchart TD\n  accTitleX: no\n  A-->B\n",
        "flowchart TD\n  accDescr no colon\n  A-->B\n",
        "flowchart TD\naccDescr {\n  never closed\n  A-->B\n",
        "flowchart TD\naccDescr { x } y\n  A-->B\n",
        "flowchart TD\n  A[accTitle: label]\n",
        "flowchart TD\n%%linked A x\n  A-->B\n",
    ] {
        let preflighted = passed(source);
        assert_eq!(preflighted.text, source, "{source:?}");
        assert_eq!(preflighted.title, None, "{source:?}");
        assert_eq!(preflighted.descr, None, "{source:?}");
        assert!(preflighted.links.is_empty(), "{source:?}");
    }
}

/// Mermaid reads `accTitle` and `accDescr` in any case, so the lift does too.
#[test]
fn acc_lines_lift_in_any_case() {
    let title = passed("flowchart TD\n  acctitle: no\n  A-->B\n");
    assert_eq!(title.title.as_deref(), Some("no"));
    assert_eq!(title.text, "flowchart TD\n\n  A-->B\n");
    let both = passed("ACCTITLE: x\nAccDescr: y\nflowchart TD\n");
    assert_eq!(both.title.as_deref(), Some("x"));
    assert_eq!(both.descr.as_deref(), Some("y"));
    assert_eq!(both.text, "\n\nflowchart TD\n");
    let block = passed("flowchart TD\nACCDESCR {\n  z\n}\n  A-->B\n");
    assert_eq!(block.descr.as_deref(), Some("z"));
    assert_eq!(block.text, "flowchart TD\n\n\n\n  A-->B\n");
}

/// Bracket depth counts across lines: a shape or a quoted label can span
/// lines, so nine opens closed only at the end are refused while nine
/// opened and closed one per line pass.
#[test]
fn nesting_counts_across_lines() {
    let spread = format!("flowchart TD\n{}{}\n", "  A(\n".repeat(9), ")".repeat(9));
    let refusal = refused(&spread);
    assert_eq!(refusal.kind, RefusalKind::Size);
    assert!(refusal.what.contains("nesting"), "{}", refusal.what);
    let per_line = format!("flowchart TD\n{}", "  A(x)\n".repeat(9));
    passed(&per_line);
}

/// A link line is read case-insensitively, the target as
/// written; the link checks judge it later.
#[test]
fn link_lines_lift() {
    let preflighted = passed(
        "flowchart TD\n  %%   LINK A  JavaScript:x \n%% link B\n%% link\n%% link C two words\n",
    );
    assert_eq!(
        preflighted.links,
        [
            a_link("A", "JavaScript:x", 2),
            a_link("B", "", 3),
            a_link("", "", 4),
            a_link("C", "two words", 5),
        ]
    );
    assert_eq!(preflighted.text, "flowchart TD\n\n\n\n\n");
}

/// From a block that starts on file line 10, the
/// map, the lifted links and the refusals carry file lines, and the label
/// names both.
#[test]
fn file_line_map() {
    let source = "accTitle: t\nflowchart TD\n%% link A x.md\n  A-->B\n";
    let preflighted = preflight::preflight_at(source, 10)
        .unwrap_or_else(|refusal| panic!("{source:?}: {refusal:?}"));
    assert_eq!(preflighted.line_map, [10, 11, 12, 13]);
    assert_eq!(preflighted.file_line(3), Some(12));
    assert_eq!(preflighted.links, [a_link("A", "x.md", 12)]);
    assert_eq!(
        preflight::locate(&preflighted, 3).as_deref(),
        Some("line 12 (diagram line 3)")
    );
    assert_eq!(preflight::locate(&preflighted, 5), None);
    assert_eq!(preflight::line_label(12, 10), "line 12 (diagram line 3)");

    let gate = preflight::preflight_at("flowchart TD\n  A-->B\n  click A x\n", 10)
        .err()
        .unwrap_or_else(|| panic!("click passed"));
    assert_eq!(gate.line, Some(12));
    let size = preflight::preflight_at(&nesting_source(9), 10)
        .err()
        .unwrap_or_else(|| panic!("nesting passed"));
    assert_eq!(size.line, Some(11));
    let header = preflight::preflight_at("%% c\ngantt\n", 10)
        .err()
        .unwrap_or_else(|| panic!("gantt passed"));
    assert_eq!(header.line, Some(11));

    // Line zero is no line: the block counts from 1.
    let zero = preflight::preflight_at("flowchart TD\n", 0)
        .unwrap_or_else(|refusal| panic!("{refusal:?}"));
    assert_eq!(zero.line_map, [1]);
}

/// Caption is `title` or `caption`, else `accTitle`; takeaway is
/// `desc`, else `accDescr`; a blank attribute is no source.
#[test]
fn caption_takeaway_precedence() {
    let source = "accTitle: From acc\naccDescr: Acc takeaway.\nflowchart TD\n";
    let mut preflighted = passed(source);
    assert_eq!(preflighted.caption.as_deref(), Some("From acc"));
    assert_eq!(preflighted.takeaway.as_deref(), Some("Acc takeaway."));

    preflight::resolve_forms(&mut preflighted, Some("Fence title"), Some("Fence desc."));
    assert_eq!(preflighted.caption.as_deref(), Some("Fence title"));
    assert_eq!(preflighted.takeaway.as_deref(), Some("Fence desc."));
    assert_eq!(preflighted.title.as_deref(), Some("From acc"));
    assert_eq!(preflighted.descr.as_deref(), Some("Acc takeaway."));

    preflight::resolve_forms(&mut preflighted, Some("  "), None);
    assert_eq!(preflighted.caption.as_deref(), Some("From acc"));
    assert_eq!(preflighted.takeaway.as_deref(), Some("Acc takeaway."));

    let mut bare = passed("flowchart TD\n");
    assert_eq!((bare.caption.clone(), bare.takeaway.clone()), (None, None));
    preflight::resolve_forms(&mut bare, Some(" Only attr "), None);
    assert_eq!(bare.caption.as_deref(), Some("Only attr"));
    assert_eq!(bare.takeaway, None);
}

/// A header outside `TABLE` stops preflight with an
/// `Unsupported` refusal at the header's line; lifted lines and comments
/// before it are skipped.
#[test]
fn header_unknown_stops() {
    let cases = [
        (
            "gantt",
            "gantt\n  title x\n",
            1,
            "`gantt`",
            Some("release 2"),
        ),
        (
            "timeline",
            "%% c\ntimeline\n",
            2,
            "`timeline`",
            Some("release 2"),
        ),
        (
            "C4Context",
            "C4Context\n",
            1,
            "`C4Context`",
            Some("boundary"),
        ),
        (
            "after lifts",
            "accTitle: t\naccDescr {\n x\n}\n\nmindmap\n  root\n",
            6,
            "`mindmap`",
            None,
        ),
        (
            "flowchart direction",
            "flowchart XX\n  A-->B\n",
            1,
            "`flowchart XX`",
            None,
        ),
        ("pie", "  pie title Pets\n", 1, "`pie`", None),
        ("empty", "", 1, "no diagram type", None),
        (
            "only comments",
            "%% c\n\naccTitle: t\n",
            1,
            "no diagram type",
            None,
        ),
    ];
    for (name, source, line, what, pointer) in cases {
        let refusal = refused(source);
        assert_eq!(refusal.kind, RefusalKind::Unsupported, "{name}");
        assert_eq!(refusal.line, Some(line), "{name}");
        assert!(refusal.what.contains(what), "{name}: {}", refusal.what);
        if let Some(pointer) = pointer {
            assert!(refusal.what.contains(pointer), "{name}: {}", refusal.what);
        }
    }
    // A gate or a cap refusal comes before the header is read.
    assert_eq!(refused("gantt\n  click A x\n").kind, RefusalKind::Gate);
    for header in [
        "flowchart TD",
        "graph LR",
        "sequenceDiagram",
        "stateDiagram-v2",
        "stateDiagram",
        "classDiagram",
        "erDiagram",
    ] {
        passed(&format!("{header}\n"));
    }
}

const RECORD: &str = ".agents/adrs/adr_0035.md";

fn node(ordinal: u32, id: &str) -> Node {
    Node {
        ordinal,
        id: id.to_owned(),
        label: vec![id.to_owned()],
        kind: NodeKind::Process,
        accent: Accent::None,
        line: 2,
    }
}

fn link_refusal(node: &str, target: &str) -> Option<Refusal> {
    let outline = Outline {
        nodes: vec![self::node(1, "A"), self::node(2, "Q")],
        ..Outline::default()
    };
    let link = a_link(node, target, 7);
    link::check(&link, &outline, RECORD, |anchor| anchor == "release-steps")
}

/// The hostile targets are refused at the link's line; the allowed links pass.
#[test]
fn link_checks() {
    for (node, target, what) in [
        ("A", "javascript:x", "scheme"),
        ("A", "JavaScript:x", "scheme"),
        ("A", "//evil", "//"),
        ("A", "../../../../etc/passwd", "worktree"),
        ("A", "%2e%2e/x", "%2e%2e"),
        ("A", "%2E%2E/x", "%2e%2e"),
        ("A", "docs/%2e%2e/x.md", "%2e%2e"),
        ("A", "#missing", "anchor"),
        ("A", "#", "anchor"),
        ("Z", "#release-steps", "node"),
        ("", "#release-steps", "node"),
        ("A", "", "no target"),
        ("A", "https://example.com", "scheme"),
        ("A", "mailto:a@example.org", "scheme"),
        ("A", "data:text/html,x", "scheme"),
        ("A", "c:/windows/x.md", "scheme"),
        ("A", "\\\\host\\share", "backslash"),
        ("A", "..\\x.md", "backslash"),
        ("A", "a b.md", "whitespace"),
        ("A", "x.md\u{0}", "whitespace"),
        ("A", "?q=1", "path"),
        ("A", "/", "path"),
        ("A", "../../../x.md", "worktree"),
        ("A", "/../x.md", "root-relative"),
        ("A", "/f/../x", "root-relative"),
        ("A", "/x/./y", "root-relative"),
        ("A", "/a/../b", "root-relative"),
        ("A", "/a/..?q=1", "root-relative"),
        ("A", "a%2fb.md", "encoded"),
        ("A", "a%2Fb.md", "encoded"),
        ("A", "a%5cb.md", "encoded"),
        ("A", "a%5Cb.md", "encoded"),
        ("A", "a%25b.md", "encoded"),
        ("A", "/docs/%2f%2fevil", "encoded"),
        ("A", "\tjavascript:x", "whitespace"),
        ("A", "\u{a0}javascript:x", "whitespace"),
    ] {
        let refusal = link_refusal(node, target)
            .unwrap_or_else(|| panic!("{node} {target:?} passed the link checks"));
        assert_eq!(refusal.kind, RefusalKind::Gate, "{target:?}");
        assert_eq!(refusal.line, Some(7), "{target:?}");
        assert!(refusal.what.contains(what), "{target:?}: {}", refusal.what);
    }
    for (node, target) in [
        ("Q", "#release-steps"),
        ("A", "../plans/x.md"),
        ("A", "../plans/x.md#top"),
        ("A", "x.md?v=1#top"),
        ("A", "./sub/./x.md"),
        ("A", "/docs/x.md"),
        ("A", "../../docs/img.svg"),
        ("A", "a..b/c.md"),
    ] {
        assert_eq!(link_refusal(node, target), None, "{node} {target:?}");
    }
}

/// An id in the outline's other collections is a node a link may name.
#[test]
fn link_checks_name_any_outline_id() {
    let mut outline = Outline::default();
    outline.participants.push(Participant {
        ordinal: 1,
        id: "P".to_owned(),
        label: "P".to_owned(),
        actor: false,
        line: 2,
    });
    outline.groups.push(Group {
        ordinal: 1,
        id: "G".to_owned(),
        title: "G".to_owned(),
        members: Vec::new(),
        depth: 1,
        line: 2,
    });
    for id in ["P", "G"] {
        let link = a_link(id, "x.md", 3);
        assert_eq!(
            link::check(&link, &outline, RECORD, |_| false),
            None,
            "{id}"
        );
    }
}

/// An ER relationship's cardinality braces (`||--o{`, `}o--o{`, `}|..|{`) are
/// not bracket nesting: nine of them are within the cap, nine real openers
/// are not.
#[test]
fn er_cardinality_braces_are_not_nesting() {
    let relations = ["||--o{"; 9]
        .iter()
        .chain(&["}o--o{", "}|..|{"])
        .enumerate()
        .map(|(k, marker)| format!("  A{k} {marker} B{k} : has\n"))
        .collect::<Vec<_>>()
        .concat();
    preflight::preflight(&format!("erDiagram\n{relations}")).expect("11 relations");
    let refusal = preflight::preflight(&nesting_source(9)).expect_err("nine real openers");
    assert!(refusal.what.contains("nesting"), "{}", refusal.what);
}

/// Only a line shaped as a relation (entity, marker pair around `--` or `..`,
/// entity) is spared its braces: an ER line that merely holds `--` and nine
/// `o{` is still counted, and so is a flowchart `A --o{`.
#[test]
fn er_relation_shape_decides_the_brace_skip() {
    let loose = format!("erDiagram\n  A -- B : {}\n", "o{".repeat(9));
    let refusal = refused(&loose);
    assert!(refusal.what.contains("nesting"), "{}", refusal.what);
    let flow = format!("flowchart TD\n  A --o{}x\n", "{".repeat(9));
    let refusal = refused(&flow);
    assert!(refusal.what.contains("nesting"), "{}", refusal.what);
    // A quoted entity name and the `..` form are relations too.
    passed(&format!(
        "erDiagram\n{}",
        "  \"A b\" }|..|{ C : has\n".repeat(10)
    ));
    // So is an entity with an alias: `A["Alias"] ||--o{ B`.
    passed(&format!(
        "erDiagram\n{}",
        "  A[\"Alias\"] ||--o{ B[\"Other\"] : has\n".repeat(10)
    ));
}
