//! `hex plan`: lint, transition and graph a plan.

use std::path::Path;

use clap::{Args as ClapArgs, Subcommand};
use serde_json::Value;

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::report::{Level, Report};
use crate::state::homes::homes;
use crate::state::md_files;
use crate::state::memory::find_memory;

pub(crate) mod external;
pub(crate) mod graph;
pub(crate) mod parse;
pub(crate) mod write;

use parse::{Parsed, resolve};

/// Arguments of `hex plan`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Check State, table columns, file sets and dependencies.
    #[command(infer_long_args = true)]
    Lint {
        /// Plan files; every plan in the plans home when none is named.
        plans: Vec<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Move a plan's State along a legal edge.
    #[command(infer_long_args = true)]
    Transition {
        /// The plan file.
        plan: String,
        /// The State to move to.
        state: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Commit the tracked plan file, hex.md and its lesson archive on the feature branch.
    #[command(infer_long_args = true)]
    Commit {
        /// The plan file; the plan the project names when omitted.
        plan: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// The pipeline graph as JSON for the driver.
    #[command(infer_long_args = true)]
    Args {
        /// The plan file.
        plan: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Lint { json, .. }
            | Cmd::Transition { json, .. }
            | Cmd::Commit { json, .. }
            | Cmd::Args { json, .. } => json,
        }
    }
}

/// Lints `paths`, or every plan of the plans home that has a pipeline table
/// or a State line when none is named (`plan.lint`).
#[must_use]
pub(crate) fn lint(root: &Path, paths: Option<&[String]>) -> Report {
    let mut report = Report::new("plan lint");
    let files = match paths {
        Some(named) => named.iter().map(|p| resolve(root, Path::new(p))).collect(),
        None => homes(find_memory(root).as_deref())
            .path(root, "plans")
            .filter(|home| home.is_dir())
            .map_or_else(Vec::new, |home| md_files(&home)),
    };
    let (mut plans, mut pipelines) = (0_usize, 0_usize);
    for file in files {
        if !file.is_file() {
            let shown = crate::py::rel(root, &file);
            report.add(
                Level::Error,
                "plan-state",
                &shown,
                None,
                "plan file not found",
            );
            continue;
        }
        let plan = Parsed::new(root, &file);
        if paths.is_none() && plan.table.is_none() && plan.status.line.is_none() {
            continue;
        }
        plans += 1;
        pipelines += plan.rows.len();
        for f in &plan.findings {
            report.add(f.level, f.check, &plan.rel, f.line, &f.message);
        }
        // Not in `Parsed`: a graph must still read when the other plan is gone.
        for (line, message) in external::lint(root, &file, &plan) {
            report.add(Level::Error, "plan-deps", &plan.rel, Some(line), &message);
        }
    }
    report.counts.insert("plans".to_owned(), Value::from(plans));
    report
        .counts
        .insert("pipelines".to_owned(), Value::from(pipelines));
    report
}

/// `ERROR check path:line: message` lines, then the `WARN` ones.
fn finding_lines(errors: &[Value], warnings: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for (label, items) in [("ERROR", errors), ("WARN", warnings)] {
        for f in items {
            let text = |key: &str| f.get(key).and_then(Value::as_str).unwrap_or("");
            let line = f
                .get("line")
                .and_then(Value::as_u64)
                .filter(|n| *n > 0)
                .map_or_else(String::new, |n| format!(":{n}"));
            out.push(format!(
                "{label} {} {}{line}: {}",
                text("check"),
                text("path"),
                text("message")
            ));
        }
    }
    out
}

fn run_lint(ctx: &Ctx, plans: &[String]) -> Outcome {
    let named = (!plans.is_empty()).then_some(plans);
    let result = lint(ctx.root(), named).result();
    let list = |key: &str| {
        result
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (errors, warnings) = (list("errors"), list("warnings"));
    let count = |key: &str| {
        result
            .get("counts")
            .and_then(|c| c.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let mut lines = finding_lines(&errors, &warnings);
    lines.push(format!(
        "plan lint: {} ({} plans, {} pipelines, {} errors, {} warnings)",
        if errors.is_empty() { "ok" } else { "FAILED" },
        count("plans"),
        count("pipelines"),
        errors.len(),
        warnings.len()
    ));
    Outcome::envelope(result, lines)
}

fn run_args(ctx: &Ctx, plan: &str) -> Outcome {
    match graph::args(ctx.root(), Path::new(plan)) {
        Err(invalid) => {
            let mut lines = finding_lines(&invalid.errors, &[]);
            lines.push("plan args: invalid graph".to_owned());
            Outcome::envelope(invalid.to_map(), lines)
        }
        Ok(g) => {
            let mut lines = vec![format!(
                "plan: {}  state: {}  federated: {}",
                g.plan,
                g.state.as_deref().unwrap_or("None"),
                if g.federated { "True" } else { "False" }
            )];
            for (i, w) in g.waves.iter().enumerate() {
                lines.push(format!("wave {}: {}", i + 1, w.join(" ")));
            }
            for pl in &g.pipelines {
                let after = if pl.depends_on.is_empty() {
                    "-".to_owned()
                } else {
                    pl.depends_on.join(",")
                };
                lines.push(format!(
                    "{} [{}] after {after}: {}",
                    pl.id,
                    pl.status,
                    pl.steps.join(" ")
                ));
            }
            let crit = if g.critical_path.is_empty() {
                "(none)".to_owned()
            } else {
                g.critical_path.join(" -> ")
            };
            lines.push(format!("critical path: {crit}"));
            let ready = if g.ready.is_empty() {
                "(none)".to_owned()
            } else {
                g.ready.join(" ")
            };
            lines.push(format!("ready: {ready}"));
            Outcome::envelope(g.to_map(), lines)
        }
    }
}

/// Runs `hex plan`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Lint { plans, .. } => run_lint(ctx, plans),
        Cmd::Args { plan, .. } => run_args(ctx, plan),
        Cmd::Transition { plan, state, .. } => run_transition(ctx, plan, state),
        Cmd::Commit { plan, .. } => run_commit(ctx, plan.as_deref()),
    }
}

fn run_transition(ctx: &Ctx, plan: &str, state: &str) -> Outcome {
    let res = write::transition(ctx.root(), Path::new(plan), state);
    let line = if let Some(error) = &res.error {
        format!("plan transition: refused: {error}")
    } else {
        let verb = if res.changed {
            format!("{} -> {}", res.from.as_deref().unwrap_or("None"), res.to)
        } else {
            format!("{} (no change)", res.to)
        };
        format!("plan transition: {}: {verb}", res.plan)
    };
    Outcome::envelope(res.to_map(), vec![line])
}

fn run_commit(ctx: &Ctx, plan: Option<&str>) -> Outcome {
    let res = write::commit(ctx.root(), plan);
    let text = |key: &str| {
        res.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    if res.get("ok") != Some(&Value::Bool(true)) {
        let line = format!("plan commit: refused: {}", text("error"));
        return Outcome::envelope(res, vec![line]);
    }
    let committed: Vec<&str> = res
        .get("committed")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect());
    let mut lines = vec![if committed.is_empty() {
        "plan commit: nothing to commit".to_owned()
    } else {
        format!(
            "plan commit: {} on {}",
            committed.join(", "),
            text("branch")
        )
    }];
    for skipped in res
        .get("skipped")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let field = |key: &str| skipped.get(key).and_then(Value::as_str).unwrap_or("");
        lines.push(format!("  skipped {}: {}", field("path"), field("reason")));
    }
    Outcome::envelope(res, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "# Plan: t\n\n## Status\n\n- State: executing\n\n\
| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|\n\
| P1 | C-001 | `a/` | 1 | — | | merged |\n\
| P1.1 | sub | `x` | 1 | — | | pending |\n\
| P2 | C-002 | `a/b.rs`, `c` | 3 | Q | boom | pending |\n\n";

    fn lint_text(text: &str) -> (Vec<(String, String)>, Vec<String>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("p.md");
        std::fs::write(&file, text).expect("write");
        let result = lint(dir.path(), Some(&["p.md".to_owned()])).result();
        let pick = |key: &str| -> Vec<(String, String)> {
            result[key]
                .as_array()
                .expect("array")
                .iter()
                .map(|f| {
                    (
                        f["check"].as_str().unwrap_or("").to_owned(),
                        f["message"].as_str().unwrap_or("").to_owned(),
                    )
                })
                .collect()
        };
        let warnings = pick("warnings").into_iter().map(|(c, _)| c).collect();
        (pick("errors"), warnings)
    }

    #[test]
    fn lint_reports_each_check_id() {
        let (errors, warnings) = lint_text(PLAN);
        let checks: Vec<&str> = errors.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(
            checks,
            [
                "plan-marks",
                "plan-disjoint",
                "plan-deps",
                "plan-critical-path"
            ]
        );
        assert!(errors[1].1.contains("a/ ~ a/b.rs"), "{errors:?}");
        assert!(errors[2].1.contains("unknown 'Q'"));
        assert_eq!(warnings, ["plan-wave"]);
    }

    /// Lint errors of a plan whose rows are `(id, files, depends on)`.
    fn row_errors(rows: &[(&str, &str, &str)]) -> Vec<(String, String)> {
        let rows: String = rows
            .iter()
            .map(|(id, files, deps)| format!("| {id} | C-001 | {files} | {deps} | pending |"))
            .collect::<Vec<_>>()
            .join("\n");
        lint_text(&format!(
            "- State: executing\n\n| Pipeline | Scope | Expected Files | Depends on | Status |\n|---|---|---|---|---|\n{rows}\n\n**Critical path:** P1\n"
        ))
        .0
    }

    #[test]
    fn rows_ordered_by_depends_on_may_share_files_and_parallel_ones_may_not() {
        // A gap row as `loop.md` appends it: it depends on the delivered pipelines.
        let gap = [
            ("P1", "`a.rs`", "—"),
            ("P2", "`b.rs`", "P1"),
            ("P3", "`a.rs`, `b.rs`", "P2"),
        ];
        assert_eq!(row_errors(&gap), [], "P3 waits on P1 through P2");
        let two_gaps = [
            ("P1", "`a.rs`", "—"),
            ("P2", "`a.rs`", "P1"),
            ("P3", "`a.rs`", "P1"),
        ];
        let errors = row_errors(&two_gaps);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0],
            (
                "plan-disjoint".to_owned(),
                "pipelines P2 and P3 overlap in repo .: a.rs".to_owned()
            )
        );
    }

    #[test]
    fn a_pipeline_step_under_the_contract_wave_is_an_error_and_a_bare_file_name_a_warning() {
        let plan = |wave_step: &str, files: &str| {
            format!(
                "- State: planning\n\n| Pipeline | Scope | Expected Files | Depends on | Status |\n|---|---|---|---|---|\n| P1 | C-001 | `a/` | — | pending |\n\n### Contract wave\n\n- [ ] **{wave_step}:** stubs\n  - Files: {files}\n\n### Pipeline steps\n\n- [ ] **Step P1.1:** x\n  - Files: `a/x.rs`\n"
            )
        };
        let (errors, warnings) = lint_text(&plan("Step P1.0", "`a/b.rs`,\n    `c.rs`"));
        assert_eq!(
            errors,
            [(
                "plan-wave".to_owned(),
                "step P1.0 is under the contract wave and in pipeline P1, so it would run twice: move it to the pipeline steps, or drop the row".to_owned()
            )]
        );
        assert_eq!(warnings.iter().filter(|w| *w == "plan-files").count(), 1);
        let (errors, warnings) = lint_text(&plan("Stubs", "`a/b.rs`"));
        assert_eq!(errors, []);
        assert!(!warnings.contains(&"plan-files".to_owned()), "{warnings:?}");
    }

    #[test]
    fn lint_flags_state_columns_and_status() {
        let text = "- State: nope\n\n| Pipeline | Depends on |\n|---|---|\n| P1 | — |\n";
        let (errors, warnings) = lint_text(text);
        let checks: Vec<&str> = errors.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(checks, ["plan-state", "plan-columns", "plan-columns"]);
        assert_eq!(warnings, ["plan-columns", "plan-columns", "plan-columns"]);
    }

    #[test]
    fn a_step_that_runs_before_a_step_above_it_is_a_warning() {
        let warned = |body: &str| -> Vec<String> {
            let text = format!(
                "- State: planning\n\n| Pipeline | Scope | Expected Files | Depends on | Status |\n|---|---|---|---|---|\n| P1 | C-001 | `a/` | — | pending |\n| P2 | C-002 | `b/` | — | pending |\n\n- [ ] **Step P2.1:** w\n- [ ] **Step P1.1:** x\n- [ ] **Step P1.2:** y\n- [ ] **Step P1.3:** {body}\n- [ ] **Step P1.4:** z\n\nRuns before P1.1.\n\n**Critical path:** P1\n"
            );
            let dir = tempfile::tempdir().expect("tempdir");
            std::fs::write(dir.path().join("p.md"), text).expect("write");
            let result = lint(dir.path(), Some(&["p.md".to_owned()])).result();
            assert_eq!(result["ok"], true, "{result:?}");
            result["warnings"]
                .as_array()
                .expect("array")
                .iter()
                .filter(|f| f["check"] == "plan-order")
                .map(|f| {
                    assert_eq!(f["line"], 11);
                    f["message"].as_str().unwrap_or("").to_owned()
                })
                .collect()
        };
        assert_eq!(
            warned("runs before P1.2."),
            ["step P1.3 says it runs before P1.2, which stands above it: move the step"]
        );
        assert_eq!(warned("runs before step P1.2").len(), 1);
        assert_eq!(warned("runs before steps P1.1 and P1.2").len(), 2);
        // Wrapped over two lines, and a list.
        assert_eq!(warned("runs before\n  `P1.2`").len(), 1);
        assert_eq!(
            warned("x\n  - Runs after P2.1 and before\n    P1.1 and P1.2,").len(),
            2
        );
        assert_eq!(warned("runs before P1.1, P1.2, and P1.4").len(), 2);
        for silent in [
            "runs before P2.1",
            "runs before P9.9 and P1.3",
            "runs before P1.4",
            "runs before T8",
            "after P1.2, not before P1.4, P1.1 wrote it",
            "x\n  ```\n  before P1.2\n  ```",
        ] {
            assert_eq!(warned(silent), Vec::<String>::new(), "{silent}");
        }
    }

    #[test]
    fn lint_of_a_missing_file_and_text_lines() {
        let dir = tempfile::tempdir().expect("tempdir");
        let result = lint(dir.path(), Some(&["gone.md".to_owned()])).result();
        assert_eq!(result["errors"][0]["message"], "plan file not found");
        let lines = finding_lines(
            &[serde_json::json!({"check": "c", "path": "p", "line": 3, "message": "m"})],
            &[],
        );
        assert_eq!(lines, ["ERROR c p:3: m"]);
    }
}
