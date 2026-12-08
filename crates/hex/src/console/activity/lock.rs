//! The session's adoption lock: who may push input to one Claude session.

use std::path::Path;
use std::sync::PoisonError;

use crate::console::error::Error;
use crate::console::model::{Registration, SessionLock};
use crate::console::paths;
use crate::console::runfiles::{self, RunFileError};
use crate::console::server::REGISTRATION;

/// Takes the lock of `session_id` for `server_id`: `true` when this server
/// holds it afterwards, `false` when another live server does. The lock of a
/// dead server is replaced; a lock this reader cannot parse is left alone and
/// counts as held.
///
/// # Errors
/// An I/O, mode or path error; the caller runs unbound.
pub(super) fn take(common_dir: &Path, session_id: &str, server_id: &str) -> Result<bool, Error> {
    let path = paths::session_lock_file(common_dir, session_id)?;
    let mine = SessionLock {
        schema_version: 1,
        server_id: server_id.to_owned(),
    };
    // Twice: the holder may remove its lock between our failed create and our read.
    for _ in 0..2 {
        match runfiles::create_json(&path, &mine) {
            Ok(()) => return Ok(true),
            Err(RunFileError::Exists(_)) => {}
            Err(error) => return Err(error.into()),
        }
        match runfiles::read_versioned::<SessionLock>(&path, 1) {
            Ok(held) if held.server_id == server_id => return Ok(true),
            Ok(held) if holder_alive(common_dir, &held.server_id)? => return Ok(false),
            Ok(_) => {
                runfiles::replace_json(&path, &mine)?;
                return Ok(true);
            }
            Err(RunFileError::Missing(_)) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(false)
}

/// Records `session_id` in this server's registration, when it has one.
///
/// # Errors
/// A write error; a missing registration is not an error.
pub(super) fn record_session(
    common_dir: &Path,
    server_id: &str,
    session_id: &str,
) -> Result<(), Error> {
    let path = paths::registration_file(common_dir, server_id)?;
    let _guard = REGISTRATION.lock().unwrap_or_else(PoisonError::into_inner);
    match runfiles::read_versioned::<Registration>(&path, 1) {
        Ok(mut registration) => {
            registration.session_id = Some(session_id.to_owned());
            Ok(runfiles::replace_json(&path, &registration)?)
        }
        Err(RunFileError::Missing(_)) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Whether the server `server_id` still runs. A registration that is gone or
/// unreadable means no; one this reader cannot judge counts as alive, so a
/// takeover never steals from a newer server.
fn holder_alive(common_dir: &Path, server_id: &str) -> Result<bool, Error> {
    let path = paths::registration_file(common_dir, server_id)?;
    match runfiles::read_versioned::<Registration>(&path, 1) {
        Ok(registration) => Ok(pid_alive(registration.pid)),
        Err(RunFileError::Missing(_) | RunFileError::Corrupt { .. }) => Ok(false),
        Err(_) => Ok(true),
    }
}

/// Whether a process with `pid` exists.
#[cfg(unix)]
pub(crate) fn pid_alive(pid: u32) -> bool {
    use rustix::io::Errno;
    use rustix::process::{Pid, test_kill_process};
    let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return false;
    };
    // EPERM: the process exists and belongs to another user.
    match test_kill_process(pid) {
        Ok(()) => true,
        Err(errno) => errno == Errno::PERM,
    }
}

/// Whether a process with `pid` exists.
#[cfg(windows)]
pub(crate) fn pid_alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    // Unreadable process table: treat the holder as alive, as `holder_alive` does on a read error.
    let Ok(mut system) = System::new() else {
        return true;
    };
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), false);
    system.process(pid).is_some()
}

#[cfg(test)]
mod tests {
    use std::sync::{PoisonError, mpsc};
    use std::time::Duration;

    use super::{REGISTRATION, pid_alive, record_session};

    #[test]
    fn record_session_waits_for_the_registration_lock() {
        let common = tempfile::tempdir().expect("a temp dir");
        let path = common.path().to_path_buf();
        let held = REGISTRATION.lock().unwrap_or_else(PoisonError::into_inner);
        let (done, finished) = mpsc::channel();
        let writer = std::thread::spawn(move || {
            let ended = record_session(&path, "server", "session").is_ok();
            done.send(ended).expect("the test waits");
        });
        assert!(
            finished.recv_timeout(Duration::from_millis(200)).is_err(),
            "record_session ran while the registration lock was held"
        );
        drop(held);
        assert_eq!(finished.recv_timeout(Duration::from_secs(10)), Ok(true));
        writer.join().expect("the writer ends");
    }

    #[test]
    fn this_process_is_alive_and_an_absurd_pid_is_not() {
        assert!(pid_alive(std::process::id()));
        assert!(!pid_alive(2_000_000_000));
    }
}
