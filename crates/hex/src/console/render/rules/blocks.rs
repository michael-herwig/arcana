//! Lint rules of tabs, formats, compare and matrix.

use comrak::nodes::{Node, NodeValue};

use super::super::blocks::compare;
use super::super::blocks::formats::{self, Fault, Format};
use super::super::blocks::tabs;
use super::super::blocks::weights;
use super::super::directive::{self, Found, parse_info};
use super::super::walk::value_of;
use super::{Level, Rule};
use crate::console::model::FindingClass::{BadType, Misplaced};
use crate::console::model::{Finding, Severity};

const TABS_CHILDREN: Rule = Rule::new("tabs-children", Misplaced, Level::Error);
const FORMATS_BODY: Rule = Rule::new("formats-body", Misplaced, Level::Error);
const FORMATS_SHOW: Rule = Rule::new("formats-show", BadType, Level::Error);
const FORMATS_DEFAULT: Rule = Rule::new("formats-default", BadType, Level::Error);
const FORMATS_LIMITS: Rule = Rule::new("formats-limits", Misplaced, Level::Error);
const FORMATS_PARSE: Rule = Rule::new("formats-parse", Misplaced, Level::Error);
const MATRIX_FOR: Rule = Rule::new("matrix-for", BadType, Level::Error);
const MATRIX_COLUMNS: Rule = Rule::new("matrix-columns", BadType, Level::Error);
const MATRIX_SCORE: Rule = Rule::new("matrix-score", BadType, Level::Derived);
const MATRIX_WEIGHTS: Rule = Rule::new("matrix-weights", Misplaced, Level::Derived);
const MATRIX_TOTAL: Rule = Rule::new("matrix-total", Misplaced, Level::Derived);
const WEIGHT_TABLE_OUTSIDE: Rule = Rule::new("weight-table-outside", Misplaced, Level::Warning);
const MATRIX_OUTCOME: Rule = Rule::new("matrix-outcome", Misplaced, Level::Warning);
const DIFF_LANGUAGES: Rule = Rule::new("diff-languages", BadType, Level::Error);

/// Every finding of the four block directives and the `formats=` fence of the
/// parsed record `root`.
pub(in crate::console::render) fn findings(root: Node<'_>, source: &str) -> Vec<Finding> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    for node in root.descendants() {
        match &node.data().value {
            NodeValue::BlockDirective(_) => {
                if let Some(found) = directive::found_at(node, &lines) {
                    container(node, &found, &lines, &mut out);
                }
            }
            NodeValue::CodeBlock(cb) if cb.fenced => fence(node, &cb.info, &cb.literal, &mut out),
            _ => {}
        }
    }
    derived_tables(root, &lines, &mut out);
    out
}

fn container(node: Node<'_>, found: &Found, lines: &[&str], out: &mut Vec<Finding>) {
    let Ok(attrs) = &found.attrs else {
        return;
    };
    match found.name.as_str() {
        "tabs" => tabs_children(node, found, out),
        "formats" => formats_container(node, found, &attrs.pairs, out),
        "matrix" => matrix(node, found, &attrs.pairs, lines, out),
        "compare" if value_of(&attrs.pairs, "view") == Some("diff") => {
            if let Some(message) = compare::language_fault(node) {
                out.push(DIFF_LANGUAGES.finding(found.line, &found.name, message));
            }
        }
        _ => {}
    }
}

fn tabs_children(node: Node<'_>, found: &Found, out: &mut Vec<Finding>) {
    let (_, panels) = tabs::panels(node);
    if !(2..=8).contains(&panels.len()) {
        let message = format!(
            "`tabs` holds {} panels; it needs 2 to 8 fences or `###` sections.",
            panels.len()
        );
        out.push(TABS_CHILDREN.finding(found.line, &found.name, message));
    }
}

fn formats_container(
    node: Node<'_>,
    found: &Found,
    pairs: &[(String, String)],
    out: &mut Vec<Finding>,
) {
    let mut push = |rule: &Rule, message: String| {
        out.push(rule.finding(found.line, &found.name, message));
    };
    let show = value_of(pairs, "show");
    let listed = formats::parse_show(show.unwrap_or("json,toml,yaml"));
    if listed.is_none() {
        push(
            &FORMATS_SHOW,
            format!(
                "`show` of `formats` is 1 to 3 distinct values of json, toml and yaml, not `{}`.",
                show.unwrap_or_default()
            ),
        );
    }
    if let (Some(listed), Some(default)) = (&listed, value_of(pairs, "default"))
        && let Some(format) = Format::from_lang(default)
        && !listed.contains(&format)
    {
        push(
            &FORMATS_DEFAULT,
            format!("`default` of `formats` is `{default}`, which `show` does not list."),
        );
    }
    let children: Vec<Node<'_>> = node.children().collect();
    let source = match children.as_slice() {
        [only] => match &only.data().value {
            NodeValue::CodeBlock(cb) if cb.fenced => parse_info(&cb.info)
                .ok()
                .and_then(|(lang, _)| lang.and_then(Format::from_lang))
                .map(|format| (format, cb.literal.clone())),
            _ => None,
        },
        _ => None,
    };
    let Some((format, text)) = source else {
        push(
            &FORMATS_BODY,
            "The body of `formats` is exactly one json, toml or yaml fence.".to_owned(),
        );
        return;
    };
    if let Some((rule, message)) = source_fault(format, &text) {
        push(rule, message);
    }
}

/// The fence form: a json, toml or yaml fence with `formats="<list>"`.
fn fence(node: Node<'_>, info: &str, literal: &str, out: &mut Vec<Finding>) {
    let Ok((lang, attrs)) = parse_info(info) else {
        return;
    };
    if lang.is_some_and(|l| l.starts_with("hex-")) {
        return;
    }
    let Some(list) = value_of(&attrs.pairs, "formats") else {
        return;
    };
    let line = u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX);
    let mut push = |rule: &Rule, message: String| {
        out.push(rule.finding(line, "formats", message));
    };
    let Some(format) = lang.and_then(Format::from_lang) else {
        push(
            &FORMATS_BODY,
            "`formats` goes on a json, toml or yaml fence.".to_owned(),
        );
        return;
    };
    if formats::parse_show(list).is_none() {
        push(
            &FORMATS_SHOW,
            format!("`formats` is 1 to 3 distinct values of json, toml and yaml, not `{list}`."),
        );
    }
    if let Some((rule, message)) = source_fault(format, literal) {
        push(rule, message);
    }
}

fn source_fault(format: Format, text: &str) -> Option<(&'static Rule, String)> {
    match formats::read(format, text) {
        Ok(_) => None,
        Err(Fault::Limits(why)) => Some((&FORMATS_LIMITS, why)),
        Err(Fault::Parse(why)) => Some((
            &FORMATS_PARSE,
            format!("The {} source does not parse: {why}", format.upper()),
        )),
    }
}

/// What a matrix's header and numbers say, shared by the directive and the
/// derived table; `warn` turns each error into a warning.
struct Subject<'a> {
    line: u32,
    parsed: &'a weights::Parsed,
    scale: u32,
    /// The record's `**Chosen Option:**` value, when the columns match options.
    chosen: Option<String>,
    warn: bool,
}

impl Subject<'_> {
    fn faults(&self, out: &mut Vec<Finding>) {
        let analysis = weights::analyse(self.parsed, self.scale);
        let mut push = |rule: &Rule, message: String| {
            let finding = rule.finding(self.line, "matrix", message);
            out.push(if self.warn {
                Finding {
                    severity: Severity::Warning,
                    ..finding
                }
            } else {
                finding
            });
        };
        if let Some(message) = analysis.score.clone() {
            push(&MATRIX_SCORE, message);
        }
        if let Some(message) = analysis.weights.clone() {
            push(&MATRIX_WEIGHTS, message);
        }
        if let Some(message) = analysis.total.clone() {
            push(&MATRIX_TOTAL, message);
        }
        if let Some(chosen) = &self.chosen
            && let Some(message) = weights::outcome(&self.parsed.options, &analysis, chosen)
        {
            out.push(MATRIX_OUTCOME.finding(self.line, "matrix", message));
        }
    }
}

fn matrix(
    node: Node<'_>,
    found: &Found,
    pairs: &[(String, String)],
    lines: &[&str],
    out: &mut Vec<Finding>,
) {
    let table = node.children().find(|c| weights::is_weight_table(c));
    let Some(parsed) = table.and_then(weights::parse) else {
        // An empty body is the author's placeholder; a body that is not the table is the fault.
        if node.first_child().is_none() {
            return;
        }
        let message = "The body of `matrix` is one table whose header is `Criterion | Weight |` \
                       then one column per option."
            .to_owned();
        out.push(MATRIX_COLUMNS.finding(found.line, &found.name, message));
        return;
    };
    let root = node.ancestors().last().unwrap_or(node);
    let for_id = value_of(pairs, "for");
    let matched = match weights::expected(root, lines, for_id) {
        weights::Expected::NoChoice(id) => {
            let message =
                format!("`for` of `matrix` names `{id}`, which is no `choice` of this record.");
            out.push(MATRIX_FOR.finding(found.line, &found.name, message));
            return;
        }
        weights::Expected::Choice(values) => {
            if !weights::same_names(&parsed.options, &values) {
                let message = format!(
                    "The columns of `matrix` are {}, not the option values of `{}`: {}.",
                    parsed.options.join(", "),
                    for_id.unwrap_or_default(),
                    values.join(", ")
                );
                out.push(MATRIX_COLUMNS.finding(found.line, &found.name, message));
                return;
            }
            true
        }
        weights::Expected::Section(sets) => sets
            .iter()
            .any(|set| weights::same_names(&parsed.options, set)),
    };
    let scale = value_of(pairs, "scale")
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let subject = Subject {
        line: found.line,
        parsed: &parsed,
        scale,
        chosen: matched
            .then(|| crate::console::render::chosen_option(&lines.join("\n")))
            .flatten(),
        warn: false,
    };
    subject.faults(out);
}

/// Tables whose second header is `Weight`, outside any `matrix` directive:
/// findings are warnings, and one outside `## Considered Options` says so.
fn derived_tables(root: Node<'_>, lines: &[&str], out: &mut Vec<Finding>) {
    let mut inside = false;
    for child in root.children() {
        if let NodeValue::Heading(h) = &child.data().value
            && h.level == 2
        {
            inside = heading_is(child, "considered options");
        }
        for node in child.descendants().filter(|n| weights::is_weight_table(n)) {
            let in_matrix = node
                .ancestors()
                .skip(1)
                .any(|a| directive::found_at(a, lines).is_some_and(|f| f.name == "matrix"));
            let Some(parsed) = weights::parse(node).filter(|_| !in_matrix) else {
                continue;
            };
            let matched = match weights::expected(root, lines, None) {
                weights::Expected::Section(sets) => sets
                    .iter()
                    .any(|set| weights::same_names(&parsed.options, set)),
                _ => false,
            };
            if !inside {
                let message = "A table with a `Weight` column outside `## Considered Options` is read as a matrix.".to_owned();
                out.push(WEIGHT_TABLE_OUTSIDE.finding(parsed.line, "matrix", message));
            }
            Subject {
                line: parsed.line,
                parsed: &parsed,
                scale: 5,
                chosen: matched
                    .then(|| crate::console::render::chosen_option(&lines.join("\n")))
                    .flatten(),
                warn: true,
            }
            .faults(out);
        }
    }
}

fn heading_is(node: Node<'_>, text: &str) -> bool {
    let mut plain = String::new();
    for child in node.descendants().skip(1) {
        if let NodeValue::Text(t) = &child.data().value {
            plain.push_str(t);
        }
    }
    plain.trim().eq_ignore_ascii_case(text)
}
