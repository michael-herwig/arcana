//! The interactive runner: `claude` in a tmux pane on a dedicated socket,
//! prompts by `send-keys`, the screen by `capture-pane`. Only the workspace
//! trust prompt is answered; any other dialog aborts the run and writes the
//! screen to `<screens dir>/<id>-screen.txt`. Dropping a [`TmuxSession`]
//! kills the socket's server, also on a panic.

#![expect(
    dead_code,
    reason = "the probe pipelines that start a session call the rest"
)]

use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use super::project::Project;

/// The one session of the dedicated server.
const SESSION: &str = "hexprobe";
const POLL: Duration = Duration::from_millis(400);

/// One interactive session.
#[derive(Debug, Clone)]
pub(crate) struct TmuxRun {
    /// `--allowedTools` entries; the few tools the probe needs.
    pub(crate) allowed_tools: Vec<String>,
    /// Kills the session and fails the probe when the run outlasts it.
    pub(crate) wall_cap: Duration,
    pub(crate) model: Option<String>,
    /// `--session-id`: names the transcript file the reader looks for.
    pub(crate) session_id: String,
}

/// Why a run could not start or finish.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TmuxError {
    #[error("invalid tmux run: {0}")]
    Invalid(String),
    #[error("{what}: {source}")]
    Io { what: String, source: io::Error },
    /// S-003: the result records `pass: false` and this cap in `notes`.
    #[error("wall cap of {cap:?} exceeded while waiting for {what}; screen in {screen}")]
    WallCap {
        what: String,
        cap: Duration,
        screen: PathBuf,
    },
    #[error("a dialog other than the trust prompt is open; screen in {screen}")]
    UnknownDialog { screen: PathBuf },
    #[error("the client exited while waiting for {what}; screen in {screen}")]
    Exited { what: String, screen: PathBuf },
}

fn io_error(what: impl Into<String>) -> impl FnOnce(io::Error) -> TmuxError {
    let what = what.into();
    move |source| TmuxError::Io { what, source }
}

/// A random lowercase-hex UUID (version 4 layout), no extra crate.
pub(crate) fn new_session_id() -> String {
    let word = || RandomState::new().build_hasher().finish();
    let (a, b) = (word(), word());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0x0fff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

/// `8-4-4-4-12` hex digits.
pub(crate) fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|g| g.chars().all(|c| c.is_ascii_hexdigit()))
}

impl TmuxRun {
    pub(crate) fn new(allowed_tools: &[&str], wall_cap: Duration) -> Self {
        Self {
            allowed_tools: allowed_tools.iter().map(|t| (*t).to_owned()).collect(),
            wall_cap,
            model: None,
            session_id: new_session_id(),
        }
    }

    /// The `claude` argument list: the headless isolation flags without
    /// `-p`, stream-json and the budget. `dontAsk` denies what is not allowed
    /// instead of asking; never a bypass mode, never the user setting source.
    ///
    /// # Errors
    ///
    /// No tools, a tool name with a comma, or a session id that is not a UUID.
    pub(crate) fn args(
        &self,
        mcp_config: &Path,
        debug_file: &Path,
    ) -> Result<Vec<String>, TmuxError> {
        if self.allowed_tools.is_empty() {
            return Err(TmuxError::Invalid(
                "--allowedTools needs at least one tool".into(),
            ));
        }
        if let Some(tool) = self.allowed_tools.iter().find(|tool| tool.contains(',')) {
            return Err(TmuxError::Invalid(format!("tool {tool:?} holds a comma")));
        }
        if !is_uuid(&self.session_id) {
            return Err(TmuxError::Invalid(format!(
                "session id {:?} is not a UUID",
                self.session_id
            )));
        }
        let mut args: Vec<String> = [
            "--setting-sources",
            "project,local",
            "--strict-mcp-config",
            "--mcp-config",
        ]
        .map(str::to_owned)
        .into();
        args.push(mcp_config.to_string_lossy().into_owned());
        args.extend(["--allowedTools".to_owned(), self.allowed_tools.join(",")]);
        args.extend(["--permission-mode".to_owned(), "dontAsk".to_owned()]);
        args.extend(["--session-id".to_owned(), self.session_id.clone()]);
        args.push("--debug=hooks,mcp".to_owned());
        args.extend([
            "--debug-file".to_owned(),
            debug_file.to_string_lossy().into_owned(),
        ]);
        if let Some(model) = &self.model {
            args.extend(["--model".to_owned(), model.clone()]);
        }
        Ok(args)
    }

    /// Starts `claude` in the project's pane and waits for its input prompt,
    /// answering the workspace trust prompt on the way.
    ///
    /// # Errors
    ///
    /// An invalid run, a missing `tmux`, or a start that hits the cap or a dialog.
    pub(crate) fn start(
        &self,
        project: &Project,
        id: &str,
        screens_dir: &Path,
    ) -> Result<TmuxSession, TmuxError> {
        let args = self.args(&project.mcp_json(), &project.debug_log())?;
        let mut session = TmuxSession::spawn(
            Path::new("claude"),
            &args,
            project.claude_env(),
            &project.dir(),
            self.wall_cap,
            screens_dir.join(format!("{id}-screen.txt")),
        )?;
        session.wait_ready()?;
        Ok(session)
    }
}

/// Where unknown-dialog screens go: `target/probes`, which git ignores.
pub(crate) fn default_screens_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes")
}

/// What a captured screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// The workspace trust prompt: the one dialog the runner answers.
    Trust,
    /// Any other dialog; aborts the run.
    Dialog,
    /// The input prompt, ready for a turn.
    Ready,
    /// Anything else: starting up, or a turn in progress.
    Other,
}

pub(crate) fn classify_screen(screen: &str) -> Screen {
    let lower = screen.to_lowercase();
    if lower.contains("trust the files in this folder")
        || lower.contains("do you trust")
        || lower.contains("yes, i trust this folder")
    {
        Screen::Trust
    } else if lower.contains("esc to cancel")
        || lower.contains("enter to confirm")
        || lower.contains("❯ 1.")
    {
        Screen::Dialog
    } else if lower.contains("? for shortcuts") || lower.contains("shift+tab to cycle") {
        Screen::Ready
    } else {
        Screen::Other
    }
}

/// A pane has no event to wait on, so its screen is polled at a fixed interval:
/// wait out `duration` on a channel nothing sends to (the sender outlives the wait).
pub(crate) fn pause(duration: Duration) {
    let (_keep_open, never) = std::sync::mpsc::channel::<()>();
    let _timed_out = never.recv_timeout(duration);
}

/// A tmux server of its own with one session. The server dies with the value.
#[derive(Debug)]
pub(crate) struct TmuxSession {
    socket: String,
    env: Vec<(OsString, OsString)>,
    started: Instant,
    wall_cap: Duration,
    screen_file: PathBuf,
    /// When the trust prompt was last answered; it is answered again if still shown.
    trust_answered_at: Option<Instant>,
}

impl TmuxSession {
    /// Starts `program` in a detached pane on a fresh socket, with `env` as
    /// the whole environment and no user tmux config.
    ///
    /// # Errors
    ///
    /// `tmux` could not run, or refused the session.
    pub(crate) fn spawn(
        program: &Path,
        args: &[String],
        env: Vec<(OsString, OsString)>,
        cwd: &Path,
        wall_cap: Duration,
        screen_file: PathBuf,
    ) -> Result<Self, TmuxError> {
        let socket = format!("hexprobe-{}-{}", std::process::id(), new_session_id());
        let session = Self {
            socket,
            env,
            started: Instant::now(),
            wall_cap,
            screen_file,
            trust_answered_at: None,
        };
        let mut tmux_args: Vec<String> = [
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            SESSION,
            "-x",
            "200",
            "-y",
            "50",
            "-c",
        ]
        .map(str::to_owned)
        .into();
        tmux_args.push(cwd.to_string_lossy().into_owned());
        tmux_args.push(program.to_string_lossy().into_owned());
        tmux_args.extend(args.iter().cloned());
        // Keeps a dead pane's last screen readable after the client exits.
        tmux_args
            .extend([";", "set-option", "-t", SESSION, "remain-on-exit", "on"].map(str::to_owned));
        let output = session.tmux(&tmux_args)?;
        if !output.status.success() {
            return Err(TmuxError::Invalid(format!(
                "tmux refused the session: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(session)
    }

    fn tmux(&self, args: &[String]) -> Result<Output, TmuxError> {
        Command::new("tmux")
            .args(["-L", &self.socket])
            .args(args)
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .output()
            .map_err(io_error("cannot run tmux"))
    }

    fn run(&self, args: &[&str]) -> Result<Output, TmuxError> {
        let owned: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        self.tmux(&owned)
    }

    /// The pane's visible text.
    ///
    /// # Errors
    ///
    /// `tmux` could not run or has no such pane.
    pub(crate) fn screen(&self) -> Result<String, TmuxError> {
        let output = self.run(&["capture-pane", "-p", "-t", SESSION])?;
        if !output.status.success() {
            return Err(TmuxError::Invalid(format!(
                "capture-pane failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// The client process ended; its last screen stays readable.
    pub(crate) fn exited(&self) -> bool {
        self.run(&["display-message", "-p", "-t", SESSION, "#{pane_dead}"])
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
    }

    /// Types one line and presses Enter.
    ///
    /// # Errors
    ///
    /// A prompt with a line break (it would submit early), or `tmux` failing.
    pub(crate) fn send_prompt(&self, prompt: &str) -> Result<(), TmuxError> {
        if prompt.contains(['\n', '\r']) {
            return Err(TmuxError::Invalid("a prompt is one line".into()));
        }
        self.run(&["send-keys", "-t", SESSION, "-l", "--", prompt])?;
        // Enter that arrives with the text reads as part of a paste.
        pause(Duration::from_millis(400));
        self.run(&["send-keys", "-t", SESSION, "Enter"])?;
        Ok(())
    }

    fn save_screen(&self, screen: &str) -> Result<PathBuf, TmuxError> {
        if let Some(dir) = self.screen_file.parent() {
            fs::create_dir_all(dir).map_err(io_error("cannot create the screens directory"))?;
        }
        fs::write(&self.screen_file, screen).map_err(io_error("cannot write the screen"))?;
        Ok(self.screen_file.clone())
    }

    /// Polls the screen until `done` holds. The trust prompt is answered once
    /// (Down, Enter: the default is "No, exit"); any other dialog, the client exiting
    /// or the wall cap ends the wait with the screen saved.
    ///
    /// # Errors
    ///
    /// [`TmuxError::UnknownDialog`], [`TmuxError::Exited`], [`TmuxError::WallCap`]
    /// or a `tmux` failure.
    pub(crate) fn wait_until(
        &mut self,
        what: &str,
        mut done: impl FnMut(&str) -> bool,
    ) -> Result<(), TmuxError> {
        loop {
            let screen = self.screen()?;
            match classify_screen(&screen) {
                // A key sent before the dialog reads input is lost: answer again after 3 s.
                Screen::Trust
                    if self
                        .trust_answered_at
                        .is_none_or(|at| at.elapsed() >= Duration::from_secs(3)) =>
                {
                    self.trust_answered_at = Some(Instant::now());
                    // The client preselects "No, exit"; Down moves to "Yes, I trust this folder".
                    self.run(&["send-keys", "-t", SESSION, "Down", "Enter"])?;
                }
                Screen::Dialog => {
                    return Err(TmuxError::UnknownDialog {
                        screen: self.save_screen(&screen)?,
                    });
                }
                // A trust screen still visible after the answer is judged like any other.
                Screen::Trust | Screen::Ready | Screen::Other if done(&screen) => return Ok(()),
                Screen::Trust | Screen::Ready | Screen::Other => {}
            }
            if self.exited() {
                return Err(TmuxError::Exited {
                    what: what.to_owned(),
                    screen: self.save_screen(&screen)?,
                });
            }
            if self.started.elapsed() >= self.wall_cap {
                return Err(TmuxError::WallCap {
                    what: what.to_owned(),
                    cap: self.wall_cap,
                    screen: self.save_screen(&screen)?,
                });
            }
            pause(POLL);
        }
    }

    /// Waits for the input prompt.
    ///
    /// # Errors
    ///
    /// As [`TmuxSession::wait_until`].
    pub(crate) fn wait_ready(&mut self) -> Result<(), TmuxError> {
        self.wait_until("the input prompt", |screen| {
            classify_screen(screen) == Screen::Ready
        })
    }

    /// Time since the session started, against its cap.
    pub(crate) fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Drop for TmuxSession {
    fn drop(&mut self) {
        // Best effort: a server that is already gone is the goal state.
        // The socket file outlives `kill-server`; left behind it piles up in tmux's socket dir.
        let path = self
            .run(&["display-message", "-p", "#{socket_path}"])
            .map_or_else(
                |_| String::new(),
                |out| String::from_utf8_lossy(&out.stdout).trim().to_owned(),
            );
        let _ = self.run(&["kill-server"]);
        if path.contains("hexprobe-") {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn have_tmux() -> bool {
        super::super::project::require_tools(&["tmux"]).is_ok()
    }

    fn pane(script: &str, cap: Duration, dir: &Path) -> TmuxSession {
        TmuxSession::spawn(
            Path::new("sh"),
            &["-c".to_owned(), script.to_owned()],
            std::env::vars_os().collect(),
            dir,
            cap,
            dir.join("screen.txt"),
        )
        .unwrap()
    }

    #[test]
    fn args_isolate_the_client_and_pin_the_session() {
        let run = TmuxRun::new(&["Read", "Bash"], Duration::from_secs(60));
        let args = run
            .args(Path::new("/p/.mcp.json"), Path::new("/r/debug.log"))
            .unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("--setting-sources project,local"));
        assert!(joined.contains("--strict-mcp-config --mcp-config /p/.mcp.json"));
        assert!(joined.contains("--allowedTools Read,Bash"));
        assert!(joined.contains("--permission-mode dontAsk"));
        assert!(joined.contains(&format!("--session-id {}", run.session_id)));
        for banned in ["-p", "--output-format", "--max-budget-usd", "bypass"] {
            assert!(
                !args.iter().any(|a| a == banned || a.contains("bypass")),
                "{banned} in {joined}"
            );
        }
    }

    #[test]
    fn invalid_runs_are_refused() {
        let (mcp, log) = (Path::new("/m"), Path::new("/l"));
        let mut run = TmuxRun::new(&[], Duration::from_secs(1));
        assert!(run.args(mcp, log).is_err());
        run.allowed_tools = vec!["a,b".into()];
        assert!(run.args(mcp, log).is_err());
        run.allowed_tools = vec!["Read".into()];
        run.session_id = "not-a-uuid".into();
        assert!(run.args(mcp, log).is_err());
    }

    #[test]
    fn session_ids_are_uuids_and_differ() {
        let (a, b) = (new_session_id(), new_session_id());
        assert!(is_uuid(&a), "{a}");
        assert_ne!(a, b);
        assert!(!is_uuid("0b1c2d3e-0000-4000-8000-00000000000z"));
    }

    #[test]
    fn screens_are_classified() {
        let trust = "Do you trust the files in this folder?\n1. Yes, proceed\nEnter to confirm";
        assert_eq!(classify_screen(trust), Screen::Trust);
        let seen = "Quick safety check\n ❯ No, exit\n   Yes, I trust this folder\n Enter to confirm · Esc to cancel";
        assert_eq!(classify_screen(seen), Screen::Trust);
        let permission = "Do you want to proceed?\n❯ 1. Yes\n  2. No\nEsc to cancel";
        assert_eq!(classify_screen(permission), Screen::Dialog);
        assert_eq!(
            classify_screen("╭─╮\n│ > │\n  ? for shortcuts"),
            Screen::Ready
        );
        assert_eq!(classify_screen("Thinking..."), Screen::Other);
        let dont_ask = "❯ Try \"fix typecheck errors\"\n  ⏵⏵ don't ask on (shift+tab to cycle)";
        assert_eq!(classify_screen(dont_ask), Screen::Ready);
    }

    #[test]
    fn the_trust_prompt_is_answered_and_the_run_goes_on() {
        if !have_tmux() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut session = pane(
            "printf 'Do you trust the files in this folder?\\nEnter to confirm\\n'; read x; printf 'ANSWERED-OK'; exec sleep 60",
            Duration::from_secs(20),
            dir.path(),
        );
        session
            .wait_until("the answer", |screen| screen.contains("ANSWERED-OK"))
            .unwrap();
    }

    #[test]
    fn an_unknown_dialog_aborts_and_saves_the_screen() {
        if !have_tmux() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut session = pane(
            "printf 'Allow this tool?\\nEsc to cancel\\n'; exec sleep 60",
            Duration::from_secs(20),
            dir.path(),
        );
        let error = session.wait_until("never", |_| false).unwrap_err();
        assert!(matches!(error, TmuxError::UnknownDialog { .. }), "{error}");
        let saved = fs::read_to_string(dir.path().join("screen.txt")).unwrap();
        assert!(saved.contains("Allow this tool?"));
    }

    #[test]
    fn the_wall_cap_ends_the_wait() {
        if !have_tmux() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut session = pane("exec sleep 60", Duration::from_secs(1), dir.path());
        let error = session.wait_until("a marker", |_| false).unwrap_err();
        assert!(matches!(error, TmuxError::WallCap { .. }), "{error}");
        assert!(error.to_string().contains("a marker"));
    }

    #[test]
    fn a_dead_client_ends_the_wait() {
        if !have_tmux() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut session = pane("printf 'GOODBYE'", Duration::from_secs(20), dir.path());
        let error = session.wait_until("a marker", |_| false).unwrap_err();
        assert!(matches!(error, TmuxError::Exited { .. }), "{error}");
    }

    #[test]
    fn dropping_the_session_kills_its_server() {
        if !have_tmux() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let session = pane("exec sleep 60", Duration::from_secs(20), dir.path());
        let (socket, env) = (session.socket.clone(), session.env.clone());
        let alive = || {
            Command::new("tmux")
                .args(["-L", &socket, "has-session", "-t", SESSION])
                .env_clear()
                .envs(env.iter().map(|(k, v)| (k, v)))
                .status()
                .unwrap()
                .success()
        };
        assert!(alive());
        let path = session
            .run(&["display-message", "-p", "#{socket_path}"])
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap();
        assert!(Path::new(&path).exists(), "{path}");
        drop(session);
        assert!(!alive());
        assert!(!Path::new(&path).exists(), "socket file left: {path}");
    }
}
