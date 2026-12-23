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
    use crate::review::{gates, ledger};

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

    /// The fingerprint and status of every ledger finding.
    fn states(dir: &Path) -> Vec<(String, String)> {
        let (_, led) = read_ledger(dir, "k").expect("ledger");
        led["findings"]
            .as_object()
            .expect("findings")
            .iter()
            .map(|(fp, f)| (fp.clone(), f["status"].as_str().unwrap_or("").to_owned()))
            .collect()
    }

    /// Adds what the gates find over `base..HEAD` as round `round`.
    fn gate_round(dir: &Path, base: &str, round: i64) -> Map<String, Value> {
        let range = gates::Opts {
            head: Some("HEAD"),
            worktree: false,
            base,
        };
        let found = Value::Object(gates::gates(dir, &range).expect("gates")).to_string();
        run(dir, &opts("-", 1, round, Some(base)), &feed(&found)).expect("add")
    }

    #[test]
    fn an_unchanged_gate_finding_stays_deferred_and_a_new_one_opens() {
        let dir = init();
        let dir = dir.path();
        let test = "fn helper() {\n    x();\n}\n#[test]\nfn a() {\n    assert!(one);\n    assert!(two);\n}\n#[test]\nfn b() {}\n";
        put(dir, "tests/t.rs", test);
        put(dir, "CLAUDE.md", "# x\n");
        let base = commit(dir, "base");
        let weaker = test
            .replace("    assert!(two);\n", "")
            .replace("#[test]\nfn b", "#[test]\n#[ignore]\nfn b");
        put(dir, "tests/t.rs", &weaker);
        put(dir, "CLAUDE.md", "# x\nclass act\n");
        commit(dir, "round 1");
        let first = gate_round(dir, &base, 1);
        assert_eq!(first["added"].as_array().map(Vec::len), Some(3));
        let all: Vec<String> = states(dir).into_iter().map(|(fp, _)| fp).collect();
        let defer = ledger::Opts {
            ledger: Some("k"),
            grade: &[],
            defer: &all,
            drop: &[],
            fixed: &[],
            reset: false,
        };
        ledger::run(dir, &defer).expect("defer");
        // The fix round adds functions above every hit, so each hit's nearest declaration changes.
        let moved = format!("fn new_one() {{}}\n{weaker}")
            .replace("#[test]\nfn a", "fn new_two() {}\n#[test]\nfn a")
            .replace(
                "#[test]\n#[ignore]",
                "fn new_three() {}\n#[test]\n#[ignore]",
            );
        put(dir, "tests/t.rs", &moved);
        put(dir, "CLAUDE.md", "type two\n# x\nclass act\n");
        commit(dir, "round 2");
        let second = gate_round(dir, &base, 2);
        assert_eq!(second["added"], json!([]), "{second:?}");
        assert!(states(dir).iter().all(|(_, status)| status == "deferred"));
        // One more ignored test is a finding of its own.
        put(
            dir,
            "tests/t.rs",
            &moved.replace("#[test]\nfn a", "#[test]\n#[ignore]\nfn a"),
        );
        commit(dir, "round 3");
        let third = gate_round(dir, &base, 3);
        assert_eq!(third["added"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn a_ledger_record_reported_again_is_the_same_finding_at_a_new_head() {
        let dir = init();
        let dir = dir.path();
        put(dir, "a.rs", "let x = 1;\n");
        commit(dir, "one");
        let seen = r#"[{"file": "a.rs", "line": 1, "summary": "bad", "severity": "warn"}]"#;
        run(dir, &opts("-", 1, 1, None), &feed(seen)).expect("add");
        put(dir, "a.rs", "fn above() {}\nlet x = 1;\n");
        commit(dir, "two");
        let (_, led) = read_ledger(dir, "k").expect("ledger");
        let copied: Vec<&Value> = led["findings"].as_object().expect("map").values().collect();
        let res = run(
            dir,
            &opts("-", 1, 2, None),
            &feed(&json!(copied).to_string()),
        )
        .expect("re-report");
        assert_eq!(
            (
                res["added"].clone(),
                res["persistent"].as_array().map(Vec::len)
            ),
            (json!([]), Some(1))
        );
    }

    #[test]
    fn gate_hits_on_neighbouring_lines_keep_their_own_fingerprints() {
        let (dir, _) = repo_with_two_commits();
        let hit = |line: u64, anchor: &str, source: &str| {
            json!({"file": "a.test.js", "line": line, "summary": "s", "source": source,
                "class": "test", "anchor": anchor, "symbol": "x"})
        };
        let (a, b) = (hit(1, "it.skip('a'", "gate"), hit(2, "it.skip('b'", "gate"));
        let add = |round: i64, batch: Value| {
            run(
                dir.path(),
                &opts("-", 1, round, None),
                &feed(&batch.to_string()),
            )
            .expect("add")
        };
        // A seat's finding in the same place stays its own, whichever round reports it with them.
        let seat = hit(1, "seat's words", "finder");
        let first = add(1, json!([seat, a, b]));
        assert_eq!(first["added"].as_array().map(Vec::len), Some(3));
        let again = add(2, json!([a, b, seat]));
        assert_eq!(again["added"], json!([]));
        assert_eq!(again["persistent"].as_array().map(Vec::len), Some(3));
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
