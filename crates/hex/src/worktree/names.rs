//! Slugs, branch names and the feature branch of a plan (`hexlib/worktree.py`, "names").

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::cmd::{git, real};
use crate::py::{py_strip, re, repr, splitlines};
use crate::refs::trunk;
use crate::state::homes::homes;
use crate::state::memory::find_memory;
use crate::state::worktrees::Worktree;

/// The id of the contract-wave chain.
pub(crate) const WAVE: &str = "wave";

/// `hex/<plan slug>--<pipeline slug>`: group 1 the plan slug, group 2 the pipeline slug.
pub(crate) static PIPE_BRANCH_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^hex/([a-z0-9]+(?:-[a-z0-9]+)*)--([a-z0-9]+(?:-[a-z0-9]+)*)$"));
static FEATURE_LINE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^-\s+Feature-branch:\s*(.*?)\s*$"));
static COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"<!--.*"));

/// Python's `os.path.abspath`: absolute and lexically normalised, symlinks kept.
pub(crate) fn abspath(path: &Path) -> PathBuf {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for part in full.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Lower case, every run of characters outside `[a-z0-9]` one `-`, trimmed of `-`.
pub(crate) fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

/// The slug of a plan file: its stem (`plan_eval_feature.md` -> `plan-eval-feature`).
pub(crate) fn plan_slug(plan: &Path) -> String {
    let name = plan.file_name().map(|n| n.to_string_lossy().into_owned());
    // Python's stem keeps the name whole when it ends in `.`; Rust's drops the dot.
    let stem = match &name {
        Some(n) if n.ends_with('.') => n.clone(),
        _ => plan
            .file_stem()
            .map_or_default(|s| s.to_string_lossy().into_owned()),
    };
    slug(&stem)
}

/// The slug of a pipeline id.
pub(crate) fn pipeline_slug(pid: &str) -> String {
    slug(pid)
}

/// The default feature branch of a plan slug.
pub(crate) fn feature_branch(slug: &str) -> String {
    format!("hex/{slug}")
}

/// The branch of one pipeline.
pub(crate) fn pipeline_branch(slug: &str, pid: &str) -> String {
    format!("hex/{slug}--{}", pipeline_slug(pid))
}

/// The directory the pipeline worktrees live in, absolute.
pub(crate) fn worktrees_home(root: &Path) -> PathBuf {
    let root = abspath(root);
    homes(find_memory(&root).as_deref())
        .path(&root, "worktrees")
        .unwrap_or_else(|| root.clone())
}

/// `<home>/<plan slug>--<pipeline slug>`, so two plans with one pipeline id do not share a
/// directory. A worktree an older version made at `<home>/<pipeline slug>` keeps its place
/// while it holds this pipeline's branch.
pub(crate) fn worktree_path(
    home: &Path,
    registered: &HashMap<PathBuf, Worktree>,
    slug: &str,
    pid: &str,
) -> PathBuf {
    let old = home.join(pipeline_slug(pid));
    let branch = pipeline_branch(slug, pid);
    let running = registered
        .get(&real(&old))
        .is_some_and(|w| w.branch.as_deref() == Some(branch.as_str()));
    if running {
        old
    } else {
        home.join(format!("{slug}--{}", pipeline_slug(pid)))
    }
}

/// The name and 1-based line of the plan's `- Feature-branch:` line (first 40 lines).
pub(crate) fn recorded_feature(text: &str) -> Option<(String, usize)> {
    splitlines(text)
        .into_iter()
        .take(40)
        .enumerate()
        .find_map(|(i, ln)| {
            let caps = FEATURE_LINE_RE.captures(ln)?;
            let raw = caps.get(1).map_or("", |g| g.as_str());
            Some((py_strip(&COMMENT_RE.replace(raw, "")).to_owned(), i + 1))
        })
}

/// Why `name` cannot be a feature branch, or `None`.
pub(crate) fn feature_name_error(root: &Path, name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("the Feature-branch line is empty".to_owned());
    }
    if name.starts_with('-') {
        return Some(format!("feature branch {} starts with `-`", repr(name)));
    }
    if !git(root, &["check-ref-format", "--branch", name]).success() {
        return Some(format!(
            "feature branch {} is not a valid branch name",
            repr(name)
        ));
    }
    if name == "main" || name == "master" || trunk(root, "origin").as_deref() == Some(name) {
        return Some(format!("feature branch {} is the trunk", repr(name)));
    }
    if PIPE_BRANCH_RE.is_match(name) {
        return Some(format!(
            "feature branch {} is a pipeline branch",
            repr(name)
        ));
    }
    None
}

/// Where a plan's feature branch came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FeatureSource {
    /// The plan's `- Feature-branch:` line.
    Recorded,
    /// The main checkout's current branch.
    Checkout,
    /// The default `hex/<slug>`.
    New,
}

/// The resolved feature branch of a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Feature {
    pub(crate) name: String,
    pub(crate) source: FeatureSource,
    /// Line of the recorded `- Feature-branch:`.
    pub(crate) line: Option<usize>,
    pub(crate) error: Option<String>,
}

/// The plan's feature branch; every command resolves it here. A recorded line
/// wins (validated); else the main checkout's branch when it qualifies; else `hex/<slug>`.
pub(crate) fn resolve_feature(root: &Path, slug: &str, text: &str) -> Feature {
    if let Some((name, line)) = recorded_feature(text) {
        let error = feature_name_error(root, &name);
        return Feature {
            name,
            source: FeatureSource::Recorded,
            line: Some(line),
            error,
        };
    }
    let head = git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
    let cur = if head.success() {
        py_strip(&head.stdout).to_owned()
    } else {
        String::new()
    };
    if !cur.is_empty() && feature_name_error(root, &cur).is_none() {
        return Feature {
            name: cur,
            source: FeatureSource::Checkout,
            line: None,
            error: None,
        };
    }
    Feature {
        name: feature_branch(slug),
        source: FeatureSource::New,
        line: None,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_the_python_rules() {
        assert_eq!(
            plan_slug(Path::new("a/plan_eval_feature.md")),
            "plan-eval-feature"
        );
        assert_eq!(plan_slug(Path::new("Plan  X.v2.md")), "plan-x-v2");
        assert_eq!(pipeline_slug("P1"), "p1");
        assert_eq!(pipeline_slug("--"), "");
        assert_eq!(pipeline_branch("plan-x", "P2"), "hex/plan-x--p2");
        assert_eq!(feature_branch("plan-x"), "hex/plan-x");
    }

    #[test]
    fn the_recorded_feature_line_loses_its_comment_and_padding() {
        let text = "# t\n\n- State: x\n- Feature-branch:   feat/a  <!-- why -->\n";
        assert_eq!(recorded_feature(text), Some(("feat/a".to_owned(), 4)));
        assert_eq!(
            recorded_feature("- Feature-branch:\n"),
            Some((String::new(), 1))
        );
        assert_eq!(recorded_feature("# nothing\n"), None);
    }

    #[test]
    fn pipeline_branches_are_told_from_feature_branches() {
        assert!(PIPE_BRANCH_RE.is_match("hex/plan-x--p1"));
        assert!(!PIPE_BRANCH_RE.is_match("hex/plan-x"));
        assert!(!PIPE_BRANCH_RE.is_match("hex/plan-x---p1"));
    }

    #[test]
    fn abspath_normalises_without_touching_the_disk() {
        let base = std::env::temp_dir();
        let got = abspath(&base.join("a").join(".").join("b").join("..").join("c"));
        assert_eq!(got, abspath(&base).join("a").join("c"));
    }
}
