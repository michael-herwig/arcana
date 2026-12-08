//! Contract tests of component set II's code blocks and the highlighter: fence
//! attributes, line notes, the own languages, the projection of a fence against
//! its literal, the diagram fence and the highlighter's time limits.
//! Playwright covers the browser side (`e2e/code.spec.ts`).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use hex::console::anchor::{ProjectedBlock, Projection, project, resolve};
use hex::console::model::{Anchor, AnchorState, PROJ_VERSION, Pos, Quote, Severity};
use hex::console::render::{RenderCtx, lint, render_record, run_lint};
use serde_json::Value;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{t10_dir, t10_fixture, t10_html, tag_around};

fn rules_of(source: &str) -> Vec<(String, Severity)> {
    lint(source)
        .into_iter()
        .filter_map(|finding| Some((finding.rule?, finding.severity)))
        .collect()
}

/// `data/grammar-licenses.md` is `two_face`'s acknowledgement listing,
/// byte for byte, and no bundled grammar or theme is copyleft or unlicensed.
/// `BLESS_GRAMMAR_LICENSES=1` rewrites the file after a `two-face` bump.
#[test]
fn grammar_licenses_match() {
    use two_face::acknowledgement::{LicenseType, listing};

    let all = listing();
    for license in all.for_syntaxes().iter().chain(all.for_themes()) {
        assert!(
            matches!(
                license.ty,
                LicenseType::Sublime
                    | LicenseType::Mit
                    | LicenseType::Bsd2Clause
                    | LicenseType::Bsd2ClauseFreeBsd
                    | LicenseType::Unlicense
                    | LicenseType::Bsd3Clause
                    | LicenseType::Apache2
                    | LicenseType::Wtfpl
            ),
            "{} is not a permissive licence: {:?}",
            license.rel_path.display(),
            license.ty
        );
        assert!(
            !license.text.trim().is_empty(),
            "{} has no licence text",
            license.rel_path.display()
        );
    }

    // Some licence texts carry CRLF; `.gitattributes` stores the file with LF, so compare LF.
    let expected = all.to_md().replace("\r\n", "\n");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/grammar-licenses.md");
    if std::env::var_os("BLESS_GRAMMAR_LICENSES").is_some() {
        std::fs::write(&path, &expected).unwrap_or_else(|error| panic!("{error}"));
    }
    let shipped = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(
        shipped == expected,
        "{} drifted from two_face::acknowledgement::listing(); rerun with BLESS_GRAMMAR_LICENSES=1",
        path.display()
    );
}

/// Every release archive carries the attribution file.
#[test]
fn grammar_licenses_ship_in_archives() {
    let dist = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dist-workspace.toml"),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        dist.lines().any(|line| {
            let line = line.trim_start();
            line.starts_with("include") && line.contains("crates/hex/data/grammar-licenses.md")
        }),
        "dist-workspace.toml must list the attribution file in `include`"
    );
}

/// The quoted title keeps its space and its `›`
/// through comrak's info split; the caption holds it; lines get ids from the
/// fence `#id`, and line 2 carries `hl`.
#[test]
fn code_fence_attrs() {
    let html = t10_html("code/fence-attrs.md");
    assert!(html.contains("<figcaption"), "{html}");
    assert!(
        html.contains("hex.md › console"),
        "the quoted title survives: {html}"
    );
    let line_1 = tag_around(&html, "id=\"x-rung-cfg-l1\"")
        .unwrap_or_else(|| panic!("no line 1 id in {html}"));
    let line_2 = tag_around(&html, "id=\"x-rung-cfg-l2\"")
        .unwrap_or_else(|| panic!("no line 2 id in {html}"));
    assert!(!line_1.contains("hl"), "{line_1}");
    assert!(line_2.contains("hl"), "{line_2}");
    assert!(
        html.contains("x-rung-cfg-l4"),
        "the fence has four lines: {html}"
    );
    assert_eq!(rules_of(&t10_fixture("code/fence-attrs.md")), []);
}

/// A language no grammar covers renders as plain
/// text with the chip, and `hex lint --json` reports one warning, exit 0.
#[test]
fn lint_unknown_language_warns() {
    let html = t10_html("code/unknown-language.md");
    assert!(html.contains("Plain text: no grammar for foo"), "{html}");

    let found = rules_of(&t10_fixture("code/unknown-language.md"));
    assert_eq!(found, [("unknown-language".to_owned(), Severity::Warning)]);

    let out = run_lint(
        &t10_dir().join("code"),
        &[PathBuf::from("unknown-language.md")],
        true,
    );
    assert_eq!(
        out.code, 0,
        "a warning does not fail the lint: {}",
        out.stdout
    );
    let json: Value =
        serde_json::from_str(&out.stdout).unwrap_or_else(|error| panic!("{error}: {}", out.stdout));
    assert_eq!(json.get("total").and_then(Value::as_u64), Some(1));
    let finding = json
        .pointer("/files/0/findings/0")
        .unwrap_or_else(|| panic!("no finding in {json}"));
    assert_eq!(
        finding.get("rule").and_then(Value::as_str),
        Some("unknown-language")
    );
    assert_eq!(
        finding.get("severity").and_then(Value::as_str),
        Some("warning")
    );
}

/// The UTF-16 span of `needle` in `text`.
fn span(text: &str, needle: &str) -> (u32, u32) {
    let byte = text
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in {text:?}"));
    let units = |part: &str| u32::try_from(part.encode_utf16().count()).unwrap_or(u32::MAX);
    let start = units(text.get(..byte).unwrap_or_default());
    (start, start + units(needle))
}

/// The text of `html` as the browser projects it: line breaks normalised as the
/// HTML parser does, `data-proj="skip"` and `template` subtrees left out, `br`
/// a newline, entities decoded.
fn dom_text(html: &str) -> String {
    fn decode(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('&') {
            let (before, tail) = rest.split_at(at);
            out.push_str(before);
            let hit = tail.find(';').filter(|end| *end <= 10).and_then(|end| {
                let c = match tail.get(1..end)? {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    name => {
                        let digits = name.strip_prefix('#')?;
                        let code = match digits.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => digits.parse().ok()?,
                        };
                        char::from_u32(code)?
                    }
                };
                Some((c, end + 1))
            });
            if let Some((c, used)) = hit {
                out.push(c);
                rest = tail.get(used..).unwrap_or_default();
            } else {
                out.push('&');
                rest = tail.get(1..).unwrap_or_default();
            }
        }
        out.push_str(rest);
        out
    }
    const VOID: [&str; 8] = ["br", "hr", "img", "input", "meta", "link", "source", "wbr"];
    let html = html.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::new();
    let mut stack: Vec<(String, bool)> = Vec::new();
    let mut rest = html.as_str();
    while !rest.is_empty() {
        let skipping = stack.iter().any(|(_, skip)| *skip);
        let Some(open) = rest.find('<') else {
            if !skipping {
                out.push_str(&decode(rest));
            }
            break;
        };
        if !skipping {
            out.push_str(&decode(rest.split_at(open).0));
        }
        rest = rest.split_at(open).1;
        let mut quote = None;
        let mut end = rest.len();
        for (at, c) in rest.char_indices().skip(1) {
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
        let tag = rest.get(1..end).unwrap_or_default();
        rest = rest.get(end + 1..).unwrap_or_default();
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.trim().to_ascii_lowercase();
            if let Some(at) = stack.iter().rposition(|(open, _)| *open == name) {
                stack.truncate(at);
            }
            continue;
        }
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect::<String>()
            .to_ascii_lowercase();
        if name == "br" {
            if !skipping {
                out.push('\n');
            }
            continue;
        }
        if VOID.contains(&name.as_str()) || tag.ends_with('/') {
            continue;
        }
        let skip = tag.contains("data-proj=\"skip\"") || name == "template";
        stack.push((name, skip));
    }
    out
}

/// The projection of each fence is its literal text, byte for byte, so a
/// comment anchored on the TOML block before highlighting shipped still
/// resolves `anchored` at `proj_version` 1. The browser's text of each block
/// (chrome under `data-proj="skip"` left out) is compared too, so the
/// projection cannot agree with the literal by construction alone. A trailing
/// newline is not compared: comrak's literal ends with one and a text node
/// need not.
#[test]
fn projection_equals_literal_per_language() {
    let source = t10_fixture("code/projection.md");
    let rendered = render_record(&source, &RenderCtx::new("code/projection.md"));
    let projection = project(&rendered.blocks);
    assert_eq!(projection.proj_version, 1);

    let literals = [
        "[console]\nport = 8080\nhost = \"localhost\"",
        "$ hex lint docs/a.md\n$ hex status --json\n{\"ok\": true}",
        "GET /records HTTP/1.1\nHost: 127.0.0.1\n\nHTTP/1.1 200 OK\nContent-Type: text/html",
        "crates/\n  hex/\n    src/\n  hex-ui/",
    ];
    for literal in literals {
        let shown = rendered
            .blocks
            .iter()
            .any(|block| dom_text(&block.html).trim_end_matches('\n') == literal);
        assert!(shown, "no block shows {literal:?} to the browser");
        let hit = projection
            .blocks
            .iter()
            .any(|block| block.text.trim_end_matches('\n') == literal);
        assert!(
            hit,
            "no block projects to {literal:?}: {:?}",
            projection.blocks
        );
    }

    let toml = literals.first().copied().unwrap_or_default();
    let block = projection
        .blocks
        .iter()
        .find(|block| block.text.trim_end_matches('\n') == toml)
        .unwrap_or_else(|| panic!("the TOML block is missing"));
    let (start, end) = span(&block.text, "port = 8080");
    let stored = Anchor {
        rev: "before-highlighting".to_owned(),
        proj_version: PROJ_VERSION,
        block: block.key.clone(),
        quote: Quote {
            exact: "port = 8080".to_owned(),
            prefix: "[console]\n".to_owned(),
            suffix: "\nhost".to_owned(),
        },
        pos: Pos { start, end },
        part: None,
    };
    let placed = resolve(&stored, &projection);
    assert_eq!(placed.state, AnchorState::Anchored);
    assert_eq!((placed.start, placed.end), (start, end));
    let old = Projection {
        rev: "before-highlighting".to_owned(),
        proj_version: PROJ_VERSION,
        blocks: vec![ProjectedBlock {
            key: block.key.clone(),
            text: toml.to_owned(),
        }],
    };
    assert_eq!(resolve(&stored, &old).state, AnchorState::Anchored);
}

/// A fence written with CRLF line endings projects the text the browser reads,
/// which is the literal with every line break a bare newline, and keeps one
/// numbered line per source line.
#[test]
fn a_crlf_fence_projects_without_carriage_returns() {
    let source = "```toml {#cfg}\r\na = 1\r\nb = 2\r\n```\r\n";
    let rendered = render_record(source, &RenderCtx::new("t.md"));
    let projection = project(&rendered.blocks);
    let texts: Vec<_> = projection.blocks.iter().map(|b| b.text.as_str()).collect();
    assert!(
        texts
            .iter()
            .any(|t| t.trim_end_matches('\n') == "a = 1\nb = 2"),
        "{texts:?}"
    );
    let shown = rendered
        .blocks
        .iter()
        .any(|block| dom_text(&block.html).trim_end_matches('\n') == "a = 1\nb = 2");
    assert!(shown, "the browser shows the same text");
    let html = html_of(source);
    assert!(html.contains("id=\"x-cfg-l2\""), "{html}");
    assert!(!html.contains("x-cfg-l3"), "{html}");
}

/// The caption says the text is not valid syntax and keywords
/// carry `t-keyword`.
#[test]
fn pseudo_render() {
    let html = t10_html("code/pseudo.md");
    assert!(html.contains("pseudo-code, not valid syntax"), "{html}");
    assert!(html.contains("t-keyword"), "{html}");
    assert!(
        html.contains("&lt;handler&gt;"),
        "the placeholder is escaped text: {html}"
    );
}

/// A three-space indent renders `hex-error` and keeps the
/// source; the finding is `tree-indent`.
#[test]
fn lint_tree_indent() {
    let html = t10_html("code/tree-indent.md");
    assert!(html.contains("hex-error"), "{html}");
    assert!(html.contains("hex-ui/"), "the source is kept: {html}");
    assert_eq!(
        rules_of(&t10_fixture("code/tree-indent.md")),
        [("tree-indent".to_owned(), Severity::Error)]
    );
}

/// `L9` names no line of a 3-line fence: `line-note-range`,
/// `hex-error` inline, and the list renders kept.
#[test]
fn lint_line_note_range() {
    let html = t10_html("code/line-note-range.md");
    assert!(html.contains("hex-error"), "{html}");
    assert!(
        html.contains("why this line is not there"),
        "the list is kept: {html}"
    );
    assert_eq!(
        rules_of(&t10_fixture("code/line-note-range.md")),
        [("line-note-range".to_owned(), Severity::Error)]
    );
}

/// One hostile line of 1,999 characters is under the 2,000
/// cap, so the highlighter runs; the record renders within its budget and the
/// fence text survives byte for byte. The stub half, a worker that never
/// returns and the chip "Not highlighted: time limit" on this same fixture,
/// is a unit test inside the crate (`render::highlight` and `render::code`),
/// because `Highlight` is crate-private.
#[test]
fn highlight_budget_stub() {
    let source = t10_fixture("code/hostile-1999.md");
    let started = Instant::now();
    let rendered = render_record(&source, &RenderCtx::new("code/hostile-1999.md"));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the render took {:?}",
        started.elapsed()
    );
    let keys: Vec<&str> = rendered.blocks.iter().map(|b| b.key.as_str()).collect();
    assert!(
        !keys.contains(&"render-timed-out"),
        "the record timed out as a whole: {keys:?}"
    );
    let literal = source
        .lines()
        .find(|line| line.len() == 1999)
        .unwrap_or_else(|| panic!("the fixture has its 1,999-character line"));
    let projected = project(&rendered.blocks);
    assert!(
        projected
            .blocks
            .iter()
            .any(|block| block.text.contains(literal)),
        "the fence text must survive in the projection"
    );
}

/// The p95 of `samples` in milliseconds, nearest rank.
fn p95_ms(samples: &mut [Duration]) -> f64 {
    samples.sort();
    let rank = (samples.len() * 95).div_ceil(100).max(1);
    samples
        .get(rank - 1)
        .copied()
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

/// Logs one figure for the console CI summary. Report-only: a figure over its
/// target is logged for the review and never fails a test.
fn report(name: &str, figure: &str, p95: f64, target_ms: f64) {
    let verdict = if p95 <= target_ms { "within" } else { "OVER" };
    println!("REPORT {name} {figure}: p95 {p95:.1} ms, target {target_ms:.0} ms, {verdict}");
}

/// Renders `source` until the highlighter has loaded its grammar and the fence
/// comes back highlighted (the first render of a cold language is plain and
/// queues the load). Returns the time that took, or `None` after 30 s.
fn until_highlighted(source: &str) -> Option<Duration> {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        let rendered = render_record(source, &RenderCtx::new("t.md"));
        if rendered.blocks.iter().any(|b| b.html.contains("t-")) {
            return Some(started.elapsed());
        }
        std::thread::park_timeout(Duration::from_millis(5));
    }
    None
}

/// The first render of a record with 20 fences in warm-set languages
/// takes at most 50 ms at p95 over 20 records. Run by the console CI timing
/// job in the release profile.
#[test]
#[ignore = "report only: release profile, run by the console CI timing job"]
fn render_twenty_code_blocks() {
    let langs = [
        ("json", "{\"a\": 1, \"b\": [true, null]}"),
        ("toml", "[table]\nkey = \"value\""),
        ("yaml", "key: value\nlist:\n  - a\n  - b"),
        ("bash", "echo \"hi\" | tr a b"),
        ("rust", "fn main() {\n    let x = 1;\n}"),
        ("typescript", "const x: number = 1;\nexport {};"),
        ("diff", "- old\n+ new"),
        ("markdown", "# title\n\n- item"),
    ];
    // The grammars load once per process; the cold load is measured apart.
    let cold = until_highlighted("```typescript\nlet a = 1;\n```\n");
    println!(
        "REPORT render_twenty_code_blocks typescript cold load until highlighted: {} (logged, not limited)",
        cold.map_or_else(
            || "never within 30 s".to_owned(),
            |took| format!("{:.1} ms", took.as_secs_f64() * 1000.0)
        )
    );
    for (lang, body) in langs {
        until_highlighted(&format!("```{lang}\n{body}\n```\n"));
    }
    let record = |round: usize| -> String {
        (0..20).fold(String::new(), |mut text, index| {
            let (lang, body) = langs.get(index % langs.len()).copied().unwrap_or_default();
            writeln!(text, "```{lang}\n{body}\n```\n\nfence {round}-{index}\n").ok();
            text
        })
    };
    let _ = render_record(&record(99), &RenderCtx::new("t.md"));
    let mut samples = Vec::new();
    for round in 0..20 {
        let source = record(round);
        let started = Instant::now();
        let rendered = render_record(&source, &RenderCtx::new("t.md"));
        samples.push(started.elapsed());
        assert!(
            rendered
                .blocks
                .iter()
                .filter(|b| b.html.contains("<figure"))
                .count()
                >= 20,
            "twenty fences render"
        );
    }
    report(
        "render_twenty_code_blocks",
        "20 fences",
        p95_ms(&mut samples),
        50.0,
    );
}

/// A 2,000-line Rust fence highlights within 100 ms at p95 over 20
/// renders once the grammar is warm. Run by the console CI timing job.
#[test]
#[ignore = "report only: release profile, run by the console CI timing job"]
fn highlight_latency_warm() {
    let body = (0..2000).fold(String::new(), |mut text, n| {
        writeln!(text, "let v{n} = {n};").ok();
        text
    });
    let source = format!("```rust\n{body}```\n");
    assert!(
        body.len() < 64 * 1024,
        "the fence stays under the 64 KiB cap"
    );
    let loaded = until_highlighted("```rust\nfn a() {}\n```\n");
    println!("REPORT highlight_latency_warm rust grammar loaded: {loaded:?}");
    let mut samples = Vec::new();
    let mut plain = 0;
    for _ in 0..20 {
        let started = Instant::now();
        let rendered = render_record(&source, &RenderCtx::new("t.md"));
        samples.push(started.elapsed());
        if !rendered.blocks.iter().any(|b| b.html.contains("t-")) {
            plain += 1;
        }
    }
    println!("REPORT highlight_latency_warm renders left plain by the highlighter: {plain} of 20");
    report(
        "highlight_latency_warm",
        "2,000-line Rust fence",
        p95_ms(&mut samples),
        100.0,
    );
}

fn html_of(source: &str) -> String {
    render_record(source, &RenderCtx::new("t.md"))
        .blocks
        .iter()
        .map(|block| block.html.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The values of every ` {name}="..."` attribute in `html`.
fn attr_values(html: &str, name: &str) -> Vec<String> {
    let needle = format!(" {name}=\"");
    html.split(&needle)
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap_or_default().to_owned())
        .collect()
}

/// A fence id outside the id grammar is dropped: every `id` and `href` value
/// of the page is a plain id, and the fence still renders.
#[test]
fn hostile_fence_id_never_reaches_an_attribute() {
    for id in ["a'b<c>d", "a b", "A1", "a&amp;b", "a\\\"b"] {
        let source = format!("```rust {{id=\"{id}\" title=\"t\"}}\nlet x = 1;\n```\n");
        let html = html_of(&source);
        assert!(html.contains("class=\"code"), "{id}: {html}");
        let plain = |value: &str| {
            let value = value.strip_prefix('#').unwrap_or(value);
            value
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        for name in ["id", "href", "aria-controls", "data-key", "data-copy"] {
            for value in attr_values(&html, name) {
                assert!(plain(&value), "{id}: {name}=\"{value}\" in {html}");
            }
        }
    }
}

/// A line-note link and the line ids stay escaped even for an id that passes.
#[test]
fn a_valid_fence_id_still_names_its_lines() {
    let html = html_of("```rust {id=\"ok-1\"}\nlet x = 1;\n```\n");
    assert!(html.contains("id=\"x-ok-1-l1\""), "{html}");
}

/// A language-less `{attrs}` fence reads as plain text: its attributes are no language.
#[test]
fn attrs_only_fence_has_no_language() {
    let html = html_of("```{hl=2}\none\ntwo\n```\n");
    assert!(!html.contains("language-hl"), "{html}");
    assert!(!html.contains("data-lang"), "{html}");
    assert!(!html.contains("class=\"lang\""), "{html}");
}

/// A `tree` fence is a `tree` target, a plain fence a `code` target.
#[test]
fn a_tree_fence_is_a_tree_part() {
    use hex::console::render::TargetKind;
    let rendered = render_record(
        "```tree {id=\"layout\"}\ncrates/\n  hex/\n```\n\n```toml {id=\"cfg\"}\na = 1\n```\n",
        &RenderCtx::new("t.md"),
    );
    let kind = |key: &str| rendered.parts.iter().find(|p| p.key == key).map(|p| p.kind);
    assert_eq!(
        kind("x-layout"),
        Some(TargetKind::Tree),
        "{:?}",
        rendered.parts
    );
    assert_eq!(kind("x-cfg"), Some(TargetKind::Code));
}

/// Two fences with one authored id never write one element id twice.
#[test]
fn a_repeated_fence_id_is_made_unique() {
    let html = html_of("```toml {#a}\nx = 1\n```\n\n```toml {#a}\ny = 2\n```\n");
    assert_eq!(html.matches("id=\"x-a\"").count(), 1, "{html}");
    assert_eq!(html.matches("id=\"x-a-l1\"").count(), 1, "{html}");
}

/// An id over 64 characters is a lint error, because the renderer drops it.
#[test]
fn a_fence_id_over_64_characters_is_refused() {
    let long = "a".repeat(65);
    let source = format!("```toml {{id=\"{long}\"}}\nx = 1\n```\n");
    assert_eq!(
        rules_of(&source),
        [("fence-attr-value".to_owned(), Severity::Error)]
    );
    let fits = format!("```toml {{id=\"{}\"}}\nx = 1\n```\n", "a".repeat(64));
    assert_eq!(rules_of(&fits), []);
}

/// A repeated fence attribute is reported, not silently read as its first value.
#[test]
fn a_repeated_fence_attribute_is_refused() {
    let source = "```toml {title=\"a\" title=\"b\"}\nx = 1\n```\n";
    assert_eq!(
        rules_of(source),
        [("fence-attr-value".to_owned(), Severity::Error)]
    );
}

/// A `start` beyond the number range still renders: the line numbers saturate at the top.
#[test]
fn a_huge_start_does_not_overflow() {
    let html = html_of("```toml {start=18446744073709551615}\nx = 1\ny = 2\n```\n");
    assert!(html.contains("data-n=\"18446744073709551614\""), "{html}");
}
