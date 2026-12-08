//! Readers of the shipped markdown that `config` consults: the role index of
//! `workers.md`, the class-to-model example of `models.md`, the `## Phase N:`
//! identifiers of the tier files, and a forked workflow file's table.
//!
//! The shipped files are embedded, so none of these reads the disk.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::vocab::{FALLBACK_ROLES, TIERS};
use crate::embedded;
use crate::py::{is_py_space, py_split, py_strip, re, splitlines};

/// Python's `_norm_id`: the identifier with white space collapsed, lower-cased.
#[must_use]
pub(crate) fn norm_id(text: &str) -> String {
    py_split(text).collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Python's `_glob_problem`: why `glob` is not a repository-relative glob, `None` when it is.
#[must_use]
pub(crate) fn glob_problem(glob: &str) -> Option<&'static str> {
    let count = |c: char| glob.chars().filter(|&x| x == c).count();
    if py_strip(glob).is_empty() {
        Some("is empty")
    } else if glob.starts_with('/') {
        Some("is absolute")
    } else if glob.starts_with("./") {
        Some("starts with './'")
    } else if glob.starts_with('!') {
        Some("negates with '!'")
    } else if glob.split('/').any(|seg| seg == "..") {
        Some("has a '..' segment")
    } else if count('[') != count(']') {
        Some("has an unterminated character class")
    } else if count('{') != count('}') {
        Some("has an unterminated alternation")
    } else {
        None
    }
}

static ROLE_ROW: LazyLock<Regex> = LazyLock::new(|| re(r"^\|\s*`([A-Za-z0-9_-]+)`\s*\|"));

/// The roles of `workers.md`'s `## Role index` table; the fallback list when the table is empty.
pub(crate) static ROLES: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let text = embedded::get(embedded::WORKERS).unwrap_or_default();
    let mut roles = HashSet::new();
    let mut on = false;
    for line in splitlines(text) {
        if line.starts_with("## ") {
            on = py_strip(line) == "## Role index";
            continue;
        }
        if on && let Some(name) = ROLE_ROW.captures(line).and_then(|c| c.get(1)) {
            roles.insert(name.as_str().to_string());
        }
    }
    if roles.is_empty() {
        roles = FALLBACK_ROLES.iter().map(ToString::to_string).collect();
    }
    roles
});

static EXAMPLE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        "`(light|standard|standard-high|deep)`\\s*\u{2192}\\s*([A-Za-z](?:[\\w.-]*\\w)?)(?:\\s+at\\s+`effort:\\s*(\\w+)`)?",
    )
});

/// The `models.md` example mapping: class to its lower-cased model and the
/// effort the example names (`None` when it names none). The last mention of a class wins.
pub(crate) static MODEL_EXAMPLE: LazyLock<HashMap<String, (String, Option<String>)>> =
    LazyLock::new(|| {
        let text = embedded::get(embedded::MODELS).unwrap_or_default();
        let flat = re(r"\s+").replace_all(text, " ");
        let mut out = HashMap::new();
        for caps in EXAMPLE.captures_iter(&flat) {
            let at = |n: usize| caps.get(n).map(|m| m.as_str());
            if let (Some(class), Some(model)) = (at(1), at(2)) {
                let effort = at(3).filter(|e| !e.is_empty()).map(str::to_string);
                out.insert(class.to_string(), (model.to_lowercase(), effort));
            }
        }
        out
    });

static PHASE_HEADING: LazyLock<Regex> = LazyLock::new(|| re(r"^##\s+Phase\s+\d+:\s*(.*)$"));
static SKIP: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bskip"));

/// One `## Phase N: <identifier>` heading of a tier file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PhaseId {
    pub(crate) ident: String,
    pub(crate) skipped: bool,
}

/// Python's `_phase_ids`: the headings of a shipped tier file in file order;
/// `None` when no such file is embedded.
#[must_use]
pub(crate) fn phase_ids(skill: &str, tier: &str) -> Option<Vec<PhaseId>> {
    let text = embedded::get(&format!("{skill}/tier-{tier}.md"))?;
    let mut out = Vec::new();
    for line in splitlines(text) {
        let Some(rest) = PHASE_HEADING
            .captures(line)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
        else {
            continue;
        };
        let cut = [rest.find('('), rest.find(" \u{2014} ")]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(rest.len());
        let ident = py_strip(rest.get(..cut).unwrap_or(rest)).to_string();
        let after: String = rest.chars().skip(ident.chars().count()).collect();
        out.push(PhaseId {
            skipped: SKIP.is_match(&after),
            ident,
        });
    }
    Some(out)
}

/// Python's `_required_phases`: the identifiers every tier file of `skill`
/// lists without a skip, by normalised id, as the first file spells them.
#[must_use]
pub(crate) fn required_phases(skill: &str) -> Option<BTreeMap<String, String>> {
    let sets: Vec<BTreeMap<String, String>> = TIERS
        .iter()
        .filter_map(|tier| phase_ids(skill, tier))
        .map(|ids| {
            ids.into_iter()
                .filter(|p| !p.skipped)
                .map(|p| (norm_id(&p.ident), p.ident))
                .collect()
        })
        .collect();
    let (first, rest) = sets.split_first()?;
    Some(
        first
            .iter()
            .filter(|(key, _)| rest.iter().all(|set| set.contains_key(*key)))
            .map(|(key, ident)| (key.clone(), ident.clone()))
            .collect(),
    )
}

/// A row of a workflow file's phase table.
#[derive(Debug, Clone, Default)]
pub(crate) struct Row {
    pub(crate) phase: String,
    pub(crate) depends: String,
    pub(crate) roles: String,
    pub(crate) count: String,
    pub(crate) gate: String,
    /// 1-based line in the workflow file.
    pub(crate) line: usize,
}

/// A parsed workflow file.
#[derive(Debug, Default)]
pub(crate) struct Workflow {
    pub(crate) rows: Vec<Row>,
    /// `## Phase: <id>` sections by normalised id, the body stripped.
    pub(crate) sections: HashMap<String, String>,
    /// Whether the `Forked from <file> @ hex <version>` stamp is present.
    pub(crate) stamp: bool,
}

/// Python's `_cells`: the cells of a table line, stripped of white space and backticks.
fn cells(line: &str) -> Vec<String> {
    py_strip(line)
        .trim_matches('|')
        .split('|')
        .map(|cell| py_strip(py_strip(cell).trim_matches('`')).to_string())
        .collect()
}

static SECTION: LazyLock<Regex> = LazyLock::new(|| re(r"^##\s+Phase:\s*(.+?)\s*$"));
static STAMP: LazyLock<Regex> = LazyLock::new(|| re(r"Forked from\s+\S+\s+@\s+hex\s+\S+"));

/// Python's `_parse_workflow`: the phase table that opens the file, the
/// `## Phase: <id>` sections and the fork stamp.
#[must_use]
pub(crate) fn parse_workflow(text: &str) -> Workflow {
    let lines = splitlines(text);
    let mut rows: Vec<Row> = Vec::new();
    let mut cols: Option<HashMap<String, usize>> = None;
    for (i, line) in lines.iter().enumerate() {
        if !line.trim_start_matches(is_py_space).starts_with('|') {
            if !rows.is_empty() {
                break;
            }
            cols = None;
            continue;
        }
        let row_cells = cells(line);
        match &cols {
            None => {
                if row_cells
                    .first()
                    .is_some_and(|c| c.to_lowercase() == "phase")
                {
                    cols = Some(
                        row_cells
                            .iter()
                            .enumerate()
                            .map(|(n, c)| (c.to_lowercase(), n))
                            .collect(),
                    );
                }
            }
            Some(_) if line.chars().all(|c| is_py_space(c) || "|:-".contains(c)) => {}
            Some(cols) => {
                let cell = |name: &str| {
                    cols.get(name)
                        .and_then(|&n| row_cells.get(n))
                        .cloned()
                        .unwrap_or_default()
                };
                rows.push(Row {
                    phase: cell("phase"),
                    depends: cell("depends on"),
                    roles: cell("roles"),
                    count: cell("count"),
                    gate: cell("gate"),
                    line: i + 1,
                });
            }
        }
    }
    let mut bodies: HashMap<String, Vec<&str>> = HashMap::new();
    let mut current: Option<String> = None;
    for line in &lines {
        if let Some(id) = SECTION.captures(line).and_then(|c| c.get(1)) {
            let key = norm_id(id.as_str());
            bodies.insert(key.clone(), Vec::new());
            current = Some(key);
        } else if line.starts_with("## ") {
            current = None;
        } else if let Some(body) = current.as_ref().and_then(|key| bodies.get_mut(key)) {
            body.push(line);
        }
    }
    Workflow {
        rows,
        sections: bodies
            .into_iter()
            .map(|(key, body)| (key, py_strip(&body.join("\n")).to_string()))
            .collect(),
        stamp: STAMP.is_match(text),
    }
}

/// Python's `_list_cell`: the comma-separated entries of a cell, none for an empty or em-dash cell.
#[must_use]
pub(crate) fn list_cell(cell: &str) -> Vec<String> {
    if cell.is_empty() || cell == super::vocab::NONE_CELL {
        return Vec::new();
    }
    cell.split(',')
        .map(py_strip)
        .filter(|x| !x.is_empty())
        .map(|x| x.trim_matches('`').to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_index_and_model_example_come_from_the_shipped_files() {
        assert!(ROLES.contains("builder") && ROLES.contains("reviewer"));
        let standard = MODEL_EXAMPLE.get("standard");
        assert!(standard.is_some(), "the models.md example names `standard`");
    }

    #[test]
    fn phase_ids_read_the_tier_headings() {
        let ids = phase_ids("hex-plan", "low").unwrap_or_default();
        assert_ne!(ids.len(), 0);
        assert!(phase_ids("hex-plan", "nope").is_none());
        let required = required_phases("hex-plan").unwrap_or_default();
        assert!(required.keys().all(|k| *k == norm_id(k)));
    }

    #[test]
    fn norm_id_collapses_and_lowers() {
        assert_eq!(norm_id("  Stage   1\t"), "stage 1");
    }

    #[test]
    fn globs_are_judged_like_the_reader() {
        for (glob, problem) in [
            ("", Some("is empty")),
            ("/a", Some("is absolute")),
            ("./a", Some("starts with './'")),
            ("!a", Some("negates with '!'")),
            ("a/../b", Some("has a '..' segment")),
            ("a[", Some("has an unterminated character class")),
            ("{a", Some("has an unterminated alternation")),
            ("src/**/*.rs", None),
            ("a..b", None),
        ] {
            assert_eq!(glob_problem(glob), problem, "{glob:?}");
        }
    }

    #[test]
    fn a_workflow_table_parses_with_its_sections_and_stamp() {
        let text = "# W\n\nForked from tier-low.md @ hex 1.0\n\n| Phase | Depends on | Roles | Count | Gate |\n|---|---|---|---|---|\n| `Explore` | \u{2014} | explorer | 2 | done |\n| Build | Explore | builder,tester | 1 | ok |\n\nprose\n\n## Phase: Explore\n\nbody\n\n## Other\nx\n";
        let wf = parse_workflow(text);
        assert_eq!(wf.rows.len(), 2);
        assert_eq!(wf.rows.first().map(|r| r.phase.as_str()), Some("Explore"));
        assert_eq!(wf.rows.get(1).map(|r| r.line), Some(8));
        assert_eq!(wf.sections.get("explore").map(String::as_str), Some("body"));
        assert!(wf.stamp);
        assert_eq!(list_cell("builder, `tester`"), ["builder", "tester"]);
        assert_eq!(list_cell("\u{2014}").len(), 0);
    }
}
