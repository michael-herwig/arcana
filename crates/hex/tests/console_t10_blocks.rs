//! Contract tests of component set II's tabs, formats, compare and matrix
//! blocks: lint rules and their fixtures, the formats conversions and their
//! limits, the compare diff, the matrix arithmetic and the projection of each
//! block. The tabs morph is a Playwright test (`tabs-morph`).

use hex::console::model::Severity;
use hex::console::render::lint;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{t10_fixture, t10_html};

fn rules_of(rel: &str) -> Vec<(String, Severity)> {
    lint(&t10_fixture(rel))
        .into_iter()
        .filter_map(|finding| Some((finding.rule?, finding.severity)))
        .collect()
}

fn error(slug: &str) -> (String, Severity) {
    (slug.to_owned(), Severity::Error)
}

/// A YAML source with a null renders a TOML panel stating the
/// loss; an anchor and an alias are `formats-limits`; a broken TOML source is
/// `formats-parse` and stays visible; a fence with `formats="json"` renders
/// its own TOML and a derived JSON panel.
#[test]
fn formats_cases() {
    let null = t10_html("blocks/formats-null.md");
    assert!(
        null.contains("TOML has no null; null values dropped: 1"),
        "{null}"
    );
    assert!(null.contains("derived from YAML"), "{null}");
    assert_eq!(rules_of("blocks/formats-null.md"), []);

    assert_eq!(
        rules_of("blocks/formats-anchor.md"),
        [error("formats-limits")]
    );

    assert_eq!(
        rules_of("blocks/formats-broken.md"),
        [error("formats-parse")]
    );
    let broken = t10_html("blocks/formats-broken.md");
    assert!(
        broken.contains("port = = 8080"),
        "the source is shown: {broken}"
    );
    assert!(broken.contains("hex-error"), "{broken}");

    let fence = t10_html("blocks/formats-fence.md");
    assert!(fence.contains("port = 8080"), "the TOML source: {fence}");
    assert!(
        fence.contains("derived from TOML"),
        "the JSON panel: {fence}"
    );
    assert!(fence.contains("&quot;port&quot;"), "the JSON text: {fence}");
    assert_eq!(rules_of("blocks/formats-fence.md"), []);
}

/// One id per page: a `formats` fence's panels each draw a code figure, and none repeats the host's id or another panel's.
#[test]
fn formats_fence_renders_each_id_once() {
    let html = t10_html("blocks/formats-fence.md");
    let mut seen = std::collections::BTreeSet::new();
    for piece in html.split(" id=\"").skip(1) {
        let id = piece.split('"').next().unwrap_or_default();
        assert!(seen.insert(id.to_owned()), "id {id:?} twice: {html}");
    }
}

/// A diff of a JSON and a TOML fence is `diff-languages`; a
/// diff of two JSON fences differing in one line states one changed line and
/// marks it with `del` and `ins`.
#[test]
fn compare_diff() {
    assert_eq!(
        rules_of("blocks/compare-mixed.md"),
        [error("diff-languages")]
    );
    assert_eq!(rules_of("blocks/compare-diff.md"), []);
    let html = t10_html("blocks/compare-diff.md");
    assert!(html.contains("Lines changed versus before: 1"), "{html}");
    assert!(html.contains("<del"), "{html}");
    assert!(html.contains("<ins"), "{html}");
}

/// Weights of 0.95, an authored total of 4.40 against a
/// computed 4.35, a score of 6 at scale 5, a winner that is not the chosen
/// option, a tie of 3.40 and 3.404, and headers that match no option.
#[test]
fn lint_matrix() {
    assert_eq!(
        rules_of("blocks/matrix-weights.md"),
        [error("matrix-weights")]
    );
    assert_eq!(rules_of("blocks/matrix-total.md"), [error("matrix-total")]);
    assert_eq!(rules_of("blocks/matrix-score.md"), [error("matrix-score")]);

    assert_eq!(
        rules_of("blocks/matrix-outcome.md"),
        [("matrix-outcome".to_owned(), Severity::Warning)]
    );
    let outcome = t10_html("blocks/matrix-outcome.md");
    assert!(
        outcome.contains("Chosen Option"),
        "the table states the difference in text: {outcome}"
    );

    assert_eq!(rules_of("blocks/matrix-tie.md"), []);
    let tie = t10_html("blocks/matrix-tie.md");
    assert!(tie.contains("Highest: tie between"), "{tie}");
    assert!(tie.contains("3.40"), "{tie}");

    assert_eq!(rules_of("blocks/matrix-unmatched.md"), []);
    let unmatched = t10_html("blocks/matrix-unmatched.md");
    assert!(
        unmatched.contains("Columns not matched to options: no outcome check"),
        "{unmatched}"
    );
}

/// Fewer than 2 or more than 8 panels is `tabs-children`; 3 is fine.
#[test]
fn tabs_children() {
    assert_eq!(rules_of("blocks/tabs-one.md"), [error("tabs-children")]);
    assert_eq!(rules_of("blocks/tabs-nine.md"), [error("tabs-children")]);
    assert_eq!(rules_of("blocks/tabs-three.md"), []);
    let html = t10_html("blocks/tabs-three.md");
    assert!(html.contains("hex-tabs"), "{html}");
    for title in ["TOML", "JSON", "YAML"] {
        assert!(html.contains(title), "panel `{title}` is missing: {html}");
    }
}

fn rules_in(source: &str) -> Vec<(String, Severity)> {
    lint(source)
        .into_iter()
        .filter_map(|finding| Some((finding.rule?, finding.severity)))
        .collect()
}

fn formats_of(body: &str, attrs: &str) -> String {
    format!(":::formats{{#cfg{attrs}}}\n{body}\n:::\n")
}

/// Each limit of the source is a trust boundary: 16 KiB, 2,000
/// nodes, depth 32, and no YAML anchor or alias.
#[test]
fn formats_limits_are_enforced_at_each_boundary() {
    let json = |text: &str| formats_of(&format!("```json\n{text}\n```"), "");
    let limits = [error("formats-limits")];

    let array = |n: usize| format!("[{}]", vec!["1"; n].join(","));
    assert_eq!(rules_in(&json(&array(1_999))), []);
    assert_eq!(rules_in(&json(&array(2_000))), limits);

    let nested = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
    assert_eq!(rules_in(&json(&nested(31))), []);
    assert_eq!(rules_in(&json(&nested(32))), limits);
    assert_eq!(rules_in(&json(&nested(400))), limits);

    let padded = |n: usize| format!("{{\"a\": \"{}\"}}", "x".repeat(n));
    assert_eq!(rules_in(&json(&padded(16 * 1024 - 10))), []);
    assert_eq!(rules_in(&json(&padded(16 * 1024))), limits);

    for yaml in [
        "a: &x 1\nb: *x",
        "a: [&x 1, *x]",
        "- &x {k: 1}\n- *x",
        "a: &x\n  k: 1\nb:\n  <<: *x",
    ] {
        let source = formats_of(&format!("```yaml\n{yaml}\n```"), "");
        assert_eq!(rules_in(&source), limits, "{yaml}");
    }
    let quoted = formats_of("```yaml\na: \"&x *y\"\nb: 'z &w'\n```", "");
    assert_eq!(rules_in(&quoted), []);
    // An apostrophe inside a plain scalar opens no quote, so it hides no anchor.
    let apostrophe = formats_of("```yaml\n[it's, &x 1, *x]\n```", "");
    assert_eq!(rules_in(&apostrophe), limits);
    // `''` inside a single-quoted scalar is an escaped quote, not a close and reopen.
    let escaped = formats_of("```yaml\na: 'it''s &x *y'\n```", "");
    assert_eq!(rules_in(&escaped), []);
}

/// `show` and `default`, a body that is not one source fence,
/// and the fence form's own `show` and language.
#[test]
fn formats_attribute_and_body_rules() {
    let toml = "```toml\nx = 1\n```";
    for show in [
        "\"json,json\"",
        "\"json,xml\"",
        "\"\"",
        "\"json,toml,yaml,json\"",
    ] {
        let source = formats_of(toml, &format!(" show={show}"));
        assert_eq!(rules_in(&source), [error("formats-show")], "{show}");
    }
    let listed = formats_of(toml, " show=\"toml,json\" default=json");
    assert_eq!(rules_in(&listed), []);
    let unlisted = formats_of(toml, " show=\"toml,json\" default=yaml");
    assert_eq!(rules_in(&unlisted), [error("formats-default")]);
    assert_eq!(rules_in(&formats_of(toml, " default=source")), []);

    for body in [
        "Prose only.",
        "```toml\nx = 1\n```\n\n```json\n{}\n```",
        "```rust\nfn main() {}\n```",
        "",
    ] {
        assert_eq!(
            rules_in(&formats_of(body, "")),
            [error("formats-body")],
            "{body}"
        );
    }

    let fence =
        |lang: &str, formats: &str| format!("```{lang} {{formats=\"{formats}\"}}\nx = 1\n```\n");
    assert_eq!(rules_in(&fence("toml", "json,yaml")), []);
    assert_eq!(
        rules_in(&fence("toml", "json,json")),
        [error("formats-show")]
    );
    assert_eq!(rules_in(&fence("rust", "json")), [error("formats-body")]);
}

/// The losses a derived panel states, each in that panel's text.
#[test]
fn formats_panels_state_their_losses() {
    let html = |source: &str| {
        hex::console::render::render_record(source, &hex::console::render::RenderCtx::new("a.md"))
            .blocks
            .iter()
            .map(|b| b.html.as_str())
            .collect::<String>()
    };
    let yaml = html(&formats_of(
        "```yaml\n# note\nname: hex\nhuge: 18446744073709551615\n```",
        "",
    ));
    assert!(yaml.contains("Comments exist only in the source"), "{yaml}");
    assert!(
        yaml.contains("TOML cannot hold 18446744073709551615"),
        "{yaml}"
    );

    let json = html(&formats_of("```json\n[1, 2]\n```", ""));
    assert!(json.contains("TOML needs a table at the top"), "{json}");

    let order = html(&formats_of(
        "```json\n{\"t\": {\"a\": 1}, \"k\": 2}\n```",
        "",
    ));
    assert!(
        order.contains("TOML puts tables after plain keys: key order differs"),
        "{order}"
    );

    let tagged = html(&formats_of("```yaml\na: !t 1\nb: .nan\n```", ""));
    assert!(tagged.contains("YAML tags dropped"), "{tagged}");
    assert!(
        tagged.contains("JSON has no NaN or infinity; values written as null: 1"),
        "{tagged}"
    );

    let date = html(&formats_of("```toml\nd = 1979-05-27T07:32:00Z\n```", ""));
    assert!(date.contains("TOML dates written as strings"), "{date}");

    let only = html(&formats_of("```toml\nx = 1\n```", " show=toml"));
    assert!(
        only.contains("source") && !only.contains("derived from"),
        "{only}"
    );
    let first = html(&formats_of("```toml\nx = 1\n```", " default=json"));
    assert!(first.contains("aria-selected=\"true\""), "{first}");
}

/// Each rule of this pipeline fires on its own fixture and on no other rule.
#[test]
fn every_rule_fires_on_its_fixture() {
    let rules = [
        "tabs-children",
        "formats-body",
        "formats-show",
        "formats-default",
        "formats-limits",
        "formats-parse",
        "diff-languages",
        "matrix-for",
        "matrix-columns",
    ];
    for slug in rules {
        let fired = rules_of(&format!("common/rules/{slug}.md"));
        assert_eq!(fired, [error(slug)], "{slug}");
    }
}

fn html_of(source: &str) -> String {
    hex::console::render::render_record(source, &hex::console::render::RenderCtx::new("a.md"))
        .blocks
        .iter()
        .map(|b| b.html.as_str())
        .collect()
}

/// The side view is the default and keeps every child in source
/// order; a diff folds long unchanged runs and gives each other child its
/// own caption against the base.
#[test]
fn compare_side_and_diff_shapes() {
    let side = html_of(":::compare{#cmp}\n```json {title=\"a\"}\n{}\n```\n\nA note.\n:::\n");
    assert!(side.contains("<hex-compare"), "{side}");
    assert!(
        !side.contains("<del") && !side.contains("Diff too large"),
        "{side}"
    );
    assert!(side.contains("A note."), "{side}");

    let same = "l\n".repeat(8);
    let source = format!(
        ":::compare{{#cmp view=diff base=2}}\n```text {{title=\"a\"}}\n{same}x\n```\n\n\
         ```text {{title=\"b\"}}\n{same}y\n```\n\n```text {{title=\"c\"}}\n{same}y\nz\nw\n```\n:::\n"
    );
    assert_eq!(rules_in(&source), []);
    let html = html_of(&source);
    assert!(html.contains("Lines changed versus b: 1"), "{html}");
    assert!(html.contains("Lines changed versus b: 2"), "{html}");
    assert!(html.contains("8 unchanged lines"), "{html}");
    assert!(
        html.contains("x-cmp/side1") || html.contains("data-c=\"side1\""),
        "{html}"
    );
}

fn warning(slug: &str) -> (String, Severity) {
    (slug.to_owned(), Severity::Warning)
}

/// Matrix rules that are errors on a directive: each has its own fixture,
/// and the same faults on a derived table are warnings.
#[test]
fn matrix_rules_fire_on_their_fixtures() {
    for slug in ["matrix-weights", "matrix-total", "matrix-score"] {
        assert_eq!(rules_of(&format!("common/rules/{slug}.md")), [error(slug)]);
    }
    assert_eq!(
        rules_of("common/rules/matrix-outcome.md"),
        [warning("matrix-outcome")]
    );
    assert_eq!(
        rules_of("common/rules/matrix-for.md"),
        [error("matrix-for")]
    );
    assert_eq!(
        rules_of("common/rules/matrix-columns.md"),
        [error("matrix-columns")]
    );
    assert_eq!(
        rules_of("common/rules/weight-table-outside.md"),
        [warning("weight-table-outside")]
    );
    assert_eq!(
        rules_of("blocks/derived-in-options.md"),
        [warning("matrix-score")]
    );
}

/// Totals, the margin sentence, the weight shift, the filter and the
/// targets of the rendered directive.
#[test]
fn matrix_renders_totals_margin_and_targets() {
    let html = t10_html("blocks/matrix-outcome.md");
    assert!(html.contains("3.00") && html.contains("4.50"), "{html}");
    // b leads by 1.50; moving 0.10 of weight cannot close it.
    assert!(
        html.contains("b leads by 1.50. A single weight shift of 0.10 does not flip it."),
        "{html}"
    );
    assert!(html.contains("Show only differences"), "{html}");
    assert!(
        html.contains("class=\"sc s3\"") && html.contains("class=\"sc s5\""),
        "{html}"
    );
    assert!(
        html.contains("data-c=\"r-cost\"") && html.contains("data-c=\"r-cost/c-a\""),
        "{html}"
    );
    assert!(html.contains("data-chosen"), "{html}");

    let steady = html_of(
        ":::matrix{#m}\n\n| Criterion | Weight | a | b |\n|---|---|---|---|\n\
         | Cost | 0.50 | 4 | 3 |\n| Risk | 0.50 | 3 | 3 |\n\n:::\n",
    );
    assert!(
        steady.contains("a leads by 0.50. A single weight shift of 0.10 does not flip it."),
        "{steady}"
    );
    assert!(steady.contains("data-same"), "{steady}");
    assert!(
        steady.contains("Columns not matched to options"),
        "{steady}"
    );

    let close = html_of(
        ":::matrix{#m}\n\n| Criterion | Weight | a | b |\n|---|---|---|---|\n\
         | Cost | 0.55 | 5 | 1 |\n| Risk | 0.45 | 1 | 5 |\n\n:::\n",
    );
    assert!(
        close.contains("a leads by 0.40. A single weight shift of 0.10 flips it."),
        "{close}"
    );

    let derived = html_of(
        "## Considered Options\n\n| Criterion | Weight | a | b |\n|---|---|---|---|\n\
         | Cost | 0.50 | 4 | 3 |\n| Risk | 0.50 | 3 | 3 |\n",
    );
    assert!(derived.contains("<hex-matrix"), "{derived}");
}

/// The text of `html` under the projection rules of `contracts/projection.md`:
/// text nodes decoded, `br` as a newline, `data-proj="skip"` subtrees and
/// `template` content left out.
fn dom_text(html: &str) -> String {
    fn decode(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('&') {
            let (before, tail) = rest.split_at(at);
            out.push_str(before);
            let hit = tail.find(';').filter(|end| *end <= 10).and_then(|end| {
                let name = tail.get(1..end)?;
                let c = match name {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ => {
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
    let mut out = String::new();
    let mut stack: Vec<(String, bool)> = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            if !stack.iter().any(|(_, skip)| *skip) {
                out.push_str(&decode(rest));
            }
            break;
        };
        if !stack.iter().any(|(_, skip)| *skip) {
            out.push_str(&decode(rest.split_at(open).0));
        }
        rest = rest.split_at(open).1;
        if let Some(body) = rest.strip_prefix("<!--") {
            rest = body
                .find("-->")
                .and_then(|end| body.get(end + 3..))
                .unwrap_or_default();
            continue;
        }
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
        let skipping = stack.iter().any(|(_, skip)| *skip);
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

/// `contracts/projection.md`: every visible text of a block is a text
/// node of its projection, in order. Tabs, matrix and compare chrome is skipped
/// and their content is pushed.
#[test]
fn block_text_is_its_projection() {
    for rel in [
        "blocks/tabs-three.md",
        "blocks/compare-diff.md",
        "blocks/matrix-weights.md",
        "blocks/compare-mixed.md",
        "blocks/tabs-one.md",
        "blocks/matrix-total.md",
        "blocks/matrix-tie.md",
        "blocks/matrix-outcome.md",
        "blocks/matrix-unmatched.md",
        "blocks/matrix-padded.md",
        "blocks/formats-null.md",
    ] {
        let source = t10_fixture(rel);
        let rendered = hex::console::render::render_record(
            &source,
            &hex::console::render::RenderCtx::new(rel),
        );
        for block in &rendered.blocks {
            assert_eq!(
                dom_text(&block.html),
                block.text_nodes.concat(),
                "{rel}: {}",
                block.html
            );
        }
    }
}

/// A long unchanged run folds and its summary stays out of the projection.
#[test]
fn compare_diff_with_a_fold_projects_like_the_page() {
    let same = "l\n".repeat(8);
    let source = format!(
        ":::compare{{#cmp view=diff}}\n```text {{title=\"a\"}}\n{same}x\n```\n\n\
         ```text {{title=\"b\"}}\n{same}y\n```\n:::\n"
    );
    let rendered =
        hex::console::render::render_record(&source, &hex::console::render::RenderCtx::new("a.md"));
    for block in &rendered.blocks {
        assert_eq!(
            dom_text(&block.html),
            block.text_nodes.concat(),
            "{}",
            block.html
        );
    }
}

/// A tab or formats id outside the id grammar is dropped, never written into
/// an attribute.
#[test]
fn hostile_tabs_and_formats_ids_are_dropped() {
    for id in ["a'b<c>d", "a b", "A1"] {
        let source = format!(
            ":::tabs{{#t}}\n```toml {{title=\"T\" id=\"{id}\"}}\nx = 1\n```\n\n\
             ```json {{title=\"J\"}}\n{{}}\n```\n:::\n\n\
             ```yaml {{id=\"{id}\" formats=\"json\"}}\nx: 1\n```\n"
        );
        let html = html_of(&source);
        assert!(html.contains("role=\"tablist\""), "{id}: {html}");
        for hostile in ["'b<", "<c>", "a b\"", "id=\"A1", "x-A1"] {
            assert!(!html.contains(hostile), "{id}: {hostile} in {html}");
        }
    }
}

/// Weights are whatever the author wrote: huge ones saturate and never overflow.
#[test]
fn hostile_weights_do_not_overflow() {
    let big = "9223372036854.775807";
    let html = html_of(&format!(
        ":::matrix{{#m}}\n\n| Criterion | Weight | a | b |\n|---|---|---|---|\n\
         | Cost | {big} | 5 | 1 |\n| Risk | {big} | 1 | 5 |\n| Time | {big} | 3 | 3 |\n\n:::\n"
    ));
    assert!(html.contains("<hex-matrix"), "{html}");
    assert!(html.contains("The weights sum to"), "{html}");
}
