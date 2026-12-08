//! Git calls, revision resolution and the review store's file writes (`review.py` `# --- git`).

use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use tempfile::Builder;

use super::ident::ref_ok;
use crate::report::Refusal;
use crate::state::dossier::bounded;
use crate::{git, py};

/// A full object name: 40 to 64 lower-case hex digits.
static SHA_RE: LazyLock<Regex> = LazyLock::new(|| py::re(r"^[0-9a-f]{40,64}$"));

/// `(exit code, stdout)` of `git -C top --no-optional-locks -c core.quotepath=off <args>`.
pub(super) fn git_out(top: &Path, args: &[&str]) -> (i32, String) {
    let mut full = vec!["--no-optional-locks", "-c", "core.quotepath=off"];
    full.extend_from_slice(args);
    let out = git::run(top, &full);
    (out.code, out.stdout)
}

/// The work tree's top level.
///
/// # Errors
/// A refusal when `root` is not inside a git work tree.
pub(super) fn top(root: &Path) -> Result<PathBuf, Refusal> {
    git::toplevel(root).ok_or_else(|| {
        Refusal::new(
            format!(
                "{} is not inside a git work tree",
                bounded(&root.to_string_lossy())
            ),
            "run it from a repository",
        )
    })
}

fn bad_rev(text: &str) -> Refusal {
    let shown = if ref_ok(text) {
        text.to_owned()
    } else {
        bounded(text)
    };
    Refusal::new(
        format!("{shown} is not a valid revision"),
        "pass a branch, tag or commit id of this repository",
    )
}

/// The commit `text` names.
///
/// # Errors
/// A refusal when `text` is not a plain revision or does not name a commit.
pub(super) fn resolve(top: &Path, text: &str) -> Result<String, Refusal> {
    if !ref_ok(text) {
        return Err(bad_rev(text));
    }
    let spec = format!("{text}^{{commit}}");
    let (code, out) = git_out(
        top,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ],
    );
    let sha = py::py_strip(&out);
    if code != 0 || !SHA_RE.is_match(sha) {
        return Err(bad_rev(text));
    }
    Ok(sha.to_owned())
}

/// True when `a` is an ancestor of `b`.
pub(super) fn is_ancestor(top: &Path, a: &str, b: &str) -> bool {
    git_out(
        top,
        &["merge-base", "--is-ancestor", "--end-of-options", a, b],
    )
    .0 == 0
}

/// The merge base of `a` and `b`.
///
/// # Errors
/// A refusal when the two share no history.
pub(super) fn merge_base(top: &Path, a: &str, b: &str) -> Result<String, Refusal> {
    let (code, out) = git_out(top, &["merge-base", "--end-of-options", a, b]);
    let sha = py::py_strip(&out);
    if code != 0 || !SHA_RE.is_match(sha) {
        let short = |s: &str| s.chars().take(12).collect::<String>();
        return Err(Refusal::new(
            format!("{} and {} share no history", short(a), short(b)),
            "pick a base on this branch's history",
        ));
    }
    Ok(sha.to_owned())
}

/// The git common directory, one per repository across its work trees.
fn common(top: &Path) -> Result<PathBuf, Refusal> {
    let (code, out) = git_out(
        top,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let dir = py::py_strip(&out);
    if code != 0 || dir.is_empty() {
        return Err(Refusal::new(
            "cannot find the git common directory",
            "use git 2.31 or newer",
        ));
    }
    Ok(git::native_path(dir))
}

/// `<git common dir>/hex/review`, where every verb writes.
///
/// # Errors
/// A refusal when git cannot name the common directory.
pub(super) fn review_dir(top: &Path) -> Result<PathBuf, Refusal> {
    Ok(common(top)?.join("hex").join("review"))
}

/// Writes `data` over `path` through a `.goal-` temp file beside it, keeping the old file's mode. The temp
/// name stays short, so a ledger key at its 240-character cap stays under the file name limit.
fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    // tempfile renames with a raw `MoveFileExW`, which refuses a path over MAX_PATH unless it is
    // verbatim: a ledger key near its cap would fail to write.
    let verbatim = parent
        .filter(|_| cfg!(windows))
        .and_then(|dir| dir.canonicalize().ok())
        .zip(path.file_name())
        .map(|(dir, name)| dir.join(name));
    let path = verbatim.as_deref().unwrap_or(path);
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    let mut temp = Builder::new()
        .prefix(".goal-")
        .tempfile_in(parent.unwrap_or_else(|| Path::new(".")))?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    if let Ok(old) = std::fs::metadata(path) {
        temp.as_file().set_permissions(old.permissions())?;
    }
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Writes one file by temp file and rename; a directory that vanished under the write is made again, once.
///
/// # Errors
/// The I/O error of the write that failed twice.
pub(super) fn put(path: &Path, data: &[u8]) -> io::Result<()> {
    let attempt = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        replace(path, data)
    };
    match attempt() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => attempt(),
        other => other,
    }
}

/// An I/O error as Python's `OSError` prints it: `[Errno N] text: 'path'`.
pub(super) fn os_text(error: &io::Error, path: &Path) -> String {
    let text = error.to_string();
    let text = text.split(" (os error").next().unwrap_or(&text);
    match error.raw_os_error() {
        Some(code) => format!(
            "[Errno {code}] {text}: {}",
            py::repr(&path.to_string_lossy())
        ),
        None => text.to_owned(),
    }
}

/// `cannot write: ...` for a failed write of `path`.
pub(super) fn write_refusal(error: &io::Error, path: &Path) -> Refusal {
    Refusal::new(
        format!("cannot write: {}", os_text(error, path)),
        "check the permissions of the git directory",
    )
}

/// Python's `json.dumps(value, indent=2)`: every character outside space to `~` escaped as UTF-16 units.
pub(super) fn dumps(value: &Value) -> String {
    crate::py::json_dumps(value, Some(2))
}

/// Writes `value` as [`dumps`] plus a newline through [`put`].
///
/// # Errors
/// The I/O error of the write.
pub(super) fn write_json(path: &Path, value: &Value) -> io::Result<()> {
    let mut text = dumps(value);
    text.push('\n');
    put(path, text.as_bytes())
}

/// The head of a range: `None` for the work tree, and the commit the range stands on.
///
/// # Errors
/// A refusal when `head` (default `HEAD`) is not a commit.
pub(super) fn heads(
    top: &Path,
    worktree: bool,
    head: Option<&str>,
) -> Result<(Option<String>, String), Refusal> {
    if worktree {
        return Ok((None, resolve(top, "HEAD")?));
    }
    let sha = resolve(top, head.filter(|h| !h.is_empty()).unwrap_or("HEAD"))?;
    Ok((Some(sha.clone()), sha))
}

/// A path read from a diff is repo-relative: never absolute, never `..`, never a NUL.
pub(super) fn use_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.split('/').any(|part| part == "..")
        && !path.contains('\0')
}

/// `git show <sha>:<path>`, `None` for a path not to be used or not in that commit.
pub(super) fn show(top: &Path, sha: &str, path: &str) -> Option<String> {
    if !use_path(path) {
        return None;
    }
    let spec = format!("{sha}:{path}");
    let (code, out) = git_out(top, &["show", "--end-of-options", &spec]);
    (code == 0).then_some(out)
}

/// Repo-relative paths from `git ls-files -z`; never a directory entry (a nested repository).
pub(super) fn ls_files(top: &Path, flags: &[&str]) -> Vec<String> {
    let mut args = vec!["ls-files", "-z"];
    args.extend_from_slice(flags);
    let (code, out) = git_out(top, &args);
    if code != 0 {
        return Vec::new();
    }
    out.split('\0')
        .filter(|p| !p.is_empty() && !p.ends_with('/'))
        .map(str::to_owned)
        .collect()
}

/// The paths a `--worktree` range may read from disk: tracked, or untracked and not ignored.
pub(super) fn worktree_paths(top: &Path) -> HashSet<String> {
    let mut paths: HashSet<String> = ls_files(top, &[]).into_iter().collect();
    paths.extend(ls_files(top, &["-o", "--exclude-standard"]));
    paths
}

/// True when `real` lies under `root` by Python's `real.startswith(root + os.sep)`.
pub(super) fn under(root: &Path, real: &Path) -> bool {
    let prefix = format!("{}{MAIN_SEPARATOR}", root.to_string_lossy());
    real.to_string_lossy().starts_with(&prefix)
}

/// A work tree file's text, `None` for a path not to be used, under `.git/`, a symlink, a non-file or a path
/// that resolves outside the tree. Undecodable bytes are replaced.
pub(super) fn disk(top: &Path, path: &str) -> Option<String> {
    if !use_path(path) || path.split('/').any(|part| part == ".git") {
        return None;
    }
    let full = top.join(path);
    let real = py::resolve(&full);
    let is_link = full.symlink_metadata().is_ok_and(|m| m.is_symlink());
    if is_link || !full.is_file() || !under(&py::resolve(top), &real) {
        return None;
    }
    let bytes = std::fs::read(&full).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::repo;

    #[test]
    fn dumps_escapes_del_and_prints_floats_like_python() {
        let text = dumps(&serde_json::json!({"s": "\u{7f}", "f": 1e-7}));
        assert_eq!(text, "{\n  \"s\": \"\\u007f\",\n  \"f\": 1e-07\n}");
    }

    #[test]
    fn a_revision_resolves_to_its_commit_and_a_bad_one_is_refused() {
        let (dir, first, second) = repo();
        let p = dir.path();
        assert_eq!(resolve(p, "HEAD").as_deref(), Ok(second.as_str()));
        assert_eq!(resolve(p, "HEAD~1").as_deref(), Ok(first.as_str()));
        assert_eq!(resolve(p, "main").as_deref(), Ok(second.as_str()));
        let missing = resolve(p, "nope").expect_err("unknown ref");
        assert_eq!(missing.error, "nope is not a valid revision");
        assert_eq!(
            missing.fix,
            "pass a branch, tag or commit id of this repository"
        );
        let odd = resolve(p, "a b\"c").expect_err("odd ref");
        assert_eq!(odd.error, "\"a b'c\" is not a valid revision");
        assert!(resolve(p, "--all").is_err());
    }

    #[test]
    fn ancestry_and_the_merge_base_follow_history() {
        let (dir, first, second) = repo();
        let p = dir.path();
        assert!(is_ancestor(p, &first, &second));
        assert!(!is_ancestor(p, &second, &first));
        assert_eq!(
            merge_base(p, &first, &second).as_deref(),
            Ok(first.as_str())
        );
        let refused = merge_base(p, "0123456789abcdef-long", "x").expect_err("no history");
        assert_eq!(refused.error, "0123456789ab and x share no history");
    }

    #[test]
    fn the_review_directory_is_under_the_common_git_dir() {
        let (dir, _, _) = repo();
        let review = review_dir(&top(dir.path()).expect("top")).expect("dir");
        assert!(review.ends_with(".git/hex/review"), "{}", review.display());
        let outside = tempfile::tempdir().expect("tempdir");
        std::fs::write(outside.path().join(".git"), "gitdir: /no/such/gitdir\n").expect("write");
        let refused = top(outside.path()).expect_err("not a repository");
        assert!(refused.error.ends_with("is not inside a git work tree"));
        assert_eq!(refused.fix, "run it from a repository");
    }

    #[test]
    fn a_worktree_head_has_no_sha_and_a_named_head_resolves() {
        let (dir, first, second) = repo();
        let p = dir.path();
        assert_eq!(heads(p, true, Some("nope")), Ok((None, second.clone())));
        assert_eq!(heads(p, false, None), Ok((Some(second.clone()), second)));
        assert_eq!(heads(p, false, Some("")), heads(p, false, None));
        assert_eq!(
            heads(p, false, Some("HEAD~1")),
            Ok((Some(first.clone()), first))
        );
        assert!(heads(p, false, Some("nope")).is_err());
    }

    #[test]
    fn show_and_use_path_refuse_unsafe_paths() {
        let (dir, first, _) = repo();
        let p = dir.path();
        assert_eq!(show(p, &first, "a.txt").as_deref(), Some("one\n"));
        assert_eq!(show(p, &first, "missing"), None);
        for bad in ["", "/a.txt", "../a.txt", "x/../a.txt", "a\0b"] {
            assert!(!use_path(bad), "{bad:?}");
            assert_eq!(show(p, &first, bad), None);
        }
        assert!(use_path("a/..b"));
    }

    #[test]
    fn ls_files_lists_tracked_and_untracked_but_not_ignored() {
        let (dir, _, _) = repo();
        let p = dir.path();
        std::fs::write(p.join(".gitignore"), "skip.txt\n").expect("write");
        std::fs::write(p.join("skip.txt"), "x").expect("write");
        std::fs::write(p.join("new.txt"), "x").expect("write");
        assert_eq!(ls_files(p, &[]), ["a.txt"]);
        assert_eq!(
            ls_files(p, &["-o", "--exclude-standard"]),
            [".gitignore", "new.txt"]
        );
        let all = worktree_paths(p);
        assert!(all.contains("a.txt") && all.contains("new.txt") && !all.contains("skip.txt"));
    }

    #[test]
    fn disk_reads_files_and_refuses_git_links_and_escapes() {
        let (dir, _, _) = repo();
        let p = dir.path();
        assert_eq!(disk(p, "a.txt").as_deref(), Some("one\ntwo\n"));
        assert_eq!(disk(p, "missing"), None);
        assert_eq!(disk(p, ".git/config"), None);
        assert_eq!(disk(p, "../x"), None);
        std::fs::write(p.join("bin"), [0x61, 0xff, 0x62]).expect("write");
        assert_eq!(disk(p, "bin").as_deref(), Some("a\u{fffd}b"));
        #[cfg(unix)]
        {
            let elsewhere = tempfile::tempdir().expect("tempdir");
            std::fs::write(elsewhere.path().join("t"), "secret").expect("write");
            std::os::unix::fs::symlink(elsewhere.path().join("t"), p.join("link")).expect("link");
            assert_eq!(disk(p, "link"), None);
            std::os::unix::fs::symlink("a.txt", p.join("inner")).expect("link");
            assert_eq!(disk(p, "inner"), None);
        }
    }

    #[test]
    fn put_makes_the_directory_and_replaces_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a/b/c.json");
        put(&path, b"one").expect("create");
        put(&path, b"two").expect("replace");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "two");
    }

    #[test]
    fn json_is_indented_two_with_a_newline_and_ascii_escapes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("x/l.json");
        let value = serde_json::json!({"v": 1, "s": "é\u{1f600}\u{7f}", "e": [], "o": {}});
        write_json(&path, &value).expect("write");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "{\n  \"v\": 1,\n  \"s\": \"\\u00e9\\ud83d\\ude00\\u007f\",\n  \"e\": [],\n  \"o\": {}\n}\n"
        );
    }
}
