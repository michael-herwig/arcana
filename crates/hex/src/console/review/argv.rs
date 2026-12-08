//! The only git argv the review code builds. Each builder checks its inputs
//! first and returns `None` for a value that is not a hex commit or a plain
//! name segment, so no hostile text reaches git. A revision follows
//! `--end-of-options`, a search term follows `-e`, paths follow `--`, and no
//! shell is involved.

use std::path::Path;

/// 7 to 40 hex digits.
pub(super) fn is_commit(text: &str) -> bool {
    (7..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A run of at least 4 of `[A-Za-z0-9_]`.
fn is_segment(text: &str) -> bool {
    text.len() >= 4 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn owned(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

/// `git rev-parse --verify --quiet --end-of-options <sha>^{commit}`.
pub(super) fn verify_commit(sha: &str) -> Option<Vec<String>> {
    is_commit(sha).then(|| {
        let mut argv = owned(&["rev-parse", "--verify", "--quiet", "--end-of-options"]);
        argv.push(format!("{sha}^{{commit}}"));
        argv
    })
}

/// `git grep -F -q -e <segment> <commit> -- <pathspecs>`: the name check of a
/// cited test. `pathspecs` are fixed or from `surfaces.toml` globs, never
/// from the record's text.
pub(super) fn name_search(
    segment: &str,
    commit: &str,
    pathspecs: &[String],
) -> Option<Vec<String>> {
    (is_segment(segment) && is_commit(commit)).then(|| {
        let mut argv = owned(&["grep", "-F", "-q", "-e", segment, commit, "--"]);
        argv.extend(pathspecs.iter().cloned());
        argv
    })
}

/// `git diff --name-only -z --end-of-options <at>..<head> --`: the paths a
/// range touches, for the staleness and qualifying-pass checks.
pub(super) fn changed_paths(at: &str, head: &str) -> Option<Vec<String>> {
    (is_commit(at) && is_commit(head)).then(|| {
        let mut argv = owned(&["diff", "--name-only", "-z", "--end-of-options"]);
        argv.push(format!("{at}..{head}"));
        argv.push("--".to_owned());
        argv
    })
}

/// `git diff --numstat -z --end-of-options <base>..<head> --`: the changed
/// files of a review with their line counts.
pub(super) fn numstat(base: &str, head: &str) -> Option<Vec<String>> {
    (is_commit(base) && is_commit(head)).then(|| {
        let mut argv = owned(&["diff", "--numstat", "-z", "--end-of-options"]);
        argv.push(format!("{base}..{head}"));
        argv.push("--".to_owned());
        argv
    })
}

/// `git rev-parse --verify --quiet --end-of-options HEAD^{commit}`: the
/// checked-out commit, for a plan or ADR whose Head is the worktree's.
pub(super) fn verify_head() -> Vec<String> {
    owned(&[
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        "HEAD^{commit}",
    ])
}

/// `git merge-base --is-ancestor --end-of-options <a> <b>`: exit 0 when `a`
/// is `b` or one of its ancestors.
pub(super) fn is_ancestor(older: &str, newer: &str) -> Option<Vec<String>> {
    (is_commit(older) && is_commit(newer)).then(|| {
        let mut argv = owned(&["merge-base", "--is-ancestor", "--end-of-options"]);
        argv.push(older.to_owned());
        argv.push(newer.to_owned());
        argv
    })
}

/// Runs `argv` with git in `root`; the deadline and environment filter are
/// those of `crate::git`.
pub(super) fn run(root: &Path, argv: &[String]) -> crate::git::Output {
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    crate::git::run(root, &refs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builders_emit_the_fixed_shapes() {
        assert_eq!(
            verify_commit("0641ad8").unwrap_or_default(),
            owned(&[
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                "0641ad8^{commit}"
            ])
        );
        let pathspecs = vec!["**/tests/**".to_owned()];
        assert_eq!(
            name_search("pair_null", "0641ad8", &pathspecs).unwrap_or_default(),
            owned(&[
                "grep",
                "-F",
                "-q",
                "-e",
                "pair_null",
                "0641ad8",
                "--",
                "**/tests/**"
            ])
        );
        assert_eq!(
            changed_paths("0641ad8", "981bc91").unwrap_or_default(),
            owned(&[
                "diff",
                "--name-only",
                "-z",
                "--end-of-options",
                "0641ad8..981bc91",
                "--"
            ])
        );
    }

    #[test]
    fn an_unknown_commit_does_not_verify() {
        let argv = verify_commit("0000000").unwrap_or_default();
        assert!(!run(Path::new("."), &argv).success());
    }

    #[test]
    fn hostile_values_build_no_argv() {
        for bad in [
            "--output=/tmp/x; rm -rf .",
            "-x",
            "main",
            "abc",
            "0641ad8 ",
            "",
        ] {
            assert!(verify_commit(bad).is_none(), "{bad:?}");
            assert!(name_search("abcd", bad, &[]).is_none(), "{bad:?}");
            assert!(changed_paths(bad, "981bc91").is_none(), "{bad:?}");
        }
        for bad in ["--output=/tmp/x", "a b c d", "abc", "x;rm -rf ."] {
            assert!(name_search(bad, "0641ad8", &[]).is_none(), "{bad:?}");
        }
    }
}
