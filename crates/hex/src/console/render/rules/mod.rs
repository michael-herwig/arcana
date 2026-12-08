//! The lint rules, one file per owner, and the registry of every rule's slug,
//! class and severity.
//!
//! `colon-in-opener` is not registered: it exists only while a `:` in a
//! container opener fails to parse, and the P-10 re-run on comrak 1.3.0
//! passes every colon case.

pub(super) mod blocks;
pub(super) mod choice;
pub(super) mod code;
pub(super) mod derived;
pub(super) mod diagram;
pub(super) mod grammar;
pub(super) mod hygiene;
pub(super) mod review;
pub(super) mod slots;

use super::super::model::{Finding, FindingClass, Severity};
use grammar::{
    ATTR_RANGE, BODY_LINE_DUP, COMMIT_FORMAT, KINDS_VALUE, NESTING_DEPTH, PLACEMENT, RELATIONS_OF,
    RESERVED_ID, TEST_VALUE, URL_SCHEME,
};

/// How a rule counts its findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Error,
    Warning,
    /// An error on a directive and a warning on a derived table.
    Derived,
    /// An error or a warning by the record's date.
    Dated,
    /// An error or a warning by the finding: a cap is an error, a soft limit
    /// a warning. The rule sets the severity of each finding it makes.
    PerFinding,
}

impl Level {
    /// The severity of a finding on an authored directive.
    pub(super) fn on_directive(self) -> Severity {
        match self {
            Self::Warning => Severity::Warning,
            Self::Error | Self::Derived | Self::Dated | Self::PerFinding => Severity::Error,
        }
    }
}

/// One lint rule: the slug a finding carries, the one existing class it
/// reports under, and how it counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rule {
    pub(super) slug: &'static str,
    pub(super) class: FindingClass,
    pub(super) level: Level,
}

impl Rule {
    pub(super) const fn new(slug: &'static str, class: FindingClass, level: Level) -> Self {
        Self { slug, class, level }
    }

    /// A finding of this rule on `directive` at `line`.
    pub(super) fn finding(&self, line: u32, directive: &str, message: String) -> Finding {
        debug_assert!(RULES.contains(self), "{} is not registered", self.slug);
        Finding {
            rule: Some(self.slug.to_owned()),
            severity: self.level.on_directive(),
            ..Finding::new(line, directive, self.class, message)
        }
    }
}

use FindingClass::{BadType as B, Misplaced as P, MissingAttribute as M, UnknownAttribute as U};
use Level::{Dated as D8, Derived as D, Error as E, Warning as W};

const fn rule(slug: &'static str, class: FindingClass, level: Level) -> Rule {
    Rule::new(slug, class, level)
}

/// Every rule of the record's table but `colon-in-opener`, in table order.
pub(super) const RULES: [Rule; 72] = [
    BODY_LINE_DUP,
    NESTING_DEPTH,
    PLACEMENT,
    RESERVED_ID,
    ATTR_RANGE,
    KINDS_VALUE,
    RELATIONS_OF,
    URL_SCHEME,
    COMMIT_FORMAT,
    TEST_VALUE,
    rule("fence-attr-unknown", U, E),
    rule("fence-attr-value", B, E),
    rule("hl-range", B, E),
    rule("line-note-range", P, E),
    rule("tree-indent", P, E),
    rule("preview-no-language", M, E),
    rule("preview-too-long", P, E),
    rule("preview-too-large", P, E),
    rule("previews-per-option", P, E),
    rule("option-count", P, E),
    rule("recommended-count", B, E),
    rule("reserved-value", B, E),
    rule("choice-against", B, E),
    rule("tabs-children", P, E),
    rule("formats-body", P, E),
    rule("formats-show", B, E),
    rule("formats-default", B, E),
    rule("formats-limits", P, E),
    rule("formats-parse", P, E),
    rule("diff-languages", B, E),
    rule("matrix-for", B, E),
    rule("matrix-columns", B, E),
    rule("matrix-score", B, D),
    rule("matrix-weights", P, D),
    rule("matrix-total", P, D),
    rule("example-executed-fields", M, E),
    rule("example-pseudo-fields", B, E),
    rule("example-ev", B, E),
    rule("evidence-source-fields", M, E),
    rule("evidence-result", B, E),
    rule("evidence-covers", B, E),
    rule("evidence-count", P, E),
    rule("option-ref", B, E),
    rule("test-not-found", B, E),
    rule("not-verified-count", P, E),
    rule("not-verified-empty", P, E),
    rule("preview-short", P, W),
    rule("preview-long", P, W),
    rule("preview-wide", P, W),
    rule("summary-long", P, W),
    rule("choice-no-legend", M, W),
    rule("unknown-language", B, W),
    rule("surface-unknown", B, W),
    rule("weight-table-outside", P, W),
    rule("matrix-outcome", P, W),
    rule("derived-unparsed", P, W),
    rule("relation-link", P, W),
    rule("research-feeds", M, W),
    rule("no-executed-example", P, W),
    rule("slot-missing", M, D8),
    rule("slot-empty", M, D8),
    rule("slot-order", P, W),
    rule("slot-long", P, W),
    rule("slot-short", P, W),
    rule("option-effect-missing", M, W),
    diagram::GATE,
    diagram::PARSE,
    diagram::SEMANTIC,
    diagram::NO_ALT,
    diagram::SIZE,
    diagram::LINK,
    diagram::UNSUPPORTED_TYPE,
];

/// The step that still owes each registered rule that has no firing fixture:
/// the allowlist of the every-rule-fires test. A rule leaves it with its
/// owner's fixture.
#[cfg(test)]
pub(super) const PENDING: &[(&str, &str)] = &[];

/// Rules that read the repository (git, `surfaces.toml`), so only `hex lint`
/// fires them: their fixture sits in `common/rules/`, and
/// `console_t10_review.rs` runs it against a scratch repository.
#[cfg(test)]
pub(super) const ENV_ONLY: &[&str] = &["test-not-found", "surface-unknown"];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_registry_holds_each_slug_once_and_the_allowlist_names_only_its_rules() {
        let slugs: BTreeSet<_> = RULES.iter().map(|r| r.slug).collect();
        assert_eq!(slugs.len(), RULES.len());
        for (slug, owner) in PENDING {
            assert!(slugs.contains(slug), "{slug} is not registered");
            assert!(owner.starts_with("T10P"), "{slug}: {owner}");
        }
        for slug in ENV_ONLY {
            assert!(slugs.contains(slug), "{slug} is not registered");
        }
        let pending: BTreeSet<_> = PENDING.iter().map(|(slug, _)| *slug).collect();
        assert_eq!(pending.len(), PENDING.len());
        let live: Vec<_> = slugs.difference(&pending).copied().collect();
        // Each live slug needs a firing fixture: `every_rule_has_a_firing_fixture`.
        assert!(live.len() >= 10, "{live:?}");
        assert!(!slugs.contains("colon-in-opener"));
        assert!(slugs.iter().all(|s| s.len() <= 64));
        assert_eq!(
            slugs.iter().filter(|s| s.starts_with("diagram-")).count(),
            7
        );
        assert!(!slugs.contains("diagram-render"));
    }

    #[test]
    fn severities_follow_the_table() {
        let level = |slug: &str| RULES.iter().find(|r| r.slug == slug).map(|r| r.level);
        assert_eq!(level("matrix-score"), Some(Level::Derived));
        assert_eq!(level("slot-empty"), Some(Level::Dated));
        assert_eq!(level("slot-order"), Some(Level::Warning));
        assert_eq!(level("nesting-depth"), Some(Level::Error));
        assert_eq!(level("diagram-parse"), Some(Level::Warning));
        assert_eq!(level("diagram-size"), Some(Level::PerFinding));
        assert_eq!(Level::Derived.on_directive(), Severity::Error);
        assert_eq!(Level::Warning.on_directive(), Severity::Warning);
    }
}
