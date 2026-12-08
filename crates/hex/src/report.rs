//! The finding collector `kb lint` and `plan lint` share, and the refusal
//! shape every verb answers with.

use std::fmt;

use serde_json::{Map, Value};

use crate::envelope::Outcome;

/// The States a plan's `Status` block may hold, in lifecycle order.
pub(crate) const PLAN_STATES: [&str; 6] = [
    "planning",
    "plan-approved",
    "executing",
    "review",
    "landing",
    "done",
];

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// Fails the check.
    Error,
    /// Reported, does not fail.
    Warning,
}

/// A command's findings: `{ok, command, errors, warnings, counts}`.
#[derive(Debug, Clone)]
pub(crate) struct Report {
    command: String,
    errors: Vec<Value>,
    warnings: Vec<Value>,
    /// Free counters, in insertion order; values are numbers or objects.
    pub(crate) counts: Map<String, Value>,
}

impl Report {
    /// An empty report for `command`.
    #[must_use]
    pub(crate) fn new(command: &str) -> Self {
        Self {
            command: command.to_owned(),
            errors: Vec::new(),
            warnings: Vec::new(),
            counts: Map::new(),
        }
    }

    /// Records one finding as `{check, path, line, message}`; `line` is null
    /// when the finding has no line.
    pub(crate) fn add(
        &mut self,
        level: Level,
        check: &str,
        path: &str,
        line: Option<usize>,
        message: &str,
    ) {
        let mut item = Map::new();
        item.insert("check".to_owned(), Value::from(check));
        item.insert("path".to_owned(), Value::from(path));
        item.insert("line".to_owned(), line.map_or(Value::Null, Value::from));
        item.insert("message".to_owned(), Value::from(message));
        match level {
            Level::Error => self.errors.push(Value::Object(item)),
            Level::Warning => self.warnings.push(Value::Object(item)),
        }
    }

    /// True while no error was recorded.
    #[must_use]
    pub(crate) fn ok(&self) -> bool {
        self.errors.is_empty()
    }

    /// The envelope: `ok`, `command`, `errors`, `warnings`, `counts`.
    #[must_use]
    pub(crate) fn result(&self) -> Map<String, Value> {
        let mut result = Map::new();
        result.insert("ok".to_owned(), Value::Bool(self.ok()));
        result.insert("command".to_owned(), Value::from(self.command.as_str()));
        result.insert("errors".to_owned(), Value::Array(self.errors.clone()));
        result.insert("warnings".to_owned(), Value::Array(self.warnings.clone()));
        result.insert("counts".to_owned(), Value::Object(self.counts.clone()));
        result
    }
}

/// A refused move: what went wrong and the one thing that fixes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// What was refused, without the `Error:` prefix.
    pub(crate) error: String,
    /// The remedy, without the `Fix:` prefix.
    pub(crate) fix: String,
}

impl Refusal {
    /// A refusal from its two halves.
    #[must_use]
    pub(crate) fn new(error: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            fix: fix.into(),
        }
    }

    /// The text-mode lines: `Error: ...` then `Fix: ...`.
    #[must_use]
    pub(crate) fn lines(&self) -> Vec<String> {
        vec![
            format!("Error: {}", self.error),
            format!("Fix: {}", self.fix),
        ]
    }

    /// The envelope `{ok: false, command, error, fix}` with exit code 1.
    #[must_use]
    pub(crate) fn outcome(&self, command: &str) -> Outcome {
        let mut result = Map::new();
        result.insert("ok".to_owned(), Value::Bool(false));
        result.insert("command".to_owned(), Value::from(command));
        result.insert("error".to_owned(), Value::from(self.error.as_str()));
        result.insert("fix".to_owned(), Value::from(self.fix.as_str()));
        Outcome::envelope_with(result, self.lines(), 1)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.error)
    }
}

impl std::error::Error for Refusal {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::envelope::render;

    #[test]
    fn plan_states_are_the_lifecycle_in_order() {
        assert_eq!(
            PLAN_STATES,
            [
                "planning",
                "plan-approved",
                "executing",
                "review",
                "landing",
                "done"
            ]
        );
    }

    #[test]
    fn a_report_collects_findings_and_counts_in_python_shape() {
        let mut report = Report::new("kb lint");
        assert!(report.ok());
        report.add(Level::Warning, "research-expires", "r.md", Some(3), "late");
        assert!(report.ok());
        report.add(Level::Error, "adr-status", "a.md", None, "no Status line");
        report.counts.insert("adrs".to_owned(), json!(2));
        assert!(!report.ok());
        let text = serde_json::to_string(&report.result()).expect("serialises");
        assert_eq!(
            text,
            concat!(
                r#"{"ok":false,"command":"kb lint","#,
                r#""errors":[{"check":"adr-status","path":"a.md","line":null,"message":"no Status line"}],"#,
                r#""warnings":[{"check":"research-expires","path":"r.md","line":3,"message":"late"}],"#,
                r#""counts":{"adrs":2}}"#
            )
        );
    }

    #[test]
    fn a_refusal_renders_error_and_fix_and_exits_one() {
        let refusal = Refusal::new("cannot write: denied", "check the permissions");
        assert_eq!(
            refusal.lines(),
            ["Error: cannot write: denied", "Fix: check the permissions"]
        );
        let got = render(&refusal.outcome("goal start"), true).expect("renders");
        assert_eq!(got.code, 1);
        let value: Value = serde_json::from_str(&got.stdout).expect("json");
        assert_eq!(
            value,
            json!({"ok": false, "command": "goal start", "error": "cannot write: denied", "fix": "check the permissions"})
        );
        let keys: Vec<_> = value.as_object().expect("object").keys().cloned().collect();
        assert_eq!(keys, ["ok", "command", "error", "fix"]);
        assert_eq!(refusal.to_string(), "cannot write: denied");
    }
}
