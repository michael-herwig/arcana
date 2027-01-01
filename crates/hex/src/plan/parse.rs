//! A parsed plan file and the checks `plan lint` runs on it (`hexlib/plan.py`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::py::{is_py_space, py_strip, re, rel, repr, splitlines};
use crate::report::{Level, PLAN_STATES};
use crate::state::homes::{TICK_RE, homes};
use crate::state::memory::find_memory;
use crate::state::plans::{PipelineTable, PlanStatus, pipeline_table, plan_status};

/// The values a pipeline row's Status cell may hold.
const STATUSES: [&str; 4] = ["pending", "active", "merged", "failed"];
/// The values a Marks cell may hold; the empty string is no mark.
const MARKS: [&str; 3] = ["", "hard", "review"];
/// Columns whose absence is an error.
const REQUIRED: [&str; 4] = ["Pipeline", "Expected Files", "Depends on", "Status"];
/// Columns whose absence is a warning.
const OPTIONAL: [&str; 3] = ["Scope", "Wave", "Marks"];
/// Cell texts that mean "no value" in a Depends on cell.
const NONE_TOKENS: [&str; 5] = ["", "—", "–", "-", "none"];

/// The `**Critical path:**` line; group 1 is the rest of the line.
pub(super) static CRIT_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^\s*(?:[-*]\s+)?\*\*Critical path\b[^*\n]*\*\*:?\s*(.*)$"));
/// A requirement or scope ID such as `C-013`.
pub(crate) static ID_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\b[A-Z]+-\d+\b"));
static SUBROW_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^.+\.\d+$"));
static PAREN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\([^)]*\)"));
static LIST_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[,;]|<br\s*/?>|\band\b|\+"));
/// `<plan-slug>/<pipeline id>`: taken out before the split, so `and` inside a slug stays.
static EXTERNAL_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"[^\s,;+/|()\[\]<>`*]+/[^\s,;+/|()\[\]<>`*]+"));
static FILE_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| re(r",|<br\s*/?>"));
static MARK_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[,/]"));
static DIGITS_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\d+"));

/// The plan file `path` names: absolute as is, else `root/path` or `cwd/path`
/// when that is a file, else `root/path` (`plan._resolve`).
#[must_use]
pub(crate) fn resolve(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    let candidates = [
        Some(root.join(path)),
        std::env::current_dir().ok().map(|cwd| cwd.join(path)),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| root.join(path))
}

/// The text of a plan file, lossy on invalid UTF-8 and with line endings kept
/// (`plan._read`); an unreadable file reads as empty.
/// `write::read_exact` is the byte-faithful read the writers use.
#[must_use]
pub(crate) fn read(path: &Path) -> String {
    std::fs::read(path).map_or_else(
        |_| String::new(),
        |bytes| String::from_utf8_lossy(&bytes).into_owned(),
    )
}

/// A table cell without backticks and asterisks, trimmed (`plan._clean`).
#[must_use]
pub(crate) fn clean(cell: &str) -> String {
    py_strip(&cell.replace(['`', '*'], "")).to_owned()
}

/// The entries of a Depends on cell, `P1 (contract)` naming `P1`: the pipelines of this plan, and
/// apart from them the ones of other plans.
fn split_list(cell: &str) -> (Vec<String>, Vec<String>) {
    let bare = PAREN_RE.replace_all(cell, " ");
    let external = EXTERNAL_RE
        .find_iter(&bare)
        .map(|tok| tok.as_str().trim_end_matches('.').to_owned())
        .collect();
    let rest = EXTERNAL_RE.replace_all(&bare, " ");
    let local = LIST_SPLIT_RE
        .split(&rest)
        .map(clean)
        .map(|tok| tok.trim_matches(['[', ']', '(', ')', ' ']).to_owned())
        .filter(|tok| !NONE_TOKENS.contains(&tok.to_lowercase().as_str()))
        .collect();
    (local, external)
}

/// The paths of an Expected Files cell: the backticked tokens, else the cell
/// split on `,` and `<br>` (`plan._file_tokens`).
#[must_use]
pub(crate) fn file_tokens(cell: &str) -> Vec<String> {
    let ticks: Vec<&str> = TICK_RE
        .captures_iter(cell)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str()))
        .collect();
    let tokens: Vec<&str> = if ticks.is_empty() {
        FILE_SPLIT_RE.split(cell).collect()
    } else {
        ticks
    };
    tokens
        .into_iter()
        .map(py_strip)
        .filter(|tok| !tok.is_empty() && !["—", "–", "-"].contains(tok))
        .map(str::to_owned)
        .collect()
}

/// A path without `./`, a trailing `/**`, `/*` or `/`; the empty path is `.`.
fn norm_path(path: &str) -> &str {
    let mut path = py_strip(path).trim_matches('`');
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    for suffix in ["/**", "/*"] {
        if let Some(rest) = path.strip_suffix(suffix) {
            path = rest;
        }
    }
    let path = path.trim_end_matches('/');
    if path.is_empty() { "." } else { path }
}

fn overlap(a: &str, b: &str) -> bool {
    a == b
        || a == "."
        || b == "."
        || a.starts_with(&format!("{b}/"))
        || b.starts_with(&format!("{a}/"))
}

/// The first run of digits of a cell.
// shortcut: ASCII digits that fit an i64; Python also reads other Unicode digits and big ints, add that when a plan needs it.
fn first_int(cell: &str) -> Option<i64> {
    DIGITS_RE.find(cell)?.as_str().parse().ok()
}

/// One finding of a plan before it gets its path.
#[derive(Debug, Clone)]
pub(super) struct Finding {
    pub(super) level: Level,
    pub(super) check: &'static str,
    pub(super) line: Option<usize>,
    pub(super) message: String,
}

/// One pipeline row, cells already cleaned.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub(super) id: String,
    pub(super) repo: String,
    pub(super) scope: String,
    pub(super) files: Vec<String>,
    pub(super) depends_on: Vec<String>,
    /// `<plan-slug>/<pipeline id>` entries; no graph check reads them.
    pub(super) external: Vec<String>,
    pub(super) marks: Vec<String>,
    pub(super) status: String,
    declared: Option<String>,
    pub(super) line: usize,
}

/// One parsed plan file; every check reads from here.
#[derive(Debug)]
pub(super) struct Parsed {
    pub(super) rel: String,
    pub(super) lines: Vec<String>,
    pub(super) status: PlanStatus,
    pub(super) table: Option<PipelineTable>,
    pub(super) federated: bool,
    pub(super) findings: Vec<Finding>,
    pub(super) rows: Vec<Row>,
    by_id: HashMap<String, usize>,
}

impl Parsed {
    pub(super) fn new(root: &Path, path: &Path) -> Self {
        let text = read(path);
        let table = pipeline_table(&text);
        let federated = table
            .as_ref()
            .is_some_and(|t| t.columns.iter().any(|c| c == "Repo"));
        let mut plan = Self {
            rel: rel(root, path),
            lines: splitlines(&text).into_iter().map(str::to_owned).collect(),
            status: plan_status(&text),
            table,
            federated,
            findings: Vec::new(),
            rows: Vec::new(),
            by_id: HashMap::new(),
        };
        plan.read_rows();
        plan.check(root);
        plan
    }

    fn add(&mut self, level: Level, check: &'static str, line: Option<usize>, message: String) {
        self.findings.push(Finding {
            level,
            check,
            line,
            message,
        });
    }

    fn has_column(&self, name: &str) -> bool {
        self.table
            .as_ref()
            .is_some_and(|t| t.columns.iter().any(|c| c == name))
    }

    fn read_rows(&mut self) {
        let Some(table) = self.table.clone() else {
            return;
        };
        for r in &table.rows {
            let cell = |name: &str| r.get(name).unwrap_or("");
            let id = clean(cell("Pipeline"));
            // Dotted sub-rows (`P1.1`) are read and ignored.
            if id.is_empty() || SUBROW_RE.is_match(&id) {
                continue;
            }
            let repo = clean(cell("Repo"));
            let (depends_on, external) = split_list(cell("Depends on"));
            let row = Row {
                repo: if repo.is_empty() {
                    ".".to_owned()
                } else {
                    repo
                },
                scope: py_strip(cell("Scope")).to_owned(),
                files: file_tokens(cell("Expected Files")),
                depends_on,
                external,
                marks: MARK_SPLIT_RE
                    .split(cell("Marks"))
                    .map(|m| clean(m).to_lowercase())
                    .filter(|m| !m.is_empty())
                    .collect(),
                status: clean(cell("Status")).to_lowercase(),
                declared: r.get("Wave").map(str::to_owned),
                line: r.line,
                id,
            };
            if self.by_id.contains_key(&row.id) {
                let message = format!("duplicate pipeline id {}", row.id);
                self.add(Level::Error, "plan-deps", Some(row.line), message);
                continue;
            }
            self.by_id.insert(row.id.clone(), self.rows.len());
            self.rows.push(row);
        }
    }

    fn check(&mut self, root: &Path) {
        let state = self.status.state.clone().unwrap_or_default();
        let state_line = self.status.line;
        if state_line.is_some() && !PLAN_STATES.contains(&state.as_str()) {
            let message = format!(
                "State {} is not one of {}",
                repr(&state),
                PLAN_STATES.join(", ")
            );
            self.add(Level::Error, "plan-state", state_line, message);
        }
        let Some(table_line) = self.table.as_ref().map(|t| t.line) else {
            return;
        };
        if state == "landing" && !self.federated {
            let message = "State landing needs a Repo column (federated plans only)".to_owned();
            self.add(Level::Error, "plan-state", state_line, message);
        }
        if self.federated
            && (state == "planning" || state == "plan-approved")
            && homes(find_memory(root).as_deref()).federation.is_empty()
        {
            let message = "a Repo column marks a federated plan, but hex.md declares no `Federation:` repository: drop the column, or declare the repositories".to_owned();
            self.add(Level::Error, "plan-repo", Some(table_line), message);
        }
        if state_line.is_none() {
            let message = "no `- State:` line in the first 40 lines".to_owned();
            self.add(Level::Error, "plan-state", None, message);
        }
        for (names, level) in [
            (&REQUIRED[..], Level::Error),
            (&OPTIONAL[..], Level::Warning),
        ] {
            for col in names {
                if !self.has_column(col) {
                    let message = format!("missing column {}", repr(col));
                    self.add(level, "plan-columns", Some(table_line), message);
                }
            }
        }
        self.check_rows();
        self.check_graph();
        for (level, check, line, message) in super::graph::check_steps(root, self) {
            self.add(level, check, Some(line), message);
        }
        if self.rows.len() >= 2 && !self.lines.iter().any(|ln| CRIT_RE.is_match(ln)) {
            let message = format!(
                "no `**Critical path:**` line for {} pipelines",
                self.rows.len()
            );
            self.add(
                Level::Error,
                "plan-critical-path",
                Some(table_line),
                message,
            );
        }
    }

    fn check_rows(&mut self) {
        let has_status = self.has_column("Status");
        let rows = self.rows.clone();
        for r in &rows {
            if has_status && !STATUSES.contains(&r.status.as_str()) {
                let message = format!(
                    "pipeline {}: Status {} is not one of {}",
                    r.id,
                    repr(&r.status),
                    STATUSES.join(", ")
                );
                self.add(Level::Error, "plan-status", Some(r.line), message);
            }
            for m in &r.marks {
                if !MARKS.contains(&m.as_str()) {
                    let message = format!(
                        "pipeline {}: Mark {} is not one of hard, review",
                        r.id,
                        repr(m)
                    );
                    self.add(Level::Error, "plan-marks", Some(r.line), message);
                }
            }
        }
        let hard: Vec<&str> = rows
            .iter()
            .filter(|r| r.marks.iter().any(|m| m == "hard"))
            .map(|r| r.id.as_str())
            .collect();
        if hard.len() > rows.len().div_euclid(4).max(1) {
            let message = format!(
                "{} pipelines marked hard ({}); at most one in four",
                hard.len(),
                hard.join(", ")
            );
            self.add(Level::Warning, "plan-marks", None, message);
        }
        for (i, a) in rows.iter().enumerate() {
            for b in rows.iter().skip(i + 1) {
                if a.repo != b.repo {
                    continue;
                }
                let mut hits = Vec::new();
                for fa in &a.files {
                    for fb in &b.files {
                        if overlap(norm_path(fa), norm_path(fb)) {
                            hits.push(if fa == fb {
                                fa.clone()
                            } else {
                                format!("{fa} ~ {fb}")
                            });
                        }
                    }
                }
                // Rows ordered by `Depends on` never run together: the later one branches
                // from the earlier one's tip, so a shared file is no conflict.
                if !hits.is_empty() && !self.waits_on(&a.id, &b.id) && !self.waits_on(&b.id, &a.id)
                {
                    let shown = hits.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                    let message = format!(
                        "pipelines {} and {} overlap in repo {}: {shown}{}",
                        a.id,
                        b.id,
                        a.repo,
                        if hits.len() > 3 { " ..." } else { "" }
                    );
                    self.add(Level::Error, "plan-disjoint", Some(b.line), message);
                }
            }
        }
    }

    fn check_graph(&mut self) {
        let rows = self.rows.clone();
        for r in &rows {
            for d in &r.depends_on {
                if !self.by_id.contains_key(d) {
                    let message = format!("pipeline {} depends on unknown {}", r.id, repr(d));
                    self.add(Level::Error, "plan-deps", Some(r.line), message);
                }
            }
        }
        let cycles = self.cycles();
        for cyc in &cycles {
            let line = cyc.first().and_then(|id| self.row(id)).map(|r| r.line);
            let message = format!("dependency cycle: {}", cyc.join(" -> "));
            self.add(Level::Error, "plan-cycle", line, message);
        }
        if cycles.is_empty() && self.has_column("Wave") {
            let waves = self.waves();
            for (r, computed) in rows.iter().zip(waves) {
                let declared = r.declared.as_deref().and_then(first_int);
                if let Some(declared) = declared.filter(|d| usize::try_from(*d) != Ok(computed)) {
                    let message =
                        format!("pipeline {}: Wave {declared}, computed {computed}", r.id);
                    self.add(Level::Warning, "plan-wave", Some(r.line), message);
                }
            }
        }
    }

    pub(super) fn row(&self, id: &str) -> Option<&Row> {
        self.by_id.get(id).and_then(|&i| self.rows.get(i))
    }

    /// The dependencies of row `idx` that name a pipeline.
    pub(super) fn deps(&self, idx: usize) -> Vec<&str> {
        self.rows
            .get(idx)
            .map(|r| r.depends_on.iter())
            .into_iter()
            .flatten()
            .filter(|d| self.by_id.contains_key(*d))
            .map(String::as_str)
            .collect()
    }

    /// The dependencies of pipeline `id` that name a pipeline.
    fn deps_of(&self, id: &str) -> Vec<&str> {
        self.row(id)
            .map(|r| r.depends_on.iter())
            .into_iter()
            .flatten()
            .filter(|d| self.by_id.contains_key(*d))
            .map(String::as_str)
            .collect()
    }

    /// True when pipeline `id` depends on `on`, directly or through others.
    fn waits_on(&self, id: &str, on: &str) -> bool {
        let mut seen = HashSet::new();
        let mut todo = self.deps_of(id);
        while let Some(d) = todo.pop() {
            if d == on {
                return true;
            }
            if seen.insert(d) {
                todo.extend(self.deps_of(d));
            }
        }
        false
    }

    /// Each dependency cycle once, as `P1, P2, P1` (each depends on the next).
    fn cycles(&self) -> Vec<Vec<String>> {
        struct Walk<'a> {
            plan: &'a Parsed,
            found: Vec<Vec<String>>,
            seen: HashSet<Vec<&'a str>>,
            done: HashSet<&'a str>,
            stack: Vec<&'a str>,
        }
        impl<'a> Walk<'a> {
            fn visit(&mut self, n: &'a str) {
                self.stack.push(n);
                for d in self.plan.deps_of(n) {
                    if let Some(at) = self.stack.iter().position(|s| *s == d) {
                        let cyc: Vec<&str> = self.stack.iter().skip(at).copied().collect();
                        // The first smallest id starts the canonical rotation.
                        let k = cyc
                            .iter()
                            .enumerate()
                            .min_by_key(|(_, id)| **id)
                            .map_or(0, |(i, _)| i);
                        let key: Vec<&str> = cyc
                            .iter()
                            .skip(k)
                            .chain(cyc.iter().take(k))
                            .copied()
                            .collect();
                        if self.seen.insert(key) {
                            let mut shown: Vec<String> =
                                cyc.iter().map(|id| (*id).to_owned()).collect();
                            shown.push(d.to_owned());
                            self.found.push(shown);
                        }
                    } else if !self.done.contains(d) {
                        self.visit(d);
                    }
                }
                self.stack.pop();
                self.done.insert(n);
            }
        }
        let mut walk = Walk {
            plan: self,
            found: Vec::new(),
            seen: HashSet::new(),
            done: HashSet::new(),
            stack: Vec::new(),
        };
        for r in &self.rows {
            if !walk.done.contains(r.id.as_str()) {
                walk.visit(&r.id);
            }
        }
        walk.found
    }

    /// The computed wave of every row: `1 + max wave of its dependencies`.
    /// Only for a graph without a cycle.
    pub(super) fn waves(&self) -> Vec<usize> {
        let mut memo = HashMap::new();
        self.rows
            .iter()
            .map(|r| self.wave(&r.id, &mut memo))
            .collect()
    }

    fn wave<'a>(&'a self, id: &'a str, memo: &mut HashMap<&'a str, usize>) -> usize {
        if let Some(known) = memo.get(id) {
            return *known;
        }
        let wave = 1 + self
            .deps_of(id)
            .into_iter()
            .map(|d| self.wave(d, memo))
            .max()
            .unwrap_or(0);
        memo.insert(id, wave);
        wave
    }

    /// Index of the pipeline `id`.
    pub(super) fn index(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    /// True when the pipeline table has `name` as a column.
    pub(super) fn column(&self, name: &str) -> bool {
        self.has_column(name)
    }
}

/// Characters of leading white space, as `len(ln) - len(ln.lstrip())`.
pub(crate) fn indent_of(line: &str) -> usize {
    line.chars().count() - line.trim_start_matches(is_py_space).chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_drops_ticks_and_stars_then_trims() {
        assert_eq!(clean(" `**P1**` "), "P1");
        assert_eq!(clean(""), "");
    }

    #[test]
    fn file_tokens_prefer_backticks_else_split_on_comma_and_br() {
        assert_eq!(file_tokens("`a/` and `b.rs`, c"), ["a/", "b.rs"]);
        assert_eq!(file_tokens("a, b<br>c <br/> —, -"), ["a", "b", "c"]);
        assert_eq!(file_tokens("—").len(), 0);
    }

    #[test]
    fn id_re_matches_whole_ids_only() {
        let found: Vec<&str> = ID_RE
            .find_iter("C-013, S-001 and xC-1 ab-2 D-7x")
            .map(|m| m.as_str())
            .collect();
        assert_eq!(found, ["C-013", "S-001"]);
    }

    #[test]
    fn resolve_keeps_absolute_prefers_root_then_cwd() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        // `/abs` is rooted but not absolute on Windows, which has no drive-less absolute path.
        let abs = std::env::temp_dir().join("abs").join("p.md");
        assert_eq!(resolve(root, &abs), abs);
        assert_eq!(resolve(root, Path::new("none.md")), root.join("none.md"));
        std::fs::write(root.join("p.md"), "x").expect("write");
        assert_eq!(resolve(root, Path::new("p.md")), root.join("p.md"));
    }

    #[test]
    fn read_is_lossy_and_keeps_carriage_returns() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("p.md");
        std::fs::write(&file, b"a\r\nb\xff").expect("write");
        assert_eq!(read(&file), "a\r\nb\u{fffd}");
        assert_eq!(read(&dir.path().join("missing")), "");
    }

    #[test]
    fn dependency_cells_split_and_drop_none_tokens() {
        assert_eq!(
            split_list("P1 (contract), P2 and `P3`").0,
            ["P1", "P2", "P3"]
        );
        assert_eq!(split_list("—").0.len(), 0);
        assert_eq!(split_list("None").0.len(), 0);
        let (local, external) = split_list("P1<br/>`plan-a-and-b/P2` and plan_c/P1+P3");
        assert_eq!(local, ["P1", "P3"]);
        assert_eq!(external, ["plan-a-and-b/P2", "plan_c/P1"]);
    }

    #[test]
    fn paths_overlap_by_directory_prefix() {
        assert!(overlap(norm_path("a/**"), norm_path("./a/b.rs")));
        assert!(!overlap(norm_path("a/"), norm_path("ab/c")));
        assert!(overlap(norm_path("/"), norm_path("x")));
    }
}
