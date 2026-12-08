//! `finalize arm` and `finalize inert`: the backup ref that marks a finalize in flight.

use std::path::Path;

use serde_json::{Value, json};

use super::common::{Res, Usage, cur_branch, detached, echo, error, fix, halt, need_branch, rev};
use crate::git;
use crate::py::{py_strip, repr, shlex_quote as q};
use crate::refs::{armed_ref, trunk};

/// A ref name without its `refs/heads/` prefix.
pub(super) fn short(reference: &str) -> &str {
    reference.strip_prefix("refs/heads/").unwrap_or(reference)
}

/// The branch to act on: `--branch`, else the checked-out one; a detached HEAD is a halt.
fn branch_arg(root: &Path, cmd: &str, branch: Option<&str>) -> Result<Result<String, Res>, Usage> {
    let name = match branch {
        Some(name) => name.to_owned(),
        None => match cur_branch(root) {
            Some(name) => name,
            None => {
                return Ok(Err(detached(
                    cmd,
                    "HEAD is detached: there is no current branch to use.",
                    "git switch <branch>, or pass --branch.",
                )));
            }
        },
    };
    need_branch(root, &name, "branch")?;
    Ok(Ok(name))
}

fn text_or_null(text: &str) -> Value {
    if text.is_empty() {
        Value::Null
    } else {
        json!(text)
    }
}

/// Creates `backup/<branch>-pre-finalize` at the branch tip, never over an existing one.
///
/// # Errors
/// A bad `--remote`, `--target` or `--branch` value, or a branch that does not exist.
pub(super) fn arm(
    root: &Path,
    branch: Option<&str>,
    target: Option<&str>,
    remote: &str,
) -> Result<Res, Usage> {
    if remote.starts_with('-') {
        return Err(Usage(format!("invalid remote name: {}", repr(remote))));
    }
    if let Some(target) = target {
        need_branch(root, target, "target")?;
    }
    let branch = match branch_arg(root, "arm", branch)? {
        Ok(name) => name,
        Err(halted) => return Ok(halted),
    };
    let Some(tip) = rev(root, &format!("refs/heads/{branch}")) else {
        return Err(Usage(format!("branch {} does not exist", repr(&branch))));
    };
    let reference = armed_ref(&branch);
    let made = git::run(root, &["update-ref", &reference, &tip, ""]);
    if !made.success() {
        let exists = git::run(root, &["rev-parse", "--verify", "--quiet", &reference]).success();
        if exists {
            return Ok(armed_exists(root, &branch, &reference));
        }
        return Ok(halt(
            "arm",
            "arm-failed",
            error(&[&format!(
                "could not create `{}`: {}",
                short(&reference),
                echo(&made.stderr)
            )]),
            fix(&["inspect the ref namespace (git for-each-ref refs/heads/backup/), then re-run."]),
            &[],
        ));
    }
    let mut res = Res::new();
    res.insert("ok".into(), json!(true));
    res.insert("command".into(), json!("finalize arm"));
    res.insert("branch".into(), json!(branch));
    res.insert("ref".into(), json!(short(&reference)));
    res.insert("sha".into(), json!(tip));
    res.insert("onto".into(), Value::Null);
    res.insert("merge_base".into(), Value::Null);
    let target = target.map(str::to_owned).or_else(|| trunk(root, remote));
    let onto = target
        .as_deref()
        .and_then(|t| rev(root, &format!("refs/remotes/{remote}/{t}")));
    if let Some(onto) = onto {
        let base = git::run(root, &["merge-base", &onto, &tip]);
        res.insert("onto".into(), json!(onto));
        res.insert("target".into(), json!(target));
        res.insert("merge_base".into(), text_or_null(py_strip(&base.stdout)));
    } else {
        let shown = target.as_deref().unwrap_or("None");
        res.insert(
            "base_note".into(),
            json!(format!(
                "no fetched target ref `refs/remotes/{remote}/{shown}`: pre-flight did not fetch it"
            )),
        );
    }
    Ok(res)
}

fn armed_exists(root: &Path, branch: &str, reference: &str) -> Res {
    let name = short(reference);
    let held = git::run(root, &["rev-parse", "--short", reference]);
    let held = py_strip(&held.stdout);
    let first = format!("the armed backup ref `{name}` already exists — an interrupted run's");
    let range = format!(
        "git range-diff {}   # inspect what the armed ref holds",
        q(&format!("{name}...{branch}"))
    );
    let reset = format!("git reset --hard {}", q(name));
    let rename = format!(
        "git branch -m {} {}",
        q(name),
        q(&format!("backup/{branch}-{held}"))
    );
    halt(
        "arm",
        "armed-exists",
        error(&[
            &first,
            "only anchor. Re-arming over it would destroy that anchor.",
        ]),
        fix(&[
            &range,
            "# then either put the branch back and release the lock:",
            &reset,
            &rename,
            "# or reconcile the two by hand — never re-arm over it",
        ]),
        &[("branch", json!(branch)), ("ref", json!(name))],
    )
}

/// Renames the armed ref to an inert `backup/<branch>-<short sha>` name.
///
/// # Errors
/// A bad `--branch` value.
pub(super) fn inert(root: &Path, branch: Option<&str>) -> Result<Res, Usage> {
    let branch = match branch_arg(root, "inert", branch)? {
        Ok(name) => name,
        Err(halted) => return Ok(halted),
    };
    let reference = armed_ref(&branch);
    let Some(sha) = rev(root, &reference) else {
        let mut res = Res::new();
        res.insert("ok".into(), json!(true));
        res.insert("command".into(), json!("finalize inert"));
        res.insert("branch".into(), json!(branch));
        for key in ["from", "to", "sha"] {
            res.insert(key.into(), Value::Null);
        }
        res.insert("changed".into(), json!(false));
        res.insert("command_line".into(), Value::Null);
        return Ok(res);
    };
    let src = short(&reference).to_owned();
    let short_sha = git::run(root, &["rev-parse", "--short", &sha]);
    let to = format!("backup/{branch}-{}", py_strip(&short_sha.stdout));
    let line = format!("git branch -m {} {}", q(&src), q(&to));
    let mut res = Res::new();
    res.insert("ok".into(), json!(true));
    res.insert("command".into(), json!("finalize inert"));
    res.insert("branch".into(), json!(branch));
    res.insert("from".into(), json!(src));
    res.insert("to".into(), json!(to));
    res.insert("sha".into(), json!(sha));
    res.insert("changed".into(), json!(true));
    res.insert("command_line".into(), json!(line));
    let existing = rev(root, &format!("refs/heads/{to}"));
    let moved = if existing.as_deref() == Some(sha.as_str()) {
        git::run(root, &["update-ref", "-d", &reference, &sha])
    } else if let Some(existing) = existing {
        return Ok(collision(&branch, &src, &to, &sha, &existing, &line));
    } else {
        git::run(root, &["branch", "-m", &src, &to])
    };
    if !moved.success() {
        return Ok(halt(
            "inert",
            "inert-failed",
            error(&[&format!("the rename failed: {}", echo(&moved.stderr))]),
            fix(&[&format!("run {line} yourself after inspecting both refs.")]),
            &[("branch", json!(branch)), ("command_line", json!(line))],
        ));
    }
    Ok(res)
}

fn collision(branch: &str, src: &str, to: &str, sha: &str, existing: &str, line: &str) -> Res {
    let first = format!("cannot release the lock: `{to}` already exists and points at");
    let second = format!("{existing}, not at {sha}. A foreign ref occupies the inert name.");
    let inspect = format!("git rev-parse {} {}   # inspect both refs", q(src), q(to));
    let aside = format!(
        "git branch -m {} {}   # move the stray name aside by hand",
        q(to),
        q(&format!("{to}-stray"))
    );
    let then = format!("{line}   # then run the rename yourself");
    halt(
        "inert",
        "inert-collision",
        error(&[&first, &second]),
        fix(&[&inspect, &aside, &then]),
        &[
            ("branch", json!(branch)),
            ("sha", json!(sha)),
            ("command_line", json!(line)),
            ("from", json!(src)),
            ("to", json!(to)),
        ],
    )
}
