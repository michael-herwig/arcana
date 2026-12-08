//! `review anchor`: resolve the range a round reviews (`review.py` `cmd_anchor`).

use std::path::Path;

use serde_json::{Map, Value, json};

use super::gitio::{heads, is_ancestor, merge_base, resolve, top};
use super::ident::shown;
use super::ledger::{key, read_ledger};
use super::range::Range;
use crate::report::Refusal;

/// The arguments of `review anchor`.
pub(super) struct Opts<'a> {
    pub(super) head: Option<&'a str>,
    pub(super) worktree: bool,
    pub(super) base: Option<&'a str>,
    pub(super) anchor: Option<&'a str>,
    pub(super) fallback: Option<&'a str>,
    pub(super) fix_round: bool,
    pub(super) ledger: Option<&'a str>,
    pub(super) call: Option<i64>,
}

/// The first 12 characters of a revision.
pub(super) fn short12(sha: &str) -> String {
    sha.chars().take(12).collect()
}

/// An untrusted revision echo: other characters become `?`, cut to 12.
fn short_echo(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._/@^~+-".contains(c) {
                c
            } else {
                '?'
            }
        })
        .take(12)
        .collect()
}

/// An empty string counts as absent, as Python's truthiness has it.
fn given(text: Option<&str>) -> Option<&str> {
    text.filter(|t| !t.is_empty())
}

/// Compares the fix delta with round 1 of `call` in the ledger: the base of a full reread when the delta is
/// larger, and the reason the kind was decided.
fn fix_round_ledger(
    top: &Path,
    rng: &Range,
    ledger: &str,
    call: i64,
) -> Result<(Option<String>, Option<String>), Refusal> {
    let (_, led) = read_ledger(top, &key(top, Some(ledger))?)?;
    let is = |round: &Value, name: &str, want: i64| {
        round.get(name).and_then(Value::as_i64) == Some(want)
    };
    let first = led
        .get("rounds")
        .and_then(Value::as_array)
        .and_then(|rounds| {
            rounds
                .iter()
                .rfind(|r| is(r, "call", call) && is(r, "round", 1))
        });
    let Some(first) = first else {
        return Ok((None, Some("no round 1 recorded".to_owned())));
    };
    let delta = i64::try_from(rng.stats()?.lines).unwrap_or(i64::MAX);
    let lines = first.get("lines").and_then(Value::as_i64).unwrap_or(0);
    match first.get("base_sha").and_then(Value::as_str) {
        Some(base) if delta > lines => Ok((
            Some(base.to_owned()),
            Some(format!("delta {delta} lines exceeds round 1's {lines}")),
        )),
        _ => Ok((None, None)),
    }
}

/// How an anchor argument settles against the fallback: the base to use, or why the fallback stands.
fn pick_anchor(
    top: &Path,
    wanted: &str,
    head_commit: &str,
    fallback: (&str, &str),
    merge: &str,
) -> (Option<String>, Option<String>) {
    let (fb, fallback_ref) = fallback;
    let Ok(a) = resolve(top, wanted) else {
        return (
            None,
            Some(format!("anchor {} does not resolve", short_echo(wanted))),
        );
    };
    if !is_ancestor(top, &a, head_commit) {
        let reason = format!("anchor {} is not reachable from head", short12(&a));
        return (None, Some(reason));
    }
    if is_ancestor(top, &a, fb) && a != merge {
        let reason = format!("anchor {} is already behind {fallback_ref}", short12(&a));
        return (None, Some(reason));
    }
    (Some(a), None)
}

/// Resolves the review range of a round.
///
/// # Errors
/// A refusal for a bad revision, a fix round without its base, a base that is not an ancestor of the head, a
/// half-given ledger and call, or an unreadable ledger.
pub(super) fn anchor(root: &Path, opts: &Opts<'_>) -> Result<Map<String, Value>, Refusal> {
    let top = top(root)?;
    let (head_sha, head_commit) = heads(&top, opts.worktree, opts.head)?;
    let fallback_ref = given(opts.fallback).unwrap_or("main");
    let mut reason: Option<String> = None;
    let mut kind_reason: Option<String> = None;
    let kind;
    let merge;
    let rng;
    if opts.fix_round {
        let Some(base_arg) = given(opts.base) else {
            return Err(Refusal::new(
                "--fix-round needs --base, the sha the previous round reviewed",
                "pass --base <the previous round's head sha>",
            ));
        };
        let base = resolve(&top, base_arg)?;
        if !is_ancestor(&top, &base, &head_commit) {
            return Err(Refusal::new(
                format!("{} is not an ancestor of head", short12(&base)),
                "pass the sha the previous round reviewed, or run a fresh review",
            ));
        }
        merge = base.clone();
        let mut next = Range::new(&top, base, head_sha.clone());
        let ledger = given(opts.ledger);
        let call = opts.call.filter(|&c| c != 0);
        if ledger.is_some() != call.is_some() {
            return Err(Refusal::new(
                "--ledger and --call go together",
                "pass both, or neither",
            ));
        }
        let mut found = "fix-round";
        if let (Some(ledger), Some(call)) = (ledger, call) {
            let (reread, why) = fix_round_ledger(&top, &next, ledger, call)?;
            kind_reason = why;
            if let Some(base) = reread {
                found = "full-reread";
                next = Range::new(&top, base, head_sha.clone());
            }
        }
        kind = found;
        rng = next;
    } else if let Some(base_arg) = given(opts.base) {
        let base_in = resolve(&top, base_arg)?;
        merge = merge_base(&top, &base_in, &head_commit)?;
        kind = "branch";
        rng = Range::new(&top, merge.clone(), head_sha.clone());
    } else {
        let fb = resolve(&top, fallback_ref)?;
        merge = merge_base(&top, &fb, &head_commit)?;
        let mut found = "branch";
        let mut base = merge.clone();
        if let Some(wanted) = given(opts.anchor) {
            let (picked, why) =
                pick_anchor(&top, wanted, &head_commit, (&fb, fallback_ref), &merge);
            reason = why;
            if let Some(a) = picked {
                found = "anchor";
                base = a;
            }
        }
        kind = found;
        rng = Range::new(&top, base, head_sha.clone());
    }
    let stats = rng.stats()?;
    let mut paths: Vec<String> = rng.files()?.iter().map(|f| shown(&f.path)).collect();
    paths.sort();
    paths.dedup();
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(true));
    res.insert("command".to_owned(), json!("review anchor"));
    res.insert("kind".to_owned(), json!(kind));
    res.insert("base_sha".to_owned(), json!(rng.base));
    res.insert("head_sha".to_owned(), json!(head_sha));
    res.insert("worktree".to_owned(), json!(head_sha.is_none()));
    res.insert("merge_base".to_owned(), json!(merge));
    res.insert("fallback_reason".to_owned(), json!(reason));
    res.insert("reason".to_owned(), json!(kind_reason));
    res.insert("files".to_owned(), json!(stats.files));
    res.insert("insertions".to_owned(), json!(stats.insertions));
    res.insert("deletions".to_owned(), json!(stats.deletions));
    res.insert("lines".to_owned(), json!(stats.lines));
    res.insert("empty".to_owned(), json!(stats.empty));
    res.insert("paths".to_owned(), json!(paths));
    let at = head_sha.as_deref().unwrap_or("WORKTREE");
    res.insert("range".to_owned(), json!(format!("{}..{at}", rng.base)));
    let skipped = rng.skipped_json()?;
    if !skipped.is_empty() {
        res.insert("skipped".to_owned(), Value::Array(skipped));
    }
    Ok(res)
}

/// The text lines of an anchor result.
pub(super) fn anchor_lines(res: &Map<String, Value>) -> Vec<String> {
    let text = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or_default();
    let number = |k: &str| res.get(k).and_then(Value::as_u64).unwrap_or_default();
    let head = res
        .get("head_sha")
        .and_then(Value::as_str)
        .unwrap_or("WORKTREE");
    let mut out = vec![format!(
        "range {}..{} ({}) \u{b7} {} files, +{} -{}",
        short12(text("base_sha")),
        short12(head),
        text("kind"),
        number("files"),
        number("insertions"),
        number("deletions"),
    )];
    if !text("fallback_reason").is_empty() {
        out.push(format!("fallback: {}", text("fallback_reason")));
    }
    if !text("reason").is_empty() {
        out.push(format!("reason: {}", text("reason")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, g, init, put};

    fn opts<'a>() -> Opts<'a> {
        Opts {
            head: None,
            worktree: false,
            base: None,
            anchor: None,
            fallback: None,
            fix_round: false,
            ledger: None,
            call: None,
        }
    }

    /// `main` with two commits, then `topic` with two more.
    fn topic() -> (tempfile::TempDir, [String; 3]) {
        let dir = init();
        put(dir.path(), "z.txt", "z\n");
        commit(dir.path(), "zero");
        put(dir.path(), "a.txt", "one\n");
        let m = commit(dir.path(), "one");
        g(dir.path(), &["checkout", "-q", "-b", "topic"]);
        put(dir.path(), "a.txt", "one\ntwo\n");
        let t1 = commit(dir.path(), "two");
        put(dir.path(), "b.txt", "x\ny\n");
        let t2 = commit(dir.path(), "three");
        (dir, [m, t1, t2])
    }

    fn text<'a>(res: &'a Map<String, Value>, k: &str) -> &'a str {
        res.get(k).and_then(Value::as_str).unwrap_or_default()
    }

    #[test]
    fn the_default_range_is_the_branch_off_main() {
        let (dir, [m, _, t2]) = topic();
        let res = anchor(dir.path(), &opts()).expect("anchor");
        assert_eq!(text(&res, "kind"), "branch");
        assert_eq!(text(&res, "base_sha"), m);
        assert_eq!(text(&res, "head_sha"), t2);
        assert_eq!(res.get("lines"), Some(&json!(3)));
        assert_eq!(res.get("paths"), Some(&json!(["a.txt", "b.txt"])));
        assert_eq!(text(&res, "range"), format!("{m}..{t2}"));
        assert!(res.get("skipped").is_none());
        assert_eq!(
            anchor_lines(&res),
            [format!(
                "range {}..{} (branch) \u{b7} 2 files, +3 -0",
                short12(&m),
                short12(&t2)
            )]
        );
    }

    #[test]
    fn an_anchor_narrows_the_range_or_the_fallback_says_why() {
        let (dir, [_, t1, _]) = topic();
        let mut o = opts();
        o.anchor = Some(&t1);
        let res = anchor(dir.path(), &o).expect("anchor");
        assert_eq!(
            (text(&res, "kind"), text(&res, "base_sha")),
            ("anchor", &*t1)
        );
        o.anchor = Some("nosuch");
        let res = anchor(dir.path(), &o).expect("anchor");
        assert_eq!(text(&res, "kind"), "branch");
        assert_eq!(
            text(&res, "fallback_reason"),
            "anchor nosuch does not resolve"
        );
        o.anchor = Some("main~1");
        let res = anchor(dir.path(), &o).expect("anchor");
        assert!(text(&res, "fallback_reason").ends_with("is already behind main"));
    }

    #[test]
    fn a_fix_round_needs_its_base_and_both_ledger_flags() {
        let (dir, [_, t1, _]) = topic();
        let mut o = opts();
        o.fix_round = true;
        let err = anchor(dir.path(), &o).expect_err("no base");
        assert_eq!(
            err.error,
            "--fix-round needs --base, the sha the previous round reviewed"
        );
        o.base = Some(&t1);
        let res = anchor(dir.path(), &o).expect("fix round");
        assert_eq!(
            (text(&res, "kind"), text(&res, "merge_base")),
            ("fix-round", &*t1)
        );
        o.ledger = Some("k");
        let err = anchor(dir.path(), &o).expect_err("ledger alone");
        assert_eq!(err.error, "--ledger and --call go together");
    }

    #[test]
    fn a_fix_round_rereads_when_its_delta_outgrows_round_one() {
        let (dir, [m, t1, _]) = topic();
        let ledger = dir.path().join(".git/hex/review/ledger");
        std::fs::create_dir_all(&ledger).expect("mkdir");
        let round = |lines: i64, base: &str| {
            json!({"v": 1, "key": "k", "findings": {}, "rounds": [
                {"call": 1, "round": 1, "lines": lines, "base_sha": base}]})
        };
        let mut o = opts();
        o.fix_round = true;
        o.base = Some(&t1);
        o.ledger = Some("k");
        o.call = Some(1);
        std::fs::write(ledger.join("k.json"), round(1, &m).to_string()).expect("write");
        let res = anchor(dir.path(), &o).expect("reread");
        assert_eq!(text(&res, "kind"), "full-reread");
        assert_eq!(text(&res, "reason"), "delta 2 lines exceeds round 1's 1");
        assert_eq!(
            (text(&res, "base_sha"), text(&res, "merge_base")),
            (&*m, &*t1)
        );
        std::fs::write(ledger.join("k.json"), round(9, &m).to_string()).expect("write");
        let res = anchor(dir.path(), &o).expect("delta");
        assert_eq!(text(&res, "kind"), "fix-round");
        o.call = Some(2);
        let res = anchor(dir.path(), &o).expect("no round");
        assert_eq!(text(&res, "reason"), "no round 1 recorded");
    }
}
