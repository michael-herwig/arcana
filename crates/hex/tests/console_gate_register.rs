//! The session's side of registration with the gate daemon: the start after
//! `initialize`, the verified `hello` before any secret, `register`, the 60 s
//! heartbeat, the backoff of a failed one, `unregister` on a clean exit, the
//! `console.gate` preference and the `gate` object of `/healthz`.
//!
//! The in-process tests run the registration task against the kit's
//! `FakeDaemon` and a stub of the start command; time is the test's: the task
//! sleeps through an injected sleeper that records each wait and returns only
//! when the test steps it. One end-to-end test runs the built `hex mcp` against
//! the real `hex gate` named by `HEX_GATE_INVOCATION`.
//!
//! Contracts: C-3302 (start after `initialize`, 30 s deadline, heartbeat,
//! backoff, `console.gate`), C-3309 (verify `hello` first, register,
//! heartbeat, unregister), C-3325 (`hello` envelope), C-3335 (`gate` object),
//! S-3302 (a paired daemon is not asked to open a page).

#![cfg(unix)]

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use std::fmt::Display;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use console_common::{TempRepo, hex_bin, http_client};
use hex::console::gate::health;
use hex::console::gate::register::{self, Initialized, Plan, Sleep};
use hex::console::http::{self, Credentials};
use hex::console::{Config, ConsoleState};
use hex::gate::proto::{
    self, Api, Client, GateFile, HealthzGate, HealthzReason, HealthzState, RegisterRequest,
    ServerRef, StatusObject,
};
use hex::paths::Dirs;
use hex_testkit::gate::{FakeDaemon, Forger, GateEnv, Recorded, Reply};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// The longest a test waits for something that must happen. It bounds a hang,
/// never an assertion about speed.
const GUARD: Duration = Duration::from_secs(30);

const ORIGIN: &str = "http://hex-gate.localhost:7741";
const START_OK: &str =
    r#"{"schema_version":1,"ok":true,"command":"start","outcome":"already","pid":4242}"#;

// --- small helpers --------------------------------------------------------------------

fn must<T, E: Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

/// Polls `probe` until it gives a value, or fails the test at the guard.
async fn until<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = tokio::time::Instant::now() + GUARD;
    loop {
        if let Some(found) = probe() {
            return found;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn private_file(path: &Path, bytes: &[u8]) {
    must(fs::write(path, bytes), "write a file");
    must(
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)),
        "restrict a file",
    );
}

/// A free port on both loopback families, found by binding and letting go.
fn free_port() -> u16 {
    loop {
        let v4 = must(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)), "bind a port");
        let port = must(v4.local_addr(), "the port").port();
        match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {}
            _ => return port,
        }
    }
}

/// A run-time secret: no literal in this file is a credential.
fn secret() -> String {
    format!("{}{}", hex::ulid::next(), hex::ulid::next())
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn mins(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

fn gate_object() -> HealthzGate {
    must(
        proto::from_slice(&must(
            serde_json::to_vec(&health::snapshot()),
            "the gate object serialises",
        )),
        "the gate object is the record's shape",
    )
}

/// The `gate` object once the task has left `starting`.
async fn settled() -> HealthzGate {
    until("the gate object to settle", || {
        let gate = gate_object();
        (gate.state != HealthzState::Starting).then_some(gate)
    })
    .await
}

// --- the sleeper ----------------------------------------------------------------------

/// Every wait the task asks for is recorded; it returns when the test steps it.
struct Ticker {
    calls: Mutex<Vec<Duration>>,
    permits: Semaphore,
}

impl Ticker {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            permits: Semaphore::new(0),
        })
    }

    fn sleep(self: &Arc<Self>) -> Sleep {
        let ticker = Arc::clone(self);
        Arc::new(move |wait| {
            let ticker = Arc::clone(&ticker);
            Box::pin(async move {
                ticker
                    .calls
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(wait);
                if let Ok(permit) = ticker.permits.acquire().await {
                    permit.forget();
                }
            })
        })
    }

    fn step(&self) {
        self.permits.add_permits(1);
    }

    fn calls(&self) -> Vec<Duration> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The waits asked for, once there are at least `n`.
    async fn waits(&self, n: usize) -> Vec<Duration> {
        until("the task to wait again", || {
            let calls = self.calls();
            (calls.len() >= n).then_some(calls)
        })
        .await
    }
}

// --- the start command ----------------------------------------------------------------

/// A script that stands in for `<gate invocation> start --json`: it prints
/// what the test set and records its arguments.
struct Stub {
    dir: PathBuf,
}

impl Stub {
    fn new(dir: &Path) -> Self {
        must(fs::create_dir_all(dir), "the stub directory");
        let stub = Self {
            dir: dir.to_owned(),
        };
        let dir = dir.display();
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> \"{dir}/runs\"\n\
             if [ -e \"{dir}/hang\" ]; then exec sleep 60; fi\n\
             cat \"{dir}/out\"\nexit \"$(cat \"{dir}/code\")\"\n"
        );
        must(fs::write(stub.path(), script), "the stub script");
        must(
            fs::set_permissions(stub.path(), fs::Permissions::from_mode(0o755)),
            "the stub is executable",
        );
        stub.print(START_OK, 0);
        stub
    }

    fn path(&self) -> PathBuf {
        self.dir.join("start")
    }

    fn print(&self, out: &str, code: i32) {
        must(fs::write(self.dir.join("out"), out), "the stub output");
        must(
            fs::write(self.dir.join("code"), code.to_string()),
            "the stub exit code",
        );
    }

    fn fail(&self, class: &str) {
        self.print(&start_error(class), 3);
    }

    fn hang(&self) {
        must(fs::write(self.dir.join("hang"), ""), "the stub hangs");
    }

    /// The arguments of every run, one entry per run.
    fn runs(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("runs"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn start_error(class: &str) -> String {
    json!({
        "schema_version": 1,
        "ok": false,
        "command": "start",
        "error": {"class": class, "retryable": false, "message": "the daemon did not start", "exit": 3},
    })
    .to_string()
}

// --- the world the task runs in -------------------------------------------------------

/// What `gate.json` says of the daemon.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Daemon {
    Paired,
    Unpaired,
    KeyMissing,
}

/// What the daemon answers a `hello` with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hello {
    /// The caller's nonce, echoed.
    Fresh,
    /// A nonce of zeros: an answer recorded earlier.
    Replayed,
}

#[derive(Clone)]
struct Spec {
    /// The trust file and the pin exist.
    trust: bool,
    daemon: Daemon,
    /// The label of the key that signs `hello`, when it is not the pinned one.
    signer: Option<&'static str>,
    hello: Hello,
    /// Added to the pid `gate.json` names, so it differs from the `hello`'s.
    pid_skew: u32,
    /// The `hex.md` text, when the project has one.
    hex_md: Option<String>,
    /// The client has sent `initialize`.
    initialized: bool,
    /// The program that stands for the gate invocation, instead of the stub.
    program: Option<PathBuf>,
    /// The deadline of the start command.
    deadline: Option<Duration>,
    /// The heartbeat interval.
    heartbeat: Option<Duration>,
}

impl Spec {
    fn new() -> Self {
        Self {
            trust: true,
            daemon: Daemon::Paired,
            signer: None,
            hello: Hello::Fresh,
            pid_skew: 0,
            hex_md: None,
            initialized: true,
            program: None,
            deadline: None,
            heartbeat: None,
        }
    }
}

struct Fx {
    _dir: tempfile::TempDir,
    env: GateEnv,
    forger: Forger,
    daemon: FakeDaemon,
    token: String,
    state: Arc<ConsoleState>,
    stub: Stub,
    ticker: Arc<Ticker>,
    ready: Arc<AtomicBool>,
    polls: Arc<AtomicUsize>,
    handle: JoinHandle<()>,
}

fn client() -> Client {
    Client {
        name: "hex-contract-test".to_owned(),
        version: "2.1.337".to_owned(),
    }
}

impl Fx {
    async fn start(spec: Spec) -> Self {
        let dir = must(tempfile::tempdir(), "a temp dir");
        let base = must(dir.path().canonicalize(), "the temp dir resolves");
        let (worktree, common) = (base.join("worktree"), base.join("common"));
        must(fs::create_dir_all(&worktree), "the worktree");
        must(fs::create_dir_all(&common), "the common dir");
        if let Some(text) = &spec.hex_md {
            must(
                fs::create_dir_all(worktree.join(".agents/memory")),
                "memory",
            );
            must(
                fs::write(worktree.join(".agents/memory/hex.md"), text),
                "hex.md",
            );
        }
        let mut config = Config::new(&worktree, &common);
        config.port = free_port();
        let state = Arc::new(ConsoleState::new(config));

        let env = must(GateEnv::new(), "the gate environment");
        let forger = Forger::new("daemon");
        if spec.trust {
            must(forger.install(&env), "the trust file and the pin");
        }
        let signer = spec.signer.map_or_else(|| forger.clone(), Forger::new);
        let token = secret();
        let daemon = must(
            FakeDaemon::start(&signer, &token, ORIGIN),
            "the fake daemon",
        );
        daemon.set_echo_nonce(spec.hello == Hello::Fresh);
        write_gate_files(&env, &forger, daemon.port(), &token, &spec);

        let stub = Stub::new(&base.join("stub"));
        let ticker = Ticker::new();
        let ready = Arc::new(AtomicBool::new(spec.initialized));
        let polls = Arc::new(AtomicUsize::new(0));
        let initialized: Initialized = {
            let (ready, polls) = (Arc::clone(&ready), Arc::clone(&polls));
            Arc::new(move || {
                polls.fetch_add(1, Ordering::SeqCst);
                ready.load(Ordering::SeqCst).then(client)
            })
        };
        let program = spec.program.clone().unwrap_or_else(|| stub.path());
        let mut plan = Plan::new(
            Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir()),
            program.display().to_string(),
            initialized,
        );
        plan.sleep = ticker.sleep();
        plan.poll = Duration::from_millis(5);
        if let Some(deadline) = spec.deadline {
            plan.deadline = deadline;
        }
        if let Some(heartbeat) = spec.heartbeat {
            plan.heartbeat = heartbeat;
        }
        let handle = register::spawn_with(&state, plan);
        tokio::task::yield_now().await;
        Self {
            _dir: dir,
            env,
            forger,
            daemon,
            token,
            state,
            stub,
            ticker,
            ready,
            polls,
            handle,
        }
    }

    /// Ends the task as a clean exit does, and waits for it to finish.
    async fn stop(self) {
        self.state.shutdown.cancel();
        must(
            tokio::time::timeout(GUARD, self.handle).await,
            "the task ends after the shutdown",
        )
        .unwrap_or_else(|error| panic!("the task panicked: {error}"));
    }

    fn requests(&self, method: &str, path: &str) -> Vec<Recorded> {
        self.daemon
            .requests()
            .into_iter()
            .filter(|request| request.method == method && request.path == path)
            .collect()
    }

    fn registrations(&self) -> Vec<RegisterRequest> {
        self.daemon
            .registrations()
            .iter()
            .map(|body| {
                must(
                    proto::from_slice(body.to_string().as_bytes()),
                    "a registration",
                )
            })
            .collect()
    }

    async fn registered(&self, n: usize) -> Vec<RegisterRequest> {
        until("a registration", || {
            let all = self.registrations();
            (all.len() >= n).then_some(all)
        })
        .await
    }

    /// True when any request the daemon saw carried the control token or a
    /// body that names a secret of this session.
    fn token_was_sent(&self) -> bool {
        self.daemon
            .requests()
            .iter()
            .any(|request| request.bearer() == Some(self.token.as_str()))
    }
}

/// `gate.json` and `control.token` as the daemon leaves them in the run
/// directory.
fn write_gate_files(env: &GateEnv, forger: &Forger, port: u16, token: &str, spec: &Spec) {
    let file = json!({
        "schema_version": 1,
        "pid": std::process::id() + spec.pid_skew,
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": [1, 1],
        "api_gate": [1, 1],
        "origin": ORIGIN,
        "control_port": port,
        "state": "running",
        "paired": spec.daemon == Daemon::Paired,
        "key": if spec.daemon == Daemon::KeyMissing { "missing" } else { "ok" },
        "kid": if spec.daemon == Daemon::KeyMissing { Value::Null } else { json!(forger.kid()) },
        "started": "2026-12-06T10:00:00Z",
    })
    .to_string();
    let _checked: GateFile = must(
        proto::from_slice(file.as_bytes()),
        "gate.json is the record's shape",
    );
    private_file(&env.run_dir().join("gate.json"), file.as_bytes());
    private_file(&env.run_dir().join("control.token"), token.as_bytes());
}

fn hex_md(yaml: &str) -> String {
    format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n")
}

// --- defaults -------------------------------------------------------------------------

#[test]
fn the_plan_carries_the_records_numbers() {
    let plan = Plan::new(
        Dirs::from_bases(Path::new("/s"), Path::new("/c"), Some(Path::new("/r"))),
        "hex-gate",
        Arc::new(|| None),
    );
    assert_eq!(plan.deadline, secs(30), "C-3302: a 30 s deadline");
    assert_eq!(plan.heartbeat, secs(60), "C-3309: every 60 s");
    assert_eq!(
        plan.backoff,
        [mins(1), mins(2), mins(4), mins(8), mins(10)],
        "C-3302: 1, 2, 4, 8, then 10 minutes"
    );
}

// --- start after initialize -----------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_starts_before_initialize() {
    let mut spec = Spec::new();
    spec.initialized = false;
    let fx = Fx::start(spec).await;
    until("the task to ask for the client", || {
        (fx.polls.load(Ordering::SeqCst) >= 5).then_some(())
    })
    .await;
    assert!(fx.stub.runs().is_empty(), "the start command ran early");
    assert!(
        fx.daemon.requests().is_empty(),
        "the daemon was contacted early"
    );
    let gate = gate_object();
    assert_eq!((gate.state, gate.reason), (HealthzState::Starting, None));

    fx.ready.store(true, Ordering::SeqCst);
    fx.registered(1).await;
    assert_eq!(fx.stub.runs(), ["start --json"], "C-3301's launch form");
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_client_comes_from_the_registration_file() {
    let mut spec = Spec::new();
    spec.initialized = false;
    let fx = Fx::start(spec).await;
    // `Plan::production` follows the console's own registration file for the client.
    let file = must(
        hex::console::paths::registration_file(
            &fx.state.config.common_dir,
            &fx.state.config.server_id,
        ),
        "the registration path",
    );
    let mut registration: Value = json!({
        "schema_version": 1,
        "server_id": fx.state.config.server_id,
        "epoch": fx.state.config.epoch,
        "pid": std::process::id(),
        "ancestry": [],
        "port": fx.state.port(),
        "hook_secret": secret(),
        "worktree": fx.state.config.worktree.display().to_string(),
        "common_dir": fx.state.config.common_dir.display().to_string(),
        "session_id": null,
        "started": "2026-12-06T10:00:00Z",
        "api": {"ws": 1, "hook": 1, "gate": 1},
    });
    must(
        hex::console::runfiles::replace(&file, registration.to_string().as_bytes()),
        "a registration without a client",
    );
    fx.state.shutdown.cancel();
    let _ = fx.handle.await;

    // A task built from the production plan reads the same file.
    let state = Arc::clone(&fx.state);
    let mut plan = some(Plan::production(&state), "a production plan");
    let ticker = Ticker::new();
    plan.sleep = ticker.sleep();
    plan.poll = Duration::from_millis(5);
    plan.dirs = Dirs::from_bases(
        fx.env.state_home(),
        fx.env.config_home(),
        fx.env.runtime_dir(),
    );
    plan.invocation = fx.stub.path().display().to_string();
    let fresh = Arc::new(ConsoleState::new(state.config.clone()));
    fresh.set_port(state.port());
    let handle = register::spawn_with(&fresh, plan);
    assert_eq!(gate_object().state, HealthzState::Starting);
    assert!(fx.stub.runs().is_empty(), "no client yet: no start");
    if let Some(map) = registration.as_object_mut() {
        map.insert(
            "client".to_owned(),
            json!({"name": "claude-code", "version": "2.1.337"}),
        );
    }
    must(
        hex::console::runfiles::replace(&file, registration.to_string().as_bytes()),
        "a registration with a client",
    );
    until("the start command", || {
        (!fx.stub.runs().is_empty()).then_some(())
    })
    .await;
    fresh.shutdown.cancel();
    let _ = handle.await;
}

// --- hello first ----------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_hello_is_verified_before_the_secret_and_the_registration_names_the_record() {
    let fx = Fx::start(Spec::new()).await;
    let registrations = fx.registered(1).await;
    let requests = fx.daemon.requests();
    let first = some(requests.first(), "a first request");
    assert_eq!(
        (first.method.as_str(), first.path.as_str()),
        ("GET", "/control/v1/hello")
    );
    assert_eq!(
        first.header("authorization"),
        None,
        "hello needs no credential"
    );
    let nonce = some(first.query_param("nonce"), "a nonce");
    assert!(
        nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()),
        "a 32-hex nonce: {nonce}"
    );
    let second = some(requests.get(1), "a second request");
    assert_eq!(
        (second.method.as_str(), second.path.as_str()),
        ("POST", "/control/v1/register")
    );
    assert_eq!(
        second.bearer(),
        Some(fx.token.as_str()),
        "the control token"
    );

    let [registration] = registrations.as_slice() else {
        panic!("one registration, got {}", registrations.len());
    };
    let config = &fx.state.config;
    assert_eq!(registration.server_id, config.server_id);
    assert_eq!(registration.epoch, config.epoch);
    assert_eq!(registration.port, fx.state.port());
    assert_eq!(registration.session_id, None, "no hook has named a session");
    assert_eq!(registration.worktree, config.worktree.display().to_string());
    assert_eq!(
        registration.common_dir,
        config.common_dir.display().to_string()
    );
    assert_eq!(registration.client, client());
    assert_eq!(
        registration.api,
        Api {
            ws: 1,
            hook: 1,
            gate: 1
        }
    );
    assert_eq!(registration.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(registration.pid, std::process::id());
    let secret = &registration.gate_secret;
    assert!(
        secret.len() == 64 && secret.bytes().all(|b| b.is_ascii_hexdigit()),
        "a 256-bit secret in hex"
    );
    assert_ne!(
        *secret, fx.token,
        "the session secret is not the control token"
    );
    fx.stop().await;
}

/// A listener that answers every request with `body` and keeps what it was sent.
fn rogue(body: &'static str) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = must(
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)),
        "bind a rogue port",
    );
    let port = must(listener.local_addr(), "the port").port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = vec![0_u8; 8192];
            let read = stream.read(&mut buf).unwrap_or(0);
            let text = String::from_utf8_lossy(buf.get(..read).unwrap_or_default()).into_owned();
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(text);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (port, seen)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unsigned_hello_is_refused_before_any_secret_is_sent() {
    let (port, seen) = rogue(
        r#"{"payloadType":"application/vnd.hex.gate.hello.v1+json","payload":"e30","signatures":[]}"#,
    );
    let env = must(GateEnv::new(), "the gate environment");
    let forger = Forger::new("daemon");
    must(forger.install(&env), "the trust file and the pin");
    let token = secret();
    let spec = Spec::new();
    write_gate_files(&env, &forger, port, &token, &spec);

    let dir = must(tempfile::tempdir(), "a temp dir");
    let state = Arc::new(ConsoleState::new(Config::new(dir.path(), dir.path())));
    state.set_port(free_port());
    let stub = Stub::new(&dir.path().join("stub"));
    let mut plan = Plan::new(
        Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir()),
        stub.path().display().to_string(),
        Arc::new(|| Some(client())),
    );
    plan.sleep = Ticker::new().sleep();
    let handle = register::spawn_with(&state, plan);

    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason, gate.origin, gate.version),
        (
            HealthzState::Unavailable,
            Some(HealthzReason::UntrustedKey),
            None,
            None
        )
    );
    let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(
        seen.len(),
        1,
        "the unsigned hello is the only request: {seen:?}"
    );
    assert!(
        seen.iter()
            .all(|raw| !raw.contains(&token) && !raw.to_lowercase().contains("authorization")),
        "no credential reached the rogue listener"
    );
    state.shutdown.cancel();
    let _ = handle.await;
}

async fn refused_hello(spec: Spec) {
    let fx = Fx::start(spec).await;
    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason, gate.origin, gate.version),
        (
            HealthzState::Unavailable,
            Some(HealthzReason::UntrustedKey),
            None,
            None
        ),
        "an unverified hello shows nothing of the daemon"
    );
    let paths: Vec<String> = fx.daemon.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(
        paths,
        ["/control/v1/hello"],
        "nothing but the hello was asked"
    );
    assert!(
        !fx.token_was_sent(),
        "the control token went to a daemon that was not verified"
    );
    assert_eq!(fx.registrations().len(), 0);
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hello_signed_by_a_foreign_key_is_refused_before_any_secret_is_sent() {
    let mut spec = Spec::new();
    spec.signer = Some("squatter");
    refused_hello(spec).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_replayed_hello_is_refused_before_any_secret_is_sent() {
    let mut spec = Spec::new();
    spec.hello = Hello::Replayed;
    refused_hello(spec).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hello_of_another_process_than_gate_json_names_is_refused() {
    let mut spec = Spec::new();
    spec.pid_skew = 1;
    refused_hello(spec).await;
}

// --- the gate object, every reason ----------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_paired_running_daemon_is_running_with_no_reason() {
    let fx = Fx::start(Spec::new()).await;
    fx.registered(1).await;
    let gate = until("the running state", || {
        let gate = gate_object();
        (gate.state == HealthzState::Running).then_some(gate)
    })
    .await;
    assert_eq!(
        gate,
        HealthzGate {
            state: HealthzState::Running,
            origin: Some(ORIGIN.to_owned()),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            paired: Some(true),
            reason: None,
        }
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unpaired_daemon_is_unavailable_with_not_paired() {
    let mut spec = Spec::new();
    spec.daemon = Daemon::Unpaired;
    let fx = Fx::start(spec).await;
    fx.registered(1).await;
    let gate = settled().await;
    assert_eq!(
        gate,
        HealthzGate {
            state: HealthzState::Unavailable,
            origin: Some(ORIGIN.to_owned()),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            paired: Some(false),
            reason: Some(HealthzReason::NotPaired),
        }
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_daemon_that_offered_pairing_and_heard_nothing_is_pairing_stalled() {
    let mut spec = Spec::new();
    spec.daemon = Daemon::Unpaired;
    let fx = Fx::start(spec).await;
    let status = StatusObject {
        running: true,
        reachable: true,
        version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        protocol: Some([1, 1]),
        pid: Some(std::process::id()),
        origin: Some(ORIGIN.to_owned()),
        hosts: Some(vec!["hex-gate.localhost:7741".to_owned()]),
        control_port: Some(fx.daemon.port()),
        state: Some(proto::GateState::Running),
        kid: Some(fx.forger.kid().to_owned()),
        trust_seq: Some(1),
        pin_kid: Some(fx.forger.kid().to_owned()),
        key: Some(proto::KeyState::Ok),
        pairings: Vec::new(),
        sessions: Vec::new(),
        audit: None,
        pairing_stalled: true,
    };
    fx.daemon.script(
        "GET",
        "/control/v1/status",
        Reply::json(200, &must(serde_json::to_value(&status), "status")),
    );
    fx.registered(1).await;
    let gate = until("the stalled reason", || {
        let gate = gate_object();
        (gate.reason == Some(HealthzReason::PairingStalled)).then_some(gate)
    })
    .await;
    assert_eq!(gate.state, HealthzState::Unavailable);
    let asked = fx.requests("GET", "/control/v1/status");
    assert_eq!(
        asked.first().and_then(Recorded::bearer),
        Some(fx.token.as_str()),
        "status needs the control token"
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_trust_file_or_pin_nothing_is_sent_and_the_reason_is_trust_missing() {
    let mut spec = Spec::new();
    spec.trust = false;
    let fx = Fx::start(spec).await;
    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::TrustMissing))
    );
    assert!(!fx.token_was_sent());
    assert_eq!(fx.registrations().len(), 0);
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_daemon_without_its_key_is_key_missing_and_gets_no_registration() {
    let mut spec = Spec::new();
    spec.daemon = Daemon::KeyMissing;
    let fx = Fx::start(spec).await;
    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::KeyMissing))
    );
    assert!(
        fx.registrations().is_empty(),
        "a daemon that cannot sign cannot be verified"
    );
    assert!(!fx.token_was_sent());
    fx.stop().await;
}

/// What the start command prints for a failure the daemon names, and the reason it becomes.
const START_CLASSES: [(&str, HealthzReason); 9] = [
    ("port_in_use", HealthzReason::PortInUse),
    ("port_excluded", HealthzReason::PortExcluded),
    ("state_unusable", HealthzReason::StateUnusable),
    ("config_invalid", HealthzReason::StateUnusable),
    ("state_too_new", HealthzReason::StateTooNew),
    ("incompatible", HealthzReason::Incompatible),
    ("unavailable", HealthzReason::NotRunning),
    ("conflict", HealthzReason::NotRunning),
    ("timeout", HealthzReason::NotRunning),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_failure_class_of_start_becomes_its_reason() {
    for (class, reason) in START_CLASSES {
        // The client says nothing until the stub holds the failure, so the first start is the failing one.
        let mut spec = Spec::new();
        spec.initialized = false;
        let fx = Fx::start(spec).await;
        fx.stub.fail(class);
        fx.ready.store(true, Ordering::SeqCst);
        let gate = settled().await;
        assert_eq!(
            (gate.state, gate.reason, gate.origin.as_deref()),
            (HealthzState::Unavailable, Some(reason), None),
            "start failed with {class}"
        );
        assert!(
            fx.daemon.requests().is_empty(),
            "{class}: no daemon was asked anything"
        );
        assert_eq!(
            fx.ticker.waits(1).await,
            [mins(1)],
            "{class}: the first failure waits one minute"
        );
        fx.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_that_cannot_run_or_prints_nothing_readable_is_ocx_failed() {
    // A program that does not exist.
    let mut spec = Spec::new();
    spec.program = Some(PathBuf::from("/nonexistent/hex-gate-invocation"));
    let fx = Fx::start(spec).await;
    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::OcxFailed)),
        "a missing program"
    );
    fx.stop().await;

    // A program that fails with text no daemon writes.
    let mut spec = Spec::new();
    spec.initialized = false;
    let fx = Fx::start(spec).await;
    fx.stub.print("ocx: package not found\n", 1);
    fx.ready.store(true, Ordering::SeqCst);
    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::OcxFailed)),
        "an unreadable failure"
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_that_outlives_its_deadline_is_killed_and_is_ocx_failed() {
    let mut spec = Spec::new();
    spec.initialized = false;
    spec.deadline = Some(Duration::from_millis(300));
    let fx = Fx::start(spec).await;
    fx.stub.hang();
    fx.ready.store(true, Ordering::SeqCst);
    let gate = settled().await;
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::OcxFailed)),
        "C-3302: the start has a deadline"
    );
    assert_eq!(
        fx.ticker.waits(1).await,
        [mins(1)],
        "the task went on to its backoff"
    );
    assert_eq!(fx.daemon.requests().len(), 0);
    fx.stop().await;
}

// --- heartbeat and backoff ------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_heartbeat_follows_every_sixty_seconds() {
    let fx = Fx::start(Spec::new()).await;
    fx.registered(1).await;
    assert_eq!(fx.ticker.waits(1).await, [secs(60)]);
    assert!(
        fx.requests("POST", "/control/v1/heartbeat").is_empty(),
        "not before the wait is over"
    );
    for beats in 1..=2 {
        fx.ticker.step();
        fx.ticker.waits(beats + 1).await;
        let sent = fx.requests("POST", "/control/v1/heartbeat");
        assert_eq!(sent.len(), beats);
        let last = some(sent.last(), "a heartbeat");
        assert_eq!(last.bearer(), Some(fx.token.as_str()));
        let body: ServerRef = must(proto::from_slice(&last.body), "a heartbeat body");
        assert_eq!(body.server_id, fx.state.config.server_id);
    }
    assert_eq!(fx.ticker.calls(), [secs(60); 3]);
    assert_eq!(
        fx.registrations().len(),
        1,
        "a heartbeat is not a registration"
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_heartbeat_runs_start_again_with_the_backoff_and_a_success_resets_it() {
    let mut spec = Spec::new();
    spec.heartbeat = Some(secs(7));
    let fx = Fx::start(spec).await;
    fx.registered(1).await;
    fx.ticker.waits(1).await;

    // The daemon is gone: the heartbeat fails and every start fails.
    fx.daemon
        .script("POST", "/control/v1/heartbeat", Reply::status(503));
    fx.stub.fail("unavailable");
    let mut expected = vec![secs(7)];
    for wait in [mins(1), mins(2), mins(4), mins(8), mins(10), mins(10)] {
        fx.ticker.step();
        expected.push(wait);
        let calls = fx.ticker.waits(expected.len()).await;
        assert_eq!(calls, expected);
    }
    assert_eq!(
        fx.stub.runs().len(),
        1 + 6,
        "the first start, then one re-run after the failed heartbeat and one per backoff"
    );
    let gate = gate_object();
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::NotRunning))
    );

    // The daemon is back: the next attempt registers again and the sequence starts over.
    fx.daemon.script(
        "POST",
        "/control/v1/heartbeat",
        Reply::json(200, &json!({"schema_version": 1})),
    );
    fx.stub.print(START_OK, 0);
    fx.ticker.step();
    expected.push(secs(7));
    assert_eq!(fx.ticker.waits(expected.len()).await, expected);
    assert_eq!(fx.registered(2).await.len(), 2, "registered again");
    let hellos = fx.requests("GET", "/control/v1/hello");
    assert_eq!(hellos.len(), 2);
    assert_ne!(
        hellos.first().and_then(|r| r.query_param("nonce")),
        hellos.get(1).and_then(|r| r.query_param("nonce")),
        "every hello carries a fresh nonce"
    );

    fx.daemon
        .script("POST", "/control/v1/heartbeat", Reply::status(503));
    fx.stub.fail("unavailable");
    fx.ticker.step();
    expected.push(mins(1));
    assert_eq!(
        fx.ticker.waits(expected.len()).await,
        expected,
        "after a success the backoff starts at one minute again"
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_session_id_is_registered_again_with_the_same_secret() {
    let fx = Fx::start(Spec::new()).await;
    let first = fx.registered(1).await;
    fx.state.session.set_session("sess-1", true);
    fx.ticker.step();
    let all = fx.registered(2).await;
    let [before, after] = all.as_slice() else {
        panic!("two registrations, got {}", all.len());
    };
    assert_eq!(first.first(), Some(before));
    assert_eq!(before.session_id, None);
    assert_eq!(after.session_id.as_deref(), Some("sess-1"));
    assert_eq!(
        after.gate_secret, before.gate_secret,
        "one secret for the process"
    );
    fx.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_reset_while_running_latches_the_session_as_untrusted() {
    let fx = Fx::start(Spec::new()).await;
    fx.registered(1).await;
    until("the running state", || {
        (gate_object().state == HealthzState::Running).then_some(())
    })
    .await;
    let next = Forger::new("reset");
    must(
        fs::write(
            fx.env.trust_path(),
            Forger::trust_file(&[&fx.forger, &next]).to_string(),
        ),
        "a trust file with a reset",
    );
    fx.ticker.step();
    let gate = until("the latch", || {
        let gate = gate_object();
        (gate.state != HealthzState::Running).then_some(gate)
    })
    .await;
    assert_eq!(
        (gate.state, gate.reason),
        (HealthzState::Unavailable, Some(HealthzReason::UntrustedKey)),
        "C-3324: the latch shows in gate.reason"
    );
    fx.stop().await;
}

// --- clean exit and the preference ----------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clean_exit_unregisters() {
    let fx = Fx::start(Spec::new()).await;
    fx.registered(1).await;
    let server_id = fx.state.config.server_id.clone();
    let token = fx.token.clone();
    fx.state.shutdown.cancel();
    let sent = until("the unregister", || {
        let sent = fx.requests("POST", "/control/v1/unregister");
        (!sent.is_empty()).then_some(sent)
    })
    .await;
    let [request] = sent.as_slice() else {
        panic!("one unregister, got {}", sent.len());
    };
    assert_eq!(request.method, "POST");
    assert_eq!(request.bearer(), Some(token.as_str()));
    let body: ServerRef = must(proto::from_slice(&request.body), "an unregister body");
    assert_eq!(body.server_id, server_id);
    must(
        tokio::time::timeout(GUARD, fx.handle).await,
        "the task ends after the unregister",
    )
    .unwrap_or_else(|error| panic!("the task panicked: {error}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_that_never_registered_sends_no_unregister() {
    let mut spec = Spec::new();
    spec.signer = Some("squatter");
    let fx = Fx::start(spec).await;
    settled().await;
    let daemon_requests = fx.daemon.requests();
    fx.stop().await;
    assert!(
        daemon_requests
            .iter()
            .all(|r| r.path != "/control/v1/unregister"),
        "nothing to unregister"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn console_gate_off_starts_nothing_and_reports_disabled() {
    let mut spec = Spec::new();
    spec.hex_md = Some(hex_md("console:\n  gate: off"));
    let fx = Fx::start(spec).await;
    let gate = gate_object();
    assert_eq!(
        gate,
        HealthzGate {
            state: HealthzState::Disabled,
            origin: None,
            version: None,
            paired: None,
            reason: Some(HealthzReason::Disabled),
        }
    );
    let (stub_runs, daemon_requests) = (fx.stub.runs(), fx.daemon.requests());
    must(
        tokio::time::timeout(GUARD, fx.handle).await,
        "the task ends at once",
    )
    .unwrap_or_else(|error| panic!("the task panicked: {error}"));
    assert!(stub_runs.is_empty(), "`off` runs no start command");
    assert_eq!(daemon_requests.len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn console_gate_on_or_absent_starts_the_daemon() {
    for text in [
        Some(hex_md("console:\n  gate: on")),
        Some(hex_md("limits:\n  loop-rounds: 1")),
        None,
    ] {
        let mut spec = Spec::new();
        spec.hex_md = text.clone();
        let fx = Fx::start(spec).await;
        fx.registered(1).await;
        assert_eq!(fx.stub.runs(), ["start --json"], "{text:?}");
        fx.stop().await;
    }
}

// --- /healthz over HTTP ---------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn healthz_carries_the_gate_object_in_the_records_shape() {
    let fx = Fx::start(Spec::new()).await;
    fx.registered(1).await;
    until("the running state", || {
        (gate_object().state == HealthzState::Running).then_some(())
    })
    .await;

    let listener = must(http::bind(&fx.state).await, "the listener binds");
    let port = fx.state.port();
    let credentials = Arc::new(Credentials::new());
    let cancel = CancellationToken::new();
    let server = tokio::spawn(http::serve(
        listener,
        Arc::clone(&fx.state),
        Arc::clone(&credentials),
        cancel.clone(),
    ));
    let client = http_client();
    let token = credentials.mint_first_hop();
    let exchange = must(
        client
            .get(format!("http://127.0.0.1:{port}/auth?t={token}"))
            .send()
            .await,
        "the exchange",
    );
    let cookie = some(
        exchange
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next()),
        "a cookie",
    )
    .to_owned();
    let body: Value = must(
        must(
            client
                .get(format!("http://127.0.0.1:{port}/healthz"))
                .header("Cookie", cookie)
                .header("Accept", "application/json")
                .send()
                .await,
            "healthz",
        )
        .json()
        .await,
        "a JSON body",
    );
    let gate = some(body.get("gate"), "a gate object");
    let keys: Vec<&str> = some(gate.as_object(), "an object")
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        ["origin", "paired", "reason", "state", "version"],
        "C-3335"
    );
    assert_eq!(gate.get("state"), Some(&json!("running")));
    assert_eq!(gate.get("origin"), Some(&json!(ORIGIN)));
    assert_eq!(gate.get("paired"), Some(&json!(true)));
    assert_eq!(gate.get("reason"), Some(&Value::Null));

    cancel.cancel();
    let _ = server.await;
    fx.stop().await;
}

// --- the real daemon, through the built binary ----------------------------------------

/// Stops the daemon a test started.
struct Reaper {
    gate_json: PathBuf,
}

impl Drop for Reaper {
    fn drop(&mut self) {
        let file: Option<GateFile> = fs::read(&self.gate_json)
            .ok()
            .and_then(|bytes| proto::from_slice(&bytes).ok());
        if let Some(file) = file {
            let _ = Command::new("kill").arg(file.pid.to_string()).status();
        }
    }
}

/// The built binary's gate invocation; the session splits it on whitespace.
fn gate_invocation() -> String {
    format!("{} gate", hex_bin())
}

fn lines_of(reader: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn executable(path: &Path, text: &str) {
    must(fs::write(path, text), "a script");
    must(
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)),
        "a script is executable",
    );
}

/// The port in the console's listening line on stderr.
async fn listening_port(stderr: &std::sync::mpsc::Receiver<String>) -> u16 {
    let prefix = "hex console: listening on http://127.0.0.1:";
    until("the listening line", || {
        stderr
            .try_recv()
            .ok()
            .and_then(|line| line.strip_prefix(prefix).map(str::to_owned))
            .and_then(|rest| {
                rest.chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()
                    .ok()
            })
    })
    .await
}

/// The `name=value` cookie the first-hop link at `url` sets.
async fn login(url: &str) -> String {
    let exchange = must(http_client().get(url).send().await, "the exchange");
    some(
        exchange
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next()),
        "a cookie",
    )
    .to_owned()
}

/// The `gate` object of `/healthz` on `port`.
async fn healthz_gate(port: u16, cookie: &str) -> HealthzGate {
    let answer = must(
        http_client()
            .get(format!("http://127.0.0.1:{port}/healthz"))
            .header("Cookie", cookie)
            .header("Accept", "application/json")
            .send()
            .await,
        "healthz",
    );
    let body: Value = must(answer.json().await, "a JSON body");
    must(
        proto::from_slice(
            some(body.get("gate"), "a gate object")
                .to_string()
                .as_bytes(),
        ),
        "the gate object",
    )
}

/// The sessions the real daemon lists, read from its control route.
async fn sessions_of(env: &GateEnv) -> Option<Vec<proto::StatusSession>> {
    let file: GateFile =
        proto::from_slice(&fs::read(env.run_dir().join("gate.json")).ok()?).ok()?;
    let token = fs::read_to_string(env.run_dir().join("control.token")).ok()?;
    let answer = http_client()
        .get(format!(
            "http://127.0.0.1:{}/control/v1/status",
            file.control_port
        ))
        .bearer_auth(token.trim())
        .send()
        .await
        .ok()?;
    let status: StatusObject = proto::from_slice(&answer.bytes().await.ok()?).ok()?;
    Some(status.sessions)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_built_server_registers_with_the_real_daemon_and_unregisters_on_exit() {
    let gate = gate_invocation();
    let env = must(GateEnv::new(), "the gate environment");
    let reaper = Reaper {
        gate_json: env.run_dir().join("gate.json"),
    };
    private_file(
        &env.config_dir().join("gate.toml"),
        format!("port = {}\n", free_port()).as_bytes(),
    );
    let repo = TempRepo::new();
    let page_log = repo.temp_dir().join("opened");
    let opener_script = repo.temp_dir().join("opener");
    executable(
        &opener_script,
        &format!("#!/bin/sh\necho \"$@\" >> \"{}\"\n", page_log.display()),
    );
    let link = repo.temp_dir().join("first-hop-link");
    let mut command = Command::new(hex_bin());
    command
        .arg("--root")
        .arg(repo.root())
        .arg("mcp")
        .arg("--print-link")
        .arg(&link)
        .current_dir(repo.root())
        .env("HEX_GATE_INVOCATION", &gate)
        .env("HEX_GATE_OPENER", &opener_script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    env.apply(&mut command);
    let mut child = must(command.spawn(), "hex mcp starts");
    let mut stdin = some(child.stdin.take(), "a stdin pipe");
    let _stdout = lines_of(some(child.stdout.take(), "a stdout pipe"));
    let stderr = lines_of(some(child.stderr.take(), "a stderr pipe"));
    let port = listening_port(&stderr).await;

    // Before `initialize` the daemon is not started.
    let url = must(fs::read_to_string(&link), "the first-hop link");
    let cookie = login(url.trim()).await;
    let healthz = || healthz_gate(port, &cookie);
    let before = healthz().await;
    assert_eq!(
        (before.state, before.reason),
        (HealthzState::Starting, None)
    );
    assert!(
        !env.run_dir().join("gate.json").exists(),
        "no daemon before initialize"
    );

    for frame in [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "hex-contract-test", "version": "2.1.337"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}),
    ] {
        must(writeln!(stdin, "{frame}"), "a frame");
    }
    must(stdin.flush(), "flush");

    let rows = until_async("the session in the daemon's status", || async {
        sessions_of(&env).await.filter(|rows| !rows.is_empty())
    })
    .await;
    let [row] = rows.as_slice() else {
        panic!("one session, got {rows:?}");
    };
    assert_eq!(row.worktree, repo.root().display().to_string());

    let gate = until_async("the gate object to settle", || async {
        let gate = healthz().await;
        (gate.state != HealthzState::Starting).then_some(gate)
    })
    .await;
    assert_eq!(
        (gate.state, gate.reason, gate.paired),
        (
            HealthzState::Unavailable,
            Some(HealthzReason::NotPaired),
            Some(false)
        ),
        "a registered daemon with no pairing"
    );
    assert!(
        !page_log.exists(),
        "S-3302: starting a session opens no page"
    );

    // A clean exit unregisters.
    drop(stdin);
    until_async("the session to leave the daemon's status", || async {
        sessions_of(&env).await.filter(Vec::is_empty)
    })
    .await;
    let _ = child.wait();
    drop(reaper);
}

/// [`until`] for a probe that is itself async.
async fn until_async<T, F, Fut>(what: &str, mut probe: F) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + GUARD;
    loop {
        if let Some(found) = probe().await {
            return found;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// --- the unregister outlives the console's return -------------------------------------

/// The daemon's control listener, slow to take an unregister: it records the
/// request only after `delay`, then answers. Returns its port and the
/// `METHOD path` of every request it has taken.
fn slow_control(forger: &Forger, delay: Duration) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = must(
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)),
        "bind the stub control port",
    );
    let port = must(listener.local_addr(), "the port").port();
    let taken = Arc::new(Mutex::new(Vec::new()));
    let (log, forger) = (Arc::clone(&taken), forger.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let (log, forger) = (Arc::clone(&log), forger.clone());
            std::thread::spawn(move || answer_slowly(stream, &forger, port, delay, &log));
        }
    });
    (port, taken)
}

/// Reads one request, head and body whole: closing with body bytes unread
/// would reset the connection and lose the answer.
fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        let split = raw.windows(4).position(|window| window == b"\r\n\r\n");
        if let Some(split) = split {
            let head = String::from_utf8_lossy(raw.get(..split).unwrap_or_default()).into_owned();
            let length = head
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")?
                        .trim()
                        .parse()
                        .ok()
                })
                .unwrap_or(0_usize);
            if raw.len() >= split + 4 + length {
                return head;
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return String::from_utf8_lossy(&raw).into_owned(),
            Ok(read) => raw.extend_from_slice(chunk.get(..read).unwrap_or_default()),
        }
    }
}

fn answer_slowly(
    mut stream: std::net::TcpStream,
    forger: &Forger,
    port: u16,
    delay: Duration,
    log: &Mutex<Vec<String>>,
) {
    let head = read_request(&mut stream);
    let mut words = head.lines().next().unwrap_or_default().split_whitespace();
    let (method, target) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path == "/control/v1/unregister" {
        // A channel nobody sends on: the wait times out, which is the point.
        let (_hold, never) = std::sync::mpsc::channel::<()>();
        let _ = never.recv_timeout(delay);
    }
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(format!("{method} {path}"));
    let body = if path == "/control/v1/hello" {
        let nonce = query.strip_prefix("nonce=").unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        forger.hello(nonce, ORIGIN, port, now)
    } else {
        br#"{"schema_version":1}"#.to_vec()
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_server_returns_only_after_the_daemon_took_the_unregister() {
    let env = must(GateEnv::new(), "the gate environment");
    let forger = Forger::new("daemon");
    must(forger.install(&env), "the trust file and the pin");
    let (port, taken) = slow_control(&forger, Duration::from_millis(300));
    write_gate_files(&env, &forger, port, &secret(), &Spec::new());
    let repo = TempRepo::new();
    let stub = Stub::new(&repo.temp_dir().join("stub"));
    let mut command = Command::new(hex_bin());
    command
        .arg("--root")
        .arg(repo.root())
        .arg("mcp")
        .current_dir(repo.root())
        .env("HEX_GATE_INVOCATION", stub.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    env.apply(&mut command);
    let mut child = must(command.spawn(), "hex mcp starts");
    let mut stdin = some(child.stdin.take(), "a stdin pipe");
    let _stdout = lines_of(some(child.stdout.take(), "a stdout pipe"));
    let stderr = lines_of(some(child.stderr.take(), "a stderr pipe"));
    listening_port(&stderr).await;
    for frame in [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "hex-contract-test", "version": "2.1.337"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}),
    ] {
        must(writeln!(stdin, "{frame}"), "a frame");
    }
    must(stdin.flush(), "flush");
    let taken_now = || taken.lock().unwrap_or_else(PoisonError::into_inner).clone();
    until("the registration", || {
        taken_now()
            .contains(&"POST /control/v1/register".to_owned())
            .then_some(())
    })
    .await;

    drop(stdin);
    let _ = child.wait();
    assert!(
        taken_now().contains(&"POST /control/v1/unregister".to_owned()),
        "the console returned before the daemon took the unregister: {:?}",
        taken_now()
    );
}
