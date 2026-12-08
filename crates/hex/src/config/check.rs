//! `config check`: the reader's errors and warnings, plus the seven checks of
//! every `workflows.*` file, as one report.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::ctx::Level;
use super::resolved::{Resolved, resolve};
use super::workflow::{Item, check_workflow};
use super::yaml::Yaml;

/// What `config check` found.
#[derive(Debug)]
pub(crate) struct Check {
    memory: Option<String>,
    errors: Vec<Item>,
    warnings: Vec<Item>,
}

/// Python's `check(root)`: every finding of the project's `hex.md` and its workflow forks.
#[must_use]
pub(crate) fn check(root: &Path) -> Check {
    let resolved = resolve(root);
    check_resolved(&resolved)
}

fn check_resolved(resolved: &Resolved) -> Check {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for w in resolved.warnings() {
        let item = Item {
            check: w.check.to_string(),
            path: resolved.memory.clone().unwrap_or_default(),
            line: w.line,
            key: Some(w.key.clone()),
            message: w.message.clone(),
        };
        match w.level {
            Level::Error => errors.push(item),
            Level::Warning => warnings.push(item),
        }
    }
    if let Some(entry) = resolved.values().get("workflows")
        && let Yaml::Map(skills) = &entry.value
    {
        let mut skills: Vec<_> = skills.iter().collect();
        skills.sort_by(|a, b| a.0.cmp(b.0));
        for (skill, tiers) in skills {
            let Yaml::Map(tiers) = tiers else { continue };
            let mut tiers: Vec<_> = tiers.iter().collect();
            tiers.sort_by(|a, b| a.0.cmp(b.0));
            for (tier, path) in tiers {
                if let Yaml::Str(path) = path {
                    check_workflow(
                        &resolved.ctx,
                        (skill, tier),
                        path,
                        &mut errors,
                        &mut warnings,
                    );
                }
            }
        }
    }
    Check {
        memory: resolved.memory.clone(),
        errors,
        warnings,
    }
}

fn item_json(it: &Item) -> Value {
    let mut out = Map::new();
    out.insert("check".into(), json!(it.check));
    out.insert("path".into(), json!(it.path));
    out.insert("line".into(), json!(it.line));
    if let Some(key) = &it.key {
        out.insert("key".into(), json!(key));
    }
    out.insert("message".into(), json!(it.message));
    Value::Object(out)
}

impl Check {
    /// Whether no error was found; warnings do not fail the check.
    #[must_use]
    pub(crate) fn ok(&self) -> bool {
        self.errors.is_empty()
    }

    /// The envelope of `config check`.
    #[must_use]
    pub(crate) fn to_json(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("ok".into(), json!(self.ok()));
        out.insert("command".into(), json!("config check"));
        out.insert("memory".into(), json!(self.memory));
        out.insert(
            "errors".into(),
            Value::Array(self.errors.iter().map(item_json).collect()),
        );
        out.insert(
            "warnings".into(),
            Value::Array(self.warnings.iter().map(item_json).collect()),
        );
        out.insert(
            "counts".into(),
            json!({"errors": self.errors.len(), "warnings": self.warnings.len()}),
        );
        out
    }

    /// Python's `format_check`: the text lines of `config check`.
    #[must_use]
    pub(crate) fn lines(&self) -> Vec<String> {
        if self.ok() && self.warnings.is_empty() {
            return vec!["config check: ok".to_string()];
        }
        let mut out = vec![format!(
            "config check: {} error(s), {} warning(s)",
            self.errors.len(),
            self.warnings.len()
        )];
        for (tag, items) in [("error", &self.errors), ("warning", &self.warnings)] {
            for it in items {
                let line = it
                    .line
                    .filter(|&l| l != 0)
                    .map_or("-".to_string(), |l| l.to_string());
                out.push(format!(
                    "  {tag} {}:{line} [{}] {}",
                    it.path, it.check, it.message
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(yaml: &str) -> Check {
        let md = format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
        check_resolved(&super::super::resolved::analyse(
            Path::new("/nonexistent-hex-selftest"),
            Some(&md),
            Some("hex.md".into()),
        ))
    }

    #[test]
    fn a_clean_block_checks_ok() {
        let c = run("limits:\n  loop-rounds: 1");
        assert!(c.ok());
        assert_eq!(c.lines(), ["config check: ok"]);
        assert_eq!(c.to_json()["counts"], json!({"errors": 0, "warnings": 0}));
    }

    #[test]
    fn an_unknown_key_is_an_error_with_a_line() {
        let c = run("limit:\n  loop-rounds: 1");
        assert!(!c.ok());
        let lines = c.lines();
        assert_eq!(lines[0], "config check: 1 error(s), 0 warning(s)");
        assert!(
            lines[1].starts_with(
                "  error hex.md:7 [config-key] Error: unknown key 'limit.loop-rounds'"
            ),
            "{lines:?}"
        );
        assert_eq!(c.to_json()["errors"][0]["key"], json!("limit.loop-rounds"));
    }

    #[test]
    fn a_clamp_is_a_warning_and_still_ok() {
        let c = run("limits:\n  loop-rounds: 9");
        assert!(c.ok());
        assert_eq!(c.lines()[0], "config check: 0 error(s), 1 warning(s)");
    }
}
