//! `hex queue classify`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::class::{self, Classification, Scope};
use crate::queue::types::Class;
use crate::rundir;

/// Arguments of `hex queue classify`: exactly one of the three scopes.
#[derive(Debug, ClapArgs)]
#[command(
    infer_long_args = true,
    group(
        clap::ArgGroup::new("scope")
            .required(true)
            .multiple(false)
            .args(["paths", "range", "command"])
    )
)]
pub struct Args {
    /// Repository-relative paths to classify.
    #[arg(long, num_args = 1.., value_name = "PATH")]
    pub paths: Vec<String>,
    /// A commit range `a..b`; its diff is classified.
    #[arg(long, value_name = "RANGE")]
    pub range: Option<String>,
    /// A command line to classify.
    #[arg(long, value_name = "COMMAND")]
    pub command: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// Classifies the scope `args` names. Exits 0 whatever the outcome: a scope
/// that cannot be judged is `one_way` with the rule `uncertain`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let scope = match (&args.range, &args.command) {
        (Some(range), _) => Scope::Range(range),
        (None, Some(command)) => Scope::Command(command),
        (None, None) => Scope::Paths(&args.paths),
    };
    let found = match rundir::common_dir(ctx.root()) {
        Ok(common_dir) => class::classify(ctx.root(), &common_dir, scope),
        Err(error) => class::uncertain(error.to_string()),
    };
    outcome(&found)
}

fn outcome(found: &Classification) -> Outcome {
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("queue classify"));
    // `Classification` has string keys and plain fields, so this never fails and is always an object.
    if let Ok(Value::Object(fields)) = serde_json::to_value(found) {
        result.extend(fields);
    }
    let mut lines = vec![format!("class: {}", class_name(found))];
    lines.extend(
        found
            .reasons
            .iter()
            .map(|reason| format!("  {}: {}", reason.rule, reason.matched)),
    );
    if !found.preauthorised.is_empty() {
        lines.push(format!(
            "pre-authorised: {}",
            found.preauthorised.join(", ")
        ));
    }
    Outcome::envelope(result, lines)
}

fn class_name(found: &Classification) -> &'static str {
    match found.class {
        Class::TwoWay => "two_way",
        Class::OneWay => "one_way",
    }
}
