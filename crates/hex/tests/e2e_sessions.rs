//! The daemon and real `hex mcp` sessions, in separate processes: the built
//! `hex gate` starts itself through the session's start command
//! (`HEX_GATE_INVOCATION`), sessions register, a paired browser lists and
//! enters them, and a signed answer travels from the click to
//! `hex consent verify`.
//!
//! Every test owns a throwaway user environment (`GateEnv`), a port found by
//! binding, an opener script that records instead of opening a browser and
//! its own sessions, so nothing touches the user's state or a running daemon.
//! Debug builds read the variables the timers and the opener answer to. Keys,
//! cookies, device keys and secrets are made at run time.

#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use hex::gate::proto::{self, GateFile};
use hex::paths::Dirs;
use hex::queue::types::{
    Blocks, Class, Kind, Question, QuestionOption, SCHEMA_VERSION as QUEUE_SCHEMA,
};
use hex::rundir::RunDir;
use hex_testkit::gate::{GateEnv, sha256_hex};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};

/// The longest a test waits for something that must happen; it bounds a
/// hang, never an assertion about speed.
const GUARD: Duration = Duration::from_secs(30);

/// For the waits the daemon's own timers set: a heartbeat is 60 s.
const LONG: Duration = Duration::from_secs(150);

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

/// The string at JSON pointer `pointer`.
fn str_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer)?.as_str()
}

/// True when `value`'s string at `pointer` is `expected`.
fn is_str(value: &Value, pointer: &str, expected: &str) -> bool {
    str_at(value, pointer) == Some(expected)
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

async fn until_within<T>(limit: Duration, what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(found) = probe() {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn until<T>(what: &str, probe: impl FnMut() -> Option<T>) -> T {
    until_within(GUARD, what, probe).await
}

/// Like [`until`], for a probe that has to ask over the network.
async fn until_async<T, F: std::future::Future<Output = Option<T>>>(
    limit: Duration,
    what: &str,
    mut probe: impl FnMut() -> F,
) -> T {
    let deadline = Instant::now() + limit;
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

fn layout(env: &GateEnv) -> Dirs {
    Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
}

/// The built binary's gate invocation; the session splits it on whitespace.
const GATE_INVOCATION: &str = concat!(env!("CARGO_BIN_EXE_hex"), " gate");

/// A `hex gate` command of the built binary.
fn gate_command() -> Command {
    let mut command = Command::new(hex_bin());
    command.arg("gate");
    command
}

/// The built `hex`.
fn hex_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hex"))
}

// ---------------------------------------------------------------------
// One user, one port, one daemon
// ---------------------------------------------------------------------

struct Rig {
    env: GateEnv,
    dirs: Dirs,
    port: u16,
    marker: PathBuf,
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
        let marker = env.root().join("opened.txt");
        let opener = env.root().join("opener.sh");
        let text = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n",
            marker.display()
        );
        ok(fs::write(&opener, text), "write the opener");
        ok(
            fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)),
            "make the opener runnable",
        );
        Self {
            env,
            dirs,
            port,
            marker,
            opener,
        }
    }

    /// The user environment and the debug-build variables, on `command`.
    fn prepare<'a>(&self, command: &'a mut Command, extra: &[(&str, &str)]) -> &'a mut Command {
        self.env.apply(command);
        // A session that opens no browser by itself would hide the offer.
        for name in ["SSH_CONNECTION", "WSL_DISTRO_NAME", "WSL_INTEROP"] {
            command.env_remove(name);
        }
        command
            .env("HEX_GATE_INVOCATION", GATE_INVOCATION)
            .env("HEX_GATE_OPENER", &self.opener)
            .env("HEX_GATE_POLL_MS", "100")
            .envs(extra.iter().copied())
    }

    fn gate_host(&self) -> String {
        format!("hex-gate.localhost:{}", self.port)
    }

    fn session_host(&self, server_id: &str) -> String {
        let label = server_id.to_ascii_lowercase();
        format!("s-{label}.hex-gate.localhost:{}", self.port)
    }

    fn origin(&self) -> String {
        format!("http://{}", self.gate_host())
    }

    fn run_path(&self, name: &str) -> PathBuf {
        self.dirs.run().join(name)
    }

    fn state_path(&self, name: &str) -> PathBuf {
        self.dirs.state().join(name)
    }

    /// `gate.json`, once a daemon wrote it.
    fn gate_file(&self) -> Option<GateFile> {
        proto::from_slice(&fs::read(self.run_path("gate.json")).ok()?).ok()
    }

    /// The daemon's `gate.json`, once it serves.
    async fn daemon(&self) -> GateFile {
        until("the daemon to serve", || {
            let serving = fs::read_to_string(self.state_path("log").join("gate.log"))
                .is_ok_and(|log| log.contains("phase=serving"));
            self.gate_file().filter(|_| serving)
        })
        .await
    }

    fn control_token(&self) -> String {
        ok(
            fs::read_to_string(self.run_path("control.token")),
            "the control token",
        )
    }

    fn audit_lines(&self) -> Vec<Value> {
        fs::read_to_string(self.state_path("audit.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// Runs `hex gate <args>` as this user.
    fn gate_cli(&self, args: &[&str]) -> std::process::Output {
        let mut command = gate_command();
        self.prepare(&mut command, &[]);
        ok(command.args(args).output(), "hex gate runs")
    }

    /// Ends the daemon of this user, whatever state it is in.
    fn kill_daemon(&self) {
        if let Some(file) = self.gate_file() {
            let pid = nix::unistd::Pid::from_raw(i32::try_from(file.pid).unwrap_or(0));
            let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL);
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.kill_daemon();
    }
}

// ---------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------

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

    fn header(&self, name: &str) -> Option<String> {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    }

    /// The value of the cookie `name` this reply sets.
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

    /// A navigation or fetch of the page script on `host`.
    async fn get(&self, host: &str, path: &str, cookie: Option<&str>) -> Reply {
        let mut headers = vec![("sec-fetch-site", "same-origin".to_owned())];
        if let Some(cookie) = cookie {
            headers.push(("cookie", cookie.to_owned()));
        }
        self.send("GET", host, path, &headers, None).await
    }

    /// A same-origin JSON `POST` of the page script on `host`.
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

    /// `GET /control/v1/status` as the daemon's own CLI asks it.
    async fn status(&self, file: &GateFile) -> Value {
        let answer = ok(
            http()
                .get(format!(
                    "http://127.0.0.1:{}/control/v1/status",
                    file.control_port
                ))
                .bearer_auth(self.control_token())
                .send()
                .await,
            "status",
        );
        assert_eq!(answer.status(), 200);
        ok(answer.json().await, "the status body")
    }
}

// ---------------------------------------------------------------------
// A paired browser
// ---------------------------------------------------------------------

/// A browser that is paired: its cookie and its device key, written into the
/// pairing table before the daemon starts, as a finished pairing leaves them.
struct Browser {
    id: String,
    cookie: String,
    key: SigningKey,
}

impl Browser {
    fn new() -> Self {
        let key = loop {
            let mut seed = [0_u8; 32];
            ok(getrandom::fill(&mut seed), "random bytes");
            if let Ok(key) = SigningKey::from_slice(&seed) {
                break key;
            }
        };
        Self {
            id: format!("pr-{}", token().chars().take(12).collect::<String>()),
            cookie: token(),
            key,
        }
    }

    /// A paired browser the daemon of `rig` finds in its state at start.
    fn seed(rig: &Rig) -> Self {
        let browser = Self::new();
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
                "ua": "an end-to-end test browser",
            }],
        });
        ok(rig.dirs.prepare(), "prepare the state directories");
        private_file(
            &rig.state_path("pairings.json"),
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

    /// `GET /api/v1/sessions` as this browser.
    async fn sessions(&self, rig: &Rig) -> Value {
        let reply = rig
            .get(
                &rig.gate_host(),
                "/api/v1/sessions",
                Some(&self.gate_cookie()),
            )
            .await;
        assert_eq!(reply.status, 200, "{}", reply.text());
        reply.json()
    }

    /// The listing row of `server_id`, once the daemon has it.
    async fn row(&self, rig: &Rig, server_id: &str) -> Value {
        rig.daemon().await;
        until_async(GUARD, "the session in the overview", || async {
            self.sessions(rig)
                .await
                .get("sessions")?
                .as_array()?
                .iter()
                .find(|row| row["server_id"] == server_id)
                .cloned()
        })
        .await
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

// ---------------------------------------------------------------------
// A session: `hex mcp` in its own repository
// ---------------------------------------------------------------------

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Receiver<String>,
    _repo: tempfile::TempDir,
    root: PathBuf,
    port: u16,
    server_id: String,
    hook_secret: String,
    link: PathBuf,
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

const LISTENING: &str = "hex console: listening on http://127.0.0.1:";

impl Session {
    /// Starts `hex mcp` in a new repository and completes the MCP handshake.
    /// `name` is the session id the client's first hook call gives it; the
    /// daemon is started by this session when none runs.
    async fn start(rig: &Rig, name: &str, extra: &[(&str, &str)]) -> Self {
        let repo = ok(tempfile::tempdir(), "a temp repository");
        let root = ok(repo.path().canonicalize(), "the repository resolves");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let first_hop = rig.env.root().join(format!("first-hop-{name}"));
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command, extra);
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("HEX_INVOCATION")
            .arg("--root")
            .arg(&root)
            .arg("mcp")
            .arg("--print-link")
            .arg(&first_hop)
            .current_dir(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = ok(command.spawn(), "hex mcp starts");
        let stdin = child.stdin.take();
        let stdout = lines_of(some(child.stdout.take(), "a stdout pipe"));
        let stderr = lines_of(some(child.stderr.take(), "a stderr pipe"));
        let mut port = 0;
        let deadline = Instant::now() + GUARD;
        while port == 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = ok(stderr.recv_timeout(left), "the listening line");
            if let Some(rest) = line.strip_prefix(LISTENING) {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                port = ok(digits.parse(), "the port");
            }
        }
        // Keep draining stderr so the session never blocks on a full pipe.
        thread::spawn(move || while stderr.recv().is_ok() {});
        let servers = root.join(".git/hex/console/servers");
        let registration = ok(fs::read_dir(&servers), "the servers directory")
            .flatten()
            .find(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .map(|entry| entry.path());
        let registration = some(registration, "a registration file");
        let server_id = some(
            registration.file_stem().and_then(|stem| stem.to_str()),
            "a server id",
        )
        .to_owned();
        let record: Value = ok(
            serde_json::from_slice(&ok(fs::read(&registration), "the registration")),
            "the registration is JSON",
        );
        let hook_secret = some(str_at(&record, "/hook_secret"), "a hook secret").to_owned();
        let mut session = Self {
            child,
            stdin,
            stdout,
            _repo: repo,
            root,
            port,
            server_id,
            hook_secret,
            link: first_hop,
        };
        session
            .ingest(&json!({"v": 1, "event": "SessionStart", "session_id": name}))
            .await;
        session.initialize();
        session
    }

    fn common(&self) -> PathBuf {
        self.root.join(".git")
    }

    /// The `name=value` cookie the first-hop link of this session sets: the
    /// credential of its own loopback console.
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
                "clientInfo": {"name": "hex-e2e-test", "version": "2.1.337"},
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

    /// Writes a decision of `class` into the session's queue; its id.
    fn raise(&self, class: Class, title: &str) -> String {
        let id = hex::ulid::record_id();
        let option = |key: &str, label: &str| QuestionOption {
            key: key.to_owned(),
            label: label.to_owned(),
            consequence: format!("{label} is what happens"),
            value: None,
        };
        let question = Question {
            schema_version: QUEUE_SCHEMA,
            id: id.clone(),
            kind: Kind::Decision,
            artifact: None,
            goal: ".agents/goals/g.md".to_owned(),
            raised_by: "meta".to_owned(),
            branch: "main".to_owned(),
            worktree: self.root.display().to_string(),
            created: hex::console::now_rfc3339(),
            expires_at: "2099-01-01T00:00:00Z".to_owned(),
            question: title.to_owned(),
            options: vec![option("a", "Do it"), option("b", "Leave it")],
            recommended: "b".to_owned(),
            rationale: "The end-to-end test needs one open decision.".to_owned(),
            blocks: Blocks::default(),
            acts: Vec::new(),
            supersedes: None,
            caused_by: None,
            class,
            class_reasons: match class {
                Class::OneWay => vec!["door.data_loss".to_owned()],
                Class::TwoWay => Vec::new(),
            },
            doors_sha: None,
            source: None,
            source_rev: None,
        };
        let bytes = ok(question.encode(), "the question is valid");
        let run = ok(RunDir::open(&self.common(), true), "the run directory");
        ok(
            run.publish(&["queue", &id], "question.json", &bytes),
            "publish the question",
        );
        id
    }

    /// Ends the session as a client does: its input closes.
    fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// Waits for the process to end.
    async fn exited(&mut self) -> std::process::ExitStatus {
        until("the session to exit", || {
            self.child.try_wait().ok().flatten()
        })
        .await
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stdin = None;
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------------
// A session starts the daemon of a paired user
// ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_session_starts_the_daemon_of_a_paired_user_and_opens_no_page() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    assert!(rig.gate_file().is_none(), "no daemon runs yet");

    let session = Session::start(&rig, "sess-s3302", &[]).await;
    let decision = session.raise(Class::OneWay, "Drop the legacy table?");
    let file = rig.daemon().await;
    assert!(file.paired, "the daemon found the pairing");

    let row = browser.row(&rig, &session.server_id).await;
    until_async(GUARD, "the open decision", || async {
        let row = browser.row(&rig, &session.server_id).await;
        row["decisions"]
            .as_array()
            .is_some_and(|all| all.iter().any(|one| one["id"] == decision.as_str()))
            .then_some(())
    })
    .await;
    assert_eq!(row["server_id"], session.server_id.as_str());

    // The one_way decision would have asked for a pairing page if nobody was paired.
    assert!(!rig.marker.exists(), "the opener ran: no page was to open");
    assert!(
        !rig.state_path("pair-offer.json").exists(),
        "no offer was made"
    );

    // The overview loads.
    let page = rig
        .get(&rig.gate_host(), "/", Some(&browser.gate_cookie()))
        .await;
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(
        page.header("content-type")
            .is_some_and(|kind| kind.starts_with("text/html")),
        "an HTML page"
    );
}

/// The control: the same session of a user nobody has paired makes the one
/// pairing offer the paired user was spared.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unpaired_user_gets_the_offer_the_paired_one_was_spared() {
    let rig = Rig::new();
    let session = Session::start(&rig, "sess-control", &[]).await;
    session.raise(Class::OneWay, "Drop the legacy table?");
    let file = rig.daemon().await;
    assert!(!file.paired);

    let opened = until("the pairing page to open", || {
        fs::read_to_string(&rig.marker)
            .ok()
            .filter(|text| !text.is_empty())
    })
    .await;
    let page = Path::new(opened.trim());
    assert!(
        page.starts_with(rig.dirs.run())
            && page
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("html")),
        "the opener got the page in the runtime directory: {opened}"
    );
}

// ---------------------------------------------------------------------
// Two sessions, one open decision each
// ---------------------------------------------------------------------

/// True when `text` sits straight after the opening tag of an agent-text box.
fn boxed(page: &str, text: &str) -> bool {
    let Some(at) = page.find(text) else {
        return false;
    };
    let head = page.get(..at).unwrap_or_default();
    head.rfind('<')
        .and_then(|open| head.get(open..))
        .is_some_and(|tag| tag.ends_with('>') && tag.contains("data-agent-text"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_sessions_are_listed_with_their_decisions_boxed_as_agent_text() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let first = Session::start(&rig, "sess-one", &[]).await;
    let second = Session::start(&rig, "sess-two", &[]).await;
    // Markup in a title is text: it reaches the page escaped, inside the box.
    let first_decision = first.raise(Class::OneWay, "First <b>drop</b> & 'go'");
    let second_decision = second.raise(Class::TwoWay, "Second: rename the flag?");
    rig.daemon().await;

    let page = until_async(GUARD, "both decisions in the overview page", || async {
        let page = rig
            .get(&rig.gate_host(), "/", Some(&browser.gate_cookie()))
            .await;
        let text = page.text();
        (page.status == 200
            && text.contains("Second: rename the flag?")
            && text.contains("First &lt;b&gt;drop&lt;/b&gt; &amp; &#39;go&#39;"))
        .then_some(text)
    })
    .await;
    assert!(boxed(
        &page,
        "First &lt;b&gt;drop&lt;/b&gt; &amp; &#39;go&#39;"
    ));
    assert!(boxed(&page, "Second: rename the flag?"));
    assert!(
        !page.contains("<b>drop</b>"),
        "the agent's markup never reaches the page as markup"
    );

    for (session, decision) in [(&first, &first_decision), (&second, &second_decision)] {
        let row = browser.row(&rig, &session.server_id).await;
        let listed: Vec<&str> = row["decisions"]
            .as_array()
            .map_or_default(|all| all.iter().filter_map(|one| str_at(one, "/id")).collect());
        assert_eq!(listed, [decision.as_str()], "one open decision each");
    }
}

// ---------------------------------------------------------------------
// The browser's socket on a session host
// ---------------------------------------------------------------------

mod socket {
    use std::net::{Ipv4Addr, TcpStream};

    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::protocol::Message;
    use tokio_tungstenite::tungstenite::{WebSocket, client};

    use super::GUARD;

    /// A blocking client of `/ws/v1` on a session host.
    pub(crate) struct Browser {
        socket: WebSocket<TcpStream>,
    }

    impl Browser {
        pub(crate) fn open(port: u16, host: &str, gs: &str) -> Result<Self, String> {
            let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .map_err(|error| error.to_string())?;
            stream
                .set_read_timeout(Some(GUARD))
                .map_err(|error| error.to_string())?;
            let mut request = format!("ws://{host}/ws/v1")
                .into_client_request()
                .map_err(|error| error.to_string())?;
            let headers = request.headers_mut();
            for (name, value) in [
                ("Origin", format!("http://{host}")),
                ("Sec-Fetch-Site", "same-origin".to_owned()),
                ("Sec-WebSocket-Protocol", "hex.console.v1".to_owned()),
                ("Cookie", format!("hex_gs={gs}")),
            ] {
                headers.insert(
                    name,
                    value.parse().map_err(|error| format!("{name}: {error}"))?,
                );
            }
            let (socket, _) = client(request, stream).map_err(|error| error.to_string())?;
            Ok(Self { socket })
        }

        /// The code the socket closes with; `None` when it ends without one.
        pub(crate) fn read_close(&mut self) -> Option<u16> {
            loop {
                match self.socket.read() {
                    Ok(Message::Close(frame)) => return frame.map(|f| u16::from(f.code)),
                    Ok(_) => {}
                    Err(_) => return None,
                }
            }
        }
    }
}

/// A session that is entered through the overview: its host, the `hex_gs`
/// cookie of the browser's entry and a socket the relay carries.
struct Entered {
    host: String,
    gs: String,
    socket: socket::Browser,
}

async fn enter(rig: &Rig, browser: &Browser, session: &Session) -> Entered {
    let host = rig.session_host(&session.server_id);
    browser.row(rig, &session.server_id).await;
    let gs = browser.enter(rig, &session.server_id).await;
    let page = rig.get(&host, "/", Some(&format!("hex_gs={gs}"))).await;
    assert_eq!(page.status, 200, "the relayed page: {}", page.text());
    let socket = ok(
        socket::Browser::open(rig.port, &host, &gs),
        "the relayed socket",
    );
    Entered { host, gs, socket }
}

impl Entered {
    async fn fetch(&self, rig: &Rig) -> Reply {
        rig.get(&self.host, "/", Some(&format!("hex_gs={}", self.gs)))
            .await
    }
}

fn error_class(reply: &Reply) -> String {
    str_at(&reply.json(), "/error/class")
        .unwrap_or_default()
        .to_owned()
}

// ---------------------------------------------------------------------
// The session ends while a page is open
// ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_exits_cleanly_unregisters_and_leaves_the_overview() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let mut session = Session::start(&rig, "sess-leaves", &[]).await;
    let stays = Session::start(&rig, "sess-stays", &[]).await;
    browser.row(&rig, &session.server_id).await;
    browser.row(&rig, &stays.server_id).await;

    session.close_stdin();
    assert!(session.exited().await.success(), "a clean exit");

    // The unregister came from the session itself: no heartbeat lapse is waited for.
    until_async(GUARD, "the row to leave the overview", || async {
        let listing = browser.sessions(&rig).await;
        let rows = listing["sessions"].as_array()?;
        (rows
            .iter()
            .all(|row| row["server_id"] != session.server_id.as_str())
            && rows
                .iter()
                .any(|row| row["server_id"] == stays.server_id.as_str()))
        .then_some(())
    })
    .await;
}

/// A clean session exit ends the page's socket with a terminal code: the
/// session's own 4010 (the relay passes 4000-4099 through) or the daemon's
/// 4101 when the registration goes first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_exits_cleanly_closes_the_socket_terminally_and_the_next_get_is_404() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let mut session = Session::start(&rig, "sess-clean", &[]).await;
    let mut entered = enter(&rig, &browser, &session).await;

    session.close_stdin();
    assert!(session.exited().await.success(), "a clean exit");

    let code = entered.socket.read_close();
    assert!(matches!(code, Some(4010 | 4101)), "{code:?}");
    let next = until_async(GUARD, "the unregistered session to answer 404", || async {
        let reply = entered.fetch(&rig).await;
        (reply.status == 404).then_some(reply)
    })
    .await;
    assert_eq!(error_class(&next), "not_found");
    // The unregister came from the session itself: the listing lost the row.
    let listing = browser.sessions(&rig).await;
    assert!(
        listing["sessions"].as_array().is_some_and(|rows| rows
            .iter()
            .all(|row| row["server_id"] != session.server_id.as_str())),
        "{listing}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_killed_session_closes_the_socket_4101_then_502_and_404_once_its_registration_lapses() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let mut session = Session::start(&rig, "sess-killed", &[]).await;
    let mut entered = enter(&rig, &browser, &session).await;

    session.kill();

    assert_eq!(entered.socket.read_close(), Some(4101));
    let at_once = entered.fetch(&rig).await;
    assert_eq!(at_once.status, 502, "{}", at_once.text());
    assert_eq!(error_class(&at_once), "unavailable");

    // The registration lives 150 s after the last heartbeat; nothing renews it.
    let later = until_async(
        LONG + Duration::from_secs(30),
        "the registration to lapse",
        || async {
            let reply = entered.fetch(&rig).await;
            (reply.status == 404).then_some(reply)
        },
    )
    .await;
    assert_eq!(error_class(&later), "not_found");
}

// ---------------------------------------------------------------------
// The daemon is killed
// ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_killed_daemon_is_started_again_at_the_next_heartbeat_and_the_session_registers_again() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let session = Session::start(&rig, "sess-respawn", &[]).await;
    respawned(&rig, &browser, &session).await;
}

/// The pages of the sessions reconnect: the browser enters a session again
/// through the daemon that replaced the killed one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_entered_again_through_the_daemon_that_replaced_a_killed_one() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let session = Session::start(&rig, "sess-respawn-page", &[]).await;
    respawned(&rig, &browser, &session).await;
    let gs = browser.enter(&rig, &session.server_id).await;
    let page = rig
        .get(
            &rig.session_host(&session.server_id),
            "/",
            Some(&format!("hex_gs={gs}")),
        )
        .await;
    assert_eq!(page.status, 200, "{}", page.text());
}

/// Kills the daemon and waits for the session's next heartbeat to start
/// another one, and for the session to be listed there.
async fn respawned(rig: &Rig, browser: &Browser, session: &Session) {
    let first = rig.daemon().await;
    browser.row(rig, &session.server_id).await;

    rig.kill_daemon();

    // The session's heartbeat finds nobody and runs the start command again.
    let second = until_within(LONG, "a new daemon", || {
        rig.gate_file()
            .filter(|file| file.pid != first.pid && process_alive(file.pid))
    })
    .await;
    assert_ne!(second.pid, first.pid);
    let again = rig.daemon().await;
    assert_eq!(again.pid, second.pid);

    // The new daemon holds the session again and the browser still lists it.
    let row = until_async(GUARD, "the session in the new daemon", || async {
        let listing = browser.sessions(rig).await;
        listing
            .get("sessions")?
            .as_array()?
            .iter()
            .find(|row| is_str(row, "/server_id", &session.server_id))
            .cloned()
    })
    .await;
    assert!(is_str(&row, "/server_id", &session.server_id));
}

fn process_alive(pid: u32) -> bool {
    let pid = nix::unistd::Pid::from_raw(i32::try_from(pid).unwrap_or(0));
    nix::sys::signal::kill(pid, None).is_ok()
}

// ---------------------------------------------------------------------
// No session for the idle time
// ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_daemon_without_sessions_drains_at_the_idle_time_and_frees_its_lock() {
    let rig = Rig::new();
    let idle = "2000";
    let mut command = gate_command();
    rig.prepare(&mut command, &[("HEX_GATE_IDLE_MS", idle)]);
    let mut daemon = ok(
        command
            .arg("serve")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn(),
        "serve starts",
    );
    rig.daemon().await;

    // A registered session holds the daemon past the idle time.
    let mut session = Session::start(&rig, "sess-idle", &[("HEX_GATE_IDLE_MS", idle)]).await;
    until_async(GUARD, "the session to register", || async {
        let file = rig.gate_file()?;
        let status = rig.status(&file).await;
        let rows = status.get("sessions")?.as_array()?;
        (!rows.is_empty()).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(3_000)).await;
    assert!(
        matches!(daemon.try_wait(), Ok(None)),
        "a daemon with a session stays"
    );

    // The session ends: the idle clock starts, and the daemon drains and exits 0.
    session.close_stdin();
    assert!(session.exited().await.success());
    let status = until_within(GUARD, "the daemon to exit", || {
        daemon.try_wait().ok().flatten()
    })
    .await;
    assert_eq!(status.code(), Some(0), "a drain exits 0");

    // The head is persisted: the last line of the log is the stop entry.
    let lines = rig.audit_lines();
    let last = some(lines.last(), "an audit line");
    assert_eq!(last["event"], "stop");
    let head: Value = ok(
        serde_json::from_slice(&ok(fs::read(rig.state_path("audit.head")), "audit.head")),
        "audit.head is JSON",
    );
    assert_eq!(head["seq"], last["seq"]);
    let text = ok(fs::read_to_string(rig.state_path("audit.jsonl")), "the log");
    let last_line = some(text.lines().last(), "a last line");
    assert_eq!(head["head"], sha256_hex(last_line.as_bytes()).as_str());

    // The lock is free: a new daemon starts at once.
    let mut again = gate_command();
    rig.prepare(&mut again, &[]);
    let output = ok(again.args(["start", "--json"]).output(), "start runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let started: Value = ok(serde_json::from_slice(&output.stdout), "start prints JSON");
    assert_eq!(started["outcome"], "started", "{started}");
}

// ---------------------------------------------------------------------
// The click
// ---------------------------------------------------------------------

/// The content of `<meta name="NAME" content="…">`.
fn meta(page: &str, name: &str) -> Option<String> {
    let (_, rest) = page.split_once(&format!("<meta name=\"{name}\" content=\""))?;
    Some(rest.split_once('"')?.0.to_owned())
}

impl Browser {
    /// Renders the confirm view of `decision` and returns its display nonce.
    async fn render(&self, rig: &Rig, server_id: &str, decision: &str) -> String {
        let page = rig
            .get(
                &rig.gate_host(),
                &format!("/confirm/{server_id}/{decision}"),
                Some(&self.gate_cookie()),
            )
            .await;
        assert_eq!(page.status, 200, "{}", page.text());
        some(meta(&page.text(), "hex-display-nonce"), "a display nonce")
    }

    /// An honest click: a challenge, and a proof of `consent` over the display
    /// nonce, the option and the note.
    async fn click(&self, rig: &Rig, display: &str, option: &str) -> Reply {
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
        let binding = format!("{display}\n{option}\n");
        rig.post(
            &rig.gate_host(),
            "/api/v1/consent",
            Some(&self.gate_cookie()),
            &json!({
                "display_nonce": display,
                "option": option,
                "device": {"nonce": nonce, "sig": self.proof("consent", &nonce, &binding)},
            }),
        )
        .await
    }
}

/// The time a view must be on screen before a click counts, plus a margin.
const ARM: Duration = Duration::from_millis(1_300);

impl Session {
    /// `hex consent verify <id> --decision <id> --json` as the agent runs it.
    fn verify(&self, rig: &Rig, id: &str) -> (Option<i32>, Value) {
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command, &[]);
        let output = ok(
            command
                .arg("--root")
                .arg(&self.root)
                .args(["consent", "verify", id, "--decision", id, "--json"])
                .current_dir(&self.root)
                .output(),
            "hex consent verify runs",
        );
        let body = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
        (output.status.code(), body)
    }

    fn answer(&self, id: &str) -> Option<Value> {
        let bytes = fs::read(self.common().join("hex/queue").join(id).join("answer.json")).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_signed_answer_goes_from_the_click_to_hex_consent_verify_exit_0() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let session = Session::start(&rig, "sess-click", &[]).await;
    session.start_goal("sess-click");
    let id = session.raise(Class::OneWay, "Drop the legacy table?");
    until_async(GUARD, "the decision in the overview", || async {
        browser.row(&rig, &session.server_id).await["decisions"]
            .as_array()
            .is_some_and(|all| all.iter().any(|one| one["id"] == id.as_str()))
            .then_some(())
    })
    .await;

    let display = browser.render(&rig, &session.server_id, &id).await;
    // A click before the arm signs nothing.
    let early = browser.click(&rig, &display, "b").await;
    assert_eq!(early.status, 403, "{}", early.text());
    assert_eq!(early.json()["reason"], "too_early");
    assert!(
        session.answer(&id).is_none(),
        "an early click answers nothing"
    );

    let display = browser.render(&rig, &session.server_id, &id).await;
    tokio::time::sleep(ARM).await;
    let clicked = browser.click(&rig, &display, "b").await;
    assert_eq!(clicked.status, 200, "{}", clicked.text());
    assert_eq!(clicked.json()["outcome"], "applied", "{}", clicked.text());

    let answer = some(session.answer(&id), "the stored answer");
    assert_eq!(answer["credential"], "signed");
    assert_eq!(answer["option"], "b");
    let events: Vec<(String, Value)> = rig
        .audit_lines()
        .into_iter()
        .map(|line| (line["event"].as_str().unwrap_or_default().to_owned(), line))
        .collect();
    let consent = some(
        events.iter().find(|(name, _)| name == "consent"),
        "a consent entry",
    );
    assert_eq!(consent.1["decision_id"], id.as_str());
    assert_eq!(consent.1["pairing"], browser.id.as_str());
    let delivered = some(
        events.iter().find(|(name, _)| name == "delivered"),
        "a delivered entry",
    );
    assert_eq!(delivered.1["outcome"], "applied");

    let (code, body) = session.verify(&rig, &id);
    assert_eq!(code, Some(0), "{body}");

    // The check can fail: one flipped byte in the stored envelope.
    let path = session
        .common()
        .join("hex/consent")
        .join(format!("{id}.json"));
    let mut bytes = ok(fs::read(&path), "the stored envelope");
    // A letter inside the signature, which the DSSE wrapper carries as base64.
    let flip = some(
        bytes.iter_mut().rev().find(|byte| **byte == b'A'),
        "a letter A",
    );
    *flip = b'B';
    ok(fs::write(&path, bytes), "tamper with the envelope");
    let (code, body) = session.verify(&rig, &id);
    assert_eq!(code, Some(1), "a changed envelope does not verify: {body}");
}

// ---------------------------------------------------------------------
// A key reset while a session runs
// ---------------------------------------------------------------------

/// A decision on `session`, waited for in the overview, and the display
/// nonce of its confirm view once the view has been armed.
async fn armed_view(
    rig: &Rig,
    browser: &Browser,
    session: &Session,
    title: &str,
) -> (String, String) {
    let id = session.raise(Class::OneWay, title);
    until_async(GUARD, "the decision in the overview", || async {
        let row = browser.row(rig, &session.server_id).await;
        row.get("decisions")?
            .as_array()?
            .iter()
            .any(|one| is_str(one, "/id", &id))
            .then_some(())
    })
    .await;
    let display = browser.render(rig, &session.server_id, &id).await;
    tokio::time::sleep(ARM).await;
    (id, display)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_reset_latches_a_running_session_until_it_restarts() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let running = Session::start(&rig, "sess-latch", &[]).await;
    let file = rig.daemon().await;
    let old = some(file.kid.clone(), "a kid");
    let (id, display) = armed_view(&rig, &browser, &running, "Reset the key?").await;

    let reset = rig.gate_cli(&["key", "reset", "--confirm", &old, "--json"]);
    assert!(
        reset.status.success(),
        "{}",
        String::from_utf8_lossy(&reset.stderr)
    );
    let reset: Value = ok(serde_json::from_slice(&reset.stdout), "reset prints JSON");
    let new = some(reset["kid"].as_str(), "the new kid").to_owned();
    assert_ne!(new, old);

    // The new key is not the pinned one: the session refuses what it signs.
    let refused = browser.click(&rig, &display, "b").await;
    assert_eq!(
        refused.json()["reason"],
        "untrusted_key",
        "{}",
        refused.text()
    );
    assert!(running.answer(&id).is_none(), "nothing was answered");

    // Pinning the new key does not lift the latch of a session that saw the reset.
    let pinned = rig.gate_cli(&["trust", "accept", &new, "--force", "--json"]);
    assert!(
        pinned.status.success(),
        "{}",
        String::from_utf8_lossy(&pinned.stderr)
    );
    let display = browser.render(&rig, &running.server_id, &id).await;
    tokio::time::sleep(ARM).await;
    let still = browser.click(&rig, &display, "b").await;
    assert_eq!(
        still.json()["reason"],
        "untrusted_key",
        "latched: {}",
        still.text()
    );
    assert!(running.answer(&id).is_none(), "still nothing answered");
}

/// After a reset and a pin of the new key, a session that starts later
/// registers and its answers verify.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_started_after_a_key_reset_takes_the_new_key() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let first = Session::start(&rig, "sess-before", &[]).await;
    first.start_goal("sess-before");
    let file = rig.daemon().await;
    let old = some(file.kid.clone(), "a kid");
    browser.row(&rig, &first.server_id).await;
    let reset = rig.gate_cli(&["key", "reset", "--confirm", &old, "--json"]);
    assert!(
        reset.status.success(),
        "{}",
        String::from_utf8_lossy(&reset.stderr)
    );
    let reset: Value = ok(serde_json::from_slice(&reset.stdout), "reset prints JSON");
    let new = some(reset["kid"].as_str(), "the new kid").to_owned();
    let pinned = rig.gate_cli(&["trust", "accept", &new, "--force", "--json"]);
    assert!(
        pinned.status.success(),
        "{}",
        String::from_utf8_lossy(&pinned.stderr)
    );

    let fresh = Session::start(&rig, "sess-fresh", &[]).await;
    fresh.start_goal("sess-fresh");
    let (fresh_id, display) = armed_view(&rig, &browser, &fresh, "Use the new key?").await;
    let accepted = browser.click(&rig, &display, "b").await;
    assert_eq!(accepted.json()["outcome"], "applied", "{}", accepted.text());
    let (code, body) = fresh.verify(&rig, &fresh_id);
    assert_eq!(code, Some(0), "{body}");
}

// ---------------------------------------------------------------------
// No daemon
// ---------------------------------------------------------------------

impl Session {
    /// Writes the goal session file the queue verbs read, naming this
    /// session as the one that runs the goal.
    fn start_goal(&self, name: &str) {
        let head = ok(
            Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&self.root)
                .output(),
            "git rev-parse",
        );
        let base = String::from_utf8_lossy(&head.stdout).trim().to_owned();
        let bytes = json!({
            "v": 1, "session_id": name, "goal_file": ".agents/goals/g.md",
            "state": "running", "protected": [], "base": base,
            "dod_sha": "0".repeat(64), "queue": 1,
        })
        .to_string();
        let run = ok(RunDir::open(&self.common(), true), "the run directory");
        ok(
            run.replace(&[], "goal-session.json", bytes.as_bytes()),
            "write the goal session",
        );
    }

    /// `hex queue answer <id> --option <key> --quote <text> --json`.
    fn queue_answer(
        &self,
        rig: &Rig,
        id: &str,
        option: &str,
        quote: &str,
    ) -> (Option<i32>, String) {
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command, &[]);
        let output = ok(
            command
                .arg("--root")
                .arg(&self.root)
                .args([
                    "queue", "answer", id, "--option", option, "--quote", quote, "--json",
                ])
                .current_dir(&self.root)
                .output(),
            "hex queue answer runs",
        );
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    /// `GET /healthz` of the session's own console.
    async fn healthz(&self, cookie: &str) -> Value {
        let answer = ok(
            http()
                .get(format!("{}/healthz", self.base()))
                .header("cookie", cookie)
                .send()
                .await,
            "healthz",
        );
        assert_eq!(answer.status(), 200);
        ok(answer.json().await, "the healthz body")
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_daemon_a_one_way_decision_has_no_consent_path_and_says_so() {
    let rig = Rig::new();
    // The start command names a program that does not exist: no daemon, ever.
    let nowhere = rig.env.root().join("no-such-hex-gate");
    let nowhere = nowhere.to_string_lossy().into_owned();
    let session = Session::start(
        &rig,
        "sess-nodaemon",
        &[("HEX_GATE_INVOCATION", nowhere.as_str())],
    )
    .await;
    let id = session.raise(Class::OneWay, "Drop the legacy table?");

    let cookie = session.login().await;
    let gate = until_async(GUARD, "the gate object to settle", || async {
        let gate = session.healthz(&cookie).await["gate"].clone();
        (gate["state"] != "starting").then_some(gate)
    })
    .await;
    assert_eq!(gate["state"], "unavailable", "{gate}");
    assert!(rig.gate_file().is_none(), "no daemon was started");

    // The card's read-only line is the one the console words for a gate that is not running.
    let gate: hex::gate::proto::HealthzGate = ok(
        proto::from_slice(gate.to_string().as_bytes()),
        "the gate object",
    );
    assert_eq!(
        hex::console::inbox::card::fallback_line(&gate),
        Some("Answer in the session. hex-gate is not running."),
    );

    // A typed answer to a one-way decision counts only with the human's own
    // turn on record: the witness.
    session.start_goal("sess-nodaemon");
    let tail = some(id.get(id.len().saturating_sub(6)..), "the record's tail");
    let quote = format!("go with b for {tail}");
    // The console is recording, and the human has said something else.
    session
        .ingest(&json!({
            "v": 1, "event": "UserPromptSubmit", "session_id": "sess-nodaemon",
            "prompt_id": "p0", "prompt": "not yet",
        }))
        .await;
    let unwitnessed = session.queue_answer(&rig, &id, "b", &quote);
    assert_ne!(
        unwitnessed.0,
        Some(0),
        "no witness, no answer: {}",
        unwitnessed.1
    );
    assert!(session.answer(&id).is_none(), "nothing was written");
    session
        .ingest(&json!({
            "v": 1, "event": "UserPromptSubmit", "session_id": "sess-nodaemon",
            "prompt_id": "p1", "prompt": quote,
        }))
        .await;
    let witnessed = session.queue_answer(&rig, &id, "b", &quote);
    assert_eq!(witnessed.0, Some(0), "{}", witnessed.1);
    let answer = some(session.answer(&id), "the typed answer");
    assert_eq!(answer["credential"], "typed");
    assert_eq!(answer["witnessed"], true);

    // The consent route answers nothing but a refusal.
    let consent = ok(
        http()
            .post(format!("{}/gate/v1/consent", session.base()))
            .body("{}")
            .send()
            .await,
        "consent",
    );
    assert!(
        matches!(consent.status().as_u16(), 401 | 403 | 503),
        "no consent without the daemon: {}",
        consent.status()
    );
    let kept = some(session.answer(&id), "the answer is still there");
    assert_eq!(kept["credential"], "typed", "the route signed nothing");
}
