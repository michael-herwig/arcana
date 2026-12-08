//! Registration with the gate daemon: start it after `initialize`, verify its
//! `hello`, register, heartbeat and unregister on a clean exit.
//!
//! The daemon is a program this process only asks to start; nothing it says is
//! believed until its `hello` verifies against the trust file and the pin, and
//! the control token and the session secret go to no one before that.

use std::future::Future;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ed25519_dalek::Signature;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

use super::health;
use super::input::{self, Link};
use crate::console::model::Registration;
use crate::console::{ConsoleState, paths as console_paths, runfiles};
use crate::gate::envelope::{self, TYPE_HELLO};
use crate::gate::proto::{
    self, Api, Client, GateFile, GateState, HealthzGate, HealthzReason, HealthzState, HelloBody,
    KeyState, RegisterRequest, ServerRef,
};
use crate::gate::trust::{self, Pin, Trust, Watch};
use crate::gate::verify::VerifyError;
use crate::paths::{self, Dirs};
use crate::proc::{self, EnvFilter};
use crate::state::memory::MEMORY;

/// A wait the task can be told to take instead of the clock.
pub type Sleep =
    Arc<dyn Fn(Duration) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// The client that sent `initialize`, once it has.
pub type Initialized = Arc<dyn Fn() -> Option<Client> + Send + Sync>;

/// The control protocol and `api.gate` version this build speaks.
const VERSION: u32 = 1;

/// The longest one request to the control listener takes.
const CALL: Duration = Duration::from_secs(5);

/// How long the clean exit waits for the daemon to take the unregister.
const UNREGISTER: Duration = Duration::from_secs(1);

/// The most bytes read from a control answer or a state file.
const LIMIT: usize = 256 * 1024;

/// How far a `hello`'s issue time may lie from this clock, in seconds.
const MAX_SKEW_SECS: u64 = 60;

/// The key under `console:` in `hex.md` › Preferences that switches the gate off.
const PREFERENCE: &str = "gate";

/// Everything the registration task depends on.
pub struct Plan {
    /// The gate's directories.
    pub dirs: Dirs,
    /// The gate invocation: a program and its leading arguments, split on
    /// white space, to which `start --json` is appended.
    pub invocation: String,
    /// Variables the start command runs with, on top of this process's.
    pub env: Vec<(String, String)>,
    /// How long the start command may run.
    pub deadline: Duration,
    /// The time between heartbeats.
    pub heartbeat: Duration,
    /// The waits after consecutive failed starts; the last one repeats.
    pub backoff: Vec<Duration>,
    /// How often the task asks whether `initialize` came.
    pub poll: Duration,
    /// The client, once `initialize` came.
    pub client: Initialized,
    /// How the task waits.
    pub sleep: Sleep,
}

impl Plan {
    /// A plan with the record's numbers: a 30 s deadline, a heartbeat every
    /// 60 s, and a backoff of 1, 2, 4, 8, then 10 minutes.
    #[must_use]
    pub fn new(dirs: Dirs, invocation: impl Into<String>, client: Initialized) -> Self {
        let minute = Duration::from_secs(60);
        Self {
            dirs,
            invocation: invocation.into(),
            env: Vec::new(),
            deadline: Duration::from_secs(30),
            heartbeat: minute,
            backoff: [1, 2, 4, 8, 10].map(|n| minute * n).to_vec(),
            poll: Duration::from_millis(100),
            client,
            sleep: Arc::new(|wait| Box::pin(tokio::time::sleep(wait))),
        }
    }

    /// The plan of this process: the user's directories, the gate invocation
    /// and the client the console's registration file names. `None` when the
    /// platform names no home directory.
    #[must_use]
    pub fn production(state: &ConsoleState) -> Option<Self> {
        let dirs = paths::dirs().ok()?.clone();
        let file =
            console_paths::registration_file(&state.config.common_dir, &state.config.server_id)
                .ok()?;
        let client: Initialized = Arc::new(move || {
            let registration = runfiles::read_versioned::<Registration>(&file, 1).ok()?;
            registration.client.map(|client| Client {
                name: client.name,
                version: client.version,
            })
        });
        Some(Self::new(dirs, crate::gate::invocation::prefix(), client))
    }
}

/// Starts the registration task; `server::run` calls it once the console
/// listens. The task ends with the console's shutdown, after its unregister;
/// the caller awaits the handle so the process does not exit under it.
pub fn spawn(state: &Arc<ConsoleState>) -> Option<JoinHandle<()>> {
    Plan::production(state).map(|plan| spawn_with(state, plan))
}

/// Starts the registration task with `plan`. With `console.gate` off the
/// handle is of a task that has already ended.
pub fn spawn_with(state: &Arc<ConsoleState>, plan: Plan) -> JoinHandle<()> {
    if !gate_enabled(&state.config.worktree) {
        health::set(health::disabled());
        return tokio::spawn(async {});
    }
    health::set(health::starting());
    let task = Task::new(Arc::clone(state), plan);
    tokio::spawn(task.run())
}

// --- the preference ------------------------------------------------------------------

/// False when `hex.md` › Preferences holds `console: {gate: off}`; the gate is
/// on when the key, the block or the file is absent or unreadable.
fn gate_enabled(worktree: &Path) -> bool {
    let text = worktree
        .ancestors()
        .map(|dir| dir.join(MEMORY))
        .find_map(|file| std::fs::read_to_string(file).ok());
    text.is_none_or(|text| !gate_is_off(&text))
}

/// Reads the first fenced `yaml` block under `## Preferences` as YAML and
/// looks for `gate: off` beneath a top-level `console:`, in block or flow form.
fn gate_is_off(markdown: &str) -> bool {
    let (mut in_preferences, mut in_block) = (false, false);
    let mut block = String::new();
    for line in markdown.lines() {
        let line = line.trim_end();
        if !in_block {
            if let Some(heading) = line.strip_prefix("## ") {
                in_preferences = heading.trim() == "Preferences";
            } else if in_preferences && (line.starts_with("```yaml") || line.starts_with("```yml"))
            {
                in_block = true;
            }
        } else if line.starts_with("```") {
            break;
        } else {
            block.push_str(line);
            block.push('\n');
        }
    }
    let Ok(yaml_serde::Value::Mapping(top)) = yaml_serde::from_str::<yaml_serde::Value>(&block)
    else {
        return false;
    };
    let gate = top
        .get("console")
        .and_then(|console| console.get(PREFERENCE));
    match gate {
        Some(yaml_serde::Value::String(word)) => word.trim().eq_ignore_ascii_case("off"),
        Some(yaml_serde::Value::Bool(on)) => !on,
        _ => false,
    }
}

// --- the task --------------------------------------------------------------------------

/// What one attempt to reach the daemon came to.
enum Step {
    /// The session is registered.
    Registered,
    /// The daemon cannot be used, for this reason.
    Failed(HealthzReason),
    /// The console is shutting down.
    Stopped,
}

/// Why the heartbeat loop ended.
enum Beats {
    Lost,
    Stopped,
}

/// What the daemon last heard in a registration.
struct Heard {
    session_id: Option<String>,
}

/// What the task knows of the daemon it registered with.
struct Contact {
    port: u16,
    token: String,
    origin: String,
    version: String,
}

/// The key the first verified `hello` pinned for the life of this process.
struct Pinned {
    kid: String,
    seq: u64,
    /// The task's own follower of the trust files, for `/healthz`; the link
    /// the input receipt verifies with has its own.
    watch: Watch,
}

struct Task {
    state: Arc<ConsoleState>,
    plan: Plan,
    /// The 256-bit secret the daemon presents to `/gate/v1`; never leaves memory.
    secret: String,
    /// The start of the task's own clock, which advances with every wait the
    /// task takes, so the trust files' re-read throttle follows it.
    base: Instant,
    elapsed: Duration,
    pinned: Option<Pinned>,
    contact: Option<Contact>,
    /// The `session_id` the daemon last heard, once registered.
    registered: Option<Heard>,
    /// The client that sent `initialize`.
    client: Client,
}

impl Task {
    fn new(state: Arc<ConsoleState>, plan: Plan) -> Self {
        Self {
            state,
            plan,
            client: Client {
                name: String::new(),
                version: String::new(),
            },
            secret: String::new(),
            base: Instant::now(),
            elapsed: Duration::ZERO,
            pinned: None,
            contact: None,
            registered: None,
        }
    }

    async fn run(mut self) {
        let Some(client) = self.initialized().await else {
            return;
        };
        self.client = client;
        let Some(secret) = random_hex(32) else {
            health::set(failure(HealthzReason::NotRunning));
            return;
        };
        self.secret = secret;
        let mut failures = 0_usize;
        loop {
            match self.cycle().await {
                Step::Stopped => break,
                Step::Registered => {
                    failures = 0;
                    if matches!(self.beats().await, Beats::Stopped) {
                        break;
                    }
                }
                Step::Failed(reason) => {
                    health::set(failure(reason));
                    let wait = backoff(&self.plan.backoff, failures);
                    failures = failures.saturating_add(1);
                    if !self.wait(wait).await {
                        break;
                    }
                }
            }
        }
        self.unregister().await;
    }

    /// The client, once the MCP `initialize` named it; `None` on shutdown.
    async fn initialized(&mut self) -> Option<Client> {
        loop {
            let ask = Arc::clone(&self.plan.client);
            if let Ok(Some(client)) = tokio::task::spawn_blocking(move || ask()).await {
                return Some(client);
            }
            tokio::select! {
                () = self.state.shutdown.cancelled() => return None,
                () = tokio::time::sleep(self.plan.poll) => {}
            }
        }
    }

    /// Waits `wait` through the plan's sleeper; false when the console shuts down first.
    async fn wait(&mut self, wait: Duration) -> bool {
        let sleep = (self.plan.sleep)(wait);
        tokio::select! {
            () = self.state.shutdown.cancelled() => false,
            () = sleep => {
                self.elapsed = self.elapsed.saturating_add(wait);
                true
            }
        }
    }

    fn now(&self) -> Instant {
        self.base + self.elapsed
    }

    /// Starts the daemon, verifies it, registers and reports its health.
    async fn cycle(&mut self) -> Step {
        match self.start_daemon().await {
            Ok(()) => {}
            Err(Some(reason)) => return Step::Failed(reason),
            Err(None) => return Step::Stopped,
        }
        match self.reach().await {
            Ok(file) => {
                self.publish(&file).await;
                Step::Registered
            }
            Err(reason) => Step::Failed(reason),
        }
    }

    /// Runs `<invocation> start --json` under the deadline. `Err(None)` when
    /// the console shut down meanwhile.
    async fn start_daemon(&self) -> Result<(), Option<HealthzReason>> {
        let words: Vec<String> = self
            .plan
            .invocation
            .split_whitespace()
            .map(str::to_owned)
            .chain(["start".to_owned(), "--json".to_owned()])
            .collect();
        let (env, deadline) = (self.plan.env.clone(), self.plan.deadline);
        let ran = tokio::task::spawn_blocking(move || {
            let argv: Vec<&str> = words.iter().map(String::as_str).collect();
            let set: Vec<(&str, &str)> = env
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect();
            proc::run(
                &argv,
                None,
                EnvFilter {
                    remove: &[],
                    set: &set,
                },
                None,
                deadline,
            )
        });
        let ran = tokio::select! {
            () = self.state.shutdown.cancelled() => return Err(None),
            ran = ran => ran.map_err(|_| Some(HealthzReason::NotRunning))?,
        };
        if !ran.present || ran.timed_out {
            return Err(Some(HealthzReason::OcxFailed));
        }
        let printed: Option<Value> = serde_json::from_str(ran.stdout.trim()).ok();
        if ran.code == 0 {
            return Ok(());
        }
        let class = printed
            .as_ref()
            .filter(|object| object.get("ok") == Some(&Value::Bool(false)))
            .and_then(|object| object.get("error")?.get("class")?.as_str());
        Err(Some(
            class.map_or(HealthzReason::OcxFailed, reason_of_class),
        ))
    }

    /// Reads the daemon's files, verifies its `hello`, arms the link and
    /// registers; the reason when any step refuses.
    async fn reach(&mut self) -> Result<GateFile, HealthzReason> {
        let dirs = self.plan.dirs.clone();
        let (file, token) = blocking(move || read_daemon(&dirs))
            .await
            .ok_or(HealthzReason::NotRunning)??;
        if file.key == KeyState::Missing {
            return Err(HealthzReason::KeyMissing);
        }
        let in_range = |range: [u32; 2]| (range[0]..=range[1]).contains(&VERSION);
        if !in_range(file.protocol) || !in_range(file.api_gate) {
            return Err(HealthzReason::Incompatible);
        }
        let dirs = self.plan.dirs.clone();
        let (trust, pin) = blocking(move || read_trust(&dirs))
            .await
            .ok_or(HealthzReason::NotRunning)??;
        let hello = self.hello(&file, &trust, &pin).await?;
        self.pin_key(&trust).await?;
        self.contact = Some(Contact {
            port: file.control_port,
            token,
            origin: hello.origin,
            version: hello.version,
        });
        self.register().await?;
        Ok(file)
    }

    /// Asks for a `hello` with a fresh nonce and checks it before anything
    /// else is sent to the daemon.
    async fn hello(
        &self,
        file: &GateFile,
        trust: &Trust,
        pin: &Pin,
    ) -> Result<HelloBody, HealthzReason> {
        let nonce = random_hex(16).ok_or(HealthzReason::NotRunning)?;
        let path = format!("/control/v1/hello?nonce={nonce}");
        let answer = call(file.control_port, "GET", &path, None, b"")
            .await
            .filter(|answer| answer.status == 200)
            .ok_or(HealthzReason::NotRunning)?;
        check_hello(trust, pin, &answer.body, &nonce, file, unix_seconds())
            .map_err(reason_of_verify)
    }

    /// Pins the key of the first verified `hello` and arms the input link
    /// with it, once; a later `hello` for another key is a latch.
    async fn pin_key(&mut self, trust: &Trust) -> Result<(), HealthzReason> {
        let Some(active) = trust.active() else {
            return Err(HealthzReason::UntrustedKey);
        };
        if let Some(pinned) = &self.pinned {
            let same = pinned.kid == active.kid && pinned.seq == trust.seq;
            return if same {
                Ok(())
            } else {
                Err(HealthzReason::UntrustedKey)
            };
        }
        let dirs = self.plan.dirs.clone();
        let now = self.now();
        let (link_watch, own_watch) = blocking(move || {
            let (trust_file, pin_file) = trust_paths(&dirs);
            Some((
                Watch::start(&trust_file, &pin_file, now),
                Watch::start(&trust_file, &pin_file, now),
            ))
        })
        .await
        .flatten()
        .ok_or(HealthzReason::NotRunning)?;
        let (link_watch, watch) = (
            link_watch.map_err(reason_of_verify)?,
            own_watch.map_err(reason_of_verify)?,
        );
        self.pinned = Some(Pinned {
            kid: active.kid.clone(),
            seq: trust.seq,
            watch,
        });
        // The daemon's identity challenge arrives during `register`, so the
        // link answers it from here on.
        input::arm(
            &self.state,
            Link::new(&self.secret, link_watch, self.client.clone()),
        );
        Ok(())
    }

    /// `POST /control/v1/register` with this session's record.
    async fn register(&mut self) -> Result<(), HealthzReason> {
        let session_id = self.state.session.snapshot().session_id;
        let config = &self.state.config;
        let request = RegisterRequest {
            server_id: config.server_id.clone(),
            epoch: config.epoch.clone(),
            port: self.state.port(),
            session_id: session_id.clone(),
            worktree: config.worktree.display().to_string(),
            common_dir: config.common_dir.display().to_string(),
            client: self.client.clone(),
            api: Api {
                ws: VERSION,
                hook: VERSION,
                gate: VERSION,
            },
            version: env!("CARGO_PKG_VERSION").to_owned(),
            pid: std::process::id(),
            gate_secret: self.secret.clone(),
        };
        let body = serde_json::to_vec(&request).map_err(|_| HealthzReason::NotRunning)?;
        if self.post("/control/v1/register", &body).await {
            self.registered = Some(Heard { session_id });
            Ok(())
        } else {
            Err(HealthzReason::NotRunning)
        }
    }

    /// A control `POST` with the token; true on 200.
    async fn post(&self, path: &str, body: &[u8]) -> bool {
        let Some(contact) = &self.contact else {
            return false;
        };
        call(contact.port, "POST", path, Some(&contact.token), body)
            .await
            .is_some_and(|answer| answer.status == 200)
    }

    /// Heartbeats until one fails or the console shuts down.
    async fn beats(&mut self) -> Beats {
        loop {
            if !self.wait(self.plan.heartbeat).await {
                return Beats::Stopped;
            }
            if !self.beat().await {
                return Beats::Lost;
            }
        }
    }

    /// One heartbeat: re-register when the session was named since, beat, and
    /// refresh the health from `gate.json` and the trust files.
    async fn beat(&mut self) -> bool {
        let named = self.state.session.snapshot().session_id;
        let heard = self.registered.as_ref().map(|heard| &heard.session_id);
        if heard != Some(&named) && self.register().await.is_err() {
            return false;
        }
        let Ok(body) = serde_json::to_vec(&ServerRef {
            server_id: self.state.config.server_id.clone(),
        }) else {
            return false;
        };
        if !self.post("/control/v1/heartbeat", &body).await {
            return false;
        }
        let dirs = self.plan.dirs.clone();
        let Some(Ok((file, _))) = blocking(move || read_daemon(&dirs)).await else {
            return false;
        };
        self.publish(&file).await;
        true
    }

    /// Reports the gate: a latched or vanished trust file first, then the
    /// pairing.
    async fn publish(&mut self, file: &GateFile) {
        let now = self.now();
        let trusted = self.pinned.as_mut().map_or(Ok(()), |pinned| {
            let checked = pinned.watch.check(now).map(|_| ());
            match checked {
                Ok(()) if pinned.watch.latched() => Err(HealthzReason::UntrustedKey),
                Ok(()) => Ok(()),
                Err(error) => Err(reason_of_verify(error)),
            }
        });
        let Some(contact) = &self.contact else {
            return;
        };
        let mut gate = HealthzGate {
            state: HealthzState::Unavailable,
            origin: Some(contact.origin.clone()),
            version: Some(contact.version.clone()),
            paired: Some(file.paired),
            reason: None,
        };
        gate.reason = match trusted {
            Err(reason) => Some(reason),
            Ok(()) if file.paired => None,
            Ok(()) if self.pairing_stalled().await => Some(HealthzReason::PairingStalled),
            Ok(()) => Some(HealthzReason::NotPaired),
        };
        if gate.reason.is_none() {
            gate.state = HealthzState::Running;
        }
        health::set(gate);
    }

    /// True when the daemon offered a pairing and heard nothing since.
    async fn pairing_stalled(&self) -> bool {
        let Some(contact) = &self.contact else {
            return false;
        };
        let Some(answer) = call(
            contact.port,
            "GET",
            "/control/v1/status",
            Some(&contact.token),
            b"",
        )
        .await
        .filter(|answer| answer.status == 200) else {
            return false;
        };
        serde_json::from_slice::<Value>(&answer.body)
            .ok()
            .and_then(|status| status.get("pairing_stalled")?.as_bool())
            .unwrap_or(false)
    }

    /// Tells the daemon this session is gone, when it was registered.
    async fn unregister(&self) {
        if self.registered.is_none() {
            return;
        }
        let Ok(body) = serde_json::to_vec(&ServerRef {
            server_id: self.state.config.server_id.clone(),
        }) else {
            return;
        };
        let _ = tokio::time::timeout(UNREGISTER, self.post("/control/v1/unregister", &body)).await;
    }
}

// --- reasons ---------------------------------------------------------------------------

/// The `gate` object of a gate that cannot be used. The daemon is shown only
/// when a `hello` verified, so a refusal shows nothing of it.
const fn failure(reason: HealthzReason) -> HealthzGate {
    HealthzGate {
        state: HealthzState::Unavailable,
        origin: None,
        version: None,
        paired: None,
        reason: Some(reason),
    }
}

/// The reason a failure class of `start --json` becomes.
fn reason_of_class(class: &str) -> HealthzReason {
    match class {
        "port_in_use" => HealthzReason::PortInUse,
        "port_excluded" => HealthzReason::PortExcluded,
        "state_unusable" | "config_invalid" => HealthzReason::StateUnusable,
        "state_too_new" => HealthzReason::StateTooNew,
        "incompatible" => HealthzReason::Incompatible,
        _ => HealthzReason::NotRunning,
    }
}

/// The reason a refused `hello` or trust file becomes: a missing file is its
/// own reason, a version this build cannot read is `incompatible`, and every
/// other refusal means the key or the answer is not the pinned daemon's.
const fn reason_of_verify(error: VerifyError) -> HealthzReason {
    match error {
        VerifyError::TrustMissing => HealthzReason::TrustMissing,
        VerifyError::UnsupportedVersion => HealthzReason::Incompatible,
        _ => HealthzReason::UntrustedKey,
    }
}

/// The wait after `failures` failed starts in a row.
fn backoff(steps: &[Duration], failures: usize) -> Duration {
    steps
        .get(failures)
        .or_else(|| steps.last())
        .copied()
        .unwrap_or(Duration::from_secs(600))
}

// --- files -----------------------------------------------------------------------------

fn trust_paths(dirs: &Dirs) -> (PathBuf, PathBuf) {
    (
        dirs.state().join("trust.json"),
        dirs.config().join("gate-pin.json"),
    )
}

/// `gate.json` and the control token of the daemon that runs.
fn read_daemon(dirs: &Dirs) -> Result<(GateFile, String), HealthzReason> {
    let bytes = paths::read_private(&dirs.run().join("gate.json"), LIMIT)
        .map_err(|_| HealthzReason::NotRunning)?;
    let file: GateFile = proto::from_slice(&bytes).map_err(|_| HealthzReason::StateTooNew)?;
    if file.schema_version != 1 {
        return Err(HealthzReason::StateTooNew);
    }
    if file.state == GateState::Draining {
        return Err(HealthzReason::NotRunning);
    }
    let token = paths::read_private(&dirs.run().join("control.token"), 256)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .ok_or(HealthzReason::NotRunning)?;
    Ok((file, token))
}

/// The trust file and the pin; the reason when either is missing or does not agree.
fn read_trust(dirs: &Dirs) -> Result<(Trust, Pin), HealthzReason> {
    let (trust_file, pin_file) = trust_paths(dirs);
    let trust = trust::load_trust(&trust_file).map_err(reason_of_verify)?;
    let pin = trust::load_pin(&pin_file).map_err(reason_of_verify)?;
    Ok((trust, pin))
}

// --- the hello ---------------------------------------------------------------------------

/// Checks a `hello` answer: signed by the active key the pin names over this
/// nonce, fresh, and naming the daemon `gate.json` names.
fn check_hello(
    trust: &Trust,
    pin: &Pin,
    answer: &[u8],
    nonce: &str,
    file: &GateFile,
    now: u64,
) -> Result<HelloBody, VerifyError> {
    let wrapper = envelope::parse(answer)?;
    if wrapper.payload_type != TYPE_HELLO {
        return Err(VerifyError::WrongType);
    }
    let key = trust
        .active()
        .filter(|key| key.kid == pin.kid && key.kid == wrapper.keyid)
        .filter(|key| key.kid == trust::kid_of(&key.public) && !key.public.is_weak())
        .ok_or(VerifyError::UntrustedKey)?;
    let signature = Signature::from_slice(&wrapper.sig).map_err(|_| VerifyError::BadSignature)?;
    key.public
        .verify_strict(&pae(&wrapper.payload_type, &wrapper.payload), &signature)
        .map_err(|_| VerifyError::BadSignature)?;
    let hello: HelloBody =
        proto::from_slice(&wrapper.payload).map_err(|_| VerifyError::Malformed)?;
    if hello.v != 1 {
        return Err(VerifyError::UnsupportedVersion);
    }
    if hello.iat.abs_diff(now) > MAX_SKEW_SECS {
        return Err(VerifyError::Expired);
    }
    let names_the_daemon = hello.nonce == nonce
        && hello.pid == file.pid
        && hello.control_port == file.control_port
        && file.kid.as_deref() == Some(hello.kid.as_str());
    if names_the_daemon {
        Ok(hello)
    } else {
        Err(VerifyError::BindingMismatch)
    }
}

/// The DSSE pre-authentication encoding of a payload.
fn pae(payload_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

// --- plumbing --------------------------------------------------------------------------

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Runs `work` off the async threads; `None` when it did not finish.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

/// `bytes` random bytes as lower-case hex.
fn random_hex(bytes: usize) -> Option<String> {
    let mut buffer = vec![0_u8; bytes];
    getrandom::fill(&mut buffer).ok()?;
    Some(
        buffer
            .iter()
            .flat_map(|byte| [byte >> 4, byte & 0x0f])
            .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
            .collect(),
    )
}

/// A control answer.
struct Answer {
    status: u16,
    body: Vec<u8>,
}

/// One HTTP/1.1 request to the control listener on loopback. The daemon
/// answers with a content length and the connection closes, so the rest of the
/// stream is the body. `None` when the daemon cannot be reached or answers
/// something that is not HTTP.
async fn call(
    port: u16,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: &[u8],
) -> Option<Answer> {
    let exchange = async {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        let auth = bearer.map_or_else(String::new, |token| {
            format!("Authorization: Bearer {token}\r\n")
        });
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body).await?;
        let mut reply = Vec::new();
        stream.take(LIMIT as u64).read_to_end(&mut reply).await?;
        Ok::<_, std::io::Error>(reply)
    };
    let reply = tokio::time::timeout(CALL, exchange).await.ok()?.ok()?;
    let split = reply.windows(4).position(|window| window == b"\r\n\r\n")?;
    let status = String::from_utf8_lossy(reply.get(..split)?)
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    Some(Answer {
        status,
        body: reply.get(split + 4..)?.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preference_reads_only_console_gate_off() {
        let block = |yaml: &str| format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
        assert!(gate_is_off(&block("console:\n  gate: off")));
        assert!(gate_is_off(&block("console:\n  gate: \"OFF\" # no gate")));
        assert!(!gate_is_off(&block("console:\n  gate: on")));
        assert!(!gate_is_off(&block("console:\n  shortcuts: off")));
        assert!(!gate_is_off(&block("limits:\n  gate: off")));
        assert!(!gate_is_off("# hex\n\ngate: off\n"));
    }

    #[test]
    fn the_preference_survives_blank_lines_comments_and_the_flow_form() {
        let block = |yaml: &str| format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
        assert!(gate_is_off(&block(
            "console:\n  shortcuts: on\n\n  gate: off"
        )));
        assert!(gate_is_off(&block(
            "console:\n  shortcuts: on\n# note\n  gate: off"
        )));
        assert!(gate_is_off(&block("console: {gate: off}")));
        assert!(gate_is_off(&block(
            "console: {shortcuts: on, gate: \"off\"}"
        )));
        assert!(gate_is_off(&block("console:\n  gate: false")));
        assert!(!gate_is_off(&block("console: {gate: on}")));
        assert!(!gate_is_off(&block("limits: {gate: off}")));
    }

    #[test]
    fn a_malformed_preferences_block_leaves_the_gate_on() {
        let block = |yaml: &str| format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
        assert!(!gate_is_off(&block("console:\n\tgate: off")));
        assert!(!gate_is_off(&block("console:\n  gate: off\n  gate: off")));
        assert!(!gate_is_off(&block("console: {gate: off")));
    }

    #[test]
    fn the_backoff_repeats_its_last_step() {
        let steps = [1, 2, 10].map(Duration::from_secs);
        let waits: Vec<u64> = (0..5).map(|n| backoff(&steps, n).as_secs()).collect();
        assert_eq!(waits, [1, 2, 10, 10, 10]);
    }
}
