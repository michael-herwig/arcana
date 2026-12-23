//! `finalize git`: the allow-listed git pass-through, its refusals and its audit log, and
//! `finalize recompose`, which runs through it.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::backup::short;
use super::common::{
    Res, Usage, cur_branch, detached, echo, error, fix, halt, halt_object, ls_remote, rev,
    valid_branch,
};
use crate::git;
use crate::py::{
    json_str, py_split, py_strip, re, repr, splitlines, universal_newlines, utc_stamp,
};
use crate::refs::{armed_for, armed_ref, trunk};

/// The git subcommands `finalize git` passes through.
const GIT_ALLOWED: [&str; 5] = ["add", "commit", "rebase", "reset", "push"];
const ADD_OPTS: [&str; 8] = [
    "-A",
    "--all",
    "-u",
    "--update",
    "-N",
    "--intent-to-add",
    "-v",
    "--verbose",
];
const ADD_DRY: [&str; 2] = ["-n", "--dry-run"];
const RESET_MODES: [&str; 3] = ["--soft", "--mixed", "--hard"];
const RESET_OPTS: [&str; 2] = ["-q", "--quiet"];
const REBASE_CONTROL: [&str; 3] = ["--abort", "--continue", "--skip"];
const REBASE_OPTS: [&str; 3] = ["-q", "--quiet", "--no-verify"];

/// Why a push option is refused, by option.
fn push_why(option: &str) -> Option<&'static str> {
    Some(match option {
        "--force" | "-f" => "the bare --force flag is forbidden",
        "--force-with-lease" => "the unpinned --force-with-lease form is forbidden; pin the lease",
        "--all" => "--all would push refs outside the act set",
        "--mirror" => "--mirror would push refs outside the act set",
        "--tags" => "--tags would push refs outside the act set",
        "--force-if-includes" => {
            "--force-if-includes is deliberately not issued (a no-op beside the pinned lease)"
        }
        "--delete" | "-d" => "--delete is outside the act set",
        _ => return None,
    })
}

// Python's `$` also matches before one trailing newline, hence `\n?$` in all three.
static LEASE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^--force-with-lease=([^:]+):([0-9a-f]{40}|[0-9a-f]{64}|)\n?$"));
static REFSPEC_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^([0-9a-f]{40}|[0-9a-f]{64}):refs/heads/(.+)\n?$"));

/// A refused argv: the reason, printed as `refused: <reason>`.
type Refusal = String;

fn prep_add(rest: &[String]) -> Result<Vec<String>, Refusal> {
    let (mut opts, mut paths, mut after) = (Vec::new(), Vec::new(), false);
    for arg in rest {
        if after {
            paths.push(arg.clone());
        } else if arg == "--" {
            after = true;
        } else if arg.starts_with('-') {
            if !ADD_OPTS.contains(&arg.as_str()) && !ADD_DRY.contains(&arg.as_str()) {
                return Err(format!("git add option {arg} is not allowed"));
            }
            opts.push(arg.clone());
        } else {
            paths.push(arg.clone());
        }
    }
    let mut out = vec!["add".to_owned()];
    out.extend(opts);
    out.push("--".to_owned());
    out.extend(paths);
    Ok(out)
}

fn prep_reset(rest: &[String]) -> Result<Vec<String>, Refusal> {
    let (mut opts, mut revs) = (Vec::new(), Vec::new());
    for arg in rest {
        if arg.starts_with('-') {
            let known = RESET_MODES.contains(&arg.as_str()) || RESET_OPTS.contains(&arg.as_str());
            if !known {
                return Err(format!("git reset option {arg} is not allowed"));
            }
            opts.push(arg.clone());
        } else {
            revs.push(arg.clone());
        }
    }
    if opts
        .iter()
        .filter(|o| RESET_MODES.contains(&o.as_str()))
        .count()
        > 1
    {
        return Err("git reset takes one mode".to_owned());
    }
    if revs.len() > 1 {
        return Err("git reset takes one revision here (pathspecs are not allowed)".to_owned());
    }
    // git 2.43 rejects --end-of-options on reset; a revision never starts with `-` here.
    let mut out = vec!["reset".to_owned()];
    out.extend(opts);
    out.extend(revs);
    Ok(out)
}

fn prep_rebase(rest: &[String]) -> Result<Vec<String>, Refusal> {
    let needs = || "--onto needs a revision that does not start with `-`".to_owned();
    let (mut opts, mut pos, mut onto, mut i) = (Vec::new(), Vec::new(), None::<String>, 0);
    while let Some(arg) = rest.get(i) {
        i += 1;
        if arg == "--onto" {
            match rest.get(i) {
                Some(value) if !value.starts_with('-') => {
                    onto = Some(value.clone());
                    i += 1;
                }
                _ => return Err(needs()),
            }
        } else if let Some(value) = arg.strip_prefix("--onto=") {
            if value.is_empty() || value.starts_with('-') {
                return Err(needs());
            }
            onto = Some(value.to_owned());
        } else if arg.starts_with('-') {
            let known =
                REBASE_CONTROL.contains(&arg.as_str()) || REBASE_OPTS.contains(&arg.as_str());
            if !known {
                return Err(format!("git rebase option {arg} is not allowed"));
            }
            opts.push(arg.clone());
        } else {
            pos.push(arg.clone());
        }
    }
    let onto = onto.filter(|o| !o.is_empty());
    if pos.len() > 2 {
        return Err("git rebase takes at most an upstream and a branch".to_owned());
    }
    let control = opts.iter().any(|o| REBASE_CONTROL.contains(&o.as_str()));
    if control && (!pos.is_empty() || onto.is_some()) {
        return Err("--abort, --continue and --skip take no revisions".to_owned());
    }
    let mut out = vec!["rebase".to_owned()];
    out.extend(opts);
    if let Some(onto) = onto {
        out.push("--onto".to_owned());
        out.push(onto);
    }
    if !pos.is_empty() {
        out.push("--end-of-options".to_owned());
        out.extend(pos);
    }
    Ok(out)
}

fn prep_push(root: &Path, rest: &[String]) -> Result<Vec<String>, Refusal> {
    let (mut lease, mut pos) = (None::<&String>, Vec::new());
    for arg in rest {
        if arg.starts_with('-') {
            if arg.starts_with("--force-with-lease=") {
                if lease.is_some() {
                    return Err(
                        "exactly one --force-with-lease=<branch>:<pin> is allowed".to_owned()
                    );
                }
                lease = Some(arg);
            } else {
                return Err(push_why(arg).map_or_else(
                    || format!("push option {arg} is not allowed"),
                    str::to_owned,
                ));
            }
        } else {
            pos.push(arg);
        }
    }
    let Some(lease) = lease else {
        return Err(
            "push needs the pinned lease --force-with-lease=<branch>:<pinned-sha>".to_owned(),
        );
    };
    let Some(parts) = LEASE_RE.captures(lease) else {
        return Err(format!(
            "the lease must be --force-with-lease=<branch>:<40- or 64-hex lowercase sha>, got {lease}"
        ));
    };
    let (lease_branch, pin) = (parts[1].to_owned(), parts[2].to_owned());
    let [remote_name, refspec] = pos[..] else {
        return Err(format!(
            "push takes exactly one remote and one refspec <sha>:refs/heads/<branch>, got {} argument(s)",
            pos.len()
        ));
    };
    let remotes = git::run(root, &["remote"]);
    if !py_split(&remotes.stdout).any(|r| r == remote_name) {
        return Err(format!("`{remote_name}` is not a configured remote name"));
    }
    let Some(spec) = REFSPEC_RE.captures(refspec) else {
        return Err(format!(
            "the refspec must be <40- or 64-hex sha>:refs/heads/<branch>, got {refspec}"
        ));
    };
    let (spec_sha, branch) = (spec[1].to_owned(), spec[2].to_owned());
    if branch != lease_branch {
        return Err(format!(
            "the lease branch `{lease_branch}` and the refspec branch `{branch}` differ"
        ));
    }
    if !valid_branch(root, &branch) {
        return Err(format!("`{branch}` is not a valid branch name"));
    }
    let blocked = branch == "main"
        || branch == "master"
        || trunk(root, remote_name).as_deref() == Some(branch.as_str());
    if blocked {
        return Err(format!(
            "pushing the trunk `{branch}` is outside the act set"
        ));
    }
    let current = cur_branch(root);
    if current.as_deref() != Some(branch.as_str()) {
        let shown = current.map_or_else(|| "none is checked out".to_owned(), |c| format!("`{c}`"));
        return Err(format!(
            "only the branch finalize runs on may be pushed ({shown}), not `{branch}`"
        ));
    }
    let tip = rev(root, &format!("refs/heads/{branch}"));
    if tip.as_deref() != Some(spec_sha.as_str()) {
        let shown = tip.unwrap_or_else(|| "None".to_owned());
        return Err(format!(
            "the refspec sha must equal the local tip of `{branch}` ({shown})"
        ));
    }
    if pin.is_empty() {
        let (code, found, _) = ls_remote(root, remote_name, &[&format!("refs/heads/{branch}")]);
        if code != 0 || !found.is_empty() {
            return Err(format!(
                "an empty pin means 'must not exist yet': the remote carries `{branch}` (or was unreadable)"
            ));
        }
    }
    Ok(vec![
        "push".to_owned(),
        lease.clone(),
        "--end-of-options".to_owned(),
        remote_name.clone(),
        refspec.clone(),
    ])
}

/// The git argv an accepted `argv` becomes, or why it is refused.
fn prepare(root: &Path, argv: &[String]) -> Result<Vec<String>, Refusal> {
    let Some((first, rest)) = argv.split_first() else {
        return Err("no git subcommand given".to_owned());
    };
    match first.as_str() {
        "add" => prep_add(rest),
        "commit" => Ok(std::iter::once("commit".to_owned())
            .chain(rest.iter().cloned())
            .collect()),
        "reset" => prep_reset(rest),
        "rebase" => prep_rebase(rest),
        "push" => prep_push(root, rest),
        other => Err(format!(
            "git {other} is not allowed under finalize (allowed: {})",
            GIT_ALLOWED.join(", ")
        )),
    }
}

fn head(root: &Path) -> Option<String> {
    let out = git::run(root, &["rev-parse", "--verify", "--quiet", "HEAD"]);
    out.success().then(|| py_strip(&out.stdout).to_owned())
}

/// `json.dumps` of a string or `null`.
fn dump_opt(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), json_str)
}

/// One audit line, in the key order and separators `json.dumps` gives.
fn log_line(entry: &LogEntry<'_>) -> String {
    let argv: Vec<String> = entry.argv.iter().map(|a| json_str(a)).collect();
    let mut line = format!(
        "{{\"ts\": {}, \"argv\": [{}], \"exit\": {}",
        json_str(entry.ts),
        argv.join(", "),
        entry.exit
    );
    if let Some(reason) = entry.refused {
        let _ = write!(line, ", \"refused\": {}", json_str(reason));
    }
    let _ = write!(
        line,
        ", \"head_before\": {}, \"head_after\": {}}}",
        dump_opt(entry.before),
        dump_opt(entry.after)
    );
    line
}

struct LogEntry<'a> {
    ts: &'a str,
    argv: &'a [String],
    exit: i32,
    refused: Option<&'a str>,
    before: Option<&'a str>,
    after: Option<&'a str>,
}

/// Appends to `<git-common-dir>/hex/finalize.log`; a log failure never blocks the work.
fn log(root: &Path, entry: &LogEntry<'_>) {
    let common = git::run(root, &["rev-parse", "--git-common-dir"]);
    if !common.success() {
        return;
    }
    let dir = root.join(py_strip(&common.stdout)).join("hex");
    let line = log_line(entry);
    let written = std::fs::create_dir_all(&dir).and_then(|()| {
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(dir.join("finalize.log"))
            .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()))
    });
    // Audit only: the answer does not depend on the log.
    let _ = written;
}

/// What a finished git child left behind.
struct Ran {
    code: i32,
    stdout: String,
    stderr: String,
}

fn spawn_git(root: &Path, args: &[String], capture: bool) -> Ran {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    let started = if capture {
        command.output().map(|out| Ran {
            code: out.status.code().unwrap_or(-1),
            stdout: universal_newlines(&String::from_utf8_lossy(&out.stdout)),
            stderr: universal_newlines(&String::from_utf8_lossy(&out.stderr)),
        })
    } else {
        command.status().map(|status| Ran {
            code: status.code().unwrap_or(-1),
            stdout: String::new(),
            stderr: String::new(),
        })
    };
    started.unwrap_or_else(|error| Ran {
        code: 127,
        stdout: String::new(),
        stderr: error.to_string(),
    })
}

/// Validates, runs and logs one mutation.
pub(super) fn run_git(root: &Path, argv: &[String], capture: bool) -> Res {
    let before = head(root);
    let ts = utc_stamp();
    let mut res = Res::new();
    res.insert("command".into(), json!("finalize git"));
    res.insert("argv".into(), json!(argv));
    let final_argv = match prepare(root, argv) {
        Ok(final_argv) => final_argv,
        Err(reason) => {
            log(
                root,
                &LogEntry {
                    ts: &ts,
                    argv,
                    exit: 2,
                    refused: Some(&reason),
                    before: before.as_deref(),
                    after: before.as_deref(),
                },
            );
            res.insert("ok".into(), json!(false));
            res.insert("refused".into(), json!(reason));
            res.insert("exit".into(), json!(2));
            return res;
        }
    };
    let ran = spawn_git(root, &final_argv, capture);
    let after = head(root);
    log(
        root,
        &LogEntry {
            ts: &ts,
            argv,
            exit: ran.code,
            refused: None,
            before: before.as_deref(),
            after: after.as_deref(),
        },
    );
    res.insert("ok".into(), json!(ran.code == 0));
    res.insert("exit".into(), json!(i32::from(ran.code != 0)));
    res.insert("head_before".into(), json!(before));
    res.insert("head_after".into(), json!(after));
    if ran.code != 0 {
        res.insert("git_exit".into(), json!(ran.code));
    }
    if capture {
        res.insert("stdout".into(), json!(ran.stdout));
        res.insert("stderr".into(), json!(ran.stderr));
    }
    res
}

/// `finalize git <argv>`: a leading `--` is dropped.
pub(super) fn passthrough(root: &Path, argv: &[String], capture: bool) -> Res {
    let rest = match argv.split_first() {
        Some((first, rest)) if first == "--" => rest,
        _ => argv,
    };
    run_git(root, rest, capture)
}

fn revision_arg(name: &str, value: Option<&str>) -> Result<(), Usage> {
    match value {
        Some(v) if v.is_empty() || v.starts_with('-') => {
            Err(Usage(format!("{name} must be a revision, not {}", repr(v))))
        }
        _ => Ok(()),
    }
}

/// True when the checked-out branch already contains `onto` and `merge_base` is `onto`.
/// A rebase would then only flatten its merge commits and meet their solved conflicts again.
fn holds_target(root: &Path, onto: &str, merge_base: &str) -> bool {
    // On the detached HEAD of a stopped rebase the reset that follows would move no branch.
    git::current_branch(root).is_some()
        && rev(root, onto).is_some_and(|sha| rev(root, merge_base) == Some(sha))
        && git::run(root, &["merge-base", "--is-ancestor", onto, "HEAD"]).success()
}

fn not_armed(cmd: &str, branch: &str, name: &str) -> Res {
    let first = format!("no armed backup ref `{name}` exists: refusing to rewrite history before");
    let prefix = crate::invocation::prefix();
    let arm = format!("{prefix} finalize arm   # then re-run the recompose step");
    halt(
        cmd,
        "not-armed",
        error(&[&first, "the recovery anchor is armed."]),
        fix(&[&arm]),
        &[("branch", json!(branch))],
    )
}

fn nothing_to_rebase(cmd: &str, branch: &str, tip: Option<&str>) -> Res {
    let mut out = Res::new();
    out.insert("ok".into(), json!(true));
    out.insert("command".into(), json!(format!("finalize {cmd}")));
    out.insert("branch".into(), json!(branch));
    out.insert("argv".into(), json!([]));
    out.insert("head_before".into(), json!(tip));
    out.insert("head_after".into(), json!(tip));
    out.insert(
        "skipped".into(),
        json!("the target has not moved, so there is nothing to rebase"),
    );
    out
}

/// `rebase --onto <onto> <merge-base> <branch>` or `reset --soft <onto>`, once the ref is armed.
/// The rebase is skipped when the branch already contains `onto`.
///
/// # Errors
/// A malformed `--onto` or `--merge-base`, or a refusal by the pass-through.
pub(super) fn recompose(
    root: &Path,
    step: &str,
    onto: &str,
    merge_base: Option<&str>,
) -> Result<Res, Usage> {
    let cmd = format!("recompose {step}");
    revision_arg("--onto", Some(onto))?;
    revision_arg("--merge-base", merge_base)?;
    let rebase = step == "rebase";
    if rebase && merge_base.is_none_or(str::is_empty) {
        return Err(Usage("recompose rebase needs --merge-base".to_owned()));
    }
    let Some(branch) = cur_branch(root) else {
        return Ok(detached(
            &cmd,
            "HEAD is detached: there is no branch to recompose.",
            "git switch <branch>, then re-run.",
        ));
    };
    let reference = armed_ref(&branch);
    let name = short(&reference);
    if !armed_for(root, &branch) {
        return Ok(not_armed(&cmd, &branch, name));
    }
    if rebase && holds_target(root, onto, merge_base.unwrap_or_default()) {
        return Ok(nothing_to_rebase(&cmd, &branch, head(root).as_deref()));
    }
    let argv: Vec<String> = if rebase {
        let base = merge_base.unwrap_or_default();
        ["rebase", "--onto", onto, base, &branch]
            .map(str::to_owned)
            .to_vec()
    } else {
        ["reset", "--soft", onto].map(str::to_owned).to_vec()
    };
    let ran = run_git(root, &argv, true);
    let ok = ran.get("ok") == Some(&json!(true));
    let mut out = Res::new();
    out.insert("ok".into(), json!(ok));
    out.insert("command".into(), json!(format!("finalize {cmd}")));
    out.insert("branch".into(), json!(branch));
    out.insert("argv".into(), json!(argv));
    out.insert(
        "head_before".into(),
        ran.get("head_before").cloned().unwrap_or(Value::Null),
    );
    out.insert(
        "head_after".into(),
        ran.get("head_after").cloned().unwrap_or(Value::Null),
    );
    if ok {
        return Ok(out);
    }
    if let Some(reason) = ran.get("refused").and_then(Value::as_str) {
        return Err(Usage(reason.to_owned()));
    }
    if rebase {
        let listed = git::run(root, &["diff", "--name-only", "--diff-filter=U"]);
        let paths: Vec<&str> = splitlines(&listed.stdout)
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        if !paths.is_empty() {
            out.insert("paths".into(), json!(paths));
            let head_line =
                format!("the rebase of `{branch}` onto `{onto}` stopped on a conflict in:");
            let mut lines = vec![head_line];
            lines.extend(paths.iter().map(|p| format!("  `{p}`")));
            let shown: Vec<&str> = lines.iter().map(String::as_str).collect();
            out.insert(
                "halt".into(),
                halt_object(
                    "conflict",
                    error(&shown),
                    fix(&[
                        "resolve the conflict and `git rebase --continue`, or",
                        "git rebase --abort   # back to the pre-rebase tip; the armed ref still guards it",
                    ]),
                ),
            );
            return Ok(out);
        }
    }
    let stderr = ran.get("stderr").and_then(Value::as_str).unwrap_or("");
    let failed = format!(
        "`git {}` failed: {}",
        argv.first().map_or("", String::as_str),
        echo(stderr)
    );
    let guard = format!(
        "inspect `git status`; the armed backup ref `{name}` still guards the original series."
    );
    out.insert(
        "halt".into(),
        halt_object("git-failed", error(&[&failed]), fix(&[&guard])),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn the_log_line_is_json_dumps_with_ascii_escapes() {
        let argv = args(&["commit", "-m", "é\"x"]);
        let line = log_line(&LogEntry {
            ts: "2026-01-01T00:00:00Z",
            argv: &argv,
            exit: 2,
            refused: Some("no"),
            before: None,
            after: Some("abc"),
        });
        assert_eq!(
            line,
            "{\"ts\": \"2026-01-01T00:00:00Z\", \"argv\": [\"commit\", \"-m\", \"\\u00e9\\\"x\"], \
             \"exit\": 2, \"refused\": \"no\", \"head_before\": null, \"head_after\": \"abc\"}"
        );
    }

    #[test]
    fn the_log_line_escapes_del_like_python() {
        let argv = args(&["\u{7f}"]);
        let line = log_line(&LogEntry {
            ts: "t",
            argv: &argv,
            exit: 0,
            refused: None,
            before: Some("\u{7f}"),
            after: None,
        });
        assert_eq!(
            line,
            r#"{"ts": "t", "argv": ["\u007f"], "exit": 0, "head_before": "\u007f", "head_after": null}"#
        );
    }

    #[test]
    fn add_puts_the_paths_after_a_double_dash() {
        assert_eq!(
            prep_add(&args(&["-A", "--", "-odd"])),
            Ok(args(&["add", "-A", "--", "-odd"]))
        );
        assert_eq!(
            prep_add(&args(&["--force"])),
            Err("git add option --force is not allowed".to_owned())
        );
    }

    #[test]
    fn rebase_control_flags_take_no_revisions_and_an_empty_onto_is_dropped() {
        assert!(prep_rebase(&args(&["--abort", "main"])).is_err());
        assert_eq!(
            prep_rebase(&args(&["--onto", "", "a"])),
            Ok(args(&["rebase", "--end-of-options", "a"]))
        );
    }

    #[test]
    fn reset_takes_one_mode_and_one_revision() {
        assert!(prep_reset(&args(&["--soft", "--hard"])).is_err());
        assert!(prep_reset(&args(&["a", "b"])).is_err());
        assert_eq!(
            prep_reset(&args(&["--soft", "HEAD~1"])),
            Ok(args(&["reset", "--soft", "HEAD~1"]))
        );
    }
}
