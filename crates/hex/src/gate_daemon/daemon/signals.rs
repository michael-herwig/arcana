//! SIGTERM, SIGINT and Ctrl-C end the daemon the way any signal would, after
//! a drain: the process re-raises the signal it was sent, so its parent sees
//! it die by that signal.
//!
//! Unix blocks the two signals in every thread and waits for them on one
//! thread of its own. No handler is installed, so the default action is
//! still in place when the drain is done and the re-raise has something to do.

use tokio::sync::mpsc;

use super::Error;
use super::run::Reason;

#[cfg(unix)]
pub(super) use nix::sys::signal::Signal as Caught;

/// A console event that asked the daemon to stop; Windows has no signal to re-raise.
#[cfg(not(unix))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Caught;

/// Blocks the signals in this thread, and so in every thread started after
/// it, and starts the thread that waits for them. Runs before the runtime
/// exists. A signal that arrives before the daemon serves waits in the
/// channel until it does.
#[cfg(unix)]
pub(super) fn install(trigger: mpsc::Sender<Reason>) -> Result<(), Error> {
    use nix::sys::signal::{SigSet, Signal};

    let mut set = SigSet::empty();
    set.add(Signal::SIGTERM);
    set.add(Signal::SIGINT);
    set.thread_block()
        .map_err(|error| Error::unavailable(format!("cannot block signals: {error}")))?;
    std::thread::Builder::new()
        .name("hex-gate-signals".to_owned())
        .spawn(move || {
            // A second signal during the drain finds nobody listening and is dropped.
            while let Ok(signal) = set.wait() {
                if trigger.blocking_send(Reason::Signal(signal)).is_err() {
                    break;
                }
            }
        })
        .map(drop)
        .map_err(|error| Error::unavailable(format!("cannot watch signals: {error}")))
}

#[cfg(not(unix))]
pub(super) fn install(trigger: mpsc::Sender<Reason>) -> Result<(), Error> {
    let _ = trigger;
    Ok(())
}

/// Windows delivers Ctrl-C, Ctrl-Break, close and shutdown as console
/// events; each becomes a [`Reason::Signal`]. Runs inside the runtime.
#[cfg(not(unix))]
pub(super) fn watch(tasks: &mut tokio::task::JoinSet<()>, trigger: mpsc::Sender<Reason>) {
    use tokio::signal::windows;

    tasks.spawn(async move {
        let (Ok(mut c), Ok(mut brk), Ok(mut close), Ok(mut shutdown)) = (
            windows::ctrl_c(),
            windows::ctrl_break(),
            windows::ctrl_close(),
            windows::ctrl_shutdown(),
        ) else {
            return;
        };
        tokio::select! {
            _ = c.recv() => {}
            _ = brk.recv() => {}
            _ = close.recv() => {}
            _ = shutdown.recv() => {}
        }
        // A closed channel means the daemon is already draining.
        let _ = trigger.send(Reason::Signal(Caught)).await;
    });
}

#[cfg(unix)]
pub(super) fn watch(_tasks: &mut tokio::task::JoinSet<()>, _trigger: mpsc::Sender<Reason>) {}

/// Ends the process by `signal`: it is raised while blocked, then unblocked,
/// so the default action runs in this thread and no other thread takes it.
#[cfg(unix)]
pub(super) fn re_raise(signal: Caught) {
    use nix::sys::signal::{SigSet, raise};

    let mut set = SigSet::empty();
    set.add(signal);
    // Raising fails only for an invalid signal; unblocking then changes nothing either.
    let _ = raise(signal);
    let _ = set.thread_unblock();
}

#[cfg(not(unix))]
pub(super) fn re_raise(_signal: Caught) {}
