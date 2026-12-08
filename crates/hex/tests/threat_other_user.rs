//! Another OS user on the same machine: it cannot take the daemon's port
//! while the daemon runs, and a copy of the gate cookie alone opens no
//! session and signs nothing.
//!
//! The other user is uid 65534 in a container that shares the host's network
//! namespace, so its sockets meet the daemon's on the same loopback. The test
//! binary runs itself in the container (`THREAT_CHILD` names the part it
//! plays) and prints what it saw; the parent judges. Both tests need docker
//! and the pinned image, which a test never pulls, so they are ignored by
//! default: run them with `--run-ignored all`.

#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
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
use tokio::net::TcpSocket;

/// The longest a test waits for something that must happen; it bounds a
/// hang, never an assertion about speed.
const GUARD: Duration = Duration::from_secs(30);

/// The time a confirm view must be on screen before a click counts, plus a margin.
const ARM: Duration = Duration::from_millis(1_300);

/// The environment variable that tells the test binary which part it plays
/// inside the container.
const CHILD: &str = "THREAT_CHILD";

/// The playwright image the gate probes ran in: Ubuntu 24.04, so a test
/// binary built on a matching host runs in it. It is never pulled by a test.
const IMAGE: &str = "mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5";

/// The uid of the other user.
const OTHER_UID: u32 = 65534;

/// The prefix of every line a container child reports.
const REPORT: &str = "report:";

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

fn random_key() -> SigningKey {
    loop {
        let mut seed = [0_u8; 32];
        ok(getrandom::fill(&mut seed), "random bytes");
        if let Ok(key) = SigningKey::from_slice(&seed) {
            return key;
        }
    }
}

/// A device proof of `purpose` over `nonce` and `binding`, signed by `key`.
fn proof(key: &SigningKey, purpose: &str, nonce: &str, binding: &str) -> String {
    let message = format!("hex-gate.device.v1\n{purpose}\n{nonce}\n{binding}");
    let signature: Signature = key.sign(message.as_bytes());
    B64.encode(signature.to_bytes())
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

    fn origin(&self) -> String {
        format!("http://hex-gate.localhost:{}", self.port)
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

    /// True when the reply sets any cookie.
    fn sets_cookie(&self) -> bool {
        self.headers.contains_key("set-cookie")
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

/// What the page script of the gate origin sends: a same-origin `GET`, or a
/// JSON `POST` when `body` is given.
async fn page_request(port: u16, path: &str, cookie: &str, body: Option<&Value>) -> Reply {
    let host = format!("hex-gate.localhost:{port}");
    let method = if body.is_some() { "POST" } else { "GET" };
    let mut request = http()
        .request(
            ok(reqwest::Method::from_bytes(method.as_bytes()), "a method"),
            format!("http://127.0.0.1:{port}{path}"),
        )
        .header("host", &host)
        .header("cookie", cookie)
        .header("sec-fetch-site", "same-origin");
    if let Some(body) = body {
        request = request
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("origin", format!("http://{host}"))
            .body(body.to_string());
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

/// The content of `<meta name="NAME" content="…">`.
fn meta(page: &str, name: &str) -> Option<String> {
    let (_, rest) = page.split_once(&format!("<meta name=\"{name}\" content=\""))?;
    Some(rest.split_once('"')?.0.to_owned())
}

// ---------------------------------------------------------------------
// A paired browser and a session
// ---------------------------------------------------------------------

/// The owner's paired browser: its cookie and device key, written into the
/// pairing table before the daemon starts.
struct Owner {
    id: String,
    cookie: String,
}

impl Owner {
    fn seed(rig: &Rig) -> Self {
        let key = random_key();
        let owner = Self {
            id: format!("pr-{}", token().chars().take(12).collect::<String>()),
            cookie: token(),
        };
        let point = key.verifying_key().to_sec1_point(false);
        let bytes = point.as_bytes();
        let now = hex::console::now_rfc3339();
        let stamp = format!("{}Z", now.get(..19).unwrap_or_default());
        let table = json!({
            "schema_version": 1,
            "pairings": [{
                "id": owner.id,
                "origin": rig.origin(),
                "created": stamp,
                "last_seen": stamp,
                "cookie_sha256": sha256_hex(owner.cookie.as_bytes()),
                "device_jwk": {
                    "kty": "EC",
                    "crv": "P-256",
                    "x": B64.encode(bytes.get(1..33).unwrap_or_default()),
                    "y": B64.encode(bytes.get(33..65).unwrap_or_default()),
                },
                "ua": "the owner's browser",
            }],
        });
        ok(rig.dirs.prepare(), "prepare the state directories");
        private_file(
            &rig.state_path("pairings.json"),
            table.to_string().as_bytes(),
        );
        owner
    }

    fn gate_cookie(&self) -> String {
        format!("hex_gate={}", self.cookie)
    }
}

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Receiver<String>,
    _repo: tempfile::TempDir,
    root: PathBuf,
    server_id: String,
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
        let mut command = Command::new(hex_bin());
        rig.prepare(&mut command);
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("HEX_INVOCATION")
            .arg("--root")
            .arg(&root)
            .arg("mcp")
            .current_dir(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = ok(command.spawn(), "hex mcp starts");
        let stdin = child.stdin.take();
        let stdout = lines_of(some(child.stdout.take(), "a stdout pipe"));
        let stderr = lines_of(some(child.stderr.take(), "a stderr pipe"));
        let mut port = 0_u16;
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
            server_id,
        };
        let bound = ok(
            http()
                .post(format!("http://127.0.0.1:{port}/hook/v1/ingest"))
                .header("X-Hex-Hook", &hook_secret)
                .header("Content-Type", "application/json")
                .body(json!({"v": 1, "event": "SessionStart", "session_id": name}).to_string())
                .send()
                .await,
            "the ingest answers",
        );
        assert!(bound.status().is_success(), "ingest: {}", bound.status());
        session.initialize();
        session
    }

    fn common(&self) -> PathBuf {
        self.root.join(".git")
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

    /// True when a consent envelope is stored for `id`.
    fn has_envelope(&self, id: &str) -> bool {
        self.common()
            .join("hex/consent")
            .join(format!("{id}.json"))
            .exists()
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
// The other user, in a container
// ---------------------------------------------------------------------

/// Runs the part `role` of this test binary as uid 65534 in a container on
/// the host's network, with `env` as its environment, and returns what it
/// reported: the lines after [`REPORT`].
fn as_other_user(test: &str, role: &str, env: &[(&str, String)]) -> Vec<String> {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let docker = |args: &[&str]| {
        Command::new("docker")
            .args(args)
            .output()
            .is_ok_and(|output| output.status.success())
    };
    assert!(docker(&["info"]), "this test needs a running docker");
    assert!(
        docker(&["image", "inspect", IMAGE]),
        "the image {IMAGE} is not local, and a test never pulls it"
    );
    let exe = ok(std::env::current_exe(), "the test binary's path");
    let name = format!(
        "hex-gate-other-user-{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    );
    let mut command = Command::new("docker");
    command
        .args(["run", "--rm", "--name", &name, "--network", "host"])
        .args(["--user", &format!("{OTHER_UID}:{OTHER_UID}")])
        .args(["-e", &format!("{CHILD}={role}")]);
    for (name, value) in env {
        command.args(["-e", &format!("{name}={value}")]);
    }
    let output = ok(
        command
            .arg("-v")
            .arg(format!("{}:/threat-test:ro", exe.display()))
            .arg(IMAGE)
            .args([
                "/threat-test",
                "--exact",
                test,
                "--include-ignored",
                "--nocapture",
            ])
            .output(),
        "docker runs",
    );
    if !output.status.success() {
        // Only this run's own container, by the name it was started with.
        docker(&["rm", "-f", &name]);
    }
    let transcript = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "the container failed: {transcript}"
    );
    transcript
        .lines()
        .filter_map(|line| line.strip_prefix(REPORT))
        .map(str::to_owned)
        .collect()
}

fn report(line: &str) {
    println!("{REPORT}{line}");
}

/// The value of `key=` among the reported lines.
fn reported<'a>(lines: &'a [String], key: &str) -> Option<&'a str> {
    lines
        .iter()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
}

// ---------------------------------------------------------------------
// A squatter cannot bind while the daemon runs
// ---------------------------------------------------------------------

/// Tries every address and socket option a squatter has, as the other user.
fn squat(port: u16, spare: u16) {
    let uid = ok(fs::metadata("/proc/self"), "the process").uid();
    report(&format!("uid={uid}"));
    let addresses: [IpAddr; 4] = [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        IpAddr::V6(Ipv6Addr::UNSPECIFIED),
    ];
    for address in addresses {
        for (reuse_addr, reuse_port) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let outcome = try_bind(SocketAddr::new(address, port), reuse_addr, reuse_port);
            report(&format!(
                "bind {address} addr={reuse_addr} port={reuse_port}={outcome}"
            ));
        }
    }
    // The control: the same bind on a port nobody holds succeeds.
    let spare_outcome = try_bind(SocketAddr::from((Ipv4Addr::LOCALHOST, spare)), true, true);
    report(&format!("spare={spare_outcome}"));
}

/// `bound`, or the kind of error the bind failed with.
fn try_bind(address: SocketAddr, reuse_addr: bool, reuse_port: bool) -> String {
    let socket = match address {
        SocketAddr::V4(_) => TcpSocket::new_v4(),
        SocketAddr::V6(_) => TcpSocket::new_v6(),
    };
    let socket = match socket {
        Ok(socket) => socket,
        Err(error) => return format!("{:?}", error.kind()),
    };
    let _ = socket.set_reuseaddr(reuse_addr);
    let _ = socket.set_reuseport(reuse_port);
    match socket.bind(address) {
        Ok(()) => "bound".to_owned(),
        Err(error) => format!("{:?}", error.kind()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs docker and the pinned playwright image: run with --run-ignored all"]
async fn squatter_cannot_bind_while_running() {
    if std::env::var(CHILD).as_deref() == Ok("squat") {
        let port = ok(
            ok(std::env::var("THREAT_PORT"), "the port").parse(),
            "a port",
        );
        let spare = ok(
            ok(std::env::var("THREAT_SPARE"), "the spare port").parse(),
            "a port",
        );
        squat(port, spare);
        return;
    }
    let rig = Rig::new();
    let session = Session::start(&rig, "sess-squat").await;
    session.raise_one_way("Drop the legacy table?");
    rig.daemon().await;

    let lines = as_other_user(
        "squatter_cannot_bind_while_running",
        "squat",
        &[
            ("THREAT_PORT", rig.port.to_string()),
            ("THREAT_SPARE", free_port().to_string()),
        ],
    );
    assert_eq!(
        reported(&lines, "uid"),
        Some(OTHER_UID.to_string().as_str()),
        "the squatter is the other user: {lines:?}"
    );
    assert_eq!(
        reported(&lines, "spare"),
        Some("bound"),
        "the squatter can bind a free port, so a refusal means something: {lines:?}"
    );
    let tries: Vec<&String> = lines
        .iter()
        .filter(|line| line.starts_with("bind "))
        .collect();
    assert_eq!(
        tries.len(),
        16,
        "every address and option was tried: {lines:?}"
    );
    assert!(
        tries.iter().all(|line| !line.ends_with("=bound")),
        "a squatter bound the daemon's port: {tries:?}"
    );
    // The IPv4 wildcard and loopback are certain to exist; each is refused as taken.
    for address in ["127.0.0.1", "0.0.0.0"] {
        let refused = tries
            .iter()
            .filter(|line| {
                line.starts_with(&format!("bind {address} ")) && line.ends_with("=AddrInUse")
            })
            .count();
        assert_eq!(refused, 4, "{address} is taken for every option: {tries:?}");
    }
    assert!(rig.gate_file().is_some(), "the daemon still runs");
}

// ---------------------------------------------------------------------
// A caught cookie cannot enter or consent
// ---------------------------------------------------------------------

/// What a holder of the gate cookie alone can do on the gate origin.
async fn holder_of_the_cookie(port: u16, cookie: &str, server_id: &str, decision: &str) {
    // The holder has no device key of its own that the daemon knows: it signs
    // with a key it made.
    let key = random_key();
    let sessions = page_request(port, "/api/v1/sessions", cookie, None).await;
    report(&format!("read={}", sessions.status));

    let view = page_request(
        port,
        &format!("/confirm/{server_id}/{decision}"),
        cookie,
        None,
    )
    .await;
    report(&format!("view={}", view.status));
    let display = meta(&view.text(), "hex-display-nonce").unwrap_or_default();
    tokio::time::sleep(ARM).await;

    let challenge = page_request(port, "/api/v1/challenge", cookie, Some(&json!({}))).await;
    let nonce = str_at(&challenge.json(), "/nonce")
        .unwrap_or_default()
        .to_owned();
    let consent = page_request(
        port,
        "/api/v1/consent",
        cookie,
        Some(&json!({
            "display_nonce": display,
            "option": "b",
            "device": {
                "nonce": nonce,
                "sig": proof(&key, "consent", &nonce, &format!("{display}\nb\n")),
            },
        })),
    )
    .await;
    report(&format!("consent={}", consent.status));
    report(&format!("consent_cookie={}", consent.sets_cookie()));

    let challenge = page_request(port, "/api/v1/challenge", cookie, Some(&json!({}))).await;
    let nonce = str_at(&challenge.json(), "/nonce")
        .unwrap_or_default()
        .to_owned();
    let entered = page_request(
        port,
        "/api/v1/enter",
        cookie,
        Some(&json!({
            "server_id": server_id,
            "path": "/",
            "nonce": nonce,
            "signature": proof(&key, "enter", &nonce, server_id),
        })),
    )
    .await;
    report(&format!("enter={}", entered.status));
    report(&format!(
        "enter_url={}",
        str_at(&entered.json(), "/url").is_some()
    ));

    let repair = page_request(port, "/api/v1/repair", cookie, Some(&json!({}))).await;
    report(&format!("repair={}", repair.status));
    report(&format!("repair_cookie={}", repair.sets_cookie()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs docker and the pinned playwright image: run with --run-ignored all"]
async fn caught_cookie_cannot_enter_or_consent() {
    if std::env::var(CHILD).as_deref() == Ok("cookie") {
        let var = |name: &str| ok(std::env::var(name), name);
        holder_of_the_cookie(
            ok(var("THREAT_PORT").parse(), "a port"),
            &var("THREAT_COOKIE"),
            &var("THREAT_SERVER"),
            &var("THREAT_DECISION"),
        )
        .await;
        return;
    }
    let rig = Rig::new();
    let owner = Owner::seed(&rig);
    let session = Session::start(&rig, "sess-cookie").await;
    let decision = session.raise_one_way("Drop the legacy table?");
    rig.daemon().await;
    until_async("the decision in the overview", || async {
        let reply = page_request(rig.port, "/api/v1/sessions", &owner.gate_cookie(), None).await;
        reply
            .json()
            .get("sessions")?
            .as_array()?
            .iter()
            .filter(|row| is_str(row, "/server_id", &session.server_id))
            .filter_map(|row| row.get("decisions")?.as_array())
            .any(|all| all.iter().any(|one| is_str(one, "/id", &decision)))
            .then_some(())
    })
    .await;
    let pairings = ok(
        fs::read(rig.state_path("pairings.json")),
        "the pairing table",
    );

    let lines = as_other_user(
        "caught_cookie_cannot_enter_or_consent",
        "cookie",
        &[
            ("THREAT_PORT", rig.port.to_string()),
            ("THREAT_COOKIE", owner.gate_cookie()),
            ("THREAT_SERVER", session.server_id.clone()),
            ("THREAT_DECISION", decision.clone()),
        ],
    );

    // A caught cookie reads gate pages.
    assert_eq!(reported(&lines, "read"), Some("200"), "{lines:?}");
    assert_eq!(reported(&lines, "view"), Some("200"), "{lines:?}");
    // It neither enters a session nor consents.
    for step in ["consent", "enter"] {
        let status = reported(&lines, step).unwrap_or_default();
        assert!(
            matches!(status, "401" | "403"),
            "{step} answered {status}: {lines:?}"
        );
    }
    assert_eq!(reported(&lines, "enter_url"), Some("false"), "{lines:?}");
    assert_eq!(
        reported(&lines, "consent_cookie"),
        Some("false"),
        "{lines:?}"
    );
    // Repair offers a page to the owner's browser and hands the holder nothing.
    assert_eq!(
        reported(&lines, "repair_cookie"),
        Some("false"),
        "{lines:?}"
    );
    assert_eq!(
        ok(
            fs::read(rig.state_path("pairings.json")),
            "the pairing table"
        ),
        pairings,
        "no browser was enrolled"
    );
    if matches!(reported(&lines, "repair"), Some("200" | "202")) {
        let opened = until("the repair page to open", || {
            fs::read_to_string(&rig.marker)
                .ok()
                .filter(|text| !text.is_empty())
        })
        .await;
        assert!(
            Path::new(opened.trim()).starts_with(rig.dirs.run()),
            "the opener got a page in the owner's runtime directory: {opened}"
        );
    }
    // Nothing was decided.
    assert!(session.answer(&decision).is_none(), "no answer was stored");
    assert!(!session.has_envelope(&decision), "no envelope was stored");
    assert!(
        rig.audit_lines()
            .iter()
            .all(|line| !is_str(line, "/event", "consent")),
        "no consent was signed"
    );
}
