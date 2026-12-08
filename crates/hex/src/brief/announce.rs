//! The announce block of `hex config resolve --announce [--plan PLAN]` (`brief.announce`).

use std::fmt::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::next::{driver_args, dumps, next_batch};
use super::scan::chain_class;
use crate::agents;
use crate::config::resolve;
use crate::config::resolved::Resolved;
use crate::embedded;
use crate::envelope::Outcome;
use crate::invocation;
use crate::worktree::graph::{Graph, graph, messages};
use crate::worktree::names::{FeatureSource, WAVE};

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// Python's `os.path.expanduser("~")` for a set `HOME`.
fn home() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let trimmed = home.trim_end_matches('/');
    Some(PathBuf::from(if trimmed.is_empty() {
        "/"
    } else {
        trimmed
    }))
}

/// The driver script the binary carries, and which installed copies equal it (`brief.driver_status`).
fn driver_status(root: &Path) -> Map<String, Value> {
    let src = embedded::get(embedded::DRIVE_JS).map(|t| sha256_hex(t.as_bytes()));
    let installed: Vec<Value> = [Some(root.to_path_buf()), home()]
        .into_iter()
        .flatten()
        .map(|base| base.join(".claude").join("workflows").join("hex-drive.js"))
        .filter(|p| p.is_file())
        .map(|p| {
            let current = src.is_some()
                && std::fs::read(&p).ok().map(|b| sha256_hex(&b)).as_ref() == src.as_ref();
            json!({"path": p.to_string_lossy(), "current": current})
        })
        .collect();
    let current = installed
        .iter()
        .any(|i| i.get("current") == Some(&Value::Bool(true)));
    let mut out = Map::new();
    out.insert("source".into(), embedded::DRIVE_JS.into());
    out.insert("sha256".into(), json!(src));
    out.insert("installed".into(), Value::Array(installed));
    out.insert("current".into(), current.into());
    out
}

fn agents_line(root: &Path) -> String {
    let st = agents::status(root);
    if st.current != 0 {
        format!(
            "hex-native definitions current for {} of {} roles (hex agents)",
            st.current,
            agents::ROLES.len()
        )
    } else if st.installed != 0 {
        format!(
            "{} installed, none current; briefs carry the role text",
            st.installed
        )
    } else {
        "none installed; briefs carry the role text".to_owned()
    }
}

const fn feature_source(source: FeatureSource) -> &'static str {
    match source {
        FeatureSource::Recorded => "recorded in the plan",
        FeatureSource::Checkout => "the checked-out branch; recorded at the first worktree add",
        FeatureSource::New => "created from HEAD and recorded at the first worktree add",
    }
}

fn texts(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map_or_default(|a| {
        a.iter()
            .filter_map(|x| x.as_str().map(str::to_owned))
            .collect()
    })
}

/// The config, values and classes lines.
fn header(resolved: &Resolved, cfg: &Map<String, Value>) -> Vec<String> {
    let mut lines = vec![
        "hex-execute announce".to_owned(),
        format!(
            "Config:   {} · block {}",
            resolved
                .memory
                .as_deref()
                .unwrap_or("no hex.md (shipped defaults; /hex-init can create one)"),
            resolved.block
        ),
    ];
    let mut values: Vec<(&String, &Value)> = cfg
        .get("values")
        .and_then(Value::as_object)
        .map_or_default(|m| m.iter().collect());
    values.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let changed: Vec<String> = values
        .into_iter()
        .filter(|(_, v)| v.get("source").and_then(Value::as_str) != Some("default"))
        .map(|(k, v)| {
            let line = v
                .get("line")
                .and_then(Value::as_u64)
                .filter(|&l| l != 0)
                .map_or(String::new(), |l| format!(" line {l}"));
            format!(
                "{k}={} ({}{line})",
                dumps(v.get("value").unwrap_or(&Value::Null)),
                v.get("source").and_then(Value::as_str).unwrap_or("")
            )
        })
        .collect();
    lines.push(format!(
        "Values:   {}",
        if changed.is_empty() {
            "all shipped defaults".to_owned()
        } else {
            changed.join("; ")
        }
    ));
    let classes: Vec<String> = resolved
        .classes()
        .into_iter()
        .map(|c| {
            format!(
                "{} {} @{} ({})",
                c.name,
                c.model
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| "session model".to_owned()),
                c.effort,
                c.source
            )
        })
        .collect();
    lines.push(format!("Classes:  {}", classes.join(" · ")));
    lines
}

fn steps_on(hard: &[&str]) -> String {
    let mut out = "standard".to_owned();
    if !hard.is_empty() {
        let _ = write!(
            out,
            "; standard-high for {} (plan mark hard)",
            hard.join(", ")
        );
    }
    out
}

fn runtime(drv: &Map<String, Value>) -> String {
    let current = drv
        .get("installed")
        .and_then(Value::as_array)
        .and_then(|i| {
            i.iter()
                .find(|x| x.get("current") == Some(&Value::Bool(true)))
        })
        .and_then(|x| x.get("path").and_then(Value::as_str));
    current.map_or_else(
        || format!("degraded: no current hex-drive copy (hex doctor --fix installs it); follow {} next with the Agent tool", invocation::prefix()),
        |p| format!("native: hex-drive current at {p}"),
    )
}

/// The plan lines and result keys of a plan that reads.
fn plan_section(
    root: &Path,
    plan: &str,
    g: &Graph,
    lines: &mut Vec<String>,
    res: &mut Map<String, Value>,
) {
    let args = driver_args(root, plan, None);
    let nxt = next_batch(root, plan, None);
    let real: Vec<&str> = g
        .chains
        .iter()
        .filter(|c| c.id != WAVE)
        .map(|c| c.id.as_str())
        .collect();
    let wave = g.chains.iter().any(|c| c.id == WAVE);
    let hard: Vec<&str> = g
        .chains
        .iter()
        .filter(|c| chain_class(c) == "standard-high")
        .map(|c| c.id.as_str())
        .collect();
    let drv = driver_status(root);
    let width = args.get("width").cloned().unwrap_or(Value::Null);
    let width_text = width
        .as_i64()
        .map_or_else(|| "0".to_owned(), |w| w.to_string());
    let bound = texts(args.get("bound_by"));
    let critical = if g.critical_path.is_empty() {
        "-".to_owned()
    } else {
        g.critical_path.join(" -> ")
    };
    let batch: Vec<&str> = nxt
        .get("batch")
        .and_then(Value::as_array)
        .map_or_default(|b| {
            b.iter()
                .filter_map(|x| x.get("id").and_then(Value::as_str))
                .collect()
        });
    let next_text = if batch.is_empty() {
        nxt.get("state")
            .and_then(Value::as_str)
            .unwrap_or("None")
            .to_owned()
    } else {
        batch.join(", ")
    };
    let steps_on = steps_on(&hard);
    let runtime = runtime(&drv);
    lines.extend([
        format!(
            "Target:   {} (State {})",
            g.plan,
            g.state.as_deref().unwrap_or("None")
        ),
        format!(
            "Pipelines: {} ({}){} · critical path {critical}",
            real.len(),
            real.join(", "),
            if wave { " after the contract wave" } else { "" }
        ),
        format!(
            "Steps:    {} left · next: {next_text}",
            nxt.get("remaining").and_then(Value::as_i64).unwrap_or(0)
        ),
        format!(
            "Width:    {width_text} (bound by {})",
            if bound.is_empty() {
                "-".to_owned()
            } else {
                bound.join(", ")
            }
        ),
        format!("Steps on: {steps_on}"),
        format!(
            "Branches: feature {} ({}); per pipeline hex/{}--<pipeline>",
            g.feature,
            feature_source(g.feature_source),
            g.slug
        ),
        format!("Runtime:  {runtime}"),
        format!("Agents:   {}", agents_line(root)),
        "Review:   1 call after all pipelines land · Gates: integration (with the review), release (/hex-finalize)".to_owned(),
    ]);
    if g.federated {
        lines.push(
            "Federated: yes (Repo column) · runs on the degraded path; see hex-execute/federation.md"
                .to_owned(),
        );
    }
    res.insert("plan".into(), g.plan.as_str().into());
    res.insert("width".into(), width);
    res.insert("driver".into(), Value::Object(drv));
    res.insert("next".into(), Value::Object(nxt));
}

/// Runs `hex config resolve --announce [--plan PLAN]`.
pub(crate) fn announce(root: &Path, plan: Option<&str>) -> Outcome {
    let resolved = resolve(root);
    let cfg = resolved.to_json();
    let mut lines = header(&resolved, &cfg);
    let mut res = Map::new();
    res.insert("ok".into(), true.into());
    res.insert("command".into(), "config resolve --announce".into());
    res.insert("config".into(), Value::Object(cfg.clone()));
    if let Some(plan) = plan.filter(|p| !p.is_empty()) {
        let g = match graph(root, Path::new(plan)) {
            Ok(g) => g,
            Err(invalid) => {
                res.insert("ok".into(), false.into());
                res.insert("errors".into(), Value::Array(invalid.errors.clone()));
                lines.push(format!(
                    "Plan:     {plan} does not read: {}",
                    messages(&invalid.errors)
                ));
                res.insert("lines".into(), json!(lines));
                return Outcome::envelope_with(res, lines, 1);
            }
        };
        plan_section(root, plan, &g, &mut lines, &mut res);
    }
    lines.extend(
        texts(cfg.get("announcements"))
            .into_iter()
            .map(|a| format!("Note:     {a}")),
    );
    lines.extend(
        cfg.get("warnings")
            .and_then(Value::as_array)
            .map_or_default(|w| -> Vec<String> {
                w.iter()
                    .map(|x| {
                        format!(
                            "Warning:  {}",
                            x.get("message").and_then(Value::as_str).unwrap_or("")
                        )
                    })
                    .collect()
            }),
    );
    res.insert("lines".into(), json!(lines));
    Outcome::envelope_with(res, lines, 0)
}
