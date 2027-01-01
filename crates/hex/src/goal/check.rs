//! `hex goal check`: the one DONE branch.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::file::{self, GoalFile, Limits, dod_hash, header, lit, open_items};
use super::queue_status::Spend;
use super::session::{Loops, lock, reread, write_session};
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::forge::{self, Kind, reads};
use crate::git;
use crate::invocation;
use crate::py::{py_split, py_strip, re, splitlines};
use crate::report::Refusal;

static PR_NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^#?(\d+)$"));
static PR_URL_RE: LazyLock<Regex> = LazyLock::new(|| re(r"/(?:pull|merge_requests)/(\d+)"));

/// What the forge says about the pull request head.
struct Ci {
    state: &'static str,
    detail: String,
    pr: Value,
}

impl Ci {
    fn new(state: &'static str, detail: impl Into<String>, pr: Value) -> Self {
        Self {
            state,
            detail: detail.into(),
            pr,
        }
    }

    fn to_json(&self) -> Value {
        json!({"state": self.state, "detail": self.detail, "pr": self.pr})
    }
}

/// The pull request number a `PR:` or `Source:` header names.
fn named_pr(text: &str) -> Option<u64> {
    let (pr, source) = (header(text, "PR"), header(text, "Source"));
    let first = |v: &Option<String>, re: &Regex| {
        v.as_deref()
            .and_then(|v| re.captures(v))
            .and_then(|c| c[1].parse().ok())
    };
    first(&pr, &PR_NUMBER_RE)
        .or_else(|| first(&pr, &PR_URL_RE))
        .or_else(|| first(&source, &PR_URL_RE))
}

/// The verdict of a GitHub status check rollup.
fn github_state(roll: &[Value]) -> &'static str {
    let text = |it: &Value, k: &str| {
        it.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let verdicts: BTreeSet<&str> = roll
        .iter()
        .map(|it| match text(it, "__typename").as_str() {
            "CheckRun" => {
                let done = text(it, "status") == "COMPLETED";
                if !done {
                    "pending"
                } else if matches!(
                    text(it, "conclusion").as_str(),
                    "SUCCESS" | "SKIPPED" | "NEUTRAL"
                ) {
                    "ok"
                } else {
                    "red"
                }
            }
            "StatusContext" => match text(it, "state").as_str() {
                "SUCCESS" => "ok",
                "PENDING" | "EXPECTED" => "pending",
                _ => "red",
            },
            _ => "red",
        })
        .collect();
    if verdicts.contains("red") {
        "red"
    } else if verdicts.contains("pending") {
        "pending"
    } else {
        "green"
    }
}

fn ci(top: &Path, text: &str, sha: &str) -> Ci {
    let det = forge::detect(top, None);
    if det.forge == Kind::None {
        return Ci::new("unverified", "no forge detected", Value::Null);
    }
    let mut n = named_pr(text).map(|n| json!(n));
    if n.is_none() && header(text, "PR").is_some() {
        return Ci::new(
            "unverified",
            "the PR line names no pull request number",
            Value::Null,
        );
    }
    if n.is_none() {
        let found = git::current_branch(top).and_then(|b| reads::pr_for(top, &det, &b));
        match found.and_then(|p| p.get("number").cloned()).filter(truthy) {
            Some(number) => n = Some(number),
            None => {
                return Ci::new(
                    "unverified",
                    "no pull request is named or found for the current branch",
                    Value::Null,
                );
            }
        }
    }
    let n = n.unwrap_or(Value::Null);
    let shown = n.as_str().map_or_else(|| n.to_string(), str::to_owned);
    let gh = det.forge == Kind::Github;
    let argv: Vec<&str> = if gh {
        vec![
            "gh",
            "pr",
            "view",
            &shown,
            "--json",
            "headRefOid,statusCheckRollup",
        ]
    } else {
        vec!["glab", "mr", "view", &shown, "-F", "json"]
    };
    let ran = forge::run(&argv, Some(top), forge::TIMEOUT);
    let data = (ran.code == 0)
        .then(|| serde_json::from_str::<Value>(&ran.stdout).ok())
        .flatten()
        .filter(Value::is_object);
    let Some(d) = data else {
        return Ci::new(
            "unverified",
            format!(
                "the forge read for {} #{shown} failed",
                if gh { "PR" } else { "MR" }
            ),
            n,
        );
    };
    let head = d
        .get(if gh { "headRefOid" } else { "sha" })
        .and_then(Value::as_str)
        .filter(|h| !h.is_empty());
    let Some(head) = head else {
        return Ci::new("unverified", "the forge named no head sha", n);
    };
    if head != sha {
        let short = |s: &str| s.chars().take(12).collect::<String>();
        return Ci::new(
            "stale",
            format!("PR head {} is not local HEAD {}", short(head), short(sha)),
            n,
        );
    }
    let state = if gh {
        let roll = d
            .get("statusCheckRollup")
            .and_then(Value::as_array)
            .filter(|r| !r.is_empty());
        let Some(roll) = roll else {
            return Ci::new("unverified", "the PR reports no checks", n);
        };
        github_state(roll)
    } else {
        let pipe = d
            .get("head_pipeline")
            .and_then(|p| p.get("status"))
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty());
        match pipe {
            None => return Ci::new("unverified", "the MR has no head pipeline", n),
            Some("success") => "green",
            Some("running" | "pending" | "created") => "pending",
            Some(_) => "red",
        }
    };
    let detail = if state == "green" {
        String::new()
    } else {
        format!("checks on the PR head are {state}")
    };
    Ci::new(state, detail, n)
}

/// Python truthiness of a pull request number.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `None` when the tree is clean (or only an earlier DONE line is uncommitted), else the reason.
fn dirty(top: &Path, rel: &str) -> Option<String> {
    let out = git::run(top, &["status", "--porcelain", "-z"]).stdout;
    let entries: Vec<&str> = out.split('\0').filter(|e| !e.is_empty()).collect();
    let name = |e: &str| e.chars().skip(3).collect::<String>();
    if entries.is_empty() {
        return None;
    }
    if let [only] = entries.as_slice()
        && (only.starts_with(" M") || only.starts_with("M "))
        && name(only) == rel
    {
        let diff = git::run(top, &["diff", "HEAD", "--", &lit(rel)]).stdout;
        // An empty diff line counts as body: Python's `"" in "+-"` holds.
        let body: Vec<&str> = splitlines(&diff)
            .into_iter()
            .filter(|l| l.is_empty() || l.starts_with(['+', '-']))
            .filter(|l| !l.starts_with("+++") && !l.starts_with("---"))
            .collect();
        if !body.is_empty() && body.iter().all(|l| l.starts_with("+Checked: ")) {
            return None;
        }
    }
    let shown: Vec<String> = entries.iter().take(5).map(|e| name(e)).collect();
    let more = if entries.len() > 5 { " ..." } else { "" };
    Some(format!("uncommitted changes: {}{more}", shown.join(", ")))
}

fn failed(id: &str, detail: impl Into<String>) -> Value {
    json!({"id": id, "detail": detail.into()})
}

/// Runs `hex goal check`.
pub(super) fn run(ctx: &Ctx, goal: &str) -> Outcome {
    check(ctx.root(), goal).unwrap_or_else(|r| r.outcome("goal check"))
}

/// The `protected` failure when a protected path changed since the session base.
fn protected_failure(top: &Path, s: &super::session::Session) -> Option<Value> {
    let text_of = |k: &str| {
        s.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let protected: Vec<String> = s
        .get("protected")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(lit)
        .collect();
    if protected.is_empty() {
        return None;
    }
    let base = text_of("base");
    let diff = |flag: &'static str| {
        let mut args = vec!["diff", flag, base.as_str(), "--"];
        args.extend(protected.iter().map(String::as_str));
        git::run(top, &args)
    };
    if diff("--quiet").success() {
        return None;
    }
    let out = diff("--name-only").stdout;
    let names: Vec<&str> = py_split(&out).take(5).collect();
    let shown = if names.is_empty() {
        "unknown".to_owned()
    } else {
        names.join(", ")
    };
    Some(failed("protected", format!("changed since base: {shown}")))
}

/// Appends the `Checked:` line of a DONE check to the goal file.
fn append_done_line(top: &Path, rel: &str, ci_state: &str) -> Result<(), Refusal> {
    let target = top.join(rel);
    let mut data = std::fs::read(&target).map_err(|e| file::write_failed(&e))?;
    if !data.ends_with(b"\n") {
        data.push(b'\n');
    }
    let line = format!(
        "Checked: {} DONE by {} goal check (ci: {ci_state})\n",
        file::stamp(),
        invocation::prefix()
    );
    data.extend_from_slice(line.as_bytes());
    crate::fsutil::atomic_replace(&target, &data).map_err(|e| file::write_failed(&e))
}

fn check(root: &Path, goal: &str) -> Result<Outcome, Refusal> {
    let g: GoalFile = file::load(root, goal)?;
    let (top, rel) = (&g.top, &g.rel);
    let loops = Loops::read(top)?;
    if let Some(owner) = loops.elsewhere(rel) {
        // Judged here, the DONE of this checkout would end the loop of another one.
        return Err(Refusal::new(
            format!("the goal loop of {rel} runs in another worktree"),
            format!("run it in {owner}"),
        ));
    }
    let read = loops
        .named(rel)
        .map(|(path, s)| (path.to_path_buf(), s.clone()));
    let mine = read.as_ref().map(|(_, s)| s);
    let mut fails = Vec::new();
    if mine.is_none() {
        fails.push(failed(
            "session",
            format!("no goal session for {rel}; run goal start"),
        ));
    }
    let open = open_items(&g.text);
    if open > 0 {
        fails.push(failed(
            "ticks",
            format!("{open} open item(s) in the Definition of done"),
        ));
    }
    let text_of = |s: &super::session::Session, k: &str| {
        s.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    if let Some(s) = mine {
        if dod_hash(&g.text) != text_of(s, "dod_sha") {
            fails.push(failed("dod", "the Definition of done changed since start"));
        }
        fails.extend(protected_failure(top, s));
    }
    let head = git::run(top, &["rev-parse", "HEAD"]);
    let ci = ci(top, &g.text, py_strip(&head.stdout));
    if matches!(ci.state, "pending" | "red" | "stale") {
        fails.push(failed("ci", ci.detail.clone()));
    }
    if let Some(reason) = dirty(top, rel) {
        fails.push(failed("clean", reason));
    }
    let done = fails.is_empty();
    let limits = Limits::of(&g.text);
    let spend = Spend::of(top, mine, Some(&g.text))?;
    let verdict = if done { "DONE" } else { "NOT DONE" };
    if let Some((path, first)) = &read {
        // The forge read above takes a while, so the write starts from a fresh read.
        let _lock = lock(top)?;
        let mut s = reread(top, rel, path, first)?;
        let ids: Vec<&Value> = fails.iter().map(|f| &f["id"]).collect();
        s.insert(
            "last_check".to_owned(),
            json!({"at": file::stamp(), "result": verdict, "failed": ids, "ci": ci.state}),
        );
        if done {
            s.insert("state".to_owned(), json!("done"));
            append_done_line(top, rel, ci.state)?;
        }
        write_session(path, &s)?;
    }
    let mut lines = vec![verdict.to_owned()];
    lines.extend(fails.iter().map(|f| {
        format!(
            "- {}: {}",
            f["id"].as_str().unwrap_or_default(),
            f["detail"].as_str().unwrap_or_default()
        )
    }));
    let note = if ci.detail.is_empty() {
        String::new()
    } else {
        format!(" ({})", ci.detail)
    };
    lines.push(format!("ci: {}{note}", ci.state));
    lines.extend(limits.tail(spend.as_ref().map(Spend::line)));
    let mut result = Map::new();
    for (k, v) in [
        ("ok", json!(done)),
        ("command", json!("goal check")),
        ("result", json!(verdict)),
        ("failed", Value::Array(fails)),
        ("ci", ci.to_json()),
        ("budget", json!(limits.budget)),
        ("deadline", json!(limits.deadline)),
        ("deadline_passed", json!(limits.passed)),
        (
            "spend",
            spend
                .as_ref()
                .map_or_else(|| json!("not measured"), Spend::to_json),
        ),
    ] {
        result.insert(k.to_owned(), v);
    }
    Ok(Outcome::envelope(result, lines))
}
