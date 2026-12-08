//! Finds the console server a hook talks to: the session's adoption lock
//! first, then the one live sessionless registration of this worktree, then
//! the registration whose ancestry shares the nearest ancestor with the hook.

use std::fs;
use std::path::Path;

use crate::console::activity::lock::pid_alive;
use crate::console::model::{Ancestor, Registration, SessionLock};
use crate::console::{paths, runfiles};

/// Most ancestors of the hook that are walked.
const MAX_DEPTH: usize = 16;

/// `(parent pid, start time in epoch seconds)` of `pid`, from `/proc`.
#[cfg(target_os = "linux")]
fn proc_stat(pid: u32) -> Option<(u32, u64)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after) = stat.rsplit_once(')')?;
    let mut fields = after.split_whitespace();
    let parent = fields.nth(1)?.parse().ok()?;
    let ticks: u64 = fields.nth(17)?.parse().ok()?;
    let boot: u64 = fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    // shortcut: 100 clock ticks per second, the Linux default the server's ancestry also assumes; read sysconf if a platform differs.
    Some((parent, boot + ticks.div_euclid(100)))
}

/// The hook's ancestors, nearest first. Empty off Linux, where ancestry binding is unavailable.
pub(super) fn own_ancestry() -> Vec<Ancestor> {
    #[cfg(target_os = "linux")]
    {
        let mut chain = Vec::new();
        let mut pid = std::os::unix::process::parent_id();
        while pid > 1 && chain.len() < MAX_DEPTH {
            let Some((parent, start_time)) = proc_stat(pid) else {
                break;
            };
            chain.push(Ancestor { pid, start_time });
            pid = parent;
        }
        chain
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = MAX_DEPTH;
        Vec::new()
    }
}

fn same_dir(left: &str, right: &Path) -> bool {
    dunce::canonicalize(left).is_ok_and(|left| left == right)
}

fn live(common_dir: &Path, server_id: &str) -> Option<Registration> {
    let path = paths::registration_file(common_dir, server_id).ok()?;
    let registration = runfiles::read_versioned::<Registration>(&path, 1).ok()?;
    pid_alive(registration.pid).then_some(registration)
}

/// The registration whose ancestry meets `chain` nearest to the hook, when exactly one does.
fn nearest(candidates: Vec<Registration>, chain: &[Ancestor]) -> Option<Registration> {
    let depth = |registration: &Registration| {
        chain.iter().position(|mine| {
            registration.ancestry.iter().any(|theirs| {
                theirs.pid == mine.pid && theirs.start_time.abs_diff(mine.start_time) <= 1
            })
        })
    };
    let best = candidates.iter().filter_map(depth).min()?;
    let mut winners = candidates
        .into_iter()
        .filter(|candidate| depth(candidate) == Some(best));
    let winner = winners.next();
    winners.next().is_none().then_some(winner).flatten()
}

/// The server a hook of `session_id` in `worktree` posts to, or `None` when none can be chosen.
pub(super) fn find(
    common_dir: &Path,
    worktree: &Path,
    session_id: &str,
    chain: &[Ancestor],
) -> Option<Registration> {
    let lock = paths::session_lock_file(common_dir, session_id)
        .ok()
        .and_then(|path| runfiles::read_versioned::<SessionLock>(&path, 1).ok());
    if let Some(found) = lock.and_then(|lock| live(common_dir, &lock.server_id)) {
        return Some(found);
    }
    let worktree = dunce::canonicalize(worktree).unwrap_or_else(|_| worktree.to_path_buf());
    let mut names: Vec<_> = fs::read_dir(paths::servers_dir(common_dir))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_owned)
        })
        .collect();
    names.sort();
    let mut candidates: Vec<Registration> = names
        .iter()
        .filter_map(|id| live(common_dir, id))
        .filter(|found| found.session_id.is_none() && same_dir(&found.worktree, &worktree))
        .collect();
    if candidates.len() > 1 {
        return nearest(candidates, chain);
    }
    candidates.pop()
}

#[cfg(test)]
mod tests {
    use super::nearest;
    use crate::console::model::{Ancestor, ApiVersions, Registration};

    fn registration(id: &str, ancestry: Vec<Ancestor>) -> Registration {
        Registration {
            schema_version: 1,
            server_id: id.to_owned(),
            epoch: String::new(),
            pid: 1,
            ancestry,
            port: 1,
            hook_secret: String::new(),
            worktree: String::new(),
            common_dir: String::new(),
            session_id: None,
            client: None,
            started: String::new(),
            api: ApiVersions {
                ws: 1,
                hook: 1,
                gate: 1,
            },
        }
    }

    fn at(pid: u32) -> Ancestor {
        Ancestor {
            pid,
            start_time: 50,
        }
    }

    #[test]
    fn the_nearest_shared_ancestor_wins_and_a_tie_binds_none() {
        let chain = [at(10), at(20)];
        let far = registration("far", vec![at(20)]);
        let near = registration("near", vec![at(10)]);
        let picked = nearest(vec![far.clone(), near], &chain);
        assert_eq!(picked.map(|found| found.server_id), Some("near".to_owned()));
        assert!(
            nearest(
                vec![far.clone(), registration("twin", vec![at(20)])],
                &chain
            )
            .is_none()
        );
        assert!(nearest(vec![far, registration("none", vec![])], &[]).is_none());
    }
}
