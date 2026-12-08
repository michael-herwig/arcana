//! `hex doctor --fix`: the project allow rule and the driver copy, written atomically under `.claude/`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::settings::{allow_rule, compiled_rule, legacy_form};
use crate::embedded;
use crate::fsutil;
use crate::py::read_text;

/// Where the driver copy lives under the project root.
pub(super) const DRIVER_REL: &str = ".claude/workflows/hex-drive.js";

/// What `--fix` did.
#[derive(Debug, Default)]
pub(super) struct Fixed {
    pub(super) written: Vec<String>,
    pub(super) unchanged: Vec<String>,
    pub(super) refused: Option<String>,
}

/// The shipped driver source, embedded in the binary.
#[must_use]
pub(crate) fn driver_source() -> Option<&'static str> {
    embedded::get(embedded::DRIVE_JS)
}

/// True when the file at `dest` is unreadable or its SHA-256 differs from `src`.
pub(super) fn sha_differs(src: &str, dest: &Path) -> bool {
    std::fs::read(dest).map_or(true, |bytes| {
        Sha256::digest(&bytes) != Sha256::digest(src.as_bytes())
    })
}

/// A rule an earlier `--fix` wrote: the Python spine's `python3 <path>/hex.py`, or another version's invocation.
fn stale(rule: &str) -> bool {
    let Some(body) = rule.strip_suffix(" *)") else {
        return false;
    };
    if let Some(script) = body.strip_prefix("Bash(python3 ") {
        return script == "hex.py" || script.ends_with("/hex.py") || script.ends_with("\\hex.py");
    }
    // `hex/core` is the package id before the one `arcana/hex` package (adr_0033, 2026-12-08).
    [
        "Bash(ocx package exec ocx.sh/arcana/hex:",
        "Bash(ocx package exec ocx.sh/hex/core:",
    ]
    .iter()
    .find_map(|prefix| body.strip_prefix(prefix))
    .and_then(|rest| rest.strip_suffix(" -- hex"))
    .is_some_and(|version| !version.is_empty() && !version.contains(char::is_whitespace))
}

/// Drops every stale rule except the two in force and adds the compiled one when absent.
/// Returns whether the allow list changed.
fn rewrite_allow(allow: &mut Vec<Value>, compiled: &str, current: &str) -> bool {
    let before = allow.len();
    allow.retain(|entry| {
        entry.as_str().is_none_or(|s| {
            let rule = legacy_form(s);
            rule == compiled || rule == current || !stale(&rule)
        })
    });
    let mut changed = allow.len() != before;
    let present = allow
        .iter()
        .filter_map(Value::as_str)
        .any(|s| legacy_form(s) == compiled);
    if !present {
        allow.push(Value::String(compiled.to_owned()));
        changed = true;
    }
    changed
}

/// The merged settings bytes, `None` when nothing changes, or the reason the file is refused.
fn merged_settings(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut data = Map::new();
    if path.exists() {
        let text =
            read_text(path).map_err(|e| format!("{} is not valid JSON: {e}", path.display()))?;
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => data = map,
            Ok(_) => return Err(format!("{} is not a JSON object", path.display())),
            Err(e) => return Err(format!("{} is not valid JSON: {e}", path.display())),
        }
    }
    let perms = data
        .entry("permissions")
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(perms) = perms else {
        return Err(format!("{}: permissions is not an object", path.display()));
    };
    let Value::Array(list) = perms
        .entry("allow")
        .or_insert_with(|| Value::Array(Vec::new()))
    else {
        return Err(format!(
            "{}: permissions.allow is not a list",
            path.display()
        ));
    };
    if !rewrite_allow(list, &compiled_rule(), &allow_rule()) {
        return Ok(None);
    }
    let mut body = serde_json::to_string_pretty(&Value::Object(data)).map_err(|e| e.to_string())?;
    body.push('\n');
    Ok(Some(body.into_bytes()))
}

/// Writes the allow rule and the driver copy under `root`; a refusal writes nothing.
pub(super) fn fix(root: &Path) -> Fixed {
    let mut res = Fixed::default();
    let settings = root.join(".claude").join("settings.local.json");
    let dest = root.join(DRIVER_REL);
    for target in [&settings, &dest] {
        if !fsutil::inside(root, target) {
            res.refused = Some(format!(
                "{} resolves outside the project root {}",
                target.display(),
                root.display()
            ));
            return res;
        }
    }
    let body = match merged_settings(&settings) {
        Ok(body) => body,
        Err(reason) => {
            res.refused = Some(reason);
            return res;
        }
    };
    let src = driver_source();
    let copy = src.filter(|s| !dest.is_file() || sha_differs(s, &dest));
    let mut plan: Vec<(&PathBuf, &[u8])> = Vec::new();
    if let Some(body) = &body {
        plan.push((&settings, body));
    }
    if let Some(s) = copy {
        plan.push((&dest, s.as_bytes()));
    }
    for (target, bytes) in plan {
        if let Err(e) = fsutil::atomic_write(target, bytes) {
            res.refused = Some(format!("cannot write {}: {e}", target.display()));
            return res;
        }
        res.written.push(target.display().to_string());
    }
    if body.is_none() {
        res.unchanged.push(settings.display().to_string());
    }
    if src.is_some() && copy.is_none() {
        res.unchanged.push(dest.display().to_string());
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compiled() -> String {
        format!(
            "Bash(ocx package exec ocx.sh/arcana/hex:{} -- hex *)",
            env!("CARGO_PKG_VERSION")
        )
    }

    fn run(entries: &[&str]) -> (bool, Vec<String>) {
        let mut list: Vec<Value> = entries
            .iter()
            .map(|e| Value::String((*e).to_owned()))
            .collect();
        let changed = rewrite_allow(&mut list, &compiled(), "Bash(hex-testkit-invocation *)");
        (
            changed,
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        )
    }

    #[test]
    fn an_earlier_spine_rule_is_replaced_and_user_rules_stay() {
        let (changed, list) = run(&[
            "Bash(ls *)",
            "Bash(python3 /old/place/hex-core/scripts/hex.py *)",
            "Bash(python3 /other/hex.py:*)",
            "Bash(python3 * hex.py *)",
        ]);
        assert!(changed);
        assert_eq!(
            list,
            [
                "Bash(ls *)",
                "Bash(python3 * hex.py *)",
                compiled().as_str()
            ]
        );
    }

    #[test]
    fn another_versions_rule_is_replaced_but_a_lookalike_stays() {
        let (changed, list) = run(&[
            "Bash(ocx package exec ocx.sh/arcana/hex:0.0.1 -- hex *)",
            "Bash(ocx package exec ocx.sh/hex/core:9.9.9 -- hex *)",
            "Bash(ocx package exec ocx.sh/arcana/hex:0.0.1 -- hexagon *)",
        ]);
        assert!(changed);
        assert_eq!(
            list,
            [
                "Bash(ocx package exec ocx.sh/arcana/hex:0.0.1 -- hexagon *)",
                compiled().as_str()
            ]
        );
    }

    #[test]
    fn the_current_rule_is_kept_and_nothing_changes() {
        let (changed, list) = run(&["Bash(ls *)", compiled().as_str()]);
        assert!(!changed);
        assert_eq!(list, ["Bash(ls *)", compiled().as_str()]);
    }

    #[test]
    fn the_legacy_colon_form_of_the_current_rule_counts_as_present() {
        let legacy = compiled().replace(" *)", ":*)");
        let (changed, list) = run(&[legacy.as_str()]);
        assert!(!changed);
        assert_eq!(list, [legacy.as_str()]);
    }
}
