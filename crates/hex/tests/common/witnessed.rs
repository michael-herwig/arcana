//! A hand-written answer a `one_way` record can honestly rest on: the quote
//! names the decision and its option, and a witness turn of the goal session
//! after the record was raised holds it. The reader proves an answer again
//! wherever it releases a record, so the `witnessed` flag of the file alone
//! releases nothing.

use std::fs;

use hex::console::paths;
use hex::queue::fold;
use hex::ulid;
use serde_json::json;

use super::loopfix::{LoopFix, sample_answer};

/// Writes a witness turn of the goal session `s-1` that holds the words
/// naming option `option` of record `decision`, then writes the typed answer
/// that quotes them. Returns the quote.
pub(crate) fn write_witnessed_answer(fix: &LoopFix, decision: &str, option: &str) -> String {
    let tail = decision
        .get(decision.len().saturating_sub(6)..)
        .unwrap_or(decision);
    let quote = format!("go with {option} for {tail}");
    let dir = paths::witness_dir(&fix.common_dir());
    fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("the witness directory: {error}"));
    let turn = json!({
        "schema_version": 1, "session_id": "s-1", "kind": "prompt",
        "id": "p1", "at": fold::now(), "text": quote,
    });
    fs::write(
        dir.join(format!("{}.json", ulid::next())),
        format!("{turn}\n"),
    )
    .unwrap_or_else(|error| panic!("the witness file: {error}"));
    let mut answer = sample_answer(decision, option);
    answer.quote = Some(quote.clone());
    fix.write_answer(&answer);
    quote
}
