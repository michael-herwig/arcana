//! The session console: one web server per Claude Code session, embedded in
//! the `hex mcp` process. This module holds the shared state and the glue
//! between the pipelines; each pipeline lives in its own directory.
//!
//! Spine interfaces consumed, as they landed (all `pub(crate)`):
//! `state::homes::homes(memory_path) -> Homes`; `state::plans::{plan_status,
//! pipeline_table, plans}`; `plan::graph::args(root, plan) -> Result<Graph,
//! Invalid>` (pipelines, steps, edges, waves, `critical_path`);
//! `brief::scan::scan(root, &Graph)` (step state from trailers and ticked
//! boxes); `fsutil::{atomic_write, atomic_replace, inside}`; `git::{run,
//! toplevel, current_branch}`; `invocation::{COMPILED, prefix}`. Component
//! library: `hex_ui::{manifest, Assets, asset_url, gallery_html, render_gallery}`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use model::{HookEvent, HookInput, HookOutput, IdleRung, Rung};
use tokio_util::sync::CancellationToken;

pub mod activity;
pub mod anchor;
pub mod comments;
pub mod diagram;
pub mod error;
pub mod gate;
pub mod http;
pub mod hub;
pub mod inbox;
pub mod layout;
pub mod model;
pub mod paths;
pub mod proto;
pub mod records;
pub mod render;
mod review;
pub mod routes;
pub mod runfiles;
pub mod schemas;
pub mod server;
pub mod views;
pub mod ws;

#[cfg(test)]
mod ingest_tests;

use hub::Hub;
use proto::{SessionState, Topic};

/// The current time as RFC 3339 UTC, the form every run file stores.
#[must_use]
pub fn now_rfc3339() -> String {
    jiff::Timestamp::now().to_string()
}

/// An idle rung built at start that the client's `initialize` may replace
/// once: the version rules of C-3059 need the client's version, which no one
/// knows before then. Readers see the start value until the bind.
#[derive(Debug)]
pub struct LateRung {
    start: IdleRung,
    bound: OnceLock<IdleRung>,
}

impl LateRung {
    /// A rung that reads as `start` until bound.
    #[must_use]
    pub const fn new(start: IdleRung) -> Self {
        Self {
            start,
            bound: OnceLock::new(),
        }
    }

    /// The bound rung, else the start value.
    #[must_use]
    pub fn get(&self) -> IdleRung {
        self.bound.get().copied().unwrap_or(self.start)
    }

    /// Binds the rung; a second call changes nothing.
    pub fn bind(&self, rung: IdleRung) {
        let _already_bound = self.bound.set(rung);
    }
}

/// How a console server is configured.
#[derive(Debug, Clone)]
pub struct Config {
    /// The port to bind; 0 lets the OS choose.
    pub port: u16,
    /// Every mutation is refused.
    pub read_only: bool,
    /// The idle rung built.
    pub idle_rung: IdleRung,
    /// Seconds an idle waiter blocks before it gives up.
    pub idle_wait_s: u64,
    /// The worktree root the console serves.
    pub worktree: PathBuf,
    /// The git common directory holding the run files.
    pub common_dir: PathBuf,
    /// This server's id: a ULID.
    pub server_id: String,
    /// This run's epoch: a ULID.
    pub epoch: String,
    /// Extra `host:port` values accepted as `Host`, for port forwarding.
    pub allowed_hosts: Vec<String>,
    /// Serve `/gallery` in a release build.
    pub gallery: bool,
    /// Serve tools without an HTTP server.
    pub no_console: bool,
    /// List only these tools.
    pub tools: Option<Vec<String>>,
    /// Write a first-hop URL to this file (mode 0600) for tests.
    pub print_link: Option<PathBuf>,
}

impl Config {
    /// A configuration for the worktree at `worktree`: OS-assigned port,
    /// writable, no idle rung, fresh server id and epoch.
    #[must_use]
    pub fn new(worktree: impl Into<PathBuf>, common_dir: impl Into<PathBuf>) -> Self {
        Self {
            port: 0,
            read_only: false,
            idle_rung: IdleRung::None,
            idle_wait_s: 3_600,
            worktree: worktree.into(),
            common_dir: common_dir.into(),
            server_id: ulid::Ulid::generate().to_string(),
            epoch: ulid::Ulid::generate().to_string(),
            allowed_hosts: Vec::new(),
            gallery: false,
            no_console: false,
            tools: None,
            print_link: None,
        }
    }
}

/// What the server knows of its Claude session; written by activity, read by
/// `/healthz` and the views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSnapshot {
    /// The Claude session id once a hook call named it.
    pub session_id: Option<String>,
    /// True when this server holds the session's adoption lock.
    pub bound: bool,
    /// Working, idle or waiting.
    pub state: SessionState,
    /// RFC 3339 time of the last hook call.
    pub last_hook_seen: Option<String>,
    /// True once a `PostToolBatch` event arrived, so `PostToolUse` no longer hands off.
    pub batch_seen: bool,
}

/// Shared, interior-mutable session information.
#[derive(Debug)]
pub struct SessionInfo {
    data: Mutex<SessionSnapshot>,
    ingest_dropped: AtomicU64,
}

impl Default for SessionInfo {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionInfo {
    /// An unbound session in the idle state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            data: Mutex::new(SessionSnapshot {
                session_id: None,
                bound: false,
                state: SessionState::Idle,
                last_hook_seen: None,
                batch_seen: false,
            }),
            ingest_dropped: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, SessionSnapshot> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A copy of the current values.
    #[must_use]
    pub fn snapshot(&self) -> SessionSnapshot {
        self.lock().clone()
    }

    /// True when this server holds the session's adoption lock.
    #[must_use]
    pub fn is_bound(&self) -> bool {
        self.lock().bound
    }

    /// Records the session id a hook call named and whether this server holds its lock.
    pub fn set_session(&self, session_id: &str, bound: bool) {
        let mut data = self.lock();
        data.session_id = Some(session_id.to_owned());
        data.bound = bound;
    }

    /// Sets the session's state.
    pub fn set_state(&self, state: SessionState) {
        self.lock().state = state;
    }

    /// Records a hook call at `at` (RFC 3339).
    pub fn touch(&self, at: String) {
        self.lock().last_hook_seen = Some(at);
    }

    /// Records that a `PostToolBatch` event arrived.
    pub fn mark_batch_seen(&self) {
        self.lock().batch_seen = true;
    }

    /// Counts a hook call dropped by the rate limit.
    pub fn add_dropped(&self) {
        self.ingest_dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// How many hook calls the rate limit dropped.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.ingest_dropped.load(Ordering::Relaxed)
    }
}

/// Everything a request, a socket or a tool call needs, shared behind an `Arc`.
pub struct ConsoleState {
    /// The configuration.
    pub config: Config,
    /// The event hub and snapshot registry.
    pub hub: Arc<Hub>,
    /// The session information.
    pub session: Arc<SessionInfo>,
    /// Records, watcher and plan state.
    pub records: Arc<records::Records>,
    /// The comment store.
    pub comments: Arc<comments::Store>,
    /// The inbox and push ladder.
    pub inbox: Arc<inbox::Inbox>,
    /// Hook ingest and the activity ring.
    pub activity: Arc<activity::Activity>,
    /// The one token every task of the server ends through. A socket handler
    /// closes with 4010 when it fires, within the 2 s the process allows.
    pub shutdown: CancellationToken,
    idle_rung: LateRung,
    port: OnceLock<u16>,
}

impl ConsoleState {
    /// The state for `config`, with every pipeline's handle built.
    #[must_use]
    pub fn new(config: Config) -> Self {
        let hub = Arc::new(Hub::new());
        let session = Arc::new(SessionInfo::new());
        let comments = Arc::new(comments::Store::new(&config));
        let inbox = Arc::new(inbox::Inbox::new(&config, Arc::clone(&hub)));
        // The plan, activity and session topics register themselves; the record topic is the views'.
        hub.register_snapshot(Topic::Comments, comments.provider());
        inbox.register_snapshot();
        // The page holds the rows it was served; the topic carries changes only.
        let hub_weak = Arc::downgrade(&hub);
        hub.register_snapshot(
            Topic::Records,
            Arc::new(move |_| {
                Ok(hub::ProviderState {
                    rev: hub_weak
                        .upgrade()
                        .and_then(|hub| hub.rev(Topic::Records, "")),
                    state: serde_json::json!({}),
                })
            }),
        );
        let records = Arc::new(records::Records::new(&config, Arc::clone(&hub)));
        let activity = Arc::new(activity::Activity::new(
            &config,
            Arc::clone(&session),
            Arc::clone(&hub),
        ));
        // C-3044 rule 2: the one place activity learns of the plan, through this closure.
        activity.set_placer({
            let records = Arc::clone(&records);
            Arc::new(move |cwd| records.place(cwd))
        });
        Self {
            records,
            comments,
            inbox,
            activity,
            hub,
            session,
            idle_rung: LateRung::new(config.idle_rung),
            config,
            shutdown: CancellationToken::new(),
            port: OnceLock::new(),
        }
    }

    /// Records the port the server bound and tells the pipelines that name it.
    pub fn set_port(&self, port: u16) {
        // The server is listening: load the grammars now, not at the first fence.
        render::warm_up();
        let _already_set = self.port.set(port);
        self.activity.set_port(port);
        self.inbox.set_port(port);
    }

    /// The idle rung in force: the one bound after `initialize`, else the one built at start.
    #[must_use]
    pub fn idle_rung(&self) -> IdleRung {
        self.idle_rung.get()
    }

    /// Binds the idle rung for every reader, once; later calls change nothing.
    pub fn bind_idle_rung(&self, rung: IdleRung) {
        self.idle_rung.bind(rung);
        self.activity.bind_idle_rung(rung);
        self.inbox.bind_idle_rung(rung);
    }

    /// The bound port, else the configured one.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port.get().copied().unwrap_or(self.config.port)
    }

    /// The tokenless base URL of the console.
    #[must_use]
    pub fn base_url(&self) -> String {
        routes::base_url(self.port())
    }
}

/// The rung a hook event lets the inbox hand off at, if any.
fn rung_for(event: HookEvent, batch_seen: bool) -> Option<Rung> {
    match event {
        HookEvent::PostToolBatch => Some(Rung::R1),
        HookEvent::PostToolUse if !batch_seen => Some(Rung::R1),
        HookEvent::UserPromptSubmit => Some(Rung::R2),
        HookEvent::Stop => Some(Rung::R3),
        _ => None,
    }
}

/// Runs one hook call: activity first, then the session's binding in the
/// inbox on the first call, then a hand-off for the rung the event allows,
/// composed into one output. Nothing is handed off in read-only mode, to a
/// subagent, or while this server does not hold its session. The inbox
/// returns frames only; this glue names the event they answer.
#[must_use]
pub fn ingest(state: &ConsoleState, input: HookInput) -> HookOutput {
    let was_bound = state.session.is_bound();
    let event = input.event;
    let main_thread = input.is_main_thread();
    let session_id = input.session_id.clone();
    let agent_id = input.agent_id.clone();
    if event == HookEvent::PostToolBatch {
        state.session.mark_batch_seen();
    }
    let reported = state.activity.ingest(input);
    state
        .records
        .set_active_agents(state.activity.active_agents());
    if !was_bound
        && state.session.is_bound()
        && let Err(error) = state.inbox.bind(&session_id)
    {
        tracing::warn!(%error, "the inbox could not adopt the session");
    }
    if state.config.read_only || !main_thread || !state.session.is_bound() {
        return reported;
    }
    let batch_seen = state.session.snapshot().batch_seen;
    let Some(rung) = rung_for(event, batch_seen) else {
        return reported;
    };
    match state.inbox.hand_off(rung, &agent_id) {
        Some(handed) => reported.merge(handed.retarget(event)),
        None => reported,
    }
}

#[cfg(test)]
mod warm_tests {
    use std::time::Duration;

    use super::{Config, ConsoleState, render};

    /// The server binds, then tells the state its port: that is the start, and
    /// the highlighter's worker must be loading by then.
    #[test]
    fn the_server_start_warms_the_highlighter() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        // Holds only in a process of its own: nextest runs every test in one, `cargo test` does not.
        assert_eq!(
            render::warmed(Duration::ZERO),
            None,
            "nothing started it yet"
        );
        let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
        state.set_port(4000);
        assert_eq!(render::warmed(Duration::from_secs(120)), Some(true));
    }
}
