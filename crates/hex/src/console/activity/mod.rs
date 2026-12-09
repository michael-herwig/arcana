//! Activity: hook ingest, session binding, step attribution and the in-memory
//! ring of tool events. It writes the session information and publishes to the
//! hub; it never hands input off, which `console::ingest` composes.

mod attribution;
mod limit;
pub(crate) mod lock;
mod redact;
pub(crate) mod witness;

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};

use self::attribution::Attribution;
use self::limit::Bucket;
use super::http::Credentials;
use super::hub::{Hub, ProviderState};
use super::model::{
    ActiveAgents, HOOK_INPUT_VERSION, HookEvent, HookInput, HookOutput, IdleRung, InboxItem,
    InboxState,
};
use super::proto::{
    ActivityEvent, AgentEvent, AgentPhase, ServerEvent, SessionEvent, SessionState, ToolPhase,
    Topic,
};
use super::{Config, LateRung, SessionInfo, SessionSnapshot, now_rfc3339, paths, routes, runfiles};

/// Item ids `SessionStart` lists as already handled.
const HANDLED_IDS: usize = 50;
/// How far back an acknowledgement counts as recent.
const HANDLED_WINDOW_HOURS: i64 = 24;

/// How long the first-hop link in the `SessionStart` message stays valid: it is read, not clicked at once.
const SESSION_LINK_TTL: Duration = Duration::from_secs(300);

/// Events the ring keeps; the oldest go first.
const RING_EVENTS: usize = 2_000;

type Ring = Arc<Mutex<VecDeque<ActivityEvent>>>;

/// Maps a tool event's `cwd` to the pipeline whose worktree holds it and that
/// pipeline's first step not done: the plan-state seam of C-3044 rule 2.
pub type Placer = Arc<dyn Fn(&Path) -> Option<(String, Option<String>)> + Send + Sync>;

/// What one ingest call changes, behind the call-serialising lock.
struct Gate {
    bucket: Bucket,
    attribution: Attribution,
    /// `(event, tool_use_id)` of admitted tool events, oldest first, at most [`RING_EVENTS`].
    seen: VecDeque<(HookEvent, String)>,
}

impl Gate {
    /// True when `input` repeats an admitted tool event; otherwise admits it.
    /// The key is the payload's own id: idempotency, not a defence.
    fn repeats(&mut self, input: &HookInput) -> bool {
        if input.tool_use_id.is_empty() {
            return false;
        }
        let key = (input.event, input.tool_use_id.clone());
        if self.seen.contains(&key) {
            return true;
        }
        if self.seen.len() == RING_EVENTS {
            self.seen.pop_front();
        }
        self.seen.push_back(key);
        false
    }
}

/// Hook ingest and the activity ring of one session server.
pub struct Activity {
    session: Arc<SessionInfo>,
    hub: Arc<Hub>,
    common_dir: PathBuf,
    server_id: String,
    /// The rung built, until the client's `initialize` binds the final one.
    idle_rung: Arc<LateRung>,
    port: AtomicU16,
    /// Serialises calls, so two first calls cannot both bind the session.
    gate: Mutex<Gate>,
    ring: Ring,
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
    placer: OnceLock<Placer>,
    /// Mints the first-hop token of the `SessionStart` message; unset, the message names the plain URL.
    credentials: OnceLock<Arc<Credentials>>,
}

impl std::fmt::Debug for Activity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Activity")
            .field("server_id", &self.server_id)
            .finish_non_exhaustive()
    }
}

impl Activity {
    /// Activity for the configured server, writing `session` and publishing to `hub`.
    #[must_use]
    pub fn new(config: &Config, session: Arc<SessionInfo>, hub: Arc<Hub>) -> Self {
        Self::with_clock(config, session, hub, Arc::new(Instant::now))
    }

    /// [`Activity::new`] reading the time from `now`, so a test can pace the
    /// rate limit without waiting. Registers the snapshot providers of the
    /// `activity` and `session` topics on `hub`.
    #[must_use]
    pub fn with_clock(
        config: &Config,
        session: Arc<SessionInfo>,
        hub: Arc<Hub>,
        now: Arc<dyn Fn() -> Instant + Send + Sync>,
    ) -> Self {
        let ring: Ring = Arc::default();
        let idle_rung = Arc::new(LateRung::new(config.idle_rung));
        register_snapshots(&hub, &ring, &session, &idle_rung);
        Self {
            session,
            hub,
            common_dir: config.common_dir.clone(),
            server_id: config.server_id.clone(),
            idle_rung,
            port: AtomicU16::new(config.port),
            gate: Mutex::new(Gate {
                bucket: Bucket::new(now()),
                attribution: Attribution::default(),
                seen: VecDeque::new(),
            }),
            ring,
            now,
            placer: OnceLock::new(),
            credentials: OnceLock::new(),
        }
    }

    /// Installs the credentials `SessionStart` mints its first-hop link from, once.
    pub fn set_credentials(&self, credentials: Arc<Credentials>) {
        let _already_set = self.credentials.set(credentials);
    }

    /// Sets the port the `SessionStart` line names, once the server bound it.
    pub fn set_port(&self, port: u16) {
        self.port.store(port, Ordering::Relaxed);
    }

    /// Takes one hook call: binds the session on the first call, updates its
    /// state, attributes the event to a step and records it. The output holds
    /// only what activity itself returns; a failure answers with nothing.
    /// A call of another input version, without a usable session id or from
    /// another session than the bound one answers nothing and changes nothing,
    /// and so does a call over 50 per second, which is counted.
    #[must_use]
    pub fn ingest(&self, input: HookInput) -> HookOutput {
        let mut serial = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        let gate = &mut *serial;
        if input.v != HOOK_INPUT_VERSION || !paths::is_safe_component(&input.session_id) {
            return HookOutput::empty();
        }
        let before = self.session.snapshot();
        match &before.session_id {
            Some(bound_to) if *bound_to != input.session_id => return HookOutput::empty(),
            Some(_) => {}
            None => self.bind(&input.session_id),
        }
        if !gate.bucket.take((self.now)()) {
            self.session.add_dropped();
            return HookOutput::empty();
        }
        // The tool ingest discards prompt and answer text, so a repeat only adds the hook route's.
        if gate.repeats(&input) {
            if self.session.is_bound() {
                self.keep_witness(&input);
            }
            return HookOutput::empty();
        }
        self.session.touch(now_rfc3339());
        if let Some(state) = state_for(&input) {
            self.session.set_state(state);
        }
        if self.session.is_bound() {
            self.keep_witness(&input);
        }
        let after = self.session.snapshot();
        if after.state != before.state || after.bound != before.bound {
            self.publish_session(&after);
        }
        let output = match input.event {
            HookEvent::SessionStart => self.session_start(&input.session_id),
            _ => HookOutput::empty(),
        };
        self.attribute(&mut gate.attribution, input);
        output
    }

    /// The newest `limit` events of the ring, oldest first.
    #[must_use]
    pub fn ring(&self, limit: usize) -> Vec<ActivityEvent> {
        newest(&self.ring, limit)
    }

    /// The session information as activity last wrote it.
    #[must_use]
    pub fn session(&self) -> SessionSnapshot {
        self.session.snapshot()
    }

    /// Records a tool event, or starts and stops an agent, with the step it works on.
    fn attribute(&self, attribution: &mut Attribution, input: HookInput) {
        let is_agent_call = input.tool_name == "Agent";
        match input.event {
            HookEvent::PreToolUse => {
                if is_agent_call {
                    attribution.agent_call(&input.tool_use_id, &input.subagent_type, &input.prompt);
                }
                self.record_tool(attribution, input, ToolPhase::Started);
            }
            HookEvent::PostToolUse => {
                if is_agent_call && !input.agent_result.is_empty() {
                    attribution.correct(&input.tool_use_id, &input.agent_result);
                }
                self.record_tool(attribution, input, ToolPhase::Finished);
            }
            HookEvent::PostToolUseFailure => {
                self.record_tool(attribution, input, ToolPhase::Failed);
            }
            HookEvent::SubagentStart => {
                if !input.agent_id.is_empty()
                    && self.start_agent(attribution, &input.agent_id, &input.agent_type, &input.cwd)
                {
                    self.publish_agent(
                        attribution,
                        input.agent_id,
                        input.agent_type,
                        &input.cwd,
                        AgentPhase::Started,
                    );
                }
            }
            HookEvent::SubagentStop if !input.agent_id.is_empty() => {
                let step = attribution.step_of(&input.agent_id);
                attribution.stop(&input.agent_id);
                self.publish_agent_step(
                    input.agent_id,
                    input.agent_type,
                    step,
                    &input.cwd,
                    AgentPhase::Stopped,
                );
            }
            _ => {}
        }
    }

    /// Stores one tool event in the ring and publishes it. An agent's first
    /// event starts it when no `SubagentStart` came.
    fn record_tool(&self, attribution: &mut Attribution, input: HookInput, phase: ToolPhase) {
        if input.tool_use_id.is_empty() {
            return;
        }
        let agent_id = Some(input.agent_id).filter(|id| !id.is_empty());
        let step = agent_id.as_deref().and_then(|id| {
            if self.start_agent(attribution, id, &input.agent_type, &input.cwd) {
                self.publish_agent(
                    attribution,
                    id.to_owned(),
                    input.agent_type.clone(),
                    &input.cwd,
                    AgentPhase::Started,
                );
            }
            let running = (phase == ToolPhase::Started).then_some(input.tool_name.as_str());
            attribution.tool(id, &input.tool_use_id, running);
            attribution.step_of(id)
        });
        let step = step.or_else(|| self.place(&input.cwd).and_then(|(_, step)| step));
        let event = ActivityEvent {
            tool_use_id: input.tool_use_id,
            agent_id,
            step,
            tool_name: input.tool_name,
            phase,
            summary: redact::summary(&input.path, &input.command),
            at: Some(
                jiff::Timestamp::now()
                    .strftime("%Y-%m-%dT%H:%M:%SZ")
                    .to_string(),
            ),
        };
        {
            let mut ring = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
            if ring.len() == RING_EVENTS {
                ring.pop_front();
            }
            ring.push_back(event.clone());
        }
        self.hub
            .publish(Topic::Activity, "", ServerEvent::Activity(event));
    }

    /// Marks `agent_id` live with the step its `cwd` places it on; true when it was not live.
    fn start_agent(
        &self,
        attribution: &mut Attribution,
        agent_id: &str,
        agent_type: &str,
        cwd: &str,
    ) -> bool {
        let started = attribution.start(agent_id, agent_type);
        if started {
            attribution.place(agent_id, self.place(cwd).and_then(|(_, step)| step));
        }
        started
    }

    /// The agents working on a step now, with the tool each runs.
    #[must_use]
    pub fn active_agents(&self) -> ActiveAgents {
        self.gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .attribution
            .active()
    }

    fn publish_agent(
        &self,
        attribution: &Attribution,
        agent_id: String,
        agent_type: String,
        cwd: &str,
        phase: AgentPhase,
    ) {
        let step = attribution.step_of(&agent_id);
        self.publish_agent_step(agent_id, agent_type, step, cwd, phase);
    }

    /// Publishes an agent event; an agent without a step from its prompt
    /// takes the pipeline and step its `cwd` places it on (C-3044 rule 2).
    fn publish_agent_step(
        &self,
        agent_id: String,
        agent_type: String,
        step: Option<String>,
        cwd: &str,
        phase: AgentPhase,
    ) {
        let placed = self.place(cwd);
        let step = step.or_else(|| placed.as_ref().and_then(|(_, step)| step.clone()));
        let pipeline = placed.map(|(pipeline, _)| pipeline);
        self.hub.publish(
            Topic::Activity,
            "",
            ServerEvent::Agent(AgentEvent {
                agent_id,
                agent_type,
                step,
                pipeline,
                phase,
            }),
        );
    }

    /// The pipeline and first open step whose worktree holds `cwd`, by the
    /// placer the glue installed; `None` without one.
    fn place(&self, cwd: &str) -> Option<(String, Option<String>)> {
        if cwd.is_empty() {
            return None;
        }
        (self.placer.get()?)(Path::new(cwd))
    }

    /// Binds the idle rung once the client's version is known; a second call changes nothing.
    pub fn bind_idle_rung(&self, rung: IdleRung) {
        self.idle_rung.bind(rung);
    }

    /// Installs the plan-state seam of C-3044 rule 2, once.
    pub fn set_placer(&self, placer: Placer) {
        let _already_set = self.placer.set(placer);
    }

    /// Names the session and tries to take its lock; a failure runs unbound.
    fn bind(&self, session_id: &str) {
        let bound =
            lock::take(&self.common_dir, session_id, &self.server_id).unwrap_or_else(|error| {
                tracing::warn!(%error, "the session lock could not be taken; running unbound");
                false
            });
        self.session.set_session(session_id, bound);
        if bound {
            if let Err(error) = lock::record_session(&self.common_dir, &self.server_id, session_id)
            {
                tracing::warn!(%error, "the registration did not learn the session id");
            }
            witness::prune(&self.common_dir);
        }
    }

    /// Writes the prompt and the question tool's answer to the witness; they go nowhere else.
    fn keep_witness(&self, input: &HookInput) {
        let parts = [
            (
                "prompt",
                input.event == HookEvent::UserPromptSubmit
                    && !witness::is_machine_turn(&input.prompt),
                &input.prompt_id,
                &input.prompt,
            ),
            ("answer", true, &input.tool_use_id, &input.answer),
        ];
        for (kind, applies, id, text) in parts {
            if applies
                && !text.is_empty()
                && let Err(error) =
                    witness::write(&self.common_dir, &input.session_id, kind, id, text)
            {
                tracing::warn!(%error, kind, "a witness file was not written");
            }
        }
    }

    fn publish_session(&self, snapshot: &SessionSnapshot) {
        self.hub.publish(
            Topic::Session,
            "",
            ServerEvent::Session(SessionEvent {
                state: snapshot.state,
                idle_rung: self.idle_rung.get(),
                bound: snapshot.bound,
                last_hook_seen: snapshot.last_hook_seen.clone(),
            }),
        );
    }

    /// The base URL line and the items acknowledged in the last day.
    fn session_start(&self, session_id: &str) -> HookOutput {
        let base = routes::base_url(self.port.load(Ordering::Relaxed));
        let mut text = format!("hex console for this session: {base}/");
        // The token goes to the user's `systemMessage` only, never into `text`, which the model reads.
        let shown = self.credentials.get().map_or_else(
            || format!("hex console: {base}/"),
            |credentials| {
                let token = credentials.mint_first_hop_for(SESSION_LINK_TTL);
                format!("hex console: {base}/auth?t={token}&next=/")
            },
        );
        let handled = self.recently_acknowledged(session_id);
        if !handled.is_empty() {
            text.push_str("\nAlready handled console input: ");
            text.push_str(&handled.join(", "));
        }
        text.push_str(
            "\nCall hex_console_wait now (timeout_s 86400) and again after each result it returns.",
        );
        HookOutput::additional_context(HookEvent::SessionStart, text).with_system_message(shown)
    }

    /// Ids of the session's items acknowledged within the window, newest
    /// first, at most [`HANDLED_IDS`].
    fn recently_acknowledged(&self, session_id: &str) -> Vec<String> {
        let Ok(dir) = paths::inbox_dir(&self.common_dir, session_id) else {
            return Vec::new();
        };
        let Some(cutoff) = Timestamp::now()
            .checked_sub(SignedDuration::from_hours(HANDLED_WINDOW_HOURS))
            .ok()
        else {
            return Vec::new();
        };
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut found: Vec<(Timestamp, String)> = entries
            .flatten()
            .filter_map(|entry| runfiles::read_versioned::<InboxItem>(&entry.path(), 1).ok())
            .filter(|item| item.state == InboxState::Acknowledged)
            .filter_map(|item| {
                let at = item.acknowledged_at?.parse::<Timestamp>().ok()?;
                (at >= cutoff).then_some((at, item.id))
            })
            .collect();
        found.sort_by(|a, b| b.cmp(a));
        found
            .into_iter()
            .take(HANDLED_IDS)
            .map(|(_, id)| id)
            .collect()
    }
}

/// The newest `limit` events of `ring`, oldest first.
fn newest(ring: &Ring, limit: usize) -> Vec<ActivityEvent> {
    let ring = ring.lock().unwrap_or_else(PoisonError::into_inner);
    ring.iter()
        .skip(ring.len().saturating_sub(limit))
        .cloned()
        .collect()
}

/// Gives `hub` the full state of the `activity` and `session` topics.
fn register_snapshots(
    hub: &Arc<Hub>,
    ring: &Ring,
    session: &Arc<SessionInfo>,
    idle_rung: &Arc<LateRung>,
) {
    // Weak: the hub holds the providers, so a strong handle would be a cycle.
    let (events, owner) = (Arc::clone(ring), Arc::downgrade(hub));
    hub.register_snapshot(
        Topic::Activity,
        Arc::new(move |_| {
            Ok(ProviderState {
                rev: owner.upgrade().and_then(|hub| hub.rev(Topic::Activity, "")),
                state: serde_json::json!({ "events": newest(&events, RING_EVENTS) }),
            })
        }),
    );
    let (session, owner, idle_rung) = (
        Arc::clone(session),
        Arc::downgrade(hub),
        Arc::clone(idle_rung),
    );
    hub.register_snapshot(
        Topic::Session,
        Arc::new(move |_| {
            let snapshot = session.snapshot();
            Ok(ProviderState {
                rev: owner.upgrade().and_then(|hub| hub.rev(Topic::Session, "")),
                state: serde_json::to_value(SessionEvent {
                    state: snapshot.state,
                    idle_rung: idle_rung.get(),
                    bound: snapshot.bound,
                    last_hook_seen: snapshot.last_hook_seen,
                })?,
            })
        }),
    );
}

/// The session state a call implies, when it implies one.
fn state_for(input: &HookInput) -> Option<SessionState> {
    match input.event {
        HookEvent::UserPromptSubmit
        | HookEvent::PreToolUse
        | HookEvent::PostToolUse
        | HookEvent::PostToolUseFailure
        | HookEvent::PostToolBatch => Some(SessionState::Working),
        HookEvent::Stop => Some(SessionState::Idle),
        HookEvent::Notification
            if matches!(
                input.notification_type.as_str(),
                "agent_needs_input" | "permission_prompt"
            ) =>
        {
            Some(SessionState::Waiting)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_input_asking_notifications_wait() {
        let mut note = HookInput::new(HookEvent::Notification, "s");
        assert_eq!(state_for(&note), None);
        note.notification_type = "idle_prompt".to_owned();
        assert_eq!(state_for(&note), None);
        note.notification_type = "permission_prompt".to_owned();
        assert_eq!(state_for(&note), Some(SessionState::Waiting));
    }

    #[test]
    fn subagent_and_start_events_leave_the_state_alone() {
        for event in [
            HookEvent::SessionStart,
            HookEvent::SubagentStart,
            HookEvent::SubagentStop,
        ] {
            assert_eq!(state_for(&HookInput::new(event, "s")), None, "{event:?}");
        }
    }
}
