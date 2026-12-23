//! `finalize preflight`: the resolutions, then the halts in order.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::common::{
    Res, Usage, armed_sha, cur_branch, detached, echo, error, fix, halt, halt_object, ls_remote,
    need_branch, opt, rev, same_work, shown, truthy_str,
};
use crate::forge::command::{Params, command};
use crate::forge::reads::pr_for;
use crate::forge::{Detected, detect, probe};
use crate::git;
use crate::invocation;
use crate::py::{py_strip, re, read_text, repr, resolve, shlex_quote as q, splitlines};
use crate::refs::{armed_for, trunk};
use crate::state::homes::{Homes, homes};
use crate::state::memory::find_memory;
use crate::state::plans::plans;
use crate::state::worktrees::{Worktree, worktrees};
use crate::worktree::names::{
    PIPE_BRANCH_RE, feature_branch, feature_name_error, plan_slug, recorded_feature,
};

static FOLDED_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\W*Folded:"));
static SATELLITE_KEY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"satellite key\s+`([^`]+)`"));
static SATELLITE_PLANS_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"plan\(s\):\s*((?:`[^`]+`[,\s]*)+)"));
static TICKED_RE: LazyLock<Regex> = LazyLock::new(|| re(r"`([^`]+)`"));

type Dirty = Vec<(String, String)>;

/// Unclean paths as (status code, path); untracked retro-inbox files never count.
/// `None` when `git status` fails.
fn dirty_paths(root: &Path, retro_home: &str) -> Option<Dirty> {
    let out = git::run(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    );
    if !out.success() {
        return None;
    }
    let inbox = format!("{}/inbox/", retro_home.trim_end_matches('/'));
    let entries: Vec<&str> = out.stdout.split('\0').collect();
    let mut found = Vec::new();
    let mut i = 0;
    while let Some(entry) = entries.get(i) {
        i += 1;
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        if entry.len() < 4 {
            continue;
        }
        if code.starts_with(['R', 'C']) {
            i += 1; // the original path follows as its own entry
        }
        if code == "??" && path.starts_with(&inbox) {
            continue;
        }
        found.push((code.to_owned(), path.to_owned()));
    }
    Some(found)
}

fn has_folded(root: &Path, rel: &str) -> bool {
    read_text(&root.join(rel)).is_ok_and(|text| FOLDED_RE.is_match(&text))
}

/// Fix lines when `plan commit` takes every unclean path: a tracked, modified plan, hex.md or its
/// lesson archive, and an untracked archive where git holds hex.md.
fn dirty_hex(root: &Path, homes: &Homes, dirty: &Dirty) -> Option<Vec<String>> {
    let mem_rel = git::toplevel(root)
        .zip(find_memory(root))
        .and_then(|(top, mem)| {
            let inner = resolve(&mem)
                .strip_prefix(resolve(&top))
                .ok()?
                .to_path_buf();
            Some(
                inner
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/"),
            )
        });
    let plans_home = format!("{}/", homes.plans.path.trim_end_matches('/'));
    let archive = mem_rel.as_deref().map(|memory| {
        let file = Path::new(memory).with_file_name("hex-archive.md");
        file.to_string_lossy().into_owned()
    });
    let held =
        |memory: &str| git::run(root, &["ls-files", "--error-unmatch", "--", memory]).success();
    let mut plans = Vec::new();
    for (code, path) in dirty {
        let lessons = archive.as_ref() == Some(path);
        if code == "??" && lessons && mem_rel.as_deref().is_some_and(held) {
            continue;
        }
        if !matches!(code.as_str(), " M" | "M " | "MM") {
            return None;
        }
        if lessons || mem_rel.as_ref() == Some(path) {
            continue;
        }
        if path.starts_with(&plans_home)
            && path.rsplit_once('.').is_some_and(|(_, ext)| ext == "md")
        {
            plans.push(path);
            continue;
        }
        return None;
    }
    let prefix = invocation::prefix();
    if plans.is_empty() {
        return Some(vec![format!("{prefix} plan commit")]);
    }
    Some(
        plans
            .into_iter()
            .map(|p| format!("{prefix} plan commit {}", q(p)))
            .collect(),
    )
}

/// The satellite key and plan slugs a `Federation lead:` value names.
fn satellite_text(value: &str) -> (String, String) {
    let key = SATELLITE_KEY_RE
        .captures(value)
        .map_or("unknown", |m| m.get(1).map_or("unknown", |g| g.as_str()));
    let slugs: Vec<String> = SATELLITE_PLANS_RE
        .captures(value)
        .map_or_else(Vec::new, |m| {
            TICKED_RE
                .captures_iter(&m[1])
                .map(|t| format!("`{}`", &t[1]))
                .collect()
        });
    let plans = if slugs.is_empty() {
        "`unknown`".to_owned()
    } else {
        slugs.join(", ")
    };
    (key.to_owned(), plans)
}

fn push_check(res: &mut Res, id: &str, passed: bool) {
    if let Some(Value::Array(list)) = res.get_mut("checks") {
        list.push(json!({"id": id, "passed": passed}));
    }
}

/// Records the failed check and the halt, and returns the result.
fn fail(res: &mut Res, check: &str, id: &str, error: String, fix: String) -> Res {
    let mut res = std::mem::take(res);
    push_check(&mut res, check, false);
    res.insert("halt".into(), halt_object(id, error, fix));
    res
}

fn is_closed(pr: &Res) -> bool {
    matches!(
        pr.get("state").and_then(Value::as_str),
        Some("MERGED" | "CLOSED")
    )
}

fn pad(width: usize, text: &str) -> String {
    format!("{}{text}", " ".repeat(width))
}

fn dirty_armed(branch: &str) -> (String, String) {
    let reference = format!("backup/{branch}-pre-finalize");
    let e = error(&[
        &format!("an armed backup ref `{reference}` exists and the"),
        "working tree is not clean — a recomposition was interrupted between",
        "`reset --soft` and its last commit.",
    ]);
    let f = fix(&[
        &format!(
            "{:<30}# inspect FIRST: the reset below discards",
            "git status"
        ),
        &pad(30, "# every uncommitted change, including any"),
        &pad(30, "# edit unrelated to the interrupted run"),
        &format!(
            "{:<30}# if anything there is worth keeping",
            "git stash push -u"
        ),
        &format!("{:<30}# if a rebase is in progress", "git rebase --abort"),
        &format!("git reset --hard {}   # then re-run", q(&reference)),
    ]);
    (e, f)
}

/// The halt of an unclean tree, by precedence.
fn dirty_halt(
    root: &Path,
    homes: &Homes,
    branch: &str,
    armed: bool,
    dirty: &Dirty,
) -> (String, String, String) {
    let paths: Vec<&str> = dirty.iter().map(|(_, p)| p.as_str()).collect();
    if armed {
        let (e, f) = dirty_armed(branch);
        return ("dirty-armed".into(), e, f);
    }
    let specs = format!("{}/", homes.specs.path.trim_end_matches('/'));
    let plans = format!("{}/", homes.plans.path.trim_end_matches('/'));
    let spec_paths: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| p.starts_with(&specs))
        .collect();
    let plan_paths: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| p.starts_with(&plans) && has_folded(root, p))
        .collect();
    if let ([spec], [plan], 2) = (spec_paths.as_slice(), plan_paths.as_slice(), paths.len()) {
        let e = error(&[
            "the working tree is not clean, and the dirty paths are /hex-review's",
            &format!("fold write: `{spec}` (the resolved spec) and `{plan}`"),
            "(the `Folded:` receipt).",
        ]);
        let f = fix(&[
            &format!("git add {} {}", q(spec), q(plan)),
            "git commit -m \"docs(spec): fold back the approved deltas\"   # then re-run",
        ]);
        return ("dirty-fold".into(), e, f);
    }
    if let Some(lines) = dirty_hex(root, homes, dirty) {
        let listed = paths
            .iter()
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let e = error(&[
            "the working tree is not clean, and the dirty paths are hex's own status writes,",
            &format!("left uncommitted by /hex-execute or /hex-review: {listed}."),
        ]);
        let mut all: Vec<&str> = lines.iter().map(String::as_str).collect();
        all.push("# then re-run");
        return ("dirty-hex".into(), e, fix(&all));
    }
    let mut shown_paths = paths
        .iter()
        .take(5)
        .map(|p| format!("`{p}`"))
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() > 5 {
        shown_paths = format!("{shown_paths} and {} more", paths.len() - 5);
    }
    let e = error(&[&format!(
        "the working tree is not clean ({} path{}: {shown_paths}).",
        paths.len(),
        if paths.len() == 1 { "" } else { "s" }
    )]);
    let f = fix(&[
        "git status   # inspect, then commit or stash what belongs to this work, and re-run",
    ]);
    ("dirty".into(), e, f)
}

/// What the pre-flight fetch found.
struct Fetched {
    error: Option<String>,
    remote_branch: Option<&'static str>,
    pin: Option<String>,
    target_sha: Option<String>,
}

fn fetch(root: &Path, remote: &str, branch: &str, target: &str) -> Fetched {
    let mut found = Fetched {
        error: None,
        remote_branch: None,
        pin: None,
        target_sha: None,
    };
    let (rc, listed, err) = ls_remote(
        root,
        remote,
        &[
            &format!("refs/heads/{branch}"),
            &format!("refs/heads/{target}"),
        ],
    );
    if rc != 0 {
        found.error = Some(err);
        return found;
    }
    let present = listed.contains_key(&format!("refs/heads/{branch}"));
    found.remote_branch = Some(if present { "present" } else { "absent" });
    let names: Vec<&str> = if present {
        vec![branch, target]
    } else {
        vec![target]
    };
    let specs: Vec<String> = names
        .iter()
        .map(|t| format!("+refs/heads/{t}:refs/remotes/{remote}/{t}"))
        .collect();
    let mut args = vec!["fetch", "--no-tags", remote];
    args.extend(specs.iter().map(String::as_str));
    let out = git::run(root, &args);
    if !out.success() {
        let text = py_strip(&out.stderr);
        found.error = Some(if text.is_empty() {
            format!("git fetch exited {}", out.code)
        } else {
            text.to_owned()
        });
        return found;
    }
    found.target_sha = rev(root, &format!("refs/remotes/{remote}/{target}"));
    if present {
        found.pin = rev(root, &format!("refs/remotes/{remote}/{branch}"));
    }
    found
}

fn opt_value(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |v| json!(v))
}

/// Why a stage ended the pre-flight: a halt result, or a bad argument.
enum Stop {
    Halt(Res),
    Usage(Usage),
}

impl From<Res> for Stop {
    fn from(res: Res) -> Self {
        Self::Halt(res)
    }
}

impl From<Usage> for Stop {
    fn from(usage: Usage) -> Self {
        Self::Usage(usage)
    }
}

/// What the stages share.
struct Run<'a> {
    root: &'a Path,
    homes: &'a Homes,
    remote: &'a str,
    branch: &'a str,
    target: String,
}

/// The open PR of `branch`, if any, and the rung; both recorded in `res`.
fn read_forge(root: &Path, homes: &Homes, branch: &str, res: &mut Res) -> (Detected, Option<Res>) {
    let det = detect(root, Some(homes));
    let pr_probe = probe(&det);
    let full = pr_probe.present && pr_probe.authenticated;
    res.insert(
        "rung".into(),
        json!(if full { "full" } else { "local-only" }),
    );
    res.insert(
        "forge".into(),
        serde_json::to_value(&det).unwrap_or(Value::Null),
    );
    res.insert(
        "probe".into(),
        serde_json::to_value(&pr_probe).unwrap_or(Value::Null),
    );
    let pr = if full {
        pr_for(root, &det, branch)
    } else {
        None
    };
    let open_pr = pr.filter(|p| !is_closed(p));
    res.insert(
        "pr".into(),
        open_pr.clone().map_or(Value::Null, Value::Object),
    );
    (det, open_pr)
}

/// The target: argument, then the open PR's base field, then the trunk.
fn resolve_target(
    root: &Path,
    remote: &str,
    argument: Option<&str>,
    open_pr: Option<&Res>,
    res: &mut Res,
) -> Result<String, Stop> {
    let base = open_pr.and_then(|p| truthy_str(p.get("base")));
    let (target, source) = match (argument, base) {
        (Some(name), _) => (Some(name.to_owned()), "argument"),
        (None, Some(base)) => (Some(base.to_owned()), "pr-base"),
        (None, None) => (trunk(root, remote), "trunk"),
    };
    let Some(target) = target else {
        let branch = res.get("branch").cloned().unwrap_or(Value::Null);
        let rung = res.get("rung").cloned().unwrap_or(Value::Null);
        return Err(halt(
            "preflight",
            "no-target",
            error(&[
                "no target branch could be resolved: no argument, no open pull",
                "request base and no remote trunk.",
            ]),
            fix(&["re-run with the target branch as the argument."]),
            &[("branch", branch), ("rung", rung)],
        )
        .into());
    };
    res.insert("target".into(), json!(target));
    res.insert("target_source".into(), json!(source));
    Ok(target)
}

/// Halt when `--target` contradicts the open PR's base.
fn check_agrees(
    det: &Detected,
    open_pr: Option<&Res>,
    target: &str,
    res: &mut Res,
) -> Result<(), Stop> {
    let (Some(pr), Some(base)) = (open_pr, open_pr.and_then(|p| truthy_str(p.get("base")))) else {
        return Ok(());
    };
    if base == target {
        return Ok(());
    }
    let number = match pr.get("number") {
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    };
    let params = Params {
        number,
        base: Some(target.to_owned()),
        ..Params::default()
    };
    let argv = command(det, "pr-retarget", &params).map_err(|e| Usage(e.0))?;
    let retarget = argv.iter().map(|a| q(a)).collect::<Vec<_>>().join(" ");
    Err(fail(
        res,
        "target-agrees-with-pr",
        "target-contradicts-pr",
        error(&[
            &format!("the target argument `{target}` (source: the explicit argument) contradicts the open"),
            &format!("pull request's base `{base}` (source: the pull request's base field)."),
            "Acting would rebase the branch onto one target while readying a pull",
            "request that lands another.",
        ]),
        fix(&[
            "re-invoke without the argument (the base field wins by precedence), or",
            "retarget the pull request by hand, then re-invoke:",
            &format!("      {retarget}   # a human's act; finalize never retargets"),
        ]),
    )
    .into())
}

/// The halt of a pipeline's linked worktree, `None` anywhere else. Without a plan of its slug and
/// without a feature branch, a branch only looks like a pipeline's and may be finalized.
fn pipeline_halt(run: &Run, wts: &[Worktree]) -> Option<(String, String)> {
    let (top, first) = (git::toplevel(run.root)?, wts.first()?);
    if resolve(&top) == resolve(Path::new(&first.path)) {
        return None;
    }
    let slug = &PIPE_BRANCH_RE.captures(run.branch)?[1];
    // Every worktree is asked: only the plan copy of the one that opened the pipeline names the branch.
    let copies: Vec<String> = wts
        .iter()
        .map(|w| Path::new(&w.path))
        .flat_map(|at| plans(at, run.homes).into_iter().map(|p| at.join(p.path)))
        .filter(|plan| plan_slug(plan) == slug)
        .filter_map(|plan| read_text(&plan).ok())
        .collect();
    let feature = copies
        .iter()
        .filter_map(|text| recorded_feature(text).map(|(name, _)| name))
        .chain([feature_branch(slug)])
        .find(|name| {
            feature_name_error(run.root, name).is_none()
                && rev(run.root, &format!("refs/heads/{name}")).is_some()
        });
    if feature.is_none() && copies.is_empty() {
        return None;
    }
    let go = feature.as_deref().map_or_else(
        || {
            "git worktree list   # cd to the one that has the plan's feature branch, then re-run"
                .to_owned()
        },
        |name| match wts.iter().find(|w| w.branch.as_deref() == Some(name)) {
            Some(w) if w.prunable => {
                format!(
                    "git worktree prune && git switch {}   # then re-run",
                    q(name)
                )
            }
            Some(w) => format!(
                "cd {}   # it has the feature branch; re-run there",
                q(&w.path)
            ),
            None => format!("git switch {}   # then re-run", q(name)),
        },
    );
    let own = format!(
        "# if this is your own branch, not a pipeline: git branch -m {}",
        q(&run.branch.replacen("--", "-", 1))
    );
    let whose = feature.map_or_else(
        || format!("the feature branch of plan `{slug}`"),
        |name| format!("its feature branch `{name}`"),
    );
    let e = error(&[
        &format!(
            "this is the worktree of the pipeline branch `{}`. Finalize",
            run.branch
        ),
        &format!("publishes {whose}, not one pipeline of it."),
    ]);
    Some((e, fix(&[&go, &own])))
}

/// Halts 1 to 3: off the target, outside a pipeline worktree, with a clean tree.
fn local_halts(run: &Run, res: &mut Res) -> Result<(), Stop> {
    let (root, branch, target) = (run.root, run.branch, run.target.as_str());
    if branch == target {
        return Err(fail(
            res,
            "off-target",
            "on-target",
            error(&[
                &format!("/hex-finalize was invoked on `{branch}`, which is its own target."),
                "finalize rewrites and force-pushes the branch it runs on.",
            ]),
            fix(&["switch to the branch you meant to finalize, then re-run."]),
        )
        .into());
    }
    push_check(res, "off-target", true);
    let wts = worktrees(root);
    if let Some((e, f)) = pipeline_halt(run, &wts) {
        return Err(fail(res, "primary-checkout", "not-primary", e, f).into());
    }
    push_check(res, "primary-checkout", true);
    let armed = armed_for(root, branch);
    res.insert("armed".into(), json!(armed));
    let Some(mut dirty) = dirty_paths(root, &run.homes.retro.path) else {
        return Err(fail(
            res,
            "clean-tree",
            "status-failed",
            error(&["`git status` failed, so the working tree cannot be shown to be clean."]),
            fix(&["git status   # read the error, repair the checkout, then re-run"]),
        )
        .into());
    };
    if git::current_branch(root).is_none() {
        dirty.push(("  ".to_owned(), "(a rebase is in progress)".to_owned()));
    }
    if !dirty.is_empty() {
        let (id, e, f) = dirty_halt(root, run.homes, branch, armed, &dirty);
        return Err(fail(res, "clean-tree", &id, e, f).into());
    }
    push_check(res, "clean-tree", true);
    Ok(())
}

/// Fetches once, records the pin and target sha, then halts 4 to 6.
fn remote_halts(run: &Run, res: &mut Res) -> Result<(), Stop> {
    let (root, branch, target, remote) = (run.root, run.branch, run.target.as_str(), run.remote);
    let local = rev(root, &format!("refs/heads/{branch}"));
    res.insert("local_sha".into(), opt_value(local.as_deref()));
    let fetched = fetch(root, remote, branch, target);
    res.insert("pin".into(), opt_value(fetched.pin.as_deref()));
    res.insert(
        "target_sha".into(),
        opt_value(fetched.target_sha.as_deref()),
    );
    res.insert("remote_branch".into(), opt_value(fetched.remote_branch));

    // halt 4: a failed fetch leaves the local target ref stale, so never count against it
    let counted = fetched.error.is_none().then(|| {
        git::run(
            root,
            &[
                "rev-list",
                "--count",
                &format!("{}..{branch}", opt(fetched.target_sha.as_deref())),
            ],
        )
    });
    if let Some(count) = &counted
        && count.success()
        && py_strip(&count.stdout) == "0"
    {
        return Err(fail(
            res,
            "has-commits",
            "no-commits",
            error(&[
                &format!("`{branch}` has no commits that `{target}` lacks — there is nothing to"),
                "recompose and nothing to open a pull request for.",
            ]),
            fix(&[
                &format!(
                    "git log --oneline {}   # confirm it is empty, then",
                    q(&format!("{target}..{branch}"))
                ),
                &pad(39, "# commit the work, or switch to"),
                &pad(39, "# the branch that carries it"),
            ]),
        )
        .into());
    }
    if counted.is_some() {
        push_check(res, "has-commits", true);
    }
    satellite_halt(run, res)?;
    if let Some(problem) = &fetched.error {
        return Err(fail(
            res,
            "fetch",
            "fetch-failed",
            error(&[
                &format!("the pre-flight fetch of `{remote}/{branch}` and `{remote}/{target}`"),
                &format!(
                    "failed: {}. With no fetched target there is nothing",
                    echo(problem)
                ),
                "trustworthy to rebase onto.",
            ]),
            fix(&[
                "restore remote access, then re-run. The local target ref is not a",
                "fallback — a stale base publishes commits the remote has never seen.",
            ]),
        )
        .into());
    }
    push_check(res, "fetch", true);
    if let Some(pin) = &fetched.pin {
        let target = fetched.target_sha.as_deref();
        pin_halt(run, res, pin, target, local.as_deref())?;
    }
    Ok(())
}

/// Halt 5: a federation satellite finalizes by hand.
fn satellite_halt(run: &Run, res: &mut Res) -> Result<(), Stop> {
    if let Some(lead) = &run.homes.federation_lead {
        let (key, plans) = satellite_text(&lead.value);
        return Err(fail(
            res,
            "not-satellite",
            "satellite",
            error(&[
                &format!("this repo is a federation satellite (key `{key}`) for active"),
                &format!("plan(s) {plans}; /hex-finalize is single-repo, and this"),
                "branch may be a row in the lead's `Repos:` ledger.",
            ]),
            fix(&[
                "finalize this branch by hand — the recomposition and the push are",
                "yours until federated finalize exists. Keep a backup ref before",
                "the rewrite and pin your own `--force-with-lease`. Do not re-run",
                "from the lead; that finalizes the lead's own branch, not this one.",
            ]),
        )
        .into());
    }
    push_check(res, "not-satellite", true);
    Ok(())
}

fn is_ancestor(root: &Path, old: &str, new: &str) -> bool {
    git::run(root, &["merge-base", "--is-ancestor", old, new]).success()
}

/// True when the remote commits landed on `target`: it has the patch of each, and right after the
/// last of them it held all their work.
fn landed(root: &Path, pin: &str, target: &str) -> bool {
    let range = format!("{target}...{pin}");
    // `git cherry` would leave the remote's merge commits out of this list.
    let missing = git::run(root, &["rev-list", "--cherry-pick", "--right-only", &range]);
    if !missing.success() || !py_strip(&missing.stdout).is_empty() {
        return false;
    }
    let twins = git::run(
        root,
        &[
            "rev-list",
            "--topo-order",
            "--cherry-mark",
            "--left-only",
            &range,
        ],
    );
    match splitlines(&twins.stdout)
        .into_iter()
        .find_map(|line| line.strip_prefix('='))
    {
        // A patch id ignores whitespace and position, so without the trees a different change passes.
        Some(last) => same_work(root, last, pin, last),
        None => is_ancestor(root, pin, target),
    }
}

/// The Fix of a rewrite that no longer equals the armed series, which still contains the pin.
fn rewrite_differs(branch: &str, armed: &str, short: &str) -> String {
    let keep = format!("backup/{branch}-{short}-rewrite");
    fix(&[
        &format!(
            "git range-diff {}   # what the rewrite changed",
            q(&format!("{armed}...{branch}"))
        ),
        "# keep the rewrite under its own name, then restore the original series",
        &format!(
            "git branch -f {} && git reset --hard {}",
            q(&keep),
            q(armed)
        ),
        &format!(
            "{} finalize inert   # releases the lock, then re-run",
            invocation::prefix()
        ),
    ])
}

/// Halt 6 (ii): a force-push must not discard what only the remote carries.
fn pin_halt(
    run: &Run,
    res: &mut Res,
    pin: &str,
    target: Option<&str>,
    local: Option<&str>,
) -> Result<(), Stop> {
    let (root, branch, remote) = (run.root, run.branch, run.remote);
    let tip = format!("refs/heads/{branch}");
    let armed = armed_sha(root, branch).filter(|armed| is_ancestor(root, pin, armed));
    let kept = is_ancestor(root, pin, &tip)
        || target.is_some_and(|t| {
            armed.as_ref().is_some_and(|a| same_work(root, t, a, &tip)) || landed(root, pin, t)
        });
    if !kept {
        let at_risk = q(&format!("{branch}..{remote}/{branch}"));
        let by_hand = || {
            fix(&[
                &format!("git log --oneline {at_risk}   # exactly what is at risk"),
                "# someone else's work → reconcile by hand, then re-run",
                "# work this checkout lost track of (fresh clone, hard reset, dropped",
                "#   reflog) → establish integration locally, e.g.",
                &format!(
                    "#   git rebase {}, then re-run",
                    q(&format!("{remote}/{branch}"))
                ),
                "# never force past this halt",
            ])
        };
        return Err(fail(
            res,
            "pin-ancestor",
            "pin-not-ancestor",
            error(&[
                &format!("the fetched tip of `{remote}/{branch}` ({pin}) is not an"),
                &format!(
                    "ancestor of `{branch}` ({}). This checkout has not",
                    opt(local)
                ),
                "integrated what the remote already carries, so a force-push would",
                "discard it.",
            ]),
            armed.map_or_else(by_hand, |_| {
                let short = git::run(root, &["rev-parse", "--short", &tip]).stdout;
                rewrite_differs(
                    branch,
                    &format!("backup/{branch}-pre-finalize"),
                    py_strip(&short),
                )
            }),
        )
        .into());
    }
    push_check(res, "pin-ancestor", true);
    Ok(())
}

/// Resolves the branch and target, fetches, and reports the first failing halt.
///
/// # Errors
/// A bad `--target` or `--remote` value.
pub(super) fn preflight(root: &Path, target: Option<&str>, remote: &str) -> Result<Res, Usage> {
    let cmd = "preflight";
    if remote.starts_with('-') {
        return Err(Usage(format!("invalid remote name: {}", repr(remote))));
    }
    if let Some(name) = target {
        need_branch(root, name, "target")?;
    }
    if !git::is_git(root) {
        return Ok(halt(
            cmd,
            "not-git",
            error(&[&format!(
                "`{}` is not inside a git repository.",
                shown(root)
            )]),
            fix(&["run /hex-finalize from the worktree that has the branch checked out."]),
            &[],
        ));
    }
    let homes = homes(find_memory(root).as_deref());
    let Some(branch) = cur_branch(root) else {
        return Ok(detached(
            cmd,
            "HEAD is detached: /hex-finalize rewrites and force-pushes a named branch.",
            "git switch <the branch you meant to finalize>, then re-run.",
        ));
    };
    let mut res = Res::new();
    res.insert("ok".into(), json!(false));
    res.insert("command".into(), json!("finalize preflight"));
    res.insert("branch".into(), json!(branch));
    res.insert("remote".into(), json!(remote));
    res.insert("checks".into(), json!([]));
    match stages(root, &homes, &branch, target, remote, &mut res) {
        Ok(()) => {
            res.insert("ok".into(), json!(true));
            Ok(res)
        }
        Err(Stop::Halt(halted)) => Ok(halted),
        Err(Stop::Usage(usage)) => Err(usage),
    }
}

fn stages(
    root: &Path,
    homes: &Homes,
    branch: &str,
    argument: Option<&str>,
    remote: &str,
    res: &mut Res,
) -> Result<(), Stop> {
    let (det, open_pr) = read_forge(root, homes, branch, res);
    let target = resolve_target(root, remote, argument, open_pr.as_ref(), res)?;
    if argument.is_some() {
        check_agrees(&det, open_pr.as_ref(), &target, res)?;
    }
    let run = Run {
        root,
        homes,
        remote,
        branch,
        target,
    };
    local_halts(&run, res)?;
    remote_halts(&run, res)
}
