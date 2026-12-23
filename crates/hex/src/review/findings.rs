//! Findings: normalise, merge duplicates, read the input and `review dedup`
//! (`review.py` `# --- symbols and findings`, `cmd_dedup`).

use std::borrow::Cow;
use std::io;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::gitio::{heads, os_text, top};
use super::ident::{clip, fingerprint, path_ok};
use super::range::Range;
use super::secrets::{redact, redact_text};
use super::symbol::symbol;
use crate::py;
use crate::report::Refusal;
use crate::state::dossier::bounded;

/// The finding classes; anything else is `other`.
const CLASSES: [&str; 12] = [
    "correctness",
    "security",
    "concurrency",
    "performance",
    "test",
    "spec",
    "docs",
    "quality",
    "dependency",
    "config",
    "secret",
    "other",
];

/// The severities a finding carries, highest first.
pub(super) const SEVERITIES: [&str; 4] = ["block", "high", "warn", "suggest"];

/// A source a finding names: a finder, an adversary, a gate, the hex seat or `seat:<name>`.
static SOURCE_RE: LazyLock<Regex> =
    LazyLock::new(|| py::re(r"^(?:finder|adversary|gate|hex-seat|seat:[a-z0-9][a-z0-9-]{0,40})$"));

/// How a severity ranks: none 0, then suggest, warn, high and block.
pub(super) fn rank(severity: Option<&str>) -> u8 {
    match severity {
        Some("suggest") => 1,
        Some("warn") => 2,
        Some("high") => 3,
        Some("block") => 4,
        _ => 0,
    }
}

/// The severity a gate finding of `class` and `severity` is raised to, when it is below its entry severity.
pub(super) fn floored(class: &str, severity: Option<&str>) -> Option<&'static str> {
    let low = if class == "secret" { "block" } else { "warn" };
    (rank(severity) < rank(Some(low))).then_some(low)
}

/// One normalised finding.
#[derive(Debug, Clone)]
pub(super) struct Finding {
    pub(super) file: String,
    pub(super) line: u64,
    pub(super) class: String,
    pub(super) severity: Option<String>,
    pub(super) source: String,
    pub(super) summary: String,
    pub(super) remediation: String,
    pub(super) anchor: String,
    pub(super) symbol: String,
    pub(super) evidence: String,
    pub(super) actionable: bool,
    pub(super) fingerprint: String,
    pub(super) sources: Vec<String>,
}

impl Finding {
    /// A gate finding never goes below its entry severity and is always actionable.
    fn floor(&mut self) {
        if self.is_from_gate() {
            self.actionable = true;
            if let Some(low) = floored(&self.class, self.severity.as_deref()) {
                self.severity = Some(low.to_owned());
            }
        }
    }

    /// The finding as a JSON object, keys in the spine's order.
    pub(super) fn to_map(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("file".to_owned(), json!(self.file));
        map.insert("line".to_owned(), json!(self.line));
        map.insert("class".to_owned(), json!(self.class));
        map.insert("severity".to_owned(), json!(self.severity));
        map.insert("source".to_owned(), json!(self.source));
        map.insert("summary".to_owned(), json!(self.summary));
        map.insert("remediation".to_owned(), json!(self.remediation));
        map.insert("anchor".to_owned(), json!(self.anchor));
        map.insert("symbol".to_owned(), json!(self.symbol));
        map.insert("evidence".to_owned(), json!(self.evidence));
        map.insert("actionable".to_owned(), json!(self.actionable));
        map.insert("fingerprint".to_owned(), json!(self.fingerprint));
        map.insert("sources".to_owned(), json!(self.sources));
        map
    }

    fn is_from_gate(&self) -> bool {
        self.sources.iter().any(|s| s == "gate")
    }

    /// The fingerprint of the finding's fields as they stand.
    fn identity(&self) -> String {
        fingerprint(
            &self.file,
            &self.symbol,
            &self.class,
            &self.anchor,
            &self.summary,
        )
    }

    /// True when `other` sits in the same file, symbol and class, both lines known (> 0), at most 3 apart.
    fn same_place(&self, other: &Self) -> bool {
        (&self.file, &self.symbol, &self.class) == (&other.file, &other.symbol, &other.class)
            && self.line > 0
            && other.line > 0
            && self.line.abs_diff(other.line) <= 3
    }
}

/// The severity of a grade-mapped name: `critical` is high, `medium` warn and `accuracy` block.
fn grade_mapped(name: &str) -> &str {
    match name {
        "critical" => "high",
        "medium" => "warn",
        "accuracy" => "block",
        other => other,
    }
}

/// A string field that may be absent or null (as empty), but never another type.
fn text_field(obj: &Map<String, Value>, key: &str) -> Result<String, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(format!("{key} must be a string")),
    }
}

/// The checked fields of one record, before the symbol and anchor are looked up.
fn checked(obj: &Map<String, Value>) -> Result<Finding, String> {
    let file = match obj.get("file") {
        Some(Value::String(f)) if path_ok(f) => f.clone(),
        _ => {
            return Err("file must be a repo-relative path without `..`, quotes, backslashes or control characters".to_owned());
        }
    };
    let line = match obj.get("line") {
        None | Some(Value::Null) => 0,
        Some(Value::Number(n)) => n
            .as_u64()
            // serde_json reads the integer `-0` as the float -0.0, and Python's int `-0` is 0
            .or_else(|| {
                n.as_f64()
                    .filter(|f| *f == 0.0 && f.is_sign_negative())
                    .map(|_| 0)
            })
            .ok_or_else(|| "line must be an integer >= 0".to_owned())?,
        Some(_) => return Err("line must be an integer >= 0".to_owned()),
    };
    let class = match obj.get("class") {
        Some(Value::String(c)) if CLASSES.contains(&c.as_str()) => c.clone(),
        _ => "other".to_owned(),
    };
    let severity = match obj.get("severity") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if SEVERITIES.contains(&grade_mapped(s)) => {
            Some(grade_mapped(s).to_owned())
        }
        Some(_) => return Err("severity must be block, high, warn, suggest or null".to_owned()),
    };
    let source = match obj.get("source") {
        None => "hex-seat".to_owned(),
        Some(Value::String(s)) if SOURCE_RE.is_match(s) => s.clone(),
        Some(_) => {
            return Err(
                "source must be finder, adversary, gate, hex-seat or seat:<name>".to_owned(),
            );
        }
    };
    let summary = match obj.get("summary") {
        Some(Value::String(s)) if !py::py_strip(s).is_empty() => redact_text(s),
        _ => return Err("summary is required".to_owned()),
    };
    let remediation = redact_text(&text_field(obj, "remediation")?);
    let anchor = redact_text(&text_field(obj, "anchor")?);
    let symbol = text_field(obj, "symbol")?;
    let evidence = redact_text(&text_field(obj, "evidence")?);
    let actionable = match obj.get("actionable") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("actionable must be true or false".to_owned()),
    };
    Ok(Finding {
        file,
        line,
        class,
        severity,
        sources: vec![source.clone()],
        source,
        summary,
        remediation,
        anchor,
        symbol,
        evidence,
        actionable,
        fingerprint: String::new(),
    })
}

/// A record normalised, or what is wrong with it. `text_of(path)` is the head text of a path, when known.
/// A record that carries its own fingerprint (a gate's, or one copied from the ledger) keeps its fields:
/// a symbol or anchor read from today's head would make the same finding a new one.
fn norm_finding(rec: &Value, text_of: &dyn Fn(&str) -> Option<String>) -> Result<Finding, String> {
    let Some(obj) = rec.as_object() else {
        return Err("a finding is a JSON object".to_owned());
    };
    let mut out = checked(obj)?;
    let identified = obj.get("fingerprint").and_then(Value::as_str) == Some(&out.identity());
    if !identified
        && (out.symbol.is_empty() || out.anchor.is_empty())
        && out.line > 0
        && let Some(text) = text_of(&out.file).filter(|t| !t.is_empty())
    {
        if out.symbol.is_empty() {
            out.symbol = symbol(&out.file, &text, out.line);
        }
        if out.anchor.is_empty() {
            let lines = py::splitlines(&text);
            let at = usize::try_from(out.line).unwrap_or(usize::MAX);
            out.anchor = at
                .checked_sub(1)
                .and_then(|i| lines.get(i))
                .map_or_else(String::new, |l| redact(py::py_strip(l)));
        }
    }
    out.fingerprint = out.identity();
    out.floor();
    Ok(out)
}

/// Merges equal fingerprints, and the same file, symbol and class within 3 lines of the group's FIRST line
/// (not transitive; line 0 never merges by proximity). Merged records come in input order.
pub(super) fn dedup(recs: Vec<Finding>) -> Vec<Finding> {
    let mut groups: Vec<Vec<Finding>> = Vec::new();
    for rec in recs {
        let hit = groups.iter_mut().find(|g| {
            g.iter().any(|m| m.fingerprint == rec.fingerprint)
                // Two gate hits are never one place: a merge would hide the second behind the first.
                || (g.first().is_some_and(|first| rec.same_place(first))
                    && !(rec.is_from_gate() && g.iter().any(Finding::is_from_gate)))
        });
        if let Some(group) = hit {
            group.push(rec);
        } else {
            groups.push(vec![rec]);
        }
    }
    groups.into_iter().filter_map(merge).collect()
}

/// One group folded into its gate hit, else its first member: highest severity, lowest known line, every
/// source. The gate reports the same hit again next round, so its fingerprint must be the one kept.
fn merge(mut group: Vec<Finding>) -> Option<Finding> {
    group.sort_by_key(|member| !member.is_from_gate());
    let mut members = group.into_iter();
    let mut merged = members.next()?;
    for other in members {
        if rank(other.severity.as_deref()) > rank(merged.severity.as_deref()) {
            merged.severity = other.severity;
        }
        merged.line = [merged.line, other.line]
            .into_iter()
            .filter(|&l| l > 0)
            .min()
            .unwrap_or(0);
        merged.actionable = merged.actionable || other.actionable;
        for source in other.sources {
            if !merged.sources.contains(&source) {
                merged.sources.push(source);
            }
        }
        for (mine, theirs) in [
            (&mut merged.remediation, other.remediation),
            (&mut merged.anchor, other.anchor),
            (&mut merged.symbol, other.symbol),
            (&mut merged.evidence, other.evidence),
        ] {
            if mine.is_empty() {
                *mine = theirs;
            }
        }
    }
    merged.floor();
    Some(merged)
}

/// JSON text with each unpaired `\uD800`-`\uDFFF` escape replaced by `\u001a`.
///
/// Python's `json` reads a lone surrogate into a `str`; `serde_json` refuses the whole document.
/// The control character keeps the record: a `file` holding it is rejected and other text
/// echoes without it, where Python rejects the path and echoes `?`.
pub(super) fn lone_surrogates_to_sub(json: &str) -> Cow<'_, str> {
    // The code unit of the `\uXXXX` escape starting at byte `i`, if one does.
    fn unit_at(bytes: &[u8], i: usize) -> Option<u16> {
        match bytes.get(i..i + 6)? {
            [b'\\', b'u', hex @ ..] => u16::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok(),
            _ => None,
        }
    }
    let bytes = json.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let (mut i, mut changed) = (0, false);
    while let Some(&byte) = bytes.get(i) {
        let step = match (byte, unit_at(bytes, i)) {
            (b'\\', None) => 2, // `\\`, `\"` and the other two-byte escapes
            (_, None) => 1,
            (_, Some(high))
                if (0xD800..0xDC00).contains(&high)
                    && unit_at(bytes, i + 6).is_some_and(|low| (0xDC00..0xE000).contains(&low)) =>
            {
                12
            }
            (_, Some(unit)) if (0xD800..0xE000).contains(&unit) => {
                out.extend_from_slice(b"\\u001a");
                changed = true;
                i += 6;
                continue;
            }
            (_, Some(_)) => 6,
        };
        let end = (i + step).min(bytes.len());
        out.extend_from_slice(bytes.get(i..end).unwrap_or_default());
        i = end;
    }
    if changed {
        // Only ASCII escapes were replaced, so the bytes stay UTF-8 and nothing is lost.
        Cow::Owned(String::from_utf8_lossy(&out).into_owned())
    } else {
        Cow::Borrowed(json)
    }
}

/// Where the findings come from: a file, or `-` for stdin.
pub(super) type Stdin<'a> = &'a dyn Fn() -> io::Result<Vec<u8>>;

/// The records of a findings input and whether it is a gate batch (a `gates.json` object, or any record
/// from the gate).
///
/// # Errors
/// A refusal when the input cannot be read, is not JSON, or is neither an array nor a `gates.json` object.
pub(super) fn read_findings(path: &str, stdin: Stdin<'_>) -> Result<(Vec<Value>, bool), Refusal> {
    let unreadable = |why: String| {
        Refusal::new(
            format!(
                "cannot read findings from {}: {}",
                clip(path, 80),
                clip(&why, 80)
            ),
            "pass a JSON array in a file, or - for stdin",
        )
    };
    let bytes = if path == "-" {
        stdin().map_err(|e| unreadable(e.to_string()))?
    } else {
        std::fs::read(path).map_err(|e| unreadable(os_text(&e, Path::new(path))))?
    };
    let data = String::from_utf8(bytes).map_err(|e| unreadable(e.to_string()))?;
    let parsed: Value = serde_json::from_str(&lone_surrogates_to_sub(&data))
        .map_err(|e| unreadable(e.to_string()))?;
    let (batch, recs) = match parsed {
        Value::Object(mut obj) => (true, obj.remove("findings")),
        other => (false, Some(other)),
    };
    let Some(Value::Array(recs)) = recs else {
        return Err(Refusal::new(
            "the findings input is not a JSON array or a gates.json object",
            "pass a JSON array of finding objects, or the gates.json object",
        ));
    };
    let gate = batch
        || recs
            .iter()
            .any(|r| r.get("source").and_then(Value::as_str) == Some("gate"));
    Ok((recs, gate))
}

/// Normalises every record: the good findings, and `{index, error}` for each rejected one.
pub(super) fn normalise_all(
    recs: &[Value],
    text_of: &dyn Fn(&str) -> Option<String>,
) -> (Vec<Finding>, Vec<Value>) {
    let mut good = Vec::new();
    let mut rejected = Vec::new();
    for (index, rec) in recs.iter().enumerate() {
        match norm_finding(rec, text_of) {
            Ok(found) => good.push(found),
            Err(error) => rejected.push(json!({"index": index, "error": error})),
        }
    }
    (good, rejected)
}

/// The range that serves head text for symbol and anchor lookup: none when the head does not resolve and
/// none was asked for.
///
/// # Errors
/// The refusal of a `--head` that does not resolve.
pub(super) fn text_range(
    top: &Path,
    worktree: bool,
    head: Option<&str>,
) -> Result<Option<Range>, Refusal> {
    match heads(top, worktree, head) {
        Ok((head, _)) => Ok(Some(Range::new(top, String::new(), head))),
        Err(refusal) if head.is_some_and(|h| !h.is_empty()) => Err(refusal),
        Err(_) => Ok(None),
    }
}

/// The arguments of `review dedup`.
pub(super) struct Opts<'a> {
    pub(super) head: Option<&'a str>,
    pub(super) worktree: bool,
    pub(super) findings: &'a str,
}

/// Merges the duplicate findings of an input.
///
/// # Errors
/// A refusal outside a repository, for an unreadable input, or for a `--head` that does not resolve.
pub(super) fn run(
    root: &Path,
    opts: &Opts<'_>,
    stdin: Stdin<'_>,
) -> Result<Map<String, Value>, Refusal> {
    let top = top(root)?;
    let (records, _) = read_findings(opts.findings, stdin)?;
    let range = text_range(&top, opts.worktree, opts.head)?;
    let (good, rejected) =
        normalise_all(&records, &|p| range.as_ref().and_then(|r| r.head_text(p)));
    let total = good.len();
    let merged = dedup(good);
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(true));
    res.insert("command".to_owned(), json!("review dedup"));
    res.insert(
        "findings".to_owned(),
        Value::Array(merged.iter().map(|f| Value::Object(f.to_map())).collect()),
    );
    res.insert("merged".to_owned(), json!(total - merged.len()));
    res.insert("rejected".to_owned(), Value::Array(rejected));
    Ok(res)
}

/// `[sev] file:line — summary (sources)`.
pub(super) fn finding_line(rec: &Value) -> String {
    let text = |k: &str| rec.get(k).and_then(Value::as_str).unwrap_or_default();
    let sources: Vec<&str> = rec
        .get("sources")
        .and_then(Value::as_array)
        .map_or_default(|a| a.iter().filter_map(Value::as_str).collect());
    let severity = Some(text("severity"))
        .filter(|s| !s.is_empty())
        .unwrap_or("ungraded");
    format!(
        "[{severity}] {}:{} \u{2014} {} ({})",
        text("file"),
        rec.get("line").and_then(Value::as_u64).unwrap_or_default(),
        bounded(text("summary")),
        sources.join(", ")
    )
}

/// The text lines of a dedup result.
pub(super) fn dedup_lines(res: &Map<String, Value>) -> Vec<String> {
    let list = |k: &str| {
        res.get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let findings = list("findings");
    let mut out: Vec<String> = findings.iter().map(finding_line).collect();
    out.push(format!(
        "{} finding(s), {} merged, {} rejected",
        findings.len(),
        res.get("merged")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        list("rejected").len()
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn lone_surrogate_escapes_become_a_control_character_and_pairs_stay() {
        let cases = [
            (r#"["a\ud800.py"]"#, r#"["a\u001a.py"]"#),
            (r#"["\udc00x"]"#, r#"["\u001ax"]"#),
            (r#"["😀"]"#, r#"["😀"]"#),
            (r#"["\ud800A"]"#, r#"["\u001aA"]"#),
            (r#"["\\ud800"]"#, r#"["\\ud800"]"#),
            (r#"["\ud800"#, r#"["\u001a"#),
        ];
        for (raw, want) in cases {
            assert_eq!(lone_surrogates_to_sub(raw), want, "{raw}");
        }
        let fixed: Value = serde_json::from_str(&lone_surrogates_to_sub(r#"["a\ud800.py"]"#))
            .expect("the rewritten text is JSON");
        assert_eq!(fixed, json!(["a\u{1a}.py"]));
    }

    fn one(rec: &Value) -> Result<Finding, String> {
        norm_finding(rec, &none)
    }

    fn at(file: &str, line: u64, anchor: &str, severity: Option<&str>, source: &str) -> Finding {
        let rec = json!({"file": file, "line": line, "class": "correctness", "anchor": anchor,
            "symbol": "s", "severity": severity, "source": source, "summary": "x"});
        one(&rec).expect("finding")
    }

    #[test]
    fn a_record_is_checked_field_by_field() {
        for (rec, why) in [
            (json!(1), "a finding is a JSON object"),
            (
                json!({"file": "../x", "summary": "s"}),
                "file must be a repo-relative path",
            ),
            (
                json!({"file": "a", "line": -1, "summary": "s"}),
                "line must be an integer >= 0",
            ),
            (
                json!({"file": "a", "line": 1.5, "summary": "s"}),
                "line must be an integer >= 0",
            ),
            (
                json!({"file": "a", "line": true, "summary": "s"}),
                "line must be an integer >= 0",
            ),
            (
                json!({"file": "a", "severity": "bad", "summary": "s"}),
                "severity must be block",
            ),
            (
                json!({"file": "a", "source": "me", "summary": "s"}),
                "source must be finder",
            ),
            (
                json!({"file": "a", "summary": " \n"}),
                "summary is required",
            ),
            (
                json!({"file": "a", "summary": "s", "anchor": 1}),
                "anchor must be a string",
            ),
            (
                json!({"file": "a", "summary": "s", "actionable": null}),
                "actionable must be true",
            ),
        ] {
            let got = one(&rec).expect_err("rejected");
            assert!(got.starts_with(why), "{rec}: {got}");
        }
    }

    /// Python reads `-0` as the int 0 and `1.0` as a float, which it rejects.
    #[test]
    fn a_negative_zero_line_is_zero_and_other_floats_are_rejected() {
        let rec = |raw: &str| -> Value {
            serde_json::from_str(&format!(
                r#"{{"file": "a", "line": {raw}, "summary": "s"}}"#
            ))
            .expect("JSON")
        };
        assert_eq!(one(&rec("-0")).expect("finding").line, 0);
        for raw in ["1.0", "0.0", "-1", "-0.5"] {
            assert_eq!(
                one(&rec(raw)).expect_err("rejected"),
                "line must be an integer >= 0",
                "{raw}"
            );
        }
    }

    #[test]
    fn a_record_takes_defaults_and_grade_names() {
        let rec = json!({"file": "a.py", "summary": " Hi ", "severity": "critical", "line": null});
        let f = one(&rec).expect("finding");
        assert_eq!(f.severity.as_deref(), Some("high"));
        assert_eq!(
            (f.line, f.class.as_str(), f.source.as_str()),
            (0, "other", "hex-seat")
        );
        assert_eq!(
            (f.summary.as_str(), f.actionable, f.sources.len()),
            (" Hi ", true, 1)
        );
        let keys: Vec<_> = f.to_map().keys().cloned().collect();
        assert_eq!(keys[..3], ["file", "line", "class"]);
        assert_eq!(keys.last().map(String::as_str), Some("sources"));
    }

    #[test]
    fn the_symbol_and_anchor_come_from_the_head_text() {
        let text = |_: &str| Some("def alpha():\n    y = 1\n".to_owned());
        let rec = json!({"file": "a.txt", "line": 2, "summary": "s"});
        let f = norm_finding(&rec, &text).expect("finding");
        assert_eq!((f.symbol.as_str(), f.anchor.as_str()), ("alpha", "y = 1"));
        let past = json!({"file": "a.txt", "line": 9, "summary": "s"});
        assert_eq!(norm_finding(&past, &text).expect("finding").anchor, "");
        let zero = json!({"file": "a.txt", "line": 0, "summary": "s"});
        assert_eq!(norm_finding(&zero, &text).expect("finding").symbol, "");
    }

    #[test]
    fn a_gate_finding_is_floored_and_actionable() {
        let rec = json!({"file": "a", "summary": "s", "source": "gate", "class": "secret",
            "severity": "suggest", "actionable": false});
        let f = one(&rec).expect("finding");
        assert_eq!((f.severity.as_deref(), f.actionable), (Some("block"), true));
        let none = json!({"file": "a", "summary": "s", "source": "gate", "class": "test"});
        assert_eq!(
            one(&none).expect("finding").severity.as_deref(),
            Some("warn")
        );
        let seat = json!({"file": "a", "summary": "s", "source": "finder", "class": "secret"});
        assert_eq!(one(&seat).expect("finding").severity, None);
    }

    #[test]
    fn duplicates_merge_by_fingerprint_or_by_place() {
        let a = at("f", 10, "one", None, "finder");
        let b = at("f", 12, "two", Some("high"), "adversary");
        let c = at("f", 14, "three", Some("warn"), "gate");
        let d = at("f", 30, "one", None, "seat:x");
        let out = dedup(vec![a, b, c, d]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].line, 10);
        assert_eq!(out[0].severity.as_deref(), Some("high"));
        assert_eq!(out[0].sources, ["finder", "adversary", "seat:x"]);
        assert_eq!(
            (out[1].line, out[1].sources.as_slice()),
            (14, ["gate".to_owned()].as_slice())
        );
        let z1 = at("f", 0, "p", None, "finder");
        let z2 = at("f", 0, "q", None, "finder");
        assert_eq!(dedup(vec![z1, z2]).len(), 2);
    }

    #[test]
    fn the_lowest_known_line_and_the_first_text_win_a_merge() {
        let mut a = at("f", 0, "same", None, "finder");
        a.evidence = String::new();
        let mut b = at("f", 7, "same", None, "finder");
        b.evidence = "proof".to_owned();
        let out = dedup(vec![a, b]);
        assert_eq!((out[0].line, out[0].evidence.as_str()), (7, "proof"));
    }

    #[test]
    fn an_input_is_an_array_or_a_gates_object() {
        let read = |text: &str| {
            let bytes = text.as_bytes().to_vec();
            read_findings("-", &move || Ok(bytes.clone()))
        };
        assert_eq!(
            read(r#"[{"a": 1}]"#).expect("array"),
            (vec![json!({"a": 1})], false)
        );
        assert_eq!(read(r#"{"findings": []}"#).expect("object"), (vec![], true));
        let gate = read(r#"[{"source": "gate"}, 3]"#).expect("gate");
        assert!(gate.1);
        for bad in ["", "{}", "3", r#"{"findings": 1}"#] {
            assert!(read(bad).is_err(), "{bad}");
        }
        let refused = read("[").expect_err("unreadable");
        assert!(refused.error.starts_with("cannot read findings from -: "));
        assert_eq!(refused.fix, "pass a JSON array in a file, or - for stdin");
    }

    #[test]
    fn a_dedup_result_lists_findings_and_counts() {
        let f = at("f", 3, "one", None, "finder");
        let mut res = Map::new();
        res.insert("findings".to_owned(), json!([f.to_map()]));
        res.insert("merged".to_owned(), json!(2));
        res.insert("rejected".to_owned(), json!([{"index": 0, "error": "x"}]));
        assert_eq!(
            dedup_lines(&res),
            [
                "[ungraded] f:3 \u{2014} \"x\" (finder)".to_owned(),
                "1 finding(s), 2 merged, 1 rejected".to_owned()
            ]
        );
    }
}
