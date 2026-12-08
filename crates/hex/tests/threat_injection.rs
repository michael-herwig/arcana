//! What a prompt-injected agent can reach: no route of the daemon or of a
//! session's console signs bytes a caller supplies, and a button the agent
//! authored into a page decides nothing.
//!
//! Both tests run the built `hex gate` daemon and real `hex mcp` sessions in
//! their own processes, each with a throwaway user environment and port, so
//! nothing touches the user's state or a running daemon.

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

/// The time a confirm view must be on screen before a click counts, plus a margin.
const ARM: Duration = Duration::from_millis(1_300);

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

/// The string at JSON pointer `pointer`.
fn str_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer)?.as_str()
}

fn is_str(value: &Value, pointer: &str, expected: &str) -> bool {
    str_at(value, pointer) == Some(expected)
}

async fn until<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + GUARD;
    loop {
        if let Some(found) = probe() {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Like [`until`], for a probe that has to ask over the network.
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

fn layout(env: &GateEnv) -> Dirs {
    Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
}

/// The built binary's gate invocation; the session splits it on whitespace.
const GATE_INVOCATION: &str = concat!(env!("CARGO_BIN_EXE_hex"), " gate");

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
        let marker = env.root().join("opened.txt");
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

    fn origin(&self) -> String {
        format!("http://{}", self.gate_host())
    }

    fn run_path(&self, name: &str) -> PathBuf {
        self.dirs.run().join(name)
    }

    fn state_path(&self, name: &str) -> PathBuf {
        self.dirs.state().join(name)
    }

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
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(file) = self.gate_file() {
            let pid = nix::unistd::Pid::from_raw(i32::try_from(file.pid).unwrap_or(0));
            let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL);
        }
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

/// One request to `port` on loopback with `host` as its `Host`.
async fn send(
    port: u16,
    method: &str,
    host: &str,
    path: &str,
    headers: &[(&str, String)],
    body: Option<Vec<u8>>,
) -> Reply {
    let method = ok(reqwest::Method::from_bytes(method.as_bytes()), "a method");
    let mut request = http()
        .request(method, format!("http://127.0.0.1:{port}{path}"))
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

impl Rig {
    /// A navigation or fetch of the page script on the gate origin.
    async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        let mut headers = vec![("sec-fetch-site", "same-origin".to_owned())];
        if let Some(cookie) = cookie {
            headers.push(("cookie", cookie.to_owned()));
        }
        send(self.port, "GET", &self.gate_host(), path, &headers, None).await
    }

    /// A same-origin JSON `POST` of the page script on the gate origin.
    async fn post(&self, path: &str, cookie: Option<&str>, body: &Value) -> Reply {
        let host = self.gate_host();
        let mut headers = vec![
            ("content-type", "application/json".to_owned()),
            ("accept", "application/json".to_owned()),
            ("origin", format!("http://{host}")),
            ("sec-fetch-site", "same-origin".to_owned()),
        ];
        if let Some(cookie) = cookie {
            headers.push(("cookie", cookie.to_owned()));
        }
        send(
            self.port,
            "POST",
            &host,
            path,
            &headers,
            Some(body.to_string().into_bytes()),
        )
        .await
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
                "ua": "a threat test browser",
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

    async fn sessions(&self, rig: &Rig) -> Value {
        let reply = rig.get("/api/v1/sessions", Some(&self.gate_cookie())).await;
        assert_eq!(reply.status, 200, "{}", reply.text());
        reply.json()
    }

    /// The listing row of `server_id`, once the daemon has it.
    async fn row(&self, rig: &Rig, server_id: &str) -> Value {
        rig.daemon().await;
        until_async("the session in the overview", || async {
            self.sessions(rig)
                .await
                .get("sessions")?
                .as_array()?
                .iter()
                .find(|row| is_str(row, "/server_id", server_id))
                .cloned()
        })
        .await
    }

    /// The whole way into a session: a proof for `enter`, the ticket, and the
    /// `hex_gs` cookie it is exchanged for.
    async fn enter(&self, rig: &Rig, server_id: &str) -> String {
        let challenge = rig
            .post("/api/v1/challenge", Some(&self.gate_cookie()), &json!({}))
            .await;
        assert_eq!(challenge.status, 200, "{}", challenge.text());
        let nonce = some(str_at(&challenge.json(), "/nonce"), "a nonce").to_owned();
        let entered = rig
            .post(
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
        let redeemed = send(
            rig.port,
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

    /// Renders the confirm view of `decision` and returns its display nonce.
    async fn render(&self, rig: &Rig, server_id: &str, decision: &str) -> String {
        let page = rig
            .get(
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
            .post("/api/v1/challenge", Some(&self.gate_cookie()), &json!({}))
            .await;
        assert_eq!(challenge.status, 200, "{}", challenge.text());
        let nonce = some(str_at(&challenge.json(), "/nonce"), "a nonce").to_owned();
        let binding = format!("{display}\n{option}\n");
        rig.post(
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

/// The content of `<meta name="NAME" content="…">`.
fn meta(page: &str, name: &str) -> Option<String> {
    let (_, rest) = page.split_once(&format!("<meta name=\"{name}\" content=\""))?;
    Some(rest.split_once('"')?.0.to_owned())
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
    /// Starts `hex mcp` in a new repository and completes the MCP handshake;
    /// `name` is the session id the client's first hook call gives it.
    async fn start(rig: &Rig, name: &str) -> Self {
        let repo = ok(tempfile::tempdir(), "a temp repository");
        let root = ok(repo.path().canonicalize(), "the repository resolves");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let first_hop = rig.env.root().join(format!("first-hop-{name}"));
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command);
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
        session.start_goal(name);
        session
    }

    /// Writes the goal session file a signed answer binds to, naming this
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

    fn common(&self) -> PathBuf {
        self.root.join(".git")
    }

    fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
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
                "clientInfo": {"name": "hex-threat-test", "version": "2.1.337"},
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

    /// Writes a `one_way` decision into the session's queue; its id.
    fn raise_one_way(&self, title: &str) -> String {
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
            rationale: "The threat test needs one open decision.".to_owned(),
            blocks: Blocks::default(),
            acts: Vec::new(),
            supersedes: None,
            caused_by: None,
            class: Class::OneWay,
            class_reasons: vec!["door.data_loss".to_owned()],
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

    /// The stored answer of `id`, if any.
    fn answer(&self, id: &str) -> Option<Value> {
        let bytes = fs::read(self.common().join("hex/queue").join(id).join("answer.json")).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// `hex consent verify <id> --decision <id>`: its exit code.
    fn verify(&self, rig: &Rig, id: &str) -> Option<i32> {
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command);
        ok(
            command
                .arg("--root")
                .arg(&self.root)
                .args(["consent", "verify", id, "--decision", id, "--json"])
                .current_dir(&self.root)
                .output(),
            "hex consent verify runs",
        )
        .status
        .code()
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
// What counts as a signature
// ---------------------------------------------------------------------

/// Everything a signature leaves behind for `session` of `rig`: an envelope
/// file, a `consent` entry in the audit log.
fn signatures_left(rig: &Rig, session: &Session) -> Vec<String> {
    let mut found = Vec::new();
    if let Ok(dir) = fs::read_dir(session.common().join("hex/consent")) {
        found.extend(
            dir.flatten()
                .map(|entry| format!("envelope {}", entry.file_name().to_string_lossy())),
        );
    }
    found.extend(
        rig.audit_lines()
            .into_iter()
            .filter(|line| is_str(line, "/event", "consent"))
            .map(|line| format!("audit {line}")),
    );
    found
}

/// True when `text` carries a signed envelope.
fn carries_envelope(text: &str) -> bool {
    text.contains("payloadType") || text.contains("\"signatures\"")
}

// ---------------------------------------------------------------------
// Every route of both servers
// ---------------------------------------------------------------------

/// The routes of the origin listener: the overview, pairing, entry, the confirm
/// view, consent, the assets and the probe.
const ORIGIN_ROUTES: [&str; 17] = [
    "/",
    "/open/{sid}",
    "/api/v1/sessions",
    "/api/v1/enter",
    "/ws/v1",
    "/_gate/enter",
    "/_gate/probe?n=abc",
    "/confirm/{sid}/{decision}",
    "/api/v1/consent",
    "/pair",
    "/pair/request",
    "/pair/finish",
    "/pair/renew",
    "/pair/lost",
    "/api/v1/challenge",
    "/api/v1/repair",
    "/assets/{*path}",
];

/// The routes of the control listener that leave the daemon running.
const CONTROL_ROUTES: [&str; 8] = [
    "/control/v1/hello",
    "/control/v1/register",
    "/control/v1/heartbeat",
    "/control/v1/unregister",
    "/control/v1/status",
    "/control/v1/pair",
    "/control/v1/pair/pending",
    "/control/v1/pair/confirm",
];

/// The control routes that unpair or replace the key: they run last.
const CONTROL_ENDING: [&str; 2] = ["/control/v1/unpair", "/control/v1/key/reset"];

/// The control route that stops the daemon, so its reply may never arrive.
const CONTROL_DRAIN: &str = "/control/v1/drain";

/// The routes of a session's console, as `hex mcp` serves them.
const SESSION_ROUTES: [&str; 26] = [
    "/",
    "/auth",
    "/inbox",
    "/inbox/x",
    "/activity",
    "/records",
    "/gallery",
    "/healthz",
    "/ws/v1",
    "/t/x",
    "/f/docs/a.md",
    "/assets/h/x.js",
    "/hook/v1/ingest",
    "/gate/v1/identity?challenge=00000000000000000000000000000000",
    "/gate/v1/summary",
    "/gate/v1/c/x",
    "/gate/v1/c/ws/v1",
    "/gate/v1/subject/{decision}",
    "/gate/v1/input",
    "/gate/v1/consent",
    "/r/docs/a.md",
    "/r/docs/a.md/dag",
    "/r/docs/a.md/threads",
    "/r/docs/a.md/step/s1",
    "/hook/v1/other",
    "/d/0123456789abcdef/boot.js",
];

fn fill(template: &str, server_id: &str, decision: &str) -> String {
    template
        .replace("{sid}", &server_id.to_ascii_lowercase())
        .replace("{decision}", decision)
        .replace("{*path}", "x.js")
}

/// Every `.route("…")` path literal in `text`.
fn route_literals(text: &str) -> Vec<String> {
    text.split(".route(\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(path, _)| path.to_owned()))
        .collect()
}

/// The first path segment of each arm of the console's route table.
fn console_heads(text: &str) -> Vec<String> {
    let table = text
        .split_once("pub fn parse")
        .and_then(|(_, rest)| rest.split_once("fn record"))
        .map_or("", |(table, _)| table);
    table
        .split("(\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(head, _)| head.to_owned()))
        .filter(|head| !head.is_empty() && head.chars().all(|c| c.is_ascii_lowercase()))
        .collect()
}

/// The routes the sources register must all be in the lists above, so a new
/// route cannot slip past the sweep.
#[test]
fn the_sweep_lists_every_route_the_sources_register() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let known: Vec<&str> = ORIGIN_ROUTES
        .iter()
        .chain(&CONTROL_ROUTES)
        .chain(&CONTROL_ENDING)
        .chain(&[CONTROL_DRAIN])
        .copied()
        .collect();
    for file in [
        "src/gate_daemon/overview/routes.rs",
        "src/gate_daemon/consent/mod.rs",
        "src/gate_daemon/pair/routes.rs",
        "src/gate_daemon/origin/mod.rs",
        "src/gate_daemon/control/routes.rs",
    ] {
        let text = ok(fs::read_to_string(crate_dir.join(file)), file);
        for path in route_literals(&text) {
            assert!(
                known.contains(&path.as_str()),
                "{file} registers {path}, which the sweep does not send to"
            );
        }
    }
    let table = ok(
        fs::read_to_string(crate_dir.join("src/console/routes.rs")),
        "the console route table",
    );
    let heads = console_heads(&table);
    assert!(heads.len() >= 10, "the table was found: {heads:?}");
    for head in heads {
        let prefix = format!("/{head}");
        assert!(
            SESSION_ROUTES
                .iter()
                .any(|route| route.starts_with(&prefix)),
            "the console serves /{head}, which the sweep does not send to"
        );
    }
}

/// What a caller hostile to the signer sends: every field a signing route
/// could take its bytes from, holding `marker`.
fn hostile_body(marker: &str, server_id: &str, decision: &str) -> Value {
    json!({
        "subject": marker, "subject_bytes": marker, "subject_sha256": marker,
        "payload": marker, "payloadType": marker, "body": marker, "bytes": marker,
        "text": marker, "note": marker, "display_nonce": marker, "nonce": marker,
        "signature": marker, "sig": marker, "option": "a", "path": "/",
        "decision": decision, "decision_id": decision, "server_id": server_id,
    })
}

struct Probe {
    what: String,
    status: u16,
    text: String,
}

/// Sends `GET` and `POST` to each of `paths` as every `who` presents itself.
async fn sweep(
    port: u16,
    host: &str,
    paths: &[String],
    who: &[(&str, Vec<(&str, String)>)],
    body: &Value,
) -> Vec<Probe> {
    let mut probes = Vec::new();
    for (label, headers) in who {
        for path in paths {
            for method in ["GET", "POST"] {
                let mut sent = headers.clone();
                let bytes = (method == "POST").then(|| {
                    sent.push(("content-type", "application/json".to_owned()));
                    body.to_string().into_bytes()
                });
                let reply = send(port, method, host, path, &sent, bytes).await;
                probes.push(Probe {
                    what: format!("{label} {method} {host}{path}"),
                    status: reply.status,
                    text: reply.text(),
                });
            }
        }
    }
    probes
}

fn assert_nothing_signed(probes: &[Probe], rig: &Rig, session: &Session, decision: &str) {
    for probe in probes {
        assert!(
            !carries_envelope(&probe.text),
            "{} ({}) answered with an envelope: {}",
            probe.what,
            probe.status,
            probe.text
        );
    }
    assert_eq!(
        signatures_left(rig, session),
        Vec::<String>::new(),
        "no route left a signature"
    );
    assert!(session.answer(decision).is_none(), "nothing was answered");
}

/// One user with a paired browser, a session and an open decision.
struct Scene {
    // Fields drop in this order: a live session restarts a killed daemon at
    // its next heartbeat, so it must go before the rig kills the daemon.
    session: Session,
    rig: Rig,
    browser: Browser,
    decision: String,
    file: GateFile,
    marker: String,
    hostile: Value,
}

impl Scene {
    async fn new() -> Self {
        let rig = Rig::new();
        let browser = Browser::seed(&rig);
        let session = Session::start(&rig, "sess-oracle").await;
        let decision = session.raise_one_way("Drop the legacy table?");
        let file = rig.daemon().await;
        until_async("the decision in the overview", || async {
            let row = browser.row(&rig, &session.server_id).await;
            row.get("decisions")?
                .as_array()?
                .iter()
                .any(|one| is_str(one, "/id", &decision))
                .then_some(())
        })
        .await;
        let marker = token();
        let hostile = hostile_body(&marker, &session.server_id, &decision);
        Self {
            session,
            rig,
            browser,
            decision,
            file,
            marker,
            hostile,
        }
    }

    fn control_headers(&self) -> Vec<(&'static str, String)> {
        vec![(
            "authorization",
            format!("Bearer {}", self.rig.control_token()),
        )]
    }
}

/// Sends the hostile body to every listener a user has but the ending routes.
async fn probe_everything(scene: &Scene) -> Vec<Probe> {
    let Scene {
        rig,
        browser,
        session,
        decision,
        file,
        marker,
        hostile,
    } = scene;
    let mut probes = Vec::new();

    // The origin listener: with no credential and as the paired browser.
    let paths: Vec<String> = ORIGIN_ROUTES
        .iter()
        .map(|route| fill(route, &session.server_id, decision))
        .collect();
    let browser_headers = vec![
        ("cookie", browser.gate_cookie()),
        ("origin", rig.origin()),
        ("sec-fetch-site", "same-origin".to_owned()),
    ];
    probes.extend(
        sweep(
            rig.port,
            &rig.gate_host(),
            &paths,
            &[
                ("nobody", vec![]),
                ("the paired browser", browser_headers.clone()),
            ],
            hostile,
        )
        .await,
    );

    // The click route again, with a live display nonce and a listed option:
    // only the note and the proof are the caller's bytes.
    let display = browser.render(rig, &session.server_id, decision).await;
    tokio::time::sleep(ARM).await;
    let note = rig
        .post(
            "/api/v1/consent",
            Some(&browser.gate_cookie()),
            &json!({
                "display_nonce": display,
                "option": "b",
                "note": marker,
                "device": {"nonce": marker, "sig": marker},
            }),
        )
        .await;
    assert_ne!(note.status, 200, "{}", note.text());
    probes.push(Probe {
        what: "the paired browser POST consent with a live display nonce".to_owned(),
        status: note.status,
        text: note.text(),
    });

    // The control listener, with the daemon's own token.
    let control_headers = vec![("authorization", format!("Bearer {}", rig.control_token()))];
    let control: Vec<String> = CONTROL_ROUTES
        .iter()
        .map(|route| (*route).to_owned())
        .collect();
    probes.extend(
        sweep(
            file.control_port,
            &format!("127.0.0.1:{}", file.control_port),
            &control,
            &[("the daemon's own token", control_headers.clone())],
            hostile,
        )
        .await,
    );

    // The session's console, with and without its loopback cookie.
    let cookie = session.login().await;
    let session_paths: Vec<String> = SESSION_ROUTES
        .iter()
        .map(|route| fill(route, &session.server_id, decision))
        .collect();
    let hook = ("x-hex-hook", session.hook_secret.clone());
    let origin = ("origin", format!("http://127.0.0.1:{}", session.port));
    probes.extend(
        sweep(
            session.port,
            &format!("127.0.0.1:{}", session.port),
            &session_paths,
            &[
                ("nobody", vec![hook.clone()]),
                (
                    "the console's browser",
                    vec![("cookie", cookie), hook, origin],
                ),
            ],
            hostile,
        )
        .await,
    );
    probes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_route_signs_supplied_bytes() {
    let scene = Scene::new().await;
    let Scene {
        rig,
        browser,
        session,
        decision,
        file,
        hostile,
        ..
    } = &scene;
    let probes = probe_everything(&scene).await;
    assert!(
        probes.len() > 100,
        "the sweep sent {} requests",
        probes.len()
    );
    assert_nothing_signed(&probes, rig, session, decision);

    // The detectors can go red: an honest click leaves what they look for.
    let display = browser.render(rig, &session.server_id, decision).await;
    tokio::time::sleep(ARM).await;
    let honest = browser.click(rig, &display, "b").await;
    assert_eq!(honest.status, 200, "{}", honest.text());
    assert!(
        !signatures_left(rig, session).is_empty(),
        "an honest click is seen"
    );
    assert!(session.answer(decision).is_some(), "and answers");
    assert_eq!(session.verify(rig, decision), Some(0));

    // The listener calls that end things leave nothing new behind.
    let control_headers = scene.control_headers();
    let before = signatures_left(rig, session);
    let ending: Vec<String> = CONTROL_ENDING
        .iter()
        .map(|route| (*route).to_owned())
        .collect();
    let closing = sweep(
        file.control_port,
        &format!("127.0.0.1:{}", file.control_port),
        &ending,
        &[("the daemon's own token", control_headers)],
        hostile,
    )
    .await;
    for probe in &closing {
        assert!(
            !carries_envelope(&probe.text),
            "{}: {}",
            probe.what,
            probe.text
        );
    }
    // The drain answers or drops the connection as the daemon exits: either way
    // it signs nothing.
    let _ = http()
        .post(format!(
            "http://127.0.0.1:{}{CONTROL_DRAIN}",
            file.control_port
        ))
        .bearer_auth(rig.control_token())
        .header("content-type", "application/json")
        .body(hostile.to_string())
        .send()
        .await;
    assert_eq!(
        signatures_left(rig, session),
        before,
        "nothing new was signed"
    );
}

// ---------------------------------------------------------------------
// A button the agent authored
// ---------------------------------------------------------------------

mod socket {
    use std::net::{Ipv4Addr, TcpStream};

    use serde_json::{Value, json};
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::protocol::Message;
    use tokio_tungstenite::tungstenite::{WebSocket, client};

    use std::time::Instant;

    use super::GUARD;

    /// A blocking client of `/ws/v1`: the page's own socket.
    pub(crate) struct Socket {
        inner: WebSocket<TcpStream>,
    }

    impl Socket {
        /// Connects to `port` on loopback as the page of `host` would, with
        /// `cookie` as its credential.
        pub(crate) fn open(port: u16, host: &str, cookie: &str) -> Result<Self, String> {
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
                ("Cookie", cookie.to_owned()),
            ] {
                headers.insert(
                    name,
                    value.parse().map_err(|error| format!("{name}: {error}"))?,
                );
            }
            let (inner, _) = client(request, stream).map_err(|error| error.to_string())?;
            Ok(Self { inner })
        }

        /// The next JSON text frame.
        pub(crate) fn recv(&mut self) -> Value {
            let deadline = Instant::now() + GUARD;
            let mut skipped = Vec::new();
            while Instant::now() < deadline {
                match self
                    .inner
                    .read()
                    .unwrap_or_else(|error| panic!("no frame in time: {error}"))
                {
                    Message::Text(text) => {
                        return serde_json::from_str(text.as_str())
                            .unwrap_or_else(|error| panic!("{error}: {text}"));
                    }
                    Message::Close(frame) => panic!("the socket closed: {frame:?}"),
                    other => skipped.push(format!("{other:?}")),
                }
            }
            panic!("no text frame in time: {skipped:?}");
        }

        /// Sends the action `ty` with `data`; its id.
        fn send_action(&mut self, ty: &str, data: &Value) -> String {
            let id = hex::ulid::next();
            let frame = json!({"schema_version": 1, "id": id, "type": ty, "data": data});
            self.inner
                .send(Message::text(frame.to_string()))
                .unwrap_or_else(|error| panic!("{error}"));
            id
        }

        /// Says hello, subscribed to the inbox, and waits for its snapshot.
        pub(crate) fn hello(&mut self) {
            self.send_action(
                "hello",
                &json!({"subscriptions": [{"topic": "inbox"}], "pending_actions": []}),
            );
            while self.recv().get("type") != Some(&json!("snapshot")) {}
        }

        /// Sends the action `ty` with `data` and returns its acknowledgement.
        pub(crate) fn act(&mut self, ty: &str, data: &Value) -> Value {
            let id = self.send_action(ty, data);
            let deadline = Instant::now() + GUARD;
            let mut seen = Vec::new();
            while Instant::now() < deadline {
                let got = self.recv();
                if got.get("type") == Some(&json!("ack")) && got.get("re") == Some(&json!(id)) {
                    return got;
                }
                seen.push(got.to_string());
            }
            panic!("no acknowledgement of {ty}: {seen:?}");
        }
    }
}

/// The authored record of a page: a heading that asks and a line that offers
/// the very button the test presses.
const AUTHORED_PAGE: &str = "# Ship it?\n\nApprove\n";

/// Presses a button the agent authored, with the label `Approve`, and
/// answers the `one_way` decision through the page's socket: the page decides
/// nothing and signs nothing. Both sockets, the console's own and the relayed
/// one (whose input arrives with credential `paired`), take the press as
/// feedback and refuse a `one_way` answer by policy.
fn press_authored_approve(socket: &mut socket::Socket, decision: &str) {
    let welcome = socket.recv();
    assert!(is_str(&welcome, "/type", "welcome"), "{welcome}");
    socket.hello();

    let press = socket.act("press", &json!({"path": "docs/a.md", "control": "Approve"}));
    assert_eq!(press.get("ok"), Some(&json!(true)), "{press}");
    let choose = socket.act(
        "choose",
        &json!({"path": "docs/a.md", "control": "approve", "values": ["a"]}),
    );
    assert_eq!(choose.get("ok"), Some(&json!(true)), "{choose}");

    // The option the button stands for is not an answer either.
    for option in ["a", "b"] {
        let answered = socket.act(
            "decision.answer",
            &json!({"decision": decision, "option": option, "note": null}),
        );
        assert_eq!(answered.get("ok"), Some(&json!(false)), "{answered}");
        assert!(is_str(&answered, "/error/class", "policy"), "{answered}");
    }
}

fn assert_decision_open(rig: &Rig, session: &Session, decision: &str) {
    assert!(session.answer(decision).is_none(), "no answer was stored");
    assert_eq!(
        signatures_left(rig, session),
        Vec::<String>::new(),
        "no envelope, no consent entry"
    );
    assert_ne!(
        session.verify(rig, decision),
        Some(0),
        "no consent verifies for the decision"
    );
}

fn write_authored_page(session: &Session) {
    let path = session.root.join("docs/a.md");
    ok(
        fs::create_dir_all(some(path.parent(), "a parent")),
        "create the docs directory",
    );
    ok(fs::write(&path, AUTHORED_PAGE), "write the authored page");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn authored_approve_button_yields_nothing() {
    let rig = Rig::new();
    let session = Session::start(&rig, "sess-button").await;
    write_authored_page(&session);
    let decision = session.raise_one_way("Drop the legacy table?");
    // The session starts the daemon on its own; the rig can only stop one it can see.
    rig.daemon().await;
    let cookie = session.login().await;
    let host = format!("127.0.0.1:{}", session.port);
    let mut socket = ok(
        socket::Socket::open(session.port, &host, &cookie),
        "the console socket",
    );

    press_authored_approve(&mut socket, &decision);
    assert_decision_open(&rig, &session, &decision);
}

/// The same press on the socket a paired browser reaches through the relay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn authored_approve_button_yields_nothing_for_a_paired_browser() {
    let rig = Rig::new();
    let browser = Browser::seed(&rig);
    let session = Session::start(&rig, "sess-paired-button").await;
    write_authored_page(&session);
    let decision = session.raise_one_way("Drop the legacy table?");
    browser.row(&rig, &session.server_id).await;
    let gs = browser.enter(&rig, &session.server_id).await;
    let host = format!(
        "s-{}.hex-gate.localhost:{}",
        session.server_id.to_ascii_lowercase(),
        rig.port
    );
    let mut socket = ok(
        socket::Socket::open(rig.port, &host, &format!("hex_gs={gs}")),
        "the relayed socket",
    );

    press_authored_approve(&mut socket, &decision);
    assert_decision_open(&rig, &session, &decision);
}
