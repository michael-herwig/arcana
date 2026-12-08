//! Lint rules of `choice` and `option`: counts, preview caps, the summary and
//! the `Effect:` item.

use comrak::nodes::{Node, NodeValue};

use super::super::choice::{authored_label, is_preview};
use super::super::directive::{self, Found, parse_info};
use super::super::tradeoffs::{Lead, is_facet_list, lead_of};
use super::super::walk::value_of;
use super::{Level, Rule};
use crate::console::model::Finding;
use crate::console::model::FindingClass::{BadType, Misplaced, MissingAttribute};

const PREVIEW_NO_LANGUAGE: Rule = Rule::new("preview-no-language", MissingAttribute, Level::Error);
const PREVIEW_TOO_LONG: Rule = Rule::new("preview-too-long", Misplaced, Level::Error);
const PREVIEW_TOO_LARGE: Rule = Rule::new("preview-too-large", Misplaced, Level::Error);
const PREVIEWS_PER_OPTION: Rule = Rule::new("previews-per-option", Misplaced, Level::Error);
const OPTION_COUNT: Rule = Rule::new("option-count", Misplaced, Level::Error);
const RECOMMENDED_COUNT: Rule = Rule::new("recommended-count", BadType, Level::Error);
const RESERVED_VALUE: Rule = Rule::new("reserved-value", BadType, Level::Error);
const CHOICE_AGAINST: Rule = Rule::new("choice-against", BadType, Level::Error);
const PREVIEW_SHORT: Rule = Rule::new("preview-short", Misplaced, Level::Warning);
const PREVIEW_LONG: Rule = Rule::new("preview-long", Misplaced, Level::Warning);
const PREVIEW_WIDE: Rule = Rule::new("preview-wide", Misplaced, Level::Warning);
const SUMMARY_LONG: Rule = Rule::new("summary-long", Misplaced, Level::Warning);
const CHOICE_NO_LEGEND: Rule = Rule::new("choice-no-legend", MissingAttribute, Level::Warning);
const OPTION_EFFECT_MISSING: Rule =
    Rule::new("option-effect-missing", MissingAttribute, Level::Warning);

const MAX_PREVIEWS: usize = 3;
const SUMMARY_WORDS: usize = 25;
const MIN_LINES: usize = 3;
const WARN_LINES: usize = 14;
const MAX_LINES: usize = 40;
const MAX_COLUMNS: usize = 80;
const MAX_BYTES: usize = 4096;

/// Every finding of the `choice` containers and their `option`s of `root`.
pub(in crate::console::render) fn findings(root: Node<'_>, source: &str) -> Vec<Finding> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    for node in root.descendants() {
        if !matches!(node.data().value, NodeValue::BlockDirective(_)) {
            continue;
        }
        let Some(found) = directive::found_at(node, &lines) else {
            continue;
        };
        let Ok(attrs) = &found.attrs else {
            continue;
        };
        match found.name.as_str() {
            "choice" => choice(node, &found, &attrs.pairs, &lines, &mut out),
            "option" => option(node, &found, &lines, &mut out),
            _ => {}
        }
    }
    out
}

fn choice(
    node: Node<'_>,
    found: &Found,
    pairs: &[(String, String)],
    lines: &[&str],
    out: &mut Vec<Finding>,
) {
    let mut push = |rule: &Rule, message: String| {
        out.push(rule.finding(found.line, &found.name, message));
    };
    let has_legend = authored_label(lines, node, pairs).is_some()
        || node
            .first_child()
            .is_some_and(|c| matches!(c.data().value, NodeValue::Paragraph));
    if !has_legend {
        push(
            &CHOICE_NO_LEGEND,
            "This `choice` has no `label`, so its legend reads \"Choose an option\".".to_owned(),
        );
    }
    let options: Vec<(Node<'_>, Vec<(String, String)>)> = node
        .children()
        .filter_map(|child| {
            let found = directive::found_at(child, lines).filter(|f| f.name == "option")?;
            Some((child, found.attrs.ok()?.pairs))
        })
        .collect();
    let values: Vec<&str> = options
        .iter()
        .map(|(_, pairs)| value_of(pairs, "value").unwrap_or_default())
        .collect();
    let previews = options
        .iter()
        .any(|(option, _)| option.children().any(|c| is_preview(c, lines)));
    let (low, high) = if previews { (2, 5) } else { (2, 9) };
    if !(low..=high).contains(&options.len()) {
        let with = if previews { "with" } else { "without" };
        push(
            &OPTION_COUNT,
            format!(
                "A `choice` {with} previews holds {low} to {high} options; this one holds {}.",
                options.len()
            ),
        );
    }
    let recommended = options
        .iter()
        .filter(|(_, pairs)| value_of(pairs, "recommended") == Some("true"))
        .count();
    if recommended > 1 {
        push(
            &RECOMMENDED_COUNT,
            format!("At most one option is `recommended`; {recommended} are."),
        );
    }
    if value_of(pairs, "other") != Some("false") && values.contains(&"other") {
        push(
            &RESERVED_VALUE,
            "The option value `other` is reserved for the \"Other, explain\" row.".to_owned(),
        );
    }
    if let Some(against) = value_of(pairs, "against")
        && !values.contains(&against)
    {
        push(
            &CHOICE_AGAINST,
            format!("`against` is `{against}`, which is no option value of this `choice`."),
        );
    }
}

fn option(node: Node<'_>, found: &Found, lines: &[&str], out: &mut Vec<Finding>) {
    let mut push = |rule: &Rule, line: u32, message: String| {
        out.push(rule.finding(line, &found.name, message));
    };
    if let Some(summary) = node
        .first_child()
        .filter(|c| matches!(c.data().value, NodeValue::Paragraph))
    {
        let words = text_of(summary).split_whitespace().count();
        if words > SUMMARY_WORDS {
            push(
                &SUMMARY_LONG,
                found.line,
                format!(
                    "The summary is {words} words; keep it to one sentence of {SUMMARY_WORDS} or fewer."
                ),
            );
        }
    }
    // The panel reads only top-level lists whose every item has a lead word.
    let has_effect = node
        .children()
        .filter(|list| is_facet_list(list))
        .flat_map(comrak::arena_tree::Node::children)
        .any(|item| lead_of(item) == Some(Lead::Effect));
    if !has_effect {
        push(
            &OPTION_EFFECT_MISSING,
            found.line,
            "This option has no `Effect:` item, so \"What changes for you\" reads \"not written\". Add `- Effect: <what changes>` to a list whose items all open with a lead word."
                .to_owned(),
        );
    }
    let previews: Vec<Node<'_>> = node.children().filter(|c| is_preview(c, lines)).collect();
    if let Some(extra) = previews.get(MAX_PREVIEWS) {
        push(
            &PREVIEWS_PER_OPTION,
            line_of(extra),
            format!(
                "An option holds at most {MAX_PREVIEWS} previews; this one holds {}.",
                previews.len()
            ),
        );
    }
    for preview in previews {
        for fence in preview.descendants().filter(|n| is_fence(n)) {
            fence_caps(fence, &mut |rule, message| {
                out.push(rule.finding(line_of(fence), &found.name, message));
            });
        }
    }
}

fn is_fence(node: Node<'_>) -> bool {
    matches!(&node.data().value, NodeValue::CodeBlock(cb) if cb.fenced)
}

fn fence_caps(fence: Node<'_>, push: &mut dyn FnMut(&Rule, String)) {
    let NodeValue::CodeBlock(cb) = &fence.data().value else {
        return;
    };
    let lang = parse_info(&cb.info).ok().and_then(|(lang, _)| lang);
    if lang.is_none_or(str::is_empty) {
        push(
            &PREVIEW_NO_LANGUAGE,
            "A preview fence needs a language.".to_owned(),
        );
    }
    let text = &cb.literal;
    let rows = text.lines().count();
    if text.len() > MAX_BYTES {
        push(
            &PREVIEW_TOO_LARGE,
            format!(
                "A preview is at most {MAX_BYTES} bytes; this one is {}.",
                text.len()
            ),
        );
    }
    if rows > MAX_LINES {
        push(
            &PREVIEW_TOO_LONG,
            format!("A preview is at most {MAX_LINES} lines; this one is {rows}."),
        );
    } else if rows > WARN_LINES {
        push(
            &PREVIEW_LONG,
            format!("A preview over {WARN_LINES} lines is long; this one is {rows}."),
        );
    } else if rows < MIN_LINES {
        push(
            &PREVIEW_SHORT,
            format!("A preview under {MIN_LINES} lines shows little; this one is {rows}."),
        );
    }
    if text.lines().any(|l| l.chars().count() > MAX_COLUMNS) {
        push(
            &PREVIEW_WIDE,
            format!("A preview line over {MAX_COLUMNS} columns scrolls sideways."),
        );
    }
}

fn line_of(node: Node<'_>) -> u32 {
    u32::try_from(node.data().sourcepos.start.line).unwrap_or(u32::MAX)
}

fn text_of(node: Node<'_>) -> String {
    let mut text = String::new();
    for child in node.descendants().skip(1) {
        match &child.data().value {
            NodeValue::Text(t) => text.push_str(t),
            NodeValue::Code(c) => text.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }
    text
}
