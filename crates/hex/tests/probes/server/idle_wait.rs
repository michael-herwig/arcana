//! `idle-wait --spool <dir> --timeout-s <n>`: the `asyncRewake` waiter of the
//! hook entry. A spool file wakes it with a console frame on stderr and exit 2;
//! a timeout, or a newer waiter on the same spool, ends it with exit 0.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::spool::{rfc3339, take_marker, tick, unix_ms};

const WAKE: u8 = 2;
const QUIET: u8 = 0;

/// Makes this process the current waiter of `spool`; returns its token.
fn register(spool: &Path) -> std::io::Result<String> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    fs::create_dir_all(spool)?;
    let token = format!(
        "{}-{}-{}",
        std::process::id(),
        unix_ms(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    fs::write(spool.join(".waiter"), &token)?;
    Ok(token)
}

/// 64 random bits as 16 hex digits.
fn nonce() -> String {
    format!("{:016x}", RandomState::new().build_hasher().finish())
}

/// The C-3024 comment frame for `marker`, without the record and quote lines
/// that a spool wake does not have.
fn frame(marker: &str, now_ms: u64) -> String {
    let n = nonce();
    let at = rfc3339(i64::try_from(now_ms.div_euclid(1_000)).unwrap_or_default());
    format!(
        "hex console input id=probe-{marker} kind=comment state=new credential=paired at={at}\n\
         Human input, between <<<h-{n} and h-{n}>>>, has credential=paired; credential=link means unverified origin.\n\
         <<<h-{n}\n{marker}\nh-{n}>>>\n\
         Reply tool: hex_comment_reply thread=probe. Acknowledge tool: hex_inbox_ack ids=probe-{marker}.\n"
    )
}

/// Waits as the waiter `token`; returns the exit code and writes any frame to `err`.
fn wait(spool: &Path, token: &str, timeout: Duration, err: &mut impl Write) -> u8 {
    let deadline = Instant::now() + timeout;
    loop {
        let superseded =
            fs::read_to_string(spool.join(".waiter")).is_ok_and(|current| current != token);
        if superseded {
            return QUIET;
        }
        if let Some(marker) = take_marker(spool) {
            let written = err.write_all(frame(&marker, unix_ms()).as_bytes());
            return if written.is_ok() { WAKE } else { QUIET };
        }
        if Instant::now() >= deadline {
            return QUIET;
        }
        tick();
    }
}

pub(crate) fn run(args: &[String]) -> ExitCode {
    let spool = super::flag(args, "--spool");
    let timeout = super::flag(args, "--timeout-s")
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|secs| secs.is_finite() && *secs >= 0.0);
    let (Some(spool), Some(timeout)) = (spool, timeout) else {
        return super::usage(
            "idle-wait needs --spool <dir> and --timeout-s <n>",
            "run `probe-server idle-wait --spool <dir> --timeout-s <n>`",
        );
    };
    let spool = Path::new(spool);
    let token = match register(spool) {
        Ok(token) => token,
        Err(error) => {
            return super::usage(
                &format!("cannot use the spool: {error}"),
                "use a writable --spool",
            );
        }
    };
    ExitCode::from(wait(
        spool,
        &token,
        Duration::from_secs_f64(timeout),
        &mut std::io::stderr(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spool_file_wakes_the_waiter_with_a_frame_and_exit_2() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("w1"), "MARK-7\n").unwrap();
        let token = register(dir.path()).unwrap();
        let mut err = Vec::new();
        assert_eq!(
            wait(dir.path(), &token, Duration::from_secs(5), &mut err),
            2
        );
        let text = String::from_utf8(err).unwrap();
        assert!(
            text.starts_with("hex console input id=probe-MARK-7 kind=comment state=new"),
            "{text}"
        );
        assert_eq!(text.matches("MARK-7\nh-").count(), 1, "{text}");
        let lines: Vec<&str> = text.lines().collect();
        let open = lines.iter().find(|l| l.starts_with("<<<h-")).unwrap();
        let close = lines
            .iter()
            .find(|l| l.ends_with(">>>") && l.starts_with("h-"))
            .unwrap();
        assert_eq!(
            open.trim_start_matches("<<<"),
            close.trim_end_matches(">>>")
        );
        assert!(
            !dir.path().join("w1").exists(),
            "the wake consumes the file"
        );
    }

    #[test]
    fn a_timeout_exits_0_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let token = register(dir.path()).unwrap();
        let mut err = Vec::new();
        assert_eq!(
            wait(dir.path(), &token, Duration::from_millis(100), &mut err),
            0
        );
        assert_eq!(err, Vec::<u8>::new());
    }

    #[test]
    fn a_newer_waiter_ends_the_older_with_exit_0() {
        let dir = tempfile::tempdir().unwrap();
        let old = register(dir.path()).unwrap();
        let spool = dir.path().to_path_buf();
        let older = std::thread::spawn(move || {
            wait(&spool, &old, Duration::from_secs(30), &mut Vec::new())
        });
        let newer = register(dir.path()).unwrap();
        assert_eq!(older.join().unwrap(), 0);
        // The newer waiter still owns the spool and wakes.
        fs::write(dir.path().join("w2"), "M2").unwrap();
        assert_eq!(
            wait(dir.path(), &newer, Duration::from_secs(5), &mut Vec::new()),
            2
        );
    }
}
