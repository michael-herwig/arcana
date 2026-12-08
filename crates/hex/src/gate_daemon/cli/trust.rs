//! `trust accept` and `key reset`: the two acts that change which key a
//! verifier trusts. Both refuse before they read more than they must and
//! before they create anything.

use crate::gate::invocation;
use crate::gate::trust::Trust;
use crate::gate::verify::VerifyError;
use clap::Args;
use serde_json::{Value, json};

use super::home::{Home, state_failure};
use super::report::{Done, Failure, Hint};
use crate::gate_daemon::sign::{self, SignError};

/// A key id: the first 16 bytes of a hash as 32 lower-case hex digits.
pub(super) fn kid(text: &str) -> Result<String, String> {
    let well_formed =
        text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if well_formed {
        Ok(text.to_owned())
    } else {
        Err("a key id is 32 lower-case hex digits".to_owned())
    }
}

/// Arguments of `trust accept`.
#[derive(Debug, Args)]
pub(super) struct Accept {
    /// The key id to pin, as `status` shows it.
    #[arg(value_name = "KID", value_parser = kid)]
    kid: String,
    /// Show what would be written and write nothing.
    #[arg(long)]
    dry_run: bool,
    /// Write the pin after comparing the key id with `status`.
    #[arg(long)]
    force: bool,
}

/// Arguments of `key reset`.
#[derive(Debug, Args)]
pub(super) struct Reset {
    /// The key id being replaced, as `status` shows it.
    #[arg(long, value_name = "KID", value_parser = kid)]
    confirm: Option<String>,
    /// Show what would change and change nothing.
    #[arg(long)]
    dry_run: bool,
}

/// The active key's id; a loaded trust file always has exactly one.
fn active_kid(trust: &Trust) -> String {
    trust
        .active()
        .map_or_else(String::new, |key| key.kid.clone())
}

fn status_command() -> String {
    format!("{} status", invocation::prefix())
}

/// The trust file, or why this command cannot go on.
fn load(home: &Home) -> Result<Trust, Failure> {
    home.trust().map_err(|error| match error {
        VerifyError::TrustMissing => Failure::unavailable(
            "there is no trust file yet: the daemon writes it at its first start",
        ),
        _ => Failure::environment("state_unusable", "the trust file breaks a trust rule").hinted(
            Hint::help(format!(
                "fix or remove the trust file, then run `{} start`",
                invocation::prefix()
            )),
        ),
    })
}

fn sign_failure(error: SignError) -> Failure {
    match error {
        SignError::Confirm => Failure::refused("policy", "the key id is not the active key's")
            .hinted(Hint::Refusal {
                attempt: status_command(),
                override_with: None,
            }),
        SignError::NoTrust => Failure::unavailable(
            "there is no trust file yet: the daemon writes it at its first start",
        ),
        SignError::Paths(error) => state_failure(&error),
        SignError::Random(error) => Failure::unavailable(error.to_string()),
        other @ (SignError::Io { .. } | SignError::Invalid { .. }) => {
            Failure::environment("state_unusable", other.to_string()).hinted(Hint::help(format!(
                "fix the path in the message, then run `{} status`",
                invocation::prefix()
            )))
        }
    }
}

pub(super) fn accept(home: &Home, args: &Accept) -> Result<Done, Failure> {
    let prefix = invocation::prefix();
    if !args.force {
        return Err(Failure::refused(
            "policy",
            "trust accept writes the pin every verifier trusts: compare the key id with status, then pass --force",
        )
        .hinted(Hint::Refusal {
            attempt: status_command(),
            override_with: Some(format!("{prefix} trust accept {} --force", args.kid)),
        }));
    }
    let trust = load(home)?;
    let active = active_kid(&trust);
    if active != args.kid {
        return Err(Failure::refused(
            "policy",
            format!("the active key is {active}, not {}", args.kid),
        )
        .hinted(Hint::Refusal {
            attempt: status_command(),
            override_with: None,
        }));
    }
    let fields =
        |dry_run: bool| json!({"kid": args.kid, "trust_seq": trust.seq, "dry_run": dry_run});
    if args.dry_run {
        let text = format!(
            "would pin key {} at trust seq {}; nothing was written\n",
            args.kid, trust.seq
        );
        return Ok(Done::new(text, fields(true)));
    }
    home.dirs()
        .prepare()
        .map_err(|error| state_failure(&error))?;
    sign::accept(home.dirs(), &args.kid).map_err(sign_failure)?;
    let text = format!("pinned key {} at trust seq {}\n", args.kid, trust.seq);
    Ok(Done::new(text, fields(false)))
}

pub(super) fn reset(home: &Home, args: &Reset) -> Result<Done, Failure> {
    let trust = load(home)?;
    let active = active_kid(&trust);
    if args.confirm.as_deref() != Some(active.as_str()) {
        let message = if args.confirm.is_some() {
            "the confirmation is not the active key id"
        } else {
            "key reset revokes the signing key and makes a new one: confirm the active key id"
        };
        return Err(Failure::refused("policy", message).hinted(Hint::Refusal {
            attempt: status_command(),
            override_with: Some(format!(
                "{} key reset --confirm={active}",
                invocation::prefix()
            )),
        }));
    }
    if args.dry_run {
        let next = trust.seq + 1;
        let text = format!(
            "would revoke key {active} and make a new key at trust seq {next}; nothing was changed\n"
        );
        let fields =
            json!({"old_kid": active, "kid": Value::Null, "trust_seq": next, "dry_run": true});
        return Ok(Done::new(text, fields));
    }
    if home.lock_held() {
        through_daemon(home, &active)?;
    } else {
        home.dirs()
            .prepare()
            .map_err(|error| state_failure(&error))?;
        sign::reset(home.dirs(), &active).map_err(sign_failure)?;
    }
    let after = load(home)?;
    let fresh = active_kid(&after);
    let text = format!(
        "revoked key {active}; the new key is {fresh} at trust seq {}\n",
        after.seq
    );
    let fields = json!({"old_kid": active, "kid": fresh, "trust_seq": after.seq, "dry_run": false});
    Ok(Done::new(text, fields))
}

/// A running daemon holds the key in memory, so it makes the new one.
fn through_daemon(home: &Home, confirm: &str) -> Result<(), Failure> {
    let body = json!({"confirm": confirm}).to_string();
    let answer = home.control("POST", "/control/v1/key/reset", body.as_bytes())?;
    match answer.status {
        200 => Ok(()),
        409 => Err(Failure::refused(
            "policy",
            "the daemon refused: the confirmation is not its active key",
        )),
        other => Err(Failure::unavailable(format!(
            "the daemon answered the key reset with {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_id_is_32_lower_case_hex_digits() {
        assert!(kid(&"0".repeat(32)).is_ok());
        for bad in ["", "abc", &"A".repeat(32), &"g".repeat(32), &"0".repeat(33)] {
            assert!(kid(bad).is_err(), "{bad:?}");
        }
    }
}
