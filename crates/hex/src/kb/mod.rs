//! `hex kb`: record checks.

use std::path::Path;

use clap::{Args as ClapArgs, Subcommand};
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::py::today;
use crate::report::Report;
use crate::state::homes::homes;
use crate::state::memory::MEMORY;

mod budgets;
mod records;
mod text;
mod tracks;

use text::Res;

/// Arguments of `hex kb`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Check ADRs, plans, research and budgets.
    #[command(infer_long_args = true)]
    Lint {
        /// Report instruction budgets as errors.
        #[arg(long)]
        strict_budgets: bool,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Print or check the research index rows.
    #[command(infer_long_args = true)]
    Index {
        /// Compare the INDEX.md rows to the file headers.
        #[arg(long)]
        check: bool,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Lint { json, .. } | Cmd::Index { json, .. } => json,
        }
    }
}

/// One finding as a text line: `LEVEL check where: message`.
fn format_finding(level: &str, item: &Value, always_colon: bool) -> String {
    let get = |k: &str| item.get(k).and_then(Value::as_str).unwrap_or_default();
    let line = item.get("line").and_then(Value::as_u64).filter(|n| *n > 0);
    let at = match (line, always_colon) {
        (Some(n), _) => format!(":{n}"),
        (None, true) => ":".to_owned(),
        (None, false) => String::new(),
    };
    format!(
        "{level} {} {}{at}: {}",
        get("check"),
        get("path"),
        get("message")
    )
}

fn format_lint(result: &Map<String, Value>) -> Vec<String> {
    let list = |key: &str| {
        result
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (errors, warnings) = (list("errors"), list("warnings"));
    let mut out: Vec<String> = errors
        .iter()
        .map(|f| format_finding("ERROR", f, false))
        .chain(warnings.iter().map(|f| format_finding("WARN", f, false)))
        .collect();
    out.push(format!(
        "kb lint: {} errors, {} warnings",
        errors.len(),
        warnings.len()
    ));
    out
}

/// The three record homes: ADRs, plans, research.
fn record_homes(root: &Path) -> [std::path::PathBuf; 3] {
    let memory = root.join(MEMORY);
    let all = homes(memory.is_file().then_some(memory.as_path()));
    ["adrs", "plans", "research"].map(|n| all.path(root, n).unwrap_or_default())
}

fn lint(root: &Path, strict: bool) -> Res<Outcome> {
    let [adrs, plans, research] = record_homes(root);
    let mut rep = Report::new("kb lint");
    records::check_adrs(root, &adrs, &mut rep)?;
    records::check_plans(root, &plans, &mut rep)?;
    records::check_research(root, &research, &mut rep, today())?;
    budgets::check_budgets(root, &mut rep, strict)?;
    tracks::check_tracks(root, &mut rep);
    let result = rep.result();
    let lines = format_lint(&result);
    Ok(Outcome::envelope(result, lines))
}

/// Runs `hex kb`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let root = ctx.root();
    let done = match &args.cmd {
        Cmd::Lint { strict_budgets, .. } => lint(root, *strict_budgets),
        Cmd::Index { check, .. } => {
            let [_, _, research] = record_homes(root);
            records::index(root, &research, *check)
                .map(|(result, lines)| Outcome::envelope(result, lines))
        }
    };
    done.unwrap_or_else(|stderr| Outcome::Refused { stderr, code: 1 })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn lint_text_ends_with_the_summary_line() {
        let mut result = Map::new();
        result.insert(
            "errors".to_owned(),
            json!([{"check": "c", "path": "p.md", "line": 3, "message": "m"}]),
        );
        result.insert(
            "warnings".to_owned(),
            json!([{"check": "w", "path": "q.md", "line": null, "message": "n"}]),
        );
        assert_eq!(
            format_lint(&result),
            [
                "ERROR c p.md:3: m",
                "WARN w q.md: n",
                "kb lint: 1 errors, 1 warnings"
            ]
        );
    }
}
