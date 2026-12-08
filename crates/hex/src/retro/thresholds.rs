//! The numbers `hex retro` folds with, read from the embedded `hex-retro/SKILL.md`.

use std::sync::LazyLock;

use regex::Regex;

use crate::embedded;
use crate::py::re;

/// Matches one `| `name` | value |` table row.
static ROW_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?m)^\|\s*`([a-z0-9-]+)`\s*\|\s*([^|\n]*?)\s*\|"));

/// The nine thresholds of the skill's Thresholds table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Thresholds {
    pub(crate) nudge_entries: f64,
    pub(crate) bar_cost_fraction: f64,
    pub(crate) bar_occurrences: f64,
    pub(crate) bar_folds: f64,
    pub(crate) proposal_cap: f64,
    pub(crate) mine_slow_min: f64,
    pub(crate) mine_errors: f64,
    pub(crate) due_days: f64,
    pub(crate) expiry_days: f64,
}

/// The Thresholds table of the embedded skill text; `None` when the section or
/// a name is missing, or a value is not a number.
pub(crate) fn load() -> Option<Thresholds> {
    parse(embedded::get(embedded::RETRO_SKILL).unwrap_or(""))
}

/// The section runs from the first `#` heading naming Thresholds to the next line starting with `#`.
fn section(text: &str) -> &str {
    let mut offset = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        let bare = line.strip_suffix('\n').unwrap_or(line);
        match start {
            None if bare.starts_with('#') && is_heading(bare) => start = Some(offset + bare.len()),
            Some(from) if bare.starts_with('#') => return text.get(from..offset).unwrap_or(""),
            _ => {}
        }
        offset = end;
    }
    start.and_then(|from| text.get(from..)).unwrap_or("")
}

/// `#+ ` then any text containing `Thresholds`.
fn is_heading(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    rest.len() < line.len() && rest.starts_with(' ') && rest.contains("Thresholds")
}

fn parse(text: &str) -> Option<Thresholds> {
    let rows: Vec<(String, String)> = ROW_RE
        .captures_iter(section(text))
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect();
    // A repeated name keeps its last value, as `dict(findall(...))` does.
    let get = |name: &str| -> Option<f64> {
        let (_, value) = rows.iter().rev().find(|(n, _)| n == name)?;
        value.parse().ok()
    };
    Some(Thresholds {
        nudge_entries: get("nudge-entries")?,
        bar_cost_fraction: get("bar-cost-fraction")?,
        bar_occurrences: get("bar-occurrences")?,
        bar_folds: get("bar-folds")?,
        proposal_cap: get("proposal-cap")?,
        mine_slow_min: get("mine-slow-min")?,
        mine_errors: get("mine-errors")?,
        due_days: get("due-days")?,
        expiry_days: get("expiry-days")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_table_has_every_threshold() {
        let th = load().expect("the embedded SKILL.md carries all nine thresholds");
        assert!((th.bar_cost_fraction - 0.10).abs() < f64::EPSILON);
        assert!((th.expiry_days - 90.0).abs() < f64::EPSILON);
    }

    const TABLE: &str = "# T\n\n## Thresholds\n\n| Name | Value |\n|---|---|\n\
| `nudge-entries` | 5 |\n| `bar-cost-fraction` | 0.5 |\n| `bar-occurrences` | 3 |\n\
| `bar-folds` | 2 |\n| `proposal-cap` | 10 |\n| `mine-slow-min` | 10 |\n\
| `mine-errors` | 2 |\n| `due-days` | 30 |\n| `expiry-days` | 90 |\n\n## Next\n| `due-days` | 1 |\n";

    #[test]
    fn a_complete_table_parses_and_stops_at_the_next_heading() {
        let th = parse(TABLE).expect("parses");
        assert!((th.due_days - 30.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_missing_name_a_bad_number_or_no_section_is_none() {
        assert!(parse(&TABLE.replace("`mine-errors` | 2", "`mine-errors` | two")).is_none());
        assert!(parse(&TABLE.replace("`due-days`", "`due-day`")).is_none());
        assert!(parse(&TABLE.replace("## Thresholds", "## Limits")).is_none());
        assert!(parse("").is_none());
    }
}
