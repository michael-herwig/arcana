//! The subject of a click: the record's `question.json` bytes and state as
//! the session serves them, checked before anything is shown or signed.

use crate::queue::types::Question;
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::gate_daemon::control::SessionClient;

/// The record states that still take an answer.
const OPEN: [&str; 2] = ["assumed", "parked"];

/// A record as the session served it.
#[derive(Debug)]
pub(super) struct Subject {
    pub(super) state: String,
    pub(super) sha256: String,
    pub(super) question: Question,
}

impl Subject {
    pub(super) fn is_open(&self) -> bool {
        OPEN.contains(&self.state.as_str())
    }
}

/// Why a subject could not be had.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// The session has no such record.
    Gone,
    /// The session did not answer, or not with a record.
    Unavailable,
    /// The record breaks a bound or holds text that cannot be shown; the
    /// words name the field and never quote it.
    Unshowable(String),
}

#[derive(Deserialize)]
struct Answer {
    id: String,
    state: String,
    question: String,
}

/// Fetches the record `decision` through `client`.
pub(super) async fn fetch(client: &SessionClient, decision: &str) -> Result<Subject, Failure> {
    let answer = client
        .get(&format!("/subject/{decision}"))
        .await
        .map_err(|_| Failure::Unavailable)?;
    match answer.status {
        200 => {}
        404 => return Err(Failure::Gone),
        _ => return Err(Failure::Unavailable),
    }
    let answer: Answer =
        crate::gate::proto::from_slice(&answer.body).map_err(|_| Failure::Unavailable)?;
    if answer.id != decision {
        return Err(Failure::Unavailable);
    }
    let bytes = B64
        .decode(&answer.question)
        .map_err(|_| Failure::Unavailable)?;
    let question =
        Question::decode(&bytes).map_err(|error| Failure::Unshowable(error.to_string()))?;
    if question.id != decision {
        return Err(Failure::Unavailable);
    }
    if let Some(field) = hostile(&serde_json::from_slice(&bytes).unwrap_or(Value::Null), "") {
        return Err(Failure::Unshowable(format!(
            "{field} holds a control, direction or zero-width character"
        )));
    }
    Ok(Subject {
        state: answer.state,
        sha256: hex_of(&Sha256::digest(&bytes)),
        question,
    })
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a `String` cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// A character no view of a record may carry: a C0 or C1 control (a line
/// break and a tab aside) or an invisible character of the shared list in
/// `pair::terminal`.
fn hostile_char(c: char) -> bool {
    match c {
        '\n' | '\t' => false,
        c => c.is_control() || crate::gate_daemon::pair::terminal::invisible(c),
    }
}

/// The path of the first string in `value` that holds a hostile character.
fn hostile(value: &Value, path: &str) -> Option<String> {
    match value {
        Value::String(text) => text.chars().any(hostile_char).then(|| {
            if path.is_empty() {
                "the record".to_owned()
            } else {
                path.to_owned()
            }
        }),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(at, item)| hostile(item, &format!("{path}[{at}]"))),
        Value::Object(fields) => fields.iter().find_map(|(name, item)| {
            let inner = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}.{name}")
            };
            hostile(item, &inner)
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_zero_width_and_control_characters_are_hostile() {
        for c in [
            '\u{202e}', '\u{2066}', '\u{200b}', '\u{2060}', '\u{0007}', '\u{0085}', '\u{feff}',
        ] {
            assert!(hostile_char(c), "{c:?}");
        }
        for c in ['a', ' ', '\n', '\t', 'é', '日'] {
            assert!(!hostile_char(c), "{c:?}");
        }
    }

    #[test]
    fn the_path_of_a_hostile_field_is_named_and_its_text_is_not() {
        let record = serde_json::json!({"options": [{"label": "ok"}, {"label": "a\u{202e}b"}]});
        assert_eq!(hostile(&record, ""), Some("options[1].label".to_owned()));
    }
}
