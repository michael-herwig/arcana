//! `hex brief` and `hex next`: a step's brief and what is ready now; also the
//! announce block of `hex config resolve --announce`.

use clap::Args as ClapArgs;

use crate::cli::Ctx;
use crate::envelope::Outcome;

mod announce;
mod decided;
mod next;
pub(crate) mod scan;
pub(crate) mod step;
mod text;

/// Arguments of `hex brief`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub(crate) struct Args {
    /// The plan file.
    plan: String,
    /// The step id.
    step: String,
    /// Print the brief of a committed step too: the attempt that committed it failed.
    #[arg(long)]
    retry: bool,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    json: bool,
}

impl Args {
    /// True when `--json` was given.
    pub(crate) fn json(&self) -> bool {
        self.json
    }
}

/// Arguments of `hex next`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub(crate) struct NextArgs {
    /// The plan file.
    plan: String,
    /// Print the hex-drive args object instead.
    #[arg(long)]
    driver: bool,
    /// The most workers this caller may use.
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    share: Option<u64>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    json: bool,
}

impl NextArgs {
    /// True when `--json` was given.
    pub(crate) fn json(&self) -> bool {
        self.json
    }
}

/// Runs `hex brief`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let res = step::brief(ctx, &args.plan, &args.step, args.retry);
    let text = res.get("text").and_then(|t| t.as_str()).unwrap_or("");
    let lines = crate::py::splitlines(text)
        .into_iter()
        .map(str::to_owned)
        .collect();
    Outcome::envelope(res, lines)
}

/// Runs `hex next`.
pub(crate) fn run_next(ctx: &Ctx, args: &NextArgs) -> Outcome {
    let root = ctx.root();
    if args.driver {
        let res = next::driver_args(root, &args.plan, args.share);
        let ok = res.get("ok") == Some(&serde_json::Value::Bool(true));
        let lines = if ok {
            vec![next::dumps(&serde_json::Value::Object(res.clone()))]
        } else {
            refusal_lines(&res)
                .unwrap_or_else(|| vec!["next: the plan graph does not read".to_owned()])
        };
        return Outcome::envelope(res, lines);
    }
    let mut res = next::next_batch(root, &args.plan, args.share);
    if res.get("ok") == Some(&serde_json::Value::Bool(true)) {
        if let Some(console) = crate::status::console_key(root) {
            res.insert("console".to_owned(), console);
        }
        let lines = next::next_lines(&res);
        return Outcome::envelope(res, lines);
    }
    let lines = refusal_lines(&res).unwrap_or_else(|| {
        let why = res
            .get("errors")
            .and_then(|e| e.as_array())
            .map_or_default(|e| crate::worktree::graph::messages(e));
        vec![format!("next: the plan graph does not read: {why}")]
    });
    Outcome::envelope(res, lines)
}

/// The `Error:` and `Fix:` lines of a failure that carries both keys (an unreadable queue).
fn refusal_lines(res: &serde_json::Map<String, serde_json::Value>) -> Option<Vec<String>> {
    let text = |key: &str| res.get(key).and_then(|v| v.as_str());
    Some(vec![
        format!("Error: {}", text("error")?),
        format!("Fix: {}", text("fix")?),
    ])
}

/// Runs `hex config resolve --announce [--plan PLAN]`.
pub(crate) fn announce_cli(ctx: &Ctx, plan: Option<&str>, _json: bool) -> Outcome {
    announce::announce(ctx.root(), plan)
}
