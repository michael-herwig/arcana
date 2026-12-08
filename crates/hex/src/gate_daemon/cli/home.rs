//! The state a command reads without a daemon: the lock, `gate.json`, the
//! trust file, the pin and the audit log, and the one HTTP call a command
//! makes to a running daemon.

use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use crate::gate::audit as gate_audit;
use crate::gate::invocation;
use crate::gate::proto::{self, AuditHead, GateFile};
use crate::gate::trust::{self, Pin, Trust};
use crate::gate::verify::VerifyError;
use crate::paths::{self, Dirs, PathsError};
use sha2::{Digest, Sha256};

use super::report::{Failure, Hint};

/// The most bytes read from a state file or a control answer.
const LIMIT: usize = 256 * 1024;

/// The longest the control listener gets to accept or answer.
const STEP: Duration = Duration::from_secs(5);

/// The user's gate directories, resolved and never created by reading them.
pub(super) struct Home {
    dirs: &'static Dirs,
}

/// What a running daemon answered.
pub(super) struct Answer {
    pub(super) status: u16,
    pub(super) body: Vec<u8>,
}

impl Home {
    pub(super) fn open() -> Result<Self, Failure> {
        paths::dirs()
            .map(|dirs| Self { dirs })
            .map_err(|error| state_failure(&error))
    }

    pub(super) const fn dirs(&self) -> &'static Dirs {
        self.dirs
    }

    pub(super) fn trust_path(&self) -> PathBuf {
        self.dirs.state().join("trust.json")
    }

    pub(super) fn pin_path(&self) -> PathBuf {
        self.dirs.config().join("gate-pin.json")
    }

    /// True while a daemon holds `gate.lock`. Opening the file never creates it.
    pub(super) fn lock_held(&self) -> bool {
        File::options()
            .read(true)
            .write(true)
            .open(self.dirs.run().join("gate.lock"))
            .is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
    }

    /// `gate.json` as the daemon wrote it; `None` when absent or unreadable.
    pub(super) fn gate_file(&self) -> Option<GateFile> {
        let bytes = paths::read_private(&self.dirs.run().join("gate.json"), LIMIT).ok()?;
        proto::from_slice(&bytes).ok()
    }

    fn token(&self) -> Option<String> {
        let bytes = paths::read_private(&self.dirs.run().join("control.token"), 256).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        Some(text.trim().to_owned())
    }

    pub(super) fn trust(&self) -> Result<Trust, VerifyError> {
        trust::load_trust(&self.trust_path())
    }

    pub(super) fn pin(&self) -> Result<Pin, VerifyError> {
        trust::load_pin(&self.pin_path())
    }

    /// The last line of the audit log, hashed as the next line's `prev` is.
    pub(super) fn audit_tail(&self) -> Option<AuditHead> {
        let entries = gate_audit::read(self.dirs.state(), 1, u64::MAX).ok()?;
        let last = entries.last()?;
        Some(AuditHead {
            seq: last.seq,
            head: sha256_hex(&last.raw),
        })
    }

    /// One request to the running daemon's control listener.
    pub(super) fn control(&self, method: &str, path: &str, body: &[u8]) -> Result<Answer, Failure> {
        self.control_within(method, path, body, STEP)
    }

    /// As [`Home::control`], for a route that holds its answer for up to `wait`.
    pub(super) fn control_within(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
        wait: Duration,
    ) -> Result<Answer, Failure> {
        if !self.lock_held() {
            return Err(Failure::unavailable("no daemon runs for this user"));
        }
        let (Some(file), Some(token)) = (self.gate_file(), self.token()) else {
            return Err(Failure::unavailable(
                "a daemon holds the lock but its state files are not readable yet",
            ));
        };
        call(file.control_port, method, path, &token, body, wait).map_err(|reason| {
            Failure::unavailable(format!(
                "the daemon on control port {} did not answer: {reason}",
                file.control_port
            ))
        })
    }
}

/// A state path that failed its checks.
pub(super) fn state_failure(error: &PathsError) -> Failure {
    Failure::environment("state_unusable", error.to_string()).hinted(Hint::help(format!(
        "fix the path in the message, then run `{} start`",
        invocation::prefix()
    )))
}

/// Lower-case hex of the SHA-256 of `bytes`.
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

/// One HTTP/1.1 request to the control listener on the loopback. The daemon
/// answers with a content length and closes, so the reply is read to its end.
fn call(
    port: u16,
    method: &str,
    path: &str,
    token: &str,
    body: &[u8],
    wait: Duration,
) -> Result<Answer, String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, STEP).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(wait))
        .and_then(|()| stream.set_write_timeout(Some(STEP)))
        .map_err(|e| e.to_string())?;
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\
         Authorization: Bearer {token}\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .map_err(|e| e.to_string())?;
    let mut reply = Vec::new();
    (&mut stream)
        .take(LIMIT as u64)
        .read_to_end(&mut reply)
        .map_err(|e| e.to_string())?;
    let split = reply
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| "it sent no HTTP answer".to_owned())?;
    let (head, rest) = reply.split_at(split);
    let status = String::from_utf8_lossy(head)
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| "it sent no HTTP status".to_owned())?;
    Ok(Answer {
        status,
        body: rest.get(4..).unwrap_or_default().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digest_is_lower_case_hex_of_64_characters() {
        let digest = sha256_hex(b"abc");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
