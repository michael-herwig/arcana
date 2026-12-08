//! Entry validation: the check `read` applies and `capture` runs before writing.

use serde_json::{Map, Value};

use crate::py::py_strip;

/// Largest entry file, in bytes.
pub(super) const MAX_ENTRY: usize = 16 * 1024;
/// Longest free-text field, in characters.
const MAX_TEXT: usize = 2000;
/// Deepest container nesting an entry may carry.
pub(super) const MAX_DEPTH: usize = 32;

pub(super) const KINDS: [&str; 4] = ["slow", "inconvenient", "pitfall", "defect"];
pub(super) const SEVERITIES: [&str; 3] = ["low", "medium", "high"];

/// `[a-z0-9][a-z0-9._-]{0,63}` in full.
pub(super) fn name_ok(text: &str) -> bool {
    let mut chars = text.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first
        && text.len() <= 64
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// Container depth of a JSON value, walked level by level.
pub(super) fn nesting(value: &Value) -> usize {
    let mut depth = 0;
    let mut level = vec![value];
    loop {
        let containers: Vec<&Value> = level
            .into_iter()
            .filter(|v| v.is_object() || v.is_array())
            .collect();
        if containers.is_empty() {
            return depth;
        }
        depth += 1;
        level = containers
            .into_iter()
            .flat_map(|v| match v {
                Value::Object(map) => map.values().collect::<Vec<_>>(),
                Value::Array(items) => items.iter().collect(),
                _ => Vec::new(),
            })
            .collect();
    }
}

/// Python's `datetime.fromisoformat` on a value ending `Z` or `+00:00`, for
/// the forms entries carry: `YYYY-MM-DD` or `YYYYMMDD`, one separator
/// character, then `HH`, `HH:MM`, `HH:MM:SS[.f]` or the compact forms.
pub(super) fn parse_ts(value: &Value) -> bool {
    stamp(value).is_some()
}

/// The UTC moment of a valid `ts` as `%Y%m%dT%H%M%SZ`, `None` when [`parse_ts`] refuses it.
pub(super) fn stamp(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let body = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))?;
    let m = moment(body)?;
    let [hour, minute, second] = m.clock;
    Some(format!(
        "{:04}{:02}{:02}T{hour:02}{minute:02}{second:02}Z",
        m.year, m.month, m.day
    ))
}

/// The UTC moment of a valid `ts` in microseconds since the epoch, `None` when [`parse_ts`] refuses it.
pub(super) fn instant(value: &Value) -> Option<i64> {
    let text = value.as_str()?;
    let body = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))?;
    let m = moment(body)?;
    let [hour, minute, second] = m.clock;
    let civil = jiff::civil::DateTime::new(
        i16::try_from(m.year).ok()?,
        i8::try_from(m.month).ok()?,
        i8::try_from(m.day).ok()?,
        i8::try_from(hour).ok()?,
        i8::try_from(minute).ok()?,
        i8::try_from(second).ok()?,
        0,
    )
    .ok()?;
    let moment = jiff::tz::TimeZone::UTC.to_timestamp(civil).ok()?;
    Some(moment.as_microsecond() + i64::from(m.micros))
}

/// A parsed `ts` before its zone suffix.
struct Moment {
    year: u32,
    month: u32,
    day: u32,
    clock: [u32; 3],
    micros: u32,
}

/// The value of exactly `len` ASCII digits.
fn digits(text: &[u8], len: usize) -> Option<u32> {
    (text.len() == len && text.iter().all(u8::is_ascii_digit)).then(|| {
        text.iter()
            .fold(0, |n, d| n * 10 + u32::from(d.saturating_sub(b'0')))
    })
}

fn moment(body: &str) -> Option<Moment> {
    if !body.is_ascii() {
        return None;
    }
    let bytes = body.as_bytes();
    let (year, month, day, time) = if bytes.get(4) == Some(&b'-') {
        if bytes.get(7) != Some(&b'-') {
            return None;
        }
        (
            bytes.get(..4),
            bytes.get(5..7),
            bytes.get(8..10),
            bytes.get(11..),
        )
    } else {
        (
            bytes.get(..4),
            bytes.get(4..6),
            bytes.get(6..8),
            bytes.get(9..),
        )
    };
    let year = digits(year?, 4)?;
    let (month, day) = (digits(month?, 2)?, digits(day?, 2)?);
    let date_ok = i16::try_from(year)
        .ok()
        .zip(i8::try_from(month).ok().zip(i8::try_from(day).ok()))
        .is_some_and(|(y, (m, d))| y >= 1 && jiff::civil::Date::new(y, m, d).is_ok());
    if !date_ok {
        return None;
    }
    let (clock, micros) = time_parts(std::str::from_utf8(time?).ok()?)?;
    Some(Moment {
        year,
        month,
        day,
        clock,
        micros,
    })
}

/// Hour, minute and second of `HH[:MM[:SS[.f]]]` or the compact forms, and the
/// fraction as microseconds (digits past the sixth are dropped, as Python does).
fn time_parts(time: &str) -> Option<([u32; 3], u32)> {
    let (clock, fraction) = match time.split_once(['.', ',']) {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (time, None),
    };
    if fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let parts: Vec<&[u8]> = if clock.contains(':') {
        clock.split(':').map(str::as_bytes).collect()
    } else if matches!(clock.len(), 2 | 4 | 6) {
        // Compact `HH`, `HHMM`, `HHMMSS`.
        clock.as_bytes().chunks(2).collect()
    } else {
        return None;
    };
    // A fraction only follows seconds.
    if (fraction.is_some() && parts.len() != 3) || parts.len() > 3 {
        return None;
    }
    let mut out = [0; 3];
    for ((slot, part), max) in out.iter_mut().zip(&parts).zip([23, 59, 59]) {
        *slot = digits(part, 2).filter(|n| *n <= max)?;
    }
    let micros = fraction.map_or(0, |f| {
        let head: String = f.chars().chain(std::iter::repeat('0')).take(6).collect();
        head.parse().unwrap_or(0)
    });
    Some((out, micros))
}

fn is_text(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key).and_then(Value::as_str).is_some_and(|s| {
        let long = s.chars().count() > MAX_TEXT;
        !py_strip(s).is_empty() && !long
    })
}

fn optional_text(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key)
        .is_none_or(|v| v.as_str().is_some_and(|s| s.chars().count() <= MAX_TEXT))
}

fn text_in(map: &Map<String, Value>, key: &str, default: &str, allowed: &[&str]) -> bool {
    match map.get(key) {
        None => allowed.contains(&default),
        Some(v) => v.as_str().is_some_and(|s| allowed.contains(&s)),
    }
}

/// Why `entry` is not a valid entry, `None` when it is.
pub(super) fn problem(entry: &Value) -> Option<String> {
    let Some(map) = entry.as_object() else {
        return Some("not a JSON object".to_owned());
    };
    if nesting(entry) > MAX_DEPTH {
        return Some(format!("nested over {MAX_DEPTH} levels"));
    }
    match map.get("v") {
        Some(Value::Number(n)) if n.as_i64() == Some(1) => {}
        Some(Value::Number(n)) if n.as_u64().is_some_and(|v| v > 1) => {
            return Some("unsupported v".to_owned());
        }
        _ => return Some("missing or invalid v".to_owned()),
    }
    let source = map.get("source").map_or(Some("self"), Value::as_str);
    let scope = map.get("scope").and_then(Value::as_str);
    let checks: [(&str, bool); 13] = [
        ("ts", map.get("ts").is_some_and(parse_ts)),
        ("kind", text_in(map, "kind", "", &KINDS)),
        (
            "source",
            source.is_some_and(|s| ["self", "trajectory", "seed"].contains(&s)),
        ),
        (
            "scope",
            matches!(scope, Some("harness" | "project"))
                || (scope == Some("unknown") && source == Some("trajectory")),
        ),
        (
            "artifact",
            map.get("artifact")
                .and_then(Value::as_str)
                .is_some_and(name_ok),
        ),
        ("severity", text_in(map, "severity", "low", &SEVERITIES)),
        (
            "cost_min",
            map.get("cost_min")
                .is_none_or(|v| v.as_f64().is_some_and(|n| n >= 0.0)),
        ),
        ("what", is_text(map, "what")),
        ("tell", is_text(map, "tell")),
        ("proposed_change", optional_text(map, "proposed_change")),
        ("evidence", optional_text(map, "evidence")),
        ("role", optional_text(map, "role")),
        ("version", optional_text(map, "version")),
    ];
    checks
        .iter()
        .find(|(_, ok)| !ok)
        .map(|(key, _)| format!("missing or invalid {key}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn good() -> Value {
        json!({"v": 1, "ts": "2026-01-01T00:00:00Z", "kind": "slow", "scope": "harness",
               "artifact": "hex-plan", "what": "w", "tell": "t"})
    }

    fn with(key: &str, value: Value) -> Value {
        let mut entry = good();
        entry[key] = value;
        entry
    }

    #[test]
    fn a_valid_entry_has_no_problem() {
        assert_eq!(problem(&good()), None);
        assert_eq!(problem(&with("source", json!("seed"))), None);
        assert_eq!(problem(&with("cost_min", json!(12.25))), None);
    }

    #[test]
    fn each_field_reports_its_own_name() {
        let cases = [
            ("kind", json!("bogus"), "kind"),
            ("scope", json!("unknown"), "scope"),
            ("artifact", json!("Hex"), "artifact"),
            ("artifact", json!("a".repeat(65)), "artifact"),
            ("severity", json!("urgent"), "severity"),
            ("cost_min", json!(-1), "cost_min"),
            ("cost_min", json!("5"), "cost_min"),
            ("what", json!("   "), "what"),
            ("tell", json!("x".repeat(2001)), "tell"),
            ("role", json!(1), "role"),
            ("ts", json!("2026-01-01T00:00:00+02:00"), "ts"),
            ("ts", json!(5), "ts"),
        ];
        for (key, value, want) in cases {
            assert_eq!(
                problem(&with(key, value.clone())),
                Some(format!("missing or invalid {want}")),
                "{key}={value}"
            );
        }
    }

    #[test]
    fn the_version_and_the_shape_are_checked_first() {
        assert_eq!(problem(&json!([])).as_deref(), Some("not a JSON object"));
        assert_eq!(
            problem(&with("v", json!(2))).as_deref(),
            Some("unsupported v")
        );
        for v in [json!("1"), json!(true), json!(1.0), json!(0), json!(-3)] {
            assert_eq!(
                problem(&with("v", v)).as_deref(),
                Some("missing or invalid v")
            );
        }
        let deep = (0..40).fold(json!([]), |inner, _| json!([inner]));
        assert_eq!(
            problem(&with("x", deep)).as_deref(),
            Some("nested over 32 levels")
        );
    }

    #[test]
    fn timestamps_follow_fromisoformat_for_the_forms_entries_use() {
        for ok in [
            "2026-01-01T00:00:00Z",
            "2026-01-03T00:00:00.500Z",
            "2026-01-04T00:00:00+00:00",
            "20260101T000000Z",
            "2026-01-01T00:00Z",
        ] {
            assert!(parse_ts(&json!(ok)), "{ok}");
        }
        for bad in [
            "2026-01-01",
            "2026-01-01T00:00:00",
            "2026-02-30T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:00:00.Z",
            "2026-01-01Z",
        ] {
            assert!(!parse_ts(&json!(bad)), "{bad}");
        }
    }

    #[test]
    fn nesting_counts_containers_not_scalars() {
        assert_eq!(nesting(&json!(1)), 0);
        assert_eq!(nesting(&json!({})), 1);
        assert_eq!(nesting(&json!({"a": [1, {"b": 2}]})), 3);
    }
}
