//! The git runner of `worktree` and the ref helpers on it (`hexlib/worktree.py`, "git").

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::git::Output;
use crate::proc::{self, EnvFilter};
use crate::py::{py_strip, resolve, splitlines};
use crate::state::worktrees::{Worktree, worktrees};

/// Variables that would redirect git away from `-C <cwd>`.
const REDIRECTING: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];

/// The bound of one call; a merge or a worktree add can be slow.
const TIMEOUT: Duration = Duration::from_secs(300);

/// `git -C cwd args` that never fails on a non-zero exit, reads no stdin and opens no
/// editor. A git that cannot start answers 127 and one past the bound 124.
pub(crate) fn git(cwd: &Path, args: &[&str]) -> Output {
    let cwd = cwd.to_string_lossy();
    let mut command = vec!["git", "-C", cwd.as_ref(), "-c", "core.quotepath=false"];
    command.extend_from_slice(args);
    let set = [
        ("LC_ALL", "C"),
        ("GIT_EDITOR", "true"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ];
    let filter = EnvFilter {
        remove: &REDIRECTING,
        set: &set,
    };
    let ran = proc::run(&command, None, filter, None, TIMEOUT);
    if ran.present && !ran.timed_out {
        return Output {
            code: ran.code,
            stdout: ran.stdout,
            stderr: ran.stderr,
        };
    }
    let (code, stderr) = if ran.timed_out {
        (124, "git timed out")
    } else {
        (127, "git not found")
    };
    Output {
        code,
        stdout: String::new(),
        stderr: stderr.to_owned(),
    }
}

/// The last line of what a failed call said, stderr first (`_err`).
pub(crate) fn err(out: &Output) -> String {
    let text = if out.stderr.is_empty() {
        &out.stdout
    } else {
        &out.stderr
    };
    splitlines(py_strip(text))
        .last()
        .map_or_else(|| "git failed".to_owned(), |l| (*l).to_owned())
}

/// The commit `rf` names, `None` when it does not resolve.
pub(crate) fn rev(root: &Path, rf: &str) -> Option<String> {
    let out = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rf}^{{commit}}"),
        ],
    );
    let sha = py_strip(&out.stdout);
    (out.success() && !sha.is_empty()).then(|| sha.to_owned())
}

/// The full ref of a local branch.
pub(crate) fn head(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

/// True when `a` is an ancestor of `b`.
pub(crate) fn is_anc(root: &Path, a: &str, b: &str) -> bool {
    git(root, &["merge-base", "--is-ancestor", a, b]).success()
}

/// The real path of `p` (`os.path.realpath`).
pub(crate) fn real(p: &Path) -> PathBuf {
    resolve(p)
}

/// The registered worktrees by real path.
pub(crate) fn registered(root: &Path) -> HashMap<PathBuf, Worktree> {
    worktrees(root)
        .into_iter()
        .map(|w| (real(Path::new(&w.path)), w))
        .collect()
}

/// The `Hex-Step:` trailer values of the commits `refs` reach.
pub(crate) fn step_trailers(root: &Path, refs: &[String]) -> Option<Vec<String>> {
    let format = format!("--format=%(trailers:key={},valueonly)", super::STEP_TRAILER);
    let mut args = vec!["log", format.as_str()];
    args.extend(refs.iter().map(String::as_str));
    let out = git(root, &args);
    out.success().then(|| {
        splitlines(&out.stdout)
            .into_iter()
            .map(py_strip)
            .filter(|ln| !ln.is_empty())
            .map(str::to_owned)
            .collect()
    })
}
