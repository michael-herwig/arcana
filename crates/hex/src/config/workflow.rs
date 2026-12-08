//! The seven workflow-file checks of the config contract, run on
//! every `workflows.*` file: the errors `config check` reports, and the
//! verdict `config resolve` uses to accept a fork.

use std::collections::HashMap;
use std::str::Utf8Error;
use std::sync::LazyLock;

use regex::Regex;

use super::ctx::Resolver;
use super::int::Int;
use super::md::{Row, Workflow, list_cell, norm_id, parse_workflow, required_phases};
use super::vocab::{NONE_CELL, forbidden_phases};
use crate::py::{re, universal_newlines};

/// One finding of a workflow check, in the shape `config check` reports.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) check: String,
    pub(crate) path: String,
    pub(crate) line: Option<usize>,
    /// Set on a finding that names a config key.
    pub(crate) key: Option<String>,
    pub(crate) message: String,
}

const WHO: &str = r"(?:the\s+)?(?:user|owner|human|operator)";

static GATE_ASKS: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)\?|\bask(?:s)?\s+(?:for\s+)?(?:{WHO}|approval|confirmation|sign-?off)\b|\b(?:user|owner|human|operator)\s+(?:(?:must|should|to)\s+)?(?:approve|confirm|decide|sign\s+off)s?\b|\bawait(?:s|ing)?\s+{WHO}\b|\bconfirm\s+with\s+{WHO}\b|\b(?:approval|sign-?off)\b"
    ))
});
static WHOLE_COUNT: LazyLock<Regex> = LazyLock::new(|| re(r"^\d+$"));
static RANGE_COUNT: LazyLock<Regex> =
    LazyLock::new(|| re("^(\\d+)\\s*[-\u{2013}\u{2014}]\\s*\\d+$"));

/// Python's text of a `UnicodeDecodeError` for a UTF-8 decode that failed.
fn decode_message(bytes: &[u8], error: &Utf8Error) -> String {
    let start = error.valid_up_to();
    let (end, reason) = match error.error_len() {
        None => (bytes.len(), "unexpected end of data"),
        Some(n) => {
            let lead = bytes.get(start).copied().unwrap_or(0);
            let reason = if (0xC2..=0xF4).contains(&lead) {
                "invalid continuation byte"
            } else {
                "invalid start byte"
            };
            (start + n, reason)
        }
    };
    let what = if end == start + 1 {
        format!(
            "byte 0x{:02x} in position {start}",
            bytes.get(start).copied().unwrap_or(0)
        )
    } else {
        format!("bytes in position {start}-{}", end - 1)
    };
    format!("'utf-8' codec can't decode {what}: {reason}")
}

/// Python's `strerror` of an `OSError`: the message without Rust's ` (os error N)` suffix.
fn strerror(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error ") {
        Some(at) => text.get(..at).unwrap_or(&text).to_string(),
        None => text,
    }
}

fn read(ctx: &Resolver, rel: &str) -> Result<String, String> {
    let bytes = std::fs::read(ctx.root.join(rel)).map_err(|e| strerror(&e))?;
    String::from_utf8(bytes)
        .map(|text| universal_newlines(&text))
        .map_err(|e| decode_message(e.as_bytes(), &e.utf8_error()))
}

struct Sink<'a> {
    rel: &'a str,
    errors: &'a mut Vec<Item>,
    warnings: &'a mut Vec<Item>,
}

impl Sink<'_> {
    fn item(bag: &mut Vec<Item>, rel: &str, n: usize, line: Option<usize>, message: String) {
        bag.push(Item {
            check: format!("workflow-{n}"),
            path: rel.to_string(),
            line,
            key: None,
            message,
        });
    }

    fn error(&mut self, n: usize, line: Option<usize>, message: String) {
        Self::item(self.errors, self.rel, n, line, message);
    }

    fn warning(&mut self, n: usize, line: Option<usize>, message: String) {
        Self::item(self.warnings, self.rel, n, line, message);
    }
}

/// Depth-first walk of the declared `Depends on` edges, one report per back edge.
struct Cycles<'a> {
    rows: &'a HashMap<String, &'a Row>,
    state: HashMap<String, u8>,
    stack: Vec<String>,
    found: Vec<(Option<usize>, String)>,
}

impl Cycles<'_> {
    fn visit(&mut self, key: &str) {
        self.state.insert(key.to_string(), 1);
        self.stack.push(key.to_string());
        let Some(row) = self.rows.get(key).copied() else {
            return;
        };
        for dep in list_cell(&row.depends) {
            let dk = norm_id(&dep);
            if !self.rows.contains_key(&dk) {
                continue;
            }
            match self.state.get(&dk) {
                Some(1) => {
                    let from = self.stack.iter().position(|s| *s == dk).unwrap_or(0);
                    let names: Vec<&str> = self
                        .stack
                        .iter()
                        .skip(from)
                        .chain(std::iter::once(&dk))
                        .filter_map(|c| self.rows.get(c.as_str()).map(|r| r.phase.as_str()))
                        .collect();
                    self.found.push((
                        Some(row.line),
                        format!(
                            "Error: dependency cycle {} (each phase depends on the next). Fix: remove one edge.",
                            names.join(" -> ")
                        ),
                    ));
                }
                None => self.visit(&dk),
                Some(_) => {}
            }
        }
        self.stack.pop();
        self.state.insert(key.to_string(), 2);
    }
}

/// Phase ids, their dependencies, cycles, roles and counts (checks 1 to 5).
fn table(
    ctx: &Resolver,
    wf: &Workflow,
    sink: &mut Sink<'_>,
) -> (Vec<String>, HashMap<String, usize>) {
    let mut first: HashMap<String, usize> = HashMap::new();
    let mut order = Vec::new();
    for (at, row) in wf.rows.iter().enumerate() {
        let key = norm_id(&row.phase);
        if let Some(&prev) = first.get(&key) {
            let line = wf.rows.get(prev).map_or(0, |r| r.line);
            sink.error(
                1,
                Some(row.line),
                format!(
                    "Error: duplicate Phase id '{}' (first at line {line}). Fix: keep one row per phase.",
                    row.phase
                ),
            );
        } else {
            first.insert(key.clone(), at);
            order.push(key);
        }
    }
    for row in &wf.rows {
        for dep in list_cell(&row.depends) {
            if !first.contains_key(&norm_id(&dep)) {
                sink.error(
                    2,
                    Some(row.line),
                    format!(
                        "Error: phase '{}' depends on unknown phase '{dep}'. Fix: name a declared Phase id.",
                        row.phase
                    ),
                );
            }
        }
    }
    let firsts: HashMap<String, &Row> = first
        .iter()
        .filter_map(|(k, &at)| wf.rows.get(at).map(|r| (k.clone(), r)))
        .collect();
    let mut cycles = Cycles {
        rows: &firsts,
        state: HashMap::new(),
        stack: Vec::new(),
        found: Vec::new(),
    };
    for key in &order {
        if !cycles.state.contains_key(key) {
            cycles.visit(key);
        }
    }
    for (line, message) in cycles.found {
        sink.error(3, line, message);
    }
    for row in &wf.rows {
        for role in list_cell(&row.roles) {
            if !ctx.role_ok(&role) {
                let base = role.split(':').next().unwrap_or_default();
                sink.error(
                    4,
                    Some(row.line),
                    format!(
                        "Error: role '{role}' in phase '{}' is not in workers.md's role index and has no .agents/workers/{base}.md. Fix: use a known role or add the persona file.",
                        row.phase
                    ),
                );
            }
        }
    }
    (order, first)
}

fn counts(wf: &Workflow, sink: &mut Sink<'_>) {
    for row in &wf.rows {
        let c = row.count.as_str();
        if c == NONE_CELL {
            if !list_cell(&row.roles).is_empty() {
                sink.error(
                    5,
                    Some(row.line),
                    format!(
                        "Error: phase '{}' has Count '\u{2014}' but Roles are set. Fix: set Roles to '\u{2014}' or write an integer Count.",
                        row.phase
                    ),
                );
            }
        } else if WHOLE_COUNT.is_match(c) && Int::parse(c).is_some_and(|n| n.cmp_i64(1).is_ge()) {
            // a whole count of one or more
        } else if let Some(low) = RANGE_COUNT
            .captures(c)
            .and_then(|caps| caps.get(1))
            .and_then(|low| Int::parse(low.as_str()))
        {
            sink.warning(
                5,
                Some(row.line),
                format!(
                    "Error: Count '{c}' in phase {} is a range, not a count. Fix: write one integer; {low} was used.",
                    row.phase
                ),
            );
        } else {
            sink.error(
                5,
                Some(row.line),
                format!(
                    "Error: Count '{c}' in phase {} is not an integer >= 1 or '\u{2014}'. Fix: write one integer (delete the row instead of 0).",
                    row.phase
                ),
            );
        }
    }
}

/// Required and forbidden phases, the stamp and the gates (checks 6 and 7).
fn contract(skill: &str, wf: &Workflow, first: &HashMap<String, usize>, sink: &mut Sink<'_>) {
    let row_of = |key: &str| first.get(key).and_then(|&at| wf.rows.get(at));
    if let Some(required) = required_phases(skill) {
        for (key, ident) in &required {
            let Some(row) = row_of(key) else {
                sink.error(
                    6,
                    None,
                    format!(
                        "Error: required phase '{ident}' has no row. Fix: restore it (it is in every shipped {skill} tier file)."
                    ),
                );
                continue;
            };
            if wf.sections.get(key).is_none_or(String::is_empty) {
                sink.error(
                    6,
                    Some(row.line),
                    format!(
                        "Error: required phase '{ident}' has no non-empty '## Phase: {ident}' section. Fix: write the section."
                    ),
                );
            } else if (key == "stage 1" || key == "review")
                && !list_cell(&row.roles)
                    .iter()
                    .any(|r| r.split(':').next() == Some("reviewer"))
            {
                sink.error(
                    6,
                    Some(row.line),
                    format!(
                        "Error: phase '{ident}' needs at least one reviewer role. Fix: add reviewer."
                    ),
                );
            }
        }
    }
    for key in forbidden_phases(skill) {
        if let Some(row) = row_of(key) {
            sink.error(
                6,
                Some(row.line),
                format!(
                    "Error: phase '{}' is forbidden in a {skill} fork. Fix: delete it.",
                    row.phase
                ),
            );
        }
    }
    if !wf.stamp {
        sink.error(
            6,
            None,
            "Error: the stamp 'Forked from <file> @ hex <version>' is missing. Fix: add it under the title."
                .to_string(),
        );
    }
    for row in &wf.rows {
        if GATE_ASKS.is_match(&row.gate) {
            sink.error(
                7,
                Some(row.line),
                format!(
                    "Error: the Gate of phase '{}' asks the user. Fix: state a machine-checkable condition; the meta-plan gate is the only approval point.",
                    row.phase
                ),
            );
        }
    }
}

/// Python's `_check_workflow`: the findings of one `workflows.<skill>.<tier>` file; `None` when it cannot be read.
pub(super) fn check_workflow(
    ctx: &Resolver,
    (skill, tier): (&str, &str),
    rel: &str,
    errors: &mut Vec<Item>,
    warnings: &mut Vec<Item>,
) -> Option<Workflow> {
    let text = match read(ctx, rel) {
        Ok(text) => text,
        Err(why) => {
            errors.push(Item {
                check: "config-value".to_string(),
                path: rel.to_string(),
                line: None,
                key: Some(format!("workflows.{skill}.{tier}")),
                message: format!(
                    "Error: workflow file {rel} is unreadable ({why}). Fix: point workflows.{skill}.{tier} at a readable UTF-8 file."
                ),
            });
            return None;
        }
    };
    let wf = parse_workflow(&text);
    let mut sink = Sink {
        rel,
        errors,
        warnings,
    };
    let (_, first) = table(ctx, &wf, &mut sink);
    counts(&wf, &mut sink);
    contract(skill, &wf, &first, &mut sink);
    Some(wf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_errors_read_like_python() {
        for (bytes, want) in [
            (
                &b"ab\xff"[..],
                "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte",
            ),
            (
                &b"\xe2\x82"[..],
                "'utf-8' codec can't decode bytes in position 0-1: unexpected end of data",
            ),
            (
                &b"\xe2\x82A"[..],
                "'utf-8' codec can't decode bytes in position 0-1: invalid continuation byte",
            ),
            (
                &b"a\xc3"[..],
                "'utf-8' codec can't decode byte 0xc3 in position 1: unexpected end of data",
            ),
        ] {
            let err = std::str::from_utf8(bytes).expect_err("invalid");
            assert_eq!(decode_message(bytes, &err), want);
        }
    }

    #[test]
    fn gate_cells_that_ask_the_user_are_found() {
        for gate in [
            "ok?",
            "ask the user",
            "user must approve",
            "awaits the owner",
            "needs approval",
            "Sign-off",
        ] {
            assert!(GATE_ASKS.is_match(gate), "{gate}");
        }
        for gate in ["tests pass", "exit code 0"] {
            assert!(!GATE_ASKS.is_match(gate), "{gate}");
        }
    }
}
