//! Lint rules of the review directives.
//!
//! They apply to a record that is a review record or holds an
//! `## Interface changes` section; a bare directive elsewhere is left to the
//! grammar rules.

use std::path::Path;

use comrak::nodes::Node;

use super::super::review::{Doc, Entry, doc_in, doc_of};
use super::grammar::{PLACEMENT, value_fault};
use super::{Level, Rule};
use crate::console::model::Finding;
use crate::console::model::FindingClass::{BadType, Misplaced, MissingAttribute};
use crate::console::review::evidence::covers;
use crate::console::review::names;
use crate::console::review::repo::Git;
use crate::console::review::surfaces::{self, Loaded};

const EXAMPLE_EXECUTED_FIELDS: Rule =
    Rule::new("example-executed-fields", MissingAttribute, Level::Error);
const EXAMPLE_PSEUDO_FIELDS: Rule = Rule::new("example-pseudo-fields", BadType, Level::Error);
const EXAMPLE_EV: Rule = Rule::new("example-ev", BadType, Level::Error);
const EVIDENCE_SOURCE_FIELDS: Rule =
    Rule::new("evidence-source-fields", MissingAttribute, Level::Error);
const EVIDENCE_RESULT: Rule = Rule::new("evidence-result", BadType, Level::Error);
const EVIDENCE_COVERS: Rule = Rule::new("evidence-covers", BadType, Level::Error);
const EVIDENCE_COUNT: Rule = Rule::new("evidence-count", Misplaced, Level::Error);
const OPTION_REF: Rule = Rule::new("option-ref", BadType, Level::Error);
const NOT_VERIFIED_COUNT: Rule = Rule::new("not-verified-count", Misplaced, Level::Error);
const NOT_VERIFIED_EMPTY: Rule = Rule::new("not-verified-empty", Misplaced, Level::Error);
const NO_EXECUTED_EXAMPLE: Rule = Rule::new("no-executed-example", Misplaced, Level::Warning);
const TEST_NOT_FOUND: Rule = Rule::new("test-not-found", BadType, Level::Error);
const SURFACE_UNKNOWN: Rule = Rule::new("surface-unknown", BadType, Level::Warning);

/// The findings that need the repository: `test-not-found` and
/// `surface-unknown` of the record at `record`, which `hex lint`
/// adds to the pure ones. The only process this starts is `git`, through the
/// fixed argv of `console::review`.
pub(in crate::console::render) fn env_findings(
    root: &Path,
    record: &str,
    source: &str,
) -> Vec<Finding> {
    let doc = doc_of(source);
    let mut out = Vec::new();
    if doc.entries.is_empty() {
        return out;
    }
    let surfaces = surfaces::load(root);
    if let Loaded::Declared(declared) = &surfaces {
        for (_, change) in doc.of("interface-change") {
            let name = change.get("surface").unwrap_or_default();
            if !name.is_empty() && !declared.iter().any(|s| s.name == name) {
                let message = format!(
                    "`surface` of `interface-change` is `{name}`, which `surfaces.toml` does not declare. Use a declared surface or add this one to `surfaces.toml`."
                );
                out.push(SURFACE_UNKNOWN.finding(change.line, &change.name, message));
            }
        }
    }
    // A hostile value is `test-value` already and never reaches git.
    let cited: Vec<(&Entry, &str)> = doc
        .of("evidence")
        .map(|(_, e)| e)
        .filter(|e| matches!(e.get("source"), Some("cited" | "ran" | "ci")))
        .filter_map(|e| Some((e, e.get("test").filter(|t| !t.trim().is_empty())?)))
        .filter(|(_, test)| value_fault("evidence", "test", test).is_none())
        .collect();
    if cited.is_empty() {
        return out;
    }
    let repo = Git::new(root);
    let specs = names::pathspecs(&surfaces, record);
    for (entry, test) in cited {
        if names::found(&repo, entry.get("at"), test, &specs) == Some(false) {
            let message = format!(
                "The test `{test}` is named in no test file; `.agents/` and the record do not count. Name an existing test or correct `test`."
            );
            out.push(TEST_NOT_FOUND.finding(entry.line, &entry.name, message));
        }
    }
    out
}

/// At most this many `evidence` blocks per record.
const MAX_EVIDENCE: usize = 64;

/// Every finding of the review directives of the parsed record `root`.
pub(in crate::console::render) fn findings(root: Node<'_>, source: &str) -> Vec<Finding> {
    let doc = doc_in(root, source);
    let mut out = Vec::new();
    let header_only = doc.entries.is_empty() && doc.sections.is_empty();
    if (doc.review.is_none() && doc.sections.is_empty()) || header_only {
        return out;
    }
    for (index, entry) in doc.entries.iter().enumerate() {
        match entry.name.as_str() {
            "interface-change" => change(&doc, entry, &mut out),
            "example" => example(&doc, entry, &mut out),
            "evidence" => evidence(&doc, entry, index, &mut out),
            "not-verified" => not_verified(entry, &mut out),
            _ => {}
        }
    }
    not_verified_count(&doc, &mut out);
    no_executed(&doc, &mut out);
    out
}

fn placement(entry: &Entry, out: &mut Vec<Finding>) {
    if entry.scope.is_none() {
        let message = format!(
            "`{}` stands only under `## Interface changes` or in a review record. Move it there.",
            entry.name
        );
        out.push(PLACEMENT.finding(entry.line, &entry.name, message));
    }
}

fn missing(entry: &Entry, needed: &[&str]) -> Vec<String> {
    needed
        .iter()
        .filter(|key| entry.get(key).is_none_or(|v| v.trim().is_empty()))
        .map(|key| format!("`{key}`"))
        .collect()
}

fn change(doc: &Doc, entry: &Entry, out: &mut Vec<Finding>) {
    placement(entry, out);
    if let Some(option) = entry.get("option")
        && !doc.options.iter().any(|value| value == option)
    {
        let fix = if doc.options.is_empty() {
            "Add the option to the record first".to_owned()
        } else {
            format!("Use one of: {}", doc.options.join(", "))
        };
        let message = format!(
            "`option` of `interface-change` is `{option}`, which is no option of this record. {fix}."
        );
        out.push(OPTION_REF.finding(entry.line, &entry.name, message));
    }
}

fn example(doc: &Doc, entry: &Entry, out: &mut Vec<Finding>) {
    if entry.parent.is_none() {
        let message =
            "`example` stands only inside an `interface-change`. Move it inside one.".to_owned();
        out.push(PLACEMENT.finding(entry.line, &entry.name, message));
    }
    let attrs = ["at", "exit", "ev"];
    match entry.get("mode") {
        Some("executed") => {
            let lacking = missing(entry, &attrs);
            if !lacking.is_empty() {
                let message = format!(
                    "An executed `example` needs {}. Add them, or set `mode=pseudo`.",
                    lacking.join(", ")
                );
                out.push(EXAMPLE_EXECUTED_FIELDS.finding(entry.line, &entry.name, message));
            }
            if let Some(ev) = entry.get("ev")
                && !doc.of("evidence").any(|(_, e)| e.id.as_deref() == Some(ev))
            {
                let message = format!(
                    "`ev` of `example` is `{ev}`, which is no `evidence` block of this record. Add the block or correct the id."
                );
                out.push(EXAMPLE_EV.finding(entry.line, &entry.name, message));
            }
        }
        Some("pseudo") => {
            let given: Vec<String> = attrs
                .iter()
                .filter(|key| entry.get(key).is_some())
                .map(|key| format!("`{key}`"))
                .collect();
            if !given.is_empty() {
                let message = format!(
                    "A pseudo `example` carries no {}. Remove them, or set `mode=executed`.",
                    given.join(", ")
                );
                out.push(EXAMPLE_PSEUDO_FIELDS.finding(entry.line, &entry.name, message));
            }
        }
        _ => {}
    }
}

/// The `result` values a `source` allows.
fn allowed(source: &str) -> Option<&'static [&'static str]> {
    match source {
        "ran" | "ci" => Some(&["pass", "fail"]),
        "cited" => Some(&["unknown"]),
        "planned" => Some(&["not-run"]),
        _ => None,
    }
}

fn evidence(doc: &Doc, entry: &Entry, index: usize, out: &mut Vec<Finding>) {
    placement(entry, out);
    let ordinal = doc
        .entries
        .iter()
        .take(index)
        .filter(|e| e.name == "evidence")
        .count();
    if ordinal == MAX_EVIDENCE {
        let message = format!(
            "A record holds at most {MAX_EVIDENCE} `evidence` blocks. Merge or drop this one."
        );
        out.push(EVIDENCE_COUNT.finding(entry.line, &entry.name, message));
    }
    let source = entry.get("source").unwrap_or_default();
    let needed: &[&str] = match source {
        "ran" => &["cmd", "at"],
        "ci" => &["run", "at"],
        "cited" => &["test"],
        "planned" => &["test", "step"],
        _ => &[],
    };
    let lacking = missing(entry, needed);
    if !lacking.is_empty() {
        let message = format!(
            "`evidence` with `source={source}` needs {}. Add them.",
            lacking.join(", ")
        );
        out.push(EVIDENCE_SOURCE_FIELDS.finding(entry.line, &entry.name, message));
    }
    if let (Some(results), Some(result)) = (allowed(source), entry.get("result"))
        && !results.contains(&result)
    {
        let message = format!(
            "`result` of `evidence` with `source={source}` is {}, not `{result}`. Set `result` to one of those.",
            results.join(" or ")
        );
        out.push(EVIDENCE_RESULT.finding(entry.line, &entry.name, message));
    }
    for id in covers(entry) {
        if !doc
            .of("interface-change")
            .any(|(_, change)| change.id.as_deref() == Some(id))
        {
            let message = format!(
                "`covers` of `evidence` names `{id}`, which is no `interface-change` of this record. Correct the id or add the change."
            );
            out.push(EVIDENCE_COVERS.finding(entry.line, &entry.name, message));
        }
    }
    // A body-line `Test:` bypasses the brace check, so it gets the same one.
    if entry.body.iter().any(|key| key == "test")
        && let Some(test) = entry.get("test")
        && let Some((rule, message)) = value_fault("evidence", "test", test)
    {
        out.push(rule.finding(entry.line, &entry.name, message));
    }
}

fn not_verified(entry: &Entry, out: &mut Vec<Finding>) {
    placement(entry, out);
    if !entry.has_list {
        let message =
            "The body of `not-verified` is a list with at least one item. Add the list.".to_owned();
        out.push(NOT_VERIFIED_EMPTY.finding(entry.line, &entry.name, message));
    }
}

/// Exactly one `not-verified` per `## Interface changes` section, or per
/// review record.
fn not_verified_count(doc: &Doc, out: &mut Vec<Finding>) {
    let scopes: Vec<u32> = doc
        .review
        .map_or_else(|| doc.sections.clone(), |at| vec![at]);
    for scope in scopes {
        let held: Vec<&Entry> = doc
            .of("not-verified")
            .map(|(_, e)| e)
            .filter(|e| e.scope == Some(scope) || doc.review.is_some())
            .collect();
        match held.as_slice() {
            [_] => {}
            [] => {
                let message =
                    "This record has no `not-verified` block; it needs exactly one. Add one."
                        .to_owned();
                out.push(NOT_VERIFIED_COUNT.finding(scope, "not-verified", message));
            }
            [_, rest @ ..] => {
                for extra in rest {
                    let message =
                        "A section or review record holds exactly one `not-verified` block. Merge this one into the first."
                            .to_owned();
                    out.push(NOT_VERIFIED_COUNT.finding(extra.line, "not-verified", message));
                }
            }
        }
    }
}

/// A review record whose cli or http change has only pseudo examples.
fn no_executed(doc: &Doc, out: &mut Vec<Finding>) {
    if doc.review.is_none() {
        return;
    }
    for (index, change) in doc.of("interface-change") {
        let examples: Vec<&Entry> = doc
            .of("example")
            .map(|(_, e)| e)
            .filter(|e| e.parent == Some(index))
            .collect();
        let runs_on_cli_or_http = examples
            .iter()
            .any(|e| matches!(e.get("shape").unwrap_or("cli"), "cli" | "http"));
        if !examples.is_empty()
            && runs_on_cli_or_http
            && examples.iter().all(|e| e.get("mode") == Some("pseudo"))
        {
            let message = "This cli or http change has only pseudo examples; run one and record it as an executed example.".to_owned();
            out.push(NO_EXECUTED_EXAMPLE.finding(change.line, &change.name, message));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::console::model::Severity;
    use crate::console::render::lint;

    macro_rules! fixture {
        ($slug:literal) => {
            (
                $slug,
                include_str!(concat!(
                    "../../../../tests/fixtures/t10/common/rules/",
                    $slug,
                    ".md"
                )),
            )
        };
    }

    const FIXTURES: [(&str, &str); 11] = [
        fixture!("example-executed-fields"),
        fixture!("example-pseudo-fields"),
        fixture!("example-ev"),
        fixture!("evidence-source-fields"),
        fixture!("evidence-result"),
        fixture!("evidence-covers"),
        fixture!("evidence-count"),
        fixture!("option-ref"),
        fixture!("not-verified-count"),
        fixture!("not-verified-empty"),
        fixture!("no-executed-example"),
    ];

    #[test]
    fn each_rule_fires_on_its_fixture_and_on_nothing_else() {
        for (slug, source) in FIXTURES {
            let slugs: Vec<String> = lint(source)
                .into_iter()
                .filter_map(|finding| finding.rule)
                .collect();
            assert_eq!(slugs, [slug], "{slug}");
        }
    }

    #[test]
    fn no_executed_example_is_a_warning() {
        let source = FIXTURES[10].1;
        assert!(
            lint(source)
                .iter()
                .all(|finding| finding.severity == Severity::Warning)
        );
    }

    #[test]
    fn a_bare_directive_outside_any_review_context_is_left_to_the_grammar() {
        let source = ":::evidence{#e level=unit source=ran result=pass at=0b9cca7}\n:::\n";
        assert_eq!(lint(source), []);
    }

    #[test]
    fn a_directive_under_another_heading_of_a_plan_is_misplaced() {
        let source = "# T\n\n## Interface changes\n\n:::not-verified{#a}\n- x\n:::\n\n## Other\n\n:::not-verified{#b}\n- y\n:::\n";
        let got: Vec<_> = lint(source)
            .into_iter()
            .filter_map(|finding| finding.rule)
            .collect();
        assert_eq!(got, ["placement"]);
    }
}
