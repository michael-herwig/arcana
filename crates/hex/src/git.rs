//! Read-only git runner, ported from the `git` helpers of `hexlib/state.py`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use crate::proc::{self, EnvFilter};
use crate::py::py_strip;

/// Environment variables that would redirect git away from `-C <root>`.
const REDIRECTING: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];

/// The spine's per-call bound (`state.git`).
const TIMEOUT: Duration = Duration::from_secs(60);

/// A finished git call. A git that cannot start reports code 127 and one that
/// outlives [`TIMEOUT`] code 124, like the spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Output {
    /// Exit code; the negated signal number when a signal ended the process.
    pub(crate) code: i32,
    /// Standard output, universal newlines like Python's text mode.
    pub(crate) stdout: String,
    /// Standard error, universal newlines.
    pub(crate) stderr: String,
}

impl Output {
    /// True when git exited 0.
    #[must_use]
    pub(crate) fn success(&self) -> bool {
        self.code == 0
    }
}

/// A runner that stands in for git on this thread while an [`Override`] lives.
type Runner = Rc<dyn Fn(&Path, &[&str], &[(&str, &str)]) -> Output>;

thread_local! {
    static OVERRIDE: RefCell<Option<Runner>> = const { RefCell::new(None) };
}

/// Routes every [`run`] and [`run_with`] on this thread to a runner until dropped,
/// then restores the runner it replaced.
#[must_use = "the override ends when this value is dropped"]
pub(crate) struct Override {
    previous: Option<Runner>,
}

/// Installs `runner` for this thread; the returned value removes it again.
pub(crate) fn override_runner(
    runner: impl Fn(&Path, &[&str], &[(&str, &str)]) -> Output + 'static,
) -> Override {
    let previous = OVERRIDE.with(|slot| slot.borrow_mut().replace(Rc::new(runner)));
    Override { previous }
}

impl Drop for Override {
    fn drop(&mut self) {
        let previous = self.previous.take();
        // A Drop must not panic: a slot that is gone (thread teardown) or borrowed keeps what it holds.
        let _ = OVERRIDE.try_with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut() {
                *slot = previous;
            }
        });
    }
}

/// Runs `git -C root args...`, never taking a lock and never failing on a
/// non-zero exit.
#[must_use]
pub(crate) fn run(root: &Path, args: &[&str]) -> Output {
    run_with(root, args, &[])
}

/// [`run`] with extra environment variables, as `state.git(..., env=)`.
#[must_use]
pub(crate) fn run_with(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    // The runner is cloned out first: it runs with the slot released.
    let runner = OVERRIDE.with(|slot| slot.borrow().clone());
    match runner {
        Some(runner) => runner(root, args, env),
        None => run_program("git", root, args, env),
    }
}

/// [`run_with`] with the program named, so a missing binary can be tested.
fn run_program(program: &str, root: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let root = root.to_string_lossy();
    let mut command = vec![program, "-C", root.as_ref()];
    command.extend_from_slice(args);
    let mut set = vec![("LC_ALL", "C"), ("GIT_OPTIONAL_LOCKS", "0")];
    set.extend_from_slice(env);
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
    // Any start failure reads as a missing git (127) with the cause kept.
    let (code, stderr) = if ran.timed_out {
        (124, "git timed out".to_owned())
    } else {
        (127, format!("git not found: {}", ran.stderr))
    };
    Output {
        code,
        stdout: String::new(),
        stderr,
    }
}

/// True when `root` is inside a git repository.
#[must_use]
pub(crate) fn is_git(root: &Path) -> bool {
    run(root, &["rev-parse", "--git-dir"]).success()
}

/// A path git printed, in the platform's form: git writes `/` on Windows too, and a
/// path built from it with `join` would mix both separators.
#[must_use]
pub(crate) fn native_path(text: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(text.replace('/', "\\"))
    } else {
        PathBuf::from(text)
    }
}

/// The working tree top level, `None` outside a repository or in a bare one.
#[must_use]
pub(crate) fn toplevel(root: &Path) -> Option<PathBuf> {
    let out = run(root, &["rev-parse", "--show-toplevel"]);
    out.success().then(|| PathBuf::from(py_strip(&out.stdout)))
}

/// The checked-out branch, `None` when HEAD is detached or there is no repository.
#[must_use]
pub(crate) fn current_branch(root: &Path) -> Option<String> {
    let out = run(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
    out.success().then(|| py_strip(&out.stdout).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init(dir: &Path) {
        assert!(run(dir, &["init", "-q", "-b", "main"]).success());
    }

    #[test]
    fn outside_a_repository_nothing_resolves() {
        let dir = tempfile::tempdir().expect("tempdir");
        // An unusable `.git` file stops git's upward search, so a repository above
        // the temp dir cannot answer.
        std::fs::write(dir.path().join(".git"), "gitdir: /no/such/gitdir\n").expect("write");
        assert!(!is_git(dir.path()));
        assert_eq!(toplevel(dir.path()), None);
        assert_eq!(current_branch(dir.path()), None);
    }

    #[test]
    fn toplevel_and_branch_of_a_fresh_repository() {
        let dir = tempfile::tempdir().expect("tempdir");
        init(dir.path());
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).expect("mkdir");
        assert!(is_git(&sub));
        let top = toplevel(&sub).expect("top level");
        assert_eq!(
            top.canonicalize().expect("canon"),
            dir.path().canonicalize().expect("canon")
        );
        assert_eq!(current_branch(&sub).as_deref(), Some("main"));
    }

    #[test]
    fn a_missing_program_reports_127_with_the_cause() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = run_program("no-such-git-binary-x", dir.path(), &["status"], &[]);
        assert_eq!(out.code, 127);
        assert!(out.stderr.starts_with("git not found: "), "{}", out.stderr);
        assert_eq!(out.stdout, "");
    }

    fn canned(code: i32) -> Output {
        Output {
            code,
            stdout: format!("canned {code}"),
            stderr: String::new(),
        }
    }

    #[test]
    fn an_override_routes_run_for_its_scope_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        {
            let _outer = override_runner(|_, _, _| canned(1));
            assert_eq!(run(dir.path(), &["status"]), canned(1));
            {
                let _inner = override_runner(|_, args, env| {
                    assert_eq!((args, env), (&["status"][..], &[("K", "v")][..]));
                    canned(2)
                });
                assert_eq!(run_with(dir.path(), &["status"], &[("K", "v")]), canned(2));
            }
            assert_eq!(run(dir.path(), &["status"]), canned(1));
        }
        assert!(
            run(dir.path(), &["--version"])
                .stdout
                .starts_with("git version")
        );
    }

    #[test]
    fn a_bad_subcommand_reports_its_code_without_failing() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(!run(dir.path(), &["no-such-subcommand"]).success());
    }
}
