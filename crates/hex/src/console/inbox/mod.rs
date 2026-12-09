//! The inbox: items of human input, their frames, and the push ladder that
//! hands them to the agent at a natural boundary. The server is the single
//! writer of item state.

use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::sync::Notify;

pub mod card;
mod consent;
pub mod context;
mod frame;

use super::anchor::{ProjectionCache, resolve_indexed};
use super::comments::index_record;
use super::error::Error;
use super::hub::Hub;
use super::hub::ProviderState;
use super::model::SCHEMA_VERSION;
use super::model::{
    AnchorState, CommentEvent, Credential, HookOutput, IdleRung, InboxItem, InboxKind, InboxState,
    Rung,
};
use super::proto::{ServerEvent, Topic};
use super::{Config, LateRung, now_rfc3339, paths, runfiles};

/// Pending items one session may hold.
const MAX_PENDING: usize = 200;
/// Item files of every state one session directory may hold.
const MAX_ITEM_FILES: usize = 1_000;
/// A pending item older than this many days expires.
const EXPIRY_DAYS: i64 = 7;
/// An acknowledged, withdrawn or expired item older than this many days is deleted at start.
const RETENTION_DAYS: i64 = 30;
/// Seconds a client waits after the pending cap answered `rate_limited`.
const RETRY_AFTER_SECONDS: u64 = 60;
/// The newest item schema this reader understands.
const SUPPORTED_VERSION: u32 = 1;
/// The newest comment event schema a frame reads its quote from.
const COMMENT_VERSION: u32 = 1;
/// Items one hook output carries.
const PUSH_ITEMS: usize = 5;
/// Characters one hook output holds, frames and footer together.
const PUSH_CHARS: usize = 9_000;
/// Characters kept back for the footer line.
const FOOTER_RESERVE: usize = 200;
/// Items one session is handed per minute.
const ITEMS_PER_MINUTE: usize = 20;
/// Stops the console blocks in a row.
const MAX_STOP_BLOCKS: u32 = 3;
/// Offers of one item: the hand-off and one redelivery.
const MAX_OFFERS: u32 = 2;
/// Items of the spine floor.
const FLOOR_ITEMS: usize = 5;

/// What creates an inbox item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewItem {
    /// The action id; the item's id and file name.
    pub id: String,
    /// What it carries.
    pub kind: InboxKind,
    /// Repo-relative path of the record.
    pub record: String,
    /// Anchor id the input points at.
    pub anchor_id: Option<String>,
    /// Thread of a comment or reply.
    pub thread: Option<String>,
    /// Control id of a press or choice.
    pub control: Option<String>,
    /// Selected values of a choice.
    pub values: Option<Vec<String>>,
    /// Decision id of a decision answer.
    pub decision: Option<String>,
    /// Class of the answered decision.
    pub class: Option<String>,
    /// True for an unattested proposal.
    pub proposal: Option<bool>,
    /// The text.
    pub body: String,
    /// What vouches for it.
    pub credential: Credential,
}

/// What a frame needs beyond the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameContext {
    /// The console port, for the thread URL.
    pub port: u16,
    /// Where the item's anchor sits now.
    pub anchor_state: Option<AnchorState>,
    /// True when the frame repeats an earlier hand-off.
    pub redelivery: bool,
}

/// Which items a listing returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxFilter {
    /// Only this state; `None` lists every state.
    pub state: Option<InboxState>,
    /// At most this many items.
    pub limit: usize,
    /// Where the previous page ended.
    pub cursor: Option<String>,
}

/// One page of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxPage {
    /// The items.
    pub items: Vec<InboxItem>,
    /// How many items match the filter.
    pub total: u64,
    /// True when more items follow.
    pub truncated: bool,
    /// The cursor of the next page.
    pub next_cursor: Option<String>,
}

/// The outcome of acknowledging items.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AckResult {
    /// Ids moved to `acknowledged`.
    pub acknowledged: Vec<String>,
    /// Ids that name no item.
    pub unknown: Vec<String>,
}

/// The decision state the page counts: only `open` and `proceeded` need the human.
const fn decision_state(state: InboxState) -> &'static str {
    match state {
        InboxState::Pending => "open",
        InboxState::HandedOff => "proceeded",
        InboxState::Acknowledged => "answered",
        InboxState::Expired => "expired",
        InboxState::Withdrawn => "withdrawn",
    }
}

/// True when `stamp` (RFC 3339) lies more than `days` days in the past; an
/// unparsable stamp is never old.
fn older_than(stamp: &str, days: i64) -> bool {
    let Ok(at) = stamp.parse::<jiff::Timestamp>() else {
        return false;
    };
    jiff::Timestamp::now()
        .checked_sub(jiff::SignedDuration::from_hours(24 * days))
        .is_ok_and(|cutoff| at < cutoff)
}

/// The item files of `dir`, unsorted. A file that cannot be read is skipped
/// and logged, so one bad file never hides the others.
fn read_dir_items(dir: &Path) -> Vec<(PathBuf, InboxItem)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        match runfiles::read_versioned::<InboxItem>(&path, SUPPORTED_VERSION) {
            Ok(item) => found.push((path, item)),
            Err(error) => tracing::warn!(%error, "skipping an unreadable inbox file"),
        }
    }
    found
}

/// The entries of `dir` that `keep` accepts, sorted; a missing directory has none.
fn entries_where(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| keep(path))
        .collect();
    found.sort();
    found
}

/// Clears its flag when the `wait` call that owns it returns or is dropped.
struct Live(Arc<AtomicBool>);

impl Drop for Live {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// How many item files `dir` holds.
fn count_items(dir: &Path) -> usize {
    entries_where(dir, |path| {
        path.extension().is_some_and(|ext| ext == "json")
    })
    .len()
}

/// The sub-directories of `dir`, sorted.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    entries_where(dir, Path::is_dir)
}

/// The inbox of one session server.
pub struct Inbox {
    common_dir: PathBuf,
    server_id: String,
    read_only: bool,
    hub: Arc<Hub>,
    /// The bound session id. Held for the whole of every operation, so a
    /// read-modify-write of an item file never interleaves with another.
    session: Mutex<Option<String>>,
    /// Pending items of this server and its session, so a create does not
    /// re-read every file. Every `load` recounts it from disk, which is the
    /// source of truth; a missed update cannot outlive the next read.
    pending: AtomicUsize,
    port: AtomicU16,
    idle_rung: LateRung,
    /// Consecutive stops R3 blocked; any R1 or R2 hand-off resets it.
    stop_blocks: AtomicU32,
    /// When each item of the last minute was handed off.
    handed: Mutex<VecDeque<Instant>>,
    /// Number of the newest `wait` call; an older waiter that sees another number gives up.
    waiter: AtomicU64,
    wake: Notify,
    /// Where a frame finds the record its anchor is resolved in.
    worktree: PathBuf,
    cache: ProjectionCache,
}

/// What an item carries beyond a [`NewItem`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemExtras {
    /// The context envelope, a snapshot made with the item.
    pub context: Option<serde_json::Value>,
    /// The session that verified the input, for a routed item.
    pub routed_from: Option<String>,
}

/// How a `wait` call ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// Deliverable `paired` or `signed` input arrived.
    Items(HookOutput),
    /// The time ran out, or a newer call took over; no items.
    TimedOut,
}

impl fmt::Debug for Inbox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inbox")
            .field("server_id", &self.server_id)
            .field("read_only", &self.read_only)
            .finish_non_exhaustive()
    }
}

impl Inbox {
    /// The inbox of the configured clone, announcing items on `hub`. Items
    /// acknowledged over 30 days ago are deleted first, unless the console
    /// is read-only.
    #[must_use]
    pub fn new(config: &Config, hub: Arc<Hub>) -> Self {
        let inbox = Self {
            common_dir: config.common_dir.clone(),
            server_id: config.server_id.clone(),
            read_only: config.read_only,
            hub,
            session: Mutex::new(None),
            pending: AtomicUsize::new(0),
            port: AtomicU16::new(config.port),
            idle_rung: LateRung::new(config.idle_rung),
            stop_blocks: AtomicU32::new(0),
            handed: Mutex::new(VecDeque::new()),
            waiter: AtomicU64::new(0),
            wake: Notify::new(),
            worktree: config.worktree.clone(),
            cache: ProjectionCache::default(),
        };
        if !inbox.read_only {
            inbox.sweep();
        }
        if let Err(error) = inbox.load(None) {
            tracing::warn!(%error, "the inbox could not count its pending items");
        }
        inbox
    }

    /// One pending item fewer; never below zero, since an item of another
    /// session's directory was never counted.
    fn drop_pending(&self) {
        self.pending
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                Some(n.saturating_sub(1))
            })
            .ok();
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn refuse_read_only(&self) -> Result<(), Error> {
        if self.read_only {
            Err(Error::policy("the console is read-only"))
        } else {
            Ok(())
        }
    }

    /// The directory a new item goes to: the session's once bound.
    fn target_dir(&self, session: Option<&str>) -> Result<PathBuf, Error> {
        match session {
            Some(id) => paths::inbox_dir(&self.common_dir, id),
            None => paths::inbox_unbound_dir(&self.common_dir, &self.server_id),
        }
    }

    /// Every item directory of every session and server.
    fn all_dirs(&self) -> Vec<PathBuf> {
        let root = paths::console_dir(&self.common_dir).join("inbox");
        let mut dirs: Vec<PathBuf> = subdirs(&root)
            .into_iter()
            .filter(|dir| dir.file_name().is_none_or(|name| name != "_unbound"))
            .collect();
        dirs.extend(subdirs(&root.join("_unbound")));
        dirs
    }

    /// Deletes finished items older than the retention window: acknowledged by
    /// their acknowledgement, withdrawn and expired by their creation.
    fn sweep(&self) {
        for dir in self.all_dirs() {
            Self::sweep_dir(&dir);
        }
    }

    fn sweep_dir(dir: &Path) {
        for (path, item) in read_dir_items(dir) {
            let old = match item.state {
                InboxState::Acknowledged => item
                    .acknowledged_at
                    .as_deref()
                    .is_some_and(|at| older_than(at, RETENTION_DAYS)),
                InboxState::Withdrawn | InboxState::Expired => {
                    older_than(&item.created, RETENTION_DAYS)
                }
                InboxState::Pending | InboxState::HandedOff => false,
            };
            if old && let Err(error) = runfiles::remove(&path) {
                tracing::warn!(%error, "the inbox sweep could not delete a file");
            }
        }
    }

    /// Deletes the oldest acknowledged, withdrawn or expired items of `dir`
    /// until one more file fits under [`MAX_ITEM_FILES`].
    fn evict_finished(dir: &Path) {
        let excess = (count_items(dir) + 1).saturating_sub(MAX_ITEM_FILES);
        let mut finished: Vec<_> = read_dir_items(dir)
            .into_iter()
            .filter(|(_, item)| {
                matches!(
                    item.state,
                    InboxState::Acknowledged | InboxState::Withdrawn | InboxState::Expired
                )
            })
            .map(|(path, item)| (item.created.parse::<jiff::Timestamp>().ok(), path))
            .collect();
        finished.sort();
        for (_, path) in finished.into_iter().take(excess) {
            if let Err(error) = runfiles::remove(&path) {
                tracing::warn!(%error, "the inbox could not delete a finished item");
            }
        }
    }

    fn write(&self, path: &Path, item: &InboxItem) -> Result<(), Error> {
        runfiles::replace_json(path, item)?;
        self.announce(item);
        Ok(())
    }

    fn announce(&self, item: &InboxItem) {
        self.hub
            .publish(Topic::Inbox, "", ServerEvent::InboxItem(item.public()));
        if item.kind == InboxKind::DecisionAnswer {
            // The page's needs-you count moves on `decision` events; `state` uses the
            // row words (`open`, `proceeded`, ...) its counter tests.
            self.hub.publish(
                Topic::Inbox,
                "",
                ServerEvent::Decision(json!({
                    "schema_version": SCHEMA_VERSION,
                    "id": item.id,
                    "decision": item.decision,
                    "answer": crate::console::model::excerpt(&item.body),
                    "state": decision_state(item.state),
                })),
            );
        }
    }

    /// This server's items, oldest first, with expiry applied: a pending item
    /// over 7 days old is stored as `expired` (never in read-only mode).
    fn load(&self, session: Option<&str>) -> Result<Vec<(PathBuf, InboxItem)>, Error> {
        let mut dirs = vec![paths::inbox_unbound_dir(&self.common_dir, &self.server_id)?];
        if let Some(id) = session {
            dirs.push(paths::inbox_dir(&self.common_dir, id)?);
        }
        let mut items: Vec<(PathBuf, InboxItem)> =
            dirs.iter().flat_map(|dir| read_dir_items(dir)).collect();
        if !self.read_only {
            for (path, item) in &mut items {
                if item.state == InboxState::Pending && older_than(&item.created, EXPIRY_DAYS) {
                    let mut expired = item.clone();
                    expired.state = InboxState::Expired;
                    match self.write(path, &expired) {
                        Ok(()) => *item = expired,
                        Err(error) => tracing::warn!(%error, "could not expire an inbox item"),
                    }
                }
            }
        }
        items.sort_by(|a, b| (&a.1.created, &a.1.id).cmp(&(&b.1.created, &b.1.id)));
        let pending = items
            .iter()
            .filter(|(_, item)| item.state == InboxState::Pending)
            .count();
        self.pending.store(pending, Ordering::Relaxed);
        Ok(items)
    }

    /// The file and item `id`; `wide` also searches other sessions' directories.
    fn locate(
        &self,
        id: &str,
        session: Option<&str>,
        wide: bool,
    ) -> Result<(PathBuf, InboxItem), Error> {
        let own = self.load(session)?;
        if let Some(hit) = own.into_iter().find(|(_, item)| item.id == id) {
            return Ok(hit);
        }
        if wide {
            for dir in self.all_dirs() {
                if let Some(hit) = read_dir_items(&dir)
                    .into_iter()
                    .find(|(_, item)| item.id == id)
                {
                    return Ok(hit);
                }
            }
        }
        Err(Error::not_found(format!("no inbox item {id}")))
    }

    /// The pending cap and the cap on item files of every state in `dir`.
    fn check_pending(&self, dir: &Path) -> Result<(), Error> {
        Self::check_room_in(self.pending.load(Ordering::Relaxed), dir)
    }

    /// [`Self::check_pending`] for a directory holding `pending` pending items.
    fn check_room_in(pending: usize, dir: &Path) -> Result<(), Error> {
        if pending >= MAX_PENDING {
            return Err(Error::rate_limited(
                format!("{MAX_PENDING} inbox items are pending"),
                RETRY_AFTER_SECONDS,
            ));
        }
        // Withdrawn and expired files outlive the pending count, so cycles of
        // create and withdraw would otherwise grow the directory without bound.
        if count_items(dir) >= MAX_ITEM_FILES {
            Self::sweep_dir(dir);
            // Recent finished items go oldest first: refusing instead would lock
            // the session out until they age past retention, which no retry beats.
            Self::evict_finished(dir);
            if count_items(dir) >= MAX_ITEM_FILES {
                return Err(Error::rate_limited(
                    format!("{MAX_ITEM_FILES} inbox item files are stored"),
                    RETRY_AFTER_SECONDS,
                ));
            }
        }
        Ok(())
    }

    /// Fails as [`Self::create`] would for item `id`, and writes nothing: a
    /// caller that writes another effect first asks here, so a refusal
    /// leaves no half-applied action.
    ///
    /// # Errors
    /// `rate_limited` over 200 pending items or 1,000 stored item files and
    /// `id` not yet stored, `policy` in read-only mode.
    pub fn check_room(&self, id: &str) -> Result<(), Error> {
        self.refuse_read_only()?;
        let guard = self.lock();
        let dir = self.target_dir(guard.as_deref())?;
        if paths::inbox_file(&dir, id)?.is_file() {
            return Ok(());
        }
        self.check_pending(&dir)
    }

    /// Writes a pending item; the file name is the id, so a repeat is a no-op
    /// that returns the stored item.
    ///
    /// # Errors
    /// `rate_limited` over 200 pending items or 1,000 stored item files,
    /// `policy` in read-only mode.
    pub fn create(&self, item: NewItem) -> Result<InboxItem, Error> {
        self.create_with(item, ItemExtras::default())
    }

    /// [`Self::create`] with the context and routing the item carries.
    ///
    /// # Errors
    /// As [`Self::create`].
    pub fn create_with(&self, item: NewItem, extras: ItemExtras) -> Result<InboxItem, Error> {
        self.refuse_read_only()?;
        let guard = self.lock();
        let dir = self.target_dir(guard.as_deref())?;
        let file = paths::inbox_file(&dir, &item.id)?;
        if file.is_file() {
            return runfiles::read_versioned::<InboxItem>(&file, SUPPORTED_VERSION).map_err(
                |error| Error::unavailable(format!("the inbox item is unreadable: {error}")),
            );
        }
        self.check_pending(&dir)?;
        let created = Self::pending_item(item, extras);
        runfiles::create_json(&file, &created)?;
        self.pending.fetch_add(1, Ordering::Relaxed);
        self.announce(&created);
        Ok(created)
    }

    fn pending_item(item: NewItem, extras: ItemExtras) -> InboxItem {
        InboxItem {
            schema_version: SUPPORTED_VERSION,
            id: item.id,
            kind: item.kind,
            record: item.record,
            anchor_id: item.anchor_id,
            thread: item.thread,
            control: item.control,
            values: item.values,
            decision: item.decision,
            class: item.class,
            proposal: item.proposal,
            body: item.body,
            credential: item.credential,
            created: now_rfc3339(),
            state: InboxState::Pending,
            handed_off_at: None,
            rung: None,
            offers: 0,
            acknowledged_at: None,
            action_id: None,
            context: extras.context,
            routed_from: extras.routed_from,
            anchor_state: None,
        }
    }

    /// Fails as [`Self::create_routed`] would for item `id` in `session`'s
    /// directory, and writes nothing, so a refusal leaves no half-applied action.
    ///
    /// # Errors
    /// `rate_limited` when `session` holds 200 pending items or 1,000 item
    /// files and `id` is not stored there, `policy` in read-only mode.
    pub fn check_room_for(&self, session: &str, id: &str) -> Result<(), Error> {
        self.refuse_read_only()?;
        let guard = self.lock();
        if guard.as_deref() == Some(session) {
            drop(guard);
            return self.check_room(id);
        }
        let dir = paths::inbox_dir(&self.common_dir, session)?;
        if paths::inbox_file(&dir, id)?.is_file() {
            return Ok(());
        }
        Self::check_room_in(Self::pending_in(&dir), &dir)
    }

    fn pending_in(dir: &Path) -> usize {
        read_dir_items(dir)
            .iter()
            .filter(|(_, item)| item.state == InboxState::Pending)
            .count()
    }

    /// Writes a pending item into another session's directory with `O_EXCL`,
    /// never replacing a file. This server's pending count and subscribers
    /// do not see it: it is the target's. A repeat returns the stored item.
    ///
    /// # Errors
    /// As [`Self::check_room_for`].
    pub fn create_routed(
        &self,
        session: &str,
        item: NewItem,
        extras: ItemExtras,
    ) -> Result<InboxItem, Error> {
        self.refuse_read_only()?;
        let guard = self.lock();
        if guard.as_deref() == Some(session) {
            drop(guard);
            return self.create_with(item, extras);
        }
        let dir = paths::inbox_dir(&self.common_dir, session)?;
        let file = paths::inbox_file(&dir, &item.id)?;
        if file.is_file() {
            return runfiles::read_versioned::<InboxItem>(&file, SUPPORTED_VERSION).map_err(
                |error| Error::unavailable(format!("the inbox item is unreadable: {error}")),
            );
        }
        Self::check_room_in(Self::pending_in(&dir), &dir)?;
        let created = Self::pending_item(item, extras);
        runfiles::create_json(&file, &created)?;
        Ok(created)
    }

    /// Moves the items waiting for a session under `session_id`. Read-only
    /// mode records the session and moves nothing.
    ///
    /// # Errors
    /// `unavailable` when the run files cannot be moved.
    pub fn bind(&self, session_id: &str) -> Result<(), Error> {
        let target = paths::inbox_dir(&self.common_dir, session_id)?;
        let unbound = paths::inbox_unbound_dir(&self.common_dir, &self.server_id)?;
        let mut guard = self.lock();
        *guard = Some(session_id.to_owned());
        if !self.read_only {
            let moved = (|| -> Result<(), Error> {
                let waiting = entries_where(&unbound, |path| {
                    path.extension().is_some_and(|ext| ext == "json")
                });
                if waiting.is_empty() {
                    return Ok(());
                }
                runfiles::ensure_dir(&target)?;
                for path in waiting {
                    if let Some(name) = path.file_name() {
                        std::fs::rename(&path, target.join(name))?;
                    }
                }
                Ok(())
            })();
            moved.map_err(|error| {
                Error::unavailable(format!("the inbox items could not be moved: {error}"))
            })?;
            // A directory that still holds files or is already gone stays; that is harmless.
            std::fs::remove_dir(&unbound).ok();
        }
        self.load(guard.as_deref())?;
        Ok(())
    }

    /// Lists items oldest first.
    ///
    /// # Errors
    /// `unavailable` when the store is unreadable, `invalid_input` for an unknown cursor.
    pub fn list(&self, filter: &InboxFilter) -> Result<InboxPage, Error> {
        let guard = self.lock();
        let all = self.load(guard.as_deref())?;
        let start = match &filter.cursor {
            None => 0,
            Some(cursor) => all
                .iter()
                .position(|(_, item)| item.id == *cursor)
                .map(|at| at + 1)
                .ok_or_else(|| Error::invalid_input("the cursor names no inbox item"))?,
        };
        let matching: Vec<(usize, InboxItem)> = all
            .into_iter()
            .enumerate()
            .filter(|(_, (_, item))| filter.state.is_none_or(|state| item.state == state))
            .map(|(at, (_, item))| (at, item))
            .collect();
        let total = matching.len();
        let after: Vec<InboxItem> = matching
            .into_iter()
            .filter(|(at, _)| *at >= start)
            .map(|(_, item)| item)
            .collect();
        let limit = filter.limit.max(1);
        let truncated = after.len() > limit;
        let items: Vec<InboxItem> = after.into_iter().take(limit).collect();
        let next_cursor = if truncated {
            items.last().map(|item| item.id.clone())
        } else {
            None
        };
        Ok(InboxPage {
            items,
            total: u64::try_from(total).unwrap_or(u64::MAX),
            truncated,
            next_cursor,
        })
    }

    /// One item by id.
    ///
    /// # Errors
    /// `not_found` for an unknown id.
    pub fn get(&self, id: &str) -> Result<InboxItem, Error> {
        let guard = self.lock();
        self.locate(id, guard.as_deref(), false)
            .map(|(_, item)| item)
    }

    /// The quote of a comment item: the exact text its root comment event
    /// anchors, the only place the record text is kept.
    fn root_quote(&self, item: &InboxItem) -> Option<String> {
        self.root_anchor(item).map(|anchor| anchor.quote.exact)
    }

    /// The anchor of the root comment event of a comment item.
    fn root_anchor(&self, item: &InboxItem) -> Option<super::model::Anchor> {
        if item.kind != InboxKind::Comment {
            return None;
        }
        let path = paths::comment_file(&self.common_dir, &item.record, &item.id).ok()?;
        let event = runfiles::read_versioned::<CommentEvent>(&path, COMMENT_VERSION).ok()?;
        event.anchor
    }

    /// Where the anchor of `item` sits in the record now, with the context
    /// block of the item. `None` for an item made without a context.
    fn placement(&self, item: &InboxItem) -> Option<frame::Placed> {
        let envelope: context::Envelope = serde_json::from_value(item.context.clone()?).ok()?;
        let anchor = self.root_anchor(item)?;
        let now = index_record(&self.cache, &self.worktree, &item.record)
            .ok()
            .map(|(rev, indexed)| {
                let mut resolved = resolve_indexed(&anchor, &indexed);
                if let Some(own) = span_lines(&anchor, &resolved, &indexed) {
                    resolved.lines = Some(own);
                }
                (rev, resolved)
            });
        let state = now
            .as_ref()
            .map_or(AnchorState::Orphaned, |(_, resolved)| resolved.state);
        let moved = now
            .as_ref()
            .filter(|(rev, _)| *rev != envelope.rev)
            .map(|(rev, resolved)| (frame::anchor_word(resolved.state), rev.as_str()));
        let (block, _) = context::block_lines(
            &envelope,
            &context::Now {
                moved,
                routed_from: item.routed_from.as_deref(),
            },
            &item.id,
        );
        Some(frame::Placed {
            state,
            lines: now
                .as_ref()
                .filter(|(_, resolved)| resolved.state != AnchorState::Orphaned)
                .and_then(|(_, resolved)| resolved.lines),
            rev12: envelope.rev.chars().take(12).collect(),
            whole: envelope.element.as_ref().is_none_or(|el| el.whole),
            block,
        })
    }

    /// The frame of `item`: the text the agent receives. Quote and body sit
    /// in blocks fenced by a fresh nonce, escaped so they cannot close it.
    #[must_use]
    pub fn frame(&self, item: &InboxItem, ctx: &FrameContext) -> String {
        let consent = consent::read(&self.common_dir, item);
        frame::render(
            item,
            ctx,
            self.root_quote(item).as_deref(),
            consent.as_ref(),
            self.placement(item).as_ref(),
            &frame::nonce(),
        )
    }

    /// Moves pending and handed-off items to `acknowledged`. A withdrawn or
    /// expired item is neither acknowledged nor reported unknown.
    ///
    /// # Errors
    /// `policy` in read-only mode.
    pub fn ack(&self, ids: &[String]) -> Result<AckResult, Error> {
        self.refuse_read_only()?;
        let guard = self.lock();
        let items = self.load(guard.as_deref())?;
        let mut result = AckResult::default();
        for id in ids {
            if result.acknowledged.contains(id) || result.unknown.contains(id) {
                continue;
            }
            let Some((path, item)) = items.iter().find(|(_, stored)| stored.id == *id) else {
                result.unknown.push(id.clone());
                continue;
            };
            match item.state {
                InboxState::Pending | InboxState::HandedOff => {
                    let mut next = item.clone();
                    next.state = InboxState::Acknowledged;
                    next.acknowledged_at = Some(now_rfc3339());
                    self.write(path, &next)?;
                    if item.state == InboxState::Pending {
                        self.drop_pending();
                    }
                    result.acknowledged.push(id.clone());
                }
                InboxState::Acknowledged => result.acknowledged.push(id.clone()),
                InboxState::Withdrawn | InboxState::Expired => {}
            }
        }
        Ok(result)
    }

    /// Takes a pending item back. A repeat of a withdrawal returns the
    /// withdrawn item unchanged. `action_id` must be a safe file-name part
    /// and is stored on the item.
    ///
    /// # Errors
    /// `conflict` once the item was handed off, `not_found` for an unknown id,
    /// `policy` in read-only mode.
    pub fn withdraw(&self, id: &str, action_id: &str) -> Result<InboxItem, Error> {
        self.refuse_read_only()?;
        if !paths::is_safe_component(action_id) {
            return Err(Error::invalid_input(
                "action id is not a valid file name part",
            ));
        }
        let guard = self.lock();
        let (path, item) = self.locate(id, guard.as_deref(), true)?;
        match item.state {
            InboxState::Withdrawn => Ok(item),
            InboxState::Pending => {
                let mut next = item;
                next.state = InboxState::Withdrawn;
                next.action_id = Some(action_id.to_owned());
                self.write(&path, &next)?;
                self.drop_pending();
                Ok(next)
            }
            state => Err(Error::conflict(format!(
                "inbox item {id} is {state:?} and cannot be withdrawn"
            ))),
        }
    }

    /// Moves a pending item to another session. A repeat that finds the item
    /// already there returns it unchanged.
    ///
    /// # Errors
    /// `conflict` once the item was handed off, `not_found` for an unknown id,
    /// `policy` in read-only mode.
    pub fn reassign(&self, id: &str, session: &str, action_id: &str) -> Result<InboxItem, Error> {
        self.refuse_read_only()?;
        if !paths::is_safe_component(action_id) {
            return Err(Error::invalid_input(
                "action id is not a valid file name part",
            ));
        }
        let target = paths::inbox_dir(&self.common_dir, session)?;
        let guard = self.lock();
        let (path, item) = self.locate(id, guard.as_deref(), true)?;
        if item.state != InboxState::Pending {
            return Err(Error::conflict(format!(
                "inbox item {id} is {:?} and cannot be reassigned",
                item.state
            )));
        }
        if path.parent() == Some(target.as_path()) {
            return Ok(item);
        }
        runfiles::ensure_dir(&target)?;
        let moved = paths::inbox_file(&target, &item.id)?;
        std::fs::rename(&path, &moved)?;
        let mut next = item;
        next.action_id = Some(action_id.to_owned());
        self.write(&moved, &next)?;
        self.load(guard.as_deref())?;
        Ok(next)
    }

    /// Moves a pending item of this session's inbox to another session's, as
    /// a routed item verified by `routed_from`. The target file is created
    /// `O_EXCL` first, so an item of the same id there is a `conflict` and
    /// stays; a repeat that finds the moved item returns it.
    ///
    /// # Errors
    /// `conflict` for an item that is not pending or a clash in the target,
    /// `not_found` for an id not in this inbox, `rate_limited` as
    /// [`Self::check_room_for`], `policy` in read-only mode.
    pub fn reassign_routed(
        &self,
        id: &str,
        session: &str,
        action_id: &str,
        routed_from: &str,
    ) -> Result<InboxItem, Error> {
        self.refuse_read_only()?;
        if !paths::is_safe_component(action_id) {
            return Err(Error::invalid_input(
                "action id is not a valid file name part",
            ));
        }
        let guard = self.lock();
        let target = paths::inbox_dir(&self.common_dir, session)?;
        let moved = paths::inbox_file(&target, id)?;
        let (path, item) = match self.locate(id, guard.as_deref(), false) {
            Ok(found) => found,
            Err(error) => {
                // A repeat: the item left this inbox on the first call.
                return runfiles::read_versioned::<InboxItem>(&moved, SUPPORTED_VERSION)
                    .ok()
                    .filter(|stored| stored.action_id.as_deref() == Some(action_id))
                    .ok_or(error);
            }
        };
        if item.state != InboxState::Pending {
            return Err(Error::conflict(format!(
                "inbox item {id} is {:?} and cannot be reassigned",
                item.state
            )));
        }
        Self::check_room_in(Self::pending_in(&target), &target)?;
        let mut next = item;
        next.routed_from = Some(routed_from.to_owned());
        next.action_id = Some(action_id.to_owned());
        runfiles::create_json(&moved, &next)?;
        runfiles::remove(&path)?;
        self.drop_pending();
        self.load(guard.as_deref())?;
        Ok(next)
    }

    /// Records the port the server bound, for the thread URL in frames.
    pub fn set_port(&self, port: u16) {
        self.port.store(port, Ordering::Relaxed);
    }

    /// Binds the idle rung once the client's version is known; a second call changes nothing.
    pub fn bind_idle_rung(&self, rung: IdleRung) {
        self.idle_rung.bind(rung);
    }

    fn frame_for(&self, item: &InboxItem, redelivery: bool) -> String {
        let ctx = FrameContext {
            port: self.port.load(Ordering::Relaxed),
            anchor_state: None,
            redelivery,
        };
        self.frame(item, &ctx)
    }

    /// Whether `item` may go out at `rung`, and if so whether as a redelivery.
    /// `paired` and `signed` input alone may block a stop or wake an idle agent,
    /// except a routed item: the receiving session did not verify it, so it
    /// rides the `link` rungs R1 and R2.
    /// `link_wakes` lets a non-routed `link` item through at R4: the `hex_console_wait` call
    /// is the agent's own request for input, and the console's answers are all `link`.
    fn offerable(item: &InboxItem, rung: Rung, link_wakes: bool) -> Option<bool> {
        let attested = item.credential != Credential::Link && item.routed_from.is_none();
        let waited = link_wakes && rung == Rung::R4 && item.routed_from.is_none();
        match item.state {
            InboxState::Pending if attested || waited || matches!(rung, Rung::R1 | Rung::R2) => {
                Some(false)
            }
            InboxState::HandedOff
                if item.offers < MAX_OFFERS && matches!(rung, Rung::R1 | Rung::R2) =>
            {
                Some(true)
            }
            _ => None,
        }
    }

    /// Room left in the per-minute allowance; prunes entries older than a minute.
    fn minute_room(&self) -> usize {
        let mut handed = self.handed.lock().unwrap_or_else(PoisonError::into_inner);
        let cutoff = Instant::now().checked_sub(Duration::from_secs(60));
        while cutoff.is_some_and(|cutoff| handed.front().is_some_and(|at| *at < cutoff)) {
            handed.pop_front();
        }
        ITEMS_PER_MINUTE.saturating_sub(handed.len())
    }

    /// The hook output for `rung`, carrying frames for pending items within
    /// the push budget, or `None`. A non-empty `agent_id` hands off nothing.
    /// The output's context carries no event name; the caller sets it.
    /// An unacknowledged item is offered once more at R1 or R2; R3 blocks at
    /// most three stops in a row; R4 exists only when an idle rung is built.
    #[must_use]
    pub fn hand_off(&self, rung: Rung, agent_id: &str) -> Option<HookOutput> {
        self.hand_off_as(rung, agent_id, false)
    }

    fn hand_off_as(&self, rung: Rung, agent_id: &str, link_wakes: bool) -> Option<HookOutput> {
        if !agent_id.is_empty()
            || self.read_only
            || rung == Rung::Floor
            || (rung == Rung::R4 && self.idle_rung.get() == IdleRung::None)
        {
            return None;
        }
        let guard = self.lock();
        if matches!(rung, Rung::R1 | Rung::R2) {
            self.stop_blocks.store(0, Ordering::Relaxed);
        }
        if rung == Rung::R3 && self.stop_blocks.load(Ordering::Relaxed) >= MAX_STOP_BLOCKS {
            return None;
        }
        let items = match self.load(guard.as_deref()) {
            Ok(items) => items,
            Err(error) => {
                tracing::warn!(%error, "the inbox could not be read for a hand-off");
                return None;
            }
        };
        let eligible: Vec<(&PathBuf, &InboxItem, bool)> = items
            .iter()
            .filter_map(|(path, item)| {
                Self::offerable(item, rung, link_wakes).map(|re| (path, item, re))
            })
            .collect();
        let room = self.minute_room().min(PUSH_ITEMS);
        let mut frames = Vec::new();
        let mut used = 0;
        for (path, item, redelivery) in &eligible {
            if frames.len() >= room {
                break;
            }
            let frame = self.frame_for(item, *redelivery);
            let size = frame.chars().count() + 2;
            if !frames.is_empty() && used + size > PUSH_CHARS - FOOTER_RESERVE {
                break;
            }
            let mut next = (*item).clone();
            next.state = InboxState::HandedOff;
            next.handed_off_at = Some(now_rfc3339());
            next.rung = Some(rung);
            next.offers += 1;
            next.anchor_state = self.placement(item).map(|placed| placed.state);
            if let Err(error) = self.write(path, &next) {
                tracing::warn!(%error, "could not stamp a handed-off inbox item");
                continue;
            }
            if item.state == InboxState::Pending {
                self.drop_pending();
            }
            self.handed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(Instant::now());
            used += size;
            frames.push(frame);
        }
        if rung == Rung::R3 {
            if frames.is_empty() {
                self.stop_blocks.store(0, Ordering::Relaxed);
            } else {
                self.stop_blocks.fetch_add(1, Ordering::Relaxed);
            }
        }
        if frames.is_empty() {
            return None;
        }
        let mut text = frames.join("\n\n");
        let left = eligible.len() - frames.len();
        if left > 0 {
            text = format!(
                "{text}\n\n{left} more inbox item(s) wait; they arrive at the next tool call or prompt."
            );
        }
        Some(if rung == Rung::R3 {
            HookOutput::block(text)
        } else {
            HookOutput::from_value(json!({ "hookSpecificOutput": { "additionalContext": text } }))
        })
    }

    /// Frames of up to five pending items, for the spine's `console` key.
    /// Nothing is handed off or stamped.
    #[must_use]
    pub fn pending_frames_for_worktree(&self) -> Vec<String> {
        let guard = self.lock();
        let items = match self.load(guard.as_deref()) {
            Ok(items) => items,
            Err(error) => {
                tracing::warn!(%error, "the inbox could not be read for the spine floor");
                return Vec::new();
            }
        };
        items
            .iter()
            .filter(|(_, item)| item.state == InboxState::Pending)
            .take(FLOOR_ITEMS)
            .map(|(_, item)| self.frame_for(item, false))
            .collect()
    }

    /// Blocks until `paired` or `signed` input can go out at the idle rung,
    /// or `timeout` passes. One waiter holds the session: a newer call makes
    /// an older one return `TimedOut` with no items. The run files are read on
    /// the blocking pool, so the runtime's two workers keep serving sockets.
    pub async fn wait(self: &Arc<Self>, timeout: Duration) -> Wait {
        let mine = self.waiter.fetch_add(1, Ordering::SeqCst) + 1;
        let live = Live(Arc::new(AtomicBool::new(true)));
        self.wake.notify_waiters();
        let mut events = self.hub.subscribe(Topic::Inbox, "");
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            // Registered before the checks, so a newer call or event in between is not missed.
            let mut woken = std::pin::pin!(self.wake.notified());
            woken.as_mut().enable();
            if self.waiter.load(Ordering::SeqCst) != mine {
                return Wait::TimedOut;
            }
            let inbox = Arc::clone(self);
            let alive = Arc::clone(&live.0);
            match tokio::task::spawn_blocking(move || inbox.idle_hand_off(mine, &alive)).await {
                Ok(Some(output)) => return Wait::Items(output),
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, "the idle hand-off task failed");
                    return Wait::TimedOut;
                }
            }
            tokio::select! {
                () = &mut woken => {}
                _ = events.recv() => {}
                () = tokio::time::sleep_until(deadline) => return Wait::TimedOut,
            }
        }
    }

    /// The idle hand-off of waiter `mine`. The blocking task outlives a
    /// superseded or dropped `wait`, so it checks both first: handing off
    /// then would send the items to a response nobody reads.
    fn idle_hand_off(&self, mine: u64, live: &AtomicBool) -> Option<HookOutput> {
        if !live.load(Ordering::SeqCst) || self.waiter.load(Ordering::SeqCst) != mine {
            return None;
        }
        self.hand_off_as(Rung::R4, "", true)
    }

    /// Registers this inbox as the snapshot provider of the inbox topic.
    pub fn register_snapshot(self: &Arc<Self>) {
        let inbox: Weak<Self> = Arc::downgrade(self);
        self.hub.register_snapshot(
            Topic::Inbox,
            Arc::new(move |_key| {
                let inbox = inbox
                    .upgrade()
                    .ok_or_else(|| Error::unavailable("the inbox is gone"))?;
                let page = inbox.list(&InboxFilter {
                    state: None,
                    limit: usize::MAX,
                    cursor: None,
                })?;
                let items: Vec<_> = page.items.iter().map(InboxItem::public).collect();
                let state = serde_json::to_value(items)
                    .map_err(|error| Error::unavailable(format!("inbox state: {error}")))?;
                Ok(ProviderState {
                    rev: inbox.hub.rev(Topic::Inbox, ""),
                    state: json!({ "items": state }),
                })
            }),
        );
    }
}

/// The lines of a selection inside a code part, counted from the part's own
/// first row (the line input's numbers); `None` for any other anchor.
fn span_lines(
    anchor: &super::model::Anchor,
    resolved: &super::anchor::Resolved,
    indexed: &super::anchor::Indexed,
) -> Option<(usize, usize)> {
    let stored = anchor.part.as_ref().filter(|part| !part.whole)?;
    if !matches!(stored.kind.as_str(), "code" | "tree") || resolved.state == AnchorState::Orphaned {
        return None;
    }
    let block = resolved.block.as_deref()?;
    let text: Vec<u16> = indexed
        .projection
        .blocks
        .iter()
        .find(|b| b.key == block)?
        .text
        .encode_utf16()
        .collect();
    // A block can hold more than one fence: rows count from the host part.
    let host = indexed.part(resolved.part.as_deref().unwrap_or(&stored.key))?;
    let from = usize::try_from(host.offset()?).ok()?;
    let (start, end) = (
        usize::try_from(resolved.start).ok()?,
        usize::try_from(resolved.end).ok()?,
    );
    let span = text.get(start..end.min(text.len()))?;
    let breaks = |units: &[u16]| units.iter().filter(|&&u| u == u16::from(b'\n')).count();
    let first = breaks(text.get(from..start)?) + 1;
    let inner = breaks(span) - usize::from(span.last() == Some(&u16::from(b'\n')));
    Some((first, first + inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inbox(read_only: bool) -> (tempfile::TempDir, Inbox) {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut config = Config::new(dir.path(), dir.path());
        config.read_only = read_only;
        let inbox = Inbox::new(&config, Arc::new(Hub::new()));
        (dir, inbox)
    }

    fn item(id: &str) -> NewItem {
        NewItem {
            id: id.to_owned(),
            kind: InboxKind::Comment,
            record: "docs/plan.md".to_owned(),
            anchor_id: None,
            thread: None,
            control: None,
            values: None,
            decision: None,
            class: None,
            proposal: None,
            body: "body".to_owned(),
            credential: Credential::Paired,
        }
    }

    /// The lines `span_lines` reports for the first occurrence of `needle` inside
    /// the `nth` code part of `source`.
    fn lines_of(source: &str, nth: usize, needle: &str) -> Option<(usize, usize)> {
        use super::super::anchor::{Resolved, anchor_part, index};
        use super::super::model::{Anchor, Pos, Quote};
        use super::super::render::{RenderCtx, render_record};
        let indexed = index(&render_record(source, &RenderCtx::new("docs/x.md")), "rev");
        let host = indexed
            .parts
            .iter()
            .filter(|entry| entry.kind == "code")
            .nth(nth)?;
        let text = &indexed
            .projection
            .blocks
            .iter()
            .find(|block| block.key == host.block)?
            .text;
        let at = text.find(needle)?;
        let units = |s: Option<&str>| u32::try_from(s?.encode_utf16().count()).ok();
        let (start, end) = (
            units(text.get(..at))?,
            units(text.get(..at + needle.len()))?,
        );
        let anchor = Anchor {
            rev: "rev".to_owned(),
            proj_version: super::super::model::PROJ_VERSION,
            block: host.block.clone(),
            quote: Quote {
                exact: needle.to_owned(),
                prefix: String::new(),
                suffix: String::new(),
            },
            pos: Pos { start, end },
            part: Some(anchor_part(&indexed.parts, host, false)),
        };
        let resolved = Resolved {
            state: AnchorState::Anchored,
            block: Some(host.block.clone()),
            start,
            end,
            part: Some(host.key.clone()),
            lines: None,
        };
        span_lines(&anchor, &resolved, &indexed)
    }

    #[test]
    fn span_lines_count_from_the_fence_not_the_block() {
        let two =
            "# T\n\n- item\n\n  ```text\n  a1\n  a2\n  ```\n\n  ```text\n  b1\n  b2\n  b3\n  ```\n";
        assert_eq!(
            lines_of(two, 1, "b2"),
            Some((2, 2)),
            "second fence in a list item"
        );
        assert_eq!(lines_of(two, 0, "a2"), Some((2, 2)));
        let quoted = "# T\n\n> ```text\n> a1\n> ```\n>\n> ```text\n> b1\n> b2\n> ```\n";
        assert_eq!(
            lines_of(quoted, 1, "b2"),
            Some((2, 2)),
            "second fence in a quote"
        );
    }

    #[test]
    fn span_lines_count_utf16_and_the_block_end() {
        let wide = "# T\n\n```text\ncaf\u{e9}\n\u{1f600} smile\nthree\nlast\n```\n";
        assert_eq!(
            lines_of(wide, 0, "three"),
            Some((3, 3)),
            "after an accent and an emoji"
        );
        assert_eq!(lines_of(wide, 0, "smile\nthree"), Some((2, 3)));
        assert_eq!(
            lines_of(wide, 0, "last\n"),
            Some((4, 4)),
            "span with its final newline"
        );
        let no_newline = "# T\n\n```text\none\ntwo\n```\n";
        assert_eq!(
            lines_of(no_newline, 0, "two"),
            Some((2, 2)),
            "span at the block end"
        );
    }

    fn answer_frame(decision: Option<&str>, class: Option<&str>, proposal: Option<bool>) -> String {
        let (_dir, inbox) = inbox(false);
        let mut new = item("d1");
        new.kind = InboxKind::DecisionAnswer;
        new.decision = decision.map(str::to_owned);
        new.class = class.map(str::to_owned);
        new.proposal = proposal;
        let created = inbox.create(new).expect("create");
        let ctx = FrameContext {
            port: 1,
            anchor_state: None,
            redelivery: false,
        };
        inbox.frame(&created, &ctx)
    }

    #[test]
    fn a_decision_answer_frame_prints_each_field_only_when_set() {
        let bare = answer_frame(None, None, None);
        assert!(
            !bare.contains("Decision:") && !bare.contains("proposal="),
            "{bare}"
        );
        let id_only = answer_frame(Some("d-1"), None, None);
        assert!(id_only.lines().any(|l| l == "Decision: d-1"), "{id_only}");
        let full = answer_frame(Some("d-1"), Some("one_way"), Some(true));
        assert!(
            full.lines().any(|l| l == "Decision: d-1 (one_way)"),
            "{full}"
        );
        assert!(
            full.lines().next().unwrap().contains(" proposal=true"),
            "{full}"
        );
        let no = answer_frame(Some("d-1"), None, Some(false));
        assert!(!no.contains("proposal="), "{no}");
    }

    #[test]
    fn a_choice_with_many_values_keeps_its_fence_and_footer_within_the_push_cap() {
        let (_dir, inbox) = inbox(false);
        let mut new = item("k1");
        new.kind = InboxKind::Choice;
        new.control = Some("pick".to_owned());
        new.values = Some(
            (0..400)
                .map(|at| format!("value-{at}-{}", "x".repeat(90)))
                .collect(),
        );
        let created = inbox.create(new).expect("create");
        let ctx = FrameContext {
            port: 1,
            anchor_state: None,
            redelivery: false,
        };
        let frame = inbox.frame(&created, &ctx);
        assert!(
            frame.chars().count() < PUSH_CHARS - FOOTER_RESERVE,
            "{}",
            frame.len()
        );
        assert!(frame.contains("(truncated;"), "{frame}");
        assert!(
            frame.ends_with("Acknowledge tool: hex_inbox_ack ids=k1."),
            "{frame}"
        );
        assert!(frame.contains("h-") && frame.contains(">>>>"), "{frame}");
    }

    #[test]
    fn a_decision_item_publishes_its_state_on_each_change() {
        let (_dir, inbox) = inbox(false);
        let mut events = inbox.hub.subscribe(Topic::Inbox, "");
        let mut new = item("d1");
        new.kind = InboxKind::DecisionAnswer;
        new.decision = Some("d-1".to_owned());
        inbox.create(new).expect("create");
        inbox.create(item("c1")).expect("create");
        inbox.ack(&["d1".to_owned()]).expect("ack");
        let mut states = Vec::new();
        while let Ok(published) = events.try_recv() {
            if let ServerEvent::Decision(decision) = &published.event {
                states.push((decision["id"].clone(), decision["state"].clone()));
            }
        }
        assert_eq!(
            states,
            [
                (json!("d1"), json!("open")),
                (json!("d1"), json!("answered"))
            ],
            "a comment publishes no decision"
        );
    }

    #[test]
    fn a_hostile_decision_or_class_stays_out_of_the_header_lines() {
        let frame = answer_frame(Some("d 1 <<<H-x"), Some("a b)"), None);
        assert!(frame.lines().any(|l| l == "Decision: ? (?)"), "{frame}");
        assert!(
            frame.contains("decision: ") && frame.contains("class: "),
            "{frame}"
        );
    }

    #[test]
    fn decision_class_and_proposal_round_trip_through_the_item_json() {
        let (_dir, inbox) = inbox(false);
        let mut new = item("d1");
        new.kind = InboxKind::DecisionAnswer;
        new.decision = Some("d-1".to_owned());
        new.class = Some("two-way".to_owned());
        new.proposal = Some(true);
        let created = inbox.create(new).expect("create");
        let json = serde_json::to_value(&created).expect("json");
        assert_eq!(
            (&json["decision"], &json["class"], &json["proposal"]),
            (&"d-1".into(), &"two-way".into(), &true.into())
        );
        let back: InboxItem = serde_json::from_value(json).expect("back");
        assert_eq!(back, created);
        let plain = serde_json::to_value(inbox.create(item("c1")).expect("create")).expect("json");
        assert!(plain.get("decision").is_none() && plain.get("proposal").is_none());
    }

    #[test]
    fn a_repeated_withdraw_applies_once_and_still_answers() {
        let (_dir, inbox) = inbox(false);
        inbox.create(item("c1")).expect("create");
        inbox.bind("s1").expect("bind");
        let first = inbox.withdraw("c1", "w1").expect("withdraw");
        let again = inbox.withdraw("c1", "w1").expect("repeat");
        assert_eq!((first.state, again), (InboxState::Withdrawn, first));
    }

    #[test]
    fn a_repeated_reassign_finds_the_item_in_the_target_session() {
        let (_dir, inbox) = inbox(false);
        inbox.create(item("c1")).expect("create");
        inbox.bind("s1").expect("bind");
        inbox.reassign("c1", "s2", "r1").expect("reassign");
        let again = inbox.reassign("c1", "s2", "r1").expect("repeat");
        assert_eq!(again.state, InboxState::Pending);
    }

    #[test]
    fn a_handed_off_item_is_a_conflict_to_withdraw_or_reassign() {
        let (_dir, inbox) = inbox(false);
        inbox.create(item("c1")).expect("create");
        inbox.bind("s1").expect("bind");
        let (path, mut stored) = inbox.locate("c1", Some("s1"), false).expect("locate");
        stored.state = InboxState::HandedOff;
        inbox.write(&path, &stored).expect("write");
        let withdraw = inbox.withdraw("c1", "w1").expect_err("conflict");
        let reassign = inbox.reassign("c1", "s2", "r1").expect_err("conflict");
        assert_eq!(
            (withdraw.class, reassign.class),
            (
                super::super::error::ErrorClass::Conflict,
                super::super::error::ErrorClass::Conflict
            )
        );
    }

    #[test]
    fn read_only_mode_refuses_withdraw_and_reassign() {
        let (_dir, inbox) = inbox(true);
        let class = |error: Error| error.class;
        assert_eq!(
            (
                class(inbox.withdraw("c1", "w1").expect_err("policy")),
                class(inbox.reassign("c1", "s2", "r1").expect_err("policy")),
            ),
            (
                super::super::error::ErrorClass::Policy,
                super::super::error::ErrorClass::Policy
            )
        );
    }

    #[test]
    fn a_pending_item_over_seven_days_old_expires_on_read() {
        let (dir, inbox) = inbox(false);
        let mut old = inbox.create(item("c1")).expect("create");
        let path = paths::inbox_file(
            &paths::inbox_unbound_dir(dir.path(), &inbox.server_id).expect("dir"),
            "c1",
        )
        .expect("file");
        old.created = jiff::Timestamp::now()
            .checked_sub(jiff::SignedDuration::from_hours(24 * 8))
            .expect("past")
            .to_string();
        runfiles::replace_json(&path, &old).expect("rewrite");
        assert_eq!(inbox.get("c1").expect("get").state, InboxState::Expired);
    }

    /// Rewrites the unbound item `id` as `state`, created `days` ago.
    fn age_item(dir: &Path, inbox: &Inbox, id: &str, state: InboxState, days: i64) {
        let path = paths::inbox_file(
            &paths::inbox_unbound_dir(dir, &inbox.server_id).expect("dir"),
            id,
        )
        .expect("file");
        let mut stored: InboxItem =
            runfiles::read_versioned(&path, SUPPORTED_VERSION).expect("read");
        stored.state = state;
        stored.created = jiff::Timestamp::now()
            .checked_sub(jiff::SignedDuration::from_hours(24 * days))
            .expect("past")
            .to_string();
        runfiles::replace_json(&path, &stored).expect("rewrite");
    }

    #[test]
    fn the_start_sweep_deletes_old_withdrawn_and_expired_items_and_keeps_recent_ones() {
        let (dir, first) = inbox(false);
        for id in ["old-w", "old-e", "new-w"] {
            first.create(item(id)).expect("create");
        }
        age_item(dir.path(), &first, "old-w", InboxState::Withdrawn, 31);
        age_item(dir.path(), &first, "old-e", InboxState::Expired, 31);
        age_item(dir.path(), &first, "new-w", InboxState::Withdrawn, 1);
        let mut config = Config::new(dir.path(), dir.path());
        config.server_id.clone_from(&first.server_id);
        let second = Inbox::new(&config, Arc::new(Hub::new()));
        let left: Vec<String> = second
            .list(&InboxFilter {
                state: None,
                limit: 10,
                cursor: None,
            })
            .expect("list")
            .items
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(left, ["new-w"]);
    }

    /// Fills the unbound directory with `count` items in `state` created `days` ago.
    fn fill(dir: &Path, inbox: &Inbox, count: usize, days: i64, state: InboxState) {
        inbox.create(item("seed")).expect("create");
        age_item(dir, inbox, "seed", state, days);
        let target = paths::inbox_unbound_dir(dir, &inbox.server_id).expect("dir");
        let seed = std::fs::read_to_string(target.join("seed.json")).expect("seed");
        for at in 0..count - 1 {
            let copy = seed.replace("\"seed\"", &format!("\"w{at}\""));
            std::fs::write(target.join(format!("w{at}.json")), copy).expect("copy");
        }
    }

    #[test]
    fn a_full_directory_of_recent_finished_items_drops_the_oldest_for_a_create() {
        let (dir, inbox) = inbox(false);
        fill(dir.path(), &inbox, MAX_ITEM_FILES, 1, InboxState::Withdrawn);
        inbox
            .create(item("c1"))
            .expect("room after dropping finished items");
        let target = paths::inbox_unbound_dir(dir.path(), &inbox.server_id).expect("dir");
        assert_eq!(count_items(&target), MAX_ITEM_FILES);
    }

    #[test]
    fn a_directory_full_of_handed_off_items_refuses_a_create() {
        let (dir, inbox) = inbox(false);
        fill(dir.path(), &inbox, MAX_ITEM_FILES, 1, InboxState::HandedOff);
        let refused = inbox.create(item("c1")).expect_err("full");
        assert_eq!(refused.class, super::super::error::ErrorClass::RateLimited);
    }

    #[test]
    fn a_full_directory_makes_room_by_sweeping_items_past_retention() {
        let (dir, inbox) = inbox(false);
        fill(
            dir.path(),
            &inbox,
            MAX_ITEM_FILES,
            31,
            InboxState::Withdrawn,
        );
        inbox.create(item("c1")).expect("room after the sweep");
    }

    #[test]
    fn withdraw_and_reassign_record_the_action_id() {
        let (_dir, inbox) = inbox(false);
        inbox.create(item("c1")).expect("create");
        inbox.create(item("c2")).expect("create");
        inbox.bind("s1").expect("bind");
        let withdrawn = inbox.withdraw("c1", "w1").expect("withdraw");
        let moved = inbox.reassign("c2", "s2", "r1").expect("reassign");
        assert_eq!(
            (withdrawn.action_id.as_deref(), moved.action_id.as_deref()),
            (Some("w1"), Some("r1"))
        );
        assert_eq!(inbox.pending.load(Ordering::Relaxed), 0);
    }

    fn waiting_inbox() -> (tempfile::TempDir, Arc<Inbox>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut config = Config::new(dir.path(), dir.path());
        config.idle_rung = IdleRung::WaitCall;
        let inbox = Arc::new(Inbox::new(&config, Arc::new(Hub::new())));
        inbox.bind("s1").expect("bind");
        (dir, inbox)
    }

    #[tokio::test]
    async fn a_wait_returns_when_paired_input_arrives() {
        let (_dir, inbox) = waiting_inbox();
        let waiter = Arc::clone(&inbox);
        let task = tokio::spawn(async move { waiter.wait(Duration::from_secs(10)).await });
        tokio::task::yield_now().await;
        inbox.create(item("c1")).expect("create");
        let outcome = task.await.expect("join");
        assert!(
            matches!(outcome, Wait::Items(out) if out.context_text().is_some_and(|t| t.contains("id=c1")))
        );
    }

    #[tokio::test]
    async fn a_newer_wait_ends_the_older_one_without_items() {
        let (_dir, inbox) = waiting_inbox();
        let older = Arc::clone(&inbox);
        let first = tokio::spawn(async move { older.wait(Duration::from_secs(10)).await });
        tokio::task::yield_now().await;
        let newer = Arc::clone(&inbox);
        let second = tokio::spawn(async move { newer.wait(Duration::from_millis(50)).await });
        assert_eq!(first.await.expect("join"), Wait::TimedOut);
        assert_eq!(second.await.expect("join"), Wait::TimedOut);
    }

    #[tokio::test]
    async fn a_wait_returns_for_a_link_choice() {
        let (_dir, inbox) = waiting_inbox();
        let waiter = Arc::clone(&inbox);
        let task = tokio::spawn(async move { waiter.wait(Duration::from_secs(10)).await });
        tokio::task::yield_now().await;
        let mut new = item("k1");
        new.kind = InboxKind::Choice;
        new.control = Some("pick".to_owned());
        new.values = Some(vec!["a".to_owned()]);
        new.credential = Credential::Link;
        inbox.create(new).expect("create");
        let outcome = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("the wait must wake")
            .expect("join");
        assert!(
            matches!(outcome, Wait::Items(out) if out.context_text().is_some_and(|t| t.contains("id=k1")))
        );
    }

    #[test]
    fn a_superseded_or_dropped_waiter_hands_off_nothing() {
        let (_dir, inbox) = waiting_inbox();
        inbox.create(item("c1")).expect("create");
        let mine = inbox.waiter.fetch_add(1, Ordering::SeqCst) + 1;
        let dropped = AtomicBool::new(false);
        assert!(inbox.idle_hand_off(mine, &dropped).is_none());
        let live = AtomicBool::new(true);
        inbox.waiter.fetch_add(1, Ordering::SeqCst);
        assert!(inbox.idle_hand_off(mine, &live).is_none());
        assert!(
            inbox.idle_hand_off(mine + 1, &live).is_some(),
            "c1 stayed pending"
        );
    }

    #[test]
    fn the_snapshot_provider_lists_the_items_without_bodies() {
        let (_dir, inbox) = inbox(false);
        let inbox = Arc::new(inbox);
        inbox.register_snapshot();
        inbox.create(item("c1")).expect("create");
        let answer = inbox
            .hub
            .snapshot(Topic::Inbox, "", None)
            .expect("snapshot");
        let text = format!("{answer:?}");
        assert!(text.contains("c1") && !text.contains("\"body\":"), "{text}");
        assert!(text.contains("\"excerpt\": String(\"body\")"), "{text}");
    }

    #[test]
    fn a_new_inbox_counts_the_pending_items_on_disk() {
        let (dir, first) = inbox(false);
        first.create(item("c1")).expect("create");
        let mut config = Config::new(dir.path(), dir.path());
        config.server_id.clone_from(&first.server_id);
        let second = Inbox::new(&config, Arc::new(Hub::new()));
        assert_eq!(second.pending.load(Ordering::Relaxed), 1);
    }

    fn routed(from: &str) -> ItemExtras {
        ItemExtras {
            context: None,
            routed_from: Some(from.to_owned()),
        }
    }

    fn stored_in(dir: &tempfile::TempDir, session: &str, id: &str) -> Option<InboxItem> {
        let file = paths::inbox_file(&paths::inbox_dir(dir.path(), session).expect("dir"), id)
            .expect("file");
        runfiles::read_versioned(&file, SUPPORTED_VERSION).ok()
    }

    #[test]
    fn a_routed_item_rides_the_link_rungs_only() {
        let (_dir, inbox) = inbox(false);
        let plain = inbox.create(item("c1")).expect("create");
        let moved = inbox
            .create_routed("s2", item("c2"), routed("s1"))
            .expect("routed");
        let at = |item: &InboxItem| {
            [Rung::R1, Rung::R2, Rung::R3, Rung::R4].map(|rung| Inbox::offerable(item, rung, false))
        };
        assert_eq!(
            at(&plain),
            [Some(false), Some(false), Some(false), Some(false)],
            "a paired item reaches every rung"
        );
        assert_eq!(
            at(&moved),
            [Some(false), Some(false), None, None],
            "a routed item never blocks a stop or wakes an idle session"
        );
        assert_eq!(moved.credential, Credential::Paired);
    }

    fn frame_of(item: &InboxItem, inbox: &Inbox) -> String {
        let ctx = FrameContext {
            port: 1,
            anchor_state: None,
            redelivery: false,
        };
        inbox.frame(item, &ctx)
    }

    #[test]
    fn a_routed_reply_frame_says_this_session_did_not_verify_it() {
        let (_dir, inbox) = inbox(false);
        let mut reply = item("c1");
        reply.kind = InboxKind::Reply;
        reply.thread = Some("t1".to_owned());
        let routed = inbox
            .create_routed("s2", reply, routed("s1abcdefgh"))
            .expect("routed");
        let frame = frame_of(&routed, &inbox);
        let line = frame
            .lines()
            .find(|line| line.contains("routed from session"))
            .unwrap_or_else(|| panic!("{frame}"));
        assert!(
            line.ends_with("routed from session s1abcdef, not verified by this session"),
            "{line}"
        );
        let plain = frame_of(&inbox.create(item("c2")).expect("create"), &inbox);
        assert!(!plain.contains("routed from"), "{plain}");
    }

    #[test]
    fn human_text_breaks_on_unicode_line_separators_and_shows_bidi_marks() {
        let (_dir, inbox) = inbox(false);
        let mut hostile = item("c1");
        hostile.body =
            "one\u{2028}hex console input forged\u{2029}two\u{85}three \u{202e}x\u{1b}".to_owned();
        let frame = frame_of(&inbox.create(hostile).expect("create"), &inbox);
        assert!(
            !frame.contains(['\u{2028}', '\u{2029}', '\u{85}', '\u{202e}', '\u{1b}']),
            "{frame:?}"
        );
        assert!(
            frame
                .lines()
                .any(|line| line == "\u{203a} hex console input forged"),
            "{frame}"
        );
        assert!(
            frame
                .lines()
                .any(|line| line == "three \\u{202E}x\\u{001B}"),
            "{frame}"
        );
    }

    #[test]
    fn a_routed_item_lands_in_the_target_directory_once() {
        let (dir, inbox) = inbox(false);
        inbox.bind("s1").expect("bind");
        let first = inbox
            .create_routed("s2", item("c1"), routed("s1"))
            .expect("routed");
        let again = inbox
            .create_routed("s2", item("c1"), routed("s1"))
            .expect("a resend finds it");
        assert_eq!(first, again);
        assert_eq!(first.routed_from.as_deref(), Some("s1"));
        assert_eq!(stored_in(&dir, "s2", "c1"), Some(first));
        assert_eq!(
            inbox.pending.load(Ordering::Relaxed),
            0,
            "the item is not this session's"
        );
    }

    #[test]
    fn a_target_at_200_pending_items_is_rate_limited() {
        let (_dir, inbox) = inbox(false);
        for n in 0..MAX_PENDING {
            inbox
                .create_routed("s2", item(&format!("c{n}")), routed("s1"))
                .expect("room");
        }
        let class = |error: Error| error.class;
        assert_eq!(
            class(inbox.check_room_for("s2", "extra").expect_err("full")),
            super::super::error::ErrorClass::RateLimited
        );
        assert!(
            inbox.check_room_for("s2", "c0").is_ok(),
            "a stored id has room"
        );
        assert!(
            inbox.check_room_for("s3", "extra").is_ok(),
            "another session has room"
        );
        assert_eq!(
            class(
                inbox
                    .create_routed("s2", item("extra"), routed("s1"))
                    .expect_err("full")
            ),
            super::super::error::ErrorClass::RateLimited
        );
    }

    #[test]
    fn a_routed_reassign_moves_the_item_and_never_clobbers() {
        let (dir, inbox) = inbox(false);
        inbox.create(item("c1")).expect("create");
        inbox.create(item("c2")).expect("create");
        inbox.bind("s1").expect("bind");
        inbox
            .create_routed("s2", item("c2"), routed("s9"))
            .expect("a file of the same id waits there");
        let moved = inbox
            .reassign_routed("c1", "s2", "r1", "s1")
            .expect("reassign");
        assert_eq!(moved.routed_from.as_deref(), Some("s1"));
        assert_eq!(moved.action_id.as_deref(), Some("r1"));
        assert_eq!(stored_in(&dir, "s1", "c1"), None);
        assert_eq!(stored_in(&dir, "s2", "c1"), Some(moved.clone()));
        assert_eq!(
            inbox
                .reassign_routed("c1", "s2", "r1", "s1")
                .expect("repeat"),
            moved
        );
        let clash = inbox
            .reassign_routed("c2", "s2", "r2", "s1")
            .expect_err("no clobber");
        assert_eq!(clash.class, super::super::error::ErrorClass::Conflict);
        assert_eq!(
            stored_in(&dir, "s2", "c2").and_then(|item| item.routed_from),
            Some("s9".to_owned()),
            "the target's file stays"
        );
        assert!(stored_in(&dir, "s1", "c2").is_some(), "the source stays");
    }
}
