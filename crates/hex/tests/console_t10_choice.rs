//! Contract tests of component set II's options explorer: option bodies,
//! preview caps, facets and Compare, written from `adr_0034`.
//!
//! The Compare and keyboard behaviour is tested in Playwright
//! (`e2e/choice.spec.ts`); `fixtures/t10/choice/explorer.md` is its choice.

use hex::console::model::Severity;
use hex::console::render::lint;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{t10_fixture, t10_html, tag_around};

fn rules_of(rel: &str) -> Vec<(String, Severity)> {
    lint(&t10_fixture(rel))
        .into_iter()
        .filter_map(|finding| Some((finding.rule?, finding.severity)))
        .collect()
}

fn slugs_of(rel: &str) -> Vec<String> {
    rules_of(rel).into_iter().map(|(slug, _)| slug).collect()
}

/// a `choice` of two `option` containers with a
/// summary, trade-offs and a TOML preview, and one fenced option, renders
/// three cards. The summary sits inside the row's `label`; the preview sits
/// outside it in a focusable region named "Preview of <title>".
#[test]
fn choice_option_bodies() {
    let html = t10_html("choice/bodies.md");
    assert_eq!(html.matches("<hex-option").count(), 3, "{html}");

    let label_end = html
        .find("</label>")
        .unwrap_or_else(|| panic!("no option row label in {html}"));
    let summary = html
        .find("A Stop hook wakes the idle session.")
        .unwrap_or_else(|| panic!("the summary is missing in {html}"));
    assert!(summary < label_end, "the summary is inside the label");

    let region = html
        .find("Preview of Stop hook")
        .unwrap_or_else(|| panic!("no region named `Preview of Stop hook` in {html}"));
    assert!(label_end < region, "the preview is outside the label");
    let tag = tag_around(&html, "Preview of Stop hook").unwrap_or_default();
    assert!(tag.contains("role=\"region\""), "{tag}");
    assert!(tag.contains("tabindex=\"0\""), "{tag}");

    let errors = rules_of("choice/bodies.md")
        .into_iter()
        .filter(|(_, severity)| *severity == Severity::Error)
        .collect::<Vec<_>>();
    assert_eq!(errors, [], "the body forms are valid");
}

/// a choice with previews and six options is `option-count`,
/// and nothing else.
#[test]
fn lint_option_count() {
    assert_eq!(slugs_of("choice/option-count.md"), ["option-count"]);
}

/// previews of 2, 15 and 41 lines are `preview-short` and
/// `preview-long` warnings and a `preview-too-long` error.
#[test]
fn lint_preview_caps() {
    let rules = rules_of("choice/preview-caps.md");
    for expected in [
        ("preview-short", Severity::Warning),
        ("preview-long", Severity::Warning),
        ("preview-too-long", Severity::Error),
    ] {
        assert!(
            rules
                .iter()
                .any(|(slug, severity)| (slug.as_str(), *severity) == expected),
            "{expected:?} is missing from {rules:?}"
        );
    }
    let known = ["preview-short", "preview-long", "preview-too-long"];
    assert!(
        rules.iter().all(|(slug, _)| known.contains(&slug.as_str())),
        "only the cap rules fire: {rules:?}"
    );
}

/// options with one JSON and one TOML preview render side by
/// side with no diff, and lint finds no `diff-languages`.
#[test]
fn compare_mixed_languages() {
    let html = t10_html("choice/compare-mixed.md");
    assert!(html.contains("stop_hook_rung"), "the JSON preview: {html}");
    assert!(html.contains("wait_call_rung"), "the TOML preview: {html}");
    assert!(!html.contains("<del"), "no diff across languages: {html}");
    assert!(!html.contains("<ins"), "no diff across languages: {html}");
    assert!(!slugs_of("choice/compare-mixed.md").contains(&"diff-languages".to_owned()));
}

/// an option with no `Effect:` item reads "What changes for
/// you: not written" and is an `option-effect-missing` warning; options that
/// carry `Effect:` get neither.
#[test]
fn option_effect_missing() {
    let html = t10_html("choice/no-effect.md");
    assert_eq!(
        html.matches("What changes for you: not written").count(),
        1,
        "{html}"
    );
    assert_eq!(
        rules_of("choice/no-effect.md"),
        [("option-effect-missing".to_owned(), Severity::Warning)]
    );

    // An `Effect:` item in a list with a non-lead item is no facet: the panel
    // does not read it, so the rule fires.
    let mixed = "::::choice[Q?]{#q}\n:::option[A]{value=a}\nS.\n\n- Effect: x\n- plain item\n:::\n\
                 :::option[B]{value=b}\nS.\n\n- Effect: y\n:::\n::::\n";
    let slugs: Vec<_> = lint(mixed).into_iter().filter_map(|f| f.rule).collect();
    assert_eq!(slugs, ["option-effect-missing"], "{slugs:?}");
    assert!(html_of(mixed).contains("What changes for you: not written"));

    assert_eq!(rules_of("choice/explorer.md"), []);
    let explorer = t10_html("choice/explorer.md");
    assert!(
        !explorer.contains("not written"),
        "every option has an Effect: {explorer}"
    );
}

/// Each rule of the choice and option set fires on its own fixture.
#[test]
fn every_choice_rule_fires_on_its_fixture() {
    for slug in [
        "preview-no-language",
        "preview-too-long",
        "preview-too-large",
        "previews-per-option",
        "option-count",
        "recommended-count",
        "reserved-value",
        "choice-against",
        "preview-short",
        "preview-long",
        "preview-wide",
        "summary-long",
        "choice-no-legend",
        "option-effect-missing",
    ] {
        let found = slugs_of(&format!("common/rules/{slug}.md"));
        assert!(
            found.iter().any(|s| s == slug),
            "{slug} is missing from {found:?}"
        );
    }
}

/// facets follow the panel order, each item is a `facet` target
/// `<option>/li<n>`, and the previews are `code` targets.
#[test]
fn facets_follow_the_panel_order_and_are_targets() {
    let html = t10_html("choice/explorer.md");
    let start = html.find("data-opt=\"i1\"").unwrap_or_default();
    let end = html.find("data-opt=\"i2\"").unwrap_or(html.len());
    let first = html.get(start..end).unwrap_or_default();
    let at = |needle: &str| {
        first
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` is missing from {first}"))
    };
    let order = [
        at("What changes for you"),
        at("Preview of I1 Stop hook rewake"),
        at("Gains"),
        at("Costs"),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    for key in ["o1/li1", "o1/li2", "o1/li3"] {
        assert!(
            html.contains(&format!("data-c=\"{key}\"")),
            "{key} in {html}"
        );
    }
    let record = hex::console::render::render_record(
        &t10_fixture("choice/explorer.md"),
        &hex::console::render::RenderCtx::new("choice/explorer.md"),
    );
    let facets = record
        .parts
        .iter()
        .filter(|p| p.kind == hex::console::render::TargetKind::Facet)
        .count();
    assert_eq!(facets, 9, "three facets in each of three options");
}

fn html_of(source: &str) -> String {
    hex::console::render::render_record(source, &hex::console::render::RenderCtx::new("docs/a.md"))
        .blocks
        .iter()
        .map(|b| b.html.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// an open choice is a fieldset with a list column, one
/// region per option named by its `h3`, an answer bar and no preselection.
#[test]
fn explorer_markup() {
    let html = t10_html("choice/explorer.md");
    for want in [
        "<fieldset><legend>Which idle wake rung does the console use in v1?</legend>",
        "Your pick: none",
        "data-act=\"accept\" data-value=\"i2\" data-proj=\"skip\">Accept (a)</button>",
        "data-act=\"compare\" aria-pressed=\"false\" data-proj=\"skip\" hidden>Compare",
        "Showing the recommended option. Not picked.",
        "Other, explain",
        "<textarea",
        "data-c-for=\"x-idle-rung/o1\"",
        "<kbd aria-hidden=\"true\" data-proj=\"skip\">3</kbd>",
    ] {
        assert!(html.contains(want), "`{want}` is missing from {html}");
    }
    assert_eq!(
        html.matches("<section class=\"panel\"").count(),
        3,
        "{html}"
    );
    assert_eq!(html.matches("role=\"region\" aria-labelledby").count(), 4);
    assert!(!html.contains("checked"), "nothing is preselected: {html}");
    // Only Compare is hidden until the script shows it; every panel is in the page.
    assert_eq!(html.matches(" hidden").count(), 1, "{html}");
    assert!(!html.contains("role=\"tablist\""), "{html}");
    assert!(
        !html_of("::::choice[Q?]{#q other=false}\n:::option[A]{value=a}\nS.\n:::\n:::option[B]{value=b}\nS.\n:::\n::::\n")
            .contains("Other, explain")
    );
}

/// an answered choice is the view-only tabs mode.
#[test]
fn answered_choice_is_vertical_tabs() {
    let source = format!(
        "{}\n## Decision Outcome\n\n**Chosen Option:** i3\n",
        t10_fixture("choice/explorer.md")
    );
    let html = html_of(&source);
    for want in [
        "data-s=\"answered\"",
        "role=\"tablist\"",
        "aria-orientation=\"vertical\"",
        "aria-label=\"Options for Which idle wake rung does the console use in v1?\"",
        "role=\"tabpanel\"",
        "Chosen</span>",
        "Answered: I3 messaging socket",
    ] {
        assert!(html.contains(want), "`{want}` is missing from {html}");
    }
    assert!(!html.contains("type=\"radio\""), "{html}");
    assert!(!html.contains("Accept"), "{html}");
    assert!(!html.contains("disabled"), "{html}");
    let tab = tag_around(&html, "id=\"x-idle-rung-3-tab\"").unwrap_or_default();
    assert!(tab.contains("aria-selected=\"true\""), "{tab}");
}

/// one hidden template per pair of single-fence options, a
/// diff for one language and a side marker for two.
#[test]
fn compare_templates_per_pair() {
    let html = t10_html("choice/explorer.md");
    assert_eq!(html.matches("<template").count(), 3, "{html}");
    assert_eq!(html.matches("data-mode=\"diff\"").count(), 3, "{html}");
    assert!(
        html.contains("Lines changed versus I1 Stop hook rewake"),
        "{html}"
    );
    let mixed = t10_html("choice/compare-mixed.md");
    assert_eq!(mixed.matches("<template").count(), 1, "{mixed}");
    assert!(mixed.contains("data-mode=\"side\""), "{mixed}");
    for page in [&html, &mixed] {
        for template in page.split("<template").skip(1) {
            let body = template.split("</template>").next().unwrap_or_default();
            assert!(!body.contains("data-c="), "a template is no target: {body}");
        }
    }
}

/// a list of lead words outside an option is part `trade-offs`, and a
/// `Touches:` item links its contract ids.
#[test]
fn trade_offs_outside_an_option_and_touch_links() {
    let source = "# T\n\n- Pro: cheap\n- Con: slow\n\n::::choice[Which?]{#c}\n:::option[A]{value=a}\nSummary.\n\n- Effect: x\n- Touches: C-3402 and `crates/hex/src/lib.rs`\n:::\n:::option[B]{value=b}\nSummary.\n\n- Effect: y\n:::\n::::\n";
    let record = hex::console::render::render_record(
        source,
        &hex::console::render::RenderCtx::new("docs/a.md"),
    );
    let html: String = record.blocks.iter().map(|b| b.html.as_str()).collect();
    assert!(html.contains("class=\"trade-offs\""), "{html}");
    assert!(html.contains("href=\"#c-3402\""), "{html}");
    assert!(html.contains("href=\"/f/crates/hex/src/lib.rs\""), "{html}");
}

/// The choice entries of the corpus as the server renders them: every fixture under
/// `fixtures/t10/choice/`, open and answered, in file-name order.
fn rendered_choice_entries() -> Vec<serde_json::Value> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/t10/choice");
    let mut fixtures: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".md").map(str::to_owned)
        })
        .collect();
    fixtures.sort();
    let mut entries = Vec::new();
    for fixture in fixtures {
        for state in ["open", "answered"] {
            let name = format!("choice {fixture}, {state}");
            let mut source = t10_fixture(&format!("choice/{fixture}.md"));
            if state == "answered" {
                source.push('\n');
                source.push_str(&t10_fixture(&format!("choice/answered/{fixture}.md")));
            }
            let record = hex::console::render::render_record(
                &source,
                &hex::console::render::RenderCtx::new("docs/a.md"),
            );
            // A fixture that breaks a choice rule renders an error card, not a choice block.
            let Some(block) = record
                .blocks
                .iter()
                .find(|b| b.html.contains("<hex-choice"))
            else {
                continue;
            };
            entries.push(serde_json::json!({
                "name": name,
                "block": block.html,
                "text": block.text_nodes.concat(),
            }));
        }
    }
    entries
}

/// the choice entries of `crates/hex-ui/e2e/fixtures/projection.json`
/// are the server's own output for every choice fixture, so the Playwright
/// `projection_parity_choice` compares the browser against what the server anchors on.
/// `HEX_UPDATE_PROJECTION=1` rewrites the entries.
#[test]
fn projection_corpus_is_server_output() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hex-ui/e2e/fixtures/projection.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut corpus: serde_json::Value =
        serde_json::from_str(&raw).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    // A cold grammar misses the highlight budget and adds a "time limit" pill,
    // so the stored corpus would differ by load: render once to warm, then compare.
    let _ = rendered_choice_entries();
    let rendered = rendered_choice_entries();
    if std::env::var_os("HEX_UPDATE_PROJECTION").is_some() {
        corpus["choices"] = serde_json::Value::Array(rendered.clone());
        let text = serde_json::to_string_pretty(&corpus).unwrap_or_default();
        std::fs::write(&path, format!("{text}\n")).unwrap_or_else(|error| panic!("{error}"));
    }
    let entries = corpus["choices"]
        .as_array()
        .cloned()
        .expect("projection.json holds a choices list");
    let names = |list: &[serde_json::Value]| -> Vec<String> {
        list.iter()
            .map(|e| e["name"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    assert_eq!(
        names(&entries),
        names(&rendered),
        "the corpus must hold every choice fixture, open and answered"
    );
    for (entry, fresh) in entries.iter().zip(&rendered) {
        let name = fresh["name"].as_str().unwrap_or_default();
        assert_eq!(entry["block"], fresh["block"], "{name}: html");
        assert_eq!(entry["text"], fresh["text"], "{name}: text");
    }
}
