//! Armed-ref names and trunk lookup, as `finalize.py` has them.

use std::path::Path;

use crate::git;
use crate::state::worktrees::{RefKind, backup_refs};

/// The ref a finalize of `branch` arms.
#[must_use]
pub(crate) fn armed_ref(branch: &str) -> String {
    format!("refs/heads/backup/{branch}-pre-finalize")
}

/// True when `branch` has an armed `backup/<branch>-pre-finalize` ref.
#[must_use]
pub(crate) fn armed_for(root: &Path, branch: &str) -> bool {
    backup_refs(root)
        .iter()
        .any(|backup| backup.kind == RefKind::Armed && backup.branch.as_deref() == Some(branch))
}

/// The trunk branch name: what `refs/remotes/<remote>/HEAD` points at, else
/// the first of `main` and `master` that exists locally or on the remote.
#[must_use]
pub(crate) fn trunk(root: &Path, remote: &str) -> Option<String> {
    let prefix = format!("refs/remotes/{remote}/");
    let head = git::run(root, &["symbolic-ref", "--quiet", &format!("{prefix}HEAD")]);
    if head.success()
        && let Some(name) = head.stdout.trim().strip_prefix(&prefix)
    {
        return Some(name.to_owned());
    }
    for name in ["main", "master"] {
        for reference in [format!("refs/heads/{name}"), format!("{prefix}{name}")] {
            if git::run(root, &["rev-parse", "--verify", "--quiet", &reference]).success() {
                return Some(name.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_ok(dir: &Path, args: &[&str]) {
        let out = git::run_with(
            dir,
            args,
            &[
                ("GIT_CONFIG_GLOBAL", "/dev/null"),
                ("GIT_CONFIG_NOSYSTEM", "1"),
                ("GIT_AUTHOR_NAME", "t"),
                ("GIT_AUTHOR_EMAIL", "t@example.com"),
                ("GIT_COMMITTER_NAME", "t"),
                ("GIT_COMMITTER_EMAIL", "t@example.com"),
            ],
        );
        assert!(out.success(), "git {args:?}: {}", out.stderr);
    }

    fn repo(branch: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        git_ok(dir.path(), &["init", "-q", "-b", branch]);
        git_ok(dir.path(), &["commit", "-q", "--allow-empty", "-m", "init"]);
        dir
    }

    #[test]
    fn armed_ref_is_the_finalize_backup_name() {
        assert_eq!(armed_ref("feat/x"), "refs/heads/backup/feat/x-pre-finalize");
    }

    #[test]
    fn armed_for_sees_an_armed_ref_and_not_an_inert_one() {
        let dir = repo("feat");
        assert!(!armed_for(dir.path(), "feat"));
        git_ok(dir.path(), &["update-ref", &armed_ref("feat"), "HEAD"]);
        git_ok(
            dir.path(),
            &["update-ref", "refs/heads/backup/other-abcd1234", "HEAD"],
        );
        assert!(armed_for(dir.path(), "feat"));
        assert!(!armed_for(dir.path(), "other"));
        assert!(!armed_for(dir.path(), "fea"));
    }

    #[test]
    fn trunk_prefers_the_remote_head_then_main_then_master() {
        let dir = repo("master");
        assert_eq!(trunk(dir.path(), "origin").as_deref(), Some("master"));
        git_ok(dir.path(), &["branch", "main"]);
        assert_eq!(trunk(dir.path(), "origin").as_deref(), Some("main"));
        git_ok(
            dir.path(),
            &["update-ref", "refs/remotes/origin/develop", "HEAD"],
        );
        git_ok(
            dir.path(),
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/develop",
            ],
        );
        assert_eq!(trunk(dir.path(), "origin").as_deref(), Some("develop"));
        assert_eq!(trunk(dir.path(), "upstream").as_deref(), Some("main"));
    }

    #[test]
    fn trunk_is_none_without_a_candidate() {
        let dir = repo("work");
        assert_eq!(trunk(dir.path(), "origin"), None);
    }
}
