//! `hex doctor`: sandbox, git version, forge login, permissions, ignore rules, pointers, driver, guard.

mod checks;
pub(crate) mod fix;
mod gate;
mod ocx;
pub(crate) mod settings;

use std::path::Path;

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

pub(crate) use settings::{allow_rule, guard_probe, installed_skill_file, settings_files};

use crate::cli::Ctx;
use crate::config::resolve;
use crate::envelope::Outcome;

/// Arguments of `hex doctor`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub(crate) struct Args {
    /// Write the project allow rule and the driver copy.
    #[arg(long)]
    fix: bool,
    /// Print one JSON object instead of text lines.
    #[arg(long, overrides_with = "json")]
    json: bool,
}

impl Args {
    /// True when `--json` was given.
    pub(crate) fn json(&self) -> bool {
        self.json
    }
}

/// Runs the checks (after the fix, so they show the new state) and builds the result.
fn doctor(root: &Path, fix: bool) -> (bool, Map<String, Value>, Vec<String>) {
    let fixed = fix.then(|| fix::fix(root));
    let files = settings_files(root);
    let guard = guard_probe(&files);
    let resolved = resolve(root).to_json();
    let (unattended, missing) = checks::unattended(&files);
    let mut all = vec![
        checks::sandbox(&files),
        checks::git_version(),
        checks::forge_merge(root),
        checks::allow_rule_check(&files),
        unattended,
        checks::ignore_local(root),
        checks::ignore_versioned(root),
        checks::pointers_check(root),
        checks::driver(root),
        checks::rewrite_hook(&files),
        checks::guard(&guard),
        checks::finder(root, &resolved),
        checks::adversary(root, &resolved),
    ];
    all.extend(checks::console_hooks(root));
    // The ocx rows are never `fail`, so they leave `ok` and the exit alone.
    all.extend(ocx::rows(root, &files));
    // The gate rows are never `fail`, so they leave `ok` alone.
    let gate_rows = gate::rows(root, &files);
    let refused = fixed.as_ref().and_then(|f| f.refused.clone());
    let ok = !all.iter().any(|c| c.status == "fail") && refused.is_none();
    let mut lines: Vec<String> = all.iter().map(checks::Check::line).collect();
    lines.extend(gate_rows.iter().map(gate::Row::line));
    if let Some(f) = &fixed {
        lines.extend(f.written.iter().map(|p| format!("doctor --fix: wrote {p}")));
        lines.extend(
            f.unchanged
                .iter()
                .map(|p| format!("doctor --fix: unchanged {p}")),
        );
        if let Some(reason) = &refused {
            lines.push(format!("doctor --fix: refused, nothing written: {reason}"));
        } else if f.written.is_empty() {
            lines.push("doctor --fix: nothing to write".to_owned());
        }
    }
    let settings = root.join(".claude").join("settings.local.json");
    let mut result = Map::new();
    result.insert("ok".into(), json!(ok));
    result.insert("command".into(), json!("doctor"));
    result.insert(
        "checks".into(),
        all.iter()
            .map(checks::Check::to_json)
            .chain(gate_rows.iter().map(gate::Row::to_json))
            .collect(),
    );
    result.insert(
        "would_write".into(),
        json!({"allow_rule": allow_rule(), "files": [settings.display().to_string()]}),
    );
    result.insert("missing_permissions".into(), json!(missing));
    result.insert(
        "fix".into(),
        fixed.map_or(
            Value::Null,
            |f| json!({"written": f.written, "unchanged": f.unchanged, "refused": f.refused}),
        ),
    );
    result.insert(
        "guard".into(),
        json!({"state": if guard.armed { "armed" } else { "unknown" }, "scope": guard.scope, "detail": guard.detail}),
    );
    (ok, result, lines)
}

/// Runs `hex doctor`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let (ok, result, lines) = doctor(ctx.root(), args.fix);
    Outcome::envelope_with(result, lines, u8::from(!ok))
}
