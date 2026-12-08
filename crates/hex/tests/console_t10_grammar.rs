//! Contract tests of component set II's grammar and rule registry: the one
//! attribute grammar, forms and nesting, the body-line form, the value rules
//! of directive set II, reserved ids, the rule and severity fields of a
//! finding, and the review record type.
//!
//! Contracts: C-3401, C-3402, C-3403, C-3404, C-3408, C-3463, C-3470,
//! C-3471. Scenarios: S-3426, S-3427, S-3435, S-3437. Every test here runs;
//! a later step adds its own rows to this file unmarked.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use hex::console::model::{Finding, FindingClass, Severity};
use hex::console::render::TargetKind as K;
use hex::console::render::{Part, RenderCtx, Rendered, check, lint, render_record};
use regex::Regex;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, crate_dir, hex_command, t10_dir, t10_fixture};

// --- the registry -----------------------------------------------------------------------

fn rules_source(file: &str) -> String {
    let path = crate_dir()
        .join("src")
        .join("console")
        .join("render")
        .join("rules")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// Every slug in `rules/mod.rs`'s `RULES`. The registry is crate-private, so
/// the test reads its source: the ten grammar rows are `Rule::new("slug", ..)`
/// constants in `grammar.rs`, the rest are `rule("slug", ..)` rows in `mod.rs`.
fn registered_slugs() -> BTreeSet<String> {
    let grammar = rules_source("grammar.rs");
    let registry = rules_source("mod.rs");
    let table = registry
        .split_once("const RULES")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map_or_else(
            || panic!("rules/mod.rs has no RULES table"),
            |(table, _)| table,
        );
    let constants = pattern(r#"Rule::new\(\s*"([a-z0-9-]+)""#);
    let rows = pattern(r#"\brule\(\s*"([a-z0-9-]+)""#);
    let mut slugs: BTreeSet<String> = constants
        .captures_iter(&grammar)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_owned()))
        .collect();
    slugs.extend(
        rows.captures_iter(table)
            .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_owned())),
    );
    slugs
}

/// The slug to owner map of `rules/mod.rs`'s `PENDING`: rules whose firing
/// fixture a later step still owes. An owner deletes its rows with its fixtures.
fn pending_allowlist() -> BTreeMap<String, String> {
    let registry = rules_source("mod.rs");
    let table = registry
        .split_once("const PENDING")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map_or_else(
            || panic!("rules/mod.rs has no PENDING allowlist"),
            |(table, _)| table,
        );
    pattern(r#"\(\s*"([a-z0-9-]+)",\s*"(T10P\d+)"\s*\)"#)
        .captures_iter(table)
        .filter_map(|caps| {
            Some((
                caps.get(1)?.as_str().to_owned(),
                caps.get(2)?.as_str().to_owned(),
            ))
        })
        .collect()
}

/// The slugs of `rules/mod.rs`'s `ENV_ONLY`: rules that read the repository.
fn env_only_rules() -> BTreeSet<String> {
    let registry = rules_source("mod.rs");
    let table = registry
        .split_once("const ENV_ONLY")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map_or_else(
            || panic!("rules/mod.rs has no ENV_ONLY list"),
            |(table, _)| table,
        );
    pattern(r#""([a-z0-9-]+)""#)
        .captures_iter(table)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_owned()))
        .collect()
}

fn rule_fixture_dir() -> PathBuf {
    t10_dir().join("common").join("rules")
}

/// C-3471: each registered rule fires on `fixtures/t10/common/rules/<slug>.md`,
/// except the rules whose owner is still in the allowlist; those have no
/// fixture yet, so the owner who adds it must also delete its allowlist row.
#[test]
fn every_rule_has_a_firing_fixture() {
    let slugs = registered_slugs();
    let pending = pending_allowlist();
    let env_only = env_only_rules();
    for slug in pending.keys() {
        assert!(
            slugs.contains(slug),
            "PENDING names `{slug}`, which is not registered"
        );
    }
    for slug in &slugs {
        let path = rule_fixture_dir().join(format!("{slug}.md"));
        if let Some(owner) = pending.get(slug) {
            assert!(
                !path.exists(),
                "{slug} has a fixture: {owner} deletes its PENDING row with it"
            );
            continue;
        }
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("`{slug}` is not pending and has no fixture: {error}"));
        // A repository rule fires only under `hex lint`; console_t10_review.rs runs its fixture.
        if env_only.contains(slug) {
            continue;
        }
        let fired = lint(&source)
            .iter()
            .any(|finding| finding.rule.as_deref() == Some(slug));
        assert!(fired, "{} does not fire `{slug}`", path.display());
    }
    let stray: Vec<String> = fs::read_dir(rule_fixture_dir())
        .unwrap_or_else(|error| panic!("{error}"))
        .filter_map(|entry| entry.ok()?.path().file_stem()?.to_str().map(str::to_owned))
        .filter(|stem| !slugs.contains(stem))
        .collect();
    assert_eq!(
        stray,
        Vec::<String>::new(),
        "fixtures of rules that are not registered"
    );
}

/// C-3471: the registry holds the table's rows, the six amended rows among
/// them, and neither `colon-in-opener` (P-10 passed on comrak 1.3.0) nor an
/// `adr_0035` diagram rule (T11 registers those).
#[test]
fn the_registry_holds_the_record_table() {
    let slugs = registered_slugs();
    for slug in [
        "body-line-dup",
        "nesting-depth",
        "placement",
        "reserved-id",
        "attr-range",
        "kinds-value",
        "relations-of",
        "url-scheme",
        "commit-format",
        "test-value",
        "unknown-language",
        "tabs-children",
        "matrix-outcome",
        "not-verified-empty",
        "slot-missing",
        "slot-empty",
        "slot-order",
        "slot-long",
        "slot-short",
        "option-effect-missing",
    ] {
        assert!(slugs.contains(slug), "`{slug}` is not registered");
    }
    assert!(!slugs.contains("colon-in-opener"));
    assert!(slugs.iter().all(|slug| !slug.starts_with("diagram-")));
    assert!(slugs.iter().all(|slug| slug.len() <= 64));
}

// --- grammar and value rules ------------------------------------------------------------

fn slugs_of(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .filter_map(|finding| finding.rule.clone())
        .collect()
}

/// S-3435 (C-3402, C-3403): `colon-in-opener` is gone because comrak 1.3.0
/// parses a colon in a quoted value; depth 3 is allowed and depth 4 is
/// `nesting-depth`.
#[test]
fn lint_colon_and_depth() {
    let colon = lint(&t10_fixture("common/colon-label.md"));
    assert_eq!(
        colon,
        Vec::<Finding>::new(),
        "a colon inside quotes is plain text"
    );
    let rendered = render_record(
        &t10_fixture("common/colon-label.md"),
        &RenderCtx::new("docs/a.md"),
    );
    let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
    assert!(html.contains("hex-callout"), "{html}");
    assert!(html.contains("a: b"), "the quoted title survives: {html}");

    let depth_3 = lint(&t10_fixture("common/depth-3.md"));
    assert_eq!(
        depth_3,
        Vec::<Finding>::new(),
        "depth 3 passes once nest-3 passes"
    );

    let depth_4 = lint(&t10_fixture("common/rules/nesting-depth.md"));
    let nesting: Vec<_> = depth_4
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("nesting-depth"))
        .collect();
    assert_eq!(nesting.len(), 1, "{depth_4:?}");
    assert_eq!(nesting.first().map(|f| f.line), Some(8));

    for source in [
        t10_fixture("common/colon-label.md"),
        t10_fixture("common/colon-opener.md"),
        t10_fixture("common/depth-3.md"),
    ] {
        assert!(!slugs_of(&lint(&source)).contains(&"colon-in-opener".to_owned()));
    }
}

/// S-3435 (C-3401): the opener `:::compare[a: b]{#c}` carries its label in
/// brackets, and the colon in it is no finding.
#[test]
fn lint_colon_and_depth_bracket_label() {
    let findings = lint(&t10_fixture("common/colon-opener.md"));
    assert_eq!(findings, Vec::<Finding>::new());
    let unclosed = lint(":::callout[a: b{kind=note}\n:::\n");
    assert_eq!(unclosed.len(), 1, "{unclosed:?}");
    assert!(
        unclosed.iter().all(|f| f.message.contains("not closed")),
        "{unclosed:?}"
    );
}

/// S-3437 (C-3408): `#rung-l3` and `#idle-rung-2` beside a choice
/// `#idle-rung` are both `reserved-id`; an id that only looks similar is not.
#[test]
fn lint_reserved_ids() {
    let findings = lint(&t10_fixture("common/reserved-ids.md"));
    let reserved: Vec<_> = findings
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("reserved-id"))
        .collect();
    assert_eq!(reserved.len(), 2, "{findings:?}");
    for (finding, id) in reserved.iter().zip(["rung-l3", "idle-rung-2"]) {
        assert_eq!(finding.class, FindingClass::ReservedId);
        assert_eq!(finding.severity, Severity::Error);
        assert!(finding.message.contains(id), "{}", finding.message);
    }
    assert_eq!(findings.len(), 2, "`idle-free` is no finding: {findings:?}");
}

fn findings_of(source: &str) -> Vec<(u32, Option<String>)> {
    lint(source)
        .into_iter()
        .map(|finding| (finding.line, finding.rule))
        .collect()
}

/// C-3404: the value rules, each with a value it takes and one it refuses.
#[test]
fn value_rules_follow_the_record() {
    let refused = [
        ("```hex-relations {depth=3}\n```\n", "attr-range"),
        ("```hex-records {limit=201}\n```\n", "attr-range"),
        (":::matrix{#m scale=1}\n:::\n", "attr-range"),
        (
            ":::compare{#c base=3}\n```a\n```\n```b\n```\n:::\n",
            "attr-range",
        ),
        (
            ":::choice[Q?]{#c layout=compare}\n```hex-option {value=a}\n```\n```hex-option {value=b}\n```\n:::\n",
            "attr-range",
        ),
        ("```hex-records {kinds=\"plan,wiki\"}\n```\n", "kinds-value"),
        ("```hex-relations {of=\"../a.md\"}\n```\n", "relations-of"),
        ("```hex-relations {of=\"a.md#frag\"}\n```\n", "relations-of"),
        (
            ":::interface-change{#i label=x surface=s kind=added ref=\"http://ci.example/\"}\n:::\n",
            "url-scheme",
        ),
        (
            ":::evidence{#e level=unit source=ran result=pass at=xyz1234}\n:::\n",
            "commit-format",
        ),
        (
            ":::evidence{#e level=unit source=ran result=pass test=\"bad|value\"}\n:::\n",
            "test-value",
        ),
    ];
    for (source, slug) in refused {
        assert_eq!(slugs_of(&lint(source)), [slug], "{source}");
    }
    let taken = [
        "```hex-relations {depth=2 kinds=\"plan,adr,review\" of=\"pipe-q5\"}\n```\n",
        "```hex-relations {of=\".agents/plans/plan_a.md#pipe-q5\"}\n```\n",
        "```hex-relations {of=\"T10P1.5\"}\n```\n",
        "```hex-records {limit=200 status=needs-you}\n```\n",
        ":::compare{#c base=2}\n```a\n```\n```b\n```\n:::\n",
        ":::choice[Q?]{#c layout=auto}\n```hex-option {value=a}\n```\n```hex-option {value=b}\n```\n:::\n",
        ":::choice[Q?]{#c layout=stack}\n```hex-option {value=a}\n```\n```hex-option {value=b}\n```\n:::\n",
        ":::interface-change{#i label=x surface=s kind=added ref=\"docs/a.md#anchor\"}\n:::\n",
        ":::evidence{#e level=unit source=ci result=pass run=\"https://ci.example/run/1\" at=0b9cca7}\n:::\n",
    ];
    for source in taken {
        assert_eq!(findings_of(source), [], "{source}");
    }
}

/// C-3403: a string attribute other than `id` and `label` may be a body line,
/// and writing it in both places is `body-line-dup`.
#[test]
fn body_line_form_is_an_alternative_and_not_a_duplicate() {
    let body_only = ":::interface-change{#i label=x kind=added}\nSurface: cli\n:::\n";
    assert_eq!(
        findings_of(body_only),
        [],
        "the body line satisfies the required `surface`"
    );
    let missing = ":::interface-change{#i label=x kind=added}\nBody without the line.\n:::\n";
    assert!(
        lint(missing).iter().any(|f| f.message.contains("surface")),
        "{:?}",
        lint(missing)
    );
    let both = ":::interface-change{#i label=x surface=cli kind=added}\nSurface: cli\n:::\n";
    assert_eq!(slugs_of(&lint(both)), ["body-line-dup"]);
    let label_is_not_a_body_line = ":::callout{kind=note title=x}\nLabel: not an attribute\n:::\n";
    assert_eq!(findings_of(label_is_not_a_body_line), []);
    let fixture = lint(&t10_fixture("common/rules/body-line-dup.md"));
    assert_eq!(slugs_of(&fixture), ["body-line-dup"]);
}

/// C-3402, C-3404: `option` stands only directly in a `choice`.
#[test]
fn an_option_outside_a_choice_is_placement() {
    let findings = lint(&t10_fixture("common/rules/placement.md"));
    assert_eq!(slugs_of(&findings), ["placement"]);
    assert_eq!(
        findings.first().map(|f| f.class),
        Some(FindingClass::Misplaced)
    );
}

// --- C-3434, C-3438: comment targets -------------------------------------------------------

const TARGETS: &str = "# Title\n\nA paragraph with ![alt](img.png) in it.\n\n> quoted\n\n\
- one\n- two\n\n| Name | Value |\n|---|---|\n| a | 1 |\n\n| Pipeline | Scope |\n|---|---|\n| P1 | x |\n\n\
<div>raw</div>\n\n> [!NOTE]\n> alert\n\n:::callout{kind=note}\ninside\n:::\n\n\
:::diagram{#flow caption=\"Flow\"}\nflowchart TD\n  A[One] --> B[Two]\n:::\n\n\
- [ ] **Step P1.1:** Do it.\n\n# Title\n";

fn target_parts(source: &str) -> (Rendered, Vec<Part>) {
    let rendered = render_record(source, &RenderCtx::new("docs/a.md"));
    let parts = rendered.parts.clone();
    (rendered, parts)
}

/// C-3434: `data-c=""` on an element with an id and on a block's root, else
/// the path under the block or id; every key obeys the grammar, and every
/// `data-c` in the HTML has its part.
#[test]
fn data_c_keys() {
    let (rendered, parts) = target_parts(TARGETS);
    let grammar = pattern(r"^[a-z0-9][a-z0-9-]*(/[a-z0-9][a-z0-9-]*){0,5}$");
    let mut seen = BTreeSet::new();
    for part in &parts {
        assert!(
            grammar.is_match(&part.key) && part.key.len() <= 160,
            "{part:?}"
        );
        assert!(part.label.chars().count() <= 80, "{part:?}");
        assert!(seen.insert(part.key.clone()), "a repeated key: {part:?}");
    }
    let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
    // The diagram's node rows (C-3545) carry `data-c="n-<id>"`; the parts index
    // adds them, the renderer does not list them (A and B of `x-flow`).
    let nodes = html.matches(" data-c=\"n-").count();
    assert_eq!(nodes, 2, "{html}");
    assert_eq!(
        html.matches(" data-c=\"").count() - nodes,
        parts.len(),
        "{html}"
    );

    let key_of = |kind: K| -> Vec<(&str, &str)> {
        parts
            .iter()
            .filter(|p| p.kind == kind)
            .map(|p| (p.key.as_str(), p.path.as_str()))
            .collect()
    };
    let block_of = |needle: &str| {
        rendered
            .blocks
            .iter()
            .find(|b| b.html.contains(needle))
            .map_or_else(|| panic!("no block holds {needle}"), |b| b.key.clone())
    };
    // A section: its heading id is the key; the second `Title` takes `-1` (C-3012).
    assert_eq!(key_of(K::Section), [("title", ""), ("title-1", "")]);
    // A block's root is its own key; deeper elements are `<n>`-paths under it.
    let para = block_of("A paragraph");
    assert!(key_of(K::Paragraph).contains(&(para.as_str(), "")));
    assert_eq!(
        key_of(K::Image),
        [(format!("{para}/img1").as_str(), "img1")]
    );
    let list = block_of(">one</li>");
    assert_eq!(
        key_of(K::List).iter().find(|(k, _)| *k == list),
        Some(&(list.as_str(), ""))
    );
    assert_eq!(
        key_of(K::Item)
            .iter()
            .filter(|(k, _)| k.starts_with(&list))
            .collect::<Vec<_>>(),
        [
            &(format!("{list}/li1").as_str(), "li1"),
            &(format!("{list}/li2").as_str(), "li2")
        ]
    );
    // The header row takes tr1 and is no target; a pipeline row is its id.
    let table = block_of(">a</td>");
    let want_row = format!("{table}/tr2");
    assert!(
        key_of(K::Row).contains(&(want_row.as_str(), "tr2")),
        "{:?}",
        key_of(K::Row)
    );
    assert!(key_of(K::Row).contains(&("pipe-p1", "")));
    // C-3099's page budget spends `data-c` on cells first: none is a target.
    assert_eq!(key_of(K::Cell), []);
    // A `step-` item is kind step (C-3434).
    assert!(key_of(K::Step).contains(&("step-p1-1", "")));
    assert_eq!(key_of(K::Html).len(), 1);
    // Both callouts are block roots, so each is its block key.
    let inside = block_of("inside");
    assert!(key_of(K::Callout).contains(&(inside.as_str(), "")));
    assert_eq!(key_of(K::Callout).len(), 2);
    assert_eq!(key_of(K::Diagram), [("x-flow", "")]);
    assert!(
        html.contains(" id=\"x-flow\" caption=\"Flow\" data-c=\"\"><figure>"),
        "{html}"
    );
    // Spans cover the lines of the element.
    let heading = parts.first().unwrap_or_else(|| panic!("no parts"));
    assert_eq!((heading.kind, heading.lines), (K::Section, Some((1, 1))));
}

/// C-3434: a part's key is never reached by a quote, a script or a long id.
#[test]
fn data_c_keys_refuse_what_the_grammar_refuses() {
    let long = "a".repeat(170);
    let source = format!("# {long}\n\nBody.\n");
    let (rendered, parts) = target_parts(&source);
    assert!(parts.iter().all(|p| p.key.len() <= 160), "{parts:?}");
    let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
    assert_eq!(html.matches(" data-c=\"").count(), parts.len(), "{html}");
    assert!(
        parts.iter().all(|p| p.kind != K::Section),
        "the 170-character heading id is no target"
    );
}

// --- C-3470, S-3426 ---------------------------------------------------------------------

/// S-3426: a finding of a C-3471 rule carries `rule` and `severity`; a finding
/// no rule names carries no `rule`; the JSON keys exist in the committed
/// output schema, and `total` counts every finding.
#[test]
fn record_check_rule_fields() {
    let source = format!(
        "{}\n:::bogus{{}}\n:::\n",
        t10_fixture("common/rules/nesting-depth.md")
    );
    let checked = check(&source, 50);
    assert_eq!(checked.total, 2, "{:?}", checked.findings);
    assert!(!checked.truncated);
    let by_rule = |slug: Option<&str>| {
        checked
            .findings
            .iter()
            .find(|finding| finding.rule.as_deref() == slug)
            .unwrap_or_else(|| panic!("no finding with rule {slug:?}: {:?}", checked.findings))
    };
    let new_rule = by_rule(Some("nesting-depth"));
    assert_eq!(new_rule.severity, Severity::Error);
    assert_eq!(new_rule.class, FindingClass::Misplaced);
    let old = by_rule(None);
    assert_eq!(old.class, FindingClass::UnknownDirective);

    let schema = hex::console::schemas::all()
        .into_iter()
        .find(|entry| entry.file == "tool-hex_record_check-output.json")
        .unwrap_or_else(|| panic!("the output schema exists"))
        .schema;
    let properties = schema
        .pointer("/$defs/Finding/properties")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("Finding has properties"));
    let new_json = serde_json::to_value(new_rule).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(new_json.get("rule"), Some(&json!("nesting-depth")));
    assert_eq!(new_json.get("severity"), Some(&json!("error")));
    let old_json = serde_json::to_value(old).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        old_json.get("rule"),
        None,
        "an old finding carries no `rule`"
    );
    for json in [&new_json, &old_json] {
        for key in json.as_object().map(|o| o.keys()).into_iter().flatten() {
            assert!(properties.contains_key(key), "`{key}` is not in the schema");
        }
    }
}

/// S-3426, over the wire: the MCP tool returns the same fields.
#[test]
fn record_check_rule_fields_over_mcp() {
    let repo = TempRepo::new();
    repo.commit_all("empty");
    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    let frame = server
        .rpc(
            "tools/call",
            &json!({"name": "hex_record_check", "arguments": {
                "markdown": t10_fixture("common/rules/placement.md"),
            }}),
        )
        .unwrap_or_else(|error| panic!("{error}"));
    let out = frame
        .pointer("/result/structuredContent")
        .unwrap_or_else(|| panic!("no structuredContent: {frame}"));
    assert_eq!(
        out.pointer("/findings/0/rule"),
        Some(&json!("placement")),
        "{out}"
    );
    assert_eq!(
        out.pointer("/findings/0/severity"),
        Some(&json!("error")),
        "{out}"
    );
    assert_eq!(out.get("total"), Some(&json!(1)));
}

// --- C-3463, S-3427 ---------------------------------------------------------------------

/// S-3427: a record under `.agents/reviews/` with `## Black-box review` and
/// both commit lines is type `review`; the `reviews` home is in `hex status`;
/// a head that is no commit id does not make a review.
#[test]
fn review_detection() {
    let repo = TempRepo::new();
    repo.write(
        ".agents/reviews/review_feat-x-1a2b3c4d.md",
        &t10_fixture("common/review-ok.md"),
    );
    repo.write(
        ".agents/reviews/review_feat-x-5e6f7a8b.md",
        &t10_fixture("common/review-bad-head.md"),
    );
    repo.commit_all("reviews");

    let output = hex_command()
        .arg("--root")
        .arg(repo.root())
        .args(["status", "--json"])
        .output()
        .unwrap_or_else(|error| panic!("hex status: {error}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let status: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("status is not JSON: {error}"));
    assert_eq!(
        status.pointer("/homes/reviews/path"),
        Some(&json!(".agents/reviews")),
        "{status}"
    );

    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    let mut type_of = |path: &str| -> Value {
        let frame = server
            .rpc(
                "tools/call",
                &json!({"name": "hex_record_check", "arguments": {"path": path}}),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        frame
            .pointer("/result/structuredContent/type")
            .cloned()
            .unwrap_or_else(|| panic!("no type in {frame}"))
    };
    assert_eq!(
        type_of(".agents/reviews/review_feat-x-1a2b3c4d.md"),
        json!("review")
    );
    assert_ne!(
        type_of(".agents/reviews/review_feat-x-5e6f7a8b.md"),
        json!("review"),
        "`- Head: zz12` is not a commit id"
    );

    let schema = hex::console::schemas::all()
        .into_iter()
        .find(|entry| entry.file == "tool-hex_record_check-output.json")
        .unwrap_or_else(|| panic!("the output schema exists"))
        .schema;
    let types = schema
        .pointer("/$defs/RecordType/oneOf")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("RecordType is an enum"));
    assert!(
        types
            .iter()
            .any(|t| t.get("const") == Some(&json!("review")))
    );
}

/// S-3427 (C-3463): `- Base:` and `- Head:` of a review take 7 to 40 hex
/// digits; `- Head: zz12` is `commit-format` on its own line, found without
/// asking git.
#[test]
fn review_header_commit_format() {
    assert_eq!(lint(&t10_fixture("common/review-ok.md")), []);
    let bad = lint(&t10_fixture("common/review-bad-head.md"));
    assert_eq!(slugs_of(&bad), ["commit-format"], "{bad:?}");
    let finding = bad.first().unwrap_or_else(|| panic!("no finding"));
    assert_eq!((finding.line, finding.class), (6, FindingClass::BadType));
    assert_eq!(finding.severity, Severity::Error);
    assert!(finding.message.contains("Head") && finding.message.contains("zz12"));

    let both = format!(
        "## Black-box review\n\n- Base: abc12\n- Head: `{}`\n- Plan: x\n",
        "a".repeat(41)
    );
    let lines: Vec<u32> = lint(&both).iter().map(|f| f.line).collect();
    assert_eq!(lines, [3, 4], "a base of 5 digits and a head of 41 digits");
    assert_eq!(
        lint("- Head: zz12\n"),
        [],
        "a list outside a review is no header"
    );
}
