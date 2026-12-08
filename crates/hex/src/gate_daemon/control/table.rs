//! The sessions that registered with the daemon, held in memory only: who
//! they are, when they last sent a heartbeat and what their last summary said.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::gate::proto::{
    self, DecisionClass, RegisterRequest, SessionState, SessionSummary, StatusSession,
};
use tokio::task::JoinSet;

use super::client::SessionClient;
use crate::gate_daemon::state::{Registry, SessionRef};

/// A registration lapses this long after its last heartbeat.
pub const REGISTRATION_TTL: Duration = Duration::from_secs(150);

/// How many sessions are asked for a summary at once.
const POLL_WIDTH: usize = 8;

/// The source of time for registration expiry; a test moves its own.
pub trait Clock: Send + Sync {
    /// The current instant.
    fn now(&self) -> Instant;
}

/// The operating system's monotonic clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The one `/gate/v1` interface version this daemon relays to.
const SUPPORTED_GATE_API: u32 = 1;

struct Entry {
    client: SessionClient,
    session_id: Option<String>,
    api_gate: u32,
    worktree: String,
    last_seen: Instant,
    // Told apart from a re-registration that replaced the entry while a poll ran.
    generation: u64,
    summary: Option<SessionSummary>,
}

/// What [`SessionTable::admit`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admit {
    /// The session is listed.
    Added,
    /// Another secret holds the `server_id`.
    Conflict,
}

/// The registry of live sessions. An entry that sent no heartbeat for
/// [`REGISTRATION_TTL`] is gone the next time anything reads the table.
pub struct SessionTable {
    clock: Arc<dyn Clock>,
    next_generation: AtomicU64,
    entries: Mutex<BTreeMap<String, Entry>>,
}

impl fmt::Debug for SessionTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionTable").finish_non_exhaustive()
    }
}

impl SessionTable {
    /// An empty table that reads time from `clock`.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            next_generation: AtomicU64::new(0),
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    /// The live entries, with the lapsed ones dropped first.
    fn live(&self) -> MutexGuard<'_, BTreeMap<String, Entry>> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let now = self.clock.now();
        entries
            .retain(|_, entry| now.saturating_duration_since(entry.last_seen) < REGISTRATION_TTL);
        entries
    }

    /// Whether `server_id` is held by a secret other than `secret`, or by an
    /// id that differs from it only in case: both are one origin label.
    pub(super) fn conflicts(&self, server_id: &str, secret: &str) -> bool {
        Self::taken(&self.live(), server_id, secret)
    }

    fn taken(entries: &BTreeMap<String, Entry>, server_id: &str, secret: &str) -> bool {
        entries.iter().any(|(held, entry)| {
            held.eq_ignore_ascii_case(server_id)
                && (held != server_id || !entry.client.holds(secret))
        })
    }

    /// Lists the session that passed its identity challenge as `client`. The
    /// first secret to register a `server_id` keeps it, so this decides again
    /// under the lock what [`SessionTable::conflicts`] saw before the challenge.
    pub(super) fn admit(&self, request: &RegisterRequest, client: SessionClient) -> Admit {
        let mut entries = self.live();
        if Self::taken(&entries, &request.server_id, &request.gate_secret) {
            return Admit::Conflict;
        }
        entries.insert(
            request.server_id.clone(),
            Entry {
                client,
                session_id: request.session_id.clone(),
                api_gate: request.api.gate,
                worktree: request.worktree.clone(),
                last_seen: self.clock.now(),
                generation: self.next_generation.fetch_add(1, Ordering::Relaxed),
                summary: None,
            },
        );
        Admit::Added
    }

    /// Restarts the expiry of `server_id`; false when it is not listed.
    pub(super) fn heartbeat(&self, server_id: &str) -> bool {
        let now = self.clock.now();
        self.live().get_mut(server_id).is_some_and(|entry| {
            entry.last_seen = now;
            true
        })
    }

    /// Drops `server_id`; false when it was not listed.
    pub(super) fn remove(&self, server_id: &str) -> bool {
        self.live().remove(server_id).is_some()
    }

    /// The sessions as `status` lists them, sorted by `server_id`.
    #[must_use]
    pub fn rows(&self) -> Vec<StatusSession> {
        self.live()
            .iter()
            .map(|(server_id, entry)| StatusSession {
                server_id: server_id.clone(),
                session_id: entry.session_id.clone(),
                worktree: entry.worktree.clone(),
                state: state_of(entry),
                open_decisions: entry.summary.as_ref().map_or(0, |summary| summary.total),
            })
            .collect()
    }

    /// The liveness of `server_id`: incompatible when its `api.gate` is not
    /// the one this daemon relays to, else unbound when it registered no
    /// session.
    #[must_use]
    pub fn state_of(&self, server_id: &str) -> Option<SessionState> {
        self.live().get(server_id).map(state_of)
    }

    /// The `session_id` `server_id` registered, if it bound one.
    #[must_use]
    pub fn session_id(&self, server_id: &str) -> Option<String> {
        self.live()
            .get(server_id)
            .and_then(|entry| entry.session_id.clone())
    }

    /// A client for `server_id`, holding the secret it registered.
    #[must_use]
    pub fn client(&self, server_id: &str) -> Option<SessionClient> {
        self.live().get(server_id).map(|entry| entry.client.clone())
    }

    /// The last summary `server_id` answered, if the last poll got a good one.
    #[must_use]
    pub fn summary(&self, server_id: &str) -> Option<SessionSummary> {
        self.live()
            .get(server_id)
            .and_then(|entry| entry.summary.clone())
    }

    /// True when a session's last summary lists an open `one_way` decision:
    /// the trigger for offering a pairing.
    #[must_use]
    pub fn has_open_one_way(&self) -> bool {
        self.live().values().any(|entry| {
            entry.summary.as_ref().is_some_and(|summary| {
                summary
                    .decisions
                    .iter()
                    .any(|decision| decision.class == DecisionClass::OneWay)
            })
        })
    }

    /// Asks every listed session for its summary and keeps what it answers. A
    /// session that fails or answers something unusable has none until its
    /// next good answer, so stale decisions never trigger a pairing.
    pub async fn poll(&self) {
        let targets: Vec<(String, u64, SessionClient)> = self
            .live()
            .iter()
            .map(|(id, entry)| (id.clone(), entry.generation, entry.client.clone()))
            .collect();
        for batch in targets.chunks(POLL_WIDTH) {
            let mut asked = JoinSet::new();
            for (server_id, generation, client) in batch.iter().cloned() {
                asked.spawn(async move {
                    let summary = fetch_summary(&client, &server_id).await;
                    (server_id, generation, summary)
                });
            }
            while let Some(done) = asked.join_next().await {
                match done {
                    Ok((server_id, generation, summary)) => {
                        self.keep(&server_id, generation, summary);
                    }
                    Err(error) => tracing::warn!(%error, "a summary poll task failed"),
                }
            }
        }
    }

    fn keep(&self, server_id: &str, generation: u64, summary: Option<SessionSummary>) {
        if let Some(entry) = self.live().get_mut(server_id)
            && entry.generation == generation
        {
            entry.summary = summary;
        }
    }
}

impl Registry for SessionTable {
    fn session(&self, server_id: &str) -> Option<SessionRef> {
        self.live().get(server_id).map(|entry| SessionRef {
            server_id: server_id.to_owned(),
            port: entry.client.port(),
        })
    }
}

fn state_of(entry: &Entry) -> SessionState {
    if entry.api_gate != SUPPORTED_GATE_API {
        SessionState::Incompatible
    } else if entry.session_id.is_some() {
        SessionState::Live
    } else {
        SessionState::Unbound
    }
}

/// The summary `server_id` answers, or `None` for any answer that is not one
/// well-formed summary naming that same server: an unreachable session simply
/// has no summary.
async fn fetch_summary(client: &SessionClient, server_id: &str) -> Option<SessionSummary> {
    let Ok(answer) = client.get("/summary").await else {
        return None;
    };
    if answer.status != 200 {
        return None;
    }
    let summary: SessionSummary = proto::from_slice(&answer.body).ok()?;
    (summary.server_id == server_id).then_some(summary)
}
