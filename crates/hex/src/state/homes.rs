//! State: home resolution with sources and line numbers.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::memory::{Pointer, pointers};
use crate::py::{endswith, py_split, py_strip, re};

/// The homes every project has, with their shipped defaults.
const DEFAULTS: [(&str, &str); 9] = [
    ("plans", ".agents/plans"),
    ("adrs", ".agents/adrs"),
    ("research", ".agents/research"),
    ("discussions", ".agents/discussions"),
    ("goals", ".agents/goals"),
    ("worktrees", ".agents/worktrees"),
    ("retro", ".agents/retro"),
    ("specs", ".agents/specs"),
    ("reviews", ".agents/reviews"),
];

const FORGES: [&str; 3] = ["github", "gitlab", "none"];

/// "plans `x/`", "decisions in `x/`": the label word right before the path, so the
/// "ADR" inside a quoted section name such as "Spec / plan / ADR conventions" never matches.
static CONVENTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(plans?|adrs?|decisions|research)(?:[\s\x1c-\x1f]+(?:in|at|under))?[\s\x1c-\x1f]*:?[\s\x1c-\x1f]*`([^`]+)`",
    )
});
/// A backtick-quoted span; the capture is its text.
pub(crate) static TICK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"`([^`]+)`"));
static QUOTED_RE: LazyLock<Regex> = LazyLock::new(|| re(r#""[^"]*""#));

/// Where a home came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Source {
    /// A `hex.md` Pointers row.
    Pointer,
    /// The shipped default.
    Default,
}

/// A resolved artifact home or pointer path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Home {
    /// Project-relative POSIX path, no trailing slash.
    pub(crate) path: String,
    /// Pointer or default.
    pub(crate) source: Source,
    /// 1-based `hex.md` line of a pointer source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) line: Option<usize>,
}

/// The `Forge:` pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Forge {
    /// Lower-cased first word.
    pub(crate) value: String,
    /// The second word, when present.
    pub(crate) host: Option<String>,
    /// 1-based `hex.md` line.
    pub(crate) line: usize,
    /// True for `github`, `gitlab` or `none`.
    pub(crate) valid: bool,
}

/// A pointer value kept with its line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Valued {
    /// The value text.
    pub(crate) value: String,
    /// 1-based `hex.md` line.
    pub(crate) line: usize,
}

/// A pointer path that was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Rejected {
    /// The home name.
    pub(crate) home: String,
    /// The path as written.
    pub(crate) value: String,
    /// 1-based `hex.md` line.
    pub(crate) line: usize,
    /// Why the default stands.
    pub(crate) reason: &'static str,
}

/// Every home and setting `hex.md` can name; field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Homes {
    /// Plans home.
    pub(crate) plans: Home,
    /// ADRs home.
    pub(crate) adrs: Home,
    /// Research home.
    pub(crate) research: Home,
    /// Discussions home.
    pub(crate) discussions: Home,
    /// Goals home.
    pub(crate) goals: Home,
    /// Agent worktrees home.
    pub(crate) worktrees: Home,
    /// Retro home.
    pub(crate) retro: Home,
    /// Specs home.
    pub(crate) specs: Home,
    /// Review records home.
    pub(crate) reviews: Home,
    /// The constitution file.
    pub(crate) constitution: Option<Home>,
    /// The forge.
    pub(crate) forge: Option<Forge>,
    /// The full-suite command.
    pub(crate) full_suite: Option<Valued>,
    /// Every `Federation:` bullet.
    pub(crate) federation: Vec<Valued>,
    /// The `Federation lead:` bullet.
    pub(crate) federation_lead: Option<Valued>,
    /// Refused pointer paths.
    pub(crate) rejected: Vec<Rejected>,
}

impl Homes {
    fn defaults() -> Self {
        let home = |name: &str| Home {
            path: DEFAULTS
                .iter()
                .find(|(key, _)| *key == name)
                .map_or_else(String::new, |(_, path)| (*path).to_owned()),
            source: Source::Default,
            line: None,
        };
        Self {
            plans: home("plans"),
            adrs: home("adrs"),
            research: home("research"),
            discussions: home("discussions"),
            goals: home("goals"),
            worktrees: home("worktrees"),
            retro: home("retro"),
            specs: home("specs"),
            reviews: home("reviews"),
            constitution: None,
            forge: None,
            full_suite: None,
            federation: Vec::new(),
            federation_lead: None,
            rejected: Vec::new(),
        }
    }

    fn slot(&mut self, name: &str) -> Option<&mut Home> {
        Some(match name {
            "plans" => &mut self.plans,
            "adrs" => &mut self.adrs,
            "research" => &mut self.research,
            "discussions" => &mut self.discussions,
            "goals" => &mut self.goals,
            "worktrees" => &mut self.worktrees,
            "retro" => &mut self.retro,
            "specs" => &mut self.specs,
            "reviews" => &mut self.reviews,
            _ => return None,
        })
    }

    fn take(&mut self, name: &str, path: &str, line: usize) {
        if inside(path) {
            if let Some(slot) = self.slot(name) {
                *slot = Home {
                    path: norm(path),
                    source: Source::Pointer,
                    line: Some(line),
                };
            }
        } else {
            self.rejected.push(Rejected {
                home: name.to_owned(),
                value: path.to_owned(),
                line,
                reason: "absolute or outside the project; the default stands",
            });
        }
    }

    /// The path of the named home under `root`; `None` for a non-home name.
    #[must_use]
    pub(crate) fn path(&self, root: &Path, name: &str) -> Option<PathBuf> {
        let home = match name {
            "plans" => &self.plans,
            "adrs" => &self.adrs,
            "research" => &self.research,
            "discussions" => &self.discussions,
            "goals" => &self.goals,
            "worktrees" => &self.worktrees,
            "retro" => &self.retro,
            "specs" => &self.specs,
            "reviews" => &self.reviews,
            _ => return None,
        };
        Some(root.join(&home.path))
    }
}

/// Pointer label (lower case, `*` stripped) to home name.
fn label_home(key: &str) -> Option<&'static str> {
    Some(match key {
        "plans" | "plans home" | "plan home" => "plans",
        "adrs" | "adr home" | "decisions" => "adrs",
        "research" | "research home" => "research",
        "discussions" | "discussions home" => "discussions",
        "goals" | "goals home" => "goals",
        "worktrees" => "worktrees",
        "retro" | "retro home" => "retro",
        "spec home" | "specs" => "specs",
        "reviews" | "reviews home" => "reviews",
        _ => return None,
    })
}

fn convention_home(word: &str) -> Option<&'static str> {
    Some(match word {
        "plan" | "plans" => "plans",
        "adr" | "adrs" | "decisions" => "adrs",
        "research" => "research",
        _ => return None,
    })
}

/// The first backticked token that looks like a path. With `dir`, the directory it names:
/// `a/<slug>.md` gives `a/`, and a bare file name counts only when no path stands in the row.
/// A later path never wins: a row may mention another home after its own.
pub(crate) fn first_path(value: &str, dir: bool) -> Option<String> {
    let tokens: Vec<&str> = TICK_RE
        .captures_iter(value)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str()))
        .filter(|token| token.contains('/') || endswith(token, ".md"))
        .collect();
    let path = tokens.iter().find(|token| dir && token.contains('/'));
    let token = path.or_else(|| tokens.first())?;
    let file = token
        .find('<')
        .or_else(|| endswith(token, ".md").then_some(token.len()));
    let parent = file
        .filter(|_| dir)
        .and_then(|end| token.get(..end)?.rsplit_once('/'));
    Some(parent.map_or_else(|| (*token).to_owned(), |(parent, _)| format!("{parent}/")))
}

/// A home must be a relative path that stays inside the project.
fn inside(path: &str) -> bool {
    !path.is_empty() && !path.starts_with(['/', '\\']) && !path.split('/').any(|part| part == "..")
}

fn norm(path: &str) -> String {
    let trimmed = py_strip(path).trim_end_matches('/');
    if trimmed.is_empty() { "." } else { trimmed }.to_owned()
}

/// Resolves the artifact homes: a Pointers row wins, else the shipped default.
#[must_use]
pub(crate) fn homes(memory_path: Option<&Path>) -> Homes {
    let mut res = Homes::defaults();
    for pointer in pointers(memory_path) {
        apply(&mut res, &pointer);
    }
    res
}

fn apply(res: &mut Homes, pointer: &Pointer) {
    let (key, value, line) = (pointer.key.as_str(), pointer.value.as_str(), pointer.line);
    if let Some(name) = label_home(key) {
        if let Some(path) = first_path(value, true) {
            res.take(name, &path, line);
        }
    } else if key.contains("convention") {
        let unquoted = QUOTED_RE.replace_all(value, " ");
        for caps in CONVENTION_RE.captures_iter(&unquoted) {
            let word = caps.get(1).map_or("", |m| m.as_str()).to_lowercase();
            let Some(name) = convention_home(&word) else {
                continue;
            };
            if res
                .slot(name)
                .is_some_and(|home| home.source == Source::Default)
            {
                res.take(name, caps.get(2).map_or("", |m| m.as_str()), line);
            }
        }
    } else if key == "constitution" {
        if let Some(path) = first_path(value, false) {
            res.constitution = Some(Home {
                path,
                source: Source::Pointer,
                line: Some(line),
            });
        }
    } else if key == "forge" {
        let plain = TICK_RE.replace_all(value, "$1");
        let words: Vec<&str> = py_split(&plain)
            .map(|word| word.trim_matches(['.', ',', ';', ':', '(', ')']))
            .filter(|word| !word.is_empty())
            .collect();
        if let Some(first) = words.first() {
            let first = first.to_lowercase();
            res.forge = Some(Forge {
                valid: FORGES.contains(&first.as_str()),
                value: first,
                host: words.get(1).map(|host| (*host).to_owned()),
                line,
            });
        }
    } else if key == "full suite" {
        let ticks = TICK_RE.captures(value);
        res.full_suite = Some(Valued {
            value: ticks
                .and_then(|caps| caps.get(1))
                .map_or_else(|| value.to_owned(), |m| m.as_str().to_owned()),
            line,
        });
    } else if key == "federation lead" {
        res.federation_lead = Some(Valued {
            value: value.to_owned(),
            line,
        });
    } else if key == "federation" {
        res.federation.push(Valued {
            value: value.to_owned(),
            line,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(pointers: &str) -> Homes {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("hex.md");
        std::fs::write(&file, format!("# M\n\n## Pointers\n{pointers}\n")).expect("write");
        homes(Some(&file))
    }

    #[test]
    fn no_memory_gives_the_defaults() {
        let got = homes(None);
        assert_eq!(got.plans.path, ".agents/plans");
        assert_eq!(got.specs.source, Source::Default);
        assert_eq!(got.constitution, None);
        let json = serde_json::to_string(&got).expect("json");
        assert!(json.starts_with(r#"{"plans":{"path":".agents/plans","source":"default"},"adrs""#));
    }

    #[test]
    fn pointer_homes_carry_source_and_line() {
        let got =
            resolved("- Plans: `file.md`, `dir/` and `other/`\n- ADRs: `docs//`\n- Research: `./`");
        assert_eq!(
            got.plans,
            Home {
                path: "dir".into(),
                source: Source::Pointer,
                line: Some(4)
            }
        );
        assert_eq!(got.adrs.path, "docs");
        assert_eq!(got.research.path, ".");
    }

    #[test]
    fn the_first_path_of_a_row_is_the_home_and_a_file_path_names_its_directory() {
        for row in [
            "- Discussions: `.agents/discussions/<slug>.md` (research goes to `.agents/research/`)",
            "- Discussions: one file each, `.agents/discussions/<slug>.md`, and the research\n  a discussion persists in `.agents/research/`",
            "- Discussions home: `.agents/discussions/`; research home `.agents/research/`",
            "- Discussions: `.agents/discussions/INDEX.md`, `.agents/research/`",
            "- Discussions: `hex.md` says `.agents/discussions/<year>/<slug>.md`",
        ] {
            let got = resolved(row);
            assert_eq!(got.discussions.path, ".agents/discussions", "{row}");
            assert_eq!(got.discussions.source, Source::Pointer, "{row}");
        }
        assert_eq!(
            resolved("- Plans: `/abs/<slug>.md`").rejected[0].value,
            "/abs/"
        );
    }

    #[test]
    fn the_reviews_home_defaults_and_follows_its_pointer() {
        assert_eq!(homes(None).reviews.path, ".agents/reviews");
        let got = resolved("- Reviews: `docs/reviews/`");
        assert_eq!(
            got.reviews,
            Home {
                path: "docs/reviews".into(),
                source: Source::Pointer,
                line: Some(4)
            }
        );
    }

    #[test]
    fn rejected_homes_keep_the_default() {
        let got = resolved(
            "- Plans: `/abs/`\n- ADRs: `../up/`\n- Goals: `a/../b/`\n- Retro: `\\\\share/r/`",
        );
        assert_eq!(got.plans.source, Source::Default);
        let names: Vec<_> = got
            .rejected
            .iter()
            .map(|r| (r.home.as_str(), r.value.as_str(), r.line))
            .collect();
        assert_eq!(
            names,
            [
                ("plans", "/abs/", 4),
                ("adrs", "../up/", 5),
                ("goals", "a/../b/", 6),
                ("retro", "\\\\share/r/", 7)
            ]
        );
    }

    #[test]
    fn the_combined_convention_bullet_never_overrides_a_pointer() {
        let got = resolved(
            "- Plan / ADR conventions: see \"Spec / plan / ADR conventions\" — plans `docs/plans/`, ADRs\n  `docs/adr/` (MADR), research `docs/research/`.\n- Research: `real/`",
        );
        assert_eq!(got.plans.path, "docs/plans");
        assert_eq!(got.adrs.path, "docs/adr");
        assert_eq!(got.research.path, "real");
        let later = resolved(
            "- Conventions: decisions in `dec/`; research at `res/`\n- Plans: `real/`\n- Plan conventions: plans `ignored/`",
        );
        assert_eq!(
            (
                later.adrs.path.as_str(),
                later.research.path.as_str(),
                later.plans.path.as_str()
            ),
            ("dec", "res", "real")
        );
    }

    #[test]
    fn forge_full_suite_constitution_and_federation() {
        let got = resolved(
            "- Forge: `GitHub`, ghe.example.com;\n- Full suite: `task verify` then more\n- Constitution: `hex/DESIGN.md`\n- Federation: `a`\n- Federation: `b`\n- Federation lead: `lead`",
        );
        assert_eq!(
            got.forge,
            Some(Forge {
                value: "github".into(),
                host: Some("ghe.example.com".into()),
                line: 4,
                valid: true
            })
        );
        assert_eq!(
            got.full_suite,
            Some(Valued {
                value: "task verify".into(),
                line: 5
            })
        );
        assert_eq!(
            got.constitution.map(|c| (c.path, c.line)),
            Some(("hex/DESIGN.md".into(), Some(6)))
        );
        assert_eq!(got.federation.len(), 2);
        assert_eq!(
            got.federation_lead,
            Some(Valued {
                value: "`lead`".into(),
                line: 9
            })
        );
        let bad = resolved("- Forge: bitbucket bb.example.com");
        assert_eq!(bad.forge.map(|f| f.valid), Some(false));
        assert_eq!(resolved("- Forge: ()").forge, None);
        assert_eq!(
            resolved("- Full suite: plain words")
                .full_suite
                .map(|f| f.value),
            Some("plain words".into())
        );
    }

    #[test]
    fn pointers_without_a_path_leave_the_default() {
        let got = resolved("- Plans: nothing to see\n- Research: `word`\n- Constitution: none");
        assert_eq!(got.plans.source, Source::Default);
        assert_eq!(got.research.source, Source::Default);
        assert_eq!(got.constitution, None);
    }
}
