//! State: discussion artifacts and their git state.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::homes::Homes;
use super::md_files;
use crate::git;
use crate::py::{py_split, py_strip, re, read_text, rel, splitlines};

static STATE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^State:[\s\x1c-\x1f]*(.+)"));
/// Where the `State:` value ends: a middot, `&nbsp;`, a double space or `Updated:`.
static STATE_END_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"[\s\x1c-\x1f]+·[\s\x1c-\x1f]+|&nbsp;|[\s\x1c-\x1f]{2,}|[\s\x1c-\x1f]+Updated:")
});

/// One discussion file; field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Discussion {
    /// Project-relative path.
    pub(crate) path: String,
    /// The `State:` value up to its first separator.
    pub(crate) state: Option<String>,
    /// First word of the state; `None` when the state is absent or blank.
    pub(crate) state_word: Option<String>,
    /// `unknown`, `untracked`, `modified` or `clean`.
    pub(crate) git: &'static str,
    /// True for an `active` discussion that is not a committed, unmodified copy.
    pub(crate) locks: bool,
}

/// Dict assignment: an existing key keeps its position.
// shortcut: linear scan per key, O(n^2) over the dirty files of one home; index it past a few thousand.
fn set(map: &mut Vec<(String, &'static str)>, key: String, value: &'static str) {
    match map.iter_mut().find(|(k, _)| *k == key) {
        Some((_, slot)) => *slot = value,
        None => map.push((key, value)),
    }
}

/// Dirty files under `rel_dir` as `(root-relative path, untracked|modified)`,
/// `None` without git. Ignored files count as untracked. Insertion order is
/// kept the way a Python dict keeps it.
pub(crate) fn git_states(root: &Path, rel_dir: &str) -> Option<Vec<(String, &'static str)>> {
    let status = git::run(
        root,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignored=matching",
            "--",
            rel_dir,
        ],
    );
    if !status.success() {
        return None;
    }
    let prefix = git::run(root, &["rev-parse", "--show-prefix"]);
    let prefix = py_strip(&prefix.stdout);
    let mut out: Vec<(String, &'static str)> = Vec::new();
    let mut entries = status.stdout.split('\0');
    while let Some(entry) = entries.next() {
        if entry.chars().count() < 4 {
            continue;
        }
        let code: String = entry.chars().take(2).collect();
        let path: String = entry.chars().skip(3).collect();
        if code.contains(['R', 'C']) {
            entries.next(); // the rename or copy source follows as its own field
        }
        let path = match path.strip_prefix(prefix) {
            Some(inner) if !prefix.is_empty() => inner.to_owned(),
            _ => path,
        };
        set(
            &mut out,
            path,
            if code == "??" || code == "!!" {
                "untracked"
            } else {
                "modified"
            },
        );
    }
    // An ignored directory is reported whole, with a trailing slash.
    let dirs: Vec<String> = out
        .iter()
        .filter(|(k, _)| k.ends_with('/'))
        .map(|(k, _)| k.clone())
        .collect();
    for dir in dirs {
        if let Some(at) = out.iter().position(|(k, _)| *k == dir) {
            let (_, value) = out.remove(at);
            set(&mut out, dir.trim_end_matches('/').to_owned(), value);
        }
    }
    Some(out)
}

/// The git state of `rel` given the dirty-file map.
pub(crate) fn git_state(states: Option<&[(String, &'static str)]>, rel: &str) -> &'static str {
    let Some(states) = states else {
        return "unknown";
    };
    if let Some((_, state)) = states.iter().find(|(path, _)| path == rel) {
        return state;
    }
    states
        .iter()
        .find(|(dir, _)| {
            rel.strip_prefix(dir.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .map_or("clean", |(_, state)| state)
}

/// The `State:` value from the first 15 lines of `text`.
fn state_of(text: &str) -> Option<String> {
    let value = splitlines(text)
        .into_iter()
        .take(15)
        .find_map(|line| STATE_RE.captures(line))?
        .get(1)?
        .as_str()
        .to_owned();
    let head = STATE_END_RE.find(&value).map_or(value.as_str(), |m| {
        value.get(..m.start()).unwrap_or_default()
    });
    Some(py_strip(head).to_owned())
}

/// Every `*.md` file of the discussions home, by name, with its state and git state.
/// A file that cannot be read as UTF-8 is skipped.
#[must_use]
pub(crate) fn discussions(root: &Path, homes: &Homes) -> Vec<Discussion> {
    let Some(home) = homes.path(root, "discussions").filter(|home| home.is_dir()) else {
        return Vec::new();
    };
    let files = md_files(&home);
    let states = if files.is_empty() {
        Some(Vec::new())
    } else {
        git_states(root, &homes.discussions.path)
    };
    files
        .iter()
        .filter_map(|file| {
            let text = read_text(file).ok()?;
            let path = rel(root, file);
            let state = state_of(&text);
            let word = state
                .as_deref()
                .and_then(|s| py_split(s).next())
                .map(str::to_owned);
            let git = git_state(states.as_deref(), &path);
            // Without git a file cannot be a committed, unmodified copy: it locks.
            let locks = word.as_deref() == Some("active")
                && matches!(git, "untracked" | "modified" | "unknown");
            Some(Discussion {
                path,
                state,
                state_word: word,
                git,
                locks,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::homes::homes;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(git::run(dir.path(), &["init", "-q", "-b", "main"]).success());
        dir
    }

    fn write(root: &Path, name: &str, text: &str) {
        let file = root.join(".agents/discussions").join(name);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, text).expect("write");
    }

    fn commit_all(root: &Path) {
        assert!(git::run(root, &["add", "-A"]).success());
        let args = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "x",
        ];
        assert!(git::run(root, &args).success());
    }

    #[test]
    fn state_is_cut_at_the_first_separator() {
        let cases = [
            ("State: active · Updated: 1", "active"),
            (
                "State: handed-off → architect  Updated: 1",
                "handed-off → architect",
            ),
            ("State: parked&nbsp;x", "parked"),
            ("State: active Updated: 1", "active"),
            ("State:\u{a0}active", "active"),
        ];
        for (text, want) in cases {
            assert_eq!(state_of(text).as_deref(), Some(want), "{text}");
        }
        assert_eq!(state_of("# t\nno state"), None);
        assert_eq!(
            state_of(&format!("{}State: active", "x\n".repeat(15))),
            None
        );
    }

    #[test]
    fn git_state_maps_dirty_files_and_directories() {
        let states = [
            ("a/x.md".to_owned(), "modified"),
            ("dir".to_owned(), "untracked"),
        ];
        assert_eq!(git_state(Some(&states), "a/x.md"), "modified");
        assert_eq!(git_state(Some(&states), "dir/y.md"), "untracked");
        assert_eq!(git_state(Some(&states), "dirx/y.md"), "clean");
        assert_eq!(git_state(None, "a"), "unknown");
    }

    #[test]
    fn active_locks_unless_committed_and_clean() {
        let dir = repo();
        let root = dir.path();
        write(root, "a-clean.md", "State: active\n");
        write(root, "b-mod.md", "State: active\n");
        write(root, "c-done.md", "State: parked\n");
        commit_all(root);
        write(root, "b-mod.md", "State: active · Updated: 2\n");
        write(root, "d-new.md", "State: active\n");
        write(root, "e-none.md", "# no state\n");
        let got = discussions(root, &homes(None));
        let view: Vec<_> = got
            .iter()
            .map(|d| (d.path.rsplit('/').next().unwrap_or(""), d.git, d.locks))
            .collect();
        assert_eq!(
            view,
            [
                ("a-clean.md", "clean", false),
                ("b-mod.md", "modified", true),
                ("c-done.md", "clean", false),
                ("d-new.md", "untracked", true),
                ("e-none.md", "untracked", false),
            ]
        );
        assert_eq!(got.get(4).and_then(|d| d.state.as_deref()), None);
    }

    #[test]
    fn without_git_an_active_discussion_locks() {
        let dir = tempfile::tempdir().expect("tempdir");
        // An unusable `.git` file stops git's upward search, so a repository above
        // the temp dir cannot answer.
        std::fs::write(dir.path().join(".git"), "gitdir: /no/such/gitdir\n").expect("write");
        assert!(!git::is_git(dir.path()));
        write(dir.path(), "a.md", "State: active\n");
        let got = discussions(dir.path(), &homes(None));
        assert_eq!(
            got.first().map(|d| (d.git, d.locks)),
            Some(("unknown", true))
        );
    }
}
