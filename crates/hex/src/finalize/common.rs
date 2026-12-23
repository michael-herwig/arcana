//! What every `finalize` verb shares: halt and usage shapes, git reads and the
//! echo of untrusted text.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::git;
use crate::py::{py_strip, re, repr, splitlines};

/// A verb's JSON answer.
pub(crate) type Res = Map<String, Value>;

/// A bad argument value: exit 2 with `Error: <text>`.
#[derive(Debug)]
pub(crate) struct Usage(pub(crate) String);

static CONTROL_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[\x00-\x1f\x7f]+"));
static IDENT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(.*?<[^>]*>)"));

/// Python's `str()` of a JSON scalar, for text lines built from a result.
pub(crate) fn text_of(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_owned(),
        Some(Value::Bool(true)) => "True".to_owned(),
        Some(Value::Bool(false)) => "False".to_owned(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// An optional text as Python's `%s` prints it.
pub(crate) fn opt(value: Option<&str>) -> String {
    value.map_or_else(|| "None".to_owned(), str::to_owned)
}

/// The text of `value` when it is a non-empty string (Python truthiness).
pub(crate) fn truthy_str(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn block(prefix: &str, lines: &[&str]) -> String {
    let pad = " ".repeat(prefix.len());
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| format!("{}{line}", if i == 0 { prefix } else { &pad }))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The `Error:` text of a halt, continuation lines aligned under the first.
pub(crate) fn error(lines: &[&str]) -> String {
    block("Error: ", lines)
}

/// The `Fix:` text of a halt.
pub(crate) fn fix(lines: &[&str]) -> String {
    block("Fix:   ", lines)
}

/// A halt result: `ok` false, the command, `extra` keys, then the halt.
pub(crate) fn halt(
    cmd: &str,
    id: &str,
    error: String,
    fix: String,
    extra: &[(&str, Value)],
) -> Res {
    let mut res = Res::new();
    res.insert("ok".into(), json!(false));
    res.insert("command".into(), json!(format!("finalize {cmd}")));
    for (key, value) in extra {
        res.insert((*key).into(), value.clone());
    }
    res.insert("halt".into(), halt_object(id, error, fix));
    res
}

/// The `halt` member of a result.
pub(crate) fn halt_object(id: &str, error: String, fix: String) -> Value {
    let mut halt = Map::new();
    halt.insert("id".into(), Value::String(id.to_owned()));
    halt.insert("error".into(), Value::String(error));
    halt.insert("fix".into(), Value::String(fix));
    Value::Object(halt)
}

/// The halt every verb answers on a detached HEAD.
pub(crate) fn detached(cmd: &str, error_line: &str, fix_line: &str) -> Res {
    halt(cmd, "detached", error(&[error_line]), fix(&[fix_line]), &[])
}

/// Finalize's untrusted-text echo: quoted, bounded, one line.
pub(crate) fn echo(text: &str) -> String {
    let flat = CONTROL_RE.replace_all(text, " ").replace('"', "'");
    let flat = py_strip(&flat);
    if flat.chars().count() > 120 {
        let head: String = flat.chars().take(120).collect();
        format!("\"{head}…\"")
    } else {
        format!("\"{flat}\"")
    }
}

/// Full sha of a revision, or `None`.
pub(crate) fn rev(root: &Path, revision: &str) -> Option<String> {
    let out = git::run(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{revision}^{{commit}}"),
        ],
    );
    let sha = py_strip(&out.stdout);
    (out.success() && !sha.is_empty()).then(|| sha.to_owned())
}

/// True when `name` is a usable branch or target name.
pub(crate) fn valid_branch(root: &Path, name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("@{")
        && name != "HEAD"
        && git::run(root, &["check-ref-format", "--branch", name]).success()
}

/// `name` when valid, else the spine's `ValueError` text.
pub(crate) fn need_branch(root: &Path, name: &str, what: &str) -> Result<(), Usage> {
    if valid_branch(root, name) {
        Ok(())
    } else {
        Err(Usage(format!("invalid {what} name: {}", repr(name))))
    }
}

/// The branch a rebase in progress is rewriting (HEAD is detached), else `None`.
fn rebase_branch(root: &Path) -> Option<String> {
    for dir in ["rebase-merge", "rebase-apply"] {
        let out = git::run(root, &["rev-parse", "--git-path", dir]);
        let printed = py_strip(&out.stdout);
        if !out.success() || printed.is_empty() {
            continue;
        }
        let path = root.join(printed);
        if path.is_dir() {
            let name = crate::py::read_text(&path.join("head-name")).ok()?;
            return py_strip(&name)
                .strip_prefix("refs/heads/")
                .map(str::to_owned);
        }
    }
    None
}

/// The checked-out branch, or the one a rebase in progress is rewriting.
pub(crate) fn cur_branch(root: &Path) -> Option<String> {
    git::current_branch(root).or_else(|| rebase_branch(root))
}

/// `git ls-remote <remote> <refs>` as (exit code, name to sha, stripped stderr).
pub(crate) fn ls_remote(
    root: &Path,
    remote: &str,
    refs: &[&str],
) -> (i32, HashMap<String, String>, String) {
    let mut args = vec!["ls-remote", remote];
    args.extend_from_slice(refs);
    let out = git::run(root, &args);
    let mut found = HashMap::new();
    for line in splitlines(&out.stdout) {
        let (sha, name) = line.split_once('\t').unwrap_or((line, ""));
        found.insert(py_strip(name).to_owned(), py_strip(sha).to_owned());
    }
    (out.code, found, py_strip(&out.stderr).to_owned())
}

/// The committer identity git would use, as `Name <email>`.
pub(crate) fn identity(root: &Path) -> Option<String> {
    let out = git::run(root, &["var", "GIT_COMMITTER_IDENT"]);
    IDENT_RE
        .captures(py_strip(&out.stdout))
        .map(|m| m[1].to_owned())
}

/// `name <email>` from `git config user.name` and `user.email`, else `None`.
pub(crate) fn recomposer(root: &Path) -> Option<String> {
    let name = git::run(root, &["config", "user.name"]);
    let email = git::run(root, &["config", "user.email"]);
    let (name, email) = (py_strip(&name.stdout), py_strip(&email.stdout));
    (!name.is_empty() && !email.is_empty()).then(|| format!("{name} <{email}>"))
}

/// git's empty tree in a SHA-1 repository.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// True when `info/attributes`, the one attribute source git cannot be told to skip, names a merge
/// driver or cannot be read.
fn local_merge_driver(root: &Path) -> bool {
    let path = git::run(root, &["rev-parse", "--git-path", "info/attributes"]);
    match std::fs::read(root.join(py_strip(&path.stdout))) {
        Ok(text) => String::from_utf8_lossy(&text).contains("merge"),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// True when `branch` holds exactly the work of `series`, rebased onto the branch's own base on
/// `target`. False on lost or added work, on a conflict, and where git lacks one of the options.
pub(crate) fn same_work(root: &Path, target: &str, series: &str, branch: &str) -> bool {
    let base = git::run(root, &["merge-base", target, branch]);
    let onto = py_strip(&base.stdout);
    // A merge driver could drop a change and still answer "clean", so git's own text merge runs:
    // no attributes, and a default driver nobody defines.
    let attributes = format!("--attr-source={EMPTY_TREE}");
    let merged = git::run_with(
        root,
        &[
            &attributes,
            "-c",
            "core.attributesFile=/dev/null",
            "-c",
            "merge.default=hex-text",
            "-c",
            "merge.renormalize=false",
            "merge-tree",
            "--write-tree",
            onto,
            series,
        ],
        &[("GIT_ATTR_NOSYSTEM", "1")],
    );
    let tree = git::run(root, &["rev-parse", &format!("{branch}^{{tree}}")]);
    base.success()
        && merged.success()
        && tree.success()
        && py_strip(&merged.stdout) == py_strip(&tree.stdout)
        && !local_merge_driver(root)
}

/// A path as the spine prints it.
pub(crate) fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `refs/heads/<branch>` of the armed backup, as a revision lookup.
pub(crate) fn armed_sha(root: &Path, branch: &str) -> Option<String> {
    rev(root, &crate::refs::armed_ref(branch))
}
