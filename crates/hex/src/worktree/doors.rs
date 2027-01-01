//! Commit-time one-way-door classification on a loop branch.

use std::path::Path;

use serde_json::{Value, json};

use crate::queue::class::{Reason, Scope, classify_in};
use crate::queue::fold::now;
use crate::queue::session;
use crate::queue::store::append_event;
use crate::queue::types::{Class, Event, EventKind, SCHEMA_VERSION};

/// What a commit's classification found.
#[derive(Debug, Default)]
pub(super) struct Doors {
    /// The `one_way` rules the commit's files match.
    pub(super) reasons: Vec<Reason>,
    /// Why a record could not be parked or reclassified; the commit itself landed.
    pub(super) error: Option<String>,
}

/// The `one_way` rules the files the commit changed (`changed`, from its own
/// diff, never the caller's paths) match when the repository runs a decision
/// queue; empty otherwise. The loop is the committed worktree `wt`'s, else
/// `root`'s.
///
/// A commit that carries a `Hex-Assumes:` line in `stamps` parks the record it
/// names and reclassifies it to `one_way`. Nothing here changes a repository
/// without a queue session. A failed event write is reported in
/// [`Doors::error`], naming `sha`, because the commit exists either way.
pub(super) fn on_commit(
    root: &Path,
    wt: &Path,
    changed: &[String],
    stamps: &[String],
    sha: &str,
    base: &str,
) -> Doors {
    let Ok(common) = crate::rundir::common_dir(root) else {
        return Doors::default();
    };
    // A session file the goal family cannot read is its to report; the commit is not.
    let Ok(Some(session)) = session::of_commit(wt, root) else {
        return Doors::default();
    };
    if !session.queue_on() {
        return Doors::default();
    }
    let found = classify_in(root, session, Scope::Paths(changed));
    if found.class != Class::OneWay {
        return Doors::default();
    }
    let rules: Vec<&str> = found.reasons.iter().map(|r| r.rule.as_str()).collect();
    let mut error = None;
    for id in stamps
        .iter()
        .filter_map(|s| s.strip_prefix("Hex-Assumes: "))
    {
        let data = json!({"from": "two_way", "to": "one_way", "reasons": rules, "commit": sha});
        // Parked first: a failure between the two writes leaves the record parked, never merely reclassified.
        let wrote = write(&common, id, EventKind::Parked, json!({"base_sha": base}))
            .and_then(|()| write(&common, id, EventKind::Reclassified, data));
        if let Err(why) = wrote {
            error = Some(format!(
                "commit {sha} landed, but {id} was not parked as a one-way door: {why}"
            ));
            break;
        }
    }
    Doors {
        reasons: found.reasons,
        error,
    }
}

fn write(common: &Path, id: &str, kind: EventKind, data: Value) -> Result<(), String> {
    let event = Event {
        schema_version: SCHEMA_VERSION,
        decision: id.to_owned(),
        kind,
        at: now(),
        by: "spine".to_owned(),
        data,
    };
    append_event(common, &event)
        .map(drop)
        .map_err(|e| e.to_string())
}
