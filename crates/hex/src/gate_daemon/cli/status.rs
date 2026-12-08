//! `status`: the daemon's own answer, or, with no answer, what the state
//! files say and exit 3.

use crate::gate::proto::{self, GateFile, StatusObject};
use serde_json::{Value, json};

use super::home::Home;
use super::report::{Done, Failure, push_line};

pub(super) fn run(home: &Home) -> Result<Done, Failure> {
    let running = home.lock_held();
    let file = if running { home.gate_file() } else { None };
    let asked = file.as_ref().map(|file| ask(home, file));
    if let Some(Ok(mut live)) = asked {
        fill(home, &mut live);
        return Ok(Done::new(summary(&live), to_object(&live)));
    }
    let reason = match asked {
        Some(Err(reason)) => Some(reason),
        _ => None,
    };
    let object = from_files(home, running, file.as_ref());
    let message = match (running, &file, reason) {
        (true, Some(file), Some(reason)) => format!(
            "the daemon (pid {}) holds the lock but its control port {} did not answer: {reason}",
            file.pid, file.control_port
        ),
        (true, ..) => "a daemon holds the lock but has not written its state file yet".to_owned(),
        (false, ..) => "no daemon runs for this user".to_owned(),
    };
    let mut failure = Failure::unavailable(message).partial(to_object(&object));
    for line in summary(&object).lines() {
        failure = failure.noted(line.trim().to_owned());
    }
    Err(failure)
}

/// The daemon's `status`, or why it could not be had.
fn ask(home: &Home, file: &GateFile) -> Result<StatusObject, String> {
    let answer = home
        .control("GET", "/control/v1/status", b"")
        .map_err(|failure| failure.message.clone())?;
    if answer.status != 200 {
        return Err(format!("it answered {}", answer.status));
    }
    proto::from_slice(&answer.body).map_err(|error| {
        format!(
            "the answer of the daemon (pid {}) does not parse: {error}",
            file.pid
        )
    })
}

/// What the daemon leaves null that the state files hold.
fn fill(home: &Home, object: &mut StatusObject) {
    let trust = home.trust().ok();
    if object.kid.is_none() {
        object.kid = trust
            .as_ref()
            .and_then(|t| t.active())
            .map(|k| k.kid.clone());
    }
    if object.trust_seq.is_none() {
        object.trust_seq = trust.as_ref().map(|t| t.seq);
    }
    if object.pin_kid.is_none() {
        object.pin_kid = home.pin().ok().map(|pin| pin.kid);
    }
    if object.audit.is_none() {
        object.audit = home.audit_tail();
    }
}

/// The object a command with no answering daemon can still give.
fn from_files(home: &Home, running: bool, file: Option<&GateFile>) -> StatusObject {
    let mut object = StatusObject {
        running,
        reachable: false,
        version: file.map(|file| file.version.clone()),
        protocol: file.map(|file| file.protocol),
        pid: file.map(|file| file.pid),
        origin: file.map(|file| file.origin.clone()),
        hosts: None,
        control_port: file.map(|file| file.control_port),
        state: file.map(|file| file.state),
        kid: file.and_then(|file| file.kid.clone()),
        trust_seq: None,
        pin_kid: None,
        key: file.map(|file| file.key),
        pairings: Vec::new(),
        sessions: Vec::new(),
        audit: None,
        pairing_stalled: false,
    };
    fill(home, &mut object);
    object
}

fn to_object(object: &StatusObject) -> Value {
    serde_json::to_value(object).unwrap_or_else(|_| json!({}))
}

fn text<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

/// The rows a person reads.
fn summary(object: &StatusObject) -> String {
    let yes = |flag: bool| if flag { "yes" } else { "no" };
    let state = object.state.map(|state| slug(&json!(state)));
    let key = object.key.map(|key| slug(&json!(key)));
    let rows = [
        ("running", yes(object.running).to_owned()),
        ("reachable", yes(object.reachable).to_owned()),
        ("version", text(object.version.as_ref())),
        ("pid", text(object.pid)),
        ("origin", text(object.origin.as_ref())),
        ("control port", text(object.control_port)),
        ("state", text(state)),
        ("key", text(key)),
        ("key id", text(object.kid.as_ref())),
        ("pinned key id", text(object.pin_kid.as_ref())),
        ("trust seq", text(object.trust_seq)),
        (
            "audit",
            object.audit.as_ref().map_or_else(
                || "-".to_owned(),
                |audit| format!("line {} {}", audit.seq, audit.head),
            ),
        ),
        ("pairings", object.pairings.len().to_string()),
        ("sessions", object.sessions.len().to_string()),
    ];
    let mut out = String::new();
    for (label, value) in rows {
        push_line(&mut out, format_args!("{label:<14}{value}"));
    }
    for pairing in &object.pairings {
        push_line(
            &mut out,
            format_args!(
                "pairing       {} {} last seen {}",
                pairing.id, pairing.origin, pairing.last_seen
            ),
        );
    }
    for session in &object.sessions {
        push_line(
            &mut out,
            format_args!(
                "session       {} {} {} decisions open",
                session.server_id, session.worktree, session.open_decisions
            ),
        );
    }
    if object.pairing_stalled {
        push_line(
            &mut out,
            format_args!("pairing       stalled: no browser opened the pairing page"),
        );
    }
    out
}

/// The wire name of an enum value.
fn slug(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
