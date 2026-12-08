//! The ledger on disk: reading its rows and the checks `fold` makes of them.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::Die;
use super::entry::{SEVERITIES, parse_ts};
use super::paths::Paths;
use crate::py::{endswith, py_strip};

/// One ledger row, every key it carries.
pub(super) type Row = Map<String, Value>;

const STATUSES: [&str; 5] = ["open", "deferred", "fixed", "reopened", "expired"];

/// `^[a-z0-9][a-z0-9-]{2,79}$` in full.
pub(super) fn id_ok(id: &str) -> bool {
    let mut chars = id.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first
        && (3..=80).contains(&id.len())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// One to eighty characters, not all white space.
pub(super) fn owner_ok(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| !py_strip(s).is_empty() && s.chars().count() <= 80)
}

/// A strict `YYYY-MM-DD` calendar date from year 1 on.
pub(super) fn day_ok(value: &Value) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let digits = |from: usize, to: usize| -> Option<i16> {
        let part = text.get(from..to)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let shaped = text.len() == 10 && text.get(4..5) == Some("-") && text.get(7..8) == Some("-");
    let date = (shaped, digits(0, 4), digits(5, 7), digits(8, 10));
    let (true, Some(y), Some(m), Some(d)) = date else {
        return false;
    };
    y >= 1
        && i8::try_from(m)
            .ok()
            .zip(i8::try_from(d).ok())
            .is_some_and(|(m, d)| jiff::civil::Date::new(y, m, d).is_ok())
}

fn is_int(value: &Value) -> bool {
    matches!(value, Value::Number(n) if n.is_i64() || n.is_u64())
}

fn strs(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_array)
        .is_some_and(|items| items.iter().all(Value::is_string))
}

/// The first field of a version 1 row that `fold` cannot rely on.
fn row_problem(row: &Row) -> Option<&'static str> {
    let ts_or_null = |k: &str| row.get(k).is_some_and(|v| v.is_null() || parse_ts(v));
    let absent_or = |k: &str, ok: fn(&Value) -> bool| row.get(k).is_none_or(ok);
    let fixed = match row.get("fixed") {
        Some(Value::Null) => true,
        Some(Value::Object(f)) => {
            f.get("at").is_some_and(parse_ts)
                && f.get("stale_versions").is_none_or(|s| strs(Some(s)))
        }
        _ => false,
    };
    let checks: [(&'static str, bool); 15] = [
        (
            "status",
            row.get("status")
                .and_then(Value::as_str)
                .is_some_and(|s| STATUSES.contains(&s)),
        ),
        ("entries", strs(row.get("entries"))),
        ("versions", strs(row.get("versions"))),
        ("occurrences", row.get("occurrences").is_some_and(is_int)),
        ("folds", row.get("folds").is_some_and(is_int)),
        (
            "cost_min",
            row.get("cost_min")
                .is_some_and(|v| matches!(v, Value::Number(_))),
        ),
        (
            "severity",
            row.get("severity").is_some_and(|v| {
                v.is_null() || v.as_str().is_some_and(|s| SEVERITIES.contains(&s))
            }),
        ),
        ("first_seen", ts_or_null("first_seen")),
        ("last_seen", ts_or_null("last_seen")),
        ("fixed", fixed),
        ("declined_at", absent_or("declined_at", parse_ts)),
        ("owner", absent_or("owner", owner_ok)),
        ("due", absent_or("due", day_ok)),
        ("expires", absent_or("expires", day_ok)),
        ("expired_at", absent_or("expired_at", parse_ts)),
    ];
    checks.iter().find(|(_, ok)| !ok).map(|(key, _)| *key)
}

fn stale(name: &str) -> Die {
    Die::invalid(format!(
        "ledger row {name} is not a v 1 row this `hex retro` can rewrite"
    ))
}

/// Every row of the ledger by id; the first unusable row refuses the fold.
///
/// # Errors
/// Exit 2 when a row is a symlink, not JSON, not version 1 or has an unusable field.
pub(super) fn load_rows(paths: &Paths) -> Result<BTreeMap<String, Row>, Die> {
    let mut names: Vec<String> = std::fs::read_dir(&paths.ledger)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| endswith(n, ".json"))
        .collect();
    names.sort();
    let mut rows = BTreeMap::new();
    for name in names {
        let path = paths.ledger.join(&name);
        let linked = path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        let parsed = (!linked)
            .then(|| std::fs::read_to_string(&path).ok())
            .flatten()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let Some(Value::Object(row)) = parsed else {
            return Err(stale(&name));
        };
        if !row
            .get("v")
            .is_some_and(|v| v.as_i64() == Some(1) && v.is_i64())
        {
            return Err(stale(&name));
        }
        if let Some(problem) = row_problem(&row) {
            return Err(Die::invalid(format!(
                "ledger row {name}: missing or invalid {problem}"
            )));
        }
        let stem = path
            .file_stem()
            .map_or_default(|s| s.to_string_lossy().into_owned());
        rows.insert(stem, row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn ids_follow_the_pattern() {
        assert!(id_ok("abc") && id_ok("a-b-9") && id_ok(&"a".repeat(80)));
        assert!(!id_ok("ab") && !id_ok("-ab") && !id_ok("Abc") && !id_ok(&"a".repeat(81)));
    }

    #[test]
    fn days_are_strict_calendar_dates() {
        assert!(day_ok(&json!("2026-02-28")) && day_ok(&json!("0001-01-01")));
        for bad in [
            "2026-02-30",
            "20260101",
            "2026-1-01",
            "0000-01-01",
            "2026-01-01 ",
        ] {
            assert!(!day_ok(&json!(bad)), "{bad}");
        }
        assert!(!day_ok(&json!(20_260_101)));
    }

    #[test]
    fn a_row_names_its_first_bad_field() {
        let row = |extra: Value| -> Row {
            let mut r = json!({"status": "open", "entries": [], "versions": [], "occurrences": 0,
                "folds": 0, "cost_min": 0, "severity": null, "first_seen": null,
                "last_seen": null, "fixed": null});
            for (k, v) in extra.as_object().into_iter().flatten() {
                r[k] = v.clone();
            }
            r.as_object().cloned().unwrap_or_default()
        };
        assert_eq!(row_problem(&row(json!({}))), None);
        assert_eq!(
            row_problem(&row(json!({"occurrences": 1.0}))),
            Some("occurrences")
        );
        assert_eq!(row_problem(&row(json!({"owner": " "}))), Some("owner"));
        assert_eq!(row_problem(&row(json!({"fixed": {}}))), Some("fixed"));
    }
}
