//! The guard's git runner: a per-call timeout inside one time budget for the
//! whole decision, with git's `core.fsmonitor` off so a hostile repository
//! cannot start a daemon.
//!
//! A timeout, a spent budget or a git that cannot run is a [`Failure`], not an
//! output: the caller turns it into a deny.

use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Failure;
use crate::git::{self, Output};
use crate::proc::{self, EnvFilter};
use crate::py::{py_strip, splitlines};

/// Time one decision may spend in total.
pub(super) const BUDGET: Duration = Duration::from_secs(5);
/// Time after which the guard answers for itself and ends. The client's hook timeout
/// (`hex/hex-guard/hook.toml`) cuts a hook off with no decision and the call goes ahead,
/// so this stays below it by [`DEADLINE_MARGIN`].
pub(super) const DEADLINE: Duration = Duration::from_secs(8);
/// Least room between [`DEADLINE`] and the hook timeout: process start-up and the client's clock.
#[cfg(test)]
const DEADLINE_MARGIN: Duration = Duration::from_secs(1);
/// Time one git call may take, budget permitting.
const GIT_TIMEOUT: Duration = Duration::from_secs(2);

/// Variables that would redirect git away from `-C <root>`.
const REDIRECTING: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];

/// What the decision in progress is, as far as the watchdog needs to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The envelope is not read yet: there is no call to deny.
    Unread,
    /// A `PreToolUse` call: a timeout is a deny.
    Call,
    /// A `Stop`: a timeout prints nothing, as a failed `Stop` does.
    Stop,
    /// The answer is out; the watchdog has nothing left to do.
    Done,
}

type Shared = Arc<(Mutex<Phase>, Condvar)>;

fn locked(lock: &Mutex<Phase>) -> MutexGuard<'_, Phase> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A thread that ends the process at [`DEADLINE`] with the decision a failed guard gives,
/// whatever the main thread is doing: a pure computation takes no budget check.
#[derive(Debug, Clone)]
pub(super) struct Watchdog {
    shared: Shared,
}

impl Watchdog {
    /// Starts the clock now. A thread that cannot start leaves the guard as it was without one.
    pub(super) fn start(deadline: Duration) -> Self {
        let shared: Shared = Arc::new((Mutex::new(Phase::Unread), Condvar::new()));
        let held = Arc::clone(&shared);
        // A failed spawn is the only failure; the guard then runs unwatched, as it did before.
        let _spawned = std::thread::Builder::new()
            .name("guard-deadline".to_owned())
            .spawn(move || expire(&held, deadline));
        Self { shared }
    }

    /// Records whether the call being decided is a `Stop`.
    pub(super) fn call(&self, stop: bool) {
        self.set(
            |phase| *phase != Phase::Done,
            if stop { Phase::Stop } else { Phase::Call },
        );
    }

    /// The answer is out: the deadline no longer applies. Blocks while the watchdog is answering.
    pub(super) fn finish(&self) {
        self.set(|_| true, Phase::Done);
    }

    fn set(&self, when: impl Fn(&Phase) -> bool, next: Phase) {
        let (lock, wake) = &*self.shared;
        let mut phase = locked(lock);
        if when(&phase) {
            *phase = next;
            wake.notify_all();
        }
    }
}

/// The watchdog thread: waits for [`Phase::Done`] up to `deadline`, else answers and exits.
fn expire(shared: &Shared, deadline: Duration) {
    let (lock, wake) = &**shared;
    let (phase, waited) = wake
        .wait_timeout_while(locked(lock), deadline, |phase| *phase != Phase::Done)
        .unwrap_or_else(PoisonError::into_inner);
    if !waited.timed_out() {
        return;
    }
    // The lock stays held through the exit, so the main thread cannot print a second answer.
    if *phase == Phase::Call {
        let said = super::failed(
            false,
            &format!("the decision timed out after {} s", deadline.as_secs_f32()),
        );
        let line = said.map_or_else(String::new, |decision| decision.dumps() + "\n");
        let mut out = std::io::stdout().lock();
        let _written = out.write_all(line.as_bytes()).and_then(|()| out.flush());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the main thread is busy and cannot return an exit code; the answer is flushed and no destructor matters"
    )]
    std::process::exit(0);
}

/// The deadline: [`DEADLINE`], or under `test-seams` the milliseconds in `HEX_TEST_GUARD_DEADLINE_MS`.
#[cfg(feature = "test-seams")]
pub(super) fn deadline() -> Duration {
    seam_millis("HEX_TEST_GUARD_DEADLINE_MS").unwrap_or(DEADLINE)
}

#[cfg(not(feature = "test-seams"))]
pub(super) fn deadline() -> Duration {
    DEADLINE
}

#[cfg(feature = "test-seams")]
fn seam_millis(name: &str) -> Option<Duration> {
    std::env::var(name)
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map(Duration::from_millis)
}

/// Under `test-seams`, a pure busy computation for `HEX_TEST_GUARD_SLOW_MS`, standing for a decision that hangs.
#[cfg(feature = "test-seams")]
pub(super) fn stall() {
    let Some(length) = seam_millis("HEX_TEST_GUARD_SLOW_MS") else {
        return;
    };
    let end = Instant::now() + length;
    let mut count = 0_u64;
    while Instant::now() < end {
        count = std::hint::black_box(count.wrapping_add(1));
    }
}

#[cfg(not(feature = "test-seams"))]
pub(super) fn stall() {}

/// The deadline of the decision in progress.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budget {
    end: Instant,
}

impl Budget {
    /// A budget of `total` starting now.
    pub(super) fn new(total: Duration) -> Self {
        Self {
            end: Instant::now() + total,
        }
    }

    fn left(self) -> Duration {
        self.end.saturating_duration_since(Instant::now())
    }
}

/// One decision's git access: the bounded runner for the guard's own calls, and
/// the same runner standing in for `git::run` while it lives, so the state
/// readers obey the 2 s and 5 s limits too.
pub(super) struct Session {
    budget: Budget,
    failure: Rc<RefCell<Option<Failure>>>,
    _scope: git::Override,
}

impl Session {
    pub(super) fn new(budget: Budget) -> Self {
        let failure: Rc<RefCell<Option<Failure>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&failure);
        let scope =
            git::override_runner(move |root, args, env| match run(budget, root, args, env) {
                Ok(out) => out,
                // A reader cannot return an error: keep the first and read it back in `check`.
                Err(failure) => {
                    let mut first = slot.borrow_mut();
                    if first.is_none() {
                        *first = Some(failure);
                    }
                    Output {
                        code: 127,
                        stdout: String::new(),
                        stderr: String::new(),
                    }
                }
            });
        Self {
            budget,
            failure,
            _scope: scope,
        }
    }

    /// One bounded git call of the guard itself.
    pub(super) fn git(&self, root: &Path, args: &[&str]) -> Result<Output, Failure> {
        run(self.budget, root, args, &[])
    }

    /// The failure a state reader hit since the last check, if any.
    pub(super) fn check(&self) -> Result<(), Failure> {
        self.failure.borrow_mut().take().map_or(Ok(()), Err)
    }
}

/// Runs `git -C root -c core.fsmonitor=false args...` with the guard's environment,
/// `env` applied last.
///
/// # Errors
/// [`Failure`] when the budget is spent, the call outlives its limit, or git is
/// missing, not executable or exits 126 or 127.
pub(super) fn run(
    budget: Budget,
    root: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<Output, Failure> {
    bounded(&["git"], budget, GIT_TIMEOUT, root, args, env)
}

/// [`run`] with the program and the per-call limit given, so a slow or broken git can be tested.
fn bounded(
    program: &[&str],
    budget: Budget,
    per_call: Duration,
    root: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<Output, Failure> {
    let left = budget.left();
    let what = args.first().copied().unwrap_or("");
    if left.is_zero() {
        return Err(Failure::new(format!("time budget spent before git {what}")));
    }
    let root = root.to_string_lossy();
    let mut command: Vec<&str> = program.to_vec();
    command.extend(["-C", root.as_ref(), "-c", "core.fsmonitor=false"]);
    command.extend_from_slice(args);
    let mut set = vec![
        ("LC_ALL", "C"),
        ("GIT_OPTIONAL_LOCKS", "0"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ];
    set.extend_from_slice(env);
    let filter = EnvFilter {
        remove: &REDIRECTING,
        set: &set,
    };
    let ran = proc::run(&command, None, filter, None, per_call.min(left));
    if !ran.present {
        return Err(Failure::new(if ran.code == 126 {
            "[Errno 13] Permission denied: 'git'"
        } else {
            "git not found"
        }));
    }
    if ran.timed_out {
        return Err(Failure::new(format!("git {what} timed out")));
    }
    // git never exits 126 or 127: the shell around it could not run it.
    if matches!(ran.code, 126 | 127) {
        let first = splitlines(py_strip(&ran.stderr))
            .first()
            .map_or_else(|| format!("exit {}", ran.code), |line| (*line).to_owned());
        return Err(Failure::new(format!("git could not run: {first}")));
    }
    Ok(Output {
        code: ran.code,
        stdout: ran.stdout,
        stderr: ran.stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hook entries' `timeout` values, read from the file the client reads.
    fn hook_timeouts() -> Vec<u64> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hex/hex-guard/hook.toml");
        let text = std::fs::read_to_string(&path).expect("hook.toml is read");
        text.lines()
            .filter_map(|line| line.trim().strip_prefix("timeout"))
            .filter_map(|rest| rest.trim().strip_prefix('=')?.trim().parse().ok())
            .collect()
    }

    #[test]
    fn the_deadline_sits_below_every_hook_timeout_with_a_margin() {
        let timeouts = hook_timeouts();
        assert!(!timeouts.is_empty(), "hook.toml names no timeout");
        for seconds in timeouts {
            assert!(
                DEADLINE + DEADLINE_MARGIN <= Duration::from_secs(seconds),
                "deadline {DEADLINE:?} + margin {DEADLINE_MARGIN:?} is not below the hook timeout of {seconds} s"
            );
        }
        assert!(DEADLINE > BUDGET, "the git budget ends first");
    }

    /// What the watchdog adds to a normal call: one thread start and its end.
    #[test]
    fn a_watchdog_adds_little_to_a_normal_call() {
        let best = (0..20)
            .map(|_| {
                let start = Instant::now();
                let watch = Watchdog::start(DEADLINE);
                watch.call(false);
                watch.finish();
                start.elapsed()
            })
            .min()
            .expect("runs");
        eprintln!("watchdog start to finish, best of 20: {best:?}");
        assert!(best < Duration::from_millis(5), "{best:?}");
    }

    const SH: [&str; 4] = ["sh", "-c", "", "sh"];

    fn shell(script: &'static str) -> [&'static str; 4] {
        let mut argv = SH;
        argv[2] = script;
        argv
    }

    fn call(script: &'static str, budget: Duration, per_call: Duration) -> Result<Output, Failure> {
        bounded(
            &shell(script),
            Budget::new(budget),
            per_call,
            Path::new("/some/root"),
            &["status", "-s"],
            &[],
        )
    }

    const SECONDS: Duration = Duration::from_secs(10);

    #[test]
    fn git_gets_the_scrubbed_environment_and_the_fsmonitor_override() {
        let out = call(
            r#"printf '%s|' "$@"; echo "$LC_ALL $GIT_OPTIONAL_LOCKS $GIT_TERMINAL_PROMPT""#,
            SECONDS,
            SECONDS,
        )
        .expect("runs");
        assert_eq!(
            out.stdout,
            "-C|/some/root|-c|core.fsmonitor=false|status|-s|C 0 0\n"
        );
    }

    #[test]
    fn extra_environment_is_applied_last() {
        let out = bounded(
            &shell(r#"echo "$GIT_OPTIONAL_LOCKS $X""#),
            Budget::new(SECONDS),
            SECONDS,
            Path::new("."),
            &[],
            &[("GIT_OPTIONAL_LOCKS", "1"), ("X", "y")],
        )
        .expect("runs");
        assert_eq!(out.stdout, "1 y\n");
    }

    #[test]
    fn a_non_zero_exit_is_an_output_not_a_failure() {
        let out = call("echo oops >&2; exit 3", SECONDS, SECONDS).expect("runs");
        assert_eq!((out.code, out.stderr.as_str()), (3, "oops\n"));
    }

    #[test]
    fn a_spent_budget_fails_before_git_runs() {
        let err = call("exit 0", Duration::ZERO, SECONDS).expect_err("spent");
        assert_eq!(err, Failure::new("time budget spent before git status"));
    }

    #[test]
    fn the_spent_budget_message_names_an_empty_argument_list_as_nothing() {
        let err = bounded(
            &["git"],
            Budget::new(Duration::ZERO),
            SECONDS,
            Path::new("."),
            &[],
            &[],
        )
        .expect_err("spent");
        assert_eq!(err, Failure::new("time budget spent before git "));
    }

    #[test]
    fn a_slow_call_times_out_at_its_own_limit() {
        let start = Instant::now();
        let err = call("sleep 30", SECONDS, Duration::from_millis(300)).expect_err("slow");
        assert_eq!(err, Failure::new("git status timed out"));
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_descendant_holding_the_pipe_open_is_a_timeout_not_empty_output() {
        let start = Instant::now();
        let err = call("echo x; sleep 30 &", SECONDS, Duration::from_millis(300))
            .expect_err("leaked pipe");
        assert_eq!(err, Failure::new("git status timed out"));
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn the_remaining_budget_caps_a_call_below_its_limit() {
        let start = Instant::now();
        let err = call("sleep 30", Duration::from_millis(300), SECONDS).expect_err("slow");
        assert_eq!(err, Failure::new("git status timed out"));
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn exit_126_or_127_means_the_shell_could_not_run_git() {
        let err = call("echo 'no such thing' >&2; exit 127", SECONDS, SECONDS).expect_err("127");
        assert_eq!(err, Failure::new("git could not run: no such thing"));
        let err = call("exit 126", SECONDS, SECONDS).expect_err("126");
        assert_eq!(err, Failure::new("git could not run: exit 126"));
    }

    #[test]
    fn a_missing_program_is_git_not_found() {
        let err = bounded(
            &["hex-guard-no-such-git"],
            Budget::new(SECONDS),
            SECONDS,
            Path::new("."),
            &["status"],
            &[],
        )
        .expect_err("missing");
        assert_eq!(err, Failure::new("git not found"));
    }

    #[test]
    fn a_session_bounds_the_state_readers_and_reports_their_failure() {
        let dir = tempfile::tempdir().expect("tempdir");
        let session = Session::new(Budget::new(Duration::ZERO));
        let out = git::run(dir.path(), &["status"]);
        assert_eq!(out.code, 127);
        assert_eq!(
            session.check(),
            Err(Failure::new("time budget spent before git status"))
        );
        assert_eq!(session.check(), Ok(()));
        drop(session);
        assert_eq!(git::run(dir.path(), &["init", "-q"]).code, 0);
    }

    #[test]
    fn real_git_answers_in_a_repository() {
        let dir = tempfile::tempdir().expect("tempdir");
        let init = run(Budget::new(SECONDS), dir.path(), &["init", "-q"], &[]).expect("init");
        assert_eq!(init.code, 0, "{}", init.stderr);
        let out = run(
            Budget::new(SECONDS),
            dir.path(),
            &["rev-parse", "--git-dir"],
            &[],
        )
        .expect("rev-parse");
        assert_eq!(out.stdout, ".git\n");
    }
}
