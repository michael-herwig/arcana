//! State: plan Status blocks, pipeline tables, the plan list and active-plan pointers.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use super::homes::{Homes, first_path};
use super::md_files;
use super::memory::section;
use crate::py::{is_py_space, py_split, py_strip, re, read_text, rel, splitlines};

/// Plan states that close a plan; every other non-empty state is open.
const PLAN_TERMINAL: [&str; 1] = ["done"];

static STATUS_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^-[\s\x1c-\x1f]+(State|Tier|Next|Updated|Reviewed):[\s\x1c-\x1f]*(.*)"));
static ACTIVE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^-[\s\x1c-\x1f]+(\*\*)?Active plan:?(\*\*)?:?"));

/// The `## Status` block fields of a plan, read from its first 40 lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PlanStatus {
    /// First word of `State:`; empty when the value is blank.
    pub(crate) state: Option<String>,
    /// 1-based line of `State:`.
    pub(crate) line: Option<usize>,
    /// `Tier:` value.
    pub(crate) tier: Option<String>,
    /// `Next:` value.
    pub(crate) next: Option<String>,
    /// `Updated:` value.
    pub(crate) updated: Option<String>,
    /// `Reviewed:` value.
    pub(crate) reviewed: Option<String>,
}

/// The `## Status` block fields from the first 40 lines; the first of each key wins.
#[must_use]
pub(crate) fn plan_status(text: &str) -> PlanStatus {
    let mut out = PlanStatus::default();
    for (i, line) in splitlines(text).into_iter().take(40).enumerate() {
        let Some(caps) = STATUS_RE.captures(line) else {
            continue;
        };
        let raw = caps.get(2).map_or("", |m| m.as_str());
        let val = py_strip(
            raw.find("<!--")
                .map_or(raw, |at| raw.get(..at).unwrap_or(raw)),
        );
        let slot = match caps.get(1).map_or("", |m| m.as_str()) {
            "State" => &mut out.state,
            "Tier" => &mut out.tier,
            "Next" => &mut out.next,
            "Updated" => &mut out.updated,
            _ => &mut out.reviewed,
        };
        if slot.is_some() {
            continue;
        }
        if caps.get(1).map(|m| m.as_str()) == Some("State") {
            *slot = Some(py_split(val).next().unwrap_or("").to_owned());
            out.line = Some(i + 1);
        } else {
            *slot = Some(val.to_owned());
        }
    }
    out
}

/// One row of a pipeline table: header cell to value, in column order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PipelineRow {
    /// `(column, cell)` pairs; a short row is padded with empty cells.
    pub(crate) cells: Vec<(String, String)>,
    /// 1-based line of the row.
    pub(crate) line: usize,
}

impl PipelineRow {
    /// The cell under `column`; the last of several equal headers wins.
    #[must_use]
    pub(crate) fn get(&self, column: &str) -> Option<&str> {
        self.cells
            .iter()
            .rev()
            .find(|(name, _)| name == column)
            .map(|(_, cell)| cell.as_str())
    }
}

/// The first markdown table whose first header cell is `Pipeline`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PipelineTable {
    /// Header cells.
    pub(crate) columns: Vec<String>,
    /// Body rows, delimiter and all-empty rows dropped.
    pub(crate) rows: Vec<PipelineRow>,
    /// 1-based line of the header.
    pub(crate) line: usize,
}

/// Table cells of a row: split at every `|` not preceded by a backslash.
fn cells(line: &str) -> Vec<String> {
    let inner = py_strip(line).trim_matches('|');
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev = None;
    for (at, c) in inner.char_indices() {
        if c == '|' && prev != Some('\\') {
            out.push(py_strip(inner.get(start..at).unwrap_or_default()).to_owned());
            start = at + 1;
        }
        prev = Some(c);
    }
    out.push(py_strip(inner.get(start..).unwrap_or_default()).to_owned());
    out
}

/// True for a delimiter cell: `:?-+:?`.
fn is_delimiter(cell: &str) -> bool {
    let dashes = cell.strip_prefix(':').unwrap_or(cell);
    let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
    !dashes.is_empty() && dashes.chars().all(|c| c == '-')
}

fn is_table_line(line: &str) -> bool {
    line.trim_start_matches(is_py_space).starts_with('|')
}

/// The first table whose first header cell is `Pipeline`.
#[must_use]
pub(crate) fn pipeline_table(text: &str) -> Option<PipelineTable> {
    let lines = splitlines(text);
    for (i, line) in lines.iter().enumerate() {
        if !is_table_line(line) {
            continue;
        }
        let columns = cells(line);
        if columns.first().map(String::as_str) != Some("Pipeline") {
            continue;
        }
        let mut rows = Vec::new();
        for (j, body) in lines.iter().enumerate().skip(i + 1) {
            if !is_table_line(body) {
                break;
            }
            let row = cells(body);
            if row
                .iter()
                .filter(|c| !c.is_empty())
                .all(|c| is_delimiter(c))
            {
                continue;
            }
            let cells = columns
                .iter()
                .enumerate()
                .map(|(k, name)| (name.clone(), row.get(k).cloned().unwrap_or_default()))
                .collect();
            rows.push(PipelineRow { cells, line: j + 1 });
        }
        return Some(PipelineTable {
            columns,
            rows,
            line: i + 1,
        });
    }
    None
}

/// Row counts per lower-cased Status, in first-seen order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StatusCounts(pub Vec<(String, usize)>);

impl Serialize for StatusCounts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (status, count) in &self.0 {
            map.serialize_entry(status, count)?;
        }
        map.end()
    }
}

/// One plan file; field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Plan {
    /// Project-relative path.
    pub(crate) path: String,
    /// First word of `State:`.
    pub(crate) state: Option<String>,
    /// 1-based line of `State:`.
    pub(crate) line: Option<usize>,
    /// `Tier:` value.
    pub(crate) tier: Option<String>,
    /// `Next:` value.
    pub(crate) next: Option<String>,
    /// True when the pipeline table has a `Repo` column.
    pub(crate) federated: bool,
    /// Pipeline table rows.
    pub(crate) pipelines: usize,
    /// Rows per Status cell.
    pub(crate) pipeline_status: StatusCounts,
}

impl Plan {
    /// True when the plan has a non-empty state other than `done`.
    #[must_use]
    pub(crate) fn is_open(&self) -> bool {
        self.state
            .as_deref()
            .is_some_and(|state| !state.is_empty() && !PLAN_TERMINAL.contains(&state))
    }
}

/// Every `*.md` file of the plans home, by name, with its Status block and pipeline table.
/// A file that cannot be read as UTF-8 is skipped.
#[must_use]
pub(crate) fn plans(root: &Path, homes: &Homes) -> Vec<Plan> {
    let Some(home) = homes.path(root, "plans").filter(|home| home.is_dir()) else {
        return Vec::new();
    };
    let files = md_files(&home);
    files
        .iter()
        .filter_map(|file| {
            let text = read_text(file).ok()?;
            let status = plan_status(&text);
            let table = pipeline_table(&text);
            let mut counts: Vec<(String, usize)> = Vec::new();
            for row in table.iter().flat_map(|t| &t.rows) {
                let cell = row.get("Status").unwrap_or("");
                let lowered = cell.trim_matches(['`', ' ']).to_lowercase();
                let key = if lowered.is_empty() {
                    "(none)".to_owned()
                } else {
                    lowered
                };
                match counts.iter_mut().find(|(name, _)| *name == key) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((key, 1)),
                }
            }
            Some(Plan {
                path: rel(root, file),
                state: status.state,
                line: status.line,
                tier: status.tier,
                next: status.next,
                federated: table
                    .as_ref()
                    .is_some_and(|t| t.columns.iter().any(|c| c == "Repo")),
                pipelines: table.as_ref().map_or(0, |t| t.rows.len()),
                pipeline_status: StatusCounts(counts),
            })
        })
        .collect()
}

/// The paths of the open plans, in list order.
#[must_use]
pub(crate) fn open_plans(plans: &[Plan]) -> Vec<String> {
    plans
        .iter()
        .filter(|plan| plan.is_open())
        .map(|plan| plan.path.clone())
        .collect()
}

/// An `Active plan:` bullet of the `## Memory` section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ActivePlanPointer {
    /// The first backticked path, empty when none.
    pub(crate) path: String,
    /// 1-based `hex.md` line.
    pub(crate) line: usize,
    /// True when the path is a file under the root, `.agents/` or the memory's `.agents/`.
    pub(crate) exists: bool,
}

/// `Active plan:` bullets of the `## Memory` section; empty without a memory file.
#[must_use]
pub(crate) fn active_plan_pointers(
    root: &Path,
    memory_path: Option<&Path>,
) -> Vec<ActivePlanPointer> {
    let Some(memory) = memory_path else {
        return Vec::new();
    };
    let Ok(text) = read_text(memory) else {
        return Vec::new();
    };
    let (lines, first) = section(&text, "Memory");
    let first = first.unwrap_or(0);
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| ACTIVE_RE.is_match(line))
        .map(|(i, line)| {
            let path = first_path(line, false).unwrap_or_default();
            // The spine's three candidates, in its order; the third is the memory
            // file's own `.agents/`, which differs from the second when the file
            // is not under `root`.
            let exists = !path.is_empty()
                && [
                    Some(root.join(&path)),
                    Some(root.join(".agents").join(&path)),
                    memory.ancestors().nth(2).map(|agents| agents.join(&path)),
                ]
                .into_iter()
                .flatten()
                .any(|candidate| candidate.is_file());
            ActivePlanPointer {
                path,
                line: first + i,
                exists,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::homes::homes;
    use super::*;

    fn write(root: &Path, name: &str, body: &str) {
        let file = root.join(name);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, body).expect("write");
    }

    #[test]
    fn status_block_takes_first_keys_and_cuts_comments() {
        let got = plan_status(
            "# P\n- State:   planning  <!-- a → b -->\n- State: later\n- Tier: high <!-- c -->\n- Next: /hex-execute x.md\n- Updated: 2026-11-30\n- Reviewed: 1 <!-- r --> tail\n- Tier: low\n",
        );
        assert_eq!(got.state.as_deref(), Some("planning"));
        assert_eq!(got.line, Some(2));
        assert_eq!(got.tier.as_deref(), Some("high"));
        assert_eq!(got.next.as_deref(), Some("/hex-execute x.md"));
        assert_eq!(got.updated.as_deref(), Some("2026-11-30"));
        assert_eq!(got.reviewed.as_deref(), Some("1"));
    }

    #[test]
    fn status_block_is_limited_to_forty_lines_and_exact_keys() {
        let late = format!("{}- State: planning\n", "x\n".repeat(40));
        assert_eq!(plan_status(&late), PlanStatus::default());
        let edge = format!("{}- State: planning\n", "x\n".repeat(39));
        assert_eq!(plan_status(&edge).line, Some(40));
        let none = plan_status("- State:\n- Owner: me\n-State: glued\n  - Tier: x\n- STATE: a\n");
        assert_eq!(none.state.as_deref(), Some(""));
        assert_eq!(none.tier, None);
        // A comment-only value is an empty state, and a form feed ends the line.
        assert_eq!(
            plan_status("- State: <!-- c -->\n").state.as_deref(),
            Some("")
        );
        assert_eq!(plan_status("a\u{c}- State: x\r\n").line, Some(2));
    }

    #[test]
    fn pipeline_table_handles_escapes_short_rows_and_delimiters() {
        let text = "- State: x\n| Pipeline | Scope | Status |\n|:--|--:|:-:|\n| P1 | a \\| b | `merged` |\n| P2 | c |\n| P3 | d | e | extra |\n| | | |\n|  |\n  | P5 | f | failed |\nafter\n| P6 | g | ignored |\n";
        let table = pipeline_table(text).expect("table");
        assert_eq!(table.line, 2);
        assert_eq!(table.columns, ["Pipeline", "Scope", "Status"]);
        let rows: Vec<_> = table
            .rows
            .iter()
            .map(|r| (r.get("Pipeline"), r.get("Scope"), r.get("Status"), r.line))
            .collect();
        assert_eq!(
            rows,
            [
                (Some("P1"), Some("a \\| b"), Some("`merged`"), 4),
                (Some("P2"), Some("c"), Some(""), 5),
                (Some("P3"), Some("d"), Some("e"), 6),
                (Some("P5"), Some("f"), Some("failed"), 9),
            ]
        );
        assert_eq!(pipeline_table("| Other | x |\n|---|---|\n"), None);
    }

    #[test]
    fn plan_list_counts_statuses_and_flags_federation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        write(
            root,
            ".agents/plans/b.md",
            "- State: executing (w2)\n| Pipeline | Repo | Status |\n|--|--|--|\n| P1 | a | `Merged` |\n| P2 | b | merged |\n| P3 | c | |\n",
        );
        write(root, ".agents/plans/a.md", "- State: done\n");
        write(root, ".agents/plans/c.md", "no status\n");
        write(root, ".agents/plans/d.txt", "- State: planning\n");
        let got = plans(root, &homes(None));
        let paths: Vec<_> = got.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                ".agents/plans/a.md",
                ".agents/plans/b.md",
                ".agents/plans/c.md"
            ]
        );
        assert_eq!(got[1].state.as_deref(), Some("executing"));
        assert!(got[1].federated);
        assert_eq!(got[1].pipelines, 3);
        assert_eq!(
            serde_json::to_string(&got[1].pipeline_status).expect("json"),
            r#"{"merged":2,"(none)":1}"#
        );
        assert_eq!(open_plans(&got), [".agents/plans/b.md"]);
        assert!(!got[2].is_open());
        let keys: Vec<_> = serde_json::to_value(&got[0])
            .expect("json")
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            keys,
            [
                "path",
                "state",
                "line",
                "tier",
                "next",
                "federated",
                "pipelines",
                "pipeline_status"
            ]
        );
    }

    #[test]
    fn missing_plans_home_gives_no_plans() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(plans(dir.path(), &homes(None)), Vec::new());
    }

    #[test]
    fn active_plan_pointers_resolve_through_the_candidates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let memory = "# M\n\n## Pointers\n\n- Active plan: `not-here.md`\n\n## Memory\n\n- **Active plan:** `docs/at-root.md` (d)\n- Active plan: `plans/in-agents.md`\n- Active plan: `plans/missing.md`\n- Active plan:\n- Active plan: `docs/`\n- **Active plan**: `plans/in-agents.md`\n- Active plan (none)\n- Active planning: `plans/in-agents.md`\n  - Active plan: `x.md`\n- Not an Active plan: `x.md`\n";
        write(root, ".agents/memory/hex.md", memory);
        write(root, "docs/at-root.md", "x");
        write(root, ".agents/plans/in-agents.md", "x");
        let file = root.join(".agents/memory/hex.md");
        let got = active_plan_pointers(root, Some(&file));
        let view: Vec<_> = got
            .iter()
            .map(|p| (p.path.as_str(), p.line, p.exists))
            .collect();
        assert_eq!(
            view,
            [
                ("docs/at-root.md", 9, true),
                ("plans/in-agents.md", 10, true),
                ("plans/missing.md", 11, false),
                ("", 12, false),
                ("docs/", 13, false),
                ("plans/in-agents.md", 14, true),
                ("", 15, false),
                ("plans/in-agents.md", 16, true),
            ]
        );
        assert_eq!(active_plan_pointers(root, None), Vec::new());
    }

    #[test]
    fn the_memory_files_own_agents_dir_is_the_third_candidate() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outer = dir.path();
        let memory = "## Memory\n\n- Active plan: `plans/p.md`\n";
        write(outer, ".agents/memory/hex.md", memory);
        write(outer, ".agents/plans/p.md", "x");
        let file = outer.join(".agents/memory/hex.md");
        // `root` is a project below the directory that holds `.agents/`.
        let inner = outer.join("project");
        std::fs::create_dir(&inner).expect("mkdir");
        let got = active_plan_pointers(&inner, Some(&file));
        assert_eq!(got.first().map(|p| p.exists), Some(true));
    }
}
