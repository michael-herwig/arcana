//! `serve`: the daemon in this process. The start order is fixed: directories
//! and configuration, the lock, the audit head, the key, the origin socket,
//! the control socket, the control token, `gate.json`, then serving.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::gate::proto::{
    GateFile, GateState as Lifecycle, KeyState, RotateEntry, TrustRecordKind,
};
use crate::gate::trust;
use crate::paths::{self, Dirs};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::RETRY_AFTER;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval, interval_at, timeout};

use super::keys::{DaemonKeys, Late};
use super::knobs::{API_GATE, Knobs};
use super::signals::{self, Caught};
use super::upkeep::{self, Upkeep};
use super::wire::{self, Modules};
use super::{Error, config, log, prepared, random_hex, run_file};
use crate::gate_daemon::audit::{self, AuditError};
use crate::gate_daemon::control::{self, Control, DrainHook, SessionTable};
use crate::gate_daemon::origin::{self, BindError, Limits};
use crate::gate_daemon::relay::Relay;
use crate::gate_daemon::sign::{Keyring, SignError};
use crate::gate_daemon::state::{AuditLog, Config, HostMode, Pairings, Signer, StaticConfig};

/// The `seq` of the trust file's first record, the genesis.
const GENESIS_SEQ: u64 = 1;

/// Why the daemon drained; [`Reason::slug`] is what the `stop` entry records.
#[derive(Debug, Clone, Copy)]
pub(super) enum Reason {
    Signal(Caught),
    Control,
    Idle,
    Identity,
    PortSquatted,
}

impl Reason {
    fn slug(self) -> &'static str {
        match self {
            Self::Signal(_) => "signal",
            Self::Control => "control",
            Self::Idle => "idle",
            Self::Identity => "identity",
            Self::PortSquatted => "port_squatted",
        }
    }
}

/// Who holds `gate.lock`: the device and inode of the file the daemon locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LockId(Option<(u64, u64)>);

impl LockId {
    #[cfg(unix)]
    fn of(path: &Path) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let meta = fs::symlink_metadata(path)?;
        Ok(Self(Some((meta.dev(), meta.ino()))))
    }

    /// Without inodes the file's existence is all that can be checked.
    #[cfg(not(unix))]
    fn of(path: &Path) -> io::Result<Self> {
        fs::symlink_metadata(path).map(|_| Self(None))
    }
}

/// Everything the first four start phases produce.
struct Prepared {
    dirs: &'static Dirs,
    knobs: Knobs,
    config: StaticConfig,
    lock: File,
    lock_id: LockId,
    log: Arc<audit::Log>,
    late: Arc<Late>,
    keys: Arc<DaemonKeys>,
    modules: Modules,
}

/// Runs the daemon in this process; `detached` is how `start` spawns it.
///
/// A drain started by a signal ends with the signal re-raised, so the
/// process dies by it.
///
/// # Errors
/// [`Error`] when the daemon cannot start or ends abnormally.
pub fn serve(detached: bool) -> Result<(), Error> {
    let knobs = Knobs::from_env();
    // A session leader has no parent to lose; one that already leads its session says no, which is fine.
    #[cfg(unix)]
    if detached {
        let _ = rustix::process::setsid();
    }
    #[cfg(not(unix))]
    let _ = detached;
    let (trigger, requests) = mpsc::channel(8);
    signals::install(trigger.clone())?;
    let prepared = prepare(&knobs).inspect_err(report)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|error| Error::unavailable(format!("cannot start the runtime: {error}")))?;
    let reason = runtime
        .block_on(run(prepared, trigger, requests))
        .inspect_err(report)?;
    drop(runtime);
    if let Reason::Signal(caught) = reason {
        signals::re_raise(caught);
    }
    Ok(())
}

/// Writes a failure to the log with its class, which `start` reads back.
fn report(error: &Error) {
    tracing::error!(class = error.class(), "{error}");
}

/// Phases one to four: directories and configuration, the lock, the audit
/// head, the key.
fn prepare(knobs: &Knobs) -> Result<Prepared, Error> {
    let dirs = prepared()?;
    log::FileLog::open(dirs.state(), knobs.log_bytes)?.install();
    let config = config::load(dirs)?;
    tracing::info!(
        phase = "dirs",
        state = %dirs.state().display(),
        run = %dirs.run().display(),
        port = config.port,
        "state directories and configuration checked"
    );

    let lock_path = run_file(dirs, "gate.lock");
    let lock = paths::open_append(&lock_path).map_err(|error| Error::state(&error))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(Error::Conflict),
        Err(TryLockError::Error(error)) => {
            return Err(Error::unavailable(format!(
                "{}: {error}",
                lock_path.display()
            )));
        }
    }
    let lock_id = LockId::of(&lock_path)
        .map_err(|error| Error::unavailable(format!("{}: {error}", lock_path.display())))?;
    tracing::info!(phase = "lock", "the lock is held");

    // Under the lock these two belong to a dead daemon; a start that finds the lock held reads `gate.json` as the owner's.
    for name in ["gate.json", "control.token"] {
        let path = run_file(dirs, name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(Error::unavailable(format!("{}: {error}", path.display())));
            }
        }
    }

    let late = Arc::new(Late::default());
    let log = audit::Log::open(dirs.state(), late.clone(), audit::Options::default())
        .map_err(|error| audit_error(dirs, &error))?;
    tracing::info!(phase = "audit", "the audit head matches the log");

    // `Keyring::open` writes the genesis at a first start and the audit records it before `start`. A
    // start over a key and a trust file that no `rotate` line covers (a death or a failed append
    // between the two writes) records it too, or the log never names the key.
    let trust_path = dirs.state().join("trust.json");
    let first_start = !trust_path.exists();
    let keyring = Keyring::open(dirs).map_err(|error| sign_error(dirs, error))?;
    tracing::info!(phase = "key", key = ?keyring.key_state(), "the key is loaded");
    let genesis_pending = keyring.kid().is_some() && (first_start || log.is_empty());
    late.set(keyring);
    if genesis_pending {
        let trust = trust::load_trust(&trust_path).map_err(|error| {
            Error::unavailable(format!("the trust file after genesis: {error}"))
        })?;
        // The genesis record is the first of the file: its key and `seq` 1.
        let kid = trust
            .keys
            .first()
            .map(|key| key.kid.clone())
            .ok_or_else(|| Error::unavailable("the trust file names no key"))?;
        let entry = RotateEntry {
            kind: TrustRecordKind::Genesis,
            kid,
            prev: None,
            trust_seq: GENESIS_SEQ,
        };
        let fields =
            serde_json::to_value(&entry).map_err(|error| Error::unavailable(error.to_string()))?;
        log.append("rotate", fields).map_err(|error| {
            Error::unavailable(format!("the genesis entry was not written: {error}"))
        })?;
    }

    // The pairings file is read before any socket is bound: one that cannot be trusted ends the start here.
    let log = Arc::new(log);
    let served: Arc<dyn Config> = Arc::new(config.clone());
    let modules = wire::build(dirs, served, late.clone(), &log)?;
    tracing::info!(paired = modules.pairing.paired(), "the modules are built");
    let keys = Arc::new(DaemonKeys::new(
        dirs,
        late.clone(),
        log.clone(),
        run_file(dirs, "gate.json"),
    ));

    Ok(Prepared {
        dirs,
        knobs: knobs.clone(),
        config,
        lock,
        lock_id,
        log,
        late,
        keys,
        modules,
    })
}

fn audit_error(dirs: &Dirs, error: &AuditError) -> Error {
    let path = match error {
        AuditError::Paths(paths) => return Error::state(paths),
        AuditError::Io { path, .. } | AuditError::Unusable { path, .. } => path.clone(),
        AuditError::Rewind(_) => dirs.state().join("audit.jsonl"),
    };
    Error::State {
        path,
        reason: error.reason(),
        message: error.to_string(),
    }
}

fn sign_error(dirs: &Dirs, error: SignError) -> Error {
    match error {
        SignError::Paths(paths) => Error::state(&paths),
        other => Error::State {
            path: dirs.state().to_owned(),
            reason: "state_unusable",
            message: other.to_string(),
        },
    }
}

fn bind_error(error: BindError) -> Error {
    match error {
        BindError::PortInUse { port } => Error::PortInUse(port),
        BindError::PortExcluded { port } => Error::PortExcluded(port),
        BindError::Io(error) => {
            Error::unavailable(format!("cannot bind the origin listener: {error}"))
        }
    }
}

/// Runs `work` on the blocking pool: the daemon's file writes sync to disk.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Error::unavailable(format!("a blocking task failed: {error}")))?
}

/// What the control routes and the draining layer share.
struct Shared {
    draining: AtomicBool,
}

/// Once a drain has begun every request is told to come back.
async fn refuse_while_draining(
    State(shared): State<Arc<Shared>>,
    request: Request,
    next: Next,
) -> Response {
    if shared.draining.load(Ordering::SeqCst) {
        let body = json!({"error": {
            "class": "unavailable",
            "retryable": true,
            "retry_after_seconds": 2,
            "message": "the gate is draining",
        }});
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [(RETRY_AFTER, "2")],
            axum::Json(body),
        )
            .into_response();
    }
    next.run(request).await
}

fn origin_name(config: &StaticConfig) -> String {
    let host = match config.host_mode {
        HostMode::Auto => "hex-gate.localhost",
        HostMode::Localhost => "localhost",
    };
    format!("{host}:{}", config.port)
}

fn gate_file(
    prepared: &Prepared,
    origin: &str,
    control_port: u16,
    state: Lifecycle,
    started: &str,
) -> GateFile {
    let kid = prepared.late.kid();
    GateFile {
        schema_version: 1,
        pid: std::process::id(),
        version: prepared.knobs.version.clone(),
        protocol: prepared.knobs.protocol,
        api_gate: API_GATE,
        origin: format!("http://{origin}"),
        control_port,
        state,
        paired: prepared.modules.pairing.paired(),
        key: key_of(kid.as_ref()),
        kid,
        started: started.to_owned(),
    }
}

/// The `key` field `gate.json` carries for the kid the daemon serves.
pub(super) fn key_of(kid: Option<&String>) -> KeyState {
    if kid.is_some() {
        KeyState::Ok
    } else {
        KeyState::Missing
    }
}

pub(super) fn write_gate_file(path: &Path, file: &GateFile) -> Result<(), Error> {
    let bytes = serde_json::to_vec(file)
        .map_err(|error| Error::unavailable(format!("gate.json does not serialise: {error}")))?;
    paths::write_private(path, &bytes).map_err(|error| Error::state(&error))
}

/// The sockets and files of phases five to eight.
struct Up {
    listeners: origin::Listeners,
    control_listener: tokio::net::TcpListener,
    control_port: u16,
    token: String,
    token_path: PathBuf,
    gate_path: PathBuf,
    running: GateFile,
    origin: String,
}

/// Phases five to eight: the origin socket, the control socket, the control
/// token and `gate.json`.
async fn bring_up(prepared: &Prepared) -> Result<Up, Error> {
    let origin = origin_name(&prepared.config);
    let dirs = prepared.dirs;

    let listeners = origin::bind(prepared.config.port)
        .await
        .map_err(bind_error)?;
    tracing::info!(phase = "origin", host = %origin, "the origin is bound");

    let control_listener = control::bind().await.map_err(|error| {
        Error::unavailable(format!("cannot bind the control listener: {error}"))
    })?;
    let control_port = control_listener
        .local_addr()
        .map_err(|error| Error::unavailable(format!("the control listener has no port: {error}")))?
        .port();
    tracing::info!(
        phase = "control",
        port = control_port,
        "the control listener is bound"
    );

    // 256 bits, new at every start.
    let token = random_hex(32)?;
    let token_path = run_file(dirs, "control.token");
    let gate_path = run_file(dirs, "gate.json");
    let started = crate::console::now_rfc3339();
    let running = gate_file(
        prepared,
        &origin,
        control_port,
        Lifecycle::Running,
        &started,
    );
    {
        let (token, token_path) = (token.clone(), token_path.clone());
        blocking(move || {
            paths::write_private(&token_path, token.as_bytes())
                .map_err(|error| Error::state(&error))
        })
        .await?;
    }
    tracing::info!(phase = "token", "the control token is written");
    {
        let (path, file) = (gate_path.clone(), running.clone());
        blocking(move || write_gate_file(&path, &file)).await?;
    }
    tracing::info!(phase = "gate", pid = running.pid, "gate.json is written");
    Ok(Up {
        listeners,
        control_listener,
        control_port,
        token,
        token_path,
        gate_path,
        running,
        origin,
    })
}

/// The control routes over the daemon's modules; `drain` closes the relayed
/// sockets and asks the daemon to drain.
fn control_for(
    prepared: &Prepared,
    token: &str,
    control_port: u16,
    trigger: mpsc::Sender<Reason>,
) -> Control {
    let modules = &prepared.modules;
    let relay = modules.relay.clone();
    let hook: DrainHook = Arc::new(move || {
        relay.drain();
        // A full channel means a drain is already on its way.
        let _ = trigger.try_send(Reason::Control);
    });
    Control::new(
        modules.state.clone(),
        modules.sessions.clone(),
        token,
        control_port,
    )
    .with_pairing(modules.pairing.clone())
    .with_keys(prepared.keys.clone())
    .with_drain(hook)
}

/// The state's handles, the `start` entry and the listeners, the probe and the
/// watchdog: everything after `gate.json`.
async fn serve_up(
    prepared: &Prepared,
    up: Up,
    trigger: mpsc::Sender<Reason>,
) -> Result<Serving, Error> {
    let Up {
        listeners,
        control_listener,
        control_port,
        token,
        token_path,
        gate_path,
        running,
        origin,
    } = up;
    let addrs = listeners.addrs();
    let dirs = prepared.dirs;
    let modules = &prepared.modules;
    let audit_start = json!({"version": prepared.knobs.version, "kid": running.kid});
    {
        let log = prepared.log.clone();
        blocking(move || {
            log.append("start", audit_start).map(drop).map_err(|error| {
                Error::unavailable(format!("the start entry was not written: {error}"))
            })
        })
        .await?;
    }

    let shared = Arc::new(Shared {
        draining: AtomicBool::new(false),
    });
    let control = control_for(prepared, &token, control_port, trigger.clone());
    let layer = middleware::from_fn_with_state(shared.clone(), refuse_while_draining);
    let origin_app = modules.origin_app().layer(layer.clone());
    let control_app = control.router().layer(layer);

    let limits = Limits::default();
    let (stop_tx, stop_rx) = watch::channel(false);
    let mut servers: JoinSet<io::Result<()>> = JoinSet::new();
    let mut origin_stop = stop_rx.clone();
    servers.spawn(origin::serve(listeners, origin_app, limits, async move {
        // A closed channel means the daemon is gone, which is stopping too.
        let _ = origin_stop.wait_for(|stopped| *stopped).await;
    }));
    let mut control_stop = stop_rx;
    servers.spawn(async move {
        axum::serve(control_listener, control_app)
            .with_graceful_shutdown(async move {
                let _ = control_stop.wait_for(|stopped| *stopped).await;
            })
            .await
    });

    let mut watchers: JoinSet<()> = JoinSet::new();
    signals::watch(&mut watchers, trigger.clone());
    watchers.spawn(probe_loop(
        addrs,
        origin.clone(),
        prepared.knobs.probe,
        trigger.clone(),
    ));
    watchers.spawn(upkeep::run(Upkeep {
        every: prepared.knobs.poll,
        sessions: modules.sessions.clone(),
        overview: modules.overview.clone(),
        pairing: modules.pairing.clone(),
        late: prepared.late.clone(),
        gate_path: gate_path.clone(),
        file: running.clone(),
    }));
    watchers.spawn(watch_identity(Watch {
        idle: prepared.knobs.idle,
        tick: prepared.knobs.tick,
        identity: Identity {
            lock_path: run_file(dirs, "gate.lock"),
            lock_id: prepared.lock_id,
            token_path: token_path.clone(),
            token: token.clone(),
        },
        sessions: modules.sessions.clone(),
        trigger,
    }));
    tracing::info!(phase = "serving", origin = %origin, "the daemon serves");

    Ok(Serving {
        shared,
        relay: modules.relay.clone(),
        stop: stop_tx,
        servers,
        watchers,
        running,
        gate_path,
        token_path,
        // The control listener has no abort of its own, so this is the whole drain's bound.
        grace: limits.drain_abort,
    })
}

/// Everything a drain has to stop or clean up.
struct Serving {
    shared: Arc<Shared>,
    relay: Arc<Relay>,
    stop: watch::Sender<bool>,
    servers: JoinSet<io::Result<()>>,
    watchers: JoinSet<()>,
    running: GateFile,
    gate_path: PathBuf,
    token_path: PathBuf,
    grace: Duration,
}

/// The drain: new requests are refused, the listeners stop and finish what
/// they hold, then the stop entry, the audit head and the removal of
/// `gate.json` and the token.
async fn drain(prepared: &Prepared, serving: Serving, reason: Reason) -> Result<(), Error> {
    let Serving {
        shared,
        relay,
        stop,
        mut servers,
        mut watchers,
        running,
        gate_path,
        token_path,
        grace,
    } = serving;
    shared.draining.store(true, Ordering::SeqCst);
    // Every drain reason closes the relayed sockets with 4102 here, not only a control drain.
    relay.drain();
    watchers.abort_all();
    let marked = {
        let path = gate_path.clone();
        // The start-up snapshot may name a key a reset has replaced since.
        let kid = prepared.late.kid();
        let draining = GateFile {
            state: Lifecycle::Draining,
            paired: prepared.modules.pairing.paired(),
            key: key_of(kid.as_ref()),
            kid,
            ..running
        };
        blocking(move || write_gate_file(&path, &draining)).await
    };
    if let Err(error) = &marked {
        tracing::warn!("gate.json was not marked draining: {error}");
    }
    stop.send_replace(true);
    let finished = timeout(grace, async {
        while let Some(done) = servers.join_next().await {
            if let Ok(Err(error)) = done {
                tracing::warn!(%error, "a listener ended with an error");
            }
        }
    })
    .await;
    if finished.is_err() {
        tracing::warn!("what was still connected was aborted");
        servers.abort_all();
        while servers.join_next().await.is_some() {}
    }
    settle(prepared, reason, &gate_path, &token_path).await
}

/// Phases five to nine, then serving until something asks for a drain, then the drain.
async fn run(
    prepared: Prepared,
    trigger: mpsc::Sender<Reason>,
    mut requests: mpsc::Receiver<Reason>,
) -> Result<Reason, Error> {
    let up = bring_up(&prepared).await?;
    let serving = serve_up(&prepared, up, trigger).await?;
    // The senders live in the tasks `serve_up` started and in `Shared`, so the channel stays open.
    let reason = requests.recv().await.unwrap_or(Reason::Control);
    tracing::info!(
        phase = "draining",
        reason = reason.slug(),
        "the daemon drains"
    );
    drain(&prepared, serving, reason).await?;
    tracing::info!(
        phase = "stopped",
        reason = reason.slug(),
        "the daemon stopped"
    );
    drop(prepared.lock);
    Ok(reason)
}

/// The last writes of a drain: the `stop` entry, the audit head, and the
/// removal of the two files only a running daemon owns.
async fn settle(
    prepared: &Prepared,
    reason: Reason,
    gate_path: &Path,
    token_path: &Path,
) -> Result<(), Error> {
    let log = prepared.log.clone();
    let entry = json!({
        "version": prepared.knobs.version,
        "kid": prepared.late.kid(),
        "reason": reason.slug(),
    });
    let files: [PathBuf; 2] = [gate_path.to_owned(), token_path.to_owned()];
    blocking(move || {
        let appended = log.append("stop", entry).map(drop).map_err(|error| {
            Error::unavailable(format!("the stop entry was not written: {error}"))
        });
        let head = log
            .drain()
            .map_err(|error| Error::unavailable(format!("audit.head was not written: {error}")));
        for file in &files {
            match fs::remove_file(file) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    tracing::warn!(path = %file.display(), %error, "a file was not removed");
                }
            }
        }
        appended.and(head)
    })
    .await
}

/// Asks the daemon's own port, by each family, who answers: at once, then on
/// every interval. A wrong answer is a squatter and starts a drain.
async fn probe_loop(
    addrs: Vec<std::net::SocketAddr>,
    host: String,
    every: Duration,
    trigger: mpsc::Sender<Reason>,
) {
    let mut ticks = interval(every);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let verdict = origin::self_probe(&addrs, &host).await;
        if let Some(why) = verdict.drain_reason() {
            tracing::error!(%why, ?verdict, "another program answers on the origin port");
            // A closed channel means a drain is already on its way.
            let _ = trigger.send(Reason::PortSquatted).await;
            return;
        }
        match verdict {
            origin::ProbeVerdict::Ours => {
                // Debug builds log every probe, so a test sees the loop run.
                if cfg!(debug_assertions) {
                    tracing::info!("self-probe=ours");
                }
            }
            other => tracing::warn!(?other, "the self-probe got no answer"),
        }
    }
}

/// The lock file and the control token this daemon made.
#[derive(Clone)]
struct Identity {
    lock_path: PathBuf,
    lock_id: LockId,
    token_path: PathBuf,
    token: String,
}

impl Identity {
    /// True while both are still the ones this daemon made. A removed
    /// runtime directory fails both.
    fn holds(&self) -> bool {
        LockId::of(&self.lock_path).is_ok_and(|now| now == self.lock_id)
            && fs::read_to_string(&self.token_path).is_ok_and(|text| text == self.token)
    }
}

/// What the watchdog needs: the identity it checks, the idle clock and the
/// session table whose rows it counts.
struct Watch {
    idle: Duration,
    tick: Duration,
    identity: Identity,
    sessions: Arc<SessionTable>,
    trigger: mpsc::Sender<Reason>,
}

/// The tick that checks the lock identity and the token, and the idle clock.
async fn watch_identity(watch: Watch) {
    let mut identity = interval_at(Instant::now() + watch.tick, watch.tick);
    identity.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let step = (watch.idle / 4).clamp(Duration::from_millis(10), Duration::from_secs(1));
    let mut idle = interval(step);
    idle.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut empty_since: Option<Instant> = None;
    let reason = loop {
        tokio::select! {
            _ = identity.tick() => {
                let identity = watch.identity.clone();
                // A task that failed to run counts as a lost identity.
                let held = tokio::task::spawn_blocking(move || identity.holds())
                    .await
                    .unwrap_or(false);
                if !held {
                    break Reason::Identity;
                }
            }
            _ = idle.tick() => {
                if !watch.sessions.rows().is_empty() {
                    empty_since = None;
                } else if empty_since.get_or_insert_with(Instant::now).elapsed() >= watch.idle {
                    break Reason::Idle;
                }
            }
        }
    };
    // A closed channel means a drain is already on its way.
    let _ = watch.trigger.send(reason).await;
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use tower::ServiceExt as _;

    use super::*;

    fn shared(draining: bool) -> Arc<Shared> {
        Arc::new(Shared {
            draining: AtomicBool::new(draining),
        })
    }

    async fn status_of(shared: &Arc<Shared>) -> (StatusCode, Option<String>) {
        let app = Router::new()
            .route("/", axum::routing::get(|| async { "up" }))
            .layer(middleware::from_fn_with_state(
                shared.clone(),
                refuse_while_draining,
            ));
        let request = Request::builder()
            .uri("/")
            .body(Body::empty())
            .unwrap_or_default();
        let Ok(response) = app.oneshot(request).await;
        let retry = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        (response.status(), retry)
    }

    #[tokio::test]
    async fn a_draining_daemon_answers_503_with_a_retry_hint() {
        assert_eq!(status_of(&shared(false)).await, (StatusCode::OK, None));
        assert_eq!(
            status_of(&shared(true)).await,
            (StatusCode::SERVICE_UNAVAILABLE, Some("2".to_owned()))
        );
    }
}
