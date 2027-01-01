//! `review verdict`: close the round, count the gating findings and name the verdict (`review.py` `cmd_verdict`).

use std::path::Path;

use serde_json::{Map, Value, json};

use super::findings::{SEVERITIES, rank};
use super::gitio::{git_out, top, write_json, write_refusal};
use super::ledger::{cap, close_round, key, read_ledger};
use super::{Convergence, Gate, Tier};
use crate::brief::scan::scan;
use crate::plan::write::{Stranded, review_write};
use crate::py;
use crate::report::Refusal;
use crate::state::dossier::bounded;
use crate::worktree::graph::graph;

/// The arguments of `review verdict`.
pub(super) struct Opts<'a> {
    pub(super) ledger: Option<&'a str>,
    pub(super) call: i64,
    pub(super) round: i64,
    pub(super) tier: Option<Tier>,
    pub(super) gate: Gate,
    pub(super) convergence: Convergence,
    pub(super) sources_completed: i64,
    pub(super) adversary: &'a [String],
    pub(super) finder: &'a [String],
    pub(super) plan: Option<&'a str>,
}

/// A review source and whether it ran.
struct Source {
    name: String,
    ran: bool,
    reason: String,
}

/// A validated `NAME=ran` or `NAME=skipped:<reason>` spec.
fn source(spec: &str) -> Source {
    let (name, rest) = spec.split_once('=').unwrap_or((spec, ""));
    Source {
        name: name.to_owned(),
        ran: rest == "ran",
        reason: rest.strip_prefix("skipped:").unwrap_or_default().to_owned(),
    }
}

/// `{configured, ran, skipped: [{name, reason}]}`.
fn runs(items: &[Source]) -> Value {
    let skipped: Vec<Value> = items
        .iter()
        .filter(|i| !i.ran)
        .map(|i| json!({"name": i.name, "reason": i.reason}))
        .collect();
    json!({
        "configured": items.len(),
        "ran": items.iter().filter(|i| i.ran).count(),
        "skipped": skipped,
    })
}

/// `<name> ran` or `<name> skipped: <reason>`.
fn run_text(item: &Source) -> String {
    if item.ran {
        format!("{} ran", item.name)
    } else {
        format!("{} skipped: {}", item.name, bounded(&item.reason))
    }
}

fn text<'a>(rec: &'a Value, key: &str) -> &'a str {
    rec.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn line(rec: &Value) -> i64 {
    rec.get("line").and_then(Value::as_i64).unwrap_or_default()
}

fn severity(rec: &Value) -> Option<&str> {
    rec.get("severity").and_then(Value::as_str)
}

fn status(rec: &Value) -> &str {
    text(rec, "status")
}

/// The lines that name what earlier calls left open: it does not gate this call, and only a named act closes it.
fn earlier_open(led: &Value, key: &str, call: i64) -> Vec<String> {
    let left: Vec<&Value> = led
        .get("findings")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|f| f.values())
        .filter(|r| matches!(status(r), "open" | "oscillating"))
        .filter(|r| {
            r.get("last_round")
                .and_then(|l| l.get(0))
                .and_then(Value::as_i64)
                .is_some_and(|c| c < call)
        })
        .collect();
    if left.is_empty() {
        return Vec::new();
    }
    let mut out = vec![format!(
        "Open from earlier calls: {}, not counted above; close each with `hex review ledger --ledger {key} --fixed FP` after a re-check, or `--defer FP`",
        left.len()
    )];
    out.extend(left.iter().map(|r| {
        format!(
            "- {} [{}] {}:{} \u{2014} {}",
            text(r, "fingerprint"),
            severity(r).unwrap_or("ungraded"),
            text(r, "file"),
            line(r),
            bounded(text(r, "summary"))
        )
    }));
    out
}

/// The findings of this call that still gate the verdict.
fn gating(led: &Value, call: i64) -> (Vec<&Value>, Vec<&Value>) {
    let mine: Vec<&Value> = led
        .get("findings")
        .and_then(Value::as_object)
        .map(|f| f.values())
        .into_iter()
        .flatten()
        .filter(|r| {
            r.get("last_round")
                .and_then(|l| l.get(0))
                .and_then(Value::as_i64)
                == Some(call)
        })
        .collect();
    let gating = mine
        .iter()
        .copied()
        .filter(|r| {
            matches!(status(r), "open" | "oscillating")
                && r.get("actionable").is_some_and(|a| {
                    !matches!(a, Value::Null | Value::Bool(false)) && a.as_i64() != Some(0)
                })
        })
        .collect();
    (mine, gating)
}

/// The counts a verdict reports, in the ledger's key order.
fn counts(mine: &[&Value], gating: &[&Value]) -> Map<String, Value> {
    let among = |rows: &[&Value], f: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| f(r)).count();
    let mut out = Map::new();
    for s in SEVERITIES {
        out.insert(
            s.to_owned(),
            json!(among(gating, &|r| severity(r) == Some(s))),
        );
    }
    out.insert(
        "ungraded".to_owned(),
        json!(among(gating, &|r| severity(r).is_none())),
    );
    out.insert(
        "deferred".to_owned(),
        json!(among(mine, &|r| status(r) == "deferred")),
    );
    out.insert(
        "dropped".to_owned(),
        json!(among(mine, &|r| status(r) == "dropped")),
    );
    out.insert(
        "oscillating".to_owned(),
        json!(among(gating, &|r| status(r) == "oscillating")),
    );
    let mut by_source = Map::new();
    for r in gating {
        for s in r
            .get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let n = by_source.get(s).and_then(Value::as_i64).unwrap_or(0);
            by_source.insert(s.to_owned(), json!(n + 1));
        }
    }
    out.insert("by_source".to_owned(), Value::Object(by_source));
    out
}

fn count(counts: &Map<String, Value>, key: &str) -> i64 {
    counts.get(key).and_then(Value::as_i64).unwrap_or_default()
}

/// The verdict and the reasons for it.
fn decide(counts: &Map<String, Value>, opts: &Opts<'_>) -> (&'static str, Vec<String>) {
    let mut reasons = Vec::new();
    let mut verdict = "Approve";
    if count(counts, "block") > 0 {
        verdict = "Request Changes";
        reasons.push(format!("{} finding(s) at block", count(counts, "block")));
    }
    let ungraded = count(counts, "ungraded");
    let soft = count(counts, "high") + count(counts, "warn") + ungraded;
    let mut needs = Vec::new();
    if soft > 0 {
        let note = if ungraded > 0 {
            format!(" ({ungraded} ungraded, counted at warn)")
        } else {
            String::new()
        };
        needs.push(format!("{soft} finding(s) at high or warn{note}"));
    }
    if matches!(opts.gate, Gate::Red) {
        needs.push("a deterministic gate is red".to_owned());
    }
    if matches!(opts.convergence, Convergence::Unconverged) {
        needs.push("the review did not converge".to_owned());
    }
    if opts.sources_completed == 0 {
        needs.push("no review source completed".to_owned());
    }
    if !needs.is_empty() {
        reasons.extend(needs);
        if verdict == "Approve" {
            verdict = "Needs Work";
        }
    }
    if reasons.is_empty() {
        reasons.push("no gating findings".to_owned());
    }
    (verdict, reasons)
}

const fn gate_name(gate: Gate) -> &'static str {
    match gate {
        Gate::Green => "green",
        Gate::Red => "red",
        Gate::None => "none",
    }
}

const fn convergence_name(convergence: Convergence) -> &'static str {
    match convergence {
        Convergence::Converged => "converged",
        Convergence::Unconverged => "unconverged",
        Convergence::None => "none",
    }
}

/// The text report: headline, counts, sources, and one line per gating finding.
fn report(
    verdict: &str,
    reasons: &[String],
    counts: &Map<String, Value>,
    gating: &[&Value],
    opts: &Opts<'_>,
    (adversary, finder): (&[Source], &[Source]),
) -> Vec<String> {
    let c = |k: &str| count(counts, k);
    let ran = adversary.iter().filter(|i| i.ran).count();
    let skipped: String = adversary
        .iter()
        .filter(|i| !i.ran)
        .flat_map(|i| ["; ".to_owned(), run_text(i)])
        .collect();
    let finder_text = if finder.is_empty() {
        "none".to_owned()
    } else {
        finder.iter().map(run_text).collect::<Vec<_>>().join("; ")
    };
    let mut out = vec![
        format!("Verdict: {verdict} ({})", reasons.join("; ")),
        format!(
            "Findings: block {} \u{b7} high {} \u{b7} warn {} \u{b7} suggest {} \u{b7} ungraded {} \u{b7} deferred {}",
            c("block"),
            c("high"),
            c("warn"),
            c("suggest"),
            c("ungraded"),
            c("deferred")
        ),
        format!(
            "Gate: {} \u{b7} Convergence: {} \u{b7} Sources completed: {}",
            gate_name(opts.gate),
            convergence_name(opts.convergence),
            opts.sources_completed
        ),
        format!("Finder: {finder_text}"),
        format!("Adversary: {ran} of {} ran{skipped}", adversary.len()),
    ];
    let osc: Vec<String> = gating
        .iter()
        .filter(|r| status(r) == "oscillating")
        .map(|r| format!("{} {}:{}", text(r, "fingerprint"), text(r, "file"), line(r)))
        .collect();
    if !osc.is_empty() {
        out.push(format!("Oscillating: {}", osc.join(" ")));
    }
    let tagged = matches!(opts.tier, Some(Tier::High | Tier::Xhigh | Tier::Max));
    let mut order = gating.to_vec();
    // An ungraded finding sorts as warn.
    order.sort_by_key(|r| {
        let rk = rank(severity(r));
        (
            -i16::from(if rk == 0 { 2 } else { rk }),
            text(r, "file"),
            line(r),
        )
    });
    for r in order {
        let sev = severity(r).unwrap_or("ungraded");
        let tag = if tagged {
            format!("[{sev}] ")
        } else {
            String::new()
        };
        let sources: Vec<&str> = r
            .get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        out.push(format!(
            "- {tag}{}:{} \u{2014} {} ({})",
            text(r, "file"),
            line(r),
            bounded(text(r, "summary")),
            sources.join(", ")
        ));
    }
    out
}

/// Writes the plan's State from the verdict (`review_write`): the head of the round, and on an approve the
/// chains the review could not land, stranded or waiting.
fn write_plan(
    root: &Path,
    top: &Path,
    led: &Value,
    plan: &str,
    opts: &Opts<'_>,
    verdict: &str,
) -> Value {
    let recorded = led
        .get("rounds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|r| {
            r.get("call").and_then(Value::as_i64) == Some(opts.call)
                && r.get("round").and_then(Value::as_i64) == Some(opts.round)
        })
        .map(|r| text(r, "head_sha"))
        .filter(|h| !h.is_empty());
    let head = recorded.map_or_else(
        || py::py_strip(&git_out(top, &["rev-parse", "HEAD"]).1).to_owned(),
        str::to_owned,
    );
    let (mut stranded, mut waiting) = (Vec::new(), Vec::new());
    if verdict == "Approve"
        && let Ok(g) = graph(root, Path::new(plan))
    {
        let sc = scan(root, &g);
        stranded.extend(sc.stranded.into_iter().map(|s| Stranded {
            id: s.id,
            blocked_by: s.blocked_by,
        }));
        waiting.extend(sc.waiting.into_iter().map(|w| {
            let on: Vec<String> = w.on.into_iter().map(|(token, _)| token).collect();
            format!("{} waiting on {}", w.id, on.join("+"))
        }));
    }
    let w = review_write(
        root,
        Path::new(plan),
        verdict,
        &head,
        opts.round >= 2,
        &stranded,
        &waiting,
    );
    json!({"plan": w.plan, "from": w.from, "to": w.to, "wrote": w.wrote, "note": w.note})
}

/// The `Plan:` line a written plan adds to the report.
fn plan_line(w: &Value) -> String {
    let wrote = w.get("wrote").and_then(Value::as_array);
    let mut parts: Vec<&str> = wrote
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let note = w.get("note").and_then(Value::as_str);
    parts.extend(note);
    let shown = |k: &str| match w.get(k) {
        Some(Value::String(s)) => s.clone(),
        _ => "None".to_owned(),
    };
    let tail = if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join("; "))
    };
    format!(
        "Plan: {} {} -> {}{tail}",
        shown("plan"),
        shown("from"),
        shown("to")
    )
}

/// Closes the round, counts what still gates and names the verdict; exits 0 on every verdict.
///
/// # Errors
/// A refusal for a call or round over the cap (as `review add`), outside a repository, for a bad key or an
/// unreadable ledger, and for a failed write.
pub(super) fn run(root: &Path, opts: &Opts<'_>) -> Result<Map<String, Value>, Refusal> {
    cap(opts.call, opts.round)?;
    let top = top(root)?;
    let key = key(&top, opts.ledger)?;
    let (path, mut led) = read_ledger(&top, &key)?;
    let fixed = close_round(&mut led, opts.call, opts.round);
    if !fixed.is_empty() {
        write_json(&path, &led).map_err(|e| write_refusal(&e, &path))?;
    }
    let (mine, gating) = gating(&led, opts.call);
    let counts = counts(&mine, &gating);
    let (verdict, reasons) = decide(&counts, opts);
    let adversary: Vec<Source> = opts.adversary.iter().map(|s| source(s)).collect();
    let finder: Vec<Source> = opts.finder.iter().map(|s| source(s)).collect();
    let mut lines = report(
        verdict,
        &reasons,
        &counts,
        &gating,
        opts,
        (&adversary, &finder),
    );
    lines.extend(earlier_open(&led, &key, opts.call));
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(true));
    res.insert("command".to_owned(), json!("review verdict"));
    res.insert("verdict".to_owned(), json!(verdict));
    res.insert("reasons".to_owned(), json!(reasons));
    res.insert("counts".to_owned(), Value::Object(counts));
    res.insert("fixed".to_owned(), json!(fixed));
    res.insert("adversary".to_owned(), runs(&adversary));
    res.insert(
        "finder".to_owned(),
        if finder.is_empty() {
            Value::Null
        } else {
            runs(&finder)
        },
    );
    let plan = opts.plan.filter(|p| !p.is_empty());
    let written = plan.map(|p| write_plan(root, &top, &led, p, opts, verdict));
    if let Some(w) = &written {
        lines.push(plan_line(w));
    }
    res.insert("report".to_owned(), json!(lines));
    if let Some(w) = written {
        res.insert("plan".to_owned(), w);
    }
    Ok(res)
}

/// The text lines of a verdict result: its report.
pub(super) fn verdict_lines(res: &Map<String, Value>) -> Vec<String> {
    res.get("report")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, init, put};

    #[test]
    fn a_source_spec_splits_into_name_ran_and_reason() {
        let ran = source("a=ran");
        assert!(ran.ran && ran.name == "a" && ran.reason.is_empty());
        let skipped = source("b=skipped:no time");
        assert!(!skipped.ran && skipped.reason == "no time");
        assert_eq!(run_text(&skipped), "b skipped: \"no time\"");
    }

    #[test]
    fn a_gating_finding_of_another_call_is_not_counted() {
        let led = json!({"findings": {
            "a": {"last_round": [1, 1], "status": "open", "actionable": true, "severity": "block", "sources": ["finder"]},
            "b": {"last_round": [2, 1], "status": "open", "actionable": true, "severity": "block", "sources": ["finder"]},
            "c": {"last_round": [1, 1], "status": "deferred", "actionable": true, "severity": "warn", "sources": []},
        }});
        let (mine, gate) = gating(&led, 1);
        assert_eq!((mine.len(), gate.len()), (2, 1));
        let c = counts(&mine, &gate);
        assert_eq!(count(&c, "block"), 1);
        assert_eq!(count(&c, "deferred"), 1);
    }

    fn opts(call: i64, round: i64) -> Opts<'static> {
        Opts {
            ledger: Some("k"),
            call,
            round,
            tier: None,
            gate: Gate::Green,
            convergence: Convergence::None,
            sources_completed: 1,
            adversary: &[],
            finder: &[],
            plan: None,
        }
    }

    #[test]
    fn a_verdict_refuses_the_rounds_that_add_refuses() {
        let dir = init();
        put(dir.path(), "a", "x");
        commit(dir.path(), "x");
        for (call, round) in [(1, 4), (4, 1), (0, 1), (1, 0)] {
            let refused = run(dir.path(), &opts(call, round)).expect_err("over the cap");
            assert_eq!(
                refused.error,
                format!("call {call} round {round} is over the cap")
            );
        }
        let last = run(dir.path(), &opts(3, 3)).expect("the last round");
        assert_eq!(last["verdict"], "Approve");
    }

    #[test]
    fn what_an_earlier_call_left_open_is_listed_until_it_is_closed() {
        let led = json!({"findings": {
            "a": {"fingerprint": "a", "last_round": [1, 3], "status": "open", "severity": "warn", "file": "x.rs", "line": 4, "summary": "s"},
            "b": {"fingerprint": "b", "last_round": [1, 3], "status": "fixed"},
            "c": {"fingerprint": "c", "last_round": [2, 1], "status": "open"},
            "d": {"fingerprint": "d", "last_round": [3, 1], "status": "open"},
        }});
        let lines = earlier_open(&led, "k", 2);
        assert!(lines[0].starts_with("Open from earlier calls: 1, not counted"));
        assert_eq!(lines[1..], ["- a [warn] x.rs:4 \u{2014} \"s\""]);
        assert!(lines[0].contains("`hex review ledger --ledger k --fixed FP`"));
        assert_eq!(earlier_open(&led, "k", 1), Vec::<String>::new());
    }
}
