//! State: git worktrees and `backup/*` refs.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::git;
use crate::py::{re, splitlines};

static ARMED_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^refs/heads/backup/(.+)-pre-finalize$"));
static INERT_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^refs/heads/backup/(.+)-([0-9a-f]{4,64})$"));

/// What a `refs/heads/backup/` ref is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RefKind {
    /// `<branch>-pre-finalize`: a finalize is in flight.
    Armed,
    /// `<branch>-<hex digest>`: a released backup.
    Inert,
    /// Any other name.
    Other,
}

/// One backup ref; field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct BackupRef {
    /// Full ref name.
    #[serde(rename = "ref")]
    pub(crate) full: String,
    /// The ref name without `refs/heads/`.
    pub(crate) name: String,
    /// The branch the backup belongs to, `None` for kind `other`.
    pub(crate) branch: Option<String>,
    /// Armed, inert or other.
    pub(crate) kind: RefKind,
    /// The object the ref points at.
    pub(crate) sha: String,
}

/// One git worktree; field order is the JSON key order.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the spine's JSON schema has these five flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Worktree {
    /// Worktree path as git prints it.
    pub(crate) path: String,
    /// HEAD commit.
    pub(crate) head: Option<String>,
    /// Checked-out branch, `None` when detached or bare.
    pub(crate) branch: Option<String>,
    /// True for the first entry.
    pub(crate) primary: bool,
    /// HEAD is detached.
    pub(crate) detached: bool,
    /// Bare repository entry.
    pub(crate) bare: bool,
    /// Locked worktree.
    pub(crate) locked: bool,
    /// Prunable worktree.
    pub(crate) prunable: bool,
}

/// Classifies one `ref NUL sha` line of `for-each-ref`.
fn parse_ref(line: &str) -> BackupRef {
    let (full, sha) = line.split_once('\0').unwrap_or((line, ""));
    let (kind, branch) = if let Some(m) = ARMED_RE.captures(full) {
        (RefKind::Armed, m.get(1))
    } else if let Some(m) = INERT_RE.captures(full) {
        (RefKind::Inert, m.get(1))
    } else {
        (RefKind::Other, None)
    };
    BackupRef {
        full: full.to_owned(),
        name: full.strip_prefix("refs/heads/").unwrap_or(full).to_owned(),
        branch: branch.map(|b| b.as_str().to_owned()),
        kind,
        sha: sha.to_owned(),
    }
}

/// Every `refs/heads/backup/` ref; empty when git fails.
#[must_use]
pub(crate) fn backup_refs(root: &Path) -> Vec<BackupRef> {
    let out = git::run(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)",
            "refs/heads/backup/",
        ],
    );
    if !out.success() {
        return Vec::new();
    }
    splitlines(&out.stdout).into_iter().map(parse_ref).collect()
}

/// Parses `git worktree list --porcelain`.
fn parse_worktrees(text: &str) -> Vec<Worktree> {
    let mut out: Vec<Worktree> = Vec::new();
    let mut cur: Option<Worktree> = None;
    // The trailing empty line closes the last block.
    for line in splitlines(text).into_iter().chain([""]) {
        if line.is_empty() {
            out.extend(cur.take());
            continue;
        }
        let (key, val) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            cur = Some(Worktree {
                path: val.to_owned(),
                head: None,
                branch: None,
                primary: out.is_empty(),
                detached: false,
                bare: false,
                locked: false,
                prunable: false,
            });
            continue;
        }
        let Some(wt) = cur.as_mut() else { continue };
        match key {
            "HEAD" => wt.head = Some(val.to_owned()),
            "branch" => wt.branch = Some(val.strip_prefix("refs/heads/").unwrap_or(val).to_owned()),
            "detached" => wt.detached = true,
            "bare" => wt.bare = true,
            "locked" => wt.locked = true,
            "prunable" => wt.prunable = true,
            _ => {}
        }
    }
    out
}

/// Every worktree of the repository; empty when git fails.
#[must_use]
pub(crate) fn worktrees(root: &Path) -> Vec<Worktree> {
    let out = git::run(root, &["worktree", "list", "--porcelain"]);
    if out.success() {
        parse_worktrees(&out.stdout)
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_are_classified_and_the_inert_pattern_has_no_extra_anchor() {
        let armed = parse_ref("refs/heads/backup/feat/x-pre-finalize\0abc");
        assert_eq!(armed.kind, RefKind::Armed);
        assert_eq!(armed.branch.as_deref(), Some("feat/x"));
        assert_eq!(armed.name, "backup/feat/x-pre-finalize");
        let inert = parse_ref("refs/heads/backup/feat-x-deadbeef\0abc");
        assert_eq!(inert.kind, RefKind::Inert);
        assert_eq!(inert.branch.as_deref(), Some("feat-x"));
        let other = parse_ref("refs/heads/backup/plain\0abc");
        assert_eq!((other.kind, other.branch), (RefKind::Other, None));
    }

    #[test]
    fn porcelain_blocks_carry_flags_and_primary() {
        let text = "worktree /a\nHEAD 111\nbranch refs/heads/main\n\n\
                    worktree /b\nHEAD 222\ndetached\nlocked reason here\nprunable gone\n\n\
                    worktree /c.git\nbare\n";
        let wts = parse_worktrees(text);
        assert_eq!(wts.len(), 3);
        assert!(wts[0].primary && !wts[1].primary);
        assert_eq!(wts[0].branch.as_deref(), Some("main"));
        assert!(wts[1].detached && wts[1].locked && wts[1].prunable);
        assert!(wts[2].bare && wts[2].head.is_none());
    }
}
