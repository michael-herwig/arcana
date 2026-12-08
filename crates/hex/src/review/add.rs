//! `review add`: record a round of findings in the ledger (`review.py` `cmd_add`).

use std::path::Path;

use serde_json::{Map, Value, json};

use super::findings::{Stdin, dedup, normalise_all, read_findings, text_range};
use super::gitio::{top, write_json, write_refusal};
use super::ledger::{apply, cap, key, read_ledger};
use super::range::Range;
use crate::report::Refusal;

/// The arguments of `review add`.
pub(super) struct Opts<'a> {
    pub(super) head: Option<&'a str>,
    pub(super) worktree: bool,
    pub(super) ledger: Option<&'a str>,
    pub(super) call: i64,
    pub(super) round: i64,
    pub(super) findings: &'a str,
    pub(super) base: Option<&'a str>,
}

/// Replaces the entry of `(call, round)` in the ledger's `rounds` with the range this round reviewed.
fn record_round(led: &mut Value, opts: &Opts<'_>, rng: &Range) -> Result<(), Refusal> {
    let lines = rng.stats()?.lines;
    let is_this = |r: &Value| {
        r.get("call").and_then(Value::as_i64) == Some(opts.call)
            && r.get("round").and_then(Value::as_i64) == Some(opts.round)
    };
    if let Some(rounds) = led.get_mut("rounds").and_then(Value::as_array_mut) {
        rounds.retain(|r| !is_this(r));
        rounds.push(json!({
            "call": opts.call,
            "round": opts.round,
            "base_sha": rng.base,
            "head_sha": rng.head,
            "lines": lines,
        }));
    }
    Ok(())
}

/// Adds the round `(call, round)` of an input to the ledger; every finding of a gate batch marks the round.
///
/// # Errors
/// A refusal for a call or round over the cap, outside a repository, for an unreadable input or ledger, for a
/// bad key, head or base, and for a failed write.
pub(super) fn run(
    root: &Path,
    opts: &Opts<'_>,
    stdin: Stdin<'_>,
) -> Result<Map<String, Value>, Refusal> {
    cap(opts.call, opts.round)?;
    let top = top(root)?;
    let (records, gate_batch) = read_findings(opts.findings, stdin)?;
    let key = key(&top, opts.ledger)?;
    let range = text_range(&top, opts.worktree, opts.head)?;
    let (good, rejected) =
        normalise_all(&records, &|p| range.as_ref().and_then(|r| r.head_text(p)));
    let batch = dedup(good);
    let (path, mut led) = read_ledger(&top, &key)?;
    let applied = apply(&mut led, &batch, opts.call, opts.round);
    if gate_batch && let Some(obj) = led.as_object_mut() {
        let pos = json!([opts.call, opts.round]);
        let rounds = obj.entry("gate_rounds").or_insert_with(|| json!([]));
        if let Some(seen) = rounds.as_array_mut()
            && !seen.contains(&pos)
        {
            seen.push(pos);
        }
    }
    if let Some(base) = opts.base.filter(|b| !b.is_empty()) {
        let rng = Range::make(&top, opts.worktree, opts.head, base)?;
        record_round(&mut led, opts, &rng)?;
    }
    write_json(&path, &led).map_err(|e| write_refusal(&e, &path))?;
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(true));
    res.insert("command".to_owned(), json!("review add"));
    res.insert("ledger".to_owned(), json!(path.to_string_lossy()));
    res.insert("added".to_owned(), json!(applied.added));
    res.insert("merged".to_owned(), json!(applied.merged));
    res.insert("persistent".to_owned(), json!(applied.persistent));
    res.insert("oscillating".to_owned(), json!(applied.oscillating));
    res.insert("rejected".to_owned(), Value::Array(rejected));
    Ok(res)
}

/// The text lines of an add result.
pub(super) fn add_lines(res: &Map<String, Value>) -> Vec<String> {
    let count = |k: &str| res.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    let at = res
        .get("ledger")
        .and_then(Value::as_str)
        .unwrap_or_default();
    vec![
        format!(
            "added {}, merged {}, persistent {}, oscillating {}, rejected {}",
            count("added"),
            count("merged"),
            count("persistent"),
            count("oscillating"),
            count("rejected")
        ),
        format!("ledger: {at}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, g, init, put};

    fn opts<'a>(findings: &'a str, call: i64, round: i64, base: Option<&'a str>) -> Opts<'a> {
        Opts {
            head: None,
            worktree: false,
            ledger: Some("k"),
            call,
            round,
            findings,
            base,
        }
    }

    fn feed(text: &str) -> impl Fn() -> std::io::Result<Vec<u8>> {
        let bytes = text.as_bytes().to_vec();
        move || Ok(bytes.clone())
    }

    fn repo_with_two_commits() -> (tempfile::TempDir, String) {
        let dir = init();
        put(dir.path(), "a.py", "def alpha():\n    return 1\n");
        let first = commit(dir.path(), "one");
        put(dir.path(), "a.py", "def alpha():\n    return 2\n");
        commit(dir.path(), "two");
        (dir, first)
    }

    #[test]
    fn a_round_is_recorded_with_its_range_and_replaced_by_a_rerun() {
        let (dir, first) = repo_with_two_commits();
        let item = r#"[{"file": "a.py", "line": 2, "summary": "bad", "severity": "warn"}, 7]"#;
        let stdin = feed(item);
        let res = run(dir.path(), &opts("-", 1, 1, Some(&first)), &stdin).expect("add");
        assert_eq!(res["added"].as_array().map(Vec::len), Some(1));
        assert_eq!(
            res["rejected"],
            json!([{"index": 1, "error": "a finding is a JSON object"}])
        );
        let again = run(dir.path(), &opts("-", 1, 1, Some(&first)), &stdin).expect("again");
        assert_eq!(again["merged"].as_array().map(Vec::len), Some(1));
        let path = res["ledger"].as_str().expect("path");
        let led: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
        let rounds = led["rounds"].as_array().expect("rounds");
        assert_eq!(rounds.len(), 1);
        assert_eq!(
            (rounds[0]["base_sha"].clone(), rounds[0]["lines"].clone()),
            (json!(first), json!(2))
        );
        let finding = led["findings"]
            .as_object()
            .expect("findings")
            .values()
            .next()
            .expect("one");
        assert_eq!(
            (finding["symbol"].clone(), finding["anchor"].clone()),
            (json!("alpha"), json!("return 2"))
        );
        assert_eq!(finding["seen"], 2);
        assert_eq!(
            add_lines(&res)[0],
            "added 1, merged 0, persistent 0, oscillating 0, rejected 1"
        );
    }

    #[test]
    fn a_gate_batch_marks_its_round_once() {
        let (dir, _) = repo_with_two_commits();
        let batch = r#"{"findings": [{"file": "a.py", "summary": "s", "source": "gate", "class": "secret"}]}"#;
        let stdin = feed(batch);
        for _ in 0..2 {
            run(dir.path(), &opts("-", 2, 1, None), &stdin).expect("add");
        }
        let (_, led) = read_ledger(dir.path(), "k").expect("ledger");
        assert_eq!(led["gate_rounds"], json!([[2, 1]]));
        let keys: Vec<_> = led.as_object().expect("object").keys().collect();
        assert_eq!(keys, ["v", "key", "findings", "rounds", "gate_rounds"]);
        let plain = feed("[]");
        run(dir.path(), &opts("-", 1, 1, None), &plain).expect("plain");
        let (_, led) = read_ledger(dir.path(), "k").expect("ledger");
        assert_eq!(led["gate_rounds"], json!([[2, 1]]));
    }

    #[test]
    fn an_add_refuses_a_cap_a_bad_head_a_bad_base_and_unreadable_input() {
        let (dir, _) = repo_with_two_commits();
        let stdin = feed("[]");
        let over = run(dir.path(), &opts("-", 4, 1, None), &stdin).expect_err("cap");
        assert_eq!(over.error, "call 4 round 1 is over the cap");
        let base = run(dir.path(), &opts("-", 1, 1, Some("nope")), &stdin).expect_err("base");
        assert_eq!(base.error, "nope is not a valid revision");
        let mut with_head = opts("-", 1, 1, None);
        with_head.head = Some("nope");
        assert!(run(dir.path(), &with_head, &stdin).is_err());
        let bad = feed("[");
        let unread = run(dir.path(), &opts("-", 1, 1, None), &bad).expect_err("input");
        assert!(unread.error.starts_with("cannot read findings from -: "));
        g(dir.path(), &["checkout", "-q", "--detach"]);
        let no_key = Opts {
            ledger: None,
            ..opts("-", 1, 1, None)
        };
        let detached = run(dir.path(), &no_key, &stdin).expect_err("detached");
        assert_eq!(
            detached.error,
            "HEAD is detached, so there is no default ledger key"
        );
    }

    #[test]
    fn a_long_key_still_writes_its_ledger() {
        let (dir, _) = repo_with_two_commits();
        let long = "\u{e9}".repeat(40);
        let o = Opts {
            ledger: Some(&long),
            ..opts("-", 1, 1, None)
        };
        run(dir.path(), &o, &feed("[]")).expect("long key");
    }
}
