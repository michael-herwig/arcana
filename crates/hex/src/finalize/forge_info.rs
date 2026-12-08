//! `finalize forge`: the detected forge, its probe and its command map.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::common::{Res, cur_branch, truthy_str};
use crate::forge::command::{ACTS, Params, command};
use crate::forge::reads::{merge_strategy, pr_for, protection, required_checks};
use crate::forge::{Kind, detect, probe};
use crate::refs::trunk;

fn to_value<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The forge, the probe, the command map and, with `reads`, the read-only discovery queries.
pub(super) fn forge_info(root: &Path, reads: bool) -> Res {
    let det = detect(root, None);
    let pr_probe = probe(&det);
    let found = cur_branch(root);
    let branch = found.as_deref().unwrap_or("<branch>");
    let mut commands = Map::new();
    if det.forge != Kind::None {
        for act in ACTS {
            let params = Params {
                branch: Some(branch.to_owned()),
                sha: Some("<sha>".to_owned()),
                workflow: Some("<workflow>".to_owned()),
                run_id: Some("<run-id>".to_owned()),
                number: (act != "pr-view").then(|| "<number>".to_owned()),
                body: Some("<body>".to_owned()),
                title: Some("<title>".to_owned()),
                base: Some("<base>".to_owned()),
                ..Params::default()
            };
            if let Ok(argv) = command(&det, act, &params) {
                commands.insert(act.to_owned(), json!(argv));
            }
        }
    }
    let mut res = Res::new();
    res.insert("ok".into(), json!(true));
    res.insert("command".into(), json!("finalize forge"));
    res.insert("forge".into(), to_value(&det));
    res.insert("probe".into(), to_value(&pr_probe));
    res.insert("commands".into(), Value::Object(commands));
    if reads {
        let read = if pr_probe.present && pr_probe.authenticated {
            let pr = found.as_deref().and_then(|b| pr_for(root, &det, b));
            let target = truthy_str(pr.as_ref().and_then(|p| p.get("base")))
                .map(str::to_owned)
                .or_else(|| trunk(root, "origin"))
                .unwrap_or_else(|| "main".to_owned());
            json!({
                "pr": pr.map_or(Value::Null, Value::Object),
                "target": target,
                "required_checks": required_checks(root, &det, &target),
                "merge_strategy": merge_strategy(root, &det),
                "protection": protection(root, &det, &target),
            })
        } else {
            json!({"skipped": "forge CLI absent or not authenticated"})
        };
        res.insert("reads".into(), read);
    }
    res
}
