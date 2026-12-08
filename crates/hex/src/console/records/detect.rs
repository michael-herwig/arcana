//! Type detection: the path's home against the content's signature.

use std::sync::LazyLock;

use regex::Regex;

use super::Detected;
use crate::console::model::RecordType;
use crate::py::endswith;
use crate::state::homes::Homes;

static SPEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^#{1,6}\s+(?:C|S)-[0-9]+\b").unwrap_or_else(|e| panic!("static regex: {e}"))
});
static STATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:[-*]\s+)?\**State:").unwrap_or_else(|e| panic!("static regex: {e}"))
});
static BULLET_STATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*[-*]\s+State:").unwrap_or_else(|e| panic!("static regex: {e}"))
});

/// Signature precedence when several match; the path's own type wins first.
const ORDER: [RecordType; 7] = [
    RecordType::Plan,
    RecordType::Adr,
    RecordType::Discussion,
    RecordType::Goal,
    RecordType::Research,
    RecordType::Spec,
    RecordType::Review,
];

/// The type whose home holds `rel` and whose file pattern it fits.
fn home_type(homes: &Homes, rel: &str) -> Option<RecordType> {
    let under = |home: &str| {
        let home = home.trim_end_matches('/');
        home == "."
            || rel
                .strip_prefix(home)
                .is_some_and(|rest| rest.starts_with('/'))
    };
    let name = rel.rsplit('/').next().unwrap_or(rel);
    [
        (RecordType::Plan, &homes.plans.path),
        (RecordType::Adr, &homes.adrs.path),
        (RecordType::Discussion, &homes.discussions.path),
        (RecordType::Goal, &homes.goals.path),
        (RecordType::Research, &homes.research.path),
        (RecordType::Spec, &homes.specs.path),
        (RecordType::Review, &homes.reviews.path),
    ]
    .into_iter()
    .find(|(kind, home)| {
        under(home)
            && match kind {
                RecordType::Adr => name.starts_with("adr_"),
                RecordType::Review => name.starts_with("review_") && endswith(name, ".md"),
                _ => true,
            }
    })
    .map(|(kind, _)| kind)
}

/// Lines outside fenced code, with their 0-based line numbers.
fn prose(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut fenced = false;
    source.lines().enumerate().filter(move |(_, line)| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            return false;
        }
        !fenced
    })
}

/// True when `needle` is a line under the `## Metadata` section.
fn under_metadata(source: &str, needle: &str) -> bool {
    let mut inside = false;
    for (_, line) in prose(source) {
        if let Some(heading) = line.strip_prefix("## ") {
            inside = heading.trim() == "Metadata";
        } else if inside && line.trim_start().starts_with(needle) {
            return true;
        }
    }
    false
}

fn has_signature(kind: RecordType, source: &str) -> bool {
    match kind {
        RecordType::Plan => {
            let mut status = false;
            prose(source)
                .take_while(|(at, _)| *at < 40)
                .any(|(_, line)| {
                    status |= line.trim() == "## Status";
                    status && BULLET_STATE_RE.is_match(line)
                })
        }
        RecordType::Adr => under_metadata(source, "**Status:**"),
        RecordType::Research => under_metadata(source, "**Expires:**"),
        RecordType::Discussion => {
            let mut head = false;
            prose(source)
                .take_while(|(at, _)| *at < 15)
                .any(|(_, line)| {
                    head |= line.starts_with("# Discussion:");
                    head && STATE_RE.is_match(line)
                })
        }
        RecordType::Goal => prose(source).any(|(_, line)| line.trim() == "## Definition of done"),
        RecordType::Spec => prose(source).any(|(_, line)| SPEC_RE.is_match(line)),
        RecordType::Review => review_header(source),
        RecordType::Generic => false,
    }
}

/// `## Black-box review` with a `- Base:` and a `- Head:` line in the first 40
/// lines, each value 7 to 40 hex digits; no git call, the commits are
/// verified later.
fn review_header(source: &str) -> bool {
    let (mut heading, mut base, mut head) = (false, false, false);
    for (_, line) in prose(source).take_while(|(at, _)| *at < 40) {
        heading |= line.trim() == "## Black-box review";
        if let Some(value) = line.strip_prefix("- Base:") {
            base |= commit_format(value);
        } else if let Some(value) = line.strip_prefix("- Head:") {
            head |= commit_format(value);
        }
    }
    heading && base && head
}

/// The first word of `value`, backticks removed, is 7 to 40 hex digits.
fn commit_format(value: &str) -> bool {
    let word = value
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('`');
    (7..=40).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The type of `rel` with text `source`.
pub(super) fn detect(homes: &Homes, rel: &str, source: &str) -> Detected {
    let home = home_type(homes, rel);
    let matched = |kind: RecordType| has_signature(kind, source);
    if let Some(kind) = home.filter(|kind| matched(*kind)) {
        return Detected {
            record_type: kind,
            unexpected_location: false,
            untyped: false,
        };
    }
    match ORDER.into_iter().find(|kind| matched(*kind)) {
        Some(kind) => Detected {
            record_type: kind,
            unexpected_location: home.is_some(),
            untyped: false,
        },
        None => Detected {
            record_type: RecordType::Generic,
            unexpected_location: false,
            untyped: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::homes::homes;

    fn kind(rel: &str, source: &str) -> Detected {
        detect(&homes(None), rel, source)
    }

    #[test]
    fn a_fenced_signature_does_not_count() {
        let text = "# Notes\n\n```\n## Definition of done\n```\n";
        assert!(kind(".agents/goals/g.md", text).untyped);
    }

    #[test]
    fn a_signature_outside_every_home_types_without_the_pill() {
        let got = kind("docs/p.md", "# Plan\n\n## Status\n\n- State: planning\n");
        assert_eq!(
            (got.record_type, got.unexpected_location),
            (RecordType::Plan, false)
        );
    }

    #[test]
    fn an_adr_home_file_needs_the_adr_prefix() {
        let text = "# A\n\n## Metadata\n\n**Status:** Proposed\n";
        assert!(!kind(".agents/adrs/adr_1_x.md", text).unexpected_location);
        assert_eq!(
            kind(".agents/adrs/readme.md", text).record_type,
            RecordType::Adr
        );
    }

    const REVIEW: &str =
        "# Review: x\n\n## Black-box review\n\n- Base: `0641ad8`\n- Head: `981bc91`\n";

    #[test]
    fn a_review_record_types_in_its_home_and_elsewhere() {
        let got = kind(".agents/reviews/review_feat-x-1a2b3c4d.md", REVIEW);
        assert_eq!(
            (got.record_type, got.unexpected_location, got.untyped),
            (RecordType::Review, false, false)
        );
        let moved = kind("docs/r.md", REVIEW);
        assert_eq!(moved.record_type, RecordType::Review);
        assert!(!moved.unexpected_location);
        let wrong_name = kind(".agents/reviews/notes.md", REVIEW);
        assert_eq!(
            (wrong_name.record_type, wrong_name.unexpected_location),
            (RecordType::Review, false)
        );
        let other_home = kind(".agents/plans/review_x.md", REVIEW);
        assert_eq!(
            (other_home.record_type, other_home.unexpected_location),
            (RecordType::Review, true)
        );
    }

    #[test]
    fn a_review_header_needs_both_commits_in_commit_format_within_40_lines() {
        let path = ".agents/reviews/review_a-00000000.md";
        for text in [
            "## Black-box review\n\n- Base: `0641ad8`\n",
            "## Black-box review\n\n- Base: `0641ad8`\n- Head: `zzzzzzz`\n",
            "## Black-box review\n\n- Base: `0641ad8`\n- Head: `abc12`\n",
            "- Base: `0641ad8`\n- Head: `981bc91`\n",
        ] {
            assert!(kind(path, text).untyped, "{text}");
        }
        let late = format!(
            "## Black-box review\n{}- Base: `0641ad8`\n- Head: `981bc91`\n",
            "\n".repeat(40)
        );
        assert!(kind(path, &late).untyped);
        let bare = "## Black-box review\n\n- Base: 0641ad8\n- Head: 981bc91 (tip)\n";
        assert_eq!(kind(path, bare).record_type, RecordType::Review);
    }
}
