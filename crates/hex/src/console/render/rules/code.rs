//! Lint rules of the code part: the attributes of a fence, its `hl` ranges,
//! its language, and the line notes bound to it. The renderer asks the same
//! functions, so a fence shows what the lint says.

use std::collections::BTreeSet;

use comrak::nodes::{ListType, Node, NodeValue};
use hex_ui::{Attr, AttrType};

use super::{Level, Rule};
use crate::console::model::Finding;
use crate::console::model::FindingClass::{BadType, Misplaced, UnknownAttribute};
use crate::console::render::{directive, highlight};

pub(in crate::console::render) const FENCE_ATTR_UNKNOWN: Rule =
    Rule::new("fence-attr-unknown", UnknownAttribute, Level::Error);
pub(in crate::console::render) const FENCE_ATTR_VALUE: Rule =
    Rule::new("fence-attr-value", BadType, Level::Error);
pub(in crate::console::render) const HL_RANGE: Rule = Rule::new("hl-range", BadType, Level::Error);
pub(in crate::console::render) const LINE_NOTE_RANGE: Rule =
    Rule::new("line-note-range", Misplaced, Level::Error);
pub(in crate::console::render) const TREE_INDENT: Rule =
    Rule::new("tree-indent", Misplaced, Level::Error);
pub(in crate::console::render) const UNKNOWN_LANGUAGE: Rule =
    Rule::new("unknown-language", BadType, Level::Warning);

/// A fence names at most this many `hl` ranges.
const MAX_HL_RANGES: usize = 8;
/// Language words that mean plain text and need no grammar.
const PLAIN: [&str; 4] = ["text", "txt", "plain", "plaintext"];

/// Whether `lang` is one of the console's own languages.
pub(in crate::console::render) fn own_language(lang: &str) -> bool {
    matches!(lang, "pseudo" | "console" | "http" | "tree" | "mermaid")
}

/// Whether `lang` renders as plain text on purpose.
pub(in crate::console::render) fn plain_language(lang: &str) -> bool {
    PLAIN.contains(&lang)
}

/// A rule and the sentence the finding or the inline error carries.
pub(in crate::console::render) type Fault = (Rule, String);

/// What is wrong with the fence whose raw info string is `info` and whose text
/// is `literal`: attribute names and values, `hl`, the language, a `tree`'s
/// indentation. A `hex-` fence is a directive and has none of these.
pub(in crate::console::render) fn fence_faults(info: &str, literal: &str) -> Vec<Fault> {
    let info = info.trim();
    if info.starts_with("hex-") {
        return Vec::new();
    }
    let (lang, attrs) = match directive::parse_info(info) {
        Ok(parsed) => parsed,
        Err(reason) => {
            let message = format!("The attributes of this fence do not parse: {reason}.");
            return vec![(FENCE_ATTR_VALUE, message)];
        }
    };
    let mut faults = Vec::new();
    let Ok(manifest) = hex_ui::manifest() else {
        return faults;
    };
    let rows = |name: &str| manifest.fences.iter().find(|fence| fence.lang == name);
    let known: Vec<&Attr> = ["*", lang.unwrap_or_default()]
        .into_iter()
        .filter_map(rows)
        .flat_map(|fence| fence.attrs.iter())
        .collect();
    let lines = literal.lines().count();
    let mut keys = BTreeSet::new();
    for (key, value) in &attrs.pairs {
        if !keys.insert(key.as_str()) {
            let message = format!("`{key}` is written twice on this fence; write it once.");
            faults.push((FENCE_ATTR_VALUE, message));
            continue;
        }
        let Some(attr) = known.iter().find(|attr| attr.name == *key) else {
            let on = lang.map_or_else(String::new, |lang| format!(" `{lang}`"));
            let message = format!("`{key}` is not an attribute of a{on} fence.");
            faults.push((FENCE_ATTR_UNKNOWN, message));
            continue;
        };
        if key == "hl" {
            if let Some(message) = hl_fault(value, lines, attr) {
                faults.push((HL_RANGE, message));
            }
        } else if let Some(need) = value_fault(attr, value) {
            let message = format!("`{key}` of a fence must be {need}, not `{value}`.");
            faults.push((FENCE_ATTR_VALUE, message));
        }
    }
    if let Some(lang) = lang {
        if lang == "tree"
            && let Some(message) = tree_indent_fault(literal)
        {
            faults.push((TREE_INDENT, message));
        }
        // An empty fence has nothing to highlight, so no grammar is missed.
        if !literal.trim().is_empty()
            && !own_language(lang)
            && !plain_language(lang)
            && !highlight::knows_language(lang)
        {
            let message = format!("No grammar covers `{lang}`; the fence renders as plain text.");
            faults.push((UNKNOWN_LANGUAGE, message));
        }
    }
    faults
}

/// A `tree` line split into its marker (`+`, `~` or `-` followed by a space), its leading
/// spaces and its text. The marker column is removed before the indentation is counted.
pub(in crate::console::render) fn tree_line(line: &str) -> (Option<char>, usize, &str) {
    let (marker, rest) = match (line.chars().next(), line.get(1..)) {
        (Some(mark @ ('+' | '~' | '-')), Some(rest)) if rest.starts_with(' ') => {
            (Some(mark), rest.get(1..).unwrap_or_default())
        }
        _ => (None, line),
    };
    let text = rest.trim_start_matches(' ');
    (marker, rest.len() - text.len(), text)
}

/// Why the indentation of a `tree` fence is not two spaces per level, or `None`.
pub(in crate::console::render) fn tree_indent_fault(literal: &str) -> Option<String> {
    let mut previous: Option<usize> = None;
    for (at, line) in literal.lines().enumerate() {
        let (_, spaces, text) = tree_line(line);
        if text.is_empty() {
            continue;
        }
        let number = at + 1;
        if text.starts_with('\t') {
            return Some(format!(
                "Line {number} of the tree is indented with a tab; use two spaces per level."
            ));
        }
        if spaces % 2 != 0 {
            return Some(format!(
                "Line {number} of the tree is indented {spaces} spaces; use two per level."
            ));
        }
        let depth = spaces.checked_div(2).unwrap_or(0);
        let too_deep = previous.map_or(depth > 0, |previous| depth > previous + 1);
        if too_deep {
            return Some(format!(
                "Line {number} of the tree is indented more than one level below the line above."
            ));
        }
        previous = Some(depth);
    }
    None
}

/// `Some(what it must be)` when `value` is not a value of `attr`.
fn value_fault(attr: &Attr, value: &str) -> Option<String> {
    if let Some(need) = directive::value_need(attr, value) {
        return Some(need);
    }
    match attr.ty {
        // `value_need` has checked that the number parses.
        AttrType::Int => {
            let number = value.parse::<i64>().ok()?;
            let (low, high) = (attr.min.unwrap_or(i64::MIN), attr.max.unwrap_or(i64::MAX));
            (number < low || number > high).then(|| match (attr.min, attr.max) {
                (Some(low), Some(high)) => format!("from {low} to {high}"),
                (Some(low), None) => format!("{low} or more"),
                (None, Some(high)) => format!("{high} or less"),
                (None, None) => "a whole number".to_owned(),
            })
        }
        // `hl`'s `max` counts ranges and is checked by `hl_fault` before this.
        AttrType::String => attr.max.and_then(|max| {
            let too_long = i64::try_from(value.chars().count()).map_or(true, |n| n > max);
            too_long.then(|| format!("at most {max} characters"))
        }),
        _ => None,
    }
}

/// The ranges of an `hl` value, `2,4-6` as `[(2, 2), (4, 6)]`, or why it is not one.
pub(in crate::console::render) fn hl_ranges(value: &str) -> Result<Vec<(usize, usize)>, String> {
    let mut ranges = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let number = |text: &str| {
            let text = text.trim();
            (!text.is_empty() && text.chars().all(|c| c.is_ascii_digit()))
                .then(|| text.parse::<usize>().ok())
                .flatten()
        };
        match (number(from), number(to)) {
            (Some(from), Some(to)) if from >= 1 && from <= to => ranges.push((from, to)),
            _ => return Err(format!("`{part}` is not a line `n` or a range `a-b`")),
        }
    }
    Ok(ranges)
}

fn hl_fault(value: &str, lines: usize, attr: &Attr) -> Option<String> {
    let limit = attr
        .max
        .and_then(|max| usize::try_from(max).ok())
        .unwrap_or(MAX_HL_RANGES);
    let ranges = match hl_ranges(value) {
        Ok(ranges) => ranges,
        Err(reason) => return Some(format!("`hl` of a fence: {reason}.")),
    };
    if ranges.len() > limit {
        return Some(format!(
            "`hl` of a fence names {} ranges; the limit is {limit}.",
            ranges.len()
        ));
    }
    let outside = ranges.iter().find(|(_, to)| *to > lines)?;
    Some(format!(
        "`hl` of a fence names line {} of a {lines}-line fence.",
        outside.1
    ))
}

/// The line ranges of the items of the ordered list `list` when it is bound
/// to the fence right above it: every item starts `L<n>:` or `L<a>-<b>:`.
pub(in crate::console::render) fn bound_notes(list: Node<'_>) -> Option<Vec<(usize, usize)>> {
    let NodeValue::List(settings) = &list.data().value else {
        return None;
    };
    let fence = list.previous_sibling()?;
    let NodeValue::CodeBlock(code) = &fence.data().value else {
        return None;
    };
    let lang = code.info.split_whitespace().next().unwrap_or_default();
    if settings.list_type != ListType::Ordered
        || !code.fenced
        || lang.starts_with("hex-")
        || lang == "mermaid"
    {
        return None;
    }
    let notes: Option<Vec<_>> = list
        .children()
        .map(|item| note_range(&lead(item)))
        .collect();
    notes.filter(|notes| !notes.is_empty())
}

/// The leading text of a list item: its first paragraph up to the first non-text inline.
fn lead(item: Node<'_>) -> String {
    let Some(paragraph) = item.first_child() else {
        return String::new();
    };
    let mut text = String::new();
    for inline in paragraph.children() {
        match &inline.data().value {
            NodeValue::Text(t) => text.push_str(t),
            _ => break,
        }
    }
    text
}

fn note_range(text: &str) -> Option<(usize, usize)> {
    let (range, _) = text.trim_start().strip_prefix('L')?.split_once(':')?;
    let number = |text: &str| {
        (!text.is_empty() && text.chars().all(|c| c.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    match range.split_once('-') {
        Some((from, to)) => Some((number(from)?, number(to)?)),
        None => number(range).map(|line| (line, line)),
    }
}

/// The reason a note range names no line of a fence of `lines` lines.
pub(in crate::console::render) fn note_fault(
    range: (usize, usize),
    lines: usize,
) -> Option<String> {
    let (from, to) = range;
    if from >= 1 && from <= to && to <= lines {
        return None;
    }
    let name = if from == to {
        format!("L{from}")
    } else {
        format!("L{from}-{to}")
    };
    Some(format!(
        "`{name}` names no line of this {lines}-line fence."
    ))
}

/// The findings of one fenced code block `node`, and of the line notes after it.
pub(in crate::console::render) fn check(node: Node<'_>, source: &[&str], out: &mut Vec<Finding>) {
    let NodeValue::CodeBlock(code) = &node.data().value else {
        return;
    };
    let start = node.data().sourcepos.start.line;
    let raw = start
        .checked_sub(1)
        .and_then(|at| source.get(at))
        .and_then(|raw| directive::fence_info(raw));
    if !code.fenced || raw.is_none_or(|info| info.starts_with("hex-")) {
        return;
    }
    let line = u32::try_from(start).unwrap_or(u32::MAX);
    for (rule, message) in fence_faults(raw.unwrap_or_default(), &code.literal) {
        out.push(rule.finding(line, "code", message));
    }
    if let Some(list) = node.next_sibling()
        && let Some(notes) = bound_notes(list)
    {
        let at = u32::try_from(list.data().sourcepos.start.line).unwrap_or(u32::MAX);
        let lines = code.literal.lines().count();
        for message in notes
            .into_iter()
            .filter_map(|range| note_fault(range, lines))
        {
            out.push(LINE_NOTE_RANGE.finding(at, "code", message));
        }
    }
}

#[cfg(test)]
mod tests {
    use comrak::{Arena, parse_document};

    use super::*;
    use crate::console::model::Severity;

    fn rules_of(source: &str) -> Vec<(String, Severity)> {
        crate::console::render::lint(source)
            .into_iter()
            .filter_map(|finding| Some((finding.rule?, finding.severity)))
            .collect()
    }

    fn rule(name: &str) -> (String, Severity) {
        (name.to_owned(), Severity::Error)
    }

    #[test]
    fn a_clean_fence_has_no_finding() {
        let source =
            "```toml {#cfg title=\"a › b\" hl=\"1,2-3\" start=5 fold=0 copy=false}\na\nb\nc\n```\n";
        assert_eq!(rules_of(source), []);
        assert_eq!(rules_of("```\nplain\n```\n"), []);
        assert_eq!(rules_of("```text\nplain\n```\n"), []);
        assert_eq!(rules_of("```console {exit=65}\n$ x\n```\n"), []);
    }

    #[test]
    fn an_unknown_attribute_and_a_foreign_row_are_fence_attr_unknown() {
        assert_eq!(
            rules_of("```toml {colour=red}\na\n```\n"),
            [rule("fence-attr-unknown")]
        );
        assert_eq!(
            rules_of("```toml {exit=1}\na\n```\n"),
            [rule("fence-attr-unknown")]
        );
        assert_eq!(
            rules_of("```console {exit=1 status=2}\n$ a\n```\n"),
            [rule("fence-attr-unknown")]
        );
    }

    #[test]
    fn a_wrong_value_is_fence_attr_value() {
        for bad in [
            "```toml {start=0}\na\n```\n",
            "```toml {fold=x}\na\n```\n",
            "```toml {copy=maybe}\na\n```\n",
            "```console {exit=256}\n$ a\n```\n",
            "```http {status=99}\nGET / HTTP/1.1\n```\n",
            "```toml {#a title=\"x}\na\n```\n",
        ] {
            assert_eq!(rules_of(bad), [rule("fence-attr-value")], "{bad}");
        }
    }

    #[test]
    fn a_bad_hl_is_hl_range() {
        for bad in [
            "```toml {hl=2}\na\n```\n",
            "```toml {hl=\"0\"}\na\n```\n",
            "```toml {hl=\"3-2\"}\na\nb\nc\n```\n",
            "```toml {hl=\"x\"}\na\n```\n",
            "```toml {hl=\"1,2,3,4,5,6,7,8,9\"}\na\nb\nc\nd\ne\nf\ng\nh\ni\n```\n",
        ] {
            assert_eq!(rules_of(bad), [rule("hl-range")], "{bad}");
        }
    }

    #[test]
    fn an_unknown_language_is_a_warning() {
        assert_eq!(
            rules_of("```foo\nx\n```\n"),
            [("unknown-language".to_owned(), Severity::Warning)]
        );
    }

    #[test]
    fn a_note_outside_its_fence_is_line_note_range() {
        let list = |note: &str| format!("```toml\na\nb\nc\n```\n\n1. {note}\n2. L1: fine\n");
        assert_eq!(rules_of(&list("L9: gone")), [rule("line-note-range")]);
        assert_eq!(rules_of(&list("L2-5: gone")), [rule("line-note-range")]);
        assert_eq!(rules_of(&list("L3-2: back")), [rule("line-note-range")]);
        assert_eq!(rules_of(&list("L2-3: fine")), []);
    }

    #[test]
    fn a_list_that_is_not_all_notes_stays_plain() {
        let source = "```toml\na\n```\n\n1. L9: gone\n2. an ordinary item\n";
        assert_eq!(rules_of(source), []);
        let unordered = "```toml\na\n```\n\n- L9: gone\n";
        assert_eq!(rules_of(unordered), []);
        let apart = "```toml\na\n```\n\ntext\n\n1. L9: gone\n";
        assert_eq!(rules_of(apart), []);
    }

    #[test]
    fn a_tree_indents_two_spaces_per_level() {
        assert_eq!(
            tree_indent_fault("crates/\n  hex/\n    src/\n  hex-ui/\n"),
            None
        );
        assert_eq!(tree_indent_fault("+ a/\n  ~ b\n  - c\n"), None);
        for bad in ["a/\n   b/\n", "a/\n    b/\n", "  a/\n", "a/\n\tb\n"] {
            assert!(tree_indent_fault(bad).is_some(), "{bad:?}");
        }
        assert_eq!(tree_line("+ x/"), (Some('+'), 0, "x/"));
        assert_eq!(tree_line("-x"), (None, 0, "-x"));
    }

    #[test]
    fn notes_read_their_ranges() {
        let arena = Arena::new();
        let root = parse_document(
            &arena,
            "```toml\na\nb\n```\n\n1. L2: x\n2. L1-2: y\n",
            &directive::options(),
        );
        let list = root.children().nth(1);
        assert_eq!(list.and_then(bound_notes), Some(vec![(2, 2), (1, 2)]));
        assert_eq!(hl_ranges("2,4-6"), Ok(vec![(2, 2), (4, 6)]));
        assert!(hl_ranges("a").is_err());
    }
}
