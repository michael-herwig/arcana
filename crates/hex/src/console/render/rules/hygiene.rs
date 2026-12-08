//! Lint rules of record hygiene: links and relations (C-3453). Both are
//! warnings and read the record text, not a directive.

use std::sync::LazyLock;

use regex::Regex;

use super::{Level, Rule};
use crate::console::model::{Finding, FindingClass};
use crate::py::re;

const RELATION_LINK: Rule = Rule::new("relation-link", FindingClass::Misplaced, Level::Warning);
const RESEARCH_FEEDS: Rule = Rule::new(
    "research-feeds",
    FindingClass::MissingAttribute,
    Level::Warning,
);

/// A research note dated on or after this day names what it feeds.
const FEEDS_FROM: &str = "2026-12-05";

static MD_LINK: LazyLock<Regex> = LazyLock::new(|| re(r"\[[^\]]*\]\([^)]*\)"));
static BARE_ID: LazyLock<Regex> = LazyLock::new(|| re(r"\badr_[0-9]{4}\b|[A-Za-z0-9_./-]+\.md\b"));

/// The `label: value` of a field line (`**Label:** value`, `- Label: value`),
/// label lower-cased.
fn field(line: &str) -> Option<(String, &str)> {
    let t = line.trim_start();
    let t = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .unwrap_or(t)
        .trim_start()
        .trim_start_matches("**");
    let colon = t.find(':')?;
    let label = t.get(..colon)?.trim_end_matches("**").trim();
    if label.is_empty() || label.len() > 40 || label.contains(['|', '`', '[', '(']) {
        return None;
    }
    let value = t.get(colon + 1..)?.trim_start_matches("**").trim();
    Some((label.to_ascii_lowercase(), value))
}

/// Lines outside fenced code with their 1-based numbers.
fn prose(source: &str) -> impl Iterator<Item = (u32, &str)> {
    let mut fenced = false;
    source
        .lines()
        .zip(1_u32..)
        .filter_map(move |(line, number)| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                fenced = !fenced;
                return None;
            }
            (!fenced).then_some((number, line))
        })
}

/// A research note: `**Expires:**` under `## Metadata`. Its `**Date:**` line number and day.
fn research_date(source: &str) -> Option<(u32, String)> {
    let mut metadata = false;
    let mut expires = false;
    let mut date = None;
    for (number, line) in prose(source) {
        if let Some(heading) = line.strip_prefix("## ") {
            metadata = heading.trim() == "Metadata";
        } else if metadata {
            match field(line) {
                Some((label, _)) if label == "expires" => expires = true,
                Some((label, value)) if label == "date" && date.is_none() => {
                    date = Some((number, value.to_owned()));
                }
                _ => {}
            }
        }
    }
    date.filter(|_| expires)
}

/// The hygiene warnings of `source`, in line order.
// shortcut: a `Related` entry that wraps onto a second line is read on its first line only
pub(in crate::console::render) fn findings(source: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut feeds = false;
    for (number, line) in prose(source) {
        let Some((label, value)) = field(line) else {
            continue;
        };
        feeds |= label == "feeds";
        if !label.starts_with("related") {
            continue;
        }
        let unlinked = MD_LINK.replace_all(value, "");
        if let Some(bare) = BARE_ID.find(&unlinked) {
            out.push(RELATION_LINK.finding(
                number,
                "related",
                format!(
                    "The `{label}` entry names `{}` without a Markdown link.",
                    bare.as_str()
                ),
            ));
        }
    }
    if let Some((number, day)) = research_date(source)
        && !feeds
        && day.as_str() >= FEEDS_FROM
    {
        out.push(RESEARCH_FEEDS.finding(
            number,
            "research",
            format!("A research note dated {day} has no `**Feeds:**` line."),
        ));
    }
    out.sort_by_key(|f| f.line);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::model::Severity;

    const RELATION: &str =
        include_str!("../../../../tests/fixtures/t10/common/rules/relation-link.md");
    const MISSING: &str =
        include_str!("../../../../tests/fixtures/t10/common/rules/research-feeds.md");
    const OLD: &str = include_str!("../../../../tests/fixtures/t10/records/research-feeds-old.md");
    const OK: &str = include_str!("../../../../tests/fixtures/t10/records/research-feeds-ok.md");

    fn rules(source: &str) -> Vec<(String, Severity, u32)> {
        findings(source)
            .into_iter()
            .filter_map(|f| Some((f.rule?, f.severity, f.line)))
            .collect()
    }

    #[test]
    fn a_bare_related_entry_warns_and_a_linked_one_does_not() {
        let found = rules(RELATION);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            found.first().map(|(r, s, _)| (r.as_str(), *s)),
            Some(("relation-link", Severity::Warning))
        );
        assert_eq!(rules("**Related ADR:** N/A\n"), []);
        assert_eq!(rules("```\n**Related ADR:** adr_0101\n```\n"), []);
        assert_eq!(
            rules("**Related:** [0030](adr_0030_x.md) · `plan_a.md`\n").len(),
            1
        );
    }

    #[test]
    fn research_from_the_start_day_names_what_it_feeds() {
        assert_eq!(
            rules(MISSING).first().map(|(r, s, _)| (r.as_str(), *s)),
            Some(("research-feeds", Severity::Warning))
        );
        assert_eq!(rules(OLD), []);
        assert_eq!(rules(OK), []);
    }
}
