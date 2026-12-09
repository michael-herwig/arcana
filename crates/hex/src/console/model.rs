//! The data the console stores and passes around: run-file records, the hook
//! input and output, and the plain types the pipelines share. Every versioned
//! record carries `schema_version`; a reader refuses a higher one and never
//! rewrites the file.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Version of every run-file record in this module.
pub const SCHEMA_VERSION: u32 = 1;
/// Version of the hook input (`v`).
pub const HOOK_INPUT_VERSION: u32 = 1;
/// Version of the anchor projection rules (`proj_version`).
pub const PROJ_VERSION: u32 = 1;

fn schema_version() -> u32 {
    SCHEMA_VERSION
}

// --- credentials and authors -------------------------------------------------

/// What vouches for a piece of human input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Credential {
    /// A browser holding the session cookie; the origin is unverified.
    Link,
    /// A browser paired through the gate.
    Paired,
    /// A signed consent record.
    Signed,
}

/// The credential recorded on a comment event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentCredential {
    /// A browser holding the session cookie.
    Link,
    /// A paired browser.
    Paired,
    /// The agent through a tool call.
    Agent,
}

/// Who wrote a comment event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    /// The person at the browser.
    Human,
    /// The agent.
    Agent,
}

// --- comments ----------------------------------------------------------------

/// What a comment event does to its thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentKind {
    /// Opens a thread; carries the anchor.
    Comment,
    /// Answers in an open thread.
    Reply,
    /// Marks the thread resolved.
    Resolve,
    /// Marks the thread open again.
    Reopen,
    /// Takes the comment back while its inbox item is still pending.
    Withdraw,
}

/// The fold of a thread's events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThreadState {
    /// Open.
    Open,
    /// Resolved.
    Resolved,
}

/// How far an anchor could be placed in the current record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnchorState {
    /// Found at its stored place or by its exact text.
    Anchored,
    /// Found by a fuzzy match.
    Fuzzy,
    /// Not found; shown under its block or at the record top.
    Orphaned,
}

/// The quoted text of an anchor and its surroundings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Quote {
    /// The selected text.
    pub exact: String,
    /// Up to 32 characters before it.
    pub prefix: String,
    /// Up to 32 characters after it.
    pub suffix: String,
}

/// A span in a block's projection text, in UTF-16 code units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Pos {
    /// First code unit.
    pub start: u32,
    /// One past the last code unit.
    pub end: u32,
}

/// Where in a record a comment was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Anchor {
    /// SHA-256 of the record bytes the anchor was made against.
    pub rev: String,
    /// Version of the projection rules.
    pub proj_version: u32,
    /// Key of the block holding the selection.
    pub block: String,
    /// The selected text with its context.
    pub quote: Quote,
    /// The span in the block's projection.
    pub pos: Pos,
    /// The element the comment is on, written by the server from its parts
    /// index; absent on an anchor made before element comments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<AnchorPart>,
}

/// One ancestor of a part, record to parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrailEntry {
    /// The ancestor's key.
    pub key: String,
    /// What it is.
    pub kind: String,
    /// At most 80 characters.
    pub label: String,
}

/// The part of a record an anchor sits on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnchorPart {
    /// A `data-c` key: an id, or `<block key>/<path>`.
    pub key: String,
    /// What the element is.
    pub kind: String,
    /// At most 80 characters.
    pub label: String,
    /// The first 8 hex digits of the SHA-256 of the part's text after NFC and whitespace collapse.
    pub fp: String,
    /// First and last source line at the anchor's `rev`; a placement hint.
    #[schemars(required)]
    pub lines: Option<(u32, u32)>,
    /// The ancestors, record first, at most 8.
    pub trail: Vec<TrailEntry>,
    /// True for a comment on the element, false for a selection inside it.
    pub whole: bool,
    /// 1-based place among the parent's parts of this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ord: Option<u32>,
}

/// One immutable comment event, stored as its own file named by the action id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentEvent {
    /// Version of this record.
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// The action id: a ULID prefixed `c`.
    pub id: String,
    /// The thread: `t` and the ULID of its root event.
    pub thread: String,
    /// What the event does.
    pub kind: CommentKind,
    /// Repo-relative path of the record.
    pub record: String,
    /// The anchor; set on a root comment only.
    #[schemars(required)]
    pub anchor: Option<Anchor>,
    /// Markdown without directives, at most 4,000 characters.
    pub body: String,
    /// Who wrote it.
    pub author: Author,
    /// What vouches for it.
    pub credential: CommentCredential,
    /// Worktree it was made in.
    pub worktree: String,
    /// Branch it was made on.
    pub branch: String,
    /// RFC 3339 UTC time.
    pub created: String,
    /// The receiver the server resolved for a human event: a session id or
    /// `none`. Absent on an event made before receivers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// A thread: its events in id order and the state they fold to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Thread {
    /// The thread id.
    pub id: String,
    /// Repo-relative path of the record.
    pub record: String,
    /// The fold of the events.
    pub state: ThreadState,
    /// The events in id order.
    pub events: Vec<CommentEvent>,
}

// --- inbox -------------------------------------------------------------------

/// What an inbox item carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InboxKind {
    /// A root comment.
    Comment,
    /// A human reply in an open thread.
    Reply,
    /// A pressed button.
    Press,
    /// A submitted choice.
    Choice,
    /// An answer to a decision card.
    DecisionAnswer,
}

/// Where an inbox item is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InboxState {
    /// Waiting for a boundary.
    Pending,
    /// Returned in a hook output.
    HandedOff,
    /// The agent confirmed it.
    Acknowledged,
    /// The human took it back.
    Withdrawn,
    /// Pending for over 7 days.
    Expired,
}

/// The boundary a hand-off used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Rung {
    /// Between tool calls.
    R1,
    /// At a user prompt.
    R2,
    /// At a stop.
    R3,
    /// While idle.
    R4,
    /// In the output of a spine call.
    Floor,
}

/// One item of console input waiting for, or already given to, the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxItem {
    /// Version of this record.
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// The action id that created it.
    pub id: String,
    /// What it carries.
    pub kind: InboxKind,
    /// Repo-relative path of the record it concerns.
    pub record: String,
    /// Anchor id the input points at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_id: Option<String>,
    /// Thread of a comment or reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// Control id of a press or choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// Selected values of a choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<String>>,
    /// Decision id of a decision answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// Class of the answered decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// True when the answer is an unattested proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<bool>,
    /// The text, cut to 2,000 characters in a frame.
    pub body: String,
    /// What vouches for it.
    pub credential: Credential,
    /// RFC 3339 UTC creation time.
    pub created: String,
    /// Where it is in its life.
    pub state: InboxState,
    /// When it was handed off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handed_off_at: Option<String>,
    /// The boundary of the last hand-off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rung: Option<Rung>,
    /// How often it was offered.
    #[serde(default)]
    pub offers: u32,
    /// When the agent confirmed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_at: Option<String>,
    /// The action id of the withdraw or reassign that last changed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    /// What the server knew of the record and the view when the item was made,
    /// at most 8 KiB serialised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Value>,
    /// The session that verified the input, when it named another receiver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routed_from: Option<String>,
    /// Where the anchor sat at the last hand-off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_state: Option<AnchorState>,
}

/// An inbox item as published on the socket: everything but the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxItemPublic {
    /// The action id that created it.
    pub id: String,
    /// What it carries.
    pub kind: InboxKind,
    /// Repo-relative path of the record it concerns.
    pub record: String,
    /// Anchor id the input points at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_id: Option<String>,
    /// Thread of a comment or reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// Control id of a press or choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// Selected values of a choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<String>>,
    /// Decision id of a decision answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// Class of the answered decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// True when the answer is an unattested proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<bool>,
    /// What vouches for it.
    pub credential: Credential,
    /// RFC 3339 UTC creation time.
    pub created: String,
    /// Where it is in its life.
    pub state: InboxState,
    /// When it was handed off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handed_off_at: Option<String>,
    /// The boundary of the last hand-off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rung: Option<Rung>,
    /// How often it was offered.
    #[serde(default)]
    pub offers: u32,
    /// The first line of a comment or reply, cut to 120 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

/// The first non-empty line of a message, cut to one short line for a row.
#[must_use]
pub fn excerpt(body: &str) -> String {
    const MAX: usize = 120;
    let line = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.chars().count() <= MAX {
        return line.to_owned();
    }
    let mut cut: String = line.chars().take(MAX).collect();
    cut.push('\u{2026}');
    cut
}

impl InboxItem {
    /// The item without its body and acknowledgement time.
    #[must_use]
    pub fn public(&self) -> InboxItemPublic {
        InboxItemPublic {
            id: self.id.clone(),
            kind: self.kind,
            record: self.record.clone(),
            anchor_id: self.anchor_id.clone(),
            thread: self.thread.clone(),
            control: self.control.clone(),
            values: self.values.clone(),
            decision: self.decision.clone(),
            class: self.class.clone(),
            proposal: self.proposal,
            credential: self.credential,
            created: self.created.clone(),
            state: self.state,
            handed_off_at: self.handed_off_at.clone(),
            rung: self.rung,
            offers: self.offers,
            excerpt: matches!(self.kind, InboxKind::Comment | InboxKind::Reply)
                .then(|| excerpt(&self.body)),
        }
    }
}

// --- registration, session lock, preferences, probe result --------------------

/// One process of a server's ancestry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Ancestor {
    /// The process id.
    pub pid: u32,
    /// Start time in seconds since the epoch, to tell a reused pid.
    pub start_time: u64,
}

/// The client that started the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientInfo {
    /// Client name.
    pub name: String,
    /// Client version.
    pub version: String,
}

/// Versions of the three interfaces a server speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApiVersions {
    /// WebSocket protocol.
    pub ws: u32,
    /// Hook ingest.
    pub hook: u32,
    /// Gate routes.
    pub gate: u32,
}

/// `console/servers/<server id>.json`: how a hook, the spine or the gate finds a live server.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Registration {
    /// Version of this record.
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// The server's id.
    pub server_id: String,
    /// A ULID string naming this run of the server.
    pub epoch: String,
    /// The server's process id.
    pub pid: u32,
    /// Up to 8 ancestor processes.
    pub ancestry: Vec<Ancestor>,
    /// The loopback port.
    pub port: u16,
    /// The secret command hooks send in `X-Hex-Hook`.
    pub hook_secret: String,
    /// The worktree root.
    pub worktree: String,
    /// The git common directory.
    pub common_dir: String,
    /// The Claude session id once known.
    #[schemars(required)]
    pub session_id: Option<String>,
    /// The client, once it has initialised.
    #[serde(default)]
    pub client: Option<ClientInfo>,
    /// RFC 3339 UTC start time.
    pub started: String,
    /// Interface versions.
    pub api: ApiVersions,
}

// A derived Debug would print `hook_secret` into any log or panic message.
impl std::fmt::Debug for Registration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registration")
            .field("schema_version", &self.schema_version)
            .field("server_id", &self.server_id)
            .field("epoch", &self.epoch)
            .field("pid", &self.pid)
            .field("ancestry", &self.ancestry)
            .field("port", &self.port)
            .field("hook_secret", &"[redacted]")
            .field("worktree", &self.worktree)
            .field("common_dir", &self.common_dir)
            .field("session_id", &self.session_id)
            .field("client", &self.client)
            .field("started", &self.started)
            .field("api", &self.api)
            .finish()
    }
}

/// `console/sessions/<session id>.json`: the session's adoption lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionLock {
    /// Version of this record.
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// The server holding the session.
    pub server_id: String,
}

/// Colour scheme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Light.
    Light,
    /// Dark.
    Dark,
    /// Follow the system.
    System,
}

/// `console-prefs.json` in the user state directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsolePrefs {
    /// Version of this record.
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// Colour scheme.
    pub theme: Theme,
    /// Whether single-key shortcuts are on.
    pub shortcuts: bool,
}

impl Default for ConsolePrefs {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            theme: Theme::System,
            shortcuts: true,
        }
    }
}

/// The idle rung the console builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum IdleRung {
    /// A `Stop` command hook with `asyncRewake` waits and exits 2.
    #[serde(rename = "asyncRewake")]
    AsyncRewake,
    /// A blocking `hex_console_wait` tool call.
    #[serde(rename = "wait_call")]
    WaitCall,
    /// No idle rung; input waits for the next tool call or prompt.
    #[serde(rename = "none")]
    None,
}

impl IdleRung {
    /// The configuration and wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AsyncRewake => "asyncRewake",
            Self::WaitCall => "wait_call",
            Self::None => "none",
        }
    }

    /// Parses the configuration spelling.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "asyncRewake" => Some(Self::AsyncRewake),
            "wait_call" => Some(Self::WaitCall),
            "none" => Some(Self::None),
            _ => Option::None,
        }
    }
}

/// What one probed idle rung did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProbeCandidate {
    /// Whether it met its pass rule.
    pub pass: bool,
    /// Runs made.
    pub runs: u32,
    /// Runs that woke the idle session.
    pub wakes: u32,
    /// 95th percentile of the wake latency in milliseconds.
    #[serde(default)]
    pub latency_ms_p95: Option<f64>,
    /// Free text.
    #[serde(default)]
    pub notes: String,
}

/// `idle-probe.json`: the measured idle rung of one client version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct IdleProbe {
    /// Version of this record.
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// Client name.
    pub client: String,
    /// Client version the probe ran against.
    pub client_version: String,
    /// Platform the probe ran on.
    pub platform: String,
    /// RFC 3339 UTC time of the run.
    pub run_at: String,
    /// Per candidate: `asyncRewake`, `wait_call`, `socket`, `channel`.
    pub candidates: BTreeMap<String, ProbeCandidate>,
    /// The rung to build.
    pub chosen: IdleRung,
}

// --- hooks -------------------------------------------------------------------

/// The client events the console listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum HookEvent {
    /// A session starts after a clear or compact.
    SessionStart,
    /// The user sends a prompt.
    UserPromptSubmit,
    /// Before a tool runs.
    PreToolUse,
    /// After a tool ran.
    PostToolUse,
    /// After a tool failed.
    PostToolUseFailure,
    /// After a batch of tool calls.
    PostToolBatch,
    /// The agent stops.
    Stop,
    /// A subagent starts.
    SubagentStart,
    /// A subagent stops.
    SubagentStop,
    /// The client raises a notification.
    Notification,
}

impl HookEvent {
    /// The client's event name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionStart => "SessionStart",
            Self::UserPromptSubmit => "UserPromptSubmit",
            Self::PreToolUse => "PreToolUse",
            Self::PostToolUse => "PostToolUse",
            Self::PostToolUseFailure => "PostToolUseFailure",
            Self::PostToolBatch => "PostToolBatch",
            Self::Stop => "Stop",
            Self::SubagentStart => "SubagentStart",
            Self::SubagentStop => "SubagentStop",
            Self::Notification => "Notification",
        }
    }

    /// Parses the client's event name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::SessionStart,
            Self::UserPromptSubmit,
            Self::PreToolUse,
            Self::PostToolUse,
            Self::PostToolUseFailure,
            Self::PostToolBatch,
            Self::Stop,
            Self::SubagentStart,
            Self::SubagentStop,
            Self::Notification,
        ]
        .into_iter()
        .find(|event| event.as_str() == name)
    }
}

/// The input of one hook call. A hook template fills every field it names and
/// leaves an absent path as `""`, so every string but the three required
/// fields may be empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HookInput {
    /// Version of this input.
    pub v: u32,
    /// The client event.
    pub event: HookEvent,
    /// The client's session id.
    pub session_id: String,
    /// `SessionStart`: `clear` or `compact`.
    #[serde(default)]
    pub source: String,
    /// `UserPromptSubmit`: the prompt id.
    #[serde(default)]
    pub prompt_id: String,
    /// `UserPromptSubmit`: the prompt; `PreToolUse`: the `Agent` tool's prompt.
    #[serde(default)]
    pub prompt: String,
    /// Set when the event comes from a subagent.
    #[serde(default)]
    pub agent_id: String,
    /// Type of the subagent.
    #[serde(default)]
    pub agent_type: String,
    /// The tool's name.
    #[serde(default)]
    pub tool_name: String,
    /// The tool call's id.
    #[serde(default)]
    pub tool_use_id: String,
    /// The working directory of the call.
    #[serde(default)]
    pub cwd: String,
    /// The tool input's file path.
    #[serde(default)]
    pub path: String,
    /// The tool input's command.
    #[serde(default)]
    pub command: String,
    /// The `Agent` tool input's subagent type.
    #[serde(default)]
    pub subagent_type: String,
    /// The agent id in an `Agent` tool response.
    #[serde(default)]
    pub agent_result: String,
    /// The answer in the client's question tool response.
    #[serde(default)]
    pub answer: String,
    /// `Stop`: `true` when a stop hook already continued this turn.
    #[serde(default)]
    pub stop_hook_active: String,
    /// `Notification`: the notification type.
    #[serde(default)]
    pub notification_type: String,
}

impl HookInput {
    /// A minimal input of `event` for `session_id`; every other field empty.
    #[must_use]
    pub fn new(event: HookEvent, session_id: impl Into<String>) -> Self {
        Self {
            v: HOOK_INPUT_VERSION,
            event,
            session_id: session_id.into(),
            source: String::new(),
            prompt_id: String::new(),
            prompt: String::new(),
            agent_id: String::new(),
            agent_type: String::new(),
            tool_name: String::new(),
            tool_use_id: String::new(),
            cwd: String::new(),
            path: String::new(),
            command: String::new(),
            subagent_type: String::new(),
            agent_result: String::new(),
            answer: String::new(),
            stop_hook_active: String::new(),
            notification_type: String::new(),
        }
    }

    /// True when the call comes from the main thread.
    #[must_use]
    pub fn is_main_thread(&self) -> bool {
        self.agent_id.is_empty()
    }

    /// True when a stop hook already continued this turn.
    #[must_use]
    pub fn stop_hook_active(&self) -> bool {
        self.stop_hook_active == "true"
    }
}

/// What a hook call answers: exactly the JSON object the client reads as hook
/// output, or nothing. It carries no schema version because the client owns
/// that object.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HookOutput {
    body: Option<Map<String, Value>>,
}

impl HookOutput {
    /// No output.
    #[must_use]
    pub const fn empty() -> Self {
        Self { body: None }
    }

    /// The output holding `value` when it is a non-empty JSON object.
    #[must_use]
    pub fn from_value(value: Value) -> Self {
        match value {
            Value::Object(map) if !map.is_empty() => Self { body: Some(map) },
            _ => Self::empty(),
        }
    }

    /// Context text added to the model's next turn.
    #[must_use]
    pub fn additional_context(event: HookEvent, text: impl Into<String>) -> Self {
        let mut inner = Map::new();
        inner.insert("hookEventName".to_owned(), Value::from(event.as_str()));
        inner.insert("additionalContext".to_owned(), Value::from(text.into()));
        let mut body = Map::new();
        body.insert("hookSpecificOutput".to_owned(), Value::Object(inner));
        Self { body: Some(body) }
    }

    /// The same output with a message the client shows the user, not the model.
    #[must_use]
    pub fn with_system_message(mut self, text: impl Into<String>) -> Self {
        self.body
            .get_or_insert_with(Map::new)
            .insert("systemMessage".to_owned(), Value::from(text.into()));
        self
    }

    /// The `systemMessage` text, when the output carries one.
    #[must_use]
    pub fn system_message(&self) -> Option<&str> {
        self.body.as_ref()?.get("systemMessage")?.as_str()
    }

    /// A `Stop` output that blocks the stop and gives `reason` to the model.
    #[must_use]
    pub fn block(reason: impl Into<String>) -> Self {
        let mut body = Map::new();
        body.insert("decision".to_owned(), Value::from("block"));
        body.insert("reason".to_owned(), Value::from(reason.into()));
        Self { body: Some(body) }
    }

    /// True when there is nothing to return.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.body.is_none()
    }

    /// The JSON object, when there is one.
    #[must_use]
    pub const fn body(&self) -> Option<&Map<String, Value>> {
        self.body.as_ref()
    }

    /// The `additionalContext` text, when the output carries one.
    #[must_use]
    pub fn context_text(&self) -> Option<&str> {
        self.body
            .as_ref()?
            .get("hookSpecificOutput")?
            .get("additionalContext")?
            .as_str()
    }

    /// The tool's text content: the object as compact JSON, or `""`.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.body
            .as_ref()
            .and_then(|map| serde_json::to_string(map).ok())
            .unwrap_or_default()
    }

    /// The same output with its `hookEventName` set to `event`; an output with
    /// no event name is unchanged.
    #[must_use]
    pub fn retarget(mut self, event: HookEvent) -> Self {
        if let Some(Value::Object(inner)) = self
            .body
            .as_mut()
            .and_then(|body| body.get_mut("hookSpecificOutput"))
        {
            inner.insert("hookEventName".to_owned(), Value::from(event.as_str()));
        }
        self
    }

    /// One output from two. Context texts join with a newline, `self` wins
    /// every other key both set, and keys only `other` has are added.
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        let (Some(mut base), Some(extra)) = (self.body.clone(), other.body.clone()) else {
            return if self.is_empty() { other } else { self };
        };
        for (key, value) in extra {
            match (base.get_mut(&key), value) {
                (Some(Value::Object(mine)), Value::Object(theirs)) => {
                    for (inner_key, inner_value) in theirs {
                        match (mine.get_mut(&inner_key), &inner_value) {
                            (Some(Value::String(a)), Value::String(b))
                                if inner_key == "additionalContext" =>
                            {
                                a.push('\n');
                                a.push_str(b);
                            }
                            (Some(_), _) => {}
                            (None, _) => {
                                mine.insert(inner_key, inner_value);
                            }
                        }
                    }
                }
                (Some(_), _) => {}
                (None, value) => {
                    base.insert(key, value);
                }
            }
        }
        Self { body: Some(base) }
    }
}

// --- records, plans, findings -----------------------------------------------

/// The type of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordType {
    /// A plan.
    Plan,
    /// An architecture decision record.
    Adr,
    /// A discussion.
    Discussion,
    /// A goal.
    Goal,
    /// A research record.
    Research,
    /// A spec.
    Spec,
    /// A branch's black-box review record.
    Review,
    /// Any other Markdown file.
    Generic,
}

/// A work item's state: the pill vocabulary plus `merged`, which shows as done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkState {
    /// Not started.
    Pending,
    /// An agent works on it.
    Active,
    /// Finished.
    Done,
    /// Failed.
    Failed,
    /// Waits on a dependency.
    Blocked,
    /// Set aside.
    Parked,
    /// A status the console does not interpret.
    Info,
    /// Merged; shown as done.
    Merged,
}

/// A node of a plan graph: a pipeline, or a legacy work package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanNode {
    /// The id, such as `P1` or `WP 6`.
    pub id: String,
    /// The title shown on the node.
    pub title: String,
    /// The node's state.
    pub state: WorkState,
    /// The wave it runs in.
    pub wave: u32,
}

/// What the layout needs of a plan: nodes, dependency edges and the critical path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanGraph {
    /// The nodes in table order.
    pub nodes: Vec<PlanNode>,
    /// `[dependency, dependent]` pairs of node ids.
    pub edges: Vec<[String; 2]>,
    /// Node ids of the critical path, in order.
    pub critical_path: Vec<String>,
}

/// An agent working on a step now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActiveAgent {
    /// The agent's id.
    pub agent_id: String,
    /// The agent's type.
    pub agent_type: String,
    /// The tool it runs now.
    #[serde(default)]
    pub tool_name: Option<String>,
}

/// Active agents by step id; activity fills it and records reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActiveAgents {
    /// Step id to its agent.
    pub by_step: BTreeMap<String, ActiveAgent>,
}

/// The kind of a directive finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FindingClass {
    /// The directive name is not in the manifest.
    UnknownDirective,
    /// An attribute is not in the manifest.
    UnknownAttribute,
    /// An attribute value has the wrong type.
    BadType,
    /// A required attribute is missing.
    MissingAttribute,
    /// An id is used twice.
    DuplicateId,
    /// An id uses a reserved prefix.
    ReservedId,
    /// A directive stands where it is not allowed.
    Misplaced,
    /// A forbidden key such as `class`, `style` or `on*`.
    ForbiddenKey,
    /// A directive in running text.
    InlineDirective,
}

/// How a finding counts: an error fails the check, a warning is listed only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Fails the check.
    #[default]
    Error,
    /// Listed; does not fail the check.
    Warning,
}

/// One problem found in a record's directives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    /// 1-based line of the directive.
    pub line: u32,
    /// The directive's name.
    pub directive: String,
    /// What is wrong.
    pub class: FindingClass,
    /// One sentence naming the fault.
    pub message: String,
    /// Slug of the lint rule that fired; absent when no rule names the fault.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Whether the finding fails the check; absent means `error`.
    #[serde(default)]
    pub severity: Severity,
}

impl Finding {
    /// An error finding that no lint rule names.
    #[must_use]
    pub fn new(
        line: u32,
        directive: impl Into<String>,
        class: FindingClass,
        message: String,
    ) -> Self {
        Self {
            line,
            directive: directive.into(),
            class,
            message,
            rule: None,
            severity: Severity::Error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registration_debug_hides_the_hook_secret() {
        // Built at run time, so no secret-shaped literal sits in the source.
        let secret = ["hunter2", "hook", "secret"].join("-");
        let registration = Registration {
            schema_version: 1,
            server_id: "s1".to_owned(),
            epoch: "e1".to_owned(),
            pid: 7,
            ancestry: Vec::new(),
            port: 8080,
            hook_secret: secret.clone(),
            worktree: "/w".to_owned(),
            common_dir: "/w/.git".to_owned(),
            session_id: None,
            client: None,
            started: "2026-01-01T00:00:00Z".to_owned(),
            api: ApiVersions {
                ws: 1,
                hook: 1,
                gate: 1,
            },
        };
        let shown = format!("{registration:?} {registration:#?}");
        assert!(!shown.contains(&secret), "{shown}");
        assert!(
            shown.contains("[redacted]") && shown.contains("s1"),
            "{shown}"
        );
    }
}
