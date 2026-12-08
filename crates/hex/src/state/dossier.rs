//! State: the `/hex-architect` dossier check of `status --dossier`.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::homes::{Homes, TICK_RE};
use super::memory::section;
use crate::py::{endswith, is_py_space, py_split, py_strip, re, read_text, resolve, splitlines};

const STATE_OK: &str = "handed-off \u{2192} architect";
const STATE_FIX_OTHER: &str = "set State: to one of active, parked, handed-off \u{2192} plan, handed-off \u{2192} architect, handed-off \u{2192} loop, handed-off \u{2192} context, handed-off \u{2192} dropped \u{2014} or paste the decision as free text.";
const STATE_FIX_ACTIVE: &str = "resume it with /hex-discuss \"<topic>\" and drain it to \u{2192} architect, or paste the decision as free text.";
const FREE_FIX: &str = "Fix: re-run with the corrected path if this was meant as a dossier.";

/// Fix line for a State other than `handed-off → architect`.
fn state_fix(value: &str) -> &'static str {
    match value {
        "handed-off \u{2192} plan" => {
            "this discussion's target is /hex-plan \u{2014} run that, or paste the decision as free text."
        }
        "handed-off \u{2192} loop" => {
            "this discussion's target is /hex-loop \u{2014} run that, or paste the decision as free text."
        }
        "handed-off \u{2192} context" => {
            "this discussion's outcome was promoted to project context \u{2014} run /hex-init to adopt it, or paste the decision as free text."
        }
        "handed-off \u{2192} dropped" => {
            "this discussion ratified not building \u{2014} a new /hex-discuss \"<topic>\" revisits it \u{2014} the dropped artifact stays dropped \u{2014} or paste the decision as free text."
        }
        "active" | "parked" => STATE_FIX_ACTIVE,
        _ => STATE_FIX_OTHER,
    }
}

static LINK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\]\(([^)\s\x1c-\x1f]+)\)"));
static RATIFIED_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^Ratified:[\s\x1c-\x1f]*([^\s\x1c-\x1f]+)[\s\x1c-\x1f]*\u{2192}[\s\x1c-\x1f]*([^\s\x1c-\x1f]+)[\s\x1c-\x1f]*$",
    )
});
static TITLE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?m)^#[\s\x1c-\x1f]+(.+?)[\s\x1c-\x1f]*$"));
static BOLD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\*\*"));

fn is_ctrl(c: char) -> bool {
    c <= '\u{1f}' || c == '\u{7f}'
}

fn strip_ctrl(text: &str) -> String {
    text.chars().filter(|&c| !is_ctrl(c)).collect()
}

/// `hex/hex-core/references/protocol.md#untrusted-text-echoes`: quoted, `"` to `'`, controls stripped, 120 characters.
pub(crate) fn bounded(text: &str) -> String {
    let clean: String = strip_ctrl(text).replace('"', "'");
    if clean.chars().count() > 120 {
        let head: String = clean.chars().take(120).collect();
        format!("\"{head}\u{2026}\"")
    } else {
        format!("\"{clean}\"")
    }
}

/// `posixpath.normpath`: lexical, never touches the file system.
fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_owned();
    }
    let lead = if path.starts_with("//") && !path.starts_with("///") {
        2
    } else {
        usize::from(path.starts_with('/'))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part != ".." || (lead == 0 && parts.is_empty()) || parts.last() == Some(&"..") {
            parts.push(part);
        } else {
            parts.pop();
        }
    }
    let joined = format!("{}{}", "/".repeat(lead), parts.join("/"));
    if joined.is_empty() {
        ".".to_owned()
    } else {
        joined
    }
}

/// `os.path.join(base, path)`: an absolute `path` wins.
fn join(base: &str, path: &str) -> String {
    if path.starts_with('/') {
        path.to_owned()
    } else if base.ends_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}

/// Both paths normalised lexically, as the spine does before it touches the
/// file system; true when `path` is `base` or below it.
fn inside_path(path: &str, base: &str) -> bool {
    let (p, b) = (normpath(path), normpath(base));
    p == b || p.starts_with(&format!("{}/", b.trim_end_matches('/')))
}

/// Lines above the first `## ` heading.
fn header(text: &str) -> Vec<&str> {
    splitlines(text)
        .into_iter()
        .take_while(|line| !line.starts_with("## "))
        .collect()
}

/// `Updated:` at a line start or after white space, `·` or `;`.
fn has_updated(line: &str) -> bool {
    line.match_indices("Updated:").any(|(at, _)| {
        line.get(..at)
            .and_then(|before| before.chars().next_back())
            .is_none_or(|c| is_py_space(c) || c == '\u{b7}' || c == ';')
    })
}

fn leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// `date.fromisoformat` of `YYYY-MM-DD` (ASCII digits only) as a sortable tuple.
fn parse_date(text: &str) -> Option<(i64, i64, i64)> {
    let mut parts = text.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if parts.next().is_some() || !digits(y, 4) || !digits(m, 2) || !digits(d, 2) {
        return None;
    }
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + i64::from(leap(y)),
        _ => return None,
    };
    (y >= 1 && (1..=days).contains(&d)).then_some((y, m, d))
}

/// Today's local date as `(year, month, day)`, as `datetime.date.today()` gives it.
fn today() -> (i64, i64, i64) {
    let d = crate::py::today();
    (
        i64::from(d.year()),
        i64::from(d.month()),
        i64::from(d.day()),
    )
}

fn ratified(header: &[&str]) -> Value {
    let miss = |reason: &str| json!({ "ok": false, "reason": reason });
    for line in header {
        if !line.starts_with("Ratified:") {
            continue;
        }
        let Some(caps) = RATIFIED_RE.captures(line) else {
            return miss("malformed");
        };
        let (date, target) = (&caps[1], &caps[2]);
        if parse_date(date).is_none() {
            return miss("bad-date");
        }
        if target != "architect" {
            return miss("wrong-target");
        }
        return json!({ "ok": true, "reason": null });
    }
    miss("missing")
}

/// Research paths of the `## Research` section, in order, without repeats.
fn research_paths(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in section(text, "Research").0 {
        let mut found: Vec<String> = TICK_RE
            .captures_iter(line)
            .chain(LINK_RE.captures_iter(line))
            .map(|c| c[1].to_owned())
            .filter(|t| t.contains('/') || endswith(t, ".md"))
            .map(|t| t.split('#').next().unwrap_or_default().to_owned())
            .collect();
        if found.is_empty() {
            let punct = |c: char| ".,;:()".contains(c);
            found = py_split(line)
                .map(|w| w.trim_matches(punct))
                .filter(|w| endswith(w, ".md"))
                .map(str::to_owned)
                .collect();
        }
        for path in found {
            if !path.is_empty() && !out.contains(&path) {
                out.push(path);
            }
        }
    }
    out
}

/// The value of a `Name:` line, tolerating bullets and bold; `None` when absent.
fn field(text: &str, name: &str) -> Option<String> {
    let pattern = format!(
        r"(?m)^[ \t]*(?:[-*][ \t]+)?(?:\*\*)?{}:(?:\*\*)?[ \t]*(.*?)[\s\x1c-\x1f]*$",
        regex::escape(name)
    );
    let caps = re(&pattern).captures(text)?;
    Some(py_strip(&BOLD_RE.replace_all(&caps[1], "")).to_owned())
}

fn research_row(root: &Path, rel: &str, today: (i64, i64, i64)) -> Value {
    let full = normpath(&join(&root.to_string_lossy(), rel));
    let canon = resolve(Path::new(&full));
    let canon_text = canon.to_string_lossy().into_owned();
    let contained = canon.starts_with(resolve(root));
    let text = if contained && canon.is_file() {
        read_text(&canon).ok()
    } else {
        None
    };
    let mut row = Map::new();
    row.insert("path".into(), json!(rel));
    row.insert("canonical".into(), json!(canon_text));
    row.insert("contained".into(), json!(contained));
    row.insert("readable".into(), json!(text.is_some()));
    row.insert("evidence".into(), json!(text.is_some()));
    let mut stale = true;
    let (mut title, mut until, mut trigger, mut area) = (None, None, None, None);
    if let Some(text) = &text {
        title = TITLE_RE.captures(text).map(|c| c[1].to_owned());
        until = field(text, "Expires");
        trigger = field(text, "Triggered by");
        area = field(text, "Domain");
        let lead: String = until
            .as_deref()
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect();
        if let Some(date) = parse_date(&lead) {
            stale = date <= today;
        }
    }
    row.insert("title".into(), json!(title));
    row.insert("expires".into(), json!(until));
    row.insert("expired".into(), json!(stale));
    row.insert("triggered_by".into(), json!(trigger));
    row.insert("domain".into(), json!(area));
    Value::Object(row)
}

/// The `dossier` result before any check ran: free text, nothing engaged.
fn blank_result(path: &str) -> Map<String, Value> {
    let mut res = Map::new();
    for (key, value) in [
        ("engaged", json!(false)),
        ("path", json!(path)),
        ("reason", Value::Null),
        ("note", Value::Null),
        ("canonical", Value::Null),
        ("state", Value::Null),
        ("ratified", Value::Null),
        ("research", json!([])),
        ("refusal", Value::Null),
    ] {
        res.insert(key.to_owned(), value);
    }
    res
}

/// A dossier that ran as free text: not engaged, with the reason and the fix.
fn free(mut res: Map<String, Value>, path: &str, reason: &str, why: &str) -> Value {
    res.insert("engaged".into(), json!(false));
    res.insert("reason".into(), json!(reason));
    res.insert(
        "note".into(),
        json!(format!(
            "Note: {} ran as free text \u{2014} {why}.\n{FREE_FIX}",
            strip_ctrl(path)
        )),
    );
    Value::Object(res)
}

/// An engaged dossier the fast path refuses.
fn refuse(mut res: Map<String, Value>, kind: &str, error: &str, fix: &str) -> Value {
    res.insert(
        "refusal".into(),
        json!({ "kind": kind, "error": format!("Error: {error}"), "fix": format!("Fix: {fix}") }),
    );
    Value::Object(res)
}

/// The refusal kind, error and fix when `canon` leaves the repository root or the discussions home.
fn escape_refusal(
    root: &Path,
    home: &str,
    path: &str,
    canon: &Path,
) -> Option<(&'static str, String, String)> {
    let canon_text = canon.to_string_lossy();
    let bases = [
        ("escapes-root", "repository root", resolve(root)),
        (
            "escapes-home",
            "discussions home",
            resolve(&root.join(home)),
        ),
    ];
    bases
        .into_iter()
        .find(|(_, _, base)| !canon.starts_with(base))
        .map(|(kind, label, _)| {
            (
                kind,
                format!(
                    "{path} canonicalizes to {canon_text}, outside the {label} \u{2014} a dossier is read only through a path contained by both."
                ),
                format!(
                    "move or re-point the dossier inside {home}, or paste the decision as free text."
                ),
            )
        })
}

/// The `State:` value of a header line: text up to the first `\u{b7}` or `&nbsp;`, stripped.
fn state_value(state_line: &str) -> &str {
    let after = state_line.get("State:".len()..).unwrap_or_default();
    let cut = [after.find('\u{b7}'), after.find("&nbsp;")]
        .into_iter()
        .flatten()
        .min();
    py_strip(cut.map_or(after, |at| after.get(..at).unwrap_or(after)))
}

/// The refusal kind, error and fix when the state or the tier bars the fast path.
fn state_refusal(
    path: &str,
    value: &str,
    tier: Option<&str>,
) -> Option<(&'static str, String, String)> {
    if value != STATE_OK {
        return Some((
            "state",
            format!(
                "{path} is State: {} \u{2014} a discussion is fast-path input only at '{STATE_OK}'.",
                bounded(value)
            ),
            state_fix(value).to_owned(),
        ));
    }
    if matches!(tier, Some("low" | "medium")) {
        return Some((
            "tier-floor",
            "tier low or medium cannot take a discussion dossier \u{2014} the safeguards that make the fast path safe only exist at high and above (claim diff, per-axis research skip, weighted-up review).".to_owned(),
            "re-run as /hex-architect high \"<decision>\" (or xhigh), or pass the decision as free text for an ordinary low or medium run.".to_owned(),
        ));
    }
    None
}

/// The `dossier` object of `status --dossier PATH [--tier T]`.
#[must_use]
pub(crate) fn dossier(root: &Path, homes: &Homes, path: &str, tier: Option<&str>) -> Value {
    let home = homes.discussions.path.as_str();
    let res = blank_result(path);
    let root_text = root.to_string_lossy().into_owned();
    let full = if path.is_empty() {
        String::new()
    } else {
        normpath(&join(&root_text, path))
    };
    let unreadable = "not readable";
    if path.is_empty() || path.chars().any(is_ctrl) || !Path::new(&full).is_file() {
        return free(res, path, "not-readable", unreadable);
    }
    let Ok(text) = read_text(Path::new(&full)) else {
        return free(res, path, "not-readable", unreadable);
    };
    if !inside_path(&full, &join(&root_text, home)) {
        return free(
            res,
            path,
            "not-under-home",
            "not under the discussions home",
        );
    }
    let head = header(&text);
    let Some(state_line) = head.iter().find(|l| l.starts_with("State:")) else {
        return free(res, path, "no-header", "no State:/Updated: header");
    };
    if !head.iter().any(|l| has_updated(l)) {
        return free(res, path, "no-header", "no State:/Updated: header");
    }
    let mut res = res;
    res.insert("engaged".into(), json!(true));
    let canon = resolve(Path::new(&full));
    res.insert(
        "canonical".into(),
        json!(canon.to_string_lossy().into_owned()),
    );
    if let Some((kind, error, fix)) = escape_refusal(root, home, path, &canon) {
        return refuse(res, kind, &error, &fix);
    }
    let Ok(text) = read_text(&canon) else {
        return free(res, path, "not-readable", unreadable);
    };
    let head = header(&text);
    let state_line = head
        .iter()
        .find(|l| l.starts_with("State:"))
        .unwrap_or(state_line);
    let value = state_value(state_line);
    res.insert("state".into(), json!(value));
    res.insert("ratified".into(), ratified(&head));
    let day = today();
    res.insert(
        "research".into(),
        Value::Array(
            research_paths(&text)
                .iter()
                .map(|r| research_row(root, r, day))
                .collect(),
        ),
    );
    if let Some((kind, error, fix)) = state_refusal(path, value, tier) {
        return refuse(res, kind, &error, &fix);
    }
    Value::Object(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normpath_matches_posixpath() {
        assert_eq!(normpath("/a/./b//c/../d"), "/a/b/d");
        assert_eq!(normpath("//a/../.."), "//");
        assert_eq!(normpath("///a"), "/a");
        assert_eq!(normpath("../a/.."), "..");
        assert_eq!(normpath(""), ".");
        assert!(inside_path("/r/h/x.md", "/r/h/"));
        assert!(!inside_path("/r/h-extra/x.md", "/r/h"));
    }

    #[test]
    fn bounded_quotes_strips_and_truncates() {
        assert_eq!(bounded("a\"b\nc"), "\"a'bc\"");
        let long = "x".repeat(121);
        assert_eq!(bounded(&long), format!("\"{}\u{2026}\"", "x".repeat(120)));
        assert_eq!(
            bounded(&"y".repeat(120)),
            format!("\"{}\"", "y".repeat(120))
        );
    }

    #[test]
    fn ratified_reasons() {
        let r = |line: &str| ratified(&[line]);
        assert_eq!(r("Ratified: 2026-01-02 \u{2192} architect")["ok"], true);
        assert_eq!(r("Ratified: 2026-01-02\u{2192}architect")["ok"], true);
        assert_eq!(r("Ratified: x")["reason"], "malformed");
        assert_eq!(
            r("Ratified: 2026-02-30 \u{2192} architect")["reason"],
            "bad-date"
        );
        assert_eq!(
            r("Ratified: 2026-01-02 \u{2192} plan")["reason"],
            "wrong-target"
        );
        assert_eq!(ratified(&["State: x"])["reason"], "missing");
    }

    #[test]
    fn dates_and_fields() {
        assert_eq!(parse_date("2024-02-29"), Some((2024, 2, 29)));
        assert_eq!(parse_date("2023-02-29"), None);
        assert_eq!(parse_date("0000-01-01"), None);
        assert_eq!(
            field("- **Expires:** 2999-01-01 (x)\n", "Expires").as_deref(),
            Some("2999-01-01 (x)")
        );
        assert_eq!(
            field("Expires:\n\nDomain: z\n", "Expires").as_deref(),
            Some("")
        );
        assert_eq!(field("nothing", "Expires"), None);
        assert!(today().0 >= 2026);
    }

    #[test]
    fn research_paths_find_ticks_links_and_bare_words() {
        let text =
            "## Research\n`a/b.md#x` and [t](c.md) `a/b.md`\nsee notes.md, now\n## Next\n`z.md`\n";
        assert_eq!(research_paths(text), ["a/b.md", "c.md", "notes.md"]);
    }

    #[test]
    fn updated_needs_a_boundary() {
        assert!(has_updated("State: x \u{b7} Updated: 2026"));
        assert!(has_updated("Updated: now"));
        assert!(!has_updated("NotUpdated: now"));
    }
}
