//! What a command prints: the text a person reads, the one JSON object an
//! agent reads, and the exit code that says which of the two it was.

use std::io::{self, Write};
use std::process::ExitCode;

use crate::gate::invocation;
use serde_json::{Map, Value, json};

/// A refusal or a finding.
pub(super) const REFUSED: u8 = 1;

/// A command line the parser rejected.
pub(super) const USAGE: u8 = 2;

/// The environment, not the request, is why nothing happened.
pub(super) const ENVIRONMENT: u8 = 3;

/// Standard output was closed before the result was written.
const CLOSED_STDOUT: u8 = 141;

/// The version every JSON object carries.
const SCHEMA_VERSION: u64 = 1;

/// What the reader can do next.
pub(super) enum Hint {
    /// One sentence naming a command.
    Help(String),
    /// A refused act: the safe command to try, then the one that overrides.
    Refusal {
        attempt: String,
        override_with: Option<String>,
    },
}

impl Hint {
    pub(super) fn help(sentence: impl Into<String>) -> Self {
        Self::Help(sentence.into())
    }

    /// The hint as one string, for the JSON `hint` field.
    fn flat(&self) -> String {
        match self {
            Self::Help(sentence) => sentence.clone(),
            Self::Refusal {
                attempt,
                override_with: Some(command),
            } => format!("Try: {attempt}. Override: {command}"),
            Self::Refusal { attempt, .. } => format!("Try: {attempt}"),
        }
    }
}

/// What a failure holds.
pub(super) struct Details {
    pub(super) class: &'static str,
    pub(super) exit: u8,
    pub(super) message: String,
    pub(super) retryable: bool,
    pub(super) hint: Option<Hint>,
    pub(super) notes: Vec<String>,
    pub(super) partial: Option<Value>,
}

/// Why a command did not do what it was asked. Boxed so a `Result` that
/// carries it stays small.
pub(super) struct Failure(Box<Details>);

impl std::ops::Deref for Failure {
    type Target = Details;

    fn deref(&self) -> &Details {
        &self.0
    }
}

impl Failure {
    fn with(class: &'static str, exit: u8, message: impl Into<String>) -> Self {
        Self(Box::new(Details {
            class,
            exit,
            message: message.into(),
            retryable: matches!(class, "unavailable" | "timeout"),
            hint: None,
            notes: Vec::new(),
            partial: None,
        }))
    }

    pub(super) fn usage(message: impl Into<String>) -> Self {
        Self::with("invalid_input", USAGE, message)
    }

    /// A refusal or a finding: exit 1.
    pub(super) fn refused(class: &'static str, message: impl Into<String>) -> Self {
        Self::with(class, REFUSED, message)
    }

    /// The environment failed: exit 3.
    pub(super) fn environment(class: &'static str, message: impl Into<String>) -> Self {
        Self::with(class, ENVIRONMENT, message)
    }

    /// No daemon answered.
    pub(super) fn unavailable(message: impl Into<String>) -> Self {
        Self::environment("unavailable", message)
            .hinted(Hint::help(format!("run `{} start`", invocation::prefix())))
    }

    pub(super) fn hinted(mut self, hint: Hint) -> Self {
        self.0.hint = Some(hint);
        self
    }

    pub(super) fn noted(mut self, note: impl Into<String>) -> Self {
        self.0.notes.push(note.into());
        self
    }

    pub(super) fn partial(mut self, object: Value) -> Self {
        self.0.partial = Some(without_nulls(object));
        self
    }

    fn json(&self, command: &str) -> Value {
        let mut error = Map::new();
        // `kind` and `exit_code` are the family names; `class` and `exit` shipped first and stay.
        error.insert("class".to_owned(), json!(self.class));
        error.insert("kind".to_owned(), json!(self.class));
        error.insert("retryable".to_owned(), json!(self.retryable));
        error.insert("message".to_owned(), json!(self.message));
        if let Some(hint) = &self.hint {
            error.insert("hint".to_owned(), json!(hint.flat()));
        }
        error.insert("exit".to_owned(), json!(self.exit));
        error.insert("context".to_owned(), json!({}));
        if let Some(partial) = &self.partial {
            error.insert("partial".to_owned(), partial.clone());
        }
        json!({
            "schema_version": SCHEMA_VERSION,
            "ok": false,
            "command": command,
            "exit_code": self.exit,
            "error": error,
        })
    }

    /// `error:`, then `note:` lines, then the hint.
    fn text(&self) -> String {
        let mut text = if matches!(self.class, "policy" | "invalid_input") {
            format!("error: {}\n", self.message)
        } else {
            format!("error: {}: {}\n", self.class, self.message)
        };
        for note in &self.notes {
            push_line(&mut text, format_args!("note: {note}"));
        }
        match &self.hint {
            Some(Hint::Help(sentence)) => push_line(&mut text, format_args!("help: {sentence}")),
            Some(Hint::Refusal {
                attempt,
                override_with,
            }) => {
                push_line(&mut text, format_args!("Try: {attempt}"));
                if let Some(command) = override_with {
                    push_line(&mut text, format_args!("Override: {command}"));
                }
            }
            None => {}
        }
        text
    }
}

/// A command that did what it was asked.
pub(super) struct Done {
    /// What a person reads; empty when the command printed it itself.
    text: String,
    fields: Map<String, Value>,
}

impl Done {
    pub(super) fn new(text: impl Into<String>, fields: Value) -> Self {
        let fields = match fields {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        Self {
            text: text.into(),
            fields,
        }
    }

    /// A command that printed its own result.
    pub(super) fn quiet() -> Self {
        Self::new("", Value::Null)
    }

    fn json(self, command: &str) -> Value {
        let mut object = Map::new();
        object.insert("schema_version".to_owned(), json!(SCHEMA_VERSION));
        object.insert("ok".to_owned(), json!(true));
        object.insert("command".to_owned(), json!(command));
        object.extend(self.fields);
        Value::Object(object)
    }
}

/// Prints the outcome of `command` as text or as one JSON object and
/// returns the exit code.
pub(super) fn finish(command: &str, json: bool, result: Result<Done, Failure>) -> ExitCode {
    let (exit, out, err) = match result {
        Ok(done) if json => (0, line(&done.json(command)), String::new()),
        Ok(done) => (0, done.text, String::new()),
        Err(failure) if json => (failure.exit, line(&failure.json(command)), String::new()),
        Err(failure) => (failure.exit, String::new(), failure.text()),
    };
    if let Err(error) = write_all(io::stdout().lock(), &out)
        && error.kind() == io::ErrorKind::BrokenPipe
    {
        return ExitCode::from(CLOSED_STDOUT);
    }
    // A closed stderr leaves nowhere to report to; the exit code still stands.
    let _ = write_all(io::stderr().lock(), &err);
    ExitCode::from(exit)
}

/// Appends `args` and a newline to `text`.
pub(super) fn push_line(text: &mut String, args: std::fmt::Arguments<'_>) {
    use std::fmt::Write as _;

    // Writing to a String cannot fail.
    text.write_fmt(args).ok();
    text.push('\n');
}

/// `value` as one line of JSON.
/// An error document holds no `null`: an unknown member is left out.
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => map
            .into_iter()
            .filter(|(_, member)| !member.is_null())
            .map(|(key, member)| (key, without_nulls(member)))
            .collect(),
        Value::Array(items) => items.into_iter().map(without_nulls).collect(),
        other => other,
    }
}

fn line(value: &Value) -> String {
    let mut text = value.to_string();
    text.push('\n');
    text
}

fn write_all(mut stream: impl Write, text: &str) -> io::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    stream.write_all(text.as_bytes())?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_prints_try_before_override_and_flattens_into_one_hint() {
        let failure = Failure::refused("policy", "no").hinted(Hint::Refusal {
            attempt: "a status".to_owned(),
            override_with: Some("a trust accept K --force".to_owned()),
        });
        assert_eq!(
            failure.text(),
            "error: no\nTry: a status\nOverride: a trust accept K --force\n"
        );
        let doc = failure.json("trust accept");
        assert_eq!(
            doc["error"]["hint"],
            json!("Try: a status. Override: a trust accept K --force")
        );
        assert_eq!(doc["error"]["exit"], json!(1));
        assert_eq!(doc["error"]["retryable"], json!(false));
    }

    #[test]
    fn a_partial_result_leaves_out_what_is_unknown_at_every_depth() {
        let failure = Failure::unavailable("x")
            .partial(json!({"pid": null, "up": false, "rows": [{"id": 1, "seen": null}]}));
        assert_eq!(
            failure.json("status")["error"]["partial"],
            json!({"up": false, "rows": [{"id": 1}]})
        );
    }

    #[test]
    fn only_the_environment_classes_that_may_clear_are_retryable() {
        assert!(Failure::environment("unavailable", "x").retryable);
        assert!(!Failure::environment("port_in_use", "x").retryable);
        assert!(!Failure::refused("audit_fork", "x").retryable);
    }
}
