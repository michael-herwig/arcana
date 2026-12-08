//! The grammar rules: nesting depth, the body-line form, placement, reserved
//! ids and the value rules of the directive set. The walker in `directive.rs`
//! finds the directives; this file decides what a value or an id may be.

use std::collections::BTreeSet;

use hex_ui::Attr;

use super::{Level, Rule};
use crate::console::model::Finding;
use crate::console::model::FindingClass::{BadType, Misplaced, ReservedId};

pub(in crate::console::render) const BODY_LINE_DUP: Rule =
    Rule::new("body-line-dup", BadType, Level::Error);
pub(in crate::console::render) const NESTING_DEPTH: Rule =
    Rule::new("nesting-depth", Misplaced, Level::Error);
pub(in crate::console::render) const PLACEMENT: Rule =
    Rule::new("placement", Misplaced, Level::Error);
pub(in crate::console::render) const RESERVED_ID: Rule =
    Rule::new("reserved-id", ReservedId, Level::Error);
pub(in crate::console::render) const ATTR_RANGE: Rule =
    Rule::new("attr-range", BadType, Level::Error);
pub(in crate::console::render) const KINDS_VALUE: Rule =
    Rule::new("kinds-value", BadType, Level::Error);
pub(in crate::console::render) const RELATIONS_OF: Rule =
    Rule::new("relations-of", BadType, Level::Error);
pub(in crate::console::render) const URL_SCHEME: Rule =
    Rule::new("url-scheme", BadType, Level::Error);
pub(in crate::console::render) const COMMIT_FORMAT: Rule =
    Rule::new("commit-format", BadType, Level::Error);
pub(in crate::console::render) const TEST_VALUE: Rule =
    Rule::new("test-value", BadType, Level::Error);

/// Containers nest three deep: `:::::choice`, `::::option`, `:::compare`.
pub(in crate::console::render) const MAX_DEPTH: usize = 3;

const KINDS: [&str; 7] = [
    "plan",
    "adr",
    "discussion",
    "research",
    "goal",
    "spec",
    "review",
];

const RESERVED: [&str; 12] = [
    "decisions",
    "slots",
    "outcome",
    "ledger",
    "record-top",
    "record-header",
    "review-header",
    "review-sentence",
    "review-grid",
    "review-files",
    "comments",
    "cm-pos",
];

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Why an authored id is reserved, or `None`. `choices` holds the ids of the
/// record's `choice` containers, whose derived ids an author may not take.
pub(in crate::console::render) fn reserved_fault(
    id: &str,
    choices: &BTreeSet<String>,
) -> Option<&'static str> {
    if id.starts_with("hx-") {
        return Some("uses the reserved prefix `hx-`");
    }
    if RESERVED.contains(&id) {
        return Some("is an id the console derives for itself");
    }
    let line_or_note = id
        .rsplit_once('-')
        .is_some_and(|(_, tail)| tail.strip_prefix(['l', 'n']).is_some_and(digits));
    if line_or_note || id.strip_prefix("code-").is_some_and(digits) {
        return Some("is shaped like a line, note or code-block id the console derives");
    }
    let derived_choice = choices.iter().any(|choice| {
        id.strip_prefix(choice.as_str())
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(digits)
            || id.strip_prefix("cmp-") == Some(choice.as_str())
    });
    let ruler = ["slot-", "sub-"]
        .iter()
        .any(|prefix| id.strip_prefix(prefix).is_some_and(|rest| !rest.is_empty()));
    if derived_choice || ruler || id.strip_prefix("owner-").is_some_and(digits) {
        return Some("is shaped like an id the console derives for a choice, slot or owner");
    }
    None
}

/// The range a whole number of `attr` must lie in, when `value` is outside it.
pub(in crate::console::render) fn range_fault(attr: &Attr, value: &str) -> Option<String> {
    let n: i64 = value.parse().ok()?;
    match (attr.min, attr.max) {
        (Some(low), Some(high)) if n < low || n > high => Some(format!("from {low} to {high}")),
        (Some(low), _) if n < low => Some(format!("{low} or more")),
        (_, Some(high)) if n > high => Some(format!("{high} or less")),
        _ => None,
    }
}

/// The attribute a body line `<Name>: <value>` sets, lower-cased.
pub(in crate::console::render) fn body_line(line: &str) -> Option<String> {
    let (name, value) = line.split_once(':')?;
    let mut chars = name.chars();
    let named = chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    (named && (value.is_empty() || value.starts_with(' '))).then(|| name.to_ascii_lowercase())
}

/// A repo-relative path: no root, no `..`, no blank, control or `\`.
fn repo_path(path: &str) -> bool {
    !path.starts_with('/')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && !path
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
}

fn url_ok(value: &str) -> bool {
    let scheme = value.split_once(':').filter(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if let Some((scheme, rest)) = scheme {
        return scheme.eq_ignore_ascii_case("https")
            && rest
                .strip_prefix("//")
                .is_some_and(|host| host.starts_with(|c: char| c.is_ascii_alphanumeric()))
            && !value.chars().any(|c| c.is_control() || c.is_whitespace());
    }
    let (path, anchor) = value.split_once('#').unwrap_or((value, "x"));
    repo_path(path) && !anchor.is_empty()
}

fn of_ok(value: &str) -> bool {
    match value.split_once('#') {
        None => repo_path(value),
        Some((path, anchor)) => {
            repo_path(path)
                && anchor.strip_prefix("pipe-").is_some_and(|id| {
                    !id.is_empty()
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                })
        }
    }
}

/// `commit-format` findings of a review record's `- Base:` and `- Head:`
/// lines: 7 to 40 hex digits, checked by shape only (no git call). A record is
/// a review when `## Black-box review` stands in its first 40 lines (C-3463).
pub(in crate::console::render) fn review_header(source: &str) -> Vec<Finding> {
    let head: Vec<&str> = source.lines().take(40).collect();
    if !head
        .iter()
        .any(|line| line.trim_end() == "## Black-box review")
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (index, line) in head.iter().enumerate() {
        let Some((field, value)) = ["Base", "Head"].into_iter().find_map(|field| {
            let rest = line.strip_prefix("- ")?.strip_prefix(field)?;
            Some((field, rest.strip_prefix(':')?))
        }) else {
            continue;
        };
        let value = value.trim().trim_matches('`');
        if !hex_commit(value) {
            let message = format!(
                "`{field}` of the review header must be 7 to 40 hex digits, not `{value}`."
            );
            let at = u32::try_from(index + 1).unwrap_or(u32::MAX);
            out.push(COMMIT_FORMAT.finding(at, "review-header", message));
        }
    }
    out
}

fn hex_commit(value: &str) -> bool {
    (7..=40).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The rule a string value breaks and the sentence for it, by attribute name.
/// `directive` tells `of` apart: only `relations` has it.
pub(in crate::console::render) fn value_fault(
    directive: &str,
    attr: &str,
    value: &str,
) -> Option<(Rule, String)> {
    let (rule, need): (Rule, &str) = match attr {
        "kinds" if !value.split(',').map(str::trim).all(|k| KINDS.contains(&k)) => (
            KINDS_VALUE,
            "a comma list of plan, adr, discussion, research, goal, spec, review",
        ),
        "of" if directive == "relations" && !of_ok(value) => (
            RELATIONS_OF,
            "a record path, `pipe-<id>`, a record path with `#pipe-<id>` or a step",
        ),
        "ref" | "run" if !url_ok(value) => (
            URL_SCHEME,
            "a repo-relative path with an optional `#anchor`, or an `https:` URL",
        ),
        "at" if !hex_commit(value) => (COMMIT_FORMAT, "7 to 40 hex digits"),
        "test"
            if value.chars().count() > 200
                || !value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.:/ -".contains(c)) =>
        {
            (
                TEST_VALUE,
                "at most 200 characters of letters, digits and `_.:/ -`",
            )
        }
        _ => return None,
    };
    Some((
        rule,
        format!("`{attr}` of `{directive}` must be {need}, not `{value}`."),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices() -> BTreeSet<String> {
        BTreeSet::from(["pick".to_owned()])
    }

    #[test]
    fn reserved_ids_follow_the_record() {
        let reserved = [
            "hx-chrome",
            "decisions",
            "slots",
            "outcome",
            "ledger",
            "record-top",
            "record-header",
            "review-header",
            "review-sentence",
            "review-grid",
            "review-files",
            "comments",
            "cm-pos",
            "x-l3",
            "fig-n12",
            "code-4",
            "pick-2",
            "cmp-pick",
            "slot-context",
            "sub-a",
            "owner-7",
        ];
        for id in reserved {
            assert!(reserved_fault(id, &choices()).is_some(), "{id}");
        }
        let free = [
            "pick",
            "pick-a",
            "cmp-other",
            "slot-",
            "owner-x",
            "code-x",
            "line-x",
            "fig-l",
            "nl3",
            "decision",
            "slot",
            "other-2",
        ];
        for id in free {
            assert_eq!(reserved_fault(id, &choices()), None, "{id}");
        }
    }

    #[test]
    fn body_lines_name_their_attribute() {
        assert_eq!(body_line("Test: cargo test").as_deref(), Some("test"));
        assert_eq!(body_line("Cmd:").as_deref(), Some("cmd"));
        for no in ["test: x", "Test:x", "Two words: x", "plain", "Ref : x"] {
            assert_eq!(body_line(no), None, "{no}");
        }
    }

    #[test]
    fn value_rules_accept_and_refuse() {
        let ok = [
            ("relations", "kinds", "plan, adr"),
            ("records", "kinds", "review"),
            ("relations", "of", "pipe-p1"),
            ("relations", "of", "T10P1.5"),
            ("relations", "of", ".agents/plans/p.md#pipe-p1"),
            ("interface-change", "ref", "docs/a.md#anchor"),
            ("evidence", "run", "https://ci.example/run/1"),
            ("evidence", "at", "0b9cca7"),
            ("evidence", "test", "tests::a_b: c/d-e.f"),
        ];
        for (d, a, v) in ok {
            assert_eq!(value_fault(d, a, v), None, "{a}={v}");
        }
        let bad = [
            ("relations", "kinds", "plan,wiki", KINDS_VALUE),
            ("relations", "of", "/etc/passwd", RELATIONS_OF),
            ("relations", "of", "a.md#frag", RELATIONS_OF),
            ("relations", "of", "../a.md", RELATIONS_OF),
            ("evidence", "ref", "javascript:alert(1)", URL_SCHEME),
            ("evidence", "run", "http://ci.example/", URL_SCHEME),
            ("evidence", "run", "../up.md", URL_SCHEME),
            ("evidence", "at", "abc12", COMMIT_FORMAT),
            ("evidence", "at", "xyz1234", COMMIT_FORMAT),
            ("evidence", "test", "bad;value", TEST_VALUE),
        ];
        for (d, a, v, rule) in bad {
            assert_eq!(value_fault(d, a, v).map(|(r, _)| r), Some(rule), "{a}={v}");
        }
        let long = "a".repeat(201);
        assert!(value_fault("evidence", "test", &long).is_some());
        assert!(value_fault("evidence", "at", &"a".repeat(41)).is_some());
    }
}
