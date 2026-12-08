//! Subprocess runner: a deadline, an environment filter and optional stdin.
//!
//! Replaces Python's `subprocess.run(..., timeout=)`: a program that is
//! missing, not executable or too slow becomes a [`Ran`] with the exit codes
//! the spine uses (127, 126, 124), never a panic or an error.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::py::universal_newlines;

/// How long a reader thread may keep a pipe open after the child is gone.
const DRAIN: Duration = Duration::from_secs(1);

/// Environment changes applied on top of the inherited environment.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EnvFilter<'a> {
    /// Variables removed first.
    pub(crate) remove: &'a [&'a str],
    /// Variables set after the removals.
    pub(crate) set: &'a [(&'a str, &'a str)],
}

/// A finished call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ran {
    /// Exit code; the negated signal number when a signal ended the child,
    /// 127 when the program is missing, 126 when it is not executable, 124
    /// when the deadline passed.
    pub(crate) code: i32,
    /// Standard output, lossy UTF-8 with universal newlines.
    pub(crate) stdout: String,
    /// Standard error, same decoding.
    pub(crate) stderr: String,
    /// False when the program could not be started.
    pub(crate) present: bool,
    /// True when the deadline killed the child, or a descendant held a pipe open past it.
    pub(crate) timed_out: bool,
}

impl Ran {
    fn absent(code: i32, stderr: String) -> Self {
        Self {
            code,
            stdout: String::new(),
            stderr,
            present: false,
            timed_out: false,
        }
    }
}

/// Runs `argv` in `cwd` with `env` applied and `stdin` piped in (none: the
/// null device), waiting at most `deadline`.
///
/// On the deadline the child is killed, with its whole process group on Unix
/// so a wrapper script's children release the pipes, and the call answers code
/// 124 with the output read so far. A child that exits while a descendant still
/// holds its stdout or stderr past the deadline is also a timeout. Never panics, whatever the program.
pub(crate) fn run(
    argv: &[&str],
    cwd: Option<&Path>,
    env: EnvFilter<'_>,
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> Ran {
    let Some((program, rest)) = argv.split_first() else {
        return Ran::absent(127, "no program given".to_owned());
    };
    let start = Instant::now();
    let mut command = Command::new(program);
    command
        .args(rest)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    for name in env.remove {
        command.env_remove(name);
    }
    for (name, value) in env.set {
        command.env(name, value);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            return Ran::absent(126, format!("{program}: not executable"));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ran::absent(127, format!("{program}: not found"));
        }
        Err(error) => return Ran::absent(127, format!("{program}: cannot start: {error}")),
    };
    let pid = child.id();
    let input = child.stdin.take();
    let payload = stdin.map(<[u8]>::to_vec);
    // A child that exits without reading its stdin makes the write fail; that is not an error here.
    let writer = std::thread::spawn(move || {
        if let (Some(mut pipe), Some(bytes)) = (input, payload) {
            let _ = pipe.write_all(&bytes);
        }
    });
    let out = child.stdout.take().map(reader);
    let err = child.stderr.take().map(reader);
    let (done_tx, done_rx) = mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let status = child.wait();
        let _ = done_tx.send(());
        status
    });
    let timed_out = done_rx
        .recv_timeout(deadline.saturating_sub(start.elapsed()))
        .is_err();
    if timed_out {
        kill_tree(pid);
    }
    let status = waiter.join().ok().and_then(Result::ok);
    // After a kill the pipes close at once; after a normal exit a leaked
    // grandchild may hold them, so the read is bounded.
    let patience = if timed_out {
        DRAIN
    } else {
        deadline.saturating_sub(start.elapsed()).max(DRAIN)
    };
    // One deadline for both pipes, so a stuck pair costs `patience` once.
    let drain_end = Instant::now() + patience;
    let (stdout, out_eof) = collect(out, drain_end);
    let (stderr, err_eof) = collect(err, drain_end);
    // A pipe still open past the deadline is Python's `communicate(timeout)` raising `TimeoutExpired`.
    let timed_out = timed_out || !(out_eof && err_eof);
    // The writer ends when the child closes its stdin or exits.
    drop(writer);
    let code = if timed_out {
        124
    } else {
        status.map_or(-1, exit_code)
    };
    let stderr = if timed_out {
        let seconds = deadline.as_secs_f64();
        format!("{program}: timed out after {seconds}s")
    } else {
        stderr
    };
    Ran {
        code,
        stdout,
        stderr,
        present: true,
        timed_out,
    }
}

/// Reads a pipe to its end on its own thread.
fn reader<R: Read + Send + 'static>(mut pipe: R) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // A read error ends the stream; whatever arrived is the output.
        let _ = pipe.read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    rx
}

/// The decoded output and whether the pipe reached EOF by `end`.
fn collect(pipe: Option<mpsc::Receiver<Vec<u8>>>, end: Instant) -> (String, bool) {
    let Some(rx) = pipe else {
        return (String::new(), true);
    };
    match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        Ok(bytes) => (universal_newlines(&String::from_utf8_lossy(&bytes)), true),
        // A reader that died without sending ended its stream: that is EOF, not a stuck pipe.
        Err(mpsc::RecvTimeoutError::Disconnected) => (String::new(), true),
        Err(mpsc::RecvTimeoutError::Timeout) => (String::new(), false),
    }
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return -signal;
    }
    status.code().unwrap_or(-1)
}

/// Kills the child's process group (Unix) or the child itself.
fn kill_tree(pid: u32) {
    #[cfg(unix)]
    if let Some(pid) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        // The group may already be gone; that is the goal.
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    #[cfg(not(unix))]
    {
        // shortcut: Windows kills the child only; a grandchild holding the pipes ends the read at its bound.
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);
    const NO_ENV: EnvFilter<'static> = EnvFilter {
        remove: &[],
        set: &[],
    };

    #[test]
    fn captures_output_and_the_exit_code() {
        let ran = run(
            &["sh", "-c", "printf 'a\\r\\nb'; echo err >&2; exit 3"],
            None,
            NO_ENV,
            None,
            10 * SECOND,
        );
        assert_eq!(ran.code, 3);
        assert_eq!(ran.stdout, "a\nb");
        assert_eq!(ran.stderr, "err\n");
        assert!(ran.present && !ran.timed_out);
    }

    #[test]
    fn a_missing_program_is_127_and_absent() {
        let ran = run(&["no-such-program-xyz"], None, NO_ENV, None, SECOND);
        assert_eq!((ran.code, ran.present, ran.timed_out), (127, false, false));
        assert_eq!(ran.stderr, "no-such-program-xyz: not found");
    }

    #[cfg(unix)]
    #[test]
    fn a_non_executable_file_is_126_and_absent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("plain");
        std::fs::write(&file, "#!/bin/sh\n").expect("write");
        let program = file.to_str().expect("utf-8 path");
        let ran = run(&[program], None, NO_ENV, None, SECOND);
        assert_eq!((ran.code, ran.present), (126, false));
        assert!(ran.stderr.ends_with(": not executable"), "{}", ran.stderr);
    }

    #[test]
    fn an_empty_argv_does_not_panic() {
        assert_eq!(run(&[], None, NO_ENV, None, SECOND).code, 127);
    }

    #[test]
    fn stdin_cwd_and_the_environment_filter_reach_the_child() {
        let dir = tempfile::tempdir().expect("tempdir");
        let env = EnvFilter {
            // Not HOME: Git for Windows' sh re-derives it at startup. cargo sets this one.
            remove: &["CARGO_PKG_NAME"],
            set: &[("HEX_PROC_TEST", "yes")],
        };
        let ran = run(
            &[
                "sh",
                "-c",
                "cat; echo \"${HEX_PROC_TEST}:${CARGO_PKG_NAME-unset}\"; echo here > marker",
            ],
            Some(dir.path()),
            env,
            Some(b"in\n"),
            10 * SECOND,
        );
        assert_eq!(ran.stdout, "in\nyes:unset\n");
        assert!(
            dir.path().join("marker").is_file(),
            "the child ran in the directory"
        );
    }

    #[test]
    fn a_child_that_ignores_stdin_is_not_an_error() {
        let big = vec![b'x'; 1 << 20];
        let ran = run(&["true"], None, NO_ENV, Some(&big), 10 * SECOND);
        assert_eq!((ran.code, ran.timed_out), (0, false));
    }

    #[cfg(unix)]
    #[test]
    fn a_sleeping_child_is_killed_at_its_deadline() {
        let start = Instant::now();
        let ran = run(
            &["sleep", "30"],
            None,
            NO_ENV,
            None,
            Duration::from_millis(300),
        );
        assert!(ran.timed_out && ran.present);
        assert_eq!(ran.code, 124);
        assert!(
            ran.stderr.starts_with("sleep: timed out after "),
            "{}",
            ran.stderr
        );
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_whole_process_group_dies_so_the_pipes_close() {
        let start = Instant::now();
        let ran = run(
            &["sh", "-c", "echo before; sleep 30 & wait"],
            None,
            NO_ENV,
            None,
            Duration::from_millis(500),
        );
        assert!(ran.timed_out);
        assert_eq!(ran.stdout, "before\n");
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_held_by_a_leaked_descendant_is_a_timeout() {
        let start = Instant::now();
        let ran = run(
            &["sh", "-c", "echo x; sleep 30 &"],
            None,
            NO_ENV,
            None,
            Duration::from_millis(300),
        );
        assert!(ran.timed_out && ran.present);
        assert_eq!(ran.code, 124);
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_signal_is_a_negative_code() {
        let ran = run(
            &["sh", "-c", "kill -TERM $$"],
            None,
            NO_ENV,
            None,
            10 * SECOND,
        );
        assert_eq!(ran.code, -15);
    }
}
