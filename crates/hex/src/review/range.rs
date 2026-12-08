//! One reviewed range and its diff (`review.py` `class Range` and `# --- the diff`).

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::gitio::{disk, git_out, heads, ls_files, resolve, show, under, worktree_paths};
use super::ident::{sha_prefix, shown};
use crate::py;
use crate::report::Refusal;

/// Bytes of one untracked file in a `--worktree` range.
const UNTRACKED_FILE_MAX: u64 = 1 << 20;
/// Bytes of all untracked files in it together.
const UNTRACKED_TOTAL_MAX: u64 = 8 << 20;

static HUNK_RE: LazyLock<Regex> =
    LazyLock::new(|| py::re(r"^@@ -([0-9]+)(?:,([0-9]+))? \+([0-9]+)(?:,([0-9]+))? @@"));

/// One line of a hunk. A removed line's `new_no` is the position it was removed at; a `\` line has neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DiffLine {
    /// `' '`, `+`, `-` or `\`.
    pub(super) kind: char,
    /// The text after the kind character.
    pub(super) text: String,
    pub(super) old_no: usize,
    pub(super) new_no: usize,
}

/// A hunk: its header and body lines verbatim, and its parsed lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hunk {
    pub(super) raw: Vec<String>,
    pub(super) old_start: usize,
    pub(super) new_start: usize,
    pub(super) lines: Vec<DiffLine>,
}

/// One changed file of a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DiffFile {
    /// The `--name-status` letter: `A`, `M`, `D`, `R`, `C`, `T`.
    pub(super) status: char,
    pub(super) old: String,
    pub(super) new: String,
    /// The old path of a deletion, else the new one.
    pub(super) path: String,
    pub(super) hunks: Vec<Hunk>,
    pub(super) binary: bool,
    pub(super) ins: usize,
    pub(super) del: usize,
    /// The file's slice of the patch, newline-terminated.
    pub(super) chunk: String,
}

/// The counts of a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stats {
    pub(super) files: usize,
    pub(super) insertions: usize,
    pub(super) deletions: usize,
    pub(super) lines: usize,
    pub(super) empty: bool,
}

/// The `git diff` argv of a range: `diff <flags> --end-of-options <base> [<head>] --`.
fn diff_args<'a>(base: &'a str, head: Option<&'a str>, flags: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["diff"];
    args.extend_from_slice(flags);
    args.push("--end-of-options");
    args.push(base);
    args.extend(head);
    args.push("--");
    args
}

/// Parses one file's patch chunk into hunks and a binary flag.
fn parse_chunk(chunk: &str) -> (Vec<Hunk>, bool) {
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut binary = false;
    let (mut old_no, mut new_no) = (0, 0);
    for raw in chunk.split('\n') {
        if let Some(caps) = HUNK_RE.captures(raw) {
            let num = |i: usize| caps.get(i).map_or(0, |m| m.as_str().parse().unwrap_or(0));
            let (old_start, new_start) = (num(1), num(3));
            hunks.push(Hunk {
                raw: vec![raw.to_owned()],
                old_start,
                new_start,
                lines: Vec::new(),
            });
            (old_no, new_no) = (old_start, new_start);
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            binary =
                binary || raw.starts_with("Binary files ") || raw.starts_with("GIT binary patch");
            continue;
        };
        let Some(kind) = raw.chars().next().filter(|c| " +-\\".contains(*c)) else {
            continue;
        };
        hunk.raw.push(raw.to_owned());
        let text = raw.strip_prefix(kind).unwrap_or_default().to_owned();
        let (old, new) = match kind {
            '+' => (0, new_no),
            '-' | ' ' => (old_no, new_no),
            _ => (0, 0),
        };
        match kind {
            '+' => new_no += 1,
            '-' => old_no += 1,
            ' ' => {
                old_no += 1;
                new_no += 1;
            }
            _ => {}
        }
        hunk.lines.push(DiffLine {
            kind,
            text,
            old_no: old,
            new_no: new,
        });
    }
    (hunks, binary)
}

fn count(hunks: &[Hunk], kind: char) -> usize {
    hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter(|l| l.kind == kind)
        .count()
}

/// Cuts a patch before every line that starts `diff --git `.
fn split_chunks(patch: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = patch
        .match_indices("diff --git ")
        .map(|(at, _)| at)
        .filter(|&at| at == 0 || patch.get(..at).is_some_and(|before| before.ends_with('\n')))
        .collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    let ends = starts.iter().skip(1).copied().chain([patch.len()]);
    starts
        .iter()
        .zip(ends)
        .filter_map(|(&a, b)| patch.get(a..b))
        .filter(|c| !c.is_empty())
        .collect()
}

/// The reason an untracked file stays out of a `--worktree` range (decided by lstat alone, before anything
/// reads it) and its size.
fn untracked_check(top: &Path, path: &str) -> (Option<&'static str>, u64) {
    let full = top.join(path);
    let Ok(meta) = full.symlink_metadata() else {
        return (Some("unreadable"), 0);
    };
    if meta.is_symlink() {
        // git diffs the link text, not the target; one pointing out of the tree stays out
        let root = py::resolve(top);
        let real = py::resolve(&full);
        return if real == root || under(&root, &real) {
            (None, meta.len())
        } else {
            (Some("symlink outside work tree"), 0)
        };
    }
    if !meta.is_file() {
        return (Some("not a regular file"), 0);
    }
    let why = (meta.len() > UNTRACKED_FILE_MAX).then_some("over per-file cap");
    (why, meta.len())
}

/// Hash input of a path: its raw bytes where the platform has them (Python's `surrogateescape`).
fn path_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).to_vec()
    }
    #[cfg(not(unix))]
    {
        path.to_string_lossy().into_owned().into_bytes()
    }
}

/// One reviewed range: base sha and head sha (`None` = the work tree).
#[derive(Debug)]
pub(super) struct Range {
    pub(super) top: PathBuf,
    pub(super) base: String,
    pub(super) head: Option<String>,
    files: OnceCell<Vec<DiffFile>>,
    patch: RefCell<String>,
    head_cache: RefCell<HashMap<String, Option<String>>>,
    base_cache: RefCell<HashMap<String, Option<String>>>,
    wt: RefCell<Option<HashSet<String>>>,
    /// `(raw path, reason)` of the untracked files left out of a `--worktree` range, once planned.
    skipped: RefCell<Vec<(String, String)>>,
    /// The untracked files kept, in order.
    take: RefCell<Option<Vec<String>>>,
}

impl Range {
    pub(super) fn new(top: &Path, base: String, head: Option<String>) -> Self {
        Self {
            top: top.to_owned(),
            base,
            head,
            files: OnceCell::new(),
            patch: RefCell::new(String::new()),
            head_cache: RefCell::default(),
            base_cache: RefCell::default(),
            wt: RefCell::default(),
            skipped: RefCell::default(),
            take: RefCell::default(),
        }
    }

    /// The range of `base_ref..head` (or the work tree with `worktree`).
    ///
    /// # Errors
    /// A refusal when the head or the base is not a commit.
    pub(super) fn make(
        top: &Path,
        worktree: bool,
        head: Option<&str>,
        base_ref: &str,
    ) -> Result<Self, Refusal> {
        let (head, _) = heads(top, worktree, head)?;
        Ok(Self::new(top, resolve(top, base_ref)?, head))
    }

    /// The text of `path` at the head: from disk for the work tree.
    pub(super) fn head_text(&self, path: &str) -> Option<String> {
        if let Some(hit) = self.head_cache.borrow().get(path) {
            return hit.clone();
        }
        let text = if let Some(head) = &self.head {
            show(&self.top, head, path)
        } else {
            let listed = self
                .wt
                .borrow_mut()
                .get_or_insert_with(|| worktree_paths(&self.top))
                .contains(path);
            self.plan_untracked();
            let skip = self.skipped.borrow().iter().any(|(p, _)| p == path);
            (listed && !skip).then(|| disk(&self.top, path)).flatten()
        };
        self.head_cache
            .borrow_mut()
            .insert(path.to_owned(), text.clone());
        text
    }

    /// The text of `path` at the base.
    pub(super) fn base_text(&self, path: &str) -> Option<String> {
        if let Some(hit) = self.base_cache.borrow().get(path) {
            return hit.clone();
        }
        let text = show(&self.top, &self.base, path);
        self.base_cache
            .borrow_mut()
            .insert(path.to_owned(), text.clone());
        text
    }

    /// Decides, by lstat alone, which untracked files a `--worktree` range takes: the kept paths. The rest
    /// are in [`Range::skipped`]. Never reads a file, so it needs no base.
    pub(super) fn plan_untracked(&self) -> Vec<String> {
        if let Some(take) = self.take.borrow().as_ref() {
            return take.clone();
        }
        let listed = if self.head.is_none() {
            ls_files(&self.top, &["-o", "--exclude-standard"])
        } else {
            Vec::new()
        };
        let (mut take, mut skipped, mut total) = (Vec::new(), Vec::new(), 0);
        for path in listed {
            let (mut why, size) = untracked_check(&self.top, &path);
            if why.is_none() && total + size > UNTRACKED_TOTAL_MAX {
                why = Some("over total cap");
            }
            if let Some(reason) = why {
                skipped.push((path, reason.to_owned()));
            } else {
                total += size;
                take.push(path);
            }
        }
        *self.skipped.borrow_mut() = skipped;
        *self.take.borrow_mut() = Some(take.clone());
        take
    }

    /// The run directory name of this range: `<base12>-<head12>`, or `<base12>-worktree-<h8>` where h8
    /// hashes the work tree's top-level path, so two work trees never share one.
    pub(super) fn name(&self) -> String {
        let short = |s: &str| s.chars().take(12).collect::<String>();
        match &self.head {
            Some(head) if !head.is_empty() => format!("{}-{}", short(&self.base), short(head)),
            _ => {
                let real = py::resolve(&self.top);
                format!(
                    "{}-worktree-{}",
                    short(&self.base),
                    sha_prefix(&path_bytes(&real), 8)
                )
            }
        }
    }

    /// The changed files, loaded once.
    ///
    /// # Errors
    /// A refusal when git cannot diff the range.
    pub(super) fn files(&self) -> Result<&[DiffFile], Refusal> {
        if let Some(files) = self.files.get() {
            return Ok(files);
        }
        let loaded = self.load_diff()?;
        Ok(self.files.get_or_init(|| loaded))
    }

    /// The whole patch, untracked files included.
    ///
    /// # Errors
    /// A refusal when git cannot diff the range.
    pub(super) fn patch(&self) -> Result<String, Refusal> {
        self.files()?;
        Ok(self.patch.borrow().clone())
    }

    /// The counts of the range.
    ///
    /// # Errors
    /// A refusal when git cannot diff the range.
    pub(super) fn stats(&self) -> Result<Stats, Refusal> {
        let files = self.files()?;
        let insertions = files.iter().map(|f| f.ins).sum();
        let deletions = files.iter().map(|f| f.del).sum();
        Ok(Stats {
            files: files.len(),
            insertions,
            deletions,
            lines: insertions + deletions,
            empty: files.is_empty(),
        })
    }

    /// The `(raw path, reason)` pairs of the untracked files left out, once the diff is loaded.
    ///
    /// # Errors
    /// A refusal when git cannot diff the range.
    pub(super) fn skipped(&self) -> Result<Vec<(String, String)>, Refusal> {
        self.files()?;
        Ok(self.skipped.borrow().clone())
    }

    /// The skipped files as listed in a result: `[{"path", "reason"}]`.
    ///
    /// # Errors
    /// A refusal when git cannot diff the range.
    pub(super) fn skipped_json(&self) -> Result<Vec<Value>, Refusal> {
        Ok(self
            .skipped()?
            .iter()
            .map(|(path, reason)| json!({"path": shown(path), "reason": reason}))
            .collect())
    }

    fn diff_failed(&self) -> Refusal {
        Refusal::new(
            format!("git diff failed for {}", self.name()),
            "check that both revisions exist",
        )
    }

    fn load_diff(&self) -> Result<Vec<DiffFile>, Refusal> {
        let (base, head) = (self.base.as_str(), self.head.as_deref());
        let flags = ["--name-status", "-z", "-M", "--no-ext-diff"];
        let (code, names) = git_out(&self.top, &diff_args(base, head, &flags));
        if code != 0 {
            return Err(self.diff_failed());
        }
        let flags = ["--no-color", "--no-ext-diff", "--no-textconv", "-M", "-U3"];
        let (code, patch) = git_out(&self.top, &diff_args(base, head, &flags));
        if code != 0 {
            return Err(self.diff_failed());
        }
        let mut files = tracked_files(&names, &split_chunks(&patch));
        *self.patch.borrow_mut() = patch;
        if self.head.is_none() {
            // the work tree also holds untracked, not-ignored files: added files, the index untouched
            for path in self.plan_untracked() {
                if let Some(file) = self.untracked_file(&path) {
                    files.push(file);
                }
            }
        }
        Ok(files)
    }

    /// An untracked file as an added file; appends its diff to the patch.
    fn untracked_file(&self, path: &str) -> Option<DiffFile> {
        let args = [
            "diff",
            "--no-index",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-U3",
            "--",
            "/dev/null",
            path,
        ];
        let (code, out) = git_out(&self.top, &args);
        if code != 0 && code != 1 {
            self.skipped
                .borrow_mut()
                .push((path.to_owned(), "unreadable".to_owned()));
        }
        if (code != 0 && code != 1) || out.is_empty() {
            return None;
        }
        let text = if out.ends_with('\n') { out } else { out + "\n" };
        let (hunks, binary) = parse_chunk(&text);
        let mut whole = self.patch.borrow_mut();
        if !whole.is_empty() && !whole.ends_with('\n') {
            whole.push('\n');
        }
        whole.push_str(&text);
        Some(DiffFile {
            status: 'A',
            old: path.to_owned(),
            new: path.to_owned(),
            path: path.to_owned(),
            ins: count(&hunks, '+'),
            del: 0,
            hunks,
            binary,
            chunk: text,
        })
    }
}

/// The tracked files of a `--name-status -z` listing, each with its chunks of the patch (two for a type
/// change).
fn tracked_files(names: &str, chunks: &[&str]) -> Vec<DiffFile> {
    let toks: Vec<&str> = names.split('\0').collect();
    let tok = |i: usize| toks.get(i).copied().unwrap_or_default().to_owned();
    let (mut files, mut at, mut chunk_at) = (Vec::new(), 0, 0);
    while toks.get(at).is_some_and(|t| !t.is_empty()) {
        let status = toks.get(at).and_then(|t| t.chars().next()).unwrap_or('M');
        let (old, new, used) = if matches!(status, 'R' | 'C') {
            (tok(at + 1), tok(at + 2), 3)
        } else {
            (tok(at + 1), tok(at + 1), 2)
        };
        at += used;
        let take = if status == 'T' { 2 } else { 1 };
        let mine: Vec<&str> = chunks.iter().skip(chunk_at).take(take).copied().collect();
        chunk_at += take;
        let (mut hunks, mut binary) = (Vec::new(), false);
        for c in &mine {
            let (h, b) = parse_chunk(c);
            hunks.extend(h);
            binary = binary || b;
        }
        let chunk = mine
            .iter()
            .map(|c| {
                if c.ends_with('\n') {
                    (*c).to_owned()
                } else {
                    format!("{c}\n")
                }
            })
            .collect();
        files.push(DiffFile {
            status,
            path: if status == 'D' {
                old.clone()
            } else {
                new.clone()
            },
            old,
            new,
            ins: count(&hunks, '+'),
            del: count(&hunks, '-'),
            hunks,
            binary,
            chunk,
        });
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, g, init, put, repo};

    fn short(sha: &str) -> String {
        sha.chars().take(12).collect()
    }

    fn line(kind: char, text: &str, old_no: usize, new_no: usize) -> DiffLine {
        DiffLine {
            kind,
            text: text.to_owned(),
            old_no,
            new_no,
        }
    }

    #[test]
    fn a_chunk_parses_into_hunks_with_line_numbers() {
        let chunk = "diff --git a/x b/x\nindex 1..2\n--- a/x\n+++ b/x\n@@ -3,2 +3,3 @@ fn\n keep\n-gone\n+new\n+newer\n\\ No newline at end of file\n@@ -20 +21 @@\n-z\n+y\n";
        let (hunks, binary) = parse_chunk(chunk);
        assert!(!binary);
        assert_eq!(hunks.len(), 2);
        let first = hunks.first().expect("hunk");
        assert_eq!((first.old_start, first.new_start), (3, 3));
        assert_eq!(
            first.raw.first().map(String::as_str),
            Some("@@ -3,2 +3,3 @@ fn")
        );
        assert_eq!(first.raw.len(), 6);
        assert_eq!(
            first.lines,
            [
                line(' ', "keep", 3, 3),
                line('-', "gone", 4, 4),
                line('+', "new", 0, 4),
                line('+', "newer", 0, 5),
                line('\\', " No newline at end of file", 0, 0),
            ]
        );
        let second = hunks.get(1).expect("hunk");
        assert_eq!((second.old_start, second.new_start), (20, 21));
        assert_eq!(count(&hunks, '+'), 3);
        assert_eq!(count(&hunks, '-'), 2);
    }

    #[test]
    fn a_binary_chunk_is_flagged_and_a_line_outside_a_hunk_is_ignored() {
        assert_eq!(
            parse_chunk("diff --git a/b b/b\nBinary files a/b and b/b differ\n"),
            (Vec::new(), true)
        );
        assert!(parse_chunk("diff --git a/b b/b\nGIT binary patch\nliteral 1\n").1);
        let (hunks, binary) = parse_chunk("@@ -1 +1 @@\n+a\nBinary files x\n\n?odd\n");
        assert!(!binary, "a Binary line inside a hunk body is not a flag");
        assert_eq!(hunks.first().map(|h| h.lines.len()), Some(1));
    }

    #[test]
    fn a_patch_is_cut_before_each_diff_line_that_starts_a_line() {
        let patch = "diff --git a/1 b/1\n+diff --git a/x b/x\ndiff --git a/2 b/2\n-y\n";
        assert_eq!(
            split_chunks(patch),
            [
                "diff --git a/1 b/1\n+diff --git a/x b/x\n",
                "diff --git a/2 b/2\n-y\n"
            ]
        );
        assert_eq!(split_chunks(""), Vec::<&str>::new());
        assert_eq!(
            split_chunks("noise\ndiff --git a b\n"),
            ["noise\n", "diff --git a b\n"]
        );
    }

    #[test]
    fn diff_arguments_put_the_revisions_after_end_of_options() {
        assert_eq!(
            diff_args("B", Some("H"), &["-z"]),
            ["diff", "-z", "--end-of-options", "B", "H", "--"]
        );
        assert_eq!(
            diff_args("B", None, &[]),
            ["diff", "--end-of-options", "B", "--"]
        );
    }

    #[test]
    fn a_committed_range_lists_every_status_with_counts() {
        let dir = init();
        let p = dir.path();
        let body = "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\n";
        put(p, "mod.txt", "a\nb\n");
        put(p, "del.txt", "x\ny\n");
        put(p, "old.txt", body);
        let base = commit(p, "base");
        put(p, "mod.txt", "a\nB\nc\n");
        put(p, "new.txt", "n1\nn2\n");
        std::fs::remove_file(p.join("del.txt")).expect("rm");
        g(p, &["mv", "old.txt", "moved.txt"]);
        let head = commit(p, "head");
        let rng = Range::new(p, base.clone(), Some(head.clone()));
        let files = rng.files().expect("files");
        let mut got: Vec<(char, &str, &str, usize, usize)> = files
            .iter()
            .map(|f| (f.status, f.old.as_str(), f.new.as_str(), f.ins, f.del))
            .collect();
        got.sort_by_key(|t| t.2);
        assert_eq!(
            got,
            [
                ('D', "del.txt", "del.txt", 0, 2),
                ('M', "mod.txt", "mod.txt", 2, 1),
                ('R', "old.txt", "moved.txt", 0, 0),
                ('A', "new.txt", "new.txt", 2, 0),
            ]
            .to_vec()
        );
        assert!(
            files
                .iter()
                .filter(|f| f.status == 'D')
                .all(|f| f.path == "del.txt")
        );
        assert!(files.iter().all(|f| f.chunk.ends_with('\n') && !f.binary));
        let stats = rng.stats().expect("stats");
        assert_eq!(
            stats,
            Stats {
                files: 4,
                insertions: 4,
                deletions: 3,
                lines: 7,
                empty: false
            }
        );
        assert!(
            rng.patch()
                .expect("patch")
                .starts_with("diff --git a/del.txt")
        );
        assert_eq!(rng.name(), format!("{}-{}", short(&base), short(&head)));
        assert_eq!(rng.base_text("mod.txt").as_deref(), Some("a\nb\n"));
        assert_eq!(rng.head_text("mod.txt").as_deref(), Some("a\nB\nc\n"));
        assert_eq!(rng.head_text("del.txt"), None);
        assert_eq!(rng.skipped().expect("skipped"), []);
    }

    #[test]
    fn an_empty_range_has_no_files_and_a_bad_base_is_refused() {
        let (dir, first, second) = repo();
        let p = dir.path();
        let rng = Range::make(p, false, None, "HEAD").expect("range");
        let stats = rng.stats().expect("stats");
        assert_eq!((stats.files, stats.lines, stats.empty), (0, 0, true));
        assert_eq!(rng.patch().as_deref(), Ok(""));
        let rng = Range::make(p, false, Some(&second), "HEAD~1").expect("range");
        assert_eq!(rng.base, first);
        assert_eq!(rng.stats().expect("stats").insertions, 1);
        assert!(Range::make(p, false, None, "nope").is_err());
        assert!(Range::make(p, false, Some("nope"), "HEAD").is_err());
    }

    #[test]
    fn a_failing_diff_is_a_refusal_naming_the_range() {
        let (dir, first, _) = repo();
        let rng = Range::new(dir.path(), "0".repeat(40), Some(first));
        let refused = rng.files().expect_err("bad base");
        assert!(
            refused
                .error
                .starts_with("git diff failed for 000000000000-")
        );
        assert_eq!(refused.fix, "check that both revisions exist");
    }

    #[test]
    fn a_work_tree_range_adds_untracked_files_and_leaves_ignored_ones_out() {
        let (dir, _, second) = repo();
        let p = dir.path();
        put(p, ".gitignore", "skip.txt\n");
        put(p, "skip.txt", "ignored\n");
        put(p, "a.txt", "one\ntwo\nthree\n");
        put(p, "u.txt", "u1\nu2");
        let rng = Range::make(p, true, None, "HEAD").expect("range");
        assert_eq!(rng.head, None);
        let files = rng.files().expect("files");
        let got: Vec<(char, &str, usize)> = files
            .iter()
            .map(|f| (f.status, f.path.as_str(), f.ins))
            .collect();
        assert_eq!(
            got,
            [('M', "a.txt", 1), ('A', ".gitignore", 1), ('A', "u.txt", 2)]
        );
        let patch = rng.patch().expect("patch");
        assert!(
            patch.contains("diff --git a/u.txt b/u.txt\nnew file mode"),
            "{patch}"
        );
        assert!(patch.ends_with("\\ No newline at end of file\n"), "{patch}");
        assert!(!patch.contains("diff --git a/skip.txt"));
        assert_eq!(rng.head_text("u.txt").as_deref(), Some("u1\nu2"));
        assert_eq!(rng.head_text("a.txt").as_deref(), Some("one\ntwo\nthree\n"));
        assert_eq!(rng.head_text("skip.txt"), None);
        assert!(
            rng.name()
                .starts_with(&format!("{}-worktree-", short(&second)))
        );
        assert_eq!(rng.name().len(), 12 + "-worktree-".len() + 8);
        assert_eq!(rng.skipped().expect("skipped"), []);
        assert_eq!(rng.skipped_json().expect("json"), Vec::<Value>::new());
    }

    #[test]
    fn untracked_caps_skip_whole_files_and_list_why() {
        let (dir, _, _) = repo();
        let p = dir.path();
        let sparse = |name: &str, len: u64| {
            let f = std::fs::File::create(p.join(name)).expect("create");
            f.set_len(len).expect("len");
        };
        sparse("a-big", UNTRACKED_FILE_MAX + 1);
        for i in 0..8 {
            sparse(&format!("b-{i}"), UNTRACKED_FILE_MAX);
        }
        put(p, "c-late", "x");
        // A Windows file name cannot hold a quote.
        let quoted = cfg!(unix);
        if quoted {
            put(p, "bad\"name", "x");
        }
        let rng = Range::make(p, true, None, "HEAD").expect("range");
        let mut kept = rng.plan_untracked();
        kept.sort();
        let expect: Vec<String> = (0..8).map(|i| format!("b-{i}")).collect();
        assert_eq!(kept, expect);
        let mut skipped = vec![json!({"path": "a-big", "reason": "over per-file cap"})];
        if quoted {
            skipped.push(json!({"path": "bad?name", "reason": "over total cap"}));
        }
        skipped.push(json!({"path": "c-late", "reason": "over total cap"}));
        assert_eq!(rng.skipped_json().expect("json"), skipped);
        assert_eq!(rng.head_text("c-late"), None);
        let files = rng.files().expect("files");
        assert!(files.iter().all(|f| f.path.starts_with("b-")), "{files:?}");
    }

    #[cfg(unix)]
    #[test]
    fn untracked_checks_refuse_specials_and_links_out_of_the_tree() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().expect("tempdir");
        let p = dir.path();
        let outside = tempfile::tempdir().expect("tempdir");
        put(outside.path(), "t", "secret");
        put(p, "f", "hello");
        symlink(outside.path().join("t"), p.join("out")).expect("link");
        symlink("f", p.join("in")).expect("link");
        symlink(".", p.join("root")).expect("link");
        let fifo = std::process::Command::new("mkfifo")
            .arg(p.join("fifo"))
            .status()
            .expect("mkfifo");
        assert!(fifo.success());
        std::fs::create_dir(p.join("d")).expect("mkdir");
        assert_eq!(untracked_check(p, "f"), (None, 5));
        assert_eq!(
            untracked_check(p, "out"),
            (Some("symlink outside work tree"), 0)
        );
        assert_eq!(untracked_check(p, "in"), (None, 1));
        assert_eq!(untracked_check(p, "root").0, None);
        assert_eq!(untracked_check(p, "fifo"), (Some("not a regular file"), 0));
        assert_eq!(untracked_check(p, "d"), (Some("not a regular file"), 0));
        assert_eq!(untracked_check(p, "gone"), (Some("unreadable"), 0));
        let big = p.join("big");
        std::fs::File::create(&big)
            .expect("create")
            .set_len(UNTRACKED_FILE_MAX)
            .expect("len");
        assert_eq!(untracked_check(p, "big"), (None, UNTRACKED_FILE_MAX));
        std::fs::File::create(&big)
            .expect("create")
            .set_len(UNTRACKED_FILE_MAX + 1)
            .expect("len");
        assert_eq!(untracked_check(p, "big").0, Some("over per-file cap"));
        std::fs::set_permissions(p.join("f"), std::fs::Permissions::from_mode(0o000))
            .expect("chmod");
        // lstat decides, so an unreadable regular file passes here and is skipped when git cannot read it
        assert_eq!(untracked_check(p, "f"), (None, 5));
    }

    #[cfg(unix)]
    #[test]
    fn an_untracked_file_git_cannot_read_is_skipped_as_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, _, _) = repo();
        let p = dir.path();
        put(p, "locked", "x");
        put(p, "open", "y");
        std::fs::set_permissions(p.join("locked"), std::fs::Permissions::from_mode(0o000))
            .expect("chmod");
        if std::fs::read(p.join("locked")).is_ok() {
            return; // running as root: nothing is unreadable
        }
        let rng = Range::make(p, true, None, "HEAD").expect("range");
        let paths: Vec<&str> = rng
            .files()
            .expect("files")
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(paths, ["open"]);
        assert_eq!(
            rng.skipped().expect("skipped"),
            [("locked".to_owned(), "unreadable".to_owned())]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_type_change_takes_two_chunks_of_the_patch() {
        let dir = init();
        let p = dir.path();
        put(p, "f", "text\n");
        put(p, "g", "other\n");
        let base = commit(p, "base");
        std::fs::remove_file(p.join("f")).expect("rm");
        std::os::unix::fs::symlink("g", p.join("f")).expect("link");
        let head = commit(p, "head");
        let rng = Range::new(p, base, Some(head));
        let files = rng.files().expect("files");
        assert_eq!(files.len(), 1);
        let file = files.first().expect("file");
        assert_eq!((file.status, file.path.as_str()), ('T', "f"));
        assert!(file.chunk.contains("deleted file mode") && file.chunk.contains("new file mode"));
        assert_eq!((file.ins, file.del), (1, 1));
    }

    #[test]
    fn a_name_status_listing_with_a_short_token_list_does_not_panic() {
        let files = tracked_files("R100\0only-old", &[]);
        assert_eq!(files.len(), 1);
        assert_eq!(files.first().map(|f| f.new.as_str()), Some(""));
        assert_eq!(tracked_files("", &[]).len(), 0);
    }
}
