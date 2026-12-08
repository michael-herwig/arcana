//! Throwaway repositories for the review unit tests.

use std::path::Path;

use crate::{git, py};

/// Runs git in `dir`, asserting success; returns stdout.
pub(super) fn g(dir: &Path, args: &[&str]) -> String {
    let out = git::run(dir, args);
    assert!(out.success(), "{args:?}: {}", out.stderr);
    out.stdout
}

/// An empty repository on `main` with a committer set.
pub(super) fn init() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    g(dir.path(), &["init", "-q", "-b", "main"]);
    g(dir.path(), &["config", "user.email", "t@example.com"]);
    g(dir.path(), &["config", "user.name", "t"]);
    g(dir.path(), &["config", "commit.gpgsign", "false"]);
    dir
}

/// Writes `text` to `name` under `dir`, creating parent directories.
pub(super) fn put(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, text).expect("write");
}

/// Commits everything and returns the new HEAD.
pub(super) fn commit(dir: &Path, message: &str) -> String {
    g(dir, &["add", "-A"]);
    g(dir, &["commit", "-q", "-m", message]);
    py::py_strip(&g(dir, &["rev-parse", "HEAD"])).to_owned()
}

/// A repository with two commits on `main` touching `a.txt`; returns it and both SHAs.
pub(super) fn repo() -> (tempfile::TempDir, String, String) {
    let dir = init();
    put(dir.path(), "a.txt", "one\n");
    let first = commit(dir.path(), "one");
    put(dir.path(), "a.txt", "one\ntwo\n");
    let second = commit(dir.path(), "two");
    (dir, first, second)
}
