//! What a verb answers with, and how it reaches stdout.

use std::io::{self, Write};
use std::process::ExitCode;

use serde_json::{Map, Value};

/// Exit code of a panic (`Error: internal error in hex <V>` on stderr).
pub(crate) const EXIT_PANIC: u8 = 101;
/// Exit code of a closed stdout, as a shell reports death by SIGPIPE.
pub(crate) const EXIT_CLOSED_PIPE: u8 = 141;

/// What a verb produces.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    /// The JSON envelope and the text lines of the same answer.
    Envelope {
        /// The envelope; its first keys are `ok` then `command`.
        result: Map<String, Value>,
        /// The text-mode output, one entry per line.
        lines: Vec<String>,
        /// Exit code the verb sets; else 0 when `ok` is true and 1 otherwise.
        code: Option<u8>,
    },
    /// Stdout bytes printed verbatim, with no envelope (`retro`, `guard`).
    Raw {
        /// Exactly what stdout receives.
        stdout: String,
        /// The exit code.
        code: u8,
    },
    /// Nothing on stdout; the text goes to stderr (a refusal before any answer
    /// exists).
    Refused {
        /// The stderr text; a trailing newline is added when missing.
        stderr: String,
        /// The exit code.
        code: u8,
    },
}

impl Outcome {
    /// An envelope whose exit code follows `ok`.
    #[must_use]
    pub(crate) fn envelope(result: Map<String, Value>, lines: Vec<String>) -> Self {
        Self::Envelope {
            result,
            lines,
            code: None,
        }
    }

    /// An envelope with the verb's own exit code.
    #[must_use]
    pub(crate) fn envelope_with(result: Map<String, Value>, lines: Vec<String>, code: u8) -> Self {
        Self::Envelope {
            result,
            lines,
            code: Some(code),
        }
    }

    /// The refusal of a branch the caller's dispatch rules out: exit 2, empty stdout.
    #[must_use]
    pub(crate) fn defect(verb: &str) -> Self {
        Self::Refused {
            stderr: format!(
                "Error: hex {verb} reached a branch its dispatch rules out\nFix: report this as a defect in hex"
            ),
            code: 2,
        }
    }
}

/// The three channels of a finished verb.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Rendered {
    /// Bytes for stdout.
    pub(crate) stdout: String,
    /// Text for stderr, empty for none.
    pub(crate) stderr: String,
    /// The exit code.
    pub(crate) code: u8,
}

/// Renders `outcome`: with `json` one two-space-indented object, else one line
/// per entry of `lines`.
///
/// # Errors
/// The serialisation error when the envelope cannot become JSON.
pub(crate) fn render(outcome: &Outcome, json: bool) -> Result<Rendered, serde_json::Error> {
    Ok(match outcome {
        Outcome::Envelope {
            result,
            lines,
            code,
        } => {
            let mut stdout = if json {
                serde_json::to_string_pretty(result)?
            } else {
                lines.join("\n")
            };
            if json || !lines.is_empty() {
                stdout.push('\n');
            }
            let ok = result.get("ok") == Some(&Value::Bool(true));
            Rendered {
                stdout,
                stderr: String::new(),
                code: code.unwrap_or(u8::from(!ok)),
            }
        }
        Outcome::Raw { stdout, code } => Rendered {
            stdout: stdout.clone(),
            stderr: String::new(),
            code: *code,
        },
        Outcome::Refused { stderr, code } => Rendered {
            stdout: String::new(),
            stderr: stderr.clone(),
            code: *code,
        },
    })
}

/// Prints `outcome` and returns the process exit code. A closed stdout ends
/// with [`EXIT_CLOSED_PIPE`] and no further output.
pub(crate) fn emit(outcome: &Outcome, json: bool) -> ExitCode {
    let rendered = match render(outcome, json) {
        Ok(rendered) => rendered,
        Err(error) => {
            warn(&format!("Error: cannot serialise the answer: {error}"));
            return ExitCode::from(1);
        }
    };
    if !rendered.stderr.is_empty() {
        warn(&rendered.stderr);
    }
    ExitCode::from(deliver(
        io::stdout().lock(),
        &rendered.stdout,
        rendered.code,
    ))
}

/// Writes one line to stderr; a closed stderr is not worth a second failure.
pub(crate) fn warn(text: &str) {
    let newline = if text.ends_with('\n') { "" } else { "\n" };
    let _ = io::stderr().write_all(format!("{text}{newline}").as_bytes());
}

/// Writes `text` to `out` and flushes it. A closed pipe is not an error to
/// report: it answers [`EXIT_CLOSED_PIPE`] silently (`hex status | head -1`).
fn deliver(mut out: impl Write, text: &str, code: u8) -> u8 {
    let written = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    match written {
        Ok(()) => code,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => EXIT_CLOSED_PIPE,
        Err(error) => {
            warn(&format!("Error: cannot write the answer: {error}"));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn object(value: &Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn json_is_one_two_space_indented_object_in_key_order() {
        let outcome = Outcome::envelope(
            object(&json!({"ok": true, "command": "x", "z": 1, "a": [1]})),
            vec!["ignored".to_owned()],
        );
        let got = render(&outcome, true).expect("renders");
        assert_eq!(
            got.stdout,
            "{\n  \"ok\": true,\n  \"command\": \"x\",\n  \"z\": 1,\n  \"a\": [\n    1\n  ]\n}\n"
        );
        assert_eq!(got.code, 0);
    }

    #[test]
    fn text_is_one_line_per_entry_and_empty_stays_empty() {
        let result = object(&json!({"ok": true, "command": "x"}));
        let lines = vec!["one".to_owned(), "two".to_owned()];
        let got = render(&Outcome::envelope(result.clone(), lines), false).expect("renders");
        assert_eq!(got.stdout, "one\ntwo\n");
        let none = render(&Outcome::envelope(result, Vec::new()), false).expect("renders");
        assert_eq!(none.stdout, "");
    }

    #[test]
    fn the_exit_code_is_explicit_else_follows_ok() {
        let bad = object(&json!({"ok": false, "command": "x"}));
        let good = object(&json!({"ok": true, "command": "x"}));
        let code = |outcome: &Outcome| render(outcome, true).expect("renders").code;
        assert_eq!(code(&Outcome::envelope(bad.clone(), Vec::new())), 1);
        assert_eq!(code(&Outcome::envelope(good.clone(), Vec::new())), 0);
        assert_eq!(code(&Outcome::envelope_with(bad, Vec::new(), 2)), 2);
        assert_eq!(code(&Outcome::envelope_with(good, Vec::new(), 3)), 3);
    }

    #[test]
    fn an_envelope_without_ok_exits_one() {
        let outcome = Outcome::envelope(object(&json!({"command": "x"})), Vec::new());
        assert_eq!(render(&outcome, true).expect("renders").code, 1);
    }

    #[test]
    fn raw_prints_verbatim_in_both_modes() {
        let outcome = Outcome::Raw {
            stdout: "{\"v\":1}".to_owned(),
            code: 3,
        };
        for json in [true, false] {
            let got = render(&outcome, json).expect("renders");
            assert_eq!((got.stdout.as_str(), got.code), ("{\"v\":1}", 3));
        }
    }

    #[test]
    fn defect_is_exit_two_with_empty_stdout() {
        let got = render(&Outcome::defect("kb"), true).expect("renders");
        assert_eq!(got.stdout, "");
        assert!(got.stderr.starts_with("Error: hex kb reached a branch"));
        assert_eq!(got.code, 2);
    }

    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_closed_stdout_exits_141() {
        assert_eq!(deliver(Closed, "x\n", 0), EXIT_CLOSED_PIPE);
        assert_eq!(deliver(Vec::new(), "x\n", 1), 1);
    }
}
