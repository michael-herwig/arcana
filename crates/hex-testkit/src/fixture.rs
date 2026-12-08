//! Declarative git fixtures.
//!
//! A [`FixtureSpec`] lists [`Step`]s in order. [`Fixture::build`] runs them in
//! a temporary base directory holding the root, sibling worktrees and an
//! isolated home. Every git call pins author, committer and dates, sets
//! `init.defaultBranch=main`, `HOME` to the isolated home, `GIT_CONFIG_NOSYSTEM=1`
//! and `GIT_CONFIG_GLOBAL` into the home, so a scenario built twice has the
//! same HEAD SHA. The base directory is removed on drop unless
//! `HEX_KEEP_FIXTURES=1`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What kind of directory the fixture root is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepoKind {
    /// A normal git repository with a working tree.
    #[default]
    Git,
    /// A plain directory that is not inside a repository.
    NotGit,
    /// A bare repository as the primary worktree.
    Bare,
}

/// One declarative action, applied in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Writes `files` (path relative to the repository, content) and commits them.
    Commit {
        /// Commit subject.
        message: String,
        /// Files written and staged before the commit.
        files: Vec<(String, String)>,
    },
    /// Creates `name` at HEAD, or at `at` when given.
    Branch {
        /// Branch name.
        name: String,
        /// Revision the branch starts at.
        at: Option<String>,
    },
    /// Checks out a branch or revision.
    Checkout {
        /// Branch name or revision.
        rev: String,
    },
    /// Detaches HEAD at its current commit.
    DetachHead,
    /// Creates a ref (for example `refs/heads/backup/x-pre-finalize`) at `target`.
    Ref {
        /// Full ref name.
        name: String,
        /// Revision the ref points at.
        target: String,
    },
    /// Adds a worktree, a sibling of the root named `path` in the base directory.
    Worktree {
        /// Directory name below the base directory.
        path: String,
        /// Branch to create for it; `None` detaches.
        branch: Option<String>,
        /// Locks the worktree.
        lock: bool,
        /// Deletes its directory so git reports it prunable.
        prunable: bool,
    },
    /// Writes a file without staging it: untracked, or dirty when already tracked.
    Write {
        /// Path relative to the repository.
        path: String,
        /// File content.
        content: String,
    },
    /// Creates a symlink at `path` pointing at `target`.
    Symlink {
        /// Path relative to the repository.
        path: String,
        /// Link target, written as given.
        target: String,
    },
    /// Renames a tracked file with `git mv`, staging the rename.
    Rename {
        /// Old path.
        from: String,
        /// New path.
        to: String,
    },
    /// Creates a bare repository `origin.git` in the base directory, adds it as
    /// remote `origin` and pushes `branches` with upstream tracking; the first
    /// branch becomes the remote's head.
    Origin {
        /// Local branches to push.
        branches: Vec<String>,
    },
    /// Writes an executable `name` into the fixture's `bin` directory, which
    /// is first on `PATH` for every process run on the fixture (forge CLIs).
    Stub {
        /// File name; no path separator.
        name: String,
        /// Script text, with its own shebang line.
        script: String,
    },
}

/// A scenario's repository, described without running anything.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FixtureSpec {
    /// Repository kind.
    pub kind: RepoKind,
    /// The root handed to `hex` is this subdirectory of the repository top level.
    pub root_subdir: Option<String>,
    /// Ordered actions.
    pub steps: Vec<Step>,
}

/// Why a fixture could not be built.
#[derive(Debug, thiserror::Error)]
pub enum FixtureError {
    /// A filesystem operation failed.
    #[error("fixture io error at {path}: {source}")]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// A git call exited non-zero.
    #[error("git {args} failed: {stderr}")]
    Git {
        /// The git arguments, space-joined.
        args: String,
        /// Git's standard error.
        stderr: String,
    },
}

/// How a fixture is built; read from the environment once, at the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FixtureOptions {
    /// Leave the base directory behind on drop, for post-mortem inspection.
    pub keep: bool,
}

impl FixtureOptions {
    /// `HEX_KEEP_FIXTURES=1` sets [`keep`](Self::keep).
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_var(std::env::var("HEX_KEEP_FIXTURES").ok().as_deref())
    }

    /// The parsing of [`from_env`](Self::from_env) on an explicit value: only `"1"` keeps.
    #[must_use]
    pub fn from_var(value: Option<&str>) -> Self {
        Self {
            keep: value == Some("1"),
        }
    }
}

/// A built fixture; dropping it removes the base directory unless
/// [`FixtureOptions::keep`] was set.
#[derive(Debug)]
pub struct Fixture {
    base: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    kind: RepoKind,
}

const DATE: &str = "2026-01-01T00:00:00+0000";

/// The directory below the base that holds [`Step::Stub`] executables.
const BIN: &str = "bin";

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> FixtureError + '_ {
    move |source| FixtureError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn run_git(dir: &Path, env: &[(String, String)], args: &[&str]) -> Result<String, FixtureError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .output()
        .map_err(io_err(dir))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(FixtureError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

fn write_file(top: &Path, rel: &str, content: &str) -> Result<(), FixtureError> {
    let path = top.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_err(parent))?;
    }
    fs::write(&path, content).map_err(io_err(&path))
}

fn unsupported_step(step: &Step, why: &str) -> FixtureError {
    FixtureError::Git {
        args: format!("{step:?}"),
        stderr: why.into(),
    }
}

impl Fixture {
    /// Builds `spec` in a fresh temporary base directory, honouring `HEX_KEEP_FIXTURES`.
    ///
    /// # Errors
    /// Returns [`FixtureError`] when a file operation or a git call fails.
    pub fn build(spec: &FixtureSpec) -> Result<Self, FixtureError> {
        Self::build_with(spec, FixtureOptions::from_env())
    }

    /// Builds `spec` with explicit `options`.
    ///
    /// # Errors
    /// Returns [`FixtureError`] when a file operation or a git call fails.
    pub fn build_with(spec: &FixtureSpec, options: FixtureOptions) -> Result<Self, FixtureError> {
        let base = tempfile::Builder::new()
            .prefix("hex-fixture-")
            .disable_cleanup(options.keep)
            .tempdir()
            .map_err(io_err(Path::new("<tempdir>")))?;
        let home = base.path().join("home");
        let top = base.path().join("repo");
        for dir in [&home, &top, &base.path().join(BIN)] {
            fs::create_dir_all(dir).map_err(io_err(dir))?;
        }
        let gitconfig = home.join(".gitconfig");
        fs::write(
            &gitconfig,
            "[init]\n\tdefaultBranch = main\n[commit]\n\tgpgsign = false\n[tag]\n\tgpgsign = false\n",
        )
        .map_err(io_err(&gitconfig))?;
        let root = match &spec.root_subdir {
            Some(sub) => top.join(sub),
            None => top.clone(),
        };
        let fixture = Self {
            base,
            root,
            home,
            kind: spec.kind,
        };
        fixture.populate(spec, &top)?;
        fs::create_dir_all(&fixture.root).map_err(io_err(&fixture.root))?;
        Ok(fixture)
    }

    fn populate(&self, spec: &FixtureSpec, top: &Path) -> Result<(), FixtureError> {
        let env = self.env();
        match spec.kind {
            RepoKind::NotGit => {
                for step in &spec.steps {
                    match step {
                        Step::Write { path, content } => write_file(top, path, content)?,
                        Step::Symlink { path, target } => symlink(top, path, target)?,
                        Step::Stub { name, script } => self.stub(name, script)?,
                        other => {
                            return Err(unsupported_step(other, "step needs a git repository"));
                        }
                    }
                }
                Ok(())
            }
            RepoKind::Git => {
                run_git(top, &env, &["init", "-q"])?;
                self.apply(&spec.steps, top, &env)
            }
            RepoKind::Bare => {
                // The stage repository is deleted after the mirror clone, which
                // would leave a worktree dangling.
                if let Some(step) = spec
                    .steps
                    .iter()
                    .find(|s| matches!(s, Step::Worktree { .. } | Step::Origin { .. }))
                {
                    return Err(unsupported_step(
                        step,
                        "a bare fixture cannot hold worktrees or a remote",
                    ));
                }
                let stage = self.base.path().join("stage");
                fs::create_dir_all(&stage).map_err(io_err(&stage))?;
                run_git(&stage, &env, &["init", "-q"])?;
                self.apply(&spec.steps, &stage, &env)?;
                fs::remove_dir_all(top).map_err(io_err(top))?;
                let (stage_arg, top_arg) = (path_str(&stage), path_str(top));
                run_git(
                    self.base.path(),
                    &env,
                    &["clone", "-q", "--mirror", &stage_arg, &top_arg],
                )?;
                fs::remove_dir_all(&stage).map_err(io_err(&stage))
            }
        }
    }

    fn apply(
        &self,
        steps: &[Step],
        top: &Path,
        env: &[(String, String)],
    ) -> Result<(), FixtureError> {
        for step in steps {
            match step {
                Step::Commit { message, files } => {
                    for (path, content) in files {
                        write_file(top, path, content)?;
                        run_git(top, env, &["add", "--", path])?;
                    }
                    run_git(top, env, &["commit", "-q", "--allow-empty", "-m", message])?;
                }
                Step::Branch { name, at } => {
                    let mut args = vec!["branch", name.as_str()];
                    args.extend(at.as_deref());
                    run_git(top, env, &args)?;
                }
                Step::Checkout { rev } => {
                    run_git(top, env, &["checkout", "-q", rev])?;
                }
                Step::DetachHead => {
                    run_git(top, env, &["checkout", "-q", "--detach"])?;
                }
                Step::Ref { name, target } => {
                    run_git(top, env, &["update-ref", name, target])?;
                }
                Step::Worktree {
                    path,
                    branch,
                    lock,
                    prunable,
                } => {
                    let dir = self.base.path().join(path);
                    let dir_arg = path_str(&dir);
                    let mut args = vec!["worktree", "add", "-q"];
                    match branch {
                        Some(b) => args.extend(["-b", b.as_str(), &dir_arg]),
                        None => args.extend(["--detach", &dir_arg]),
                    }
                    run_git(top, env, &args)?;
                    if *lock {
                        run_git(top, env, &["worktree", "lock", &dir_arg])?;
                    }
                    if *prunable {
                        fs::remove_dir_all(&dir).map_err(io_err(&dir))?;
                    }
                }
                Step::Write { path, content } => write_file(top, path, content)?,
                Step::Symlink { path, target } => symlink(top, path, target)?,
                Step::Stub { name, script } => self.stub(name, script)?,
                Step::Origin { branches } => self.origin(top, env, branches)?,
                Step::Rename { from, to } => {
                    if let Some(parent) = top.join(to).parent() {
                        fs::create_dir_all(parent).map_err(io_err(parent))?;
                    }
                    run_git(top, env, &["mv", from, to])?;
                }
            }
        }
        Ok(())
    }

    fn origin(
        &self,
        top: &Path,
        env: &[(String, String)],
        branches: &[String],
    ) -> Result<(), FixtureError> {
        let remote = path_str(&self.base.path().join("origin.git"));
        run_git(self.base.path(), env, &["init", "-q", "--bare", &remote])?;
        run_git(top, env, &["remote", "add", "origin", &remote])?;
        for branch in branches {
            run_git(top, env, &["push", "-q", "-u", "origin", branch])?;
        }
        if let Some(first) = branches.first() {
            run_git(top, env, &["remote", "set-head", "origin", first])?;
        }
        Ok(())
    }

    fn stub(&self, name: &str, script: &str) -> Result<(), FixtureError> {
        let path = self.bin().join(name);
        if name.is_empty() || name.contains(['/', '\\']) {
            return Err(io_err(&path)(std::io::Error::from(
                std::io::ErrorKind::InvalidInput,
            )));
        }
        fs::write(&path, script).map_err(io_err(&path))?;
        // Windows has no mode bit and runs no `#!` script: the stub stays a plain file there, and
        // `CreateProcess` skips it (a stub `git` must not shadow the real one in a fixture step).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(io_err(&path))?;
        }
        Ok(())
    }

    /// The directory of [`Step::Stub`] executables, first on `PATH`.
    #[must_use]
    pub fn bin(&self) -> PathBuf {
        self.base.path().join(BIN)
    }

    /// Runs `git <args>` in the root with the fixture environment and returns its trimmed stdout.
    ///
    /// # Errors
    /// Returns [`FixtureError::Git`] when git exits non-zero.
    pub fn git(&self, args: &[&str]) -> Result<String, FixtureError> {
        run_git(&self.root, &self.env(), args)
    }

    /// The temporary base directory holding the root, sibling worktrees and the home.
    #[must_use]
    pub fn base(&self) -> &Path {
        self.base.path()
    }

    /// The directory handed to `hex` as the project root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The isolated `HOME`.
    #[must_use]
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The environment every process on this fixture runs with: isolated
    /// `HOME` and git configuration, pinned identity and dates, and `PATH`;
    /// no other ambient variable.
    #[must_use]
    pub fn env(&self) -> Vec<(String, String)> {
        let home = path_str(&self.home);
        let global = path_str(&self.home.join(".gitconfig"));
        let mut env: Vec<(String, String)> = [
            ("HOME", home.as_str()),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_CONFIG_GLOBAL", global.as_str()),
            ("GIT_AUTHOR_NAME", "Hex Fixture"),
            ("GIT_AUTHOR_EMAIL", "fixture@hex.invalid"),
            ("GIT_AUTHOR_DATE", DATE),
            ("GIT_COMMITTER_NAME", "Hex Fixture"),
            ("GIT_COMMITTER_EMAIL", "fixture@hex.invalid"),
            ("GIT_COMMITTER_DATE", DATE),
            ("LC_ALL", "C"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        let mut dirs = vec![self.bin()];
        dirs.extend(
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths),
        );
        if let Ok(path) = std::env::join_paths(dirs) {
            env.push(("PATH".into(), path.to_string_lossy().into_owned()));
        }
        env
    }

    /// The SHA of HEAD in the root, or `None` for a fixture without commits.
    ///
    /// # Errors
    /// Returns [`FixtureError::Git`] when the repository cannot be read.
    pub fn head_sha(&self) -> Result<Option<String>, FixtureError> {
        if self.kind == RepoKind::NotGit {
            return Ok(None);
        }
        match run_git(
            &self.root,
            &self.env(),
            &["rev-parse", "--verify", "-q", "HEAD"],
        ) {
            Ok(sha) => Ok(Some(sha)),
            // `-q` makes an unborn HEAD exit 1 with no message.
            Err(FixtureError::Git { stderr, .. }) if stderr.is_empty() => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn path_str(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
fn symlink(top: &Path, rel: &str, target: &str) -> Result<(), FixtureError> {
    let path = top.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_err(parent))?;
    }
    std::os::unix::fs::symlink(target, &path).map_err(io_err(&path))
}

#[cfg(not(unix))]
fn symlink(top: &Path, rel: &str, _target: &str) -> Result<(), FixtureError> {
    Err(FixtureError::Io {
        path: top.join(rel),
        source: std::io::Error::from(std::io::ErrorKind::Unsupported),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_option_leaves_the_base_directory_after_drop() {
        let spec = FixtureSpec::default();
        let fixture = Fixture::build_with(&spec, FixtureOptions { keep: true }).expect("build");
        let base = fixture.base().to_path_buf();
        drop(fixture);
        assert!(base.is_dir());
        fs::remove_dir_all(&base).expect("cleanup");
    }

    #[test]
    fn bare_fixture_carries_the_committed_history() {
        let spec = FixtureSpec {
            kind: RepoKind::Bare,
            root_subdir: None,
            steps: vec![Step::Commit {
                message: "c".into(),
                files: vec![("a".into(), "1".into())],
            }],
        };
        let fixture = Fixture::build_with(&spec, FixtureOptions::default()).expect("build");
        assert!(fixture.head_sha().expect("git").is_some());
    }

    fn commit_step() -> Step {
        Step::Commit {
            message: "c".into(),
            files: vec![("a".into(), "1".into())],
        }
    }

    fn worktree_step() -> Step {
        Step::Worktree {
            path: "wt".into(),
            branch: None,
            lock: false,
            prunable: false,
        }
    }

    #[test]
    fn a_not_git_fixture_rejects_a_step_that_needs_git() {
        let spec = FixtureSpec {
            kind: RepoKind::NotGit,
            root_subdir: None,
            steps: vec![commit_step()],
        };
        let err = Fixture::build_with(&spec, FixtureOptions::default()).expect_err("no git");
        assert!(
            matches!(&err, FixtureError::Git { stderr, .. } if stderr.contains("git repository")),
            "got {err:?}"
        );
    }

    #[test]
    fn a_bare_fixture_rejects_a_worktree_step() {
        let spec = FixtureSpec {
            kind: RepoKind::Bare,
            root_subdir: None,
            steps: vec![commit_step(), worktree_step()],
        };
        let err = Fixture::build_with(&spec, FixtureOptions::default()).expect_err("no worktree");
        assert!(
            matches!(&err, FixtureError::Git { stderr, .. } if stderr.contains("worktrees")),
            "got {err:?}"
        );
    }

    #[test]
    fn only_the_value_one_keeps_the_fixture() {
        assert!(FixtureOptions::from_var(Some("1")).keep);
        for value in [None, Some(""), Some("0"), Some("true"), Some("11")] {
            assert!(!FixtureOptions::from_var(value).keep, "{value:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_stub_is_an_executable_first_on_path() {
        let spec = FixtureSpec {
            kind: RepoKind::NotGit,
            root_subdir: None,
            steps: vec![Step::Stub {
                name: "gh".into(),
                script: "#!/bin/sh\necho stubbed \"$*\"\n".into(),
            }],
        };
        let fixture = Fixture::build_with(&spec, FixtureOptions::default()).expect("build");
        let out = Command::new("sh")
            .args(["-c", "gh pr view"])
            .env_clear()
            .envs(fixture.env())
            .output()
            .expect("sh");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "stubbed pr view\n");
        let env = fixture.env();
        let path = env.iter().find(|(k, _)| k == "PATH").expect("PATH");
        assert!(path.1.starts_with(&path_str(&fixture.bin())));
    }

    #[test]
    fn a_stub_name_cannot_leave_the_bin_directory() {
        for name in ["", "a/b", "..\\x"] {
            let spec = FixtureSpec {
                kind: RepoKind::NotGit,
                root_subdir: None,
                steps: vec![Step::Stub {
                    name: name.into(),
                    script: String::new(),
                }],
            };
            assert!(
                Fixture::build_with(&spec, FixtureOptions::default()).is_err(),
                "{name:?}"
            );
        }
    }

    #[test]
    fn an_origin_step_adds_a_local_bare_remote_with_the_pushed_branch_as_its_head() {
        let spec = FixtureSpec {
            kind: RepoKind::Git,
            root_subdir: None,
            steps: vec![
                commit_step(),
                Step::Origin {
                    branches: vec!["main".into()],
                },
            ],
        };
        let fixture = Fixture::build_with(&spec, FixtureOptions::default()).expect("build");
        let url = fixture
            .git(&["remote", "get-url", "origin"])
            .expect("remote");
        assert_eq!(url, path_str(&fixture.base().join("origin.git")));
        let head = fixture
            .git(&["symbolic-ref", "refs/remotes/origin/HEAD"])
            .expect("head");
        assert_eq!(head, "refs/remotes/origin/main");
        assert!(fixture.base().join("origin.git").join("HEAD").is_file());
    }

    #[test]
    fn a_bare_fixture_rejects_an_origin_step() {
        let spec = FixtureSpec {
            kind: RepoKind::Bare,
            root_subdir: None,
            steps: vec![
                commit_step(),
                Step::Origin {
                    branches: Vec::new(),
                },
            ],
        };
        assert!(Fixture::build_with(&spec, FixtureOptions::default()).is_err());
    }
}
