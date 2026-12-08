//! What the evidence model asks of a repository, and the git-backed answer.

use std::path::{Path, PathBuf};

use super::argv;

/// The git questions the review code asks. Every answer is data: a commit
/// that does not resolve is `None`, never an error.
pub(crate) trait Repo {
    /// The full id of the commit `sha` names.
    fn resolve(&self, sha: &str) -> Option<String>;
    /// The full id of the checked-out commit.
    fn head(&self) -> Option<String>;
    /// True when `older` is `newer` or one of its ancestors (full ids).
    fn is_ancestor(&self, older: &str, newer: &str) -> bool;
    /// The paths `older..newer` touches (full ids), `None` when git fails.
    fn changed(&self, older: &str, newer: &str) -> Option<Vec<String>>;
    /// The files `base..head` changes with lines added and removed, in git's
    /// order; `None` when git fails.
    fn numstat(&self, base: &str, head: &str) -> Option<Vec<(String, u64, u64)>>;
    /// Whether `segment` occurs in a file `specs` select at `commit`;
    /// `None` when git cannot say (a bad commit or segment, no repository).
    fn contains(&self, segment: &str, commit: &str, specs: &[String]) -> Option<bool>;
}

/// A repository on disk, asked through the fixed argv of [`argv`].
pub(crate) struct Git {
    root: PathBuf,
}

impl Git {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn commit_of(&self, argv: &[String]) -> Option<String> {
        let out = argv::run(&self.root, argv);
        let id = out.stdout.trim();
        (out.success() && !id.is_empty()).then(|| id.to_owned())
    }
}

impl Repo for Git {
    fn resolve(&self, sha: &str) -> Option<String> {
        self.commit_of(&argv::verify_commit(sha)?)
    }

    fn head(&self) -> Option<String> {
        self.commit_of(&argv::verify_head())
    }

    fn is_ancestor(&self, older: &str, newer: &str) -> bool {
        argv::is_ancestor(older, newer).is_some_and(|argv| argv::run(&self.root, &argv).success())
    }

    fn numstat(&self, base: &str, head: &str) -> Option<Vec<(String, u64, u64)>> {
        let out = argv::run(&self.root, &argv::numstat(base, head)?);
        out.success().then(|| parse_numstat(&out.stdout))
    }

    fn contains(&self, segment: &str, commit: &str, specs: &[String]) -> Option<bool> {
        let out = argv::run(&self.root, &argv::name_search(segment, commit, specs)?);
        match out.code {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        }
    }

    fn changed(&self, older: &str, newer: &str) -> Option<Vec<String>> {
        let out = argv::run(&self.root, &argv::changed_paths(older, newer)?);
        out.success().then(|| {
            out.stdout
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect()
        })
    }
}

/// `git diff --numstat -z`: `added TAB removed TAB path NUL`, and for a
/// rename `added TAB removed TAB NUL old NUL new NUL`; a binary file counts 0.
fn parse_numstat(text: &str) -> Vec<(String, u64, u64)> {
    let mut parts = text.split('\0');
    let mut out = Vec::new();
    while let Some(entry) = parts.next() {
        let mut fields = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let path = if path.is_empty() {
            parts.next();
            parts.next().unwrap_or_default()
        } else {
            path
        };
        if !path.is_empty() {
            out.push((
                path.to_owned(),
                added.parse().unwrap_or(0),
                removed.parse().unwrap_or(0),
            ));
        }
    }
    out
}

/// A straight history `aaaaaaa1 <- bbbbbbb2 <- ccccccc3` for the model tests;
/// `touched` pairs a commit with a path it changed.
#[cfg(test)]
pub(super) struct Fake {
    history: Vec<&'static str>,
    touched: Vec<(&'static str, &'static str)>,
}

#[cfg(test)]
impl Fake {
    pub(super) fn new(touched: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            history: vec!["aaaaaaa1", "bbbbbbb2", "ccccccc3"],
            touched,
        }
    }
}

#[cfg(test)]
impl Repo for Fake {
    fn resolve(&self, sha: &str) -> Option<String> {
        self.history
            .iter()
            .find(|c| c.starts_with(sha))
            .map(|c| (*c).to_owned())
    }

    fn head(&self) -> Option<String> {
        self.history.last().map(|c| (*c).to_owned())
    }

    fn is_ancestor(&self, older: &str, newer: &str) -> bool {
        let at = |id: &str| self.history.iter().position(|c| *c == id);
        matches!((at(older), at(newer)), (Some(a), Some(b)) if a <= b)
    }

    fn numstat(&self, _base: &str, _head: &str) -> Option<Vec<(String, u64, u64)>> {
        Some(
            self.touched
                .iter()
                .map(|(_, path)| ((*path).to_owned(), 1, 0))
                .collect(),
        )
    }

    fn contains(&self, segment: &str, _commit: &str, _specs: &[String]) -> Option<bool> {
        Some(segment.starts_with("known"))
    }

    fn changed(&self, older: &str, _newer: &str) -> Option<Vec<String>> {
        Some(
            self.touched
                .iter()
                .filter(|(after, _)| *after > older)
                .map(|(_, path)| (*path).to_owned())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::parse_numstat;

    #[test]
    fn numstat_reads_counts_and_paths_in_git_order() {
        let text = "3\t0\tsrc/cli.rs\x001\t1\tdocs/a b.md\x00";
        assert_eq!(
            parse_numstat(text),
            [
                ("src/cli.rs".to_owned(), 3, 0),
                ("docs/a b.md".to_owned(), 1, 1)
            ]
        );
    }

    #[test]
    fn numstat_names_a_rename_by_its_new_path() {
        let text = "2\t1\t\x00old/name.rs\x00new/name.rs\x004\t0\tkept.rs\x00";
        assert_eq!(
            parse_numstat(text),
            [
                ("new/name.rs".to_owned(), 2, 1),
                ("kept.rs".to_owned(), 4, 0)
            ]
        );
    }

    #[test]
    fn numstat_counts_a_binary_file_as_zero_and_skips_noise() {
        assert_eq!(
            parse_numstat("-\t-\timg/logo.png\x00"),
            [("img/logo.png".to_owned(), 0, 0)]
        );
        assert_eq!(parse_numstat(""), []);
        assert_eq!(parse_numstat("not a stat line\x00\x00"), []);
        assert_eq!(parse_numstat("1\t1\t\x00old\x00"), []);
    }
}
