//! Helpers the console contract tests share. Include them in a test file with
//!
//! ```text
//! #[expect(dead_code, reason = "each test file uses part of the shared helpers")]
//! mod console_common;
//! ```
//!
//! - [`hex_command`]: the built `hex` binary with a clean environment.
//! - [`TempRepo`]: a throwaway git repository; `write`, `commit_all`,
//!   `copy_fixtures`, `console_dir` (the run-file directory).
//! - [`Server`]: `hex mcp` as a child process. `Server::start(&repo, &[flags])`
//!   waits for the stable stderr line `hex console: listening on
//!   http://127.0.0.1:<port>/`, so it reads `port()`, `base_url()` and the
//!   first-hop URL of `--print-link`. `rpc` speaks JSON-RPC lines on stdio,
//!   `close_stdin` and `wait_exit(timeout)` test shutdown. Dropping kills a
//!   server that is still alive. A server that exits before its line fails
//!   `start` with its stderr and exit status.
//! - [`block_on`]: runs a future on a small runtime; [`http_client`] builds a
//!   cookie-less, non-redirecting `reqwest` client.
//! - [`idle_probe_chosen`]: the idle rung the probe chose. While
//!   `crates/hex/data/idle-probe.json` is absent it is an `Err` naming the
//!   file, so a test whose expectation depends on the rung fails with that
//!   message instead of encoding a guess.
//! - [`fixture_dir`], [`t10_dir`], [`schemas_dir`]: paths inside the crate;
//!   [`t10_fixture`] reads a text file under `fixtures/t10/`.
//! - [`session_cookie`], [`get_html`]: the first-hop exchange and a page GET.
//! - [`t10_html`], [`tag_around`]: render a `fixtures/t10/` record to HTML and
//!   find the tag around a marker in it.

use std::fs;
use std::future::Future;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The stable stderr line `hex mcp` prints once it listens; the port follows.
pub(crate) const LISTENING_PREFIX: &str = "hex console: listening on http://127.0.0.1:";

/// How long a test waits for a server to come up or answer.
pub(crate) const WAIT: Duration = Duration::from_secs(30);

/// The built binary.
#[must_use]
pub(crate) fn hex_bin() -> &'static str {
    env!("CARGO_BIN_EXE_hex")
}

/// A `hex` command with git and invocation overrides cleared.
#[must_use]
pub(crate) fn hex_command() -> Command {
    let mut command = Command::new(hex_bin());
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("HEX_INVOCATION")
        .env_remove("HEX_TEST_PANIC");
    command
}

/// The crate directory.
#[must_use]
pub(crate) fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `crates/hex/tests/fixtures/console/`.
#[must_use]
pub(crate) fn fixture_dir() -> PathBuf {
    crate_dir().join("tests").join("fixtures").join("console")
}

/// `crates/hex/tests/fixtures/t10/`, the component set II fixtures.
#[must_use]
pub(crate) fn t10_dir() -> PathBuf {
    crate_dir().join("tests").join("fixtures").join("t10")
}

/// The text of `rel` under [`t10_dir`].
#[must_use]
pub(crate) fn t10_fixture(rel: &str) -> String {
    let path = t10_dir().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The server HTML of the fixture `rel` under [`t10_dir`], blocks joined by a newline.
#[must_use]
pub(crate) fn t10_html(rel: &str) -> String {
    let source = t10_fixture(rel);
    hex::console::render::render_record(&source, &hex::console::render::RenderCtx::new(rel))
        .blocks
        .iter()
        .map(|block| block.html.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The opening tag around the first occurrence of `needle` in `html`, if any.
#[must_use]
pub(crate) fn tag_around(html: &str, needle: &str) -> Option<String> {
    let at = html.find(needle)?;
    let start = html.get(..at)?.rfind('<')?;
    let end = at + html.get(at..)?.find('>')? + 1;
    html.get(start..end).map(str::to_owned)
}

/// The session cookie (`name=value`) a first-hop exchange with `server` sets.
#[must_use]
pub(crate) fn session_cookie(server: &Server) -> String {
    let link = server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let url = if link.starts_with("http") {
        link
    } else {
        format!("{}{link}", server.base_url())
    };
    // The client builds inside the runtime: reqwest needs a reactor to exist.
    let response = block_on(async { http_client().get(url).send().await })
        .unwrap_or_else(|error| panic!("the first-hop exchange: {error}"));
    response
        .headers()
        .get(reqwest::header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|line| line.split(';').next())
        .unwrap_or_else(|| panic!("the first-hop exchange set no cookie"))
        .to_owned()
}

/// `GET target` as the session of `cookie`: the status and the HTML body.
#[must_use]
pub(crate) fn get_html(server: &Server, cookie: &str, target: &str) -> (u16, String) {
    let url = format!("{}{target}", server.base_url());
    let response = block_on(async {
        http_client()
            .get(url)
            .header(reqwest::header::COOKIE, cookie)
            .header(reqwest::header::ACCEPT, "text/html")
            .send()
            .await
    })
    .unwrap_or_else(|error| panic!("GET {target}: {error}"));
    let status = response.status().as_u16();
    let body = block_on(response.text()).unwrap_or_else(|error| panic!("GET {target}: {error}"));
    (status, body)
}

/// `crates/hex/schemas/`.
#[must_use]
pub(crate) fn schemas_dir() -> PathBuf {
    crate_dir().join("schemas")
}

/// The `chosen` value of `crates/hex/data/idle-probe.json`: `asyncRewake`, `wait_call` or `none`.
///
/// # Errors
/// A message naming the file when it is absent or has no `chosen`.
pub(crate) fn idle_probe_chosen() -> Result<String, String> {
    let path = crate_dir().join("data").join("idle-probe.json");
    let text = fs::read_to_string(&path).map_err(|error| {
        format!(
            "{} is unreadable ({error}): the idle rung is not decided yet",
            path.display()
        )
    })?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not JSON: {error}", path.display()))?;
    value
        .get("chosen")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{} has no `chosen`", path.display()))
}

/// Runs `future` to completion on a current-thread runtime.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|error| panic!("a tokio runtime: {error}"))
        .block_on(future)
}

/// A `reqwest` client with no TLS, no cookie jar and no redirect following.
#[must_use]
pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(WAIT)
        .build()
        .unwrap_or_else(|error| panic!("an HTTP client: {error}"))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=hex-test",
            "-c",
            "user.email=hex@test.invalid",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap_or_else(|error| panic!("git starts: {error}"));
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A throwaway git repository on branch `main` with one empty commit.
pub(crate) struct TempRepo {
    dir: tempfile::TempDir,
    root: PathBuf,
}

impl TempRepo {
    /// A new repository.
    #[must_use]
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("a temp dir: {error}"));
        // `dunce`: no `\\?\` prefix, as the product's own `common_dir` resolves, so paths compare equal.
        let root = dunce::canonicalize(dir.path())
            .unwrap_or_else(|error| panic!("the temp dir resolves: {error}"));
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "init"]);
        Self { dir, root }
    }

    /// The worktree root.
    #[must_use]
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// The temp directory that holds the repository.
    #[must_use]
    pub(crate) fn temp_dir(&self) -> &Path {
        self.dir.path()
    }

    /// The git common directory.
    #[must_use]
    pub(crate) fn common_dir(&self) -> PathBuf {
        self.root.join(".git")
    }

    /// `<common dir>/hex/console`, where the run files live.
    #[must_use]
    pub(crate) fn console_dir(&self) -> PathBuf {
        self.common_dir().join("hex").join("console")
    }

    /// Writes `text` to `rel` (parents created).
    pub(crate) fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{rel}: {error}"));
        }
        fs::write(&path, text).unwrap_or_else(|error| panic!("{rel}: {error}"));
    }

    /// Copies the whole tree of `src` into the repository root.
    pub(crate) fn copy_tree(&self, src: &Path) {
        copy_tree(src, &self.root);
    }

    /// Copies `crates/hex/tests/fixtures/console/` into the repository root.
    pub(crate) fn copy_fixtures(&self) {
        self.copy_tree(&fixture_dir());
    }

    /// Stages everything, commits with `message` and returns the commit id.
    pub(crate) fn commit_all(&self, message: &str) -> String {
        git(&self.root, &["add", "-A"]);
        git(
            &self.root,
            &["commit", "-q", "--allow-empty", "-m", message],
        );
        git(&self.root, &["rev-parse", "HEAD"])
    }
}

impl Default for TempRepo {
    fn default() -> Self {
        Self::new()
    }
}

/// A symlink at `link` to `target`, relative targets read from `link`'s directory. Windows needs
/// the kind up front (a directory link or a file link), taken from what `target` is now; a
/// dangling target is a file link.
pub(crate) fn symlink(target: &Path, link: &Path) {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = {
        // A relative link target with `/` does not resolve on Windows.
        let target = PathBuf::from(target.to_string_lossy().replace('/', "\\"));
        if link.parent().unwrap_or(link).join(&target).is_dir() {
            std::os::windows::fs::symlink_dir(&target, link)
        } else {
            std::os::windows::fs::symlink_file(&target, link)
        }
    };
    made.unwrap_or_else(|error| panic!("{}: {error}", link.display()));
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap_or_else(|error| panic!("{}: {error}", dst.display()));
    let entries = fs::read_dir(src).unwrap_or_else(|error| panic!("{}: {error}", src.display()));
    for entry in entries.flatten() {
        let target = dst.join(entry.file_name());
        // Path-safety fixtures are symlinks; following them would turn every escape case into a plain file.
        if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
            let link = fs::read_link(entry.path())
                .unwrap_or_else(|error| panic!("{}: {error}", entry.path().display()));
            symlink(&link, &target);
            continue;
        }
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target)
                .unwrap_or_else(|error| panic!("{}: {error}", target.display()));
        }
    }
}

/// `hex mcp` running as a child process.
pub(crate) struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Receiver<String>,
    stderr: Receiver<String>,
    port: u16,
    link_file: PathBuf,
    stderr_log: Vec<String>,
    next_id: u64,
}

fn lines_of(reader: impl std::io::Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

impl Server {
    /// Starts `hex mcp --print-link <file> <flags>` in `repo` and waits for its listening line.
    ///
    /// # Errors
    /// The server's stderr and exit status when it ends before listening,
    /// or a timeout message.
    pub(crate) fn start(repo: &TempRepo, flags: &[&str]) -> Result<Self, String> {
        Self::start_with_env(repo, flags, &[])
    }

    /// [`Self::start`] with extra environment variables for the server.
    ///
    /// # Errors
    /// As [`Self::start`].
    pub(crate) fn start_with_env(
        repo: &TempRepo,
        flags: &[&str],
        env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<Self, String> {
        let link_file = repo.temp_dir().join("first-hop-link");
        let mut command = hex_command();
        command.envs(env.iter().copied());
        command
            .arg("--root")
            .arg(repo.root())
            .arg("mcp")
            .arg("--print-link")
            .arg(&link_file)
            .args(flags)
            .current_dir(repo.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("hex mcp does not start: {error}"))?;
        let stdin = child.stdin.take();
        let stdout = lines_of(child.stdout.take().ok_or("no stdout pipe")?);
        let stderr = lines_of(child.stderr.take().ok_or("no stderr pipe")?);
        let mut server = Self {
            child,
            stdin,
            stdout,
            stderr,
            port: 0,
            link_file,
            stderr_log: Vec::new(),
            next_id: 0,
        };
        server.port = server.wait_for_listening()?;
        Ok(server)
    }

    fn wait_for_listening(&mut self) -> Result<u16, String> {
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.stderr.recv_timeout(left) {
                Ok(line) => {
                    self.stderr_log.push(line.clone());
                    if let Some(rest) = line.strip_prefix(LISTENING_PREFIX) {
                        let digits: String =
                            rest.chars().take_while(char::is_ascii_digit).collect();
                        return digits
                            .parse()
                            .map_err(|_| format!("no port in the listening line: {line}"));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "no `{LISTENING_PREFIX}<port>/` line within {WAIT:?}; stderr: {:?}",
                        self.stderr_log
                    ));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let status = self.child.wait().ok();
                    return Err(format!(
                        "hex mcp ended before listening (status {status:?}); stderr: {:?}",
                        self.stderr_log
                    ));
                }
            }
        }
    }

    /// The loopback port.
    #[must_use]
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// `http://127.0.0.1:<port>`.
    #[must_use]
    pub(crate) fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The first-hop URL `--print-link` wrote.
    ///
    /// # Errors
    /// The read error when the file is absent.
    pub(crate) fn first_hop_url(&self) -> Result<String, String> {
        fs::read_to_string(&self.link_file)
            .map(|text| text.trim().to_owned())
            .map_err(|error| format!("{}: {error}", self.link_file.display()))
    }

    /// Every stderr line seen so far.
    #[must_use]
    pub(crate) fn stderr_lines(&self) -> &[String] {
        &self.stderr_log
    }

    /// Sends one JSON-RPC request and returns its response, skipping
    /// notifications. Every stdout line must be a JSON-RPC frame.
    ///
    /// # Errors
    /// A message when stdout closes, a line is not JSON, or no answer comes in time.
    pub(crate) fn rpc(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .stdout
                .recv_timeout(left)
                .map_err(|error| format!("no answer to {method}: {error}"))?;
            let frame: Value = serde_json::from_str(&line)
                .map_err(|error| format!("stdout holds a non-JSON line {line:?}: {error}"))?;
            if frame.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
                return Err(format!("stdout holds a non-JSON-RPC frame: {line}"));
            }
            if frame.get("id") == Some(&json!(id)) {
                return Ok(frame);
            }
        }
    }

    /// Sends one JSON-RPC notification.
    ///
    /// # Errors
    /// A message when stdin is closed.
    pub(crate) fn notify(&mut self, method: &str, params: &Value) -> Result<(), String> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn send(&mut self, frame: &Value) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("stdin is closed")?;
        writeln!(stdin, "{frame}")
            .and_then(|()| stdin.flush())
            .map_err(|error| format!("writing to hex mcp: {error}"))
    }

    /// The MCP `initialize` handshake; returns the `initialize` result.
    ///
    /// # Errors
    /// A message when the server does not answer.
    pub(crate) fn initialize(&mut self) -> Result<Value, String> {
        let answer = self.rpc(
            "initialize",
            &json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "hex-contract-test", "version": "2.1.337"}
            }),
        )?;
        self.notify("notifications/initialized", &json!({}))?;
        Ok(answer)
    }

    /// Closes stdin: the end-of-input signal that must stop the server.
    pub(crate) fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// Waits up to `timeout` for the process to exit.
    ///
    /// # Errors
    /// A message when it is still running at the deadline.
    pub(crate) fn wait_exit(&mut self, timeout: Duration) -> Result<ExitStatus, String> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Ok(status),
                Ok(None) if Instant::now() < deadline => {
                    thread::park_timeout(Duration::from_millis(10));
                }
                Ok(None) => return Err(format!("hex mcp still runs after {timeout:?}")),
                Err(error) => return Err(error.to_string()),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stdin = None;
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
