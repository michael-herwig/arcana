//! `serve`, `start`, `stop` and `version`: the daemon's own life and the
//! numbers it speaks.
//!
//! `start` and `stop` take the daemon client's outcome and print it through
//! the command's own report, so `--json` needs no child process.

use crate::gate::invocation;
use serde_json::json;

use super::report::{Done, Failure, Hint};
use crate::gate_daemon::daemon::{self, Outcome, Stopped};

/// The control protocol range this build speaks.
const PROTOCOL: [u32; 2] = [1, 1];

/// The `api.gate` range this build relays.
const API_GATE: [u32; 2] = [1, 1];

/// The version of the `version --json` object.
const ENVELOPE: u32 = 1;

pub(super) fn version() -> Done {
    let version = env!("CARGO_PKG_VERSION");
    Done::new(
        format!("hex gate {version}\n"),
        json!({
            "version": version,
            "protocol": PROTOCOL,
            "api_gate": API_GATE,
            "envelope": ENVELOPE,
        }),
    )
}

/// Runs the daemon in this process.
pub(super) fn serve(detached: bool) -> Result<(), Failure> {
    daemon::serve(detached).map_err(|error| daemon_failure(&error))
}

pub(super) fn start() -> Result<Done, Failure> {
    let outcome = daemon::start_outcome().map_err(|error| daemon_failure(&error))?;
    let fields = match outcome {
        Outcome::Started(pid) => json!({"outcome": "started", "pid": pid}),
        Outcome::Already(pid) => json!({"outcome": "already", "pid": pid}),
        Outcome::Replaced { old, new } => {
            json!({"outcome": "replaced", "pid": new, "replaced_pid": old})
        }
    };
    Ok(Done::new(format!("{outcome}\n"), fields))
}

pub(super) fn stop() -> Result<Done, Failure> {
    let outcome = daemon::stop_outcome().map_err(|error| daemon_failure(&error))?;
    let fields = match outcome {
        Stopped::Already => json!({"stopped": false, "pid": null}),
        Stopped::Drained(pid) => json!({"stopped": true, "pid": pid}),
    };
    Ok(Done::new(format!("{outcome}\n"), fields))
}

fn daemon_failure(error: &daemon::Error) -> Failure {
    classified(error.class(), &error.to_string())
}

/// `display` as the daemon prints it, with its class split off and a
/// parenthesised reason moved to the end of the message.
fn classified(class: &'static str, display: &str) -> Failure {
    let rest = display.strip_prefix(class).unwrap_or(display);
    let message = match rest
        .strip_prefix(" (")
        .and_then(|tail| tail.split_once("): "))
    {
        Some((reason, message)) => format!("{message} ({reason})"),
        None => rest.strip_prefix(": ").unwrap_or(rest).to_owned(),
    };
    let prefix = invocation::prefix();
    let help = match class {
        "port_in_use" | "port_excluded" => {
            format!("set `port` in gate.toml to a free port, then run `{prefix} start`")
        }
        "config_invalid" => format!("fix gate.toml, then run `{prefix} start`"),
        "state_unusable" => format!("fix the path in the message, then run `{prefix} start`"),
        "state_too_new" => {
            format!(
                "use the release that wrote the state files, or a newer one, then run `{prefix} start`"
            )
        }
        "incompatible" => format!("run `{prefix} stop`, then `{prefix} start`"),
        "conflict" => format!("`{prefix} status` shows the daemon that runs"),
        _ => format!("run `{prefix} start`; the daemon log names what failed"),
    };
    let failure = if class == "conflict" {
        Failure::refused(class, message)
    } else {
        Failure::environment(class, message)
    };
    failure.hinted(Hint::help(help))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daemon_error_keeps_its_class_and_moves_its_reason_to_the_end() {
        let plain = daemon_failure(&daemon::Error::PortInUse(7741));
        assert_eq!((plain.class, plain.exit), ("port_in_use", 3));
        assert!(plain.message.contains("7741"), "{}", plain.message);
        let reasoned = classified(
            "state_unusable",
            "state_unusable (audit_rewind): the log was rewound",
        );
        assert_eq!(reasoned.class, "state_unusable");
        assert_eq!(reasoned.message, "the log was rewound (audit_rewind)");
        let conflict = classified("conflict", "conflict: another hex-gate runs for this user");
        assert_eq!((conflict.class, conflict.exit), ("conflict", 1));
    }
}
