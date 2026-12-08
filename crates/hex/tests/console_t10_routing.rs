//! A comment routed to another session through the gate, end to end: two real
//! `hex mcp` sessions of one clone, the real `hex gate` daemon between a
//! paired browser and them, and the real `hex hook` command for the hook
//! events. The browser's frames are the input of `/ws/v1` on a session host;
//! the daemon signs them and the session dispatches them as `paired`.
//!
//! Contracts: C-3436, `adr_0030` C-3050 (routed item, rungs R1 and R2 only),
//! the receiver rules of S-3460.
//!
//! Each test owns a throwaway user environment, its own ports and its own
//! sessions, so nothing touches the user's state or a running daemon. Keys,
//! cookies and secrets are made at run time.

#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use hex::console::paths;
use hex::gate::proto::{self, GateFile};
use hex::paths::Dirs;
use hex_testkit::gate::{GateEnv, sha256_hex};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Message, WebSocket};

/// The longest a test waits for something that must happen; it bounds a hang,
/// never an assertion about speed.
const GUARD: Duration = Duration::from_secs(30);

/// The session that serves the page the browser sends from.
const HERE: &str = "aaaaaaaa-1111-4000-8000-000000000001";
/// The session the comments are sent to.
const THERE: &str = "bbbbbbbb-2222-4000-8000-000000000002";

const RECORD: &str = "docs/routed.md";
const RECORD_TEXT: &str = include_str!("fixtures/t10/routing/routed.md");

const LISTENING: &str = "hex console: listening on http://127.0.0.1:";

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

fn str_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer)?.as_str()
}

async fn until_async<T, F: std::future::Future<Output = Option<T>>>(
    what: &str,
    mut probe: impl FnMut() -> F,
) -> T {
    let deadline = Instant::now() + GUARD;
    loop {
        if let Some(found) = probe().await {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A port free on both loopback families, found by binding and letting go.
fn free_port() -> u16 {
    loop {
        let v4 = ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)), "bind a port");
        let port = ok(v4.local_addr(), "the port").port();
        match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {}
            _ => return port,
        }
    }
}

fn private_file(path: &Path, bytes: &[u8]) {
    ok(fs::write(path, bytes), "write a file");
    ok(
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)),
        "restrict a file",
    );
}

/// A run-time random token: no literal in this file is a credential.
fn token() -> String {
    format!("{}{}", hex::ulid::next(), hex::ulid::next()).to_ascii_lowercase()
}

#[cfg(not(target_os = "macos"))]
fn layout(env: &GateEnv) -> Dirs {
    Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
}

#[cfg(target_os = "macos")]
fn layout(env: &GateEnv) -> Dirs {
    let base = env.root().join("Library").join("Application Support");
    ok(fs::create_dir_all(&base), "create the support directory");
    ok(
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)),
        "restrict the support directory",
    );
    Dirs::from_bases(&base, &base, None)
}

/// The built `hex`, the one this test package runs.
fn hex_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hex"))
}

/// The built binary's gate invocation; the session splits it on whitespace.
const GATE_INVOCATION: &str = concat!(env!("CARGO_BIN_EXE_hex"), " gate");

// --- one user, one port, one daemon ------------------------------------------------

struct Rig {
    env: GateEnv,
    dirs: Dirs,
    port: u16,
    opener: PathBuf,
}

impl Rig {
    fn new() -> Self {
        let env = ok(GateEnv::new(), "the gate environment");
        let dirs = layout(&env);
        ok(fs::create_dir_all(dirs.config()), "create the config dir");
        let port = free_port();
        private_file(
            &dirs.config().join("gate.toml"),
            format!("port = {port}\n").as_bytes(),
        );
        let opener = env.root().join("opener.sh");
        ok(
            fs::write(&opener, "#!/bin/sh\nexit 0\n"),
            "write the opener",
        );
        ok(
            fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)),
            "make the opener runnable",
        );
        Self {
            env,
            dirs,
            port,
            opener,
        }
    }

    /// The user environment and the debug-build variables, on `command`.
    fn prepare<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        self.env.apply(command);
        for name in ["SSH_CONNECTION", "WSL_DISTRO_NAME", "WSL_INTEROP"] {
            command.env_remove(name);
        }
        command
            .env("HEX_GATE_INVOCATION", GATE_INVOCATION)
            .env("HEX_GATE_OPENER", &self.opener)
            .env("HEX_GATE_POLL_MS", "100")
    }

    fn gate_host(&self) -> String {
        format!("hex-gate.localhost:{}", self.port)
    }

    fn session_host(&self, server_id: &str) -> String {
        format!(
            "s-{}.hex-gate.localhost:{}",
            server_id.to_ascii_lowercase(),
            self.port
        )
    }

    fn origin(&self) -> String {
        format!("http://{}", self.gate_host())
    }

    fn gate_file(&self) -> Option<GateFile> {
        proto::from_slice(&fs::read(self.dirs.run().join("gate.json")).ok()?).ok()
    }

    async fn daemon(&self) -> GateFile {
        until_async("the daemon to serve", || async {
            let serving = fs::read_to_string(self.dirs.state().join("log").join("gate.log"))
                .is_ok_and(|log| log.contains("phase=serving"));
            self.gate_file().filter(|_| serving)
        })
        .await
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(file) = self.gate_file() {
            let pid = nix::unistd::Pid::from_raw(i32::try_from(file.pid).unwrap_or(0));
            nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL).ok();
        }
    }
}

// --- HTTP --------------------------------------------------------------------------

struct Reply {
    status: u16,
    headers: reqwest::header::HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn cookie(&self, name: &str) -> Option<String> {
        self.headers
            .get_all("set-cookie")
            .iter()
            .filter_map(|line| line.to_str().ok())
            .find_map(|line| {
                line.split(';')
                    .next()?
                    .strip_prefix(&format!("{name}="))
                    .map(str::to_owned)
            })
    }
}

fn http() -> reqwest::Client {
    ok(
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(GUARD)
            .build(),
        "an HTTP client",
    )
}

impl Rig {
    /// One request to the origin listener with `host` as its `Host`.
    async fn send(
        &self,
        method: &str,
        host: &str,
        path: &str,
        headers: &[(&str, String)],
        body: Option<Vec<u8>>,
    ) -> Reply {
        let method = ok(reqwest::Method::from_bytes(method.as_bytes()), "a method");
        let mut request = http()
            .request(method, format!("http://127.0.0.1:{}{path}", self.port))
            .header("host", host);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        if let Some(body) = body {
            request = request.body(body);
        }
        let response = ok(request.send().await, "the request");
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = ok(response.bytes().await, "the body").to_vec();
        Reply {
            status,
            headers,
            body,
        }
    }

    async fn get(&self, host: &str, path: &str, cookie: Option<&str>) -> Reply {
        let mut headers = vec![("sec-fetch-site", "same-origin".to_owned())];
        if let Some(cookie) = cookie {
            headers.push(("cookie", cookie.to_owned()));
        }
        self.send("GET", host, path, &headers, None).await
    }

    async fn post(&self, host: &str, path: &str, cookie: Option<&str>, body: &Value) -> Reply {
        let mut headers = vec![
            ("content-type", "application/json".to_owned()),
            ("accept", "application/json".to_owned()),
            ("origin", format!("http://{host}")),
            ("sec-fetch-site", "same-origin".to_owned()),
        ];
        if let Some(cookie) = cookie {
            headers.push(("cookie", cookie.to_owned()));
        }
        self.send(
            "POST",
            host,
            path,
            &headers,
            Some(body.to_string().into_bytes()),
        )
        .await
    }
}

// --- a paired browser --------------------------------------------------------------

/// A browser that is paired: its cookie and its device key, written into the
/// pairing table before the daemon starts, as a finished pairing leaves them.
struct Browser {
    id: String,
    cookie: String,
    key: SigningKey,
}

impl Browser {
    fn seed(rig: &Rig) -> Self {
        let key = loop {
            let mut seed = [0_u8; 32];
            ok(getrandom::fill(&mut seed), "random bytes");
            if let Ok(key) = SigningKey::from_slice(&seed) {
                break key;
            }
        };
        let browser = Self {
            id: format!("pr-{}", token().chars().take(12).collect::<String>()),
            cookie: token(),
            key,
        };
        let now = hex::console::now_rfc3339();
        let stamp = format!("{}Z", now.get(..19).unwrap_or_default());
        let table = json!({
            "schema_version": 1,
            "pairings": [{
                "id": browser.id,
                "origin": rig.origin(),
                "created": stamp,
                "last_seen": stamp,
                "cookie_sha256": sha256_hex(browser.cookie.as_bytes()),
                "device_jwk": browser.jwk(),
                "ua": "a routing test browser",
            }],
        });
        ok(rig.dirs.prepare(), "prepare the state directories");
        private_file(
            &rig.dirs.state().join("pairings.json"),
            table.to_string().as_bytes(),
        );
        browser
    }

    fn jwk(&self) -> Value {
        let point = self.key.verifying_key().to_sec1_point(false);
        let bytes = point.as_bytes();
        json!({
            "kty": "EC",
            "crv": "P-256",
            "x": B64.encode(bytes.get(1..33).unwrap_or_default()),
            "y": B64.encode(bytes.get(33..65).unwrap_or_default()),
        })
    }

    fn proof(&self, purpose: &str, nonce: &str, binding: &str) -> String {
        let message = format!("hex-gate.device.v1\n{purpose}\n{nonce}\n{binding}");
        let signature: Signature = self.key.sign(message.as_bytes());
        B64.encode(signature.to_bytes())
    }

    fn gate_cookie(&self) -> String {
        format!("hex_gate={}", self.cookie)
    }

    /// Waits until the overview lists `server_id`.
    async fn listed(&self, rig: &Rig, server_id: &str) {
        rig.daemon().await;
        until_async("the session in the overview", || async {
            let reply = rig
                .get(
                    &rig.gate_host(),
                    "/api/v1/sessions",
                    Some(&self.gate_cookie()),
                )
                .await;
            reply
                .json()
                .get("sessions")?
                .as_array()?
                .iter()
                .any(|row| row["server_id"] == server_id)
                .then_some(())
        })
        .await;
    }

    /// The whole way into a session: a proof for `enter`, the ticket, and the
    /// `hex_gs` cookie it is exchanged for.
    async fn enter(&self, rig: &Rig, server_id: &str) -> String {
        let challenge = rig
            .post(
                &rig.gate_host(),
                "/api/v1/challenge",
                Some(&self.gate_cookie()),
                &json!({}),
            )
            .await;
        assert_eq!(challenge.status, 200, "{}", challenge.text());
        let nonce = some(str_at(&challenge.json(), "/nonce"), "a nonce").to_owned();
        let entered = rig
            .post(
                &rig.gate_host(),
                "/api/v1/enter",
                Some(&self.gate_cookie()),
                &json!({
                    "server_id": server_id,
                    "path": "/",
                    "nonce": nonce,
                    "signature": self.proof("enter", &nonce, server_id),
                }),
            )
            .await;
        assert_eq!(entered.status, 200, "{}", entered.text());
        let url = some(str_at(&entered.json(), "/url"), "an enter url").to_owned();
        let target = some(url.strip_prefix("http://"), "an http url");
        let (host, path) = some(target.split_once('/'), "a path");
        let redeemed = rig
            .send(
                "GET",
                host,
                &format!("/{path}"),
                &[("sec-fetch-site", "same-site".to_owned())],
                None,
            )
            .await;
        assert_eq!(redeemed.status, 303, "{}", redeemed.text());
        some(redeemed.cookie("hex_gs"), "a hex_gs cookie")
    }
}

// --- a clone with two sessions -----------------------------------------------------

fn git(dir: &Path, args: &[&str]) {
    let output = ok(
        Command::new("git")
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
            .output(),
        "git starts",
    );
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// One clone with the record committed and a second worktree: the two places
/// a session of this clone runs.
struct Clone {
    _dir: tempfile::TempDir,
    main: PathBuf,
    second: PathBuf,
}

impl Clone {
    fn new() -> Self {
        let dir = ok(tempfile::tempdir(), "a temp directory");
        let base = ok(dir.path().canonicalize(), "the directory resolves");
        let main = base.join("main");
        let second = base.join("second");
        ok(fs::create_dir_all(&main), "create the clone");
        git(&main, &["init", "-q", "-b", "main"]);
        let record = main.join(RECORD);
        ok(
            fs::create_dir_all(some(record.parent(), "a record directory")),
            "create docs",
        );
        ok(fs::write(&record, RECORD_TEXT), "write the record");
        git(&main, &["add", "-A"]);
        git(&main, &["commit", "-q", "-m", "init"]);
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "second",
                &second.to_string_lossy(),
            ],
        );
        Self {
            _dir: dir,
            main,
            second,
        }
    }

    /// The common directory both worktrees share.
    fn common(&self) -> PathBuf {
        self.main.join(".git")
    }

    /// The stored inbox item `id` of `session`.
    fn item(&self, session: &str, id: &str) -> Option<Value> {
        let dir = paths::inbox_dir(&self.common(), session).ok()?;
        let text = fs::read_to_string(paths::inbox_file(&dir, id).ok()?).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn items_of(&self, session: &str) -> usize {
        paths::inbox_dir(&self.common(), session)
            .ok()
            .and_then(|dir| fs::read_dir(dir).ok())
            .map_or(0, |dir| dir.flatten().count())
    }

    fn event(&self, id: &str) -> Option<Value> {
        let file = paths::comment_file(&self.common(), RECORD, id).ok()?;
        serde_json::from_str(&fs::read_to_string(file).ok()?).ok()
    }
}

// --- a session: `hex mcp` in a worktree --------------------------------------------

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Receiver<String>,
    root: PathBuf,
    port: u16,
    server_id: String,
    hook_secret: String,
    link: PathBuf,
    id: String,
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

impl Session {
    /// Starts `hex mcp` in `root`, binds it to session `id` with a
    /// `SessionStart` event and completes the MCP handshake. The first session
    /// starts the daemon.
    async fn start(rig: &Rig, root: &Path, id: &str) -> Self {
        let link = rig.env.root().join(format!("first-hop-{id}"));
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command);
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("HEX_INVOCATION")
            .arg("--root")
            .arg(root)
            .arg("mcp")
            .arg("--print-link")
            .arg(&link)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = ok(command.spawn(), "hex mcp starts");
        let stdin = child.stdin.take();
        let replies = lines_of(some(child.stdout.take(), "a stdout pipe"));
        let diagnostics = lines_of(some(child.stderr.take(), "a stderr pipe"));
        let mut port = 0;
        let deadline = Instant::now() + GUARD;
        while port == 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            let said = ok(diagnostics.recv_timeout(left), "the listening line");
            if let Some(rest) = said.strip_prefix(LISTENING) {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                port = ok(digits.parse(), "the port");
            }
        }
        // Keep draining stderr so the session never blocks on a full pipe.
        thread::spawn(move || while diagnostics.recv().is_ok() {});
        let (server_id, hook_secret) = registration_of(root);
        let mut session = Self {
            child,
            stdin,
            stdout: replies,
            root: root.to_path_buf(),
            port,
            server_id,
            hook_secret,
            link,
            id: id.to_owned(),
        };
        session
            .ingest(&json!({"v": 1, "event": "SessionStart", "session_id": id}))
            .await;
        session.initialize();
        session
    }

    fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// One hook call to the session's ingest route.
    async fn ingest(&self, input: &Value) {
        let answer = ok(
            http()
                .post(format!("{}/hook/v1/ingest", self.base()))
                .header("X-Hex-Hook", &self.hook_secret)
                .header("Content-Type", "application/json")
                .body(input.to_string())
                .send()
                .await,
            "the ingest answers",
        );
        assert!(answer.status().is_success(), "ingest: {}", answer.status());
    }

    fn send(&mut self, frame: &Value) {
        let stdin = some(self.stdin.as_mut(), "stdin is open");
        ok(
            writeln!(stdin, "{frame}").and_then(|()| stdin.flush()),
            "writing to hex mcp",
        );
    }

    /// The MCP handshake: the client's name is what the daemon is told.
    fn initialize(&mut self) {
        self.send(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "hex-routing-test", "version": "2.1.337"},
            },
        }));
        let deadline = Instant::now() + GUARD;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = ok(self.stdout.recv_timeout(left), "the initialize answer");
            let frame: Value = ok(serde_json::from_str(&line), "a JSON-RPC line");
            if frame.get("id") == Some(&json!(1)) {
                break;
            }
        }
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}));
    }

    /// The `name=value` cookie the first-hop link of this session sets: the
    /// credential of its own loopback console, which is `link`.
    async fn login(&self) -> String {
        let url = ok(fs::read_to_string(&self.link), "the first-hop link");
        let exchange = ok(http().get(url.trim()).send().await, "the exchange");
        let pair = exchange
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next());
        some(pair, "a cookie").to_owned()
    }

    /// `hex hook <event>` as the client runs it for this session; its stdout.
    fn hook(&self, rig: &Rig, event: &str) -> String {
        let payload = json!({
            "session_id": self.id,
            "hook_event_name": event,
            "cwd": self.root.display().to_string(),
            "tool_name": "Edit",
            "tool_use_id": "toolu_1",
            "tool_input": {"file_path": "/work/notes.md"},
            "prompt_id": format!("p-{event}"),
            "prompt": "go on",
            "agent_id": "",
        });
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command);
        let mut child = ok(
            command
                .arg("--root")
                .arg(&self.root)
                .args(["hook", event])
                .current_dir(&self.root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn(),
            "hex hook starts",
        );
        if let Some(mut pipe) = child.stdin.take() {
            ok(
                pipe.write_all(payload.to_string().as_bytes()),
                "the payload",
            );
        }
        let output = ok(child.wait_with_output(), "hex hook ends");
        assert!(output.status.success(), "hex hook {event} exits 0");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// Ends the session as a crash does: the process dies, its lock stays.
    fn kill(&mut self) {
        ok(self.child.kill(), "kill the session");
        ok(self.child.wait(), "reap the session");
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stdin = None;
        if matches!(self.child.try_wait(), Ok(None)) {
            self.child.kill().ok();
        }
        self.child.wait().ok();
    }
}

/// The server id and hook secret of the server registered for `root`.
fn registration_of(root: &Path) -> (String, String) {
    let common = ok(paths::common_dir(root), "the common directory");
    let found = ok(fs::read_dir(paths::servers_dir(&common)), "the servers")
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .find_map(|entry| {
            let record: Value = serde_json::from_slice(&fs::read(entry.path()).ok()?).ok()?;
            let worktree = record.get("worktree")?.as_str()?;
            (Path::new(worktree).canonicalize().ok()? == root).then_some(record)
        });
    let record = some(found, "a registration for the worktree");
    let text = |key: &str| str_at(&record, &format!("/{key}")).map(str::to_owned);
    (
        some(text("server_id"), "a server id"),
        some(text("hook_secret"), "a hook secret"),
    )
}

// --- a browser socket --------------------------------------------------------------

/// A blocking client of `/ws/v1`: on a session host through the gate with the
/// `hex_gs` cookie, or on the session's loopback port with its own cookie.
struct Socket {
    socket: WebSocket<TcpStream>,
}

impl Socket {
    fn open(port: u16, host: &str, cookie: &str) -> Self {
        let stream = ok(TcpStream::connect((Ipv4Addr::LOCALHOST, port)), "connect");
        ok(stream.set_read_timeout(Some(GUARD)), "a read timeout");
        let mut request = ok(
            format!("ws://{host}/ws/v1").into_client_request(),
            "a socket request",
        );
        let headers = request.headers_mut();
        for (name, value) in [
            ("Origin", format!("http://{host}")),
            ("Sec-Fetch-Site", "same-origin".to_owned()),
            ("Sec-WebSocket-Protocol", "hex.console.v1".to_owned()),
            ("Cookie", cookie.to_owned()),
        ] {
            headers.insert(name, ok(value.parse(), name));
        }
        let (socket, _) = ok(
            tokio_tungstenite::tungstenite::client(request, stream),
            "the upgrade",
        );
        Self { socket }
    }

    /// The `hello` a session's own socket wants before an action; the relay
    /// reaches the session over HTTP and needs none.
    fn hello(&mut self) {
        let frame = json!({
            "schema_version": 1, "id": hex::ulid::next(), "type": "hello",
            "data": {"subscriptions": [], "pending_actions": []},
        });
        ok(
            self.socket.send(Message::text(frame.to_string())),
            "send hello",
        );
    }

    /// Sends one action and returns its ack, whatever frames come first.
    fn act(&mut self, id: &str, kind: &str, data: &Value) -> Value {
        let frame = json!({"schema_version": 1, "id": id, "type": kind, "data": data});
        ok(self.socket.send(Message::text(frame.to_string())), "send");
        loop {
            match ok(self.socket.read(), "an ack in time") {
                Message::Text(text) => {
                    let got: Value = ok(serde_json::from_str(text.as_str()), "a frame");
                    if got.get("type") == Some(&json!("ack")) && got.get("re") == Some(&json!(id)) {
                        return got;
                    }
                }
                Message::Close(frame) => panic!("the socket closed: {frame:?}"),
                _ => {}
            }
        }
    }
}

/// The data of a `comment.create` on the whole record, sent `to` a session.
fn comment(to: &str, body: &str) -> Value {
    json!({
        "path": RECORD, "rev": sha256_hex(RECORD_TEXT.as_bytes()), "proj_version": 1,
        "block": "", "exact": "", "prefix": "", "suffix": "", "start": 0, "end": 0,
        "body": body, "part": "record-top", "to": to,
    })
}

fn rung_of(item: &Value) -> String {
    item["rung"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Two sessions of one clone behind one daemon, and a paired browser entered
/// into the first.
struct World {
    rig: Rig,
    clone: Clone,
    here: Session,
    there: Session,
    entered: Entered,
}

struct Entered {
    host: String,
    gs: String,
}

impl World {
    async fn new() -> Self {
        let rig = Rig::new();
        let browser = Browser::seed(&rig);
        let clone = Clone::new();
        let here = Session::start(&rig, &clone.main, HERE).await;
        let there = Session::start(&rig, &clone.second, THERE).await;
        browser.listed(&rig, &here.server_id).await;
        let host = rig.session_host(&here.server_id);
        let gs = browser.enter(&rig, &here.server_id).await;
        Self {
            rig,
            clone,
            here,
            there,
            entered: Entered { host, gs },
        }
    }

    fn socket(&self) -> Socket {
        Socket::open(
            self.rig.port,
            &self.entered.host,
            &format!("hex_gs={}", self.entered.gs),
        )
    }

    /// The record page the gate serves for the first session.
    async fn page(&self) -> String {
        let reply = self
            .rig
            .get(
                &self.entered.host,
                &format!("/r/{RECORD}"),
                Some(&format!("hex_gs={}", self.entered.gs)),
            )
            .await;
        assert_eq!(reply.status, 200, "the relayed page: {}", reply.text());
        reply.text()
    }
}

// --- the tests ---------------------------------------------------------------------

/// A `comment.create` with `to` over the gate yields one routed item in the
/// target's inbox, a resend writes nothing, and the item is read at R1 and
/// R2 and never at a stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_comment_routed_through_the_gate_reaches_the_other_session_at_r1_and_r2() {
    let world = World::new().await;
    let mut socket = world.socket();

    let id = hex::ulid::next();
    let item = format!("c{id}");
    let ack = socket.act(&id, "comment.create", &comment(THERE, "Look at this."));
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(ack["outcome"], "applied", "{ack}");
    assert_eq!(ack["data"]["item"], item.as_str(), "{ack}");

    let routed = some(world.clone.item(THERE, &item), "the routed item");
    assert_eq!(routed["routed_from"], HERE, "{routed}");
    assert_eq!(routed["credential"], "paired", "{routed}");
    assert_eq!(routed["kind"], "comment", "{routed}");
    assert_eq!(routed["state"], "pending", "{routed}");
    assert!(
        world.clone.item(HERE, &item).is_none(),
        "the serving session holds nothing"
    );
    let event = some(world.clone.event(&item), "the stored event");
    assert_eq!(
        (&event["to"], &event["credential"]),
        (&json!(THERE), &json!("paired"))
    );

    // A resend of the action id writes nothing new.
    let again = socket.act(&id, "comment.create", &comment(THERE, "Look at this."));
    assert_eq!(again["ok"], true, "{again}");
    assert_eq!(world.clone.items_of(THERE), 1, "one item after the resend");
    assert_eq!(world.clone.item(THERE, &item), Some(routed));

    // R3 never carries it.
    let stop = world.there.hook(&world.rig, "Stop");
    assert!(!stop.contains("block"), "a stop is not blocked: {stop}");
    let held = some(world.clone.item(THERE, &item), "the item after the stop");
    assert_eq!(held["state"], "pending", "{held}");

    // R1: between tool calls.
    let line = format!(
        "routed from: session {}",
        HERE.chars().take(8).collect::<String>()
    );
    let batch = world.there.hook(&world.rig, "PostToolBatch");
    assert!(batch.contains(&line), "the frame names the sender: {batch}");
    let handed = some(world.clone.item(THERE, &item), "the item after R1");
    assert_eq!(
        (handed["state"].as_str(), rung_of(&handed).as_str()),
        (Some("handed_off"), "r1")
    );

    // R2: at the user's prompt.
    let second_id = hex::ulid::next();
    let second = format!("c{second_id}");
    let ack = socket.act(&second_id, "comment.create", &comment(THERE, "And this."));
    assert_eq!(ack["ok"], true, "{ack}");
    let prompt = world.there.hook(&world.rig, "UserPromptSubmit");
    assert!(
        prompt.contains(&line),
        "the prompt frame names the sender: {prompt}"
    );
    let read = some(world.clone.item(THERE, &second), "the second item");
    assert_eq!(rung_of(&read), "r2", "{read}");
}

/// A target that ended answers `conflict` and writes nothing; the page the
/// gate serves lists the live target in "Send to" and marks it ended after.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_ended_target_answers_conflict_and_the_page_lists_the_live_one() {
    let mut world = World::new().await;
    let option = format!("<option value=\"{THERE}\" data-gate-only hidden");

    let page = world.page().await;
    assert!(
        page.contains(&format!("{option}>")),
        "a live target is listed: {page}"
    );

    world.there.kill();
    let mut socket = world.socket();
    let id = hex::ulid::next();
    let ack = socket.act(&id, "comment.create", &comment(THERE, "Anyone there?"));
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(ack["outcome"], "not_applied", "{ack}");
    assert_eq!(ack["error"]["class"], "conflict", "{ack}");
    assert_eq!(ack["error"]["message"], "session ended", "{ack}");
    assert_eq!(world.clone.items_of(THERE), 0, "nothing reached the target");
    assert!(
        world.clone.event(&format!("c{id}")).is_none(),
        "no event was written"
    );

    let page = world.page().await;
    assert!(
        page.contains(&format!("{option} disabled>")),
        "the dead target is disabled: {page}"
    );
}

/// The control: the same comment on the session's own loopback console, which
/// carries `link`, is refused as `policy`. Only the gate makes it `paired`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_same_comment_without_the_gate_is_policy() {
    let world = World::new().await;
    let cookie = world.here.login().await;
    let host = format!("127.0.0.1:{}", world.here.port);
    let mut socket = Socket::open(world.here.port, &host, &cookie);
    socket.hello();

    let id = hex::ulid::next();
    let ack = socket.act(&id, "comment.create", &comment(THERE, "Over the wire."));
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(ack["error"]["class"], "policy", "{ack}");
    assert_eq!(
        ack["error"]["message"],
        "sending to another session needs the gate"
    );
    assert_eq!(world.clone.items_of(THERE), 0, "nothing reached the target");
}
