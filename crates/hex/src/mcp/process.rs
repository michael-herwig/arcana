//! What `hex mcp` knows of the processes around it: its ancestry for the
//! registration, and the end of its parent. Every wrapper here is safe code,
//! because the crate forbids `unsafe`.

use std::time::Duration;

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::console::model::Ancestor;

/// How many ancestors a registration lists.
const ANCESTORS: usize = 8;

/// How often the parent is looked at where no event reports its death.
const PARENT_CHECK: Duration = Duration::from_secs(2);

/// The process id of this process's parent; 0 when it has none or cannot be read.
#[cfg(unix)]
#[must_use]
pub(crate) fn parent_pid() -> u32 {
    std::os::unix::process::parent_id()
}

/// The process id of this process's parent; 0 when it has none or cannot be read.
#[cfg(windows)]
#[must_use]
pub(crate) fn parent_pid() -> u32 {
    use sysinfo::{ProcessesToUpdate, System, get_current_pid};
    let Ok(me) = get_current_pid() else { return 0 };
    let Ok(mut system) = System::new() else {
        return 0;
    };
    system.refresh_processes(ProcessesToUpdate::Some(&[me]), false);
    system
        .process(me)
        .and_then(sysinfo::Process::parent)
        .map_or(0, sysinfo::Pid::as_u32)
}

/// Asks the kernel to signal this process when its parent dies (Linux
/// `PR_SET_PDEATHSIG`); `SIGTERM` is handled, so the shutdown is clean.
/// Other platforms report the death through [`watch_parent`].
pub(crate) fn die_with_parent() {
    #[cfg(target_os = "linux")]
    if let Err(error) = nix::sys::prctl::set_pdeathsig(nix::sys::signal::Signal::SIGTERM) {
        tracing::warn!(%error, "the parent-death signal could not be set");
    }
}

/// Cancels `cancel` once the parent that started this process is gone: an
/// event where the platform has one, and a check every 2 s everywhere.
/// A blocked event wait cannot be cancelled and ends with the process.
pub(crate) fn watch_parent(parent: u32, cancel: &CancellationToken, tasks: &mut JoinSet<()>) {
    if parent == 0 {
        return;
    }
    #[cfg(any(target_os = "macos", windows))]
    {
        let cancel = cancel.clone();
        // Detached: the wait has no cancel point, and the process exit ends it.
        drop(tokio::task::spawn_blocking(move || {
            exit_event::wait(parent);
            cancel.cancel();
        }));
    }
    let cancel = cancel.clone();
    tasks.spawn(async move {
        let mut tick = tokio::time::interval(PARENT_CHECK);
        loop {
            tokio::select! {
                () = cancel.cancelled() => return,
                _ = tick.tick() => {
                    if parent_changed(parent) {
                        cancel.cancel();
                        return;
                    }
                }
            }
        }
    });
}

/// Whether the parent recorded at start is gone: a new parent id on Unix
/// (the process was handed to another), no such process on Windows.
#[cfg(unix)]
fn parent_changed(initial: u32) -> bool {
    parent_pid() != initial
}

#[cfg(windows)]
fn parent_changed(initial: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let pid = Pid::from_u32(initial);
    // Unreadable process table: no evidence the parent is gone.
    let Ok(mut system) = System::new() else {
        return false;
    };
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), false);
    system.process(pid).is_none()
}

/// Blocks until the process `pid` exits (kqueue `NOTE_EXIT`).
#[cfg(target_os = "macos")]
mod exit_event {
    use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};

    pub(super) fn wait(pid: u32) {
        let Ok(queue) = Kqueue::new() else { return };
        let watch = KEvent::new(
            pid as usize,
            EventFilter::EVFILT_PROC,
            EvFlags::EV_ADD | EvFlags::EV_ONESHOT,
            FilterFlag::NOTE_EXIT,
            0,
            0,
        );
        let mut seen = [watch];
        // A process that is already gone fails the registration; both end the wait.
        let _ = queue.kevent(&[watch], &mut seen, None);
    }
}

/// Blocks until the process `pid` exits (`sysinfo`'s safe handle wait).
#[cfg(windows)]
mod exit_event {
    use sysinfo::{Pid, ProcessesToUpdate, System};

    pub(super) fn wait(pid: u32) {
        let pid = Pid::from_u32(pid);
        let Ok(mut system) = System::new() else {
            return;
        };
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), false);
        if let Some(process) = system.process(pid) {
            let _ = process.wait();
        }
    }
}

/// Up to eight ancestors of this process, nearest first, each with the start
/// time that tells a reused process id from the one that started this server.
#[cfg(target_os = "linux")]
#[must_use]
pub(crate) fn ancestry() -> Vec<Ancestor> {
    let boot = std::fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("btime "))
                .and_then(|value| value.trim().parse::<u64>().ok())
        })
        .unwrap_or(0);
    let mut out = Vec::new();
    let mut next = Some(parent_pid()).filter(|pid| *pid > 0);
    while let Some(pid) = next
        && out.len() < ANCESTORS
    {
        let Some((parent, ticks)) = proc_stat(pid) else {
            break;
        };
        // shortcut: 100 ticks a second is the Linux user-space rate on every mainstream architecture.
        let start_time = boot + ticks.checked_div(100).unwrap_or(0);
        out.push(Ancestor { pid, start_time });
        next = Some(parent).filter(|pid| *pid > 0);
    }
    out
}

/// The parent id and the start time in clock ticks of `pid`, from `/proc`.
#[cfg(target_os = "linux")]
fn proc_stat(pid: u32) -> Option<(u32, u64)> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name may hold spaces and parentheses; the fields follow the last `)`.
    let (_, rest) = text.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    Some((fields.get(1)?.parse().ok()?, fields.get(19)?.parse().ok()?))
}

/// Up to eight ancestors of this process, nearest first, from `ps`.
#[cfg(all(unix, not(target_os = "linux")))]
#[must_use]
pub(crate) fn ancestry() -> Vec<Ancestor> {
    use crate::proc::{self, EnvFilter};
    let now = jiff::Timestamp::now().as_second().unsigned_abs();
    let mut out = Vec::new();
    let mut next = Some(parent_pid()).filter(|pid| *pid > 0);
    while let Some(pid) = next
        && out.len() < ANCESTORS
    {
        let ran = proc::run(
            &["ps", "-o", "ppid=,etime=", "-p", &pid.to_string()],
            None,
            EnvFilter::default(),
            None,
            Duration::from_secs(2),
        );
        let mut fields = ran.stdout.split_whitespace();
        let (Some(parent), Some(elapsed)) = (fields.next(), fields.next()) else {
            break;
        };
        let Some(elapsed) = elapsed_seconds(elapsed) else {
            break;
        };
        out.push(Ancestor {
            pid,
            start_time: now.saturating_sub(elapsed),
        });
        next = parent.parse().ok().filter(|pid| *pid > 0);
    }
    out
}

/// `[[dd-]hh:]mm:ss` as seconds.
#[cfg(all(unix, not(target_os = "linux")))]
fn elapsed_seconds(text: &str) -> Option<u64> {
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, text),
    };
    let mut seconds = 0_u64;
    for part in clock.split(':') {
        seconds = seconds * 60 + part.parse::<u64>().ok()?;
    }
    Some(days * 86_400 + seconds)
}

/// Up to eight ancestors of this process, nearest first.
#[cfg(windows)]
#[must_use]
pub(crate) fn ancestry() -> Vec<Ancestor> {
    use sysinfo::{ProcessesToUpdate, System};
    let Ok(mut system) = System::new() else {
        return Vec::new();
    };
    system.refresh_processes(ProcessesToUpdate::All, false);
    let mut out = Vec::new();
    let mut next = Some(parent_pid())
        .filter(|pid| *pid > 0)
        .map(sysinfo::Pid::from_u32);
    while let Some(pid) = next
        && out.len() < ANCESTORS
    {
        let Some(process) = system.process(pid) else {
            break;
        };
        out.push(Ancestor {
            pid: pid.as_u32(),
            start_time: process.start_time(),
        });
        next = process.parent();
    }
    out
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_parent_pid_is_the_one_the_standard_library_reports() {
        assert_eq!(parent_pid(), std::os::unix::process::parent_id());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_ancestry_starts_at_the_parent_and_stays_within_eight() {
        let ancestors = ancestry();
        assert!(!ancestors.is_empty() && ancestors.len() <= ANCESTORS);
        assert_eq!(ancestors[0].pid, parent_pid());
        assert!(
            ancestors[0].start_time > 1_600_000_000,
            "seconds since the epoch"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_command_name_with_parentheses_does_not_shift_the_fields() {
        let (parent, ticks) = proc_stat(std::process::id()).expect("this process has a stat line");
        assert_eq!(parent, parent_pid());
        assert!(ticks > 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_parent_that_is_not_ours_ends_the_run_at_the_first_check() {
        let cancel = CancellationToken::new();
        let mut tasks = JoinSet::new();
        watch_parent(u32::MAX - 1, &cancel, &mut tasks);
        tokio::time::timeout(Duration::from_secs(1), cancel.cancelled())
            .await
            .expect("the parent check fires at once");
    }

    #[cfg(unix)]
    #[test]
    fn our_own_parent_leaves_the_run_going() {
        let runtime = tokio::runtime::Runtime::new().expect("a test runtime");
        runtime.block_on(async {
            let cancel = CancellationToken::new();
            let mut tasks = JoinSet::new();
            watch_parent(parent_pid(), &cancel, &mut tasks);
            assert!(
                tokio::time::timeout(Duration::from_millis(300), cancel.cancelled())
                    .await
                    .is_err()
            );
            cancel.cancel();
            while tasks.join_next().await.is_some() {}
        });
        // As `hex mcp` does: on macOS the exit-event wait on the live parent never returns, and a plain drop waits for it forever.
        runtime.shutdown_background();
    }
}
