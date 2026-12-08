//! Client input actions: each runs against the stores and answers one ack.
//! The comment store and the inbox never call each other; the composition of
//! a comment and its inbox item lives here, both named by the action id.

use std::collections::HashSet;
use std::path::Path;

use serde_json::{Value, json};
#[cfg(test)]
use sha2::{Digest, Sha256};

use super::receiver::{self, Receiver};
use crate::console::ConsoleState;
use crate::console::anchor::resolve_indexed;
use crate::console::comments::{CommentMeta, RecordRead};
use crate::console::error::{Error, ErrorClass};
use crate::console::inbox::{InboxFilter, ItemExtras, NewItem, context};
use crate::console::model::{
    AnchorState, Author, CommentCredential, CommentEvent, CommentKind, Credential, InboxItem,
    InboxKind, RecordType, SCHEMA_VERSION, Thread, ThreadState,
};
use crate::console::proto::{
    Ack, AckOutcome, Choose, ClientAction, CommentCreate, CommentPush, CommentReply,
    DecisionAnswer, PrefsSet, Press, ServerEvent, ThreadRef, ThreadStateEvent, Topic, limits,
};
use crate::console::server;
use crate::console::{paths, runfiles};
use crate::queue;
use crate::queue::answer::{AnswerError, AnswerInput};
use crate::queue::store;
use crate::queue::types::{Credential as QueueCredential, Origin, Surface};

/// The value of a choice that asks for the person's own words.
const OTHER: &str = "other";

/// Runs one input action to its ack as the session cookie would: credential
/// `link`. Blocking: the stores read and write files.
pub(super) fn run(
    state: &ConsoleState,
    prefs_file: Option<&Path>,
    id: &str,
    action: ClientAction,
) -> Ack {
    run_as(state, prefs_file, id, action, Credential::Link)
}

/// [`run`] for input that arrived with `credential`. A `signed` credential
/// is refused: only the consent receipt writes one.
pub(super) fn run_as(
    state: &ConsoleState,
    prefs_file: Option<&Path>,
    id: &str,
    action: ClientAction,
    credential: Credential,
) -> Ack {
    match apply(state, prefs_file, id, action, credential) {
        Ok(data) => Ack::applied(id, data),
        Err(error) => {
            // `unavailable` is the stores' word for unreadable: the effect may or may not be there.
            let outcome = if error.class == ErrorClass::Unavailable {
                AckOutcome::Unknown
            } else {
                AckOutcome::NotApplied
            };
            Ack::refused(id, outcome, error.to_object())
        }
    }
}

/// The ack of an input action on a relayed socket: the gate relays reads only,
/// so every input is refused with `policy` and nothing is written.
pub(super) fn relayed_refusal(id: &str) -> Ack {
    let error = Error::policy("input is not accepted on the relayed console")
        .with_hint("Act from the console on the machine that runs the session.");
    Ack::refused(id, AckOutcome::NotApplied, error.to_object())
}

fn apply(
    state: &ConsoleState,
    prefs_file: Option<&Path>,
    id: &str,
    action: ClientAction,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    if state.config.read_only {
        return Err(Error::policy("the console is read-only"));
    }
    if credential == Credential::Signed {
        return Err(
            Error::policy("a signed answer arrives only through the consent receipt")
                .with_hint("Answer the decision in the gate's confirm view."),
        );
    }
    if !paths::is_safe_component(id) {
        return Err(Error::invalid_input(
            "an action id is 1 to 128 letters, digits, - or _",
        ));
    }
    match action {
        ClientAction::CommentCreate(create) => comment(state, id, &create, credential),
        ClientAction::CommentReply(reply) => reply_to(state, id, &reply, credential),
        ClientAction::ThreadResolve(thread) => {
            set_state(state, id, &thread, ThreadState::Resolved, credential)
        }
        ClientAction::ThreadReopen(thread) => {
            set_state(state, id, &thread, ThreadState::Open, credential)
        }
        ClientAction::Press(press) => press_item(state, id, &press, credential),
        ClientAction::Choose(choose) => choice_item(state, id, &choose, credential),
        ClientAction::DecisionAnswer(answer) => decision(state, id, &answer, credential),
        ClientAction::InboxWithdraw(item) => {
            let item = state.inbox.withdraw(&item.id, id)?;
            Ok(Some(json!({ "item": item.public() })))
        }
        ClientAction::InboxReassign(item) => {
            let serving = state.session.snapshot().session_id;
            let session = match item.session {
                Some(session) => session,
                None => serving
                    .clone()
                    .ok_or_else(|| Error::invalid_input("name the session that takes the item"))?,
            };
            let item = if serving.as_deref() == Some(session.as_str()) {
                state.inbox.reassign(&item.id, &session, id)?
            } else {
                receiver::other_session(state, &session, credential)?;
                state
                    .inbox
                    .reassign_routed(&item.id, &session, id, &receiver::verifier(state))?
            };
            Ok(Some(json!({ "item": item.public() })))
        }
        ClientAction::PrefsSet(set) => set_prefs(prefs_file, &set),
        ClientAction::Hello(_)
        | ClientAction::Subscribe(_)
        | ClientAction::Unsubscribe(_)
        | ClientAction::Unknown => Ok(None),
    }
}

/// The id of the comment event an action writes: a ULID prefixed `c`. The
/// inbox item of a comment or reply carries the same id, so a frame finds its quote.
fn event_id(action_id: &str) -> String {
    if action_id.starts_with('c') {
        action_id.to_owned()
    } else {
        format!("c{action_id}")
    }
}

fn meta(state: &ConsoleState, action_id: &str, credential: Credential) -> CommentMeta {
    CommentMeta {
        action_id: event_id(action_id),
        author: Author::Human,
        // `apply` refused `signed`; the lowest credential is the safe reading of it.
        credential: match credential {
            Credential::Paired => CommentCredential::Paired,
            Credential::Link | Credential::Signed => CommentCredential::Link,
        },
        // A detached HEAD has no branch; the event records it as empty.
        branch: crate::git::current_branch(&state.config.worktree).unwrap_or_default(),
    }
}

fn event_exists(state: &ConsoleState, record: &str, event: &str) -> Result<bool, Error> {
    Ok(paths::comment_file(&state.config.common_dir, record, event)?.is_file())
}

fn publish_comment(state: &ConsoleState, event: &CommentEvent, anchor_state: Option<AnchorState>) {
    state.hub.publish(
        Topic::Comments,
        &event.record,
        ServerEvent::Comment(Box::new(CommentPush {
            event: event.clone(),
            anchor_state,
        })),
    );
}

#[cfg(test)]
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |out, byte| format!("{out}{byte:02x}"))
}

/// Where the root anchor of `thread` sits in the record now.
fn anchor_state(state: &ConsoleState, thread: &Thread) -> Option<AnchorState> {
    let anchor = thread.events.first()?.anchor.as_ref()?;
    // A record that cannot be read leaves the push without a placement; the page shows the thread unplaced.
    let (_, indexed) = state.comments.indexed(&thread.record).ok()?;
    Some(resolve_indexed(anchor, &indexed).state)
}

/// The inbox refused or failed after the comment event was written: the
/// comment is stored, so the action is neither applied nor unapplied; a
/// resend finds the event and only creates the item.
fn item_missing(error: &Error) -> Error {
    Error::unavailable(format!(
        "the comment is stored but its inbox item is not: {}",
        error.message
    ))
    .with_hint("Resend the action.")
}

/// Room for the item of action `id` at `receiver`, checked before any write.
fn check_room(state: &ConsoleState, receiver: &Receiver, id: &str) -> Result<(), Error> {
    match receiver {
        Receiver::Here => state.inbox.check_room(id),
        Receiver::Nobody => Ok(()),
        Receiver::Session(session) => state.inbox.check_room_for(session, id),
    }
}

/// Creates `item` where `receiver` says: this session's inbox, another
/// session's as a routed item, or nowhere.
fn deliver(
    state: &ConsoleState,
    receiver: &Receiver,
    item: NewItem,
    extras: ItemExtras,
) -> Result<Option<InboxItem>, Error> {
    match receiver {
        Receiver::Here => state.inbox.create_with(item, extras).map(Some),
        Receiver::Nobody => Ok(None),
        Receiver::Session(session) => state
            .inbox
            .create_routed(
                session,
                item,
                ItemExtras {
                    routed_from: Some(receiver::verifier(state)),
                    ..extras
                },
            )
            .map(Some),
    }
}

fn comment(
    state: &ConsoleState,
    id: &str,
    create: &CommentCreate,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    let meta = meta(state, id, credential);
    let receiver = receiver::resolve(state, create.to.as_deref(), credential)?;
    // Room is checked before the write: a refusal then leaves the comment unwritten, and the ack says so.
    check_room(state, &receiver, &meta.action_id)?;
    let create = &CommentCreate {
        to: receiver.stored(),
        ..create.clone()
    };
    // A stale `rev`, projection or `exact` is a `conflict` ack and nothing else: the page keeps the draft.
    let (written, read) = state.comments.create_read(&meta, create)?;
    let event = written.event;
    if written.created {
        // The store checked `exact` at `start..end` of the record as it is now.
        publish_comment(state, &event, Some(AnchorState::Anchored));
    }
    let item = deliver(
        state,
        &receiver,
        NewItem {
            id: event.id.clone(),
            kind: InboxKind::Comment,
            record: event.record.clone(),
            anchor_id: Some(create.part.clone().unwrap_or_else(|| create.block.clone())),
            thread: Some(event.thread.clone()),
            control: None,
            values: None,
            decision: None,
            class: None,
            proposal: None,
            body: event.body.clone(),
            credential,
        },
        ItemExtras {
            context: envelope(state, &event, create, &read),
            routed_from: None,
        },
    )
    .map_err(|error| item_missing(&error))?;
    Ok(Some(
        json!({ "thread": event.thread, "item": item.map(|item| item.id) }),
    ))
}

/// The context envelope of an element comment, made from the record bytes the
/// create read, so it names the revision the anchor was made at even when the
/// record is edited meanwhile. A comment on selected text with no part has none.
fn envelope(
    state: &ConsoleState,
    event: &CommentEvent,
    create: &CommentCreate,
    read: &RecordRead,
) -> Option<Value> {
    let key = create.part.as_deref()?;
    let other_threads = state
        .comments
        .threads(&event.record)
        .map_or_default(|threads| {
            threads
                .iter()
                .filter(|thread| thread.state == ThreadState::Open && thread.id != event.thread)
                .filter(|thread| {
                    thread
                        .events
                        .first()
                        .and_then(|root| root.anchor.as_ref())
                        .and_then(|anchor| anchor.part.as_ref())
                        .is_some_and(|part| part.key == key)
                })
                .count()
        });
    let worktree = state
        .config
        .worktree
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let whole = event
        .anchor
        .as_ref()
        .and_then(|anchor| anchor.part.as_ref())
        .is_none_or(|part| part.whole);
    let built = context::build(&context::Facts {
        path: &event.record,
        kind: record_word(state.records.detect(&event.record, &read.text).record_type),
        source: &read.text,
        rev: &read.rev,
        worktree: &worktree,
        branch: &event.branch,
        indexed: &read.indexed,
        key,
        whole,
        other_threads,
        route: create.view.as_ref().map(|view| view.route.as_str()),
        seen: create.seen.as_ref(),
    })?;
    serde_json::to_value(context::fit_stored(built)).ok()
}

fn record_word(kind: RecordType) -> &'static str {
    match kind {
        RecordType::Plan => "plan",
        RecordType::Adr => "adr",
        RecordType::Discussion => "discussion",
        RecordType::Goal => "goal",
        RecordType::Research => "research",
        RecordType::Spec => "spec",
        RecordType::Review => "review",
        RecordType::Generic => "record",
    }
}

fn reply_to(
    state: &ConsoleState,
    id: &str,
    reply: &CommentReply,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    let thread = state.comments.thread(&reply.thread)?;
    let meta = meta(state, id, credential);
    let existed = event_exists(state, &thread.record, &meta.action_id)?;
    if !existed && thread.state == ThreadState::Resolved {
        return Err(
            Error::conflict("the thread is resolved").with_hint("Reopen the thread, then reply.")
        );
    }
    let receiver = receiver::resolve(state, reply.to.as_deref(), credential)?;
    check_room(state, &receiver, &meta.action_id)?;
    let reply = &CommentReply {
        to: receiver.stored(),
        ..reply.clone()
    };
    let written = state.comments.reply_written(&meta, reply)?;
    let event = written.event;
    if written.created {
        publish_comment(state, &event, anchor_state(state, &thread));
    }
    let item = deliver(
        state,
        &receiver,
        NewItem {
            id: event.id.clone(),
            kind: InboxKind::Reply,
            record: event.record.clone(),
            anchor_id: None,
            thread: Some(event.thread.clone()),
            control: None,
            values: None,
            decision: None,
            class: None,
            proposal: None,
            body: event.body.clone(),
            credential,
        },
        ItemExtras::default(),
    )
    .map_err(|error| item_missing(&error))?;
    Ok(Some(
        json!({ "thread": event.thread, "item": item.map(|item| item.id) }),
    ))
}

fn set_state(
    state: &ConsoleState,
    id: &str,
    thread: &ThreadRef,
    to: ThreadState,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    let found = state.comments.thread(&thread.thread)?;
    let meta = meta(state, id, credential);
    if state
        .comments
        .set_state_written(&meta, &thread.thread, to)?
        .created
    {
        state.hub.publish(
            Topic::Comments,
            &found.record,
            ServerEvent::ThreadState(ThreadStateEvent {
                thread: thread.thread.clone(),
                state: to,
                anchor_state: anchor_state(state, &found),
            }),
        );
    }
    Ok(None)
}

/// A repo-relative record path: normal components only.
fn record_path(path: &str) -> Result<(), Error> {
    let normal = !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
    if normal {
        Ok(())
    } else {
        Err(Error::invalid_input("the path is not a repo-relative path"))
    }
}

/// What a choice adds to the item of its control: the values and the note on `other`.
#[derive(Default)]
struct Picked {
    values: Option<Vec<String>>,
    note: Option<String>,
}

fn control_item(
    state: &ConsoleState,
    id: &str,
    kind: InboxKind,
    (path, control): (&str, &str),
    picked: Picked,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    let Picked { values, note } = picked;
    record_path(path)?;
    if control.is_empty() {
        return Err(Error::invalid_input("the control id is empty"));
    }
    let body = note.unwrap_or_else(|| {
        values
            .as_ref()
            .map_or_else(|| control.to_owned(), |values| values.join(", "))
    });
    let item = state.inbox.create(NewItem {
        id: id.to_owned(),
        kind,
        record: path.to_owned(),
        anchor_id: None,
        thread: None,
        control: Some(control.to_owned()),
        values,
        decision: None,
        class: None,
        proposal: None,
        body,
        credential,
    })?;
    Ok(Some(json!({ "item": item.id })))
}

fn press_item(
    state: &ConsoleState,
    id: &str,
    press: &Press,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    control_item(
        state,
        id,
        InboxKind::Press,
        (&press.path, &press.control),
        Picked::default(),
        credential,
    )
}

fn choice_item(
    state: &ConsoleState,
    id: &str,
    choose: &Choose,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    if let Some(note) = &choose.note {
        if note.chars().count() > limits::MAX_CHOOSE_NOTE_CHARS {
            return Err(Error::invalid_input(format!(
                "the note is over {} characters",
                limits::MAX_CHOOSE_NOTE_CHARS
            )));
        }
        if !choose.values.iter().any(|value| value == OTHER) {
            return Err(Error::invalid_input("a note goes with the value other"));
        }
    }
    control_item(
        state,
        id,
        InboxKind::Choice,
        (&choose.path, &choose.control),
        Picked {
            values: Some(choose.values.clone()),
            note: choose.note.clone(),
        },
        credential,
    )
}

/// Why the answer function wrote nothing, as the console's error.
fn answer_failed(error: AnswerError) -> Error {
    match error {
        AnswerError::Refused { why, fix } => Error::policy(why).with_hint(fix),
        AnswerError::NotWitnessed(why) => Error::policy(why),
        AnswerError::Store(error) => Error::unavailable(error.to_string()),
    }
}

/// `decision.answer`: the queue function takes the credential as it came, so a
/// `link` answer becomes a proposal and a `one_way` record refuses `link` and
/// `paired`. The answer or proposal is announced to the agent as an inbox item
/// named by the action id.
fn decision(
    state: &ConsoleState,
    id: &str,
    answer: &DecisionAnswer,
    credential: Credential,
) -> Result<Option<Value>, Error> {
    let (credential, surface) = match credential {
        Credential::Paired => (QueueCredential::Paired, Surface::Gate),
        // `apply` refused `signed`; the lowest credential is the safe reading of it.
        Credential::Link | Credential::Signed => (QueueCredential::Link, Surface::Console),
    };
    // Room is checked before the write: a refusal then leaves the answer unwritten, and the ack says so.
    state.inbox.check_room(id)?;
    let input = AnswerInput {
        option: answer.option.clone(),
        note: answer.note.clone(),
        credential,
        quote: None,
        signature: None,
        origin: Origin {
            surface,
            server_id: Some(state.config.server_id.clone()),
            epoch: Some(state.config.epoch.clone()),
        },
    };
    let common_dir = &state.config.common_dir;
    let answered =
        queue::answer::answer(common_dir, &answer.decision, &input).map_err(answer_failed)?;
    let question = store::read_queue(common_dir)
        .map_err(|error| Error::unavailable(error.to_string()))?
        .unwrap_or_default()
        .records
        .into_iter()
        .map(|stored| stored.question)
        .find(|question| question.id == answered.id)
        .ok_or_else(|| Error::unavailable("the decision is no longer in the queue"))?;
    let body = match &answer.note {
        Some(note) => format!("{}\n{note}", answer.option),
        None => answer.option.clone(),
    };
    let item = state
        .inbox
        .create(NewItem {
            id: id.to_owned(),
            kind: InboxKind::DecisionAnswer,
            record: question.goal,
            anchor_id: None,
            thread: None,
            control: None,
            values: None,
            decision: Some(answered.id.clone()),
            class: Some(question.class.as_str().to_owned()),
            proposal: answered.proposal.then_some(true),
            body,
            credential: match credential {
                QueueCredential::Paired => Credential::Paired,
                _ => Credential::Link,
            },
        })
        .map_err(|error| {
            Error::unavailable(format!(
                "the answer is stored but its inbox item is not: {}",
                error.message
            ))
            .with_hint("Resend the action.")
        })?;
    Ok(Some(json!({
        "item": item.id,
        "decision": answered.id,
        "state": answered.state.as_str(),
        "proposal": answered.proposal,
    })))
}

/// Sets the given preferences in the user's file; setting a value twice is the same as once.
fn set_prefs(file: Option<&Path>, set: &PrefsSet) -> Result<Option<Value>, Error> {
    let file = file.ok_or_else(|| Error::unavailable("there is no user state directory"))?;
    let prefs = server::store_prefs(file, set)?;
    Ok(Some(serde_json::to_value(prefs)?))
}

/// One ack per action id a reconnecting client has no answer for: `applied`
/// when an effect carries the id, `not_applied` when none does, `unknown`
/// when the stores cannot be read.
pub(super) fn pending(state: &ConsoleState, ids: &[String]) -> Vec<Ack> {
    let known = Known::read(state);
    ids.iter()
        .map(|id| {
            let found = match &known {
                Ok(known) => known.has(state, id),
                Err(error) => Err(error.clone()),
            };
            match found {
                Ok(true) => Ack::applied(id, None),
                Ok(false) => Ack::refused(
                    id,
                    AckOutcome::NotApplied,
                    Error::not_found("the console has no record of this action")
                        .with_hint("Resend it.")
                        .to_object(),
                ),
                Err(error) => Ack::refused(id, AckOutcome::Unknown, error.to_object()),
            }
        })
        .collect()
}

/// The ids the inbox holds: items by id, withdrawals and reassignments by the action that did them.
struct Known(HashSet<String>);

impl Known {
    fn read(state: &ConsoleState) -> Result<Self, Error> {
        let page = state.inbox.list(&InboxFilter {
            state: None,
            limit: usize::MAX,
            cursor: None,
        })?;
        let mut ids = HashSet::new();
        for item in page.items {
            ids.extend(item.action_id);
            ids.insert(item.id);
        }
        Ok(Self(ids))
    }

    fn has(&self, state: &ConsoleState, id: &str) -> Result<bool, Error> {
        if self.0.contains(id) || self.0.contains(&event_id(id)) {
            return Ok(true);
        }
        // Resolve and reopen events have no inbox item; their files carry the id.
        // A comment or reply event without its item is a half-applied action, not an applied one.
        let file = format!("{}.json", event_id(id));
        let root = paths::console_dir(&state.config.common_dir).join("comments");
        let dirs = match std::fs::read_dir(&root) {
            Ok(dirs) => dirs,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => {
                return Err(Error::unavailable(format!(
                    "the comment store is unreadable: {error}"
                )));
            }
        };
        for dir in dirs.flatten() {
            let path = dir.path().join(&file);
            if !path.is_file() {
                continue;
            }
            let event: CommentEvent = runfiles::read_versioned(&path, SCHEMA_VERSION)?;
            if matches!(event.kind, CommentKind::Resolve | CommentKind::Reopen) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
