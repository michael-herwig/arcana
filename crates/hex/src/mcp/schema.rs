//! The tools of the console server: names, behaviour hints, and the input and
//! output of each. Every output carries `schema_version`; every nullable
//! output field is required and says so. These types generate the published
//! JSON Schemas.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::console::model::{
    Credential, Finding, HookInput, InboxKind, InboxState, RecordType, ThreadState,
};

/// Version of every tool output.
pub const SCHEMA_VERSION: u32 = crate::console::error::SCHEMA_VERSION;

/// `tools/list` stays under this many bytes, descriptions and schemas included.
pub const TOOL_LIST_MAX_BYTES: usize = 8_000;

/// A tool's behaviour hints. `openWorldHint` is false on every tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolHints {
    /// The tool changes nothing.
    pub read_only: bool,
    /// A repeated call has no further effect.
    pub idempotent: bool,
    /// The tool may destroy data; `None` where the hint does not apply.
    pub destructive: Option<bool>,
}

/// A tool's fixed facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSpec {
    /// The tool name.
    pub name: &'static str,
    /// The behaviour hints.
    pub hints: ToolHints,
    /// `--read-only` removes the tool from the list.
    pub removed_by_read_only: bool,
    /// The tool is listed only when the wait-call idle rung is selected.
    pub only_with_wait_call: bool,
}

const fn mutating(idempotent: bool) -> ToolHints {
    ToolHints {
        read_only: false,
        idempotent,
        destructive: Some(false),
    }
}

/// Every tool, in listing order.
pub const TOOLS: [ToolSpec; 8] = [
    ToolSpec {
        name: "hex_console_link",
        hints: mutating(false),
        removed_by_read_only: false,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_inbox",
        hints: ToolHints {
            read_only: true,
            idempotent: true,
            destructive: None,
        },
        removed_by_read_only: false,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_inbox_ack",
        hints: mutating(true),
        removed_by_read_only: true,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_comment_reply",
        hints: mutating(false),
        removed_by_read_only: true,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_comment_resolve",
        hints: mutating(true),
        removed_by_read_only: true,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_record_check",
        hints: ToolHints {
            read_only: true,
            idempotent: true,
            destructive: None,
        },
        removed_by_read_only: false,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_hook_ingest",
        hints: mutating(false),
        removed_by_read_only: false,
        only_with_wait_call: false,
    },
    ToolSpec {
        name: "hex_console_wait",
        hints: mutating(false),
        removed_by_read_only: true,
        only_with_wait_call: true,
    },
];

// --- hex_console_link -----------------------------------------------------------

/// The view a link opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkView {
    /// The record.
    Record,
    /// The record's full DAG.
    Dag,
    /// One step of a plan.
    Step,
    /// The record's threads.
    Threads,
    /// The inbox.
    Inbox,
    /// The session home.
    Home,
}

/// How the link's anchor was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkAnchorState {
    /// The given anchor id.
    Exact,
    /// Resolved from the quote.
    FromQuote,
    /// The quote matched nothing.
    Unresolved,
    /// No anchor was asked for.
    #[serde(rename = "none")]
    NoAnchor,
}

/// Input of `hex_console_link`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsoleLinkInput {
    /// Repo-relative path of a record.
    #[serde(default)]
    pub record: Option<String>,
    /// An anchor id; not together with `quote`.
    #[serde(default)]
    pub anchor: Option<String>,
    /// Text in the record, resolved to the enclosing item or heading id.
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub quote: Option<String>,
    /// The view to open; default `home`. `record`, `dag`, `step` and `threads` need `record`.
    #[serde(default)]
    pub view: Option<LinkView>,
    /// The step id; required when `view` is `step`.
    #[serde(default)]
    pub step: Option<String>,
    /// Also return a one-time first-hop link.
    #[serde(default)]
    pub first_hop: Option<bool>,
}

/// Output of `hex_console_link`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsoleLinkOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// The link without a token.
    pub url: String,
    /// The one-time link; set when `first_hop` was asked.
    #[schemars(required)]
    pub first_hop_url: Option<String>,
    /// The resolved anchor id.
    #[schemars(required)]
    pub anchor: Option<String>,
    /// How the anchor was found.
    pub anchor_state: LinkAnchorState,
}

// --- hex_inbox ------------------------------------------------------------------

/// Which items `hex_inbox` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InboxStateFilter {
    /// Waiting for a boundary.
    Pending,
    /// Handed off and not yet acknowledged.
    HandedOff,
    /// Acknowledged.
    Acknowledged,
    /// Every state.
    All,
}

/// Input of `hex_inbox`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxInput {
    /// One item; the other filters are ignored.
    #[serde(default)]
    pub id: Option<String>,
    /// The state to list; default `pending`.
    #[serde(default)]
    pub state: Option<InboxStateFilter>,
    /// Page size, 1 to 50; default 20.
    #[serde(default)]
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<u32>,
    /// Where the previous page ended.
    #[serde(default)]
    pub cursor: Option<String>,
}

/// One row of the inbox listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxRow {
    /// The item id.
    pub id: String,
    /// What it carries.
    pub kind: InboxKind,
    /// Repo-relative path of the record.
    pub record: String,
    /// The anchor id the input points at.
    #[schemars(required)]
    pub anchor_id: Option<String>,
    /// What vouches for it.
    pub credential: Credential,
    /// Where it is in its life.
    pub state: InboxState,
    /// RFC 3339 creation time.
    pub created: String,
    /// RFC 3339 time of the hand-off.
    #[schemars(required)]
    pub handed_off_at: Option<String>,
    /// Length of the body in characters.
    pub chars: u32,
    /// What a comment on an element is about: the record and its revision, the element with its
    /// trail, source and neighbours, and the page route and what the page showed (unverified).
    /// Absent on other items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<serde_json::Value>,
}

/// Output of `hex_inbox`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// The items.
    pub items: Vec<InboxRow>,
    /// The frame of the item asked for by `id`.
    #[schemars(required)]
    pub frame: Option<String>,
    /// How many items match.
    pub total: u64,
    /// True when more items follow.
    pub truncated: bool,
    /// The cursor of the next page.
    #[schemars(required)]
    pub next_cursor: Option<String>,
}

// --- hex_inbox_ack --------------------------------------------------------------

/// Input of `hex_inbox_ack`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxAckInput {
    /// The item ids to acknowledge, 1 to 50.
    #[schemars(length(min = 1, max = 50))]
    pub ids: Vec<String>,
}

/// Output of `hex_inbox_ack`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxAckOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// Ids now acknowledged.
    pub acknowledged: Vec<String>,
    /// Ids that name no item.
    pub unknown: Vec<String>,
}

// --- hex_comment_reply ----------------------------------------------------------

/// Input of `hex_comment_reply`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentReplyInput {
    /// The thread id.
    pub thread: String,
    /// The reply, Markdown without directives, up to 4,000 characters.
    #[schemars(length(max = 4000))]
    pub body: String,
    /// Dedupes a repeated call for 30 days.
    #[serde(default)]
    pub request_id: Option<String>,
}

/// Output of `hex_comment_reply`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentReplyOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// The id of the new comment event.
    pub comment_id: String,
    /// The thread's link, without a token.
    pub url: String,
}

// --- hex_comment_resolve --------------------------------------------------------

/// Input of `hex_comment_resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentResolveInput {
    /// The thread id.
    pub thread: String,
    /// The state to set.
    pub state: ThreadState,
    /// A note, up to 1,000 characters.
    #[serde(default)]
    #[schemars(length(max = 1000))]
    pub note: Option<String>,
}

/// Output of `hex_comment_resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentResolveOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// The thread id.
    pub thread: String,
    /// The state now.
    pub state: ThreadState,
}

// --- hex_record_check -----------------------------------------------------------

/// Input of `hex_record_check`: exactly one of `path` and `markdown`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordCheckInput {
    /// Repo-relative path of a record.
    #[serde(default)]
    pub path: Option<String>,
    /// Markdown text, up to 1 MiB.
    #[serde(default)]
    #[schemars(length(max = 1_048_576))]
    pub markdown: Option<String>,
    /// How many findings to return, 1 to 100; default 50.
    #[serde(default)]
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u32>,
}

/// Output of `hex_record_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordCheckOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// The record's type.
    #[serde(rename = "type")]
    pub record_type: RecordType,
    /// The findings, at most `limit`.
    pub findings: Vec<Finding>,
    /// How many findings there are.
    pub total: u64,
    /// True when `total` exceeds the findings returned.
    pub truncated: bool,
}

// --- hex_hook_ingest ------------------------------------------------------------

/// Input of `hex_hook_ingest`: a hook call, every field a string and `""`
/// meaning absent.
pub type HookIngestInput = HookInput;

// --- hex_console_wait -----------------------------------------------------------

/// Input of `hex_console_wait`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsoleWaitInput {
    /// Seconds to wait, 1 to 86,400.
    #[schemars(range(min = 1, max = 86_400))]
    pub timeout_s: u32,
}

/// Output of `hex_console_wait`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsoleWaitOutput {
    /// Version of this output.
    pub schema_version: u32,
    /// Frames of the items handed over.
    pub items: Vec<String>,
    /// True when the wait ended without an item.
    pub timed_out: bool,
}
