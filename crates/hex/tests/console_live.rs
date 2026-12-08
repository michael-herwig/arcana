//! Live smoke of the console: a real Claude Code client runs headless against
//! `hex mcp` with the `hex-console-hooks` hooks installed in a throwaway
//! project, a comment posted over the WebSocket with the first-hop credential
//! reaches the session as one console-input frame, and the session's reply is
//! visible on the socket.
//!
//! The live test is `#[ignore]`d and starts a paid session: run it with
//! `HEX_PROBE_LIVE=1 HEX_PROBE_SCRATCH=<absolute dir> cargo test -p hex --test
//! console_live -- --ignored --exact live_comment_reaches_real_session`. It
//! needs `claude`, `grim`, `docker`, `git` and `bash` on `PATH`. The client's
//! own stored login is used in place: the test never reads, copies or prints
//! it, nor the first-hop link or the cookie. The unit tests below need none of
//! that and run by default.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Message, WebSocket};

#[path = "probes/live/mod.rs"]
mod live;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{block_on, crate_dir, hex_bin, http_client};
use live::headless::{Event, HeadlessRun, Transcript, parse_line};
use live::project::{is_nesting_marker, kit_dir, require_tools, scrub_env};

/// Spend cap of the one session, as the client's own `--max-budget-usd`.
const BUDGET_USD: f64 = 2.0;
/// Wall cap of the whole session; the process group is killed past it.
const WALL: Duration = Duration::from_secs(300);
/// How long the socket may take to show the second turn's end after it ended in the stream.
const SOCKET_WAIT: Duration = Duration::from_secs(20);

const RECORD: &str = "docs/live.md";
const PARAGRAPH: &str = "Select any words in this paragraph and comment.";
const SELECTED: &str = "this paragraph";
const COMMENT: &str = "Which paragraph?";
const FIRST_PROMPT: &str = "Reply with the single word ready. Call no tool.";
const SECOND_PROMPT: &str = "Reply with the single word done. Call no tool.";

const REPOSITORY: &str = "hexlive";
const VERSION: &str = "0.0.1";

// --- pure helpers -------------------------------------------------------------------

/// The shipped `hex-mcp` descriptor with its `[server]` table launching the
/// built binary directly: the shipped `ocx` form needs a published package.
fn render_descriptor(
    shipped: &str,
    hex: &Path,
    root: &Path,
    link: &Path,
) -> Result<String, String> {
    let (head, _) = shipped
        .split_once("[server]")
        .ok_or("the shipped descriptor has no [server] table")?;
    let timeout = shipped
        .lines()
        .find(|line| line.starts_with("timeout"))
        .unwrap_or("timeout = 86460000");
    let quote = |path: &Path| format!("{:?}", path.to_string_lossy());
    Ok(format!(
        "{head}[server]\ntransport = \"stdio\"\ncommand = {}\nargs = [\"--root\", {}, \"mcp\", \"--print-link\", {}]\n{timeout}\n",
        quote(hex),
        quote(root),
        quote(link),
    ))
}

/// The head of one `hex console input` frame as a hook output carries it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct FrameHead {
    id: String,
    kind: String,
    state: String,
    credential: String,
}

/// Every frame head in `text`.
fn frame_heads(text: &str) -> Vec<FrameHead> {
    const MARK: &str = "hex console input ";
    text.match_indices(MARK)
        .filter_map(|(at, _)| {
            let rest = text.get(at + MARK.len()..)?;
            let pairs: Vec<(&str, &str)> = rest
                .split_whitespace()
                .take(4)
                .filter_map(|token| token.split_once('='))
                .collect();
            let get = |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            };
            Some(FrameHead {
                id: get("id")?,
                kind: get("kind")?,
                state: get("state")?,
                credential: get("credential")?,
            })
        })
        .collect()
}

fn leaves<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => out.push(text),
        Value::Array(items) => items.iter().for_each(|item| leaves(item, out)),
        Value::Object(map) => map.values().for_each(|item| leaves(item, out)),
        _ => {}
    }
}

/// The distinct frame heads one `hook_response` stream line carries, wherever
/// in the line the client put the hook's output; empty for any other line.
fn hook_response_frames(line: &str) -> BTreeSet<FrameHead> {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return BTreeSet::new();
    };
    let is = |key: &str, want: &str| value.get(key).and_then(Value::as_str) == Some(want);
    if !(is("type", "system") && is("subtype", "hook_response")) {
        return BTreeSet::new();
    }
    let mut texts = Vec::new();
    leaves(&value, &mut texts);
    texts.into_iter().flat_map(frame_heads).collect()
}

/// The value of attribute `name` in the first tag of `html` that has `marker`.
fn tag_attr<'a>(html: &'a str, marker: &str, name: &str) -> Option<&'a str> {
    let at = html.find(marker)?;
    let start = html.get(..at)?.rfind('<')?;
    let tag = html.get(start..)?;
    let tag = tag.get(..tag.find('>')?)?;
    let needle = format!("{name}=\"");
    let from = tag.find(&needle)? + needle.len();
    let rest = tag.get(from..)?;
    rest.get(..rest.find('"')?)
}

/// The block key of the first `<p>` of the record page.
fn paragraph_block(html: &str) -> Option<&str> {
    html.match_indices("data-block=\"").find_map(|(at, _)| {
        let tag = html.get(html.get(..at)?.rfind('<')?..at)?;
        if !tag.starts_with("<p ") {
            return None;
        }
        let rest = html.get(at + "data-block=\"".len()..)?;
        rest.get(..rest.find('"')?)
    })
}

/// The port of a console URL; the URL itself carries a credential and is never printed.
fn port_of(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// True when `states` holds `working` and a later `idle`.
fn working_then_idle(states: &[String]) -> bool {
    states
        .iter()
        .position(|state| state == "working")
        .is_some_and(|at| {
            states
                .get(at + 1..)
                .is_some_and(|rest| rest.iter().any(|state| state == "idle"))
        })
}

/// The `state` of every `session` frame of `frames`, in order.
fn session_states(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .filter(|frame| frame.get("type").and_then(Value::as_str) == Some("session"))
        .filter_map(|frame| frame.pointer("/data/state").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

fn user_message(text: &str) -> String {
    json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}]}})
        .to_string()
}

fn action_id(n: u32) -> String {
    format!("01JEB{n:021}")
}

// --- the throwaway project ----------------------------------------------------------

/// The `registry:2` container; dropping it removes the container by its id.
struct Registry {
    container: String,
    port: u16,
}

impl Registry {
    fn start(name: &str) -> Result<Self, String> {
        let script = kit_dir().join("registry.sh");
        let out = Command::new("bash")
            .arg(&script)
            .args(["start", name])
            .output()
            .map_err(|error| format!("cannot run registry.sh: {error}"))?;
        // The guard holds the name until the id is known, so a failed lookup still stops it.
        let mut registry = Self {
            container: name.to_owned(),
            port: 0,
        };
        if !out.status.success() {
            return Err(format!(
                "registry.sh: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        registry.port = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .map_err(|_| "registry.sh printed no port".to_owned())?;
        let id = Command::new("docker")
            .args(["inspect", "--format", "{{.Id}}", name])
            .output()
            .map_err(|error| format!("cannot run docker inspect: {error}"))?;
        let id = String::from_utf8_lossy(&id.stdout).trim().to_owned();
        if !id.is_empty() {
            registry.container = id;
        }
        Ok(registry)
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        // Best effort: a container that is already gone is the goal state.
        let _ = Command::new("docker")
            .args(["rm", "--force", &self.container])
            .output();
    }
}

fn run_checked(
    program: &str,
    args: &[&str],
    cwd: &Path,
    env: &[(OsString, OsString)],
) -> Result<(), String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter().map(|(key, value)| (key, value)))
        .output()
        .map_err(|error| format!("cannot start {program}: {error}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{program} {}: exit {:?}\n{}{}",
        args.join(" "),
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// A git project with the console descriptor and hooks installed from a local
/// registry. Everything it owns goes when it is dropped.
struct Throwaway {
    // Dropped first: the container stops before its files go.
    registry: Registry,
    dir: TempDir,
    grim_vars: Vec<(String, String)>,
}

impl Throwaway {
    fn build(scratch: &Path) -> Result<Self, String> {
        fs::create_dir_all(scratch).map_err(|error| format!("scratch: {error}"))?;
        let dir = tempfile::Builder::new()
            .prefix("hex-console-live-")
            .tempdir_in(scratch)
            .map_err(|error| format!("run directory: {error}"))?;
        let root = dir.path();
        let suffix = root
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("the run directory has no name")?;
        let registry = Registry::start(&format!(
            "hex-console-live-reg-{}",
            suffix.trim_start_matches("hex-console-live-")
        ))?;
        // `project/.claude` is how grim detects the client to install into.
        for sub in ["project/.claude", "grim-home", "kit/hex-console-hooks"] {
            fs::create_dir_all(root.join(sub)).map_err(|error| format!("{sub}: {error}"))?;
        }
        let grim_vars = vec![
            (
                "GRIM_HOME".to_owned(),
                root.join("grim-home").to_string_lossy().into_owned(),
            ),
            (
                "GRIM_INSECURE_REGISTRIES".to_owned(),
                format!("127.0.0.1:{}", registry.port),
            ),
        ];
        let throwaway = Self {
            registry,
            dir,
            grim_vars,
        };
        throwaway.install()?;
        Ok(throwaway)
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn project(&self) -> PathBuf {
        self.root().join("project")
    }

    fn link_file(&self) -> PathBuf {
        self.root().join("first-hop-link")
    }

    fn install(&self) -> Result<(), String> {
        let (root, project) = (self.root(), self.project());
        let hex_dir = crate_dir().join("../../hex");
        let shipped = fs::read_to_string(hex_dir.join("hex-mcp.toml"))
            .map_err(|error| format!("hex-mcp.toml: {error}"))?;
        let descriptor = root.join("kit/hex-mcp.toml");
        fs::write(
            &descriptor,
            render_descriptor(&shipped, Path::new(hex_bin()), &project, &self.link_file())?,
        )
        .map_err(|error| format!("descriptor: {error}"))?;
        let hook_src = hex_dir.join("hex-console-hooks");
        let hook_dir = root.join("kit/hex-console-hooks");
        for entry in fs::read_dir(&hook_src).map_err(|error| format!("hook source: {error}"))? {
            let file = entry.map_err(|error| error.to_string())?.path();
            if let (true, Some(name)) = (file.is_file(), file.file_name()) {
                fs::copy(&file, hook_dir.join(name))
                    .map_err(|error| format!("hook copy: {error}"))?;
            }
        }
        fs::create_dir_all(project.join("docs")).map_err(|error| format!("docs: {error}"))?;
        fs::write(
            project.join(RECORD),
            format!("# Live record\n\n{PARAGRAPH}\n"),
        )
        .map_err(|error| format!("record: {error}"))?;

        let mut env = scrub_env(
            std::env::vars_os(),
            |key| key.starts_with("GRIM_"),
            &self.grim_vars,
        );
        env.push(("NO_COLOR".into(), "1".into()));
        let port = self.registry.port;
        let reference = |name: &str| format!("127.0.0.1:{port}/{REPOSITORY}/{name}:{VERSION}");
        let (hook_ref, mcp_ref) = (reference("hex-console-hooks"), reference("hex-mcp"));
        let (hook_path, mcp_path) = (
            hook_dir.to_string_lossy().into_owned(),
            descriptor.to_string_lossy().into_owned(),
        );
        for (cwd, program, args) in [
            (root, "grim", vec!["build", &hook_path, "--kind", "hook"]),
            (root, "grim", vec!["build", &mcp_path, "--kind", "mcp"]),
            (
                root,
                "grim",
                vec!["release", &hook_path, &hook_ref, "--kind", "hook"],
            ),
            (
                root,
                "grim",
                vec!["release", &mcp_path, &mcp_ref, "--kind", "mcp"],
            ),
            (&project, "git", vec!["init", "--quiet", "."]),
            (&project, "grim", vec!["init"]),
            (
                &project,
                "grim",
                vec!["config", "set", "options.experimental.hooks", "true"],
            ),
            (
                &project,
                "grim",
                vec!["add", &mcp_ref, "--kind", "mcp", "--trust-workspace"],
            ),
            (
                &project,
                "grim",
                vec!["add", &hook_ref, "--kind", "hook", "--trust-workspace"],
            ),
            (
                &project,
                "grim",
                vec!["install", "--client", "claude", "--trust-workspace"],
            ),
            (&project, "git", vec!["add", RECORD]),
            (
                &project,
                "git",
                vec![
                    "-c",
                    "user.name=hex-test",
                    "-c",
                    "user.email=hex@test.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "live record",
                ],
            ),
        ] {
            run_checked(program, &args, cwd, &env)?;
        }
        Ok(())
    }

    /// The environment of the client: the parent's without the nesting
    /// markers, plus grim's data root. The login stays where the client finds it.
    fn claude_env(&self) -> Vec<(OsString, OsString)> {
        scrub_env(std::env::vars_os(), is_nesting_marker, &self.grim_vars)
    }
}

// --- the client session -------------------------------------------------------------

/// One headless `claude` session fed turn by turn on stdin; the process group
/// is killed when the session drops.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    log: Vec<(Instant, String)>,
    deadline: Instant,
    keep: PathBuf,
}

impl Session {
    fn start(world: &Throwaway, keep: PathBuf) -> Result<Self, String> {
        let mut run = HeadlessRun::new(FIRST_PROMPT, &["Read"], BUDGET_USD, WALL);
        run.model = Some("sonnet".to_owned());
        let mut args = run
            .args(
                &world.project().join(".mcp.json"),
                &world.root().join("debug.log"),
            )
            .map_err(|error| error.to_string())?;
        args.extend(["--input-format".to_owned(), "stream-json".to_owned()]);
        let stderr = File::create(world.root().join("stderr.log"))
            .map_err(|error| format!("stderr log: {error}"))?;
        let mut command = Command::new("claude");
        command
            .args(&args)
            .env_clear()
            .envs(world.claude_env().iter().map(|(key, value)| (key, value)))
            .current_dir(world.project())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let started = Instant::now();
        let mut child = command
            .spawn()
            .map_err(|error| format!("cannot start claude: {error}"))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or("no stdout pipe")?;
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
            log: Vec::new(),
            deadline: started + WALL,
            keep,
        })
    }

    fn send(&mut self, text: &str) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("stdin is closed")?;
        writeln!(stdin, "{}", user_message(text))
            .and_then(|()| stdin.flush())
            .map_err(|error| format!("writing to claude: {error}"))
    }

    /// Reads stream lines until `done` accepts an event of one; `done` sees every event.
    fn wait_until(
        &mut self,
        what: &str,
        mut done: impl FnMut(&Event) -> bool,
    ) -> Result<(), String> {
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).map_err(|error| {
                format!(
                    "{what}: {error} (wall cap {WALL:?}, {} stream lines)",
                    self.log.len()
                )
            })?;
            let events = parse_line(&line).unwrap_or_default();
            self.log.push((Instant::now(), line));
            if events.iter().any(&mut done) {
                return Ok(());
            }
        }
    }

    /// One turn is over once its `Stop` hook answered and its `result` line came.
    fn wait_turn(&mut self, what: &str) -> Result<(), String> {
        let (mut stop, mut result) = (false, false);
        self.wait_until(what, move |event| {
            match event {
                Event::Hook(hook) if hook.event == "Stop" && hook.subtype == "hook_response" => {
                    stop = true;
                }
                Event::Result(_) => result = true,
                _ => {}
            }
            stop && result
        })
    }

    fn lines_from(&self, from: usize) -> impl Iterator<Item = &(Instant, String)> {
        self.log.iter().skip(from)
    }

    fn transcript(&self) -> Transcript {
        let text: Vec<&str> = self.log.iter().map(|(_, line)| line.as_str()).collect();
        Transcript::parse(&text.join("\n"))
    }

    /// Ends the input and waits for the client to exit within the wall cap.
    fn finish(&mut self) -> Result<(), String> {
        self.stdin = None;
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => self.log.push((Instant::now(), line)),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err("claude did not exit within the wall cap".to_owned());
                }
            }
        }
        self.child
            .wait()
            .map(|_| ())
            .map_err(|error| format!("waiting for claude: {error}"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        kill_group(self.child.id());
        let _ = self.child.wait();
        // Best effort: the stream holds no credential and is the evidence of a failed run.
        let text: Vec<&str> = self.log.iter().map(|(_, line)| line.as_str()).collect();
        let _ = fs::write(&self.keep, text.join("\n"));
    }
}

#[cfg(unix)]
fn kill_group(pid: u32) {
    // Best effort: the group may already be gone, which is the goal state.
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .output();
}

#[cfg(not(unix))]
fn kill_group(pid: u32) {
    // Best effort: the tree may already be gone, which is the goal state.
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .output();
}

// --- the console side ---------------------------------------------------------------

/// A client of the console's WebSocket with the link credential's cookie.
struct Console {
    port: u16,
    cookie: String,
}

impl Console {
    /// Exchanges the first-hop link for the session cookie. The link is read
    /// in place and neither kept nor printed.
    fn sign_in(link_file: &Path) -> Result<Self, String> {
        let url = fs::read_to_string(link_file)
            .map_err(|error| format!("first-hop link file: {error}"))?;
        let url = url.trim();
        let port = port_of(url).ok_or("the link names no loopback port")?;
        // A reqwest error names its URL, which here is the credential: strip it.
        let response = block_on(async { http_client().get(url).send().await })
            .map_err(|error| format!("first-hop exchange: {}", error.without_url()))?;
        if response.status().as_u16() != 303 {
            return Err(format!("first-hop exchange: status {}", response.status()));
        }
        let cookie = response
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .ok_or("the exchange set no cookie")?
            .to_owned();
        Ok(Self { port, cookie })
    }

    fn page(&self, path: &str) -> Result<String, String> {
        let url = format!("http://127.0.0.1:{}/r/{path}", self.port);
        let (status, body) = block_on(async {
            let response = http_client()
                .get(url)
                .header("Cookie", &self.cookie)
                .send()
                .await?;
            let status = response.status();
            Ok::<_, reqwest::Error>((status, response.text().await?))
        })
        .map_err(|error| format!("record page: {}", error.without_url()))?;
        if status.is_success() {
            Ok(body)
        } else {
            Err(format!("record page: status {status}"))
        }
    }

    fn connect(&self) -> Result<WebSocket<TcpStream>, String> {
        let port = self.port;
        let stream = TcpStream::connect(("127.0.0.1", port))
            .map_err(|error| format!("socket connect: {error}"))?;
        let mut request = format!("ws://127.0.0.1:{port}/ws/v1")
            .into_client_request()
            .map_err(|error| error.to_string())?;
        for (name, value) in [
            ("Cookie", self.cookie.clone()),
            ("Origin", format!("http://127.0.0.1:{port}")),
            ("Sec-WebSocket-Protocol", "hex.console.v1".to_owned()),
        ] {
            request.headers_mut().insert(
                name,
                value.parse().map_err(|_| format!("bad {name} header"))?,
            );
        }
        let (socket, _) = tokio_tungstenite::tungstenite::client(request, stream)
            .map_err(|error| format!("socket upgrade: {error}"))?;
        Ok(socket)
    }
}

fn send_frame(ws: &mut WebSocket<TcpStream>, frame: &Value) -> Result<(), String> {
    ws.send(Message::text(frame.to_string()))
        .map_err(|error| format!("socket send: {error}"))
}

/// Reads frames into `seen` until `done` accepts them or `within` passes.
fn read_until(
    ws: &mut WebSocket<TcpStream>,
    seen: &mut Vec<Value>,
    within: Duration,
    mut done: impl FnMut(&[Value]) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + within;
    loop {
        if done(seen) {
            return Ok(());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("no matching frame within {within:?}"));
        }
        ws.get_ref()
            .set_read_timeout(Some(left))
            .map_err(|error| format!("socket timeout: {error}"))?;
        match ws.read().map_err(|error| format!("socket read: {error}"))? {
            Message::Text(text) => seen.push(
                serde_json::from_str(text.as_str())
                    .map_err(|error| format!("socket frame: {error}"))?,
            ),
            Message::Close(frame) => return Err(format!("socket closed: {frame:?}")),
            _ => {}
        }
    }
}

/// Opens the socket, subscribes to `session` and `inbox`, posts the comment on
/// `SELECTED` and returns the socket, the frames seen through the ack and the
/// instant the comment was sent.
fn post_comment(console: &Console) -> Result<(WebSocket<TcpStream>, Vec<Value>, Instant), String> {
    let html = console.page(RECORD)?;
    let rev = tag_attr(&html, "id=\"record\"", "data-rev").ok_or("the page has no data-rev")?;
    let block = paragraph_block(&html).ok_or("the page has no paragraph block")?;
    let start = PARAGRAPH
        .find(SELECTED)
        .ok_or("selection is not in the paragraph")?;
    let end = start + SELECTED.len();
    let (prefix, suffix) = (
        PARAGRAPH.get(..start).unwrap_or_default(),
        PARAGRAPH.get(end..).unwrap_or_default(),
    );

    let mut ws = console.connect()?;
    let mut seen = Vec::new();
    read_until(&mut ws, &mut seen, Duration::from_secs(30), |frames| {
        frames
            .iter()
            .any(|frame| frame.get("type").and_then(Value::as_str) == Some("welcome"))
    })?;
    send_frame(
        &mut ws,
        &json!({"schema_version": 1, "id": action_id(1), "type": "hello", "data": {
            "subscriptions": [{"topic": "session"}, {"topic": "inbox"}],
            "pending_actions": []
        }}),
    )?;
    let id = action_id(2);
    let posted = Instant::now();
    send_frame(
        &mut ws,
        &json!({"schema_version": 1, "id": id, "type": "comment.create", "data": {
            "path": RECORD, "rev": rev, "proj_version": 1, "block": block,
            "exact": SELECTED, "prefix": prefix, "suffix": suffix,
            "start": start, "end": end, "body": COMMENT
        }}),
    )?;
    read_until(&mut ws, &mut seen, Duration::from_secs(30), |frames| {
        frames.iter().any(|frame| {
            frame.get("type").and_then(Value::as_str) == Some("ack")
                && frame.get("re").and_then(Value::as_str) == Some(id.as_str())
        })
    })?;
    let ack = seen
        .iter()
        .find(|frame| frame.get("re").and_then(Value::as_str) == Some(id.as_str()))
        .ok_or("no ack")?;
    if ack.get("outcome").and_then(Value::as_str) != Some("applied") {
        return Err(format!(
            "the comment was not applied: outcome {:?}, error {:?}",
            ack.get("outcome"),
            ack.pointer("/error/class")
        ));
    }
    Ok((ws, seen, posted))
}

// --- the run ------------------------------------------------------------------------

/// What one live run observed.
#[derive(Debug)]
struct Report {
    mcp_servers: Vec<(String, String)>,
    first_turn_frames: usize,
    /// One entry per second-turn `hook_response` line that carried a frame.
    deliveries: Vec<BTreeSet<FrameHead>>,
    delivery_mentions_comment: bool,
    latency: Option<Duration>,
    socket_states: Vec<String>,
    final_error: bool,
    cost_usd: Option<f64>,
    turns: Option<u64>,
}

fn drive(world: &Throwaway, scratch: &Path) -> Result<Report, String> {
    let mut session = Session::start(world, scratch.join("console-live-last-stream.jsonl"))?;
    session.send(FIRST_PROMPT)?;
    session.wait_turn("first turn")?;
    let first_turn_frames = session
        .lines_from(0)
        .filter(|(_, line)| !hook_response_frames(line).is_empty())
        .count();

    let console = Console::sign_in(&world.link_file())?;
    let (mut ws, mut frames, posted) = post_comment(&console)?;
    let after_ack = frames.len();
    let second_turn = session.log.len();
    session.send(SECOND_PROMPT)?;
    session.wait_turn("second turn")?;

    let deliveries: Vec<(Instant, BTreeSet<FrameHead>)> = session
        .lines_from(second_turn)
        .map(|(at, line)| (*at, hook_response_frames(line)))
        .filter(|(_, heads)| !heads.is_empty())
        .collect();
    let delivery_mentions_comment = session.lines_from(second_turn).any(|(_, line)| {
        !hook_response_frames(line).is_empty() && line.contains(COMMENT) && line.contains(SELECTED)
    });
    let latency = deliveries
        .first()
        .map(|(at, _)| at.saturating_duration_since(posted));

    // The socket may trail the stream by a moment; a miss is reported, not retried.
    let _ = read_until(&mut ws, &mut frames, SOCKET_WAIT, |seen| {
        working_then_idle(&session_states(seen.get(after_ack..).unwrap_or_default()))
    });
    let socket_states = session_states(frames.get(after_ack..).unwrap_or_default());
    drop(ws);

    session.finish()?;
    let transcript = session.transcript();
    let outcome = transcript.outcome();
    Ok(Report {
        mcp_servers: transcript
            .init()
            .map_or_else(Vec::new, |init| init.mcp_servers.clone()),
        first_turn_frames,
        deliveries: deliveries.into_iter().map(|(_, heads)| heads).collect(),
        delivery_mentions_comment,
        latency,
        socket_states,
        final_error: outcome.is_none_or(|outcome| outcome.is_error),
        cost_usd: transcript.cost_usd(),
        turns: outcome.and_then(|outcome| outcome.num_turns),
    })
}

/// One headless session, one comment: the comment's frame reaches the second
/// turn exactly once with `credential=link`, and the reply is live on the socket.
#[test]
#[ignore = "starts a paid client session: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn live_comment_reaches_real_session() {
    let scratch = live::require_opt_in();
    require_tools(&["claude", "grim", "docker", "git", "bash"])
        .unwrap_or_else(|error| panic!("{error}"));
    let world = Throwaway::build(&scratch).unwrap_or_else(|error| panic!("setup: {error}"));
    let report = drive(&world, &scratch).unwrap_or_else(|error| panic!("session: {error}"));
    println!(
        "console_live: sessions=1 turns={:?} cost_usd={:?} latency_ms={:?} socket_states={:?}",
        report.turns,
        report.cost_usd,
        report.latency.map(|latency| latency.as_millis()),
        report.socket_states
    );

    assert!(
        report
            .mcp_servers
            .iter()
            .any(|(name, status)| name == "hex-mcp" && status == "connected"),
        "hex-mcp is not connected: {:?}",
        report.mcp_servers
    );
    assert!(
        !report.final_error,
        "the session ended in an error: {report:?}"
    );
    assert_eq!(
        report.first_turn_frames, 0,
        "no frame exists before the comment: {report:?}"
    );
    assert_eq!(
        report.deliveries.len(),
        1,
        "the comment's frame arrives in exactly one second-turn hook output: {report:?}"
    );
    let heads: Vec<&FrameHead> = report.deliveries.iter().flatten().collect();
    assert_eq!(heads.len(), 1, "one frame in that output: {heads:?}");
    let frame = heads
        .first()
        .map_or_else(|| panic!("no frame"), |frame| *frame);
    assert_eq!(frame.kind, "comment", "{frame:?}");
    assert_eq!(frame.credential, "link", "{frame:?}");
    assert!(
        report.delivery_mentions_comment,
        "the frame carries the selection and the body"
    );
    assert!(
        working_then_idle(&report.socket_states),
        "the reply is live on the socket: {:?}",
        report.socket_states
    );
}

// --- unit tests ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_LINE: &str = r#"{"type":"system","subtype":"hook_response","hook_event":"UserPromptSubmit","output":"{\"hookSpecificOutput\":{\"additionalContext\":\"hex console input id=01J kind=comment state=new credential=link at=2026-12-05T10:00:00Z\\nSelection: this paragraph\\nWhich paragraph?\"}}"}"#;

    #[test]
    fn the_descriptor_launches_the_built_binary() {
        let shipped = fs::read_to_string(crate_dir().join("../../hex/hex-mcp.toml")).unwrap();
        let text = render_descriptor(
            &shipped,
            Path::new("/b/hex"),
            Path::new("/p"),
            Path::new("/r/link"),
        )
        .unwrap();
        assert!(text.contains("command = \"/b/hex\""), "{text}");
        assert!(
            text.contains("args = [\"--root\", \"/p\", \"mcp\", \"--print-link\", \"/r/link\"]"),
            "{text}"
        );
        let server = text.split_once("[server]").unwrap().1;
        assert!(!server.contains("ocx"), "{text}");
        assert!(text.contains("timeout = 86460000"), "{text}");
        assert!(text.contains("description = "), "{text}");
        assert!(
            render_descriptor(
                "no table",
                Path::new("/b"),
                Path::new("/p"),
                Path::new("/l")
            )
            .is_err()
        );
    }

    #[test]
    fn a_hook_response_line_yields_its_frame_once() {
        let frames = hook_response_frames(FRAME_LINE);
        let frame = frames.iter().next().unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(
            (frame.id.as_str(), frame.kind.as_str(), frame.state.as_str()),
            ("01J", "comment", "new")
        );
        assert_eq!(frame.credential, "link");
    }

    #[test]
    fn only_hook_response_lines_count() {
        let other = FRAME_LINE.replace("hook_response", "hook_started");
        assert!(hook_response_frames(&other).is_empty());
        assert!(hook_response_frames("not json").is_empty());
        assert!(hook_response_frames(r#"{"type":"assistant"}"#).is_empty());
    }

    #[test]
    fn the_page_gives_rev_and_paragraph_block() {
        let html = r#"<main><section id="record" data-rev="abc123" class="r"><h1 data-block="h">T</h1><p data-block="p-7">x</p></section></main>"#;
        assert_eq!(tag_attr(html, "id=\"record\"", "data-rev"), Some("abc123"));
        assert_eq!(paragraph_block(html), Some("p-7"));
        assert_eq!(paragraph_block("<h1 data-block=\"h\">"), None);
        assert_eq!(tag_attr("<div>", "id=\"record\"", "data-rev"), None);
    }

    #[test]
    fn the_port_is_read_from_a_loopback_url() {
        assert_eq!(port_of("http://127.0.0.1:4821/link/abc"), Some(4821));
        assert_eq!(port_of("http://example.com:80/"), None);
    }

    #[test]
    fn the_reply_shows_as_working_then_idle() {
        let state = |name: &str| json!({"type": "session", "data": {"state": name}});
        let frames = [
            state("idle"),
            json!({"type": "ack"}),
            state("working"),
            state("idle"),
        ];
        let states = session_states(&frames);
        assert_eq!(states, ["idle", "working", "idle"]);
        assert!(working_then_idle(&states));
        assert!(!working_then_idle(&[
            "idle".to_owned(),
            "working".to_owned()
        ]));
        assert!(!working_then_idle(&[]));
    }

    #[test]
    fn a_user_message_is_one_stream_json_line() {
        let line = user_message("hi");
        assert!(!line.contains('\n'));
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["type"], "user");
        assert_eq!(value["message"]["content"][0]["text"], "hi");
    }
}
