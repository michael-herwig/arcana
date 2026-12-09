//! The WebSocket protocol `hex.console.v1`: envelopes, server events, client
//! actions, acks, close codes and the limits both sides keep. A client and a
//! server ignore unknown fields and unknown event types; adding an optional
//! field keeps the version, anything else bumps it.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::error::ErrorObject;
use super::model::{
    AnchorState, CommentEvent, IdleRung, InboxItemPublic, Theme, ThreadState, WorkState,
};

/// Version of every envelope.
pub const SCHEMA_VERSION: u32 = 1;
/// The WebSocket subprotocol.
pub const SUBPROTOCOL: &str = "hex.console.v1";
/// The upgrade path.
pub const WS_PATH: &str = "/ws/v1";

/// The numbers of the limits table. Each names the outcome in its doc.
pub mod limits {
    use std::time::Duration;

    /// Request headers over this many bytes: 431, then close.
    pub const MAX_REQUEST_HEADER_BYTES: usize = 16 * 1024;
    /// A header not read within this time closes the connection.
    pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
    /// A `/hook/v1` body over this many bytes: 413 `invalid_input`.
    pub const MAX_HOOK_BODY_BYTES: usize = 64 * 1024;
    /// HTTP connections counted after auth; more: 503 `unavailable`.
    pub const MAX_HTTP_CONNECTIONS: usize = 32;
    /// WebSocket connections counted after auth; more: 503 `unavailable` at upgrade.
    pub const MAX_WS_CONNECTIONS: usize = 16;
    /// A client frame over this many bytes: close 1009.
    pub const MAX_CLIENT_FRAME_BYTES: usize = 16 * 1024;
    /// A server frame over this many bytes becomes a `snapshot` with `refetch`.
    pub const MAX_SERVER_FRAME_BYTES: usize = 256 * 1024;
    /// The `note` of a `choose` over this many characters: ack `invalid_input`.
    pub const MAX_CHOOSE_NOTE_CHARS: usize = 2_000;
    /// Client actions per second per connection; more: ack `rate_limited`.
    pub const MAX_ACTIONS_PER_SECOND: u32 = 20;
    /// `retry_after_seconds` of a rate-limited action.
    pub const ACTION_RETRY_AFTER_SECONDS: u64 = 1;
    /// Outbound queue length per connection; more: close 4008.
    pub const MAX_OUTBOUND_EVENTS: usize = 1_024;
    /// Outbound queue size per connection; more: close 4008.
    pub const MAX_OUTBOUND_BYTES: usize = 4 * 1024 * 1024;
    /// A ping every this long; two missed pongs: close 1001.
    pub const PING_INTERVAL: Duration = Duration::from_secs(20);
    /// Missed pongs before close 1001.
    pub const MAX_MISSED_PONGS: u32 = 2;
    /// The first client frame must be `hello` within this time.
    pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
    /// A record over this many bytes renders `hex-error` "record too large".
    pub const MAX_RECORD_BYTES: usize = 1024 * 1024;
    /// A render over this long renders `hex-error` "render timed out".
    pub const RENDER_TIMEOUT: Duration = Duration::from_millis(500);
    /// `/f/` files over this many bytes: 403 `policy`.
    pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
    /// Threads per record; more: ack `rate_limited`.
    pub const MAX_THREADS_PER_RECORD: usize = 500;
    /// Comment events per clone; more: ack `rate_limited`.
    pub const MAX_EVENTS_PER_CLONE: usize = 20_000;
    /// Pending inbox items per session; more: ack `rate_limited`.
    pub const MAX_PENDING_ITEMS: usize = 200;
    /// Hook-ingest calls per second per session; more: empty output, counted in `/healthz`.
    pub const MAX_INGEST_PER_SECOND: u32 = 50;
    /// Items pushed per hook output.
    pub const MAX_PUSH_ITEMS: usize = 5;
    /// Characters pushed per hook output.
    pub const MAX_PUSH_CHARS: usize = 9_000;
    /// Items pushed per session per minute.
    pub const MAX_PUSH_PER_MINUTE: usize = 20;
    /// A comment or reply body, in characters.
    pub const MAX_COMMENT_CHARS: usize = 4_000;
    /// A quote block in a frame, in characters.
    pub const MAX_FRAME_QUOTE_CHARS: usize = 500;
    /// A human block in a frame, in characters.
    pub const MAX_FRAME_BODY_CHARS: usize = 2_000;
    /// Ring of activity events kept in memory.
    pub const ACTIVITY_RING: usize = 2_000;
    /// An action id is remembered this many days.
    pub const ACTION_RETENTION_DAYS: u32 = 30;
}

// --- topics -------------------------------------------------------------------

/// What a client can subscribe to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// One record, keyed by its repo-relative path.
    Record,
    /// The comments of one record, keyed by its path.
    Comments,
    /// One plan, keyed by its path.
    Plan,
    /// The session's inbox; no key.
    Inbox,
    /// The session lane of the activity; no key.
    Activity,
    /// The session's state; no key.
    Session,
    /// Every record created, changed or removed; no key.
    Records,
}

impl Topic {
    /// Every topic.
    pub const ALL: [Self; 7] = [
        Self::Record,
        Self::Comments,
        Self::Plan,
        Self::Inbox,
        Self::Activity,
        Self::Session,
        Self::Records,
    ];

    /// The wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Record => "record",
            Self::Comments => "comments",
            Self::Plan => "plan",
            Self::Inbox => "inbox",
            Self::Activity => "activity",
            Self::Session => "session",
            Self::Records => "records",
        }
    }

    /// True when the topic is keyed by a record path.
    #[must_use]
    pub const fn keyed(self) -> bool {
        matches!(self, Self::Record | Self::Comments | Self::Plan)
    }
}

/// One subscription: a topic, its key and the revision the client holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Subscription {
    /// The topic.
    pub topic: Topic,
    /// The record path, for keyed topics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The revision the client holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
}

// --- server events ------------------------------------------------------------

/// What the server tells a client about itself in `welcome`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServerInfo {
    /// The hex version.
    pub version: String,
    /// The Claude session id once known.
    #[schemars(required)]
    pub session_id: Option<String>,
    /// The idle rung in use.
    pub idle_rung: IdleRung,
    /// True when the console refuses input.
    pub read_only: bool,
}

/// `welcome`: the first event of a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Welcome {
    /// The server.
    pub server: ServerInfo,
}

/// `snapshot`: the answer to one subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Snapshot {
    /// The topic.
    pub topic: Topic,
    /// The key, `""` for a topic without one.
    pub key: String,
    /// The topic's revision now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// The connection's last `seq` before this snapshot; the client drops queued events up to it.
    pub seq_head: u64,
    /// The full state, unless `unchanged` or `refetch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Value>,
    /// True when the client's `rev` matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unchanged: Option<bool>,
    /// True when the state is too large for a frame: fetch it over HTTP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refetch: Option<bool>,
}

/// One changed block of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BlockUpdate {
    /// The block's key.
    pub key: String,
    /// The block's server HTML.
    pub html: String,
}

/// `record.changed`: a record's blocks changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordChanged {
    /// Repo-relative path.
    pub path: String,
    /// SHA-256 of the new bytes.
    pub rev: String,
    /// Every block key in document order.
    pub order: Vec<String>,
    /// The changed blocks only.
    pub blocks: Vec<BlockUpdate>,
}

/// `record.removed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordRemoved {
    /// Repo-relative path.
    pub path: String,
}

/// What happened to a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordChange {
    /// A record file appeared.
    Created,
    /// A record's bytes changed.
    Changed,
    /// A record file went away.
    Removed,
}

/// `records.changed`: one record of the worktree was created, changed or removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordsChanged {
    /// What happened.
    pub change: RecordChange,
    /// Repo-relative path.
    pub path: String,
    /// The record type word: `plan`, `adr`, `discussion`, `research`, `goal`, `spec` or `review`.
    pub kind: String,
    /// The first heading.
    pub title: String,
    /// The first word of the record's state, empty when it has none.
    pub state: String,
    /// The state before this change, on a `changed` record whose state moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_state: Option<String>,
    /// Open `[NEEDS CLARIFICATION]` markers.
    pub open: u32,
    /// True when the record is in an active state: the work is under way.
    pub active: bool,
    /// UTC time of the change.
    pub updated: String,
}

/// The state of one step and its agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepStatus {
    /// The step's state.
    pub state: WorkState,
    /// The agent working on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// `plan.state`: the live state of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanStateData {
    /// Repo-relative path.
    pub path: String,
    /// Hash of this data.
    pub rev: String,
    /// Pipeline id to state.
    pub pipelines: BTreeMap<String, WorkState>,
    /// Step id to state.
    pub steps: BTreeMap<String, StepStatus>,
    /// Pipeline ids on the critical path.
    pub critical_path: Vec<String>,
}

/// Whether an agent started or stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentPhase {
    /// The agent started.
    Started,
    /// The agent stopped.
    Stopped,
}

/// `agent`: an agent started or stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentEvent {
    /// The agent's id.
    pub agent_id: String,
    /// The agent's type.
    pub agent_type: String,
    /// The step it works on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The pipeline it works on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline: Option<String>,
    /// Started or stopped.
    pub phase: AgentPhase,
}

/// Where a tool call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolPhase {
    /// The tool started.
    Started,
    /// The tool finished.
    Finished,
    /// The tool failed.
    Failed,
}

/// `activity`: one tool event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActivityEvent {
    /// The tool call's id.
    pub tool_use_id: String,
    /// The agent that ran it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// The step it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The tool's name.
    pub tool_name: String,
    /// Started, finished or failed.
    pub phase: ToolPhase,
    /// The path or first command line, cut to 200 characters with secrets replaced.
    pub summary: String,
    /// When the console received the event, as a UTC stamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// What the session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// A prompt or tool event is in flight.
    Working,
    /// The agent stopped.
    Idle,
    /// The client waits for input.
    Waiting,
}

/// `session`: the session's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionEvent {
    /// Working, idle or waiting.
    pub state: SessionState,
    /// The idle rung in use.
    pub idle_rung: IdleRung,
    /// True when the server holds its session.
    pub bound: bool,
    /// RFC 3339 time of the last hook call.
    #[schemars(required)]
    pub last_hook_seen: Option<String>,
}

/// A comment event as pushed: the event and where its anchor now sits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentPush {
    /// The event.
    #[serde(flatten)]
    pub event: CommentEvent,
    /// Where the thread's anchor sits in the current record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_state: Option<AnchorState>,
}

/// `thread.reply`: an agent message in a thread, without the whole event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadReply {
    /// Repo-relative path of the record.
    pub record: String,
    /// The thread id.
    pub thread: String,
    /// The comment event id.
    pub id: String,
    /// The first line of the reply, cut short.
    pub excerpt: String,
}

/// `thread.state`: a thread opened or resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadStateEvent {
    /// The thread id.
    pub thread: String,
    /// Open or resolved.
    pub state: ThreadState,
    /// Where the thread's anchor sits in the current record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_state: Option<AnchorState>,
}

/// How loudly a notice speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoticeLevel {
    /// For information.
    Info,
    /// Something needs attention.
    Warn,
}

/// `notice`: a message for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Notice {
    /// Info or warn.
    pub level: NoticeLevel,
    /// The message.
    pub message: String,
}

/// A server event; serialised as `type` and `data`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "data")]
pub enum ServerEvent {
    /// The first event of a connection.
    #[serde(rename = "welcome")]
    Welcome(Welcome),
    /// The answer to one subscription.
    #[serde(rename = "snapshot")]
    Snapshot(Snapshot),
    /// A record's blocks changed.
    #[serde(rename = "record.changed")]
    RecordChanged(RecordChanged),
    /// A record was removed.
    #[serde(rename = "record.removed")]
    RecordRemoved(RecordRemoved),
    /// A record of the worktree was created, changed or removed.
    #[serde(rename = "records.changed")]
    RecordsChanged(RecordsChanged),
    /// A plan's live state.
    #[serde(rename = "plan.state")]
    PlanState(PlanStateData),
    /// An agent started or stopped.
    #[serde(rename = "agent")]
    Agent(AgentEvent),
    /// One tool event.
    #[serde(rename = "activity")]
    Activity(ActivityEvent),
    /// The session's state.
    #[serde(rename = "session")]
    Session(SessionEvent),
    /// A new or changed inbox item, without its body.
    #[serde(rename = "inbox.item")]
    InboxItem(InboxItemPublic),
    /// A comment event.
    #[serde(rename = "comment")]
    Comment(Box<CommentPush>),
    /// An agent reply, told to the inbox topic so a page that does not watch the record learns of it.
    #[serde(rename = "thread.reply")]
    ThreadReply(ThreadReply),
    /// A thread changed state.
    #[serde(rename = "thread.state")]
    ThreadState(ThreadStateEvent),
    /// A decision record, passed through with its own `schema_version`.
    #[serde(rename = "decision")]
    Decision(Value),
    /// A message for the page.
    #[serde(rename = "notice")]
    Notice(Notice),
}

impl ServerEvent {
    /// The `type` string on the wire.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Welcome(_) => "welcome",
            Self::Snapshot(_) => "snapshot",
            Self::RecordChanged(_) => "record.changed",
            Self::RecordRemoved(_) => "record.removed",
            Self::RecordsChanged(_) => "records.changed",
            Self::PlanState(_) => "plan.state",
            Self::Agent(_) => "agent",
            Self::Activity(_) => "activity",
            Self::Session(_) => "session",
            Self::InboxItem(_) => "inbox.item",
            Self::Comment(_) => "comment",
            Self::ThreadReply(_) => "thread.reply",
            Self::ThreadState(_) => "thread.state",
            Self::Decision(_) => "decision",
            Self::Notice(_) => "notice",
        }
    }
}

/// A server event with its envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ServerEnvelope {
    /// Version of the envelope.
    pub schema_version: u32,
    /// 1 on `welcome`, then up by 1 per event; for gap detection only.
    pub seq: u64,
    /// The event.
    #[serde(flatten)]
    pub event: ServerEvent,
}

impl ServerEnvelope {
    /// `event` as number `seq` of a connection.
    #[must_use]
    pub const fn new(seq: u64, event: ServerEvent) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            seq,
            event,
        }
    }
}

// --- client actions -----------------------------------------------------------

/// How much a client action needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionClass {
    /// Reads only.
    Read,
    /// Writes human input.
    Input,
    /// Writes human input; ratify-class when the decision says so.
    InputOrRatify,
}

/// The first client frame.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Hello {
    /// What the client wants.
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
    /// Action ids the client sent and has no ack for.
    #[serde(default)]
    pub pending_actions: Vec<String>,
}

/// `comment.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentCreate {
    /// Repo-relative path of the record.
    pub path: String,
    /// The record revision the selection was made against; empty only for the
    /// part `record-top`, where the server stores the revision it read.
    pub rev: String,
    /// Version of the projection rules.
    pub proj_version: u32,
    /// Key of the block holding the selection.
    pub block: String,
    /// The selected text.
    pub exact: String,
    /// Text before the selection.
    pub prefix: String,
    /// Text after the selection.
    pub suffix: String,
    /// First UTF-16 code unit of the selection in the block's projection text.
    pub start: u32,
    /// One past the last code unit.
    pub end: u32,
    /// Markdown without directives.
    pub body: String,
    /// The key of the element commented on, or of the part enclosing a selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 160))]
    pub part: Option<String>,
    /// The page the comment was made on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<CommentView>,
    /// What the page showed, as strings; the server keeps an allowlist per view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<std::collections::BTreeMap<String, String>>,
    /// The receiver: a session id or `none`; absent means this session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// The page a comment was made on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentView {
    /// The route, at most 200 characters.
    #[schemars(length(max = 200))]
    pub route: String,
}

/// `comment.reply`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentReply {
    /// The thread id.
    pub thread: String,
    /// Markdown without directives.
    pub body: String,
    /// The receiver: a session id or `none`; absent means this session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// `thread.resolve` and `thread.reopen`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadRef {
    /// The thread id.
    pub thread: String,
}

/// `press`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Press {
    /// Repo-relative path of the record.
    pub path: String,
    /// The control's id.
    pub control: String,
}

/// `choose`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Choose {
    /// Repo-relative path of the record.
    pub path: String,
    /// The control's id.
    pub control: String,
    /// The selected values.
    pub values: Vec<String>,
    /// What the person means by `other`: up to 2,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `decision.answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DecisionAnswer {
    /// The decision's id.
    pub decision: String,
    /// The chosen option.
    pub option: String,
    /// A note with the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `inbox.withdraw`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxRef {
    /// The inbox item's id.
    pub id: String,
}

/// `inbox.reassign`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxReassign {
    /// The inbox item's id.
    pub id: String,
    /// The session that takes the item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// `prefs.set`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct PrefsSet {
    /// The colour scheme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// Whether single-key shortcuts are on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcuts: Option<bool>,
}

/// A client action; serialised as `type` and `data`. An action of an unknown
/// type reads as [`ClientAction::Unknown`] so the server can answer it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "data")]
pub enum ClientAction {
    /// The first frame.
    #[serde(rename = "hello")]
    Hello(Hello),
    /// Subscribe to a topic.
    #[serde(rename = "subscribe")]
    Subscribe(Subscription),
    /// Leave a topic.
    #[serde(rename = "unsubscribe")]
    Unsubscribe(Subscription),
    /// Comment on a selection.
    #[serde(rename = "comment.create")]
    CommentCreate(CommentCreate),
    /// Reply in a thread.
    #[serde(rename = "comment.reply")]
    CommentReply(CommentReply),
    /// Resolve a thread.
    #[serde(rename = "thread.resolve")]
    ThreadResolve(ThreadRef),
    /// Reopen a thread.
    #[serde(rename = "thread.reopen")]
    ThreadReopen(ThreadRef),
    /// Press an authored button.
    #[serde(rename = "press")]
    Press(Press),
    /// Submit an authored choice.
    #[serde(rename = "choose")]
    Choose(Choose),
    /// Answer a decision card.
    #[serde(rename = "decision.answer")]
    DecisionAnswer(DecisionAnswer),
    /// Take back a pending inbox item.
    #[serde(rename = "inbox.withdraw")]
    InboxWithdraw(InboxRef),
    /// Move a pending inbox item to another session.
    #[serde(rename = "inbox.reassign")]
    InboxReassign(InboxReassign),
    /// Set a console preference.
    #[serde(rename = "prefs.set")]
    PrefsSet(PrefsSet),
    /// An action type this version does not know.
    #[serde(other)]
    Unknown,
}

impl ClientAction {
    /// What the action needs.
    #[must_use]
    pub const fn class(&self) -> ActionClass {
        match self {
            Self::Hello(_) | Self::Subscribe(_) | Self::Unsubscribe(_) | Self::Unknown => {
                ActionClass::Read
            }
            Self::DecisionAnswer(_) => ActionClass::InputOrRatify,
            Self::CommentCreate(_)
            | Self::CommentReply(_)
            | Self::ThreadResolve(_)
            | Self::ThreadReopen(_)
            | Self::Press(_)
            | Self::Choose(_)
            | Self::InboxWithdraw(_)
            | Self::InboxReassign(_)
            | Self::PrefsSet(_) => ActionClass::Input,
        }
    }

    /// True when the action creates a run file named by its id; the others
    /// set a value by atomic rename and record the id in the same file.
    #[must_use]
    pub const fn creates(&self) -> bool {
        matches!(
            self,
            Self::CommentCreate(_)
                | Self::CommentReply(_)
                | Self::Press(_)
                | Self::Choose(_)
                | Self::DecisionAnswer(_)
        )
    }

    /// The `type` string on the wire.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::Subscribe(_) => "subscribe",
            Self::Unsubscribe(_) => "unsubscribe",
            Self::CommentCreate(_) => "comment.create",
            Self::CommentReply(_) => "comment.reply",
            Self::ThreadResolve(_) => "thread.resolve",
            Self::ThreadReopen(_) => "thread.reopen",
            Self::Press(_) => "press",
            Self::Choose(_) => "choose",
            Self::DecisionAnswer(_) => "decision.answer",
            Self::InboxWithdraw(_) => "inbox.withdraw",
            Self::InboxReassign(_) => "inbox.reassign",
            Self::PrefsSet(_) => "prefs.set",
            Self::Unknown => "unknown",
        }
    }
}

/// A client action with its envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ClientEnvelope {
    /// Version of the envelope.
    pub schema_version: u32,
    /// A client-made ULID; the dedupe key of the action.
    pub id: String,
    /// The action.
    #[serde(flatten)]
    pub action: ClientAction,
}

// --- acks ---------------------------------------------------------------------

/// What an ack says happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AckOutcome {
    /// The effect is in place; a repeat has no second effect.
    Applied,
    /// Nothing changed; safe to resend.
    NotApplied,
    /// The store is unreadable.
    Unknown,
}

/// The constant `type` of an ack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AckType {
    /// An ack.
    Ack,
}

/// The server's answer to one client action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Ack {
    /// Version of the envelope.
    pub schema_version: u32,
    /// Always `ack`.
    #[serde(rename = "type")]
    pub ty: AckType,
    /// The action id this answers.
    pub re: String,
    /// True when the action took effect.
    pub ok: bool,
    /// Applied, not applied or unknown.
    pub outcome: AckOutcome,
    /// Result data of the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    /// The failure, when `ok` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorObject>,
}

impl Ack {
    /// An ack for an action that took effect.
    #[must_use]
    pub fn applied(re: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            ty: AckType::Ack,
            re: re.into(),
            ok: true,
            outcome: AckOutcome::Applied,
            data,
            error: None,
        }
    }

    /// An ack for an action that changed nothing, with `outcome` and the failure.
    #[must_use]
    pub fn refused(re: impl Into<String>, outcome: AckOutcome, error: ErrorObject) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            ty: AckType::Ack,
            re: re.into(),
            ok: false,
            outcome,
            data: None,
            error: Some(error),
        }
    }
}

// --- close codes ----------------------------------------------------------------

/// The close codes of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloseCode {
    /// 1001: two pongs missed.
    GoingAway,
    /// 1009: a client frame over 16 KiB.
    TooBig,
    /// 4001: the credential was revoked mid-connection; terminal.
    CredentialRevoked,
    /// 4002: no `hello` within 5 s.
    NoHello,
    /// 4008: the outbound queue overflowed.
    SlowConsumer,
    /// 4009: the client's `schema_version` is not supported; terminal.
    UnsupportedVersion,
    /// 4010: the server is shutting down; terminal.
    ShuttingDown,
}

impl CloseCode {
    /// The numeric code.
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::GoingAway => 1001,
            Self::TooBig => 1009,
            Self::CredentialRevoked => 4001,
            Self::NoHello => 4002,
            Self::SlowConsumer => 4008,
            Self::UnsupportedVersion => 4009,
            Self::ShuttingDown => 4010,
        }
    }

    /// The code for a number, when it is one of ours.
    #[must_use]
    pub const fn from_code(code: u16) -> Option<Self> {
        Some(match code {
            1001 => Self::GoingAway,
            1009 => Self::TooBig,
            4001 => Self::CredentialRevoked,
            4002 => Self::NoHello,
            4008 => Self::SlowConsumer,
            4009 => Self::UnsupportedVersion,
            4010 => Self::ShuttingDown,
            _ => return None,
        })
    }

    /// True when the client must not reconnect.
    #[must_use]
    pub const fn terminal(self) -> bool {
        matches!(
            self,
            Self::CredentialRevoked | Self::UnsupportedVersion | Self::ShuttingDown
        )
    }
}
