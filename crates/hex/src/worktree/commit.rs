//! `worktree commit`: commit only the given paths in a pipeline worktree
//! (`hexlib/worktree.py`, "commit").

use std::path::Path;

use serde_json::{Map, Value};

use super::cmd::{err, git, real, registered, rev};
use super::doors;
use super::graph::{Chain, Graph, graph, messages};
use super::names::{PIPE_BRANCH_RE, abspath};
use super::order::match_files;
use super::planfile::plan_of;
use super::steps::{PLAN_TRAILER, STEP_TRAILER, plan_value};
use crate::py::{py_strip, splitlines};
use crate::refs::armed_ref;

/// `os.path.normpath` for a POSIX path: exactly two leading slashes are kept, one or three or more collapse to one.
fn normpath(p: &str) -> String {
    let lead = if p.starts_with("//") && !p.starts_with("///") {
        "//"
    } else if p.starts_with('/') {
        "/"
    } else {
        ""
    };
    let abs = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|l| *l != "..") => {
                parts.pop();
            }
            ".." if abs => {}
            other => parts.push(other),
        }
    }
    let body = parts.join("/");
    match (abs, body.is_empty()) {
        (true, _) => format!("{lead}{body}"),
        (false, true) => ".".to_owned(),
        (false, false) => body,
    }
}

/// The posix path relative to the worktree, or why it is refused.
fn within(wt: &Path, p: &str) -> Result<String, String> {
    if p.contains('\0') || py_strip(p).is_empty() {
        return Err("empty or invalid path".to_owned());
    }
    let n = normpath(p);
    if n.starts_with('/') {
        let wt_text = wt.to_string_lossy();
        let bases = [normpath(&wt_text), real(wt).to_string_lossy().into_owned()];
        for base in bases {
            if n == base {
                return Ok(".".to_owned());
            }
            if let Some(rest) = n.strip_prefix(&format!("{base}/")) {
                return Ok(rest.to_owned());
            }
        }
        return Err(format!("path {p} is absolute and outside the worktree"));
    }
    if n == ".." || n.starts_with("../") {
        return Err(format!("path {p} contains `..` after normalisation"));
    }
    Ok(n)
}

/// The plan graph of the pipeline worktree `wt` and the index of its chain.
fn locate(
    root: &Path,
    wt: &str,
    res: &mut Map<String, Value>,
) -> Result<(Graph, usize, String), String> {
    let wt_path = Path::new(wt);
    let mut checkouts = registered(root);
    let Some(entry) = checkouts.remove(&real(wt_path)) else {
        return Err(format!(
            "{wt} is not a registered worktree of this repository"
        ));
    };
    if entry.primary {
        return Err(format!(
            "{wt} is the primary checkout; step agents commit only in their pipeline worktree"
        ));
    }
    let branch = entry.branch.clone();
    res.insert(
        "branch".to_owned(),
        branch.clone().map_or(Value::Null, Value::from),
    );
    let shown = branch.clone().unwrap_or_else(|| "None".to_owned());
    let m = branch
        .as_deref()
        .and_then(|b| PIPE_BRANCH_RE.captures(b))
        .ok_or_else(|| format!("branch {shown} is not of the form hex/<slug>--<pipeline>"))?;
    let (plan_part, pipe_part) = (m[1].to_owned(), m[2].to_owned());
    let Some(plan_file) = plan_of(root, wt_path, &plan_part) else {
        return Err(format!(
            "no plan with the slug {plan_part} is known for this worktree; run `{} worktree add <plan> <pipeline>` again in the checkout that holds the plan, then commit",
            crate::invocation::prefix()
        ));
    };
    if rev(root, &armed_ref(&shown)).is_some() {
        return Err(format!(
            "an armed finalize ref exists for {shown}; a finalize is in flight"
        ));
    }
    // The noted plan lies in the checkout that ran `add`; its paths are relative to that one.
    let top = plan_file
        .parent()
        .map(|dir| git(dir, &["rev-parse", "--show-toplevel"]))
        .filter(crate::git::Output::success)
        .map(|out| Path::new(py_strip(&out.stdout)).to_path_buf())
        .filter(|top| !plan_file.starts_with(root) && checkouts.contains_key(&real(top)));
    let g = graph(top.as_deref().unwrap_or(root), &plan_file)
        .map_err(|i| format!("plan graph is invalid: {}", messages(&i.errors)))?;
    let Some(at) = g.chains.iter().position(|c| c.slug == pipe_part) else {
        return Err(format!(
            "plan {} has no pipeline with the slug {pipe_part}",
            g.plan
        ));
    };
    Ok((g, at, plan_part))
}

/// The trailers only the spine writes: a hand-written line of one is refused.
const SPINE_TRAILERS: [&str; 4] = [STEP_TRAILER, PLAN_TRAILER, "Hex-Assumes", "Hex-Decided"];

/// The first spine-owned trailer key the message carries by hand.
fn hand_written_trailer(msg: &str) -> Option<&'static str> {
    SPINE_TRAILERS
        .into_iter()
        .find(|key| crate::py::re(&format!(r"(?im)^\s*{}\s*:", key.to_lowercase())).is_match(msg))
}

/// The `Hex-Assumes:` and `Hex-Decided:` lines the queue stamps on a commit of `step`.
fn ledger_trailers(root: &Path, wt: &Path, slug: &str, step: &str) -> Result<Vec<String>, String> {
    let common = crate::rundir::common_dir(root).map_err(|e| e.to_string())?;
    crate::queue::ledger::trailers_at(root, wt, &common, &format!("{slug}/{step}"))
        .map_err(|e| e.to_string())
}

/// The caller's paths as posix paths relative to the worktree, all inside the chain's files.
fn declared(wt: &Path, paths: &[String], chain: &Chain) -> Result<Vec<String>, String> {
    let mut inside = Vec::new();
    for p in paths {
        let rel = within(wt, p)?;
        if !match_files(&rel, &chain.files) {
            return Err(format!(
                "path {p} is outside the declared file set of {}",
                chain.id
            ));
        }
        inside.push(rel);
    }
    Ok(inside)
}

/// `git <args> -- <paths>` in the worktree.
fn on_paths(wt: &Path, args: &[&str], paths: &[&str]) -> crate::git::Output {
    let mut full = args.to_vec();
    full.push("--");
    full.extend_from_slice(paths);
    git(wt, &full)
}

/// Stages the paths, deletions included. Returns the paths a commit can name and those that
/// exist neither on disk nor in git.
fn stage<'a>(wt: &Path, inside: &'a [String]) -> Result<(Vec<&'a str>, Vec<&'a str>), String> {
    let listed = |args: &[&str], p: &str| {
        let out = on_paths(wt, args, &[p]);
        !out.success() || !out.stdout.is_empty()
    };
    let paths = inside.iter().map(String::as_str);
    // git refuses a whole `add` for one path it knows nothing of, such as a deletion that is
    // staged already.
    let present: Vec<&str> = paths
        .clone()
        .filter(|p| listed(&["ls-files", "--cached", "--others"], p))
        .collect();
    if !present.is_empty() {
        let r = on_paths(wt, &["add"], &present);
        if !r.success() {
            return Err(format!("git add failed: {}", err(&r)));
        }
    }
    let (known, absent): (Vec<&str>, Vec<&str>) =
        paths.partition(|p| listed(&["ls-files", "--with-tree=HEAD"], p));
    if known.is_empty() || on_paths(wt, &["diff", "--cached", "--quiet"], &known).success() {
        return Err(format!("nothing to commit in {}", inside.join(", ")));
    }
    Ok((known, absent))
}

/// Refuses to record a step without files while the worktree holds changes.
fn check_clean(wt: &Path, step: &str) -> Result<(), String> {
    let r = git(wt, &["status", "--porcelain"]);
    if !r.success() {
        return Err(format!("git status failed: {}", err(&r)));
    }
    let changed: Vec<&str> = splitlines(&r.stdout)
        .into_iter()
        .filter_map(|ln| ln.get(3..))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "step {step} declares no files, but the worktree has changes in {}; name them after `--` or remove them",
        changed.join(", ")
    ))
}

fn commit_into(
    root: &Path,
    wt: &str,
    msg: &str,
    paths: &[String],
    step: Option<&str>,
    res: &mut Map<String, Value>,
) -> Result<(), String> {
    let wt_path = Path::new(wt);
    let (g, at, slug) = locate(root, wt, res)?;
    let chain = g.chains.get(at).ok_or("chain vanished")?;
    res.insert("pipeline".to_owned(), Value::from(chain.id.as_str()));
    let step = step.filter(|s| !s.is_empty());
    let no_files = step.and_then(|s| g.step(s)).is_some_and(|s| s.no_files);
    if paths.is_empty() && !no_files {
        return Err("no path given; name the files to commit after `--`".to_owned());
    }
    let inside = declared(wt_path, paths, chain)?;
    if let Some(key) = hand_written_trailer(msg) {
        return Err(if [STEP_TRAILER, PLAN_TRAILER].contains(&key) {
            format!("the message carries a {key}: line; only --step writes that trailer")
        } else {
            format!("the message carries a {key}: line; only the queue stamps that trailer")
        });
    }
    if let Some(s) = step
        && !chain.steps.iter().any(|x| x == s)
    {
        return Err(format!(
            "step {s} is not in pipeline {} (steps: {})",
            chain.id,
            chain.steps.join(", ")
        ));
    }
    let stamps = match step {
        Some(s) => ledger_trailers(root, wt_path, &slug, s)?,
        None => Vec::new(),
    };
    let trailer = step.map(|s| {
        [
            format!("{STEP_TRAILER}: {s}"),
            format!("{PLAN_TRAILER}: {}", plan_value(&g.plan, &g.slug)),
        ]
        .into_iter()
        .chain(stamps.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n")
    });
    let mut commit = vec!["commit", "--no-verify", "-m", msg];
    if let Some(t) = &trailer {
        commit.extend(["-m", t.as_str()]);
    }
    let r = match step {
        Some(s) if inside.is_empty() => {
            check_clean(wt_path, s)?;
            commit.push("--allow-empty");
            git(wt_path, &commit)
        }
        _ => {
            let (known, absent) = stage(wt_path, &inside)?;
            if !absent.is_empty() {
                res.insert("skipped".to_owned(), Value::from(absent));
            }
            on_paths(wt_path, &commit, &known)
        }
    };
    if !r.success() {
        return Err(format!("git commit failed: {}", err(&r)));
    }
    let (sha, listed) = commit_tip(wt_path);
    res.insert("sha".to_owned(), Value::from(sha.as_str()));
    res.insert(
        "files".to_owned(),
        Value::Array(listed.iter().map(|f| Value::from(f.as_str())).collect()),
    );
    let base = rev(wt_path, "HEAD^").unwrap_or_else(|| sha.clone());
    // The commit's own diff, not `inside`: a directory path or a rename's old side must not hide a door.
    let doors = if listed.is_empty() {
        doors::Doors::default()
    } else {
        doors::on_commit(root, wt_path, &listed, &stamps, &sha, &base)
    };
    if !doors.reasons.is_empty() {
        res.insert(
            "one_way".to_owned(),
            serde_json::to_value(&doors.reasons)
                .map_err(|e| format!("commit {sha} landed: {e}"))?,
        );
    }
    // The commit exists, so a failed event write is reported beside ok, not instead of it.
    if let Some(error) = doors.error {
        res.insert("one_way_error".to_owned(), Value::from(error));
    }
    res.insert("ok".to_owned(), Value::Bool(true));
    Ok(())
}

/// The new `HEAD` and the files it changed.
fn commit_tip(wt_path: &Path) -> (String, Vec<String>) {
    let sha = py_strip(&git(wt_path, &["rev-parse", "HEAD"]).stdout).to_owned();
    let changed = git(
        wt_path,
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "-z",
            "HEAD",
        ],
    );
    // NUL-separated: a tab, quote or backslash in a path would arrive C-quoted and match no door glob.
    let listed = changed
        .stdout
        .split('\0')
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect();
    (sha, listed)
}

/// Commits exactly `paths` in the pipeline worktree `wt`, with a `Hex-Step:` trailer for `step`.
pub(crate) fn commit(
    root: &Path,
    wt: &str,
    msg: &str,
    paths: &[String],
    step: Option<&str>,
) -> Map<String, Value> {
    let root = abspath(root);
    let mut res = Map::new();
    res.insert("ok".to_owned(), Value::Bool(false));
    res.insert("command".to_owned(), Value::from("worktree commit"));
    for key in ["sha", "branch", "pipeline"] {
        res.insert(key.to_owned(), Value::Null);
    }
    res.insert("files".to_owned(), Value::Array(Vec::new()));
    res.insert("step".to_owned(), step.map_or(Value::Null, Value::from));
    if let Err(error) = commit_into(&root, wt, msg, paths, step, &mut res) {
        res.insert("error".to_owned(), Value::from(error));
    }
    res
}

/// The text line of a `commit` answer.
pub(crate) fn commit_lines(res: &Map<String, Value>) -> Vec<String> {
    let text = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let step = match text("step") {
        s if s.is_empty() => String::new(),
        s => format!(" ({s})"),
    };
    let list = |k: &str| {
        let items = res.get(k).and_then(Value::as_array);
        let items = items.into_iter().flatten().filter_map(Value::as_str);
        items.collect::<Vec<_>>().join(", ")
    };
    let mut files = list("files");
    if files.is_empty() {
        "(no file change)".clone_into(&mut files);
    }
    let mut lines = vec![format!(
        "worktree commit: {} on {}{step}: {files}",
        text("sha").chars().take(10).collect::<String>(),
        text("branch"),
    )];
    let skipped = list("skipped");
    if !skipped.is_empty() {
        lines.push(format!("skipped, nothing there: {skipped}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normpath_follows_posix_normpath() {
        assert_eq!(normpath("a//b/./c/.."), "a/b");
        assert_eq!(normpath("../a"), "../a");
        assert_eq!(normpath("a/../.."), "..");
        assert_eq!(normpath(""), ".");
        assert_eq!(normpath("/a/../.."), "/");
    }

    #[test]
    fn normpath_keeps_exactly_two_leading_slashes() {
        assert_eq!(normpath("//a"), "//a");
        assert_eq!(normpath("///a"), "/a");
        assert_eq!(normpath("////a/../b"), "/b");
        assert_eq!(normpath("//"), "//");
        assert_eq!(normpath("///"), "/");
        assert_eq!(normpath("//a/../.."), "//");
    }

    #[test]
    fn within_refuses_escapes_and_strips_the_worktree() {
        let wt = Path::new("/w/t");
        assert_eq!(within(wt, "a/./b").as_deref(), Ok("a/b"));
        assert_eq!(within(wt, "/w/t/a/b").as_deref(), Ok("a/b"));
        assert!(within(wt, "../x").is_err());
        assert!(within(wt, "/other/x").is_err());
        assert!(within(wt, "  ").is_err());
    }
}
