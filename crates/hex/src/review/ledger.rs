//! The ledger: key, file, rounds and `review ledger` (`review.py` `# --- the ledger`, `cmd_ledger`).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::findings::{Finding, SEVERITIES, floored, lone_surrogates_to_sub, rank};
use super::gitio::{review_dir, top, write_json, write_refusal};
use crate::report::Refusal;
use crate::state::dossier::bounded;
use crate::{git, py};

/// Longest ledger key, in characters.
const KEY_MAX: usize = 100;
/// Longest percent-encoded key: it is also the file name.
const NAME_MAX: usize = 240;

/// The ledger key: `arg`, else the current branch.
///
/// # Errors
/// A refusal for a detached HEAD with no `arg`, and for a key that is empty, over 100 characters, holds a
/// control character or a `..` path component, or encodes past 240 characters.
pub(super) fn key(top: &Path, arg: Option<&str>) -> Result<String, Refusal> {
    let key = match arg {
        Some(arg) => arg.to_owned(),
        None => git::current_branch(top).ok_or_else(|| {
            Refusal::new(
                "HEAD is detached, so there is no default ledger key",
                "pass --ledger KEY",
            )
        })?,
    };
    let count = key.chars().count();
    let ok = (1..=KEY_MAX).contains(&count)
        && !key.chars().any(|c| c <= '\u{1f}' || c == '\u{7f}')
        && !key.split('/').any(|part| part == "..")
        && py::url_quote(&key).len() <= NAME_MAX;
    if ok {
        Ok(key)
    } else {
        Err(Refusal::new(
            format!("{} is not a valid ledger key", bounded(&key)),
            "use 1-100 characters, no control character and no `..` path component",
        ))
    }
}

/// `<review dir>/ledger/<percent-encoded key>.json`: every valid branch name is a valid key.
///
/// # Errors
/// A refusal when git cannot name the common directory.
pub(super) fn ledger_path(top: &Path, key: &str) -> Result<PathBuf, Refusal> {
    Ok(review_dir(top)?
        .join("ledger")
        .join(format!("{}.json", py::url_quote(key))))
}

/// True when `value` is the JSON number 1.
fn is_one(value: Option<&Value>) -> bool {
    value.and_then(Value::as_f64) == Some(1.0)
}

/// The ledger of `key` and its path: a fresh v1 ledger when the file does not exist.
///
/// # Errors
/// A refusal when the file is unreadable or not a v1 ledger.
pub(super) fn read_ledger(top: &Path, key: &str) -> Result<(PathBuf, Value), Refusal> {
    let path = ledger_path(top, key)?;
    if !path.exists() {
        let fresh = json!({"v": 1, "key": key, "findings": {}, "rounds": []});
        return Ok((path, fresh));
    }
    let led = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&lone_surrogates_to_sub(&text)).ok())
        .filter(|led| {
            is_one(led.get("v"))
                && led.get("findings").is_some_and(Value::is_object)
                && led.get("rounds").is_some_and(Value::is_array)
        });
    match led {
        Some(led) => Ok((path, led)),
        None => Err(Refusal::new(
            format!(
                "{} is unreadable or not a v1 review ledger",
                path.to_string_lossy()
            ),
            "remove it with review ledger --reset",
        )),
    }
}

/// Most calls and most rounds a ledger takes.
const CAP: i64 = 3;

/// Refuses a call or round outside `1..=3`.
///
/// # Errors
/// A refusal naming the call and round, with the instruction to escalate.
pub(super) fn cap(call: i64, round: i64) -> Result<(), Refusal> {
    if (1..=CAP).contains(&call) && (1..=CAP).contains(&round) {
        return Ok(());
    }
    Err(Refusal::new(
        format!("call {call} round {round} is over the cap"),
        "stop and escalate the outstanding findings to the user",
    ))
}

/// True when a gate reported the ledger record.
fn from_gate(rec: &Map<String, Value>) -> bool {
    rec.get("sources")
        .and_then(Value::as_array)
        .is_some_and(|s| s.iter().any(|v| v.as_str() == Some("gate")))
}

/// Raises a gate record to its entry severity and makes it actionable.
fn floor_map(rec: &mut Map<String, Value>) {
    if !from_gate(rec) {
        return;
    }
    rec.insert("actionable".to_owned(), json!(true));
    let class = rec.get("class").and_then(Value::as_str).unwrap_or_default();
    let low = floored(class, rec.get("severity").and_then(Value::as_str));
    if let Some(low) = low {
        rec.insert("severity".to_owned(), json!(low));
    }
}

/// The fingerprints one round touched.
#[derive(Debug, Default)]
pub(super) struct Applied {
    pub(super) added: Vec<String>,
    pub(super) merged: Vec<String>,
    pub(super) persistent: Vec<String>,
    pub(super) oscillating: Vec<String>,
}

/// Folds an existing ledger record into the round `pos` that saw `rec` again.
fn fold_seen(cur: &mut Map<String, Value>, rec: &Finding, pos: &Value, out: &mut Applied) {
    let fp = &rec.fingerprint;
    let seen = cur.get("seen").and_then(Value::as_i64).unwrap_or(1) + 1;
    cur.insert("seen".to_owned(), json!(seen));
    let status = cur
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if status == "open" && cur.get("last_round") != Some(pos) {
        cur.insert("persistent".to_owned(), json!(true));
        out.persistent.push(fp.clone());
    } else if status == "fixed" {
        let reopened = cur.get("reopened").and_then(Value::as_i64).unwrap_or(0) + 1;
        cur.insert("status".to_owned(), json!("oscillating"));
        cur.insert("reopened".to_owned(), json!(reopened));
        out.oscillating.push(fp.clone());
    } else if status == "oscillating" {
        out.oscillating.push(fp.clone());
    }
    cur.insert("last_round".to_owned(), pos.clone());
    cur.insert("line".to_owned(), json!(rec.line));
    cur.insert("actionable".to_owned(), json!(rec.actionable));
    if let Some(Value::Array(sources)) = cur.get_mut("sources") {
        for source in &rec.sources {
            if !sources.iter().any(|s| s.as_str() == Some(source)) {
                sources.push(json!(source));
            }
        }
    }
    let graded = cur.get("graded").and_then(Value::as_bool).unwrap_or(false);
    let raised = rank(rec.severity.as_deref()) > rank(cur.get("severity").and_then(Value::as_str));
    if !graded && raised {
        cur.insert("severity".to_owned(), json!(rec.severity));
    }
    floor_map(cur);
}

/// Records one round's batch: new, persistent, oscillating or deferred-seen-again. Never closes a finding.
pub(super) fn apply(led: &mut Value, batch: &[Finding], call: i64, rnd: i64) -> Applied {
    let pos = json!([call, rnd]);
    let mut out = Applied::default();
    let Some(findings) = led.get_mut("findings").and_then(Value::as_object_mut) else {
        return out;
    };
    for rec in batch {
        if let Some(cur) = findings
            .get_mut(&rec.fingerprint)
            .and_then(Value::as_object_mut)
        {
            out.merged.push(rec.fingerprint.clone());
            fold_seen(cur, rec, &pos, &mut out);
            continue;
        }
        let mut new = rec.to_map();
        new.insert("status".to_owned(), json!("open"));
        new.insert("first_round".to_owned(), pos.clone());
        new.insert("last_round".to_owned(), pos.clone());
        new.insert("persistent".to_owned(), json!(false));
        new.insert("reopened".to_owned(), json!(0));
        new.insert("seen".to_owned(), json!(1));
        new.insert("graded".to_owned(), json!(false));
        findings.insert(rec.fingerprint.clone(), Value::Object(new));
        out.added.push(rec.fingerprint.clone());
    }
    out
}

/// Fixed by silence, at the verdict: a finding of `call` open from an earlier round and not reported in
/// round `rnd` is fixed; a gate finding only when round `rnd` recorded a gate batch that did not report it.
/// Idempotent.
pub(super) fn close_round(led: &mut Value, call: i64, rnd: i64) -> Vec<String> {
    let mut fixed = Vec::new();
    if rnd < 2 {
        return fixed;
    }
    let pos = json!([call, rnd]);
    let gate_round = led
        .get("gate_rounds")
        .and_then(Value::as_array)
        .is_some_and(|rounds| rounds.contains(&pos));
    let Some(findings) = led.get_mut("findings").and_then(Value::as_object_mut) else {
        return fixed;
    };
    for (fp, cur) in findings.iter_mut() {
        let last = cur.get("last_round").and_then(Value::as_array);
        let of = |at: usize| last.and_then(|l| l.get(at)).and_then(Value::as_i64);
        let open = cur.get("status").and_then(Value::as_str) == Some("open");
        if !open || of(0) != Some(call) || of(1).is_none_or(|r| r >= rnd) {
            continue;
        }
        if cur.as_object().is_some_and(from_gate) && !gate_round {
            continue;
        }
        if let Some(rec) = cur.as_object_mut() {
            rec.insert("status".to_owned(), json!("fixed"));
            rec.insert("last_round".to_owned(), pos.clone());
            fixed.push(fp.clone());
        }
    }
    fixed
}

/// The arguments of `review ledger`.
pub(super) struct Opts<'a> {
    pub(super) ledger: Option<&'a str>,
    pub(super) grade: &'a [String],
    pub(super) defer: &'a [String],
    pub(super) drop: &'a [String],
    pub(super) fixed: &'a [String],
    pub(super) reset: bool,
}

/// A refusal for a fingerprint the ledger does not hold; other characters in it show as `?`.
fn unknown(fp: &str) -> Refusal {
    let shown: String = fp
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "=_-".contains(c) {
                c
            } else {
                '?'
            }
        })
        .take(40)
        .collect();
    Refusal::new(
        format!("unknown fingerprint {shown}"),
        "list fingerprints with review ledger",
    )
}

/// The `(fingerprint, severity)` pairs of `--grade FP=SEVERITY` arguments.
fn parse_grades(specs: &[String]) -> Result<Vec<(&str, &str)>, Refusal> {
    specs
        .iter()
        .map(|spec| {
            let (fp, sev) = spec.split_once('=').unwrap_or((spec, ""));
            if SEVERITIES.contains(&sev) {
                Ok((fp, sev))
            } else {
                Err(Refusal::new(
                    format!("{} is not a severity", bounded(sev)),
                    "use block, high, warn or suggest",
                ))
            }
        })
        .collect()
}

/// The record of `fp` in the ledger, when it is an object.
fn record<'a>(led: &'a mut Value, fp: &str) -> Option<&'a mut Map<String, Value>> {
    led.get_mut("findings")
        .and_then(|f| f.get_mut(fp))
        .and_then(Value::as_object_mut)
}

/// Grades, defers, drops or closes ledger entries, or clears the ledger.
///
/// # Errors
/// A refusal outside a repository, for a bad key or an unreadable ledger, for a grade that is no severity, for
/// a fingerprint the ledger lacks, for a drop or a grade below entry severity of a gate finding, for a close of
/// one without a later gate run, and for a failed write.
pub(super) fn run(root: &Path, opts: &Opts<'_>) -> Result<Map<String, Value>, Refusal> {
    let top = top(root)?;
    let key = key(&top, opts.ledger)?;
    let (path, mut led) = read_ledger(&top, &key)?;
    if opts.reset {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| write_refusal(&e, &path))?;
        }
        led = json!({"v": 1, "key": key, "findings": {}, "rounds": []});
    } else {
        edit(&top, &mut led, opts)?;
        let edits = [opts.grade, opts.defer, opts.drop, opts.fixed];
        if edits.iter().any(|list| !list.is_empty()) {
            write_json(&path, &led).map_err(|e| write_refusal(&e, &path))?;
        }
    }
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(true));
    res.insert("command".to_owned(), json!("review ledger"));
    res.insert("ledger".to_owned(), json!(path.to_string_lossy()));
    let findings = led.get("findings").and_then(Value::as_object);
    let listed = findings.map_or_else(Vec::new, |f| f.values().cloned().collect());
    res.insert("findings".to_owned(), Value::Array(listed));
    res.insert(
        "rounds".to_owned(),
        led.get("rounds").cloned().unwrap_or(json!([])),
    );
    Ok(res)
}

/// The recorded base of round `round` of `call`, or of the call's first round without one.
fn base_of(led: &Value, call: i64, round: Option<i64>) -> Option<&str> {
    let of = |r: &Value, name: &str| r.get(name).and_then(Value::as_i64);
    led.get("rounds")?
        .as_array()?
        .iter()
        .filter(|r| of(r, "call") == Some(call) && (round.is_none() || of(r, "round") == round))
        .min_by_key(|r| of(r, "round"))?
        .get("base_sha")?
        .as_str()
}

/// False for a gate finding that no gate run of a later call over its range has missed: only the gate can
/// tell that it is fixed, and a run from a newer base does not see the change it reported. In the finding's
/// own call the verdict closes it.
fn gates_missed_it(top: &Path, led: &Value, fp: &str) -> bool {
    let place = |at: &Value| Some((at.get(0)?.as_i64()?, at.get(1)?.as_i64()?));
    let Some(rec) = led.get("findings").and_then(|f| f.get(fp)) else {
        return false;
    };
    if !rec.as_object().is_some_and(from_gate) {
        return true;
    }
    let Some(last) = rec.get("last_round").and_then(place) else {
        return false;
    };
    let runs = led.get("gate_rounds").and_then(Value::as_array);
    runs.into_iter()
        .flatten()
        .filter_map(place)
        .filter(|(call, _)| *call > last.0)
        .filter_map(|(call, round)| base_of(led, call, Some(round)).zip(base_of(led, last.0, None)))
        .any(|(run, found)| git::run(top, &["merge-base", "--is-ancestor", run, found]).success())
}

/// Applies the grades, deferrals, drops and closes of `opts` to `led`, all or none.
fn edit(top: &Path, led: &mut Value, opts: &Opts<'_>) -> Result<(), Refusal> {
    let grades = parse_grades(opts.grade)?;
    let held = |led: &Value, fp: &str| led.get("findings").is_some_and(|f| f.get(fp).is_some());
    let named = grades
        .iter()
        .map(|(fp, _)| *fp)
        .chain(opts.defer.iter().map(String::as_str))
        .chain(opts.drop.iter().map(String::as_str))
        .chain(opts.fixed.iter().map(String::as_str));
    for fp in named {
        if !held(led, fp) {
            return Err(unknown(fp));
        }
    }
    for fp in opts.drop {
        if record(led, fp).is_some_and(|rec| from_gate(rec)) {
            return Err(Refusal::new(
                format!("{fp} is a gate finding and cannot be dropped"),
                "defer it with --defer, or fix what the gate found",
            ));
        }
    }
    for fp in opts.fixed {
        if !gates_missed_it(top, led, fp) {
            return Err(Refusal::new(
                format!(
                    "{fp} is a gate finding and no later call's gate run over its range is on record"
                ),
                "run `hex review gates` from the base of the call that found it, add the result in a later call with `hex review add --base`, or defer the finding with --defer",
            ));
        }
    }
    for (fp, sev) in &grades {
        let low = record(led, fp)
            .filter(|rec| from_gate(rec))
            .and_then(|rec| rec.get("class").and_then(Value::as_str))
            .and_then(|class| floored(class, Some(sev)));
        if let Some(low) = low {
            return Err(Refusal::new(
                format!("{fp} is a gate finding and cannot be graded below {low}"),
                "leave its grade out, or defer it with --defer",
            ));
        }
    }
    for (fp, sev) in grades {
        if let Some(rec) = record(led, fp) {
            rec.insert("severity".to_owned(), json!(sev));
            rec.insert("graded".to_owned(), json!(true));
        }
    }
    for (list, status) in [
        (opts.defer, "deferred"),
        (opts.drop, "dropped"),
        (opts.fixed, "fixed"),
    ] {
        for fp in list {
            if let Some(rec) = record(led, fp) {
                rec.insert("status".to_owned(), json!(status));
            }
        }
    }
    Ok(())
}

/// The text lines of a ledger result: one per finding, then the total.
pub(super) fn ledger_lines(res: &Map<String, Value>) -> Vec<String> {
    let findings = res
        .get("findings")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut out: Vec<String> = findings
        .iter()
        .map(|r| {
            let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default();
            let severity = Some(text("severity"))
                .filter(|s| !s.is_empty())
                .unwrap_or("ungraded");
            format!(
                "{} [{}/{severity}] {}:{} \u{2014} {}",
                text("fingerprint"),
                text("status"),
                text("file"),
                r.get("line").and_then(Value::as_u64).unwrap_or_default(),
                bounded(text("summary"))
            )
        })
        .collect();
    let at = res
        .get("ledger")
        .and_then(Value::as_str)
        .unwrap_or_default();
    out.push(format!("{} finding(s) in {at}", findings.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, g, init, put};

    #[test]
    fn a_key_is_the_argument_or_the_branch_and_is_bounded() {
        let dir = init();
        put(dir.path(), "a", "x");
        commit(dir.path(), "x");
        assert_eq!(key(dir.path(), None).as_deref(), Ok("main"));
        assert_eq!(key(dir.path(), Some("a/b")).as_deref(), Ok("a/b"));
        for bad in ["", "a/../b", "a\nb", &"k".repeat(101)] {
            assert!(key(dir.path(), Some(bad)).is_err(), "{bad:?}");
        }
        assert!(key(dir.path(), Some(&"é".repeat(100))).is_err());
        g(dir.path(), &["checkout", "-q", "--detach"]);
        assert!(key(dir.path(), None).is_err());
    }

    #[test]
    fn a_missing_ledger_is_fresh_and_a_foreign_one_is_refused() {
        let dir = init();
        put(dir.path(), "a", "x");
        commit(dir.path(), "x");
        let (path, led) = read_ledger(dir.path(), "a/b").expect("fresh");
        assert!(path.ends_with("ledger/a%2Fb.json"));
        assert_eq!(
            led,
            json!({"v": 1, "key": "a/b", "findings": {}, "rounds": []})
        );
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, r#"{"v": 2, "findings": {}, "rounds": []}"#).expect("write");
        assert!(read_ledger(dir.path(), "a/b").is_err());
        std::fs::write(&path, r#"{"v": 1, "findings": {}, "rounds": [], "x": 1}"#).expect("write");
        assert!(read_ledger(dir.path(), "a/b").is_ok());
    }

    /// The findings of `records`, normalised with no head text.
    fn batch(records: &Value) -> Vec<Finding> {
        let recs = records.as_array().expect("array").clone();
        crate::review::findings::normalise_all(&recs, &|_| None).0
    }

    fn rec(anchor: &str, source: &str, severity: &str) -> Value {
        json!({"file": "a.py", "line": 3, "class": "correctness", "anchor": anchor, "symbol": "s",
            "summary": "x", "source": source, "severity": severity})
    }

    fn ids(list: &[String]) -> usize {
        list.len()
    }

    #[test]
    fn a_round_counts_new_persistent_and_oscillating_findings() {
        let mut led = json!({"v": 1, "key": "k", "findings": {}, "rounds": []});
        let one = batch(&json!([rec("a", "finder", "warn")]));
        let fp = one[0].fingerprint.clone();
        let first = apply(&mut led, &one, 1, 1);
        assert_eq!((ids(&first.added), ids(&first.merged)), (1, 0));
        let stored = &led["findings"][&fp];
        assert_eq!(stored["status"], "open");
        assert_eq!(stored["first_round"], json!([1, 1]));
        let keys: Vec<_> = stored.as_object().expect("object").keys().collect();
        assert_eq!(
            keys[keys.len() - 7..],
            [
                "status",
                "first_round",
                "last_round",
                "persistent",
                "reopened",
                "seen",
                "graded"
            ]
        );
        let again = apply(&mut led, &one, 1, 1);
        assert_eq!((ids(&again.merged), ids(&again.persistent)), (1, 0));
        let later = apply(&mut led, &one, 1, 2);
        assert_eq!(ids(&later.persistent), 1);
        assert_eq!(led["findings"][&fp]["persistent"], true);
        assert_eq!(led["findings"][&fp]["seen"], 3);
        assert_eq!(close_round(&mut led, 1, 3), std::slice::from_ref(&fp));
        assert_eq!(led["findings"][&fp]["status"], "fixed");
        let back = apply(&mut led, &one, 1, 3);
        assert_eq!(back.oscillating, std::slice::from_ref(&fp));
        assert_eq!(led["findings"][&fp]["reopened"], 1);
        let stay = apply(&mut led, &one, 1, 3);
        assert_eq!(
            (
                stay.oscillating.len(),
                led["findings"][&fp]["reopened"].clone()
            ),
            (1, json!(1))
        );
    }

    #[test]
    fn a_later_report_raises_severity_unless_graded_and_a_gate_is_floored() {
        let mut led = json!({"v": 1, "key": "k", "findings": {}, "rounds": []});
        let low = batch(&json!([rec("a", "finder", "suggest")]));
        let fp = low[0].fingerprint.clone();
        apply(&mut led, &low, 1, 1);
        apply(&mut led, &batch(&json!([rec("a", "finder", "high")])), 1, 1);
        assert_eq!(led["findings"][&fp]["severity"], "high");
        led["findings"][&fp]["graded"] = json!(true);
        apply(
            &mut led,
            &batch(&json!([rec("a", "finder", "block")])),
            1,
            1,
        );
        assert_eq!(led["findings"][&fp]["severity"], "high");
        let gate = batch(&json!([rec("a", "gate", "suggest")]));
        apply(&mut led, &gate, 1, 1);
        assert_eq!(led["findings"][&fp]["sources"], json!(["finder", "gate"]));
        assert_eq!(led["findings"][&fp]["severity"], "high");
    }

    #[test]
    fn silence_fixes_a_finding_but_a_gate_finding_needs_its_gate_round() {
        let mut led = json!({"v": 1, "key": "k", "findings": {}, "rounds": []});
        let gate = batch(&json!([rec("g", "gate", "warn")]));
        let seat = batch(&json!([rec("s", "finder", "warn")]));
        apply(&mut led, &gate, 1, 1);
        apply(&mut led, &seat, 1, 1);
        assert_eq!(close_round(&mut led, 1, 1).len(), 0);
        assert_eq!(close_round(&mut led, 1, 2), [seat[0].fingerprint.clone()]);
        assert_eq!(close_round(&mut led, 1, 2).len(), 0);
        led["gate_rounds"] = json!([[1, 2]]);
        assert_eq!(close_round(&mut led, 1, 2), [gate[0].fingerprint.clone()]);
        assert_eq!(
            led["findings"][&seat[0].fingerprint]["last_round"],
            json!([1, 2])
        );
    }

    #[test]
    fn a_call_or_round_past_three_is_over_the_cap() {
        assert!(cap(1, 1).is_ok() && cap(3, 3).is_ok());
        for (call, round) in [(0, 1), (1, 0), (4, 1), (1, 4), (-1, 1)] {
            let refused = cap(call, round).expect_err("over");
            assert_eq!(
                refused.error,
                format!("call {call} round {round} is over the cap")
            );
        }
    }

    fn seeded() -> (tempfile::TempDir, String) {
        let dir = init();
        put(dir.path(), "a", "x");
        commit(dir.path(), "x");
        let mut led = json!({"v": 1, "key": "k", "findings": {}, "rounds": []});
        let two = batch(&json!([
            rec("a", "finder", "warn"),
            rec("b", "gate", "warn")
        ]));
        apply(&mut led, &two, 1, 1);
        let (path, _) = read_ledger(dir.path(), "k").expect("fresh");
        write_json(&path, &led).expect("write");
        (dir, two[0].fingerprint.clone() + "," + &two[1].fingerprint)
    }

    fn opts<'a>(
        grade: &'a [String],
        defer: &'a [String],
        drop: &'a [String],
        reset: bool,
    ) -> Opts<'a> {
        Opts {
            ledger: Some("k"),
            grade,
            defer,
            drop,
            fixed: &[],
            reset,
        }
    }

    #[test]
    fn grading_deferring_and_dropping_edit_the_ledger_all_or_none() {
        let (dir, fps) = seeded();
        let (seat, gate) = fps.split_once(',').expect("two");
        let (seat, gate) = (seat.to_owned(), gate.to_owned());
        let listed = |res: &Map<String, Value>| res["findings"].as_array().expect("list").clone();
        let grade = [format!("{seat}=suggest")];
        let res = run(dir.path(), &opts(&grade, &[], &[], false)).expect("grade");
        let first = &listed(&res)[0];
        assert_eq!(
            (first["severity"].clone(), first["graded"].clone()),
            (json!("suggest"), json!(true))
        );
        let on_gate = [format!("{seat}=high"), format!("{gate}=suggest")];
        let refused = run(dir.path(), &opts(&on_gate, &[], &[], false)).expect_err("floor");
        assert_eq!(
            (refused.error, refused.fix),
            (
                format!("{gate} is a gate finding and cannot be graded below warn"),
                "leave its grade out, or defer it with --defer".to_owned()
            )
        );
        let raise = [format!("{gate}=high")];
        let res = run(dir.path(), &opts(&raise, &[], &[], false)).expect("raise");
        assert_eq!(listed(&res)[0]["severity"], "suggest", "all or none");
        assert_eq!(listed(&res)[1]["severity"], "high");
        let bad = [format!("{seat}=critical")];
        let refused = run(dir.path(), &opts(&bad, &[], &[], false)).expect_err("severity");
        assert_eq!(refused.error, "\"critical\" is not a severity");
        let nope = ["0123-x y".to_owned()];
        let refused = run(dir.path(), &opts(&grade, &nope, &[], false)).expect_err("unknown");
        assert_eq!(refused.error, "unknown fingerprint 0123-x?y");
        let drop_gate = [gate.clone()];
        let refused = run(dir.path(), &opts(&[], &[], &drop_gate, false)).expect_err("gate");
        assert_eq!(
            refused.error,
            format!("{gate} is a gate finding and cannot be dropped")
        );
        let res = run(
            dir.path(),
            &opts(&[], &drop_gate, std::slice::from_ref(&seat), false),
        )
        .expect("defer");
        let states: Vec<_> = listed(&res).iter().map(|f| f["status"].clone()).collect();
        assert_eq!(states, [json!("dropped"), json!("deferred")]);
        let res = run(dir.path(), &opts(&[], &[], &[], true)).expect("reset");
        assert_eq!((listed(&res).len(), res["rounds"].clone()), (0, json!([])));
        let path = res["ledger"].as_str().expect("path").to_owned();
        assert!(!std::path::Path::new(&path).exists());
    }

    #[test]
    fn a_finding_of_an_earlier_call_is_closed_by_name_and_a_gate_finding_after_a_new_gate_run() {
        let (dir, fps) = seeded();
        let (seat, gate) = fps.split_once(',').expect("two");
        let closing = |fps: &[String]| {
            run(
                dir.path(),
                &Opts {
                    fixed: fps,
                    ..opts(&[], &[], &[], false)
                },
            )
        };
        let refused = closing(&[seat.to_owned(), gate.to_owned()]).expect_err("gate");
        assert_eq!(
            refused.error,
            format!(
                "{gate} is a gate finding and no later call's gate run over its range is on record"
            )
        );
        let (_, led) = read_ledger(dir.path(), "k").expect("ledger");
        assert_eq!(led["findings"][seat]["status"], "open", "all or none");
        closing(&[seat.to_owned()]).expect("closes");
        let (_, mut led) = read_ledger(dir.path(), "k").expect("ledger");
        assert_eq!(led["findings"][seat]["status"], "fixed");
        // It comes back: the ledger says so instead of treating it as new.
        let back = apply(&mut led, &batch(&json!([rec("a", "finder", "warn")])), 2, 1);
        assert_eq!(back.oscillating, [seat.to_owned()]);
        // The gates ran again in call 2 and did not report theirs: from a newer base that proves nothing.
        let old = g(dir.path(), &["rev-parse", "HEAD"]).trim().to_owned();
        put(dir.path(), "a", "y");
        let new = commit(dir.path(), "y");
        let (path, _) = read_ledger(dir.path(), "k").expect("ledger");
        for (gate_run, base, closes) in [
            ([1, 2], &old, false),
            ([2, 1], &new, false),
            ([2, 1], &old, true),
        ] {
            led["gate_rounds"] = json!([[1, 1], gate_run]);
            led["rounds"] = json!([
                {"call": 1, "round": 1, "base_sha": old},
                {"call": gate_run[0], "round": gate_run[1], "base_sha": base},
            ]);
            write_json(&path, &led).expect("write");
            assert_eq!(
                closing(&[gate.to_owned()]).is_ok(),
                closes,
                "{gate_run:?} {base}"
            );
        }
        let (_, led) = read_ledger(dir.path(), "k").expect("ledger");
        assert_eq!(led["findings"][gate]["status"], "fixed");
    }

    #[test]
    fn a_ledger_result_prints_one_line_per_finding() {
        let (dir, fps) = seeded();
        let res = run(dir.path(), &opts(&[], &[], &[], false)).expect("list");
        let lines = ledger_lines(&res);
        let (seat, _) = fps.split_once(',').expect("two");
        assert_eq!(
            lines[0],
            format!("{seat} [open/warn] a.py:3 \u{2014} \"x\"")
        );
        assert!(lines[2].starts_with("2 finding(s) in "));
        let at = lines[2].strip_prefix("2 finding(s) in ").expect("prefix");
        assert!(Path::new(at).ends_with("ledger/k.json"), "{at}");
    }
}
