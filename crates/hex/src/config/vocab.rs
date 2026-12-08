//! The config vocabulary v1 to v7: the key sets, tier and skill names, caps,
//! and the version header, as `config.py` declares them. `resolve` and `check`
//! read every list here, so a key added in a later vocabulary changes one place.

use std::sync::LazyLock;

use regex::Regex;

use super::int::Int;
use crate::py::re;

/// The vocabulary this reader understands (`# hex config, vocabulary vN`).
pub(crate) const READER_VERSION: u32 = 7;

/// The v7 key: repository globs the door classifier adds to its default rules.
pub(crate) const DOORS_KEY: &str = "one-way-doors";

/// The top-level keys the unknown-key message lists. `DOORS_KEY` stays out so
/// that message is byte-identical to the Python reader's.
pub(crate) const TOP_KEYS: [&str; 8] = [
    "models",
    "adversary",
    "finder",
    "limits",
    "perspectives",
    "research-axes",
    "tiers",
    "workflows",
];
pub(crate) const TIERS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub(crate) const SKILLS: [&str; 3] = ["hex-plan", "hex-review", "hex-architect"];
pub(crate) const CLASSES: [&str; 4] = ["light", "standard", "standard-high", "deep"];

pub(crate) const MODELS_KEYS: [&str; 5] =
    ["light", "standard", "standard-high", "deep", "overrides"];
pub(crate) const FINDER_KEYS: [&str; 3] = ["skill", "high", "xhigh"];
pub(crate) const LIMITS_KEYS: [&str; 4] = [
    "max-workers",
    "loop-rounds",
    "artifact-loop-rounds",
    "adversary-timeout",
];
pub(crate) const PERSPECTIVES_KEYS: [&str; 3] = ["always", "never", "security-sensitive-paths"];
/// The keys of one entry of `perspectives.always`.
pub(crate) const RULE_KEYS: [&str; 4] = ["role", "when", "skills", "phase"];
/// The keys of one `tiers.<skill>.<tier>` entry.
pub(crate) const TIER_KEYS: [&str; 3] = ["inherits", "counts", "overlays"];

/// The nested keys of a top-level map, `None` for a key without a fixed set.
#[must_use]
pub(crate) fn schema(top: &str) -> Option<&'static [&'static str]> {
    match top {
        "models" => Some(&MODELS_KEYS),
        "finder" => Some(&FINDER_KEYS),
        "limits" => Some(&LIMITS_KEYS),
        "perspectives" => Some(&PERSPECTIVES_KEYS),
        _ => None,
    }
}

/// `limits.loop-rounds` ceiling: the loop contract's two fix rounds.
pub(crate) const LOOP_CAP: i64 = 2;
/// `limits.adversary-timeout` ceiling, in minutes.
pub(crate) const TIMEOUT_CAP: i64 = 5;
/// Longest `finder.high` or `finder.xhigh` argument string.
pub(crate) const FINDER_ARG_MAX: usize = 200;

/// The role index used when `workers.md` is unreadable.
pub(crate) const FALLBACK_ROLES: [&str; 9] = [
    "explorer",
    "architecture-explorer",
    "researcher",
    "builder",
    "tester",
    "reviewer",
    "doc-reviewer",
    "architect",
    "simulator",
];

/// The empty-cell marker of a workflow table: an em dash.
pub(crate) const NONE_CELL: &str = "\u{2014}";

/// Where a vocabulary v<=3 block's tier segment reads one step up: low to medium, medium to high, high to xhigh.
#[must_use]
pub(crate) fn shifted_tier(tier: &str) -> Option<&'static str> {
    match tier {
        "low" => Some("medium"),
        "medium" => Some("high"),
        "high" => Some("xhigh"),
        _ => None,
    }
}

/// The retired `models.*` names a v<=4 block still writes, and the key each now reads as.
#[must_use]
pub(crate) fn renamed_model(old: &str) -> Option<&'static str> {
    match old {
        "fast-balanced" => Some("standard"),
        "deep-reasoning" => Some("deep"),
        _ => None,
    }
}

/// Phases a fork of this skill must not carry (normalised ids).
#[must_use]
pub(crate) fn forbidden_phases(skill: &str) -> &'static [&'static str] {
    match skill {
        "hex-architect" => &["decompose"],
        _ => &[],
    }
}

/// The effort a class spawns at when `models.md` names none.
#[must_use]
pub(crate) fn default_effort(class: &str) -> Option<&'static str> {
    match class {
        "light" => Some("low"),
        "standard" => Some("medium"),
        "standard-high" | "deep" => Some("high"),
        _ => None,
    }
}

/// Where a resolved value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Default,
    Block,
    Clamped,
    Legacy,
}

impl Source {
    /// The word `config resolve` prints and the JSON carries.
    #[must_use]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Block => "block",
            Self::Clamped => "clamped",
            Self::Legacy => "legacy",
        }
    }
}

static VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"#\s*hex config,?\s+vocabulary\s+v(\d+)"));

/// The vocabulary a block says it was written in: the first `# hex config,
/// vocabulary vN` anywhere in its text, a quoted value included.
#[must_use]
pub(crate) fn written_version(block_text: &str) -> Option<Int> {
    VERSION_RE
        .captures(block_text)
        .and_then(|caps| caps.get(1))
        .and_then(|digits| Int::parse(digits.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_header_reads_like_python_search() {
        for (text, want) in [
            ("# hex config, vocabulary v4\na: 1", Some("4")),
            ("#hex config   vocabulary\tv12", Some("12")),
            ("a: '# hex config, vocabulary v3'", Some("3")),
            ("# hex config,\nvocabulary v5", Some("5")),
            ("# hex config, vocabulary v\u{662}", Some("2")),
            (
                "# hex config, vocabulary v99999999999999999999999",
                Some("99999999999999999999999"),
            ),
            (
                "# hex config, vocabulary v1\n# hex config, vocabulary v2",
                Some("1"),
            ),
            ("# hex config vocabulary 4", None),
            ("hex config, vocabulary v4", None),
            ("# Hex config, vocabulary v4", None),
        ] {
            assert_eq!(
                written_version(text).map(|n| n.to_string()).as_deref(),
                want,
                "{text:?}"
            );
        }
    }

    #[test]
    fn schema_and_tables_match_the_python_constants() {
        assert_eq!(schema("limits"), Some(&LIMITS_KEYS[..]));
        assert_eq!(schema("tiers"), None);
        assert_eq!(shifted_tier("high"), Some("xhigh"));
        assert_eq!(shifted_tier("xhigh"), None);
        assert_eq!(renamed_model("fast-balanced"), Some("standard"));
        assert_eq!(forbidden_phases("hex-architect"), ["decompose"]);
        assert_eq!(forbidden_phases("hex-plan").len(), 0);
        for class in CLASSES {
            assert!(default_effort(class).is_some(), "{class}");
        }
        assert_eq!(Source::Clamped.as_str(), "clamped");
        assert_eq!(READER_VERSION, 7);
    }
}
