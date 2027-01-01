//! The tools behind `tools/call`: each reads its arguments, runs against the
//! console stores and returns the object its output schema describes.

use std::time::Duration;

use rmcp::model::{CallToolResult, ContentBlock, DetailedTask, Task, TaskPayload, TaskStatus};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::link;
use super::schema::{
    CommentReplyInput, CommentReplyOutput, CommentResolveInput, CommentResolveOutput,
    ConsoleLinkInput, ConsoleWaitInput, ConsoleWaitOutput, HookIngestInput, InboxAckInput,
    InboxAckOutput, InboxInput, InboxOutput, InboxRow, InboxStateFilter, RecordCheckInput,
    RecordCheckOutput, SCHEMA_VERSION,
};
use crate::console::comments::CommentMeta;
use crate::console::error::Error;
use crate::console::http::Credentials;
use crate::console::inbox::{FrameContext, InboxFilter, Wait};
use crate::console::model::{
    Author, CommentCredential, CommentEvent, HookEvent, InboxItem, InboxState, Rung, ThreadState,
};
use crate::console::proto::{
    CommentPush, CommentReply, ServerEvent, ThreadStateEvent, Topic, limits,
};
use crate::console::{ConsoleState, ingest, paths, render};

/// Items one `hex_inbox` page and one `hex_inbox_ack` call hold at most.
const MAX_ITEMS: usize = 50;
const DEFAULT_INBOX_LIMIT: u32 = 20;
const DEFAULT_FINDINGS: u32 = 50;
const MAX_FINDINGS: u32 = 100;
const MAX_MARKDOWN_BYTES: usize = 1 << 20;
const MAX_NOTE_CHARS: usize = 1_000;
const MAX_WAIT_S: u32 = 86_400;

/// Arguments of a call read as `T`; a violation is `invalid_input`, never a JSON-RPC error.
fn parse<T: DeserializeOwned>(arguments: Value) -> Result<T, Error> {
    serde_json::from_value(arguments).map_err(|error| {
        Error::invalid_input(format!("the arguments do not fit the schema: {error}"))
    })
}

fn structured(output: &impl Serialize) -> Result<CallToolResult, Error> {
    Ok(CallToolResult::structured(serde_json::to_value(output)?))
}

/// The result of a failed call: `isError`, the error object, and the text form.
pub(super) fn failure(error: &Error) -> CallToolResult {
    let body = serde_json::to_value(error.to_body()).unwrap_or(Value::Null);
    let mut result = CallToolResult::structured_error(body);
    result.content = vec![ContentBlock::text(error.tool_text())];
    result
}

/// Runs the blocking tool `name`.
pub(super) fn run(
    state: &ConsoleState,
    credentials: &Credentials,
    name: &str,
    arguments: Value,
) -> Result<CallToolResult, Error> {
    match name {
        "hex_console_link" => {
            let input: ConsoleLinkInput = parse(arguments)?;
            structured(&link::run(state, credentials, &input)?)
        }
        "hex_inbox" => structured(&inbox(state, &parse(arguments)?)?),
        "hex_inbox_ack" => structured(&ack(state, &parse(arguments)?)?),
        "hex_comment_reply" => structured(&reply(state, parse(arguments)?)?),
        "hex_comment_resolve" => structured(&resolve(state, &parse(arguments)?)?),
        "hex_record_check" => structured(&record_check(state, parse(arguments)?)?),
        "hex_hook_ingest" => {
            let mut input: HookIngestInput = parse(arguments)?;
            // The model can call this tool by name, and a witness file is taken as what
            // the human typed: prompt and answer text through here would forge it.
            input.answer.clear();
            if input.event == HookEvent::UserPromptSubmit {
                input.prompt.clear();
            }
            Ok(ingest(state, input).body().map_or_else(
                || CallToolResult::success(vec![ContentBlock::text("")]),
                |body| CallToolResult::structured(Value::Object(body.clone())),
            ))
        }
        _ => Err(Error::internal(format!("{name} has no handler"))),
    }
}

// --- hex_inbox, hex_inbox_ack ----------------------------------------------------------

fn row(item: &InboxItem) -> InboxRow {
    InboxRow {
        id: item.id.clone(),
        kind: item.kind,
        record: item.record.clone(),
        anchor_id: item.anchor_id.clone(),
        credential: item.credential,
        state: item.state,
        created: item.created.clone(),
        handed_off_at: item.handed_off_at.clone(),
        context: item.context.clone(),
        chars: u32::try_from(item.body.chars().count()).unwrap_or(u32::MAX),
    }
}

fn inbox(state: &ConsoleState, input: &InboxInput) -> Result<InboxOutput, Error> {
    let limit = input.limit.unwrap_or(DEFAULT_INBOX_LIMIT);
    if !(1..=50).contains(&limit) {
        return Err(Error::invalid_input("limit is 1 to 50"));
    }
    if let Some(id) = &input.id {
        let item = state.inbox.get(id)?;
        let frame = state.inbox.frame(
            &item,
            &FrameContext {
                port: state.port(),
                anchor_state: None,
                redelivery: false,
            },
        );
        return Ok(InboxOutput {
            schema_version: SCHEMA_VERSION,
            items: vec![row(&item)],
            frame: Some(frame),
            total: 1,
            truncated: false,
            next_cursor: None,
        });
    }
    let wanted = match input.state.unwrap_or(InboxStateFilter::Pending) {
        InboxStateFilter::Pending => Some(InboxState::Pending),
        InboxStateFilter::HandedOff => Some(InboxState::HandedOff),
        InboxStateFilter::Acknowledged => Some(InboxState::Acknowledged),
        InboxStateFilter::All => None,
    };
    let page = state.inbox.list(&InboxFilter {
        state: wanted,
        limit: limit as usize,
        cursor: input.cursor.clone(),
    })?;
    Ok(InboxOutput {
        schema_version: SCHEMA_VERSION,
        items: page.items.iter().map(row).collect(),
        frame: None,
        total: page.total,
        truncated: page.truncated,
        next_cursor: page.next_cursor,
    })
}

fn ack(state: &ConsoleState, input: &InboxAckInput) -> Result<InboxAckOutput, Error> {
    if input.ids.is_empty() || input.ids.len() > MAX_ITEMS {
        return Err(Error::invalid_input("ids holds 1 to 50 item ids"));
    }
    let done = state.inbox.ack(&input.ids)?;
    Ok(InboxAckOutput {
        schema_version: SCHEMA_VERSION,
        acknowledged: done.acknowledged,
        unknown: done.unknown,
    })
}

// --- hex_comment_reply, hex_comment_resolve ----------------------------------------------

fn agent_meta(state: &ConsoleState, id: &str) -> CommentMeta {
    CommentMeta {
        action_id: format!("c{id}"),
        author: Author::Agent,
        credential: CommentCredential::Agent,
        // A detached HEAD has no branch; the event records it as empty.
        branch: crate::git::current_branch(&state.config.worktree).unwrap_or_default(),
    }
}

fn fresh_id() -> String {
    ulid::Ulid::generate().to_string()
}

fn publish_event(state: &ConsoleState, event: &CommentEvent) {
    state.hub.publish(
        Topic::Comments,
        &event.record,
        ServerEvent::Comment(Box::new(CommentPush {
            event: event.clone(),
            anchor_state: None,
        })),
    );
}

fn publish_state(state: &ConsoleState, record: &str, thread: &str, to: ThreadState) {
    state.hub.publish(
        Topic::Comments,
        record,
        ServerEvent::ThreadState(ThreadStateEvent {
            thread: thread.to_owned(),
            state: to,
            anchor_state: None,
        }),
    );
}

/// Appends `body` to `thread` as the agent under the action id `id`. A repeated
/// id returns the stored event and publishes nothing.
fn append_reply(
    state: &ConsoleState,
    thread: &str,
    id: &str,
    body: &str,
) -> Result<CommentEvent, Error> {
    let meta = agent_meta(state, id);
    let written = state.comments.reply_written(
        &meta,
        &CommentReply {
            thread: thread.to_owned(),
            body: body.to_owned(),
            to: None,
        },
    )?;
    if written.created {
        publish_event(state, &written.event);
    }
    Ok(written.event)
}

fn check_body(body: &str, what: &str, max: usize) -> Result<(), Error> {
    if body.trim().is_empty() || body.chars().count() > max {
        return Err(Error::invalid_input(format!(
            "{what} is 1 to {max} characters"
        )));
    }
    Ok(())
}

fn reply(state: &ConsoleState, input: CommentReplyInput) -> Result<CommentReplyOutput, Error> {
    if state.config.no_console {
        return Err(Error::unavailable(
            "the console is not running (--no-console)",
        ));
    }
    check_body(&input.body, "body", limits::MAX_COMMENT_CHARS)?;
    if input
        .request_id
        .as_deref()
        .is_some_and(|id| !paths::is_safe_component(id))
    {
        return Err(Error::invalid_input(
            "request_id is 1 to 128 letters, digits, - or _",
        ));
    }
    let thread = state.comments.thread(&input.thread)?;
    // shortcut: a request_id names the event file, so replies made with one sort by that id, not by time; upgrade when a thread view shows the order wrong.
    let id = input.request_id.unwrap_or_else(fresh_id);
    let seen = paths::comment_file(&state.config.common_dir, &thread.record, &format!("c{id}"))?;
    if !seen.is_file() && thread.state == ThreadState::Resolved {
        return Err(Error::conflict("the thread is resolved")
            .with_hint("Reopen it with hex_comment_resolve, state open, then reply."));
    }
    // Read before the reply lands: only an item the agent was already handed is answered by
    // it; a pending or newly arrived one would be acknowledged unseen and never delivered.
    let handled: Vec<String> = state
        .inbox
        .list(&InboxFilter {
            state: Some(InboxState::HandedOff),
            limit: usize::MAX,
            cursor: None,
        })?
        .items
        .into_iter()
        .filter(|item| item.thread.as_deref() == Some(thread.id.as_str()))
        .map(|item| item.id)
        .collect();
    let event = append_reply(state, &thread.id, &id, &input.body)?;
    if !handled.is_empty() {
        state.inbox.ack(&handled)?;
    }
    Ok(CommentReplyOutput {
        schema_version: SCHEMA_VERSION,
        comment_id: event.id,
        url: format!("{}/t/{}", state.base_url(), thread.id),
    })
}

fn resolve(
    state: &ConsoleState,
    input: &CommentResolveInput,
) -> Result<CommentResolveOutput, Error> {
    let note = input.note.as_deref().filter(|note| !note.trim().is_empty());
    if let Some(note) = note {
        check_body(note, "note", MAX_NOTE_CHARS)?;
    }
    let thread = state.comments.thread(&input.thread)?;
    let done = CommentResolveOutput {
        schema_version: SCHEMA_VERSION,
        thread: thread.id.clone(),
        state: input.state,
    };
    if thread.state == input.state {
        return Ok(done);
    }
    // A note is a reply, so it goes in while the thread is open: before a resolve, after a reopen.
    let say = |note: Option<&str>| -> Result<(), Error> {
        note.map_or(Ok(()), |note| {
            append_reply(state, &thread.id, &fresh_id(), note).map(drop)
        })
    };
    if input.state == ThreadState::Resolved {
        say(note)?;
    }
    state
        .comments
        .set_state(&agent_meta(state, &fresh_id()), &thread.id, input.state)?;
    publish_state(state, &thread.record, &thread.id, input.state);
    if input.state == ThreadState::Open {
        say(note)?;
    }
    Ok(done)
}

// --- hex_record_check --------------------------------------------------------------------

fn record_check(state: &ConsoleState, input: RecordCheckInput) -> Result<RecordCheckOutput, Error> {
    let limit = input.limit.unwrap_or(DEFAULT_FINDINGS);
    if !(1..=MAX_FINDINGS).contains(&limit) {
        return Err(Error::invalid_input("limit is 1 to 100"));
    }
    let (record_type, source, record) = match (input.path, input.markdown) {
        (Some(path), None) => {
            let model = state.records.view_model(&path)?;
            (model.detected.record_type, model.source, Some(path))
        }
        (None, Some(markdown)) if markdown.len() <= MAX_MARKDOWN_BYTES => (
            state.records.detect("untitled.md", &markdown).record_type,
            markdown,
            None,
        ),
        (None, Some(_)) => return Err(Error::invalid_input("markdown is at most 1 MiB")),
        _ => {
            return Err(Error::invalid_input(
                "give exactly one of path and markdown",
            ));
        }
    };
    let checked = render::check_record(&source, limit as usize, record.as_deref());
    Ok(RecordCheckOutput {
        schema_version: SCHEMA_VERSION,
        record_type,
        findings: checked.findings,
        total: checked.total,
        truncated: checked.truncated,
    })
}

// --- hex_console_wait --------------------------------------------------------------------

/// Waits for idle input; ends early with `timed_out` when the server shuts down.
pub(super) async fn wait(state: &ConsoleState, arguments: Value) -> Result<CallToolResult, Error> {
    let input: ConsoleWaitInput = parse(arguments)?;
    if !(1..=MAX_WAIT_S).contains(&input.timeout_s) {
        return Err(Error::invalid_input("timeout_s is 1 to 86,400"));
    }
    let ended = tokio::select! {
        ended = state.inbox.wait(Duration::from_secs(u64::from(input.timeout_s))) => ended,
        () = state.shutdown.cancelled() => Wait::TimedOut,
    };
    structured(&match ended {
        Wait::Items(output) => ConsoleWaitOutput {
            schema_version: SCHEMA_VERSION,
            items: output
                .context_text()
                .map(str::to_owned)
                .into_iter()
                .collect(),
            timed_out: false,
        },
        Wait::TimedOut => ConsoleWaitOutput {
            schema_version: SCHEMA_VERSION,
            items: Vec::new(),
            timed_out: true,
        },
    })
}

/// The end of a wait task this process does not hold: an earlier `hex mcp` process started it, or
/// it finished longer ago than tasks are kept. The wait itself is over in both cases, so the answer
/// is a completed one. It carries again what a wait handed over since then and the agent never
/// acknowledged. Pending input is not touched: the next wait or hook delivers it.
/// `None` for an id this server cannot have issued.
pub(super) fn ended_wait(state: &ConsoleState, id: &str) -> Option<DetailedTask> {
    let issued = ulid::Ulid::from_string(id).ok()?.timestamp_ms();
    let started = jiff::Timestamp::from_millisecond(i64::try_from(issued).ok()?).ok()?;
    let result = unacknowledged(state, started).unwrap_or_else(|error| failure(&error));
    let Ok(Value::Object(result)) = serde_json::to_value(result) else {
        return None;
    };
    let task = Task::new(
        id,
        TaskStatus::Completed,
        started.to_string(),
        jiff::Timestamp::now().to_string(),
    );
    Some(DetailedTask::new(task, TaskPayload::Completed { result }))
}

/// What waits handed over since `started` and the agent never acknowledged, as a wait's result.
fn unacknowledged(state: &ConsoleState, started: jiff::Timestamp) -> Result<CallToolResult, Error> {
    let handed = state.inbox.list(&InboxFilter {
        state: Some(InboxState::HandedOff),
        limit: usize::MAX,
        cursor: None,
    })?;
    let items: Vec<String> = handed
        .items
        .iter()
        .filter(|item| item.rung == Some(Rung::R4))
        .filter(|item| {
            let at = item.handed_off_at.as_deref().unwrap_or_default();
            at.parse::<jiff::Timestamp>().is_ok_and(|at| at >= started)
        })
        .take(MAX_ITEMS)
        .map(|item| {
            let ctx = FrameContext {
                port: state.port(),
                anchor_state: None,
                redelivery: true,
            };
            state.inbox.frame(item, &ctx)
        })
        .collect();
    structured(&ConsoleWaitOutput {
        schema_version: SCHEMA_VERSION,
        timed_out: items.is_empty(),
        items,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::console::Config;
    use crate::console::error::ErrorClass;
    use crate::console::inbox::NewItem;
    use crate::console::model::{Credential, InboxKind, Rung};
    use crate::console::proto::CommentCreate;

    const RECORD: &str = "# Title\n\nHello world.\n";

    struct Repo {
        _dir: tempfile::TempDir,
        state: ConsoleState,
        credentials: Credentials,
    }

    fn repo() -> Repo {
        let dir = tempfile::tempdir().expect("a temp dir");
        // The record read asks git whether a file is ignored.
        assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
        std::fs::create_dir_all(dir.path().join("docs")).expect("docs");
        std::fs::write(dir.path().join("docs/a.md"), RECORD).expect("a record");
        let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
        state.set_port(4321);
        Repo {
            _dir: dir,
            state,
            credentials: Credentials::new(),
        }
    }

    impl Repo {
        fn call(&self, name: &str, arguments: Value) -> Result<Value, Error> {
            let result = run(&self.state, &self.credentials, name, arguments)?;
            Ok(result.structured_content.expect("structured content"))
        }

        /// A human thread on `Title`, with its inbox item, as the socket makes them.
        fn thread(&self) -> String {
            let create = CommentCreate {
                path: "docs/a.md".to_owned(),
                rev: Sha256::digest(RECORD.as_bytes())
                    .iter()
                    .fold(String::new(), |out, byte| format!("{out}{byte:02x}")),
                proj_version: crate::console::model::PROJ_VERSION,
                block: "title".to_owned(),
                exact: "Title".to_owned(),
                prefix: String::new(),
                suffix: String::new(),
                start: 0,
                end: 5,
                body: "why?".to_owned(),
                part: None,
                view: None,
                seen: None,
                to: None,
            };
            let meta = CommentMeta {
                action_id: format!("c{}", fresh_id()),
                author: Author::Human,
                credential: CommentCredential::Link,
                branch: String::new(),
            };
            let event = self
                .state
                .comments
                .create(&meta, &create)
                .expect("a thread");
            self.state
                .inbox
                .create(NewItem {
                    id: event.id.clone(),
                    kind: InboxKind::Comment,
                    record: event.record.clone(),
                    anchor_id: Some("title".to_owned()),
                    thread: Some(event.thread.clone()),
                    control: None,
                    values: None,
                    decision: None,
                    class: None,
                    proposal: None,
                    body: "why?".to_owned(),
                    credential: Credential::Link,
                })
                .expect("an item");
            event.thread
        }
    }

    fn class_of(result: Result<Value, Error>) -> ErrorClass {
        result.expect_err("an error").class
    }

    #[test]
    fn argument_errors_are_invalid_input() {
        let repo = repo();
        for (tool, arguments) in [
            ("hex_inbox", json!({"state": "bogus"})),
            ("hex_inbox", json!({"limit": 51})),
            ("hex_inbox_ack", json!({})),
            ("hex_inbox_ack", json!({"ids": []})),
            ("hex_comment_reply", json!({"thread": "t"})),
            (
                "hex_comment_reply",
                json!({"thread": "t", "body": "x".repeat(4_001)}),
            ),
            (
                "hex_comment_resolve",
                json!({"thread": "t", "state": "closed"}),
            ),
            ("hex_record_check", json!({})),
            (
                "hex_record_check",
                json!({"path": "docs/a.md", "markdown": "x"}),
            ),
            ("hex_record_check", json!({"path": "docs/a.md", "limit": 0})),
            ("hex_record_check", json!({"path": 7})),
        ] {
            assert_eq!(
                class_of(repo.call(tool, arguments.clone())),
                ErrorClass::InvalidInput,
                "{tool} {arguments}"
            );
        }
    }

    #[test]
    fn reading_the_inbox_changes_nothing_and_pending_is_the_default() {
        let repo = repo();
        let thread = repo.thread();
        let listed = repo.call("hex_inbox", json!({})).expect("lists");
        assert_eq!(listed["total"], 1);
        let id = listed["items"][0]["id"].as_str().expect("an id").to_owned();
        assert_eq!(listed["items"][0]["state"], "pending");
        assert_eq!(listed["items"][0]["chars"], 4);
        let one = repo
            .call("hex_inbox", json!({"id": id}))
            .expect("reads one");
        assert!(
            one["frame"]
                .as_str()
                .is_some_and(|frame| frame.contains("hex console input")),
            "{one}"
        );
        let again = repo
            .call("hex_inbox", json!({"state": "all"}))
            .expect("lists");
        assert_eq!(
            again["items"][0]["state"], "pending",
            "reading handed nothing off"
        );
        assert_eq!(
            repo.call("hex_inbox", json!({"state": "acknowledged"}))
                .expect("lists")["total"],
            0
        );
        assert!(thread.starts_with('t'));
        assert_eq!(
            class_of(repo.call("hex_inbox", json!({"id": "nope"}))),
            ErrorClass::NotFound
        );
    }

    #[test]
    fn ack_is_idempotent_and_reports_unknown_ids() {
        let repo = repo();
        repo.thread();
        let id = repo.call("hex_inbox", json!({})).expect("lists")["items"][0]["id"].clone();
        for _ in 0..2 {
            let done = repo
                .call("hex_inbox_ack", json!({"ids": [id, "nope"]}))
                .expect("acks");
            assert_eq!(done["acknowledged"], json!([id]));
            assert_eq!(done["unknown"], json!(["nope"]));
        }
        assert_eq!(
            repo.call("hex_inbox", json!({})).expect("lists")["total"],
            0
        );
    }

    #[test]
    fn a_reply_acknowledges_the_threads_items_and_a_repeated_request_id_returns_the_first() {
        let repo = repo();
        let thread = repo.thread();
        assert!(repo.state.inbox.hand_off(Rung::R2, "").is_some());
        let first = repo
            .call(
                "hex_comment_reply",
                json!({"thread": thread, "body": "because", "request_id": "r1"}),
            )
            .expect("replies");
        assert_eq!(first["url"], format!("http://127.0.0.1:4321/t/{thread}"));
        assert_eq!(
            repo.call("hex_inbox", json!({})).expect("lists")["total"],
            0,
            "items acknowledged"
        );
        let second = repo
            .call(
                "hex_comment_reply",
                json!({"thread": thread, "body": "because", "request_id": "r1"}),
            )
            .expect("repeats");
        assert_eq!(second["comment_id"], first["comment_id"]);
        let events = repo.state.comments.thread(&thread).expect("thread").events;
        assert_eq!(events.len(), 2, "one root and one reply");
        assert_eq!(events[1].author, Author::Agent);
        assert_eq!(events[1].credential, CommentCredential::Agent);
    }

    #[test]
    fn a_reply_leaves_an_item_the_agent_was_never_handed_pending() {
        let repo = repo();
        let thread = repo.thread();
        repo.call(
            "hex_comment_reply",
            json!({"thread": thread, "body": "early", "request_id": "r1"}),
        )
        .expect("replies");
        let listed = repo.call("hex_inbox", json!({})).expect("lists");
        assert_eq!(listed["total"], 1, "the unseen item stays pending");
    }

    #[test]
    fn a_resolved_thread_refuses_a_reply_until_it_is_reopened() {
        let repo = repo();
        let thread = repo.thread();
        let done = repo
            .call(
                "hex_comment_resolve",
                json!({"thread": thread, "state": "resolved"}),
            )
            .expect("resolves");
        assert_eq!(done["state"], "resolved");
        let refused = repo.call("hex_comment_reply", json!({"thread": thread, "body": "x"}));
        assert_eq!(class_of(refused), ErrorClass::Conflict);
        repo.call(
            "hex_comment_resolve",
            json!({"thread": thread, "state": "open"}),
        )
        .expect("reopens");
        repo.call("hex_comment_reply", json!({"thread": thread, "body": "x"}))
            .expect("replies");
    }

    #[test]
    fn resolving_a_thread_that_is_already_there_writes_nothing_and_a_note_is_a_reply() {
        let repo = repo();
        let thread = repo.thread();
        let events = |repo: &Repo| {
            repo.state
                .comments
                .thread(&thread)
                .expect("thread")
                .events
                .len()
        };
        repo.call(
            "hex_comment_resolve",
            json!({"thread": thread, "state": "resolved", "note": "done"}),
        )
        .expect("resolves");
        assert_eq!(events(&repo), 3, "root, note, resolve");
        repo.call(
            "hex_comment_resolve",
            json!({"thread": thread, "state": "resolved", "note": "again"}),
        )
        .expect("repeats");
        assert_eq!(events(&repo), 3, "a repeat is left alone");
        repo.call(
            "hex_comment_resolve",
            json!({"thread": thread, "state": "open", "note": "back"}),
        )
        .expect("reopens");
        let kinds: Vec<_> = repo
            .state
            .comments
            .thread(&thread)
            .expect("thread")
            .events
            .iter()
            .map(|event| (event.kind, event.body.clone()))
            .collect();
        assert_eq!(kinds.last().map(|(_, body)| body.as_str()), Some("back"));
        assert_eq!(
            class_of(repo.call(
                "hex_comment_resolve",
                json!({"thread": "tx", "state": "open"})
            )),
            ErrorClass::NotFound
        );
    }

    #[test]
    fn record_check_takes_a_path_or_markdown_and_caps_its_findings() {
        let repo = repo();
        let by_path = repo
            .call("hex_record_check", json!({"path": "docs/a.md"}))
            .expect("checks");
        assert_eq!(
            (by_path["total"].clone(), by_path["truncated"].clone()),
            (json!(0), json!(false))
        );
        let bad = "```hex-nope\n```\n\n```hex-other\n```\n";
        let all = repo
            .call("hex_record_check", json!({"markdown": bad}))
            .expect("checks");
        assert_eq!(all["total"], 2);
        let one = repo
            .call("hex_record_check", json!({"markdown": bad, "limit": 1}))
            .expect("checks");
        assert_eq!(
            (
                one["findings"].as_array().map(Vec::len),
                one["truncated"].clone()
            ),
            (Some(1), json!(true))
        );
        assert_eq!(
            class_of(repo.call("hex_record_check", json!({"path": "docs/none.md"}))),
            ErrorClass::NotFound
        );
    }

    #[test]
    fn ingest_returns_the_hook_object_or_an_empty_text() {
        let repo = repo();
        let result = run(
            &repo.state,
            &repo.credentials,
            "hex_hook_ingest",
            json!({"v": 1, "event": "Notification", "session_id": "s1"}),
        )
        .expect("ingests");
        assert!(result.structured_content.is_none());
        assert_eq!(result.is_error, Some(false));
        let bad = run(
            &repo.state,
            &repo.credentials,
            "hex_hook_ingest",
            json!({"v": 1}),
        );
        assert_eq!(bad.expect_err("refused").class, ErrorClass::InvalidInput);
    }

    /// A model can call the unlisted tool by name: no prompt or answer text it passes becomes
    /// a witness file, which a one-way decision takes as what the human typed.
    #[test]
    fn ingest_through_the_tool_writes_no_witness_file() {
        let repo = repo();
        let common = repo.state.config.common_dir.clone();
        for arguments in [
            json!({"v": 1, "event": "UserPromptSubmit", "session_id": "s1",
                   "prompt_id": "p1", "prompt": "yes, do the one-way thing"}),
            json!({"v": 1, "event": "PostToolUse", "session_id": "s1",
                   "tool_use_id": "u1", "answer": "Approve"}),
        ] {
            run(&repo.state, &repo.credentials, "hex_hook_ingest", arguments).expect("ingests");
        }
        let session = repo.state.activity.session();
        assert!(
            session.bound,
            "the calls bound the session, so a witness could have been written"
        );
        assert!(
            session.last_hook_seen.is_some(),
            "the events count as activity"
        );
        assert!(
            repo.state
                .activity
                .ring(10)
                .iter()
                .any(|event| event.tool_use_id == "u1"),
            "the answer event still reaches the activity ring"
        );
        let written = std::fs::read_dir(paths::witness_dir(&common))
            .map_or(0, |entries| entries.flatten().count());
        assert_eq!(written, 0, "no witness file through the tool");
    }

    #[test]
    fn a_failure_carries_the_object_and_the_text_form() {
        let result = failure(&Error::rate_limited("slow down", 3));
        assert_eq!(result.is_error, Some(true));
        let body = result.structured_content.expect("structured");
        assert_eq!(body["schema_version"], 1);
        assert_eq!(body["error"]["class"], "rate_limited");
        assert_eq!(body["error"]["retry_after_seconds"], 3);
        let text = result.content[0]
            .as_text()
            .map(|text| text.text.clone())
            .expect("text");
        assert_eq!(text, "rate_limited (retryable): slow down");
    }

    #[tokio::test]
    async fn wait_refuses_an_out_of_range_timeout_and_ends_with_the_server() {
        let repo = repo();
        let bad = wait(&repo.state, json!({"timeout_s": 0})).await;
        assert_eq!(bad.expect_err("refused").class, ErrorClass::InvalidInput);
        let bad = wait(&repo.state, json!({"timeout_s": 86_401})).await;
        assert_eq!(bad.expect_err("refused").class, ErrorClass::InvalidInput);
        repo.state.shutdown.cancel();
        let ended = wait(&repo.state, json!({"timeout_s": 3_600}))
            .await
            .expect("ends");
        let body = ended.structured_content.expect("structured");
        assert_eq!(
            (body["timed_out"].clone(), body["items"].clone()),
            (json!(true), json!([]))
        );
    }

    #[tokio::test]
    async fn a_task_wait_completes_with_a_console_choice_answer() {
        use std::sync::Arc;

        use rmcp::model::{TaskPayload, TaskStatus};

        let repo = repo();
        repo.state
            .bind_idle_rung(crate::console::model::IdleRung::WaitCall);
        repo.state.inbox.bind("s1").expect("bind");
        let state = Arc::new(repo.state);
        let tasks = Arc::new(crate::mcp::tasks::Tasks::default());
        let waiting = Arc::clone(&state);
        let handle = tasks.spawn(async move { wait(&waiting, json!({"timeout_s": 60})).await });
        tokio::task::yield_now().await;
        // The console answers every choice as `link`.
        state
            .inbox
            .create(NewItem {
                id: "k1".to_owned(),
                kind: InboxKind::Choice,
                record: "docs/a.md".to_owned(),
                anchor_id: None,
                thread: None,
                control: Some("pick".to_owned()),
                values: Some(vec!["a".to_owned()]),
                decision: None,
                class: None,
                proposal: None,
                body: "a".to_owned(),
                credential: Credential::Link,
            })
            .expect("create");
        let id = handle.task.task_id;
        for _ in 0..400 {
            let task = tasks.get(&id).expect("a known task");
            if task.status() == TaskStatus::Working {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            let TaskPayload::Completed { result } = task.payload else {
                panic!("the wait must complete");
            };
            assert_eq!(result["structuredContent"]["timed_out"], json!(false));
            assert!(
                result["structuredContent"]["items"][0]
                    .as_str()
                    .is_some_and(|f| f.contains("id=k1"))
            );
            return;
        }
        panic!("the task never ended");
    }

    /// A paired press on the record, which a wait may hand over.
    fn press(id: &str) -> NewItem {
        NewItem {
            id: id.to_owned(),
            kind: InboxKind::Press,
            record: "docs/a.md".to_owned(),
            anchor_id: None,
            thread: None,
            control: Some("go".to_owned()),
            values: None,
            decision: None,
            class: None,
            proposal: None,
            body: "go".to_owned(),
            credential: Credential::Paired,
        }
    }

    #[tokio::test]
    async fn a_wait_of_an_earlier_process_ends_with_what_it_handed_over_and_nobody_acknowledged() {
        let repo = repo();
        let state = &repo.state;
        state.bind_idle_rung(crate::console::model::IdleRung::WaitCall);
        state.inbox.bind("s1").expect("bind");
        let id = ulid::Ulid::generate().to_string();
        let ended = |id: &str| {
            let task = ended_wait(state, id).expect("an id of this server");
            let TaskPayload::Completed { result } = task.payload else {
                panic!("the wait is over");
            };
            result["structuredContent"].clone()
        };
        let quiet = ended(&id);
        assert_eq!(
            (quiet["timed_out"].clone(), quiet["items"].clone()),
            (json!(true), json!([]))
        );

        state.inbox.create(press("k1")).expect("create");
        assert_eq!(ended(&id)["items"], json!([]), "pending input is not taken");
        assert_eq!(
            state.inbox.get("k1").expect("k1").state,
            InboxState::Pending
        );
        wait(state, json!({"timeout_s": 5})).await.expect("a wait");
        // The process ends before the client reads that result: the poll carries it once more.
        let missed = ended(&id);
        assert_eq!(missed["timed_out"], json!(false));
        assert!(
            missed["items"][0]
                .as_str()
                .is_some_and(|frame| frame.contains("id=k1"))
        );
        // An id holds whole milliseconds, so one made in the millisecond of the hand-over is not later.
        let later =
            ulid::Ulid::from_parts(ulid::Ulid::generate().timestamp_ms() + 1, 0).to_string();
        assert_eq!(
            ended(&later)["items"],
            json!([]),
            "a later wait did not hand it over"
        );
        state.inbox.ack(&["k1".to_owned()]).expect("ack");
        assert_eq!(ended(&id)["items"], json!([]));
        assert!(ended_wait(state, "nope").is_none());
    }
}
