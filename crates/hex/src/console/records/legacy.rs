//! The view-only reader of legacy plans: a table whose first header is `WP`
//! and steps written `**<n.m> (WP <k>):**`. It never feeds `next`.

use std::sync::LazyLock;

use regex::Regex;

use crate::console::model::WorkState;

static STEP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:[-*]\s+(\[[ xX]\]\s+)?)?\*\*(\d+\.\d+)\s*\(WP[\s-]*(\d+)\):?\*\*:?")
        .unwrap_or_else(|e| panic!("static regex: {e}"))
});
static WP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^WP[\s-]*(\d+)$").unwrap_or_else(|e| panic!("static regex: {e}"))
});

/// One work package row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyWp {
    /// `WP n`.
    pub id: String,
    /// The shown title; the id when the table has no title column.
    pub title: String,
    /// Ids from `Depends on`, split on commas.
    pub depends_on: Vec<String>,
    /// The `Wave` column; 0 when absent or not a number.
    pub wave: u32,
    /// The `Status` column; unknown values are `Info`.
    pub status: WorkState,
}

/// One step line, bound to its package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyStep {
    /// `n.m`.
    pub id: String,
    /// The package id, `WP k`.
    pub wp: String,
    /// True for a ticked box.
    pub done: bool,
}

/// Cells of a table row, split at every `|` not preceded by a backslash.
fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_matches('|');
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut prev = None;
    for c in inner.chars() {
        if c == '|' && prev != Some('\\') {
            out.push(cell.trim().to_owned());
            cell.clear();
        } else {
            cell.push(c);
        }
        prev = Some(c);
    }
    out.push(cell.trim().to_owned());
    out
}

fn bare(cell: &str) -> String {
    cell.replace(['`', '*'], "").trim().to_owned()
}

/// `WP1`, `WP-6` and `WP 3` all read `WP n`; anything else stays as written.
fn wp_id(cell: &str) -> String {
    let cell = bare(cell);
    WP_RE
        .captures(&cell)
        .and_then(|caps| caps.get(1))
        .map_or(cell.clone(), |n| format!("WP {}", n.as_str()))
}

fn status(cell: &str) -> WorkState {
    match bare(cell).to_lowercase().as_str() {
        "pending" => WorkState::Pending,
        "active" | "in progress" | "in-progress" => WorkState::Active,
        "done" | "complete" | "completed" => WorkState::Done,
        "merged" => WorkState::Merged,
        "failed" => WorkState::Failed,
        "blocked" => WorkState::Blocked,
        "parked" => WorkState::Parked,
        _ => WorkState::Info,
    }
}

/// The rows of the first table whose first header is `WP`; empty when none.
#[must_use]
pub fn packages(text: &str) -> Vec<LegacyWp> {
    let mut lines = text.lines().map(str::trim_start);
    let Some(columns) = lines
        .by_ref()
        .find(|l| l.starts_with('|') && cells(l).first().is_some_and(|c| c == "WP"))
        .map(cells)
    else {
        return Vec::new();
    };
    let column = |row: &[String], name: &str| {
        columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(name))
            .and_then(|at| row.get(at).cloned())
            .unwrap_or_default()
    };
    lines
        .take_while(|l| l.starts_with('|'))
        .map(cells)
        .filter(|row| {
            let filled = row.iter().filter(|c| !c.is_empty());
            !filled
                .clone()
                .all(|c| c.trim_matches([':', '-']).is_empty())
        })
        .map(|row| {
            let id = wp_id(row.first().map_or("", String::as_str));
            let title = ["Title", "Name", "Description"]
                .iter()
                .map(|name| bare(&column(&row, name)))
                .find(|t| !t.is_empty())
                .unwrap_or_else(|| id.clone());
            let depends_on = column(&row, "Depends on")
                .split(',')
                .map(wp_id)
                .filter(|d| !d.is_empty() && !matches!(d.as_str(), "—" | "–" | "-" | "none"))
                .collect();
            LegacyWp {
                title,
                depends_on,
                wave: bare(&column(&row, "Wave")).parse().unwrap_or(0),
                status: status(&column(&row, "Status")),
                id,
            }
        })
        .collect()
}

/// The `**n.m (WP k):**` step lines, in file order.
#[must_use]
pub fn steps(text: &str) -> Vec<LegacyStep> {
    text.lines()
        .filter_map(|line| {
            let caps = STEP_RE.captures(line)?;
            Some(LegacyStep {
                id: caps.get(2)?.as_str().to_owned(),
                wp: format!("WP {}", caps.get(3)?.as_str()),
                done: caps.get(1).is_some_and(|b| b.as_str().contains(['x', 'X'])),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "| WP | Depends on | Wave | Status |\n|---|---|---|---|\n\
        | WP1 | — | 1 | merged |\n| WP-6 | WP1, WP 3 | 2 | in limbo |\n| WP3 | | x | pending |\n";

    #[test]
    fn rows_read_ids_dependencies_wave_and_status() {
        let rows = packages(PLAN);
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["WP 1", "WP 6", "WP 3"]);
        assert_eq!(rows[1].depends_on, ["WP 1", "WP 3"]);
        assert_eq!(rows[0].depends_on, Vec::<String>::new());
        assert_eq!(rows[1].wave, 2);
        assert_eq!(rows[2].wave, 0);
        assert_eq!(rows[0].status, WorkState::Merged);
        assert_eq!(rows[1].status, WorkState::Info);
        assert_eq!(rows[0].title, "WP 1");
    }

    #[test]
    fn a_table_with_another_first_header_is_not_legacy() {
        assert_eq!(
            packages("| Pipeline | Status |\n|---|---|\n| P1 | pending |\n"),
            []
        );
    }

    #[test]
    fn steps_bind_to_their_package() {
        let text = "- [x] **1.1 (WP 2):** write\n**2.3 (WP-4):** other\n- [ ] **9.9 (WP 1):** open\nplain\n";
        let got = steps(text);
        let flat: Vec<(&str, &str, bool)> = got
            .iter()
            .map(|s| (s.id.as_str(), s.wp.as_str(), s.done))
            .collect();
        assert_eq!(
            flat,
            [
                ("1.1", "WP 2", true),
                ("2.3", "WP 4", false),
                ("9.9", "WP 1", false)
            ]
        );
    }
}
