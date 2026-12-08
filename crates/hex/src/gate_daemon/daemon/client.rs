//! `start` and `stop`: finding the daemon through its lock and `gate.json`,
//! settling version skew, spawning it detached and draining it.
//!
//! The lock is the truth and `gate.json` a note about it: a `gate.json`
//! whose lock is free is a crashed daemon's, and `start` ignores it.

use std::fmt;
use std::fs::{self, TryLockError};
use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::gate::envelope::{self, TYPE_HELLO};
use crate::gate::proto::{self, GateFile, HelloBody, KeyState};
use crate::gate::trust;
use crate::paths::{self, Dirs};
use ed25519_dalek::Signature;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{Instant, sleep, timeout};

use super::knobs::{Knobs, version_key};
use super::{Error, log_file, prepared, random_hex, read_state, run_file};
use crate::gate::proto::GateState as Lifecycle;

const DRAIN: &str = "/control/v1/drain";

/// How long `start` waits for a new daemon to name itself and answer.
const READY: Duration = Duration::from_secs(5);

/// How long `start` and `stop` wait for a drained daemon to release its lock.
const RELEASE: Duration = Duration::from_secs(10);

/// The longest one request to the control listener takes.
const STEP: Duration = Duration::from_secs(5);

/// How far a hello's issue time may lie from this clock, in seconds.
const MAX_SKEW_SECS: u64 = 60;

/// How often a wait looks again.
const POLL: Duration = Duration::from_millis(25);

/// The most bytes read from a control answer or `gate.json`.
const LIMIT: usize = 256 * 1024;

/// How many times `start` looks again when a daemon it just spawned lost the lock to another.
const ATTEMPTS: u8 = 3;

/// What `start` found or did. [`Display`](fmt::Display) is the line the
/// command prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No daemon ran; this one was started.
    Started(u32),
    /// A daemon of this version or newer already ran.
    Already(u32),
    /// An older daemon was drained and this one took its place.
    Replaced {
        /// The pid of the daemon that was drained.
        old: u32,
        /// The pid of its successor.
        new: u32,
    },
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Started(pid) => write!(f, "started (pid {pid})"),
            Self::Already(pid) => write!(f, "already running (pid {pid})"),
            Self::Replaced { old, new } => write!(f, "replaced the daemon {old} with {new}"),
        }
    }
}

/// What `stop` found or did. [`Display`](fmt::Display) is the line the
/// command prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// No daemon ran.
    Already,
    /// The daemon with this pid drained and released its lock.
    Drained(u32),
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Already => f.write_str("already stopped"),
            Self::Drained(pid) => write!(f, "stopped (pid {pid})"),
        }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, Error> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Error::unavailable(format!("cannot start the runtime: {error}")))
}

/// Starts the daemon detached, or finds the one that runs, and returns once
/// it is ready and what happened. Prints nothing.
///
/// # Errors
/// [`Error`] when no daemon becomes ready, or the running one speaks a
/// protocol this build does not.
pub fn start_outcome() -> Result<Outcome, Error> {
    let knobs = Knobs::from_env();
    let dirs = prepared()?;
    runtime()?.block_on(start_with(dirs, &knobs))
}

/// Asks the running daemon to drain and says what it found; no daemon
/// running is not a failure. Prints nothing.
///
/// # Errors
/// [`Error`] when the daemon cannot be reached or does not drain.
pub fn stop_outcome() -> Result<Stopped, Error> {
    let dirs = prepared()?;
    runtime()?.block_on(async {
        let Some(file) = find(dirs).await? else {
            return Ok(Stopped::Already);
        };
        drain(dirs, &file).await?;
        wait_free(dirs).await?;
        Ok(Stopped::Drained(file.pid))
    })
}

async fn start_with(dirs: &Dirs, knobs: &Knobs) -> Result<Outcome, Error> {
    for _ in 0..ATTEMPTS {
        match find(dirs).await? {
            Some(running) => {
                if version_key(&running.version) >= version_key(&knobs.version) {
                    let wanted = knobs.protocol[1];
                    let [min, max] = running.protocol;
                    if wanted < min || wanted > max {
                        return Err(Error::Incompatible {
                            daemon: running.version,
                            range: running.protocol,
                            wanted,
                        });
                    }
                    verify_hello(dirs, &running).await?;
                    return Ok(Outcome::Already(running.pid));
                }
                drain(dirs, &running).await?;
                wait_free(dirs).await?;
                if let Some(file) = spawn(dirs).await? {
                    return Ok(Outcome::Replaced {
                        old: running.pid,
                        new: file.pid,
                    });
                }
            }
            None => {
                if let Some(file) = spawn(dirs).await? {
                    return Ok(Outcome::Started(file.pid));
                }
            }
        }
    }
    Err(Error::unavailable(
        "another daemon took the lock each time this one tried to start",
    ))
}

/// True when no daemon holds `gate.lock`.
fn lock_is_free(dirs: &Dirs) -> Result<bool, Error> {
    let path = run_file(dirs, "gate.lock");
    let file = paths::open_append(&path).map_err(|error| Error::state(&error))?;
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => {
            Err(Error::unavailable(format!("{}: {error}", path.display())))
        }
    }
}

/// `gate.json` as the running daemon wrote it; `None` when it is missing or
/// does not parse.
fn read_gate(dirs: &Dirs) -> Result<Option<GateFile>, Error> {
    let Some(bytes) = read_state(&run_file(dirs, "gate.json"), LIMIT)? else {
        return Ok(None);
    };
    if let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(&bytes)
        && fields
            .get("schema_version")
            .and_then(Value::as_u64)
            .is_some_and(|version| version > 1)
    {
        let writer = fields
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        return Err(Error::StateTooNew { writer });
    }
    Ok(proto::from_slice(&bytes).ok())
}

/// The running daemon, or `None` when the lock is free. A lock held by a
/// daemon that has not written `gate.json` yet is waited for.
async fn find(dirs: &Dirs) -> Result<Option<GateFile>, Error> {
    let deadline = Instant::now() + READY;
    loop {
        if lock_is_free(dirs)? {
            return Ok(None);
        }
        if let Some(file) = read_gate(dirs)? {
            if file.state == Lifecycle::Draining {
                wait_free(dirs).await?;
                return Ok(None);
            }
            return Ok(Some(file));
        }
        if Instant::now() >= deadline {
            return Err(Error::Unavailable(format!(
                "a daemon holds the lock but wrote no gate.json; see {}",
                log_file(dirs).display()
            )));
        }
        sleep(POLL).await;
    }
}

async fn wait_free(dirs: &Dirs) -> Result<(), Error> {
    let deadline = Instant::now() + RELEASE;
    while !lock_is_free(dirs)? {
        if Instant::now() >= deadline {
            return Err(Error::unavailable(format!(
                "the daemon did not release its lock within {} s",
                RELEASE.as_secs()
            )));
        }
        sleep(POLL).await;
    }
    Ok(())
}

async fn drain(dirs: &Dirs, file: &GateFile) -> Result<(), Error> {
    let token = read_state(&run_file(dirs, "control.token"), 256)?
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or_else(|| Error::unavailable("the control token is missing"))?;
    let (status, _) = call(file.control_port, "POST", DRAIN, Some(&token), b"{}").await?;
    if status == 200 {
        Ok(())
    } else {
        Err(Error::unavailable(format!(
            "the daemon {} answered the drain with {status}",
            file.pid
        )))
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Asks the daemon for a signed `hello` with a fresh nonce and checks it
/// against the trust file and the pin. A daemon without a key cannot answer,
/// so it is taken as it is.
async fn verify_hello(dirs: &Dirs, file: &GateFile) -> Result<(), Error> {
    if file.key == KeyState::Missing {
        return Ok(());
    }
    let nonce = random_hex(16)?;
    let path = format!("/control/v1/hello?nonce={nonce}");
    let (status, body) = call(file.control_port, "GET", &path, None, b"").await?;
    if status != 200 {
        return Err(Error::unavailable(format!("hello answered {status}")));
    }
    let refused = |what: &dyn fmt::Display| {
        Error::unavailable(format!("the daemon's hello was refused: {what}"))
    };
    let trust = trust::load_trust(&dirs.state().join("trust.json")).map_err(|e| refused(&e))?;
    let pin = trust::load_pin(&dirs.config().join("gate-pin.json")).map_err(|e| refused(&e))?;
    // `crate::gate::verify` reads consent and input bodies only, so the hello's
    // signature is checked here against the one key the pin names.
    let wrapper = envelope::parse(&body).map_err(|e| refused(&e))?;
    let key = trust
        .active()
        .filter(|key| key.kid == pin.kid && key.kid == wrapper.keyid)
        .filter(|key| key.kid == trust::kid_of(&key.public))
        .ok_or_else(|| refused(&"the key is not the pinned one"))?;
    if wrapper.payload_type != TYPE_HELLO {
        return Err(refused(&"it is not a hello"));
    }
    let signature = Signature::from_slice(&wrapper.sig).map_err(|e| refused(&e))?;
    key.public
        .verify_strict(&pae(&wrapper.payload_type, &wrapper.payload), &signature)
        .map_err(|e| refused(&e))?;
    let hello: HelloBody = proto::from_slice(&wrapper.payload).map_err(|e| refused(&e))?;
    let fresh = hello.iat.abs_diff(unix_seconds()) <= MAX_SKEW_SECS;
    if !fresh
        || hello.nonce != nonce
        || hello.pid != file.pid
        || Some(&hello.kid) != file.kid.as_ref()
    {
        return Err(refused(&"it names another daemon or another time"));
    }
    Ok(())
}

/// The DSSE pre-authentication encoding of a payload.
fn pae(payload_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// One HTTP/1.1 request to the control listener on loopback: the status and
/// the body. The daemon answers with a content length, so nothing else is read.
async fn call(
    port: u16,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: &[u8],
) -> Result<(u16, Vec<u8>), Error> {
    let exchange = async {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        let auth = bearer.map_or_else(String::new, |token| {
            format!("Authorization: Bearer {token}\r\n")
        });
        // One write: a body that trails the head can reach a daemon that has
        // answered and closed already, and the reset it draws can destroy the
        // answer before it is read.
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n",
            body.len()
        )
        .into_bytes();
        request.extend_from_slice(body);
        stream.write_all(&request).await?;
        let mut reply = Vec::new();
        stream.take(LIMIT as u64).read_to_end(&mut reply).await?;
        Ok::<_, io::Error>(reply)
    };
    let reply = timeout(STEP, exchange)
        .await
        .map_err(|_| Error::unavailable(format!("the daemon on port {port} did not answer")))?
        .map_err(|error| Error::unavailable(format!("the daemon on port {port}: {error}")))?;
    let bad = || Error::unavailable(format!("the daemon on port {port} sent no HTTP answer"));
    let split = reply
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(bad)?;
    let (head, rest) = reply.split_at(split);
    let head = String::from_utf8_lossy(head);
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(bad)?;
    Ok((status, rest.get(4..).unwrap_or_default().to_vec()))
}

/// Spawns `hex gate serve --detached` and waits for it to name itself in `gate.json`
/// and answer a verified hello. `None` when the new process lost the lock to
/// another daemon, which the caller then finds.
async fn spawn(dirs: &Dirs) -> Result<Option<GateFile>, Error> {
    let log = log_file(dirs);
    let offset = fs::metadata(&log).map_or(0, |meta| meta.len());
    let exe = std::env::current_exe()
        .map_err(|error| Error::unavailable(format!("cannot find the hex binary: {error}")))?;
    let mut child = spawn_detached(&exe)
        .map_err(|error| Error::unavailable(format!("cannot start {}: {error}", exe.display())))?;
    let deadline = Instant::now() + READY;
    loop {
        if let Some(file) = read_gate(dirs)?.filter(|file| file.pid == child.id()) {
            verify_hello(dirs, &file).await?;
            return Ok(Some(file));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !lock_is_free(dirs)? {
                    return Ok(None);
                }
                return Err(failure(&log, offset, &status.to_string()));
            }
            Ok(None) => {}
            Err(error) => {
                return Err(Error::unavailable(format!(
                    "cannot watch the daemon: {error}"
                )));
            }
        }
        if Instant::now() >= deadline {
            return Err(Error::Unavailable(format!(
                "the daemon was not ready within {} s; see {}",
                READY.as_secs(),
                log.display()
            )));
        }
        sleep(POLL).await;
    }
}

/// The error a daemon that ended before it was ready logged, or a general
/// one naming the log.
fn failure(log: &Path, offset: u64, status: &str) -> Error {
    let text = fs::read(log).unwrap_or_default();
    let from = usize::try_from(offset)
        .ok()
        .filter(|from| *from <= text.len());
    let fresh = String::from_utf8_lossy(text.get(from.unwrap_or(0)..).unwrap_or_default());
    let reported = fresh
        .lines()
        .rev()
        .filter_map(|line| line.split_once(" ERROR ")?.1.split_once(": "))
        .find_map(|(_, rest)| rest.rsplit_once(" class="));
    if let Some((message, class)) = reported {
        let class = known_class(class.trim());
        let message = message
            .strip_prefix(&format!("{class}: "))
            .unwrap_or(message);
        return Error::Reported {
            class,
            message: message.to_owned(),
        };
    }
    Error::Unavailable(format!(
        "the daemon ended ({status}) before it was ready; see {}",
        log.display()
    ))
}

/// The class names a daemon reports, as static names.
fn known_class(class: &str) -> &'static str {
    [
        "port_in_use",
        "port_excluded",
        "state_unusable",
        "state_too_new",
        "config_invalid",
    ]
    .into_iter()
    .find(|known| *known == class)
    .unwrap_or("unavailable")
}

/// Unix: the child calls `setsid` first, so no process group is set here.
#[cfg(unix)]
fn spawn_detached(exe: &Path) -> io::Result<Child> {
    detached_command(exe).spawn()
}

/// Windows: a new process group, no console and a job breakaway, which
/// `ERROR_ACCESS_DENIED` refuses when the parent's job forbids it; the retry
/// goes without the breakaway.
#[cfg(windows)]
fn spawn_detached(exe: &Path) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;

    const DETACHED: u32 = 0x8 | 0x200;
    const BREAKAWAY: u32 = 0x0100_0000;
    const ERROR_ACCESS_DENIED: i32 = 5;
    // Without this the daemon inherits our stdout pipe, and a caller reading it waits for the daemon's exit.
    hex_winproc::keep_std_handles_from_children()?;
    match detached_command(exe)
        .creation_flags(DETACHED | BREAKAWAY)
        .spawn()
    {
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {
            detached_command(exe).creation_flags(DETACHED).spawn()
        }
        other => other,
    }
}

fn detached_command(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .args(["gate", "serve", "--detached"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_printed_lines_are_the_outcomes_displayed() {
        assert_eq!(Outcome::Started(7).to_string(), "started (pid 7)");
        assert_eq!(Outcome::Already(7).to_string(), "already running (pid 7)");
        assert_eq!(
            Outcome::Replaced { old: 7, new: 9 }.to_string(),
            "replaced the daemon 7 with 9"
        );
        assert_eq!(Stopped::Already.to_string(), "already stopped");
        assert_eq!(Stopped::Drained(7).to_string(), "stopped (pid 7)");
    }
}
