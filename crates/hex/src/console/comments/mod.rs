//! The comment store: immutable event files under the git common directory,
//! folded into threads. Creating an event file exclusively is both the write
//! and the dedupe of its action. The store never touches the inbox; the
//! socket handler composes the two.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use sha2::{Digest, Sha256};

use super::anchor::{
    Indexed, PartEntry, Projection, ProjectionCache, RECORD_TOP, anchor_part, head,
};
use super::error::Error;
use super::http::safe;
use super::hub::{ProviderState, SnapshotProvider};
use super::model::{
    Anchor, Author, CommentCredential, CommentEvent, CommentKind, PROJ_VERSION, Pos, Quote,
    SCHEMA_VERSION, Thread, ThreadState,
};
use super::proto::{CommentCreate, CommentReply, limits};
use super::render::{
    Part, RenderCtx, Rendered, TargetKind, parse_derived, render_derived, render_record, valid_key,
};
use super::{Config, now_rfc3339, paths, review, runfiles, views};
use runfiles::RunFileError;

/// Days a resolved thread is kept before the retention sweep deletes it.
const RESOLVED_RETENTION_DAYS: i64 = 90;
/// Seconds a client waits after a limit; the limits clear only when a sweep
/// deletes old resolved threads, so a short retry would only spin.
const LIMIT_RETRY_SECONDS: u64 = 3_600;
/// Characters kept of the text before and after a selection.
const MAX_QUOTE_CONTEXT_CHARS: usize = 32;

/// Who made a comment action and under which id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentMeta {
    /// The action id; the event's file name without its prefix.
    pub action_id: String,
    /// Human or agent.
    pub author: Author,
    /// What vouches for the action.
    pub credential: CommentCredential,
    /// The branch the action was made on.
    pub branch: String,
}

/// An event the store holds, and whether this call wrote it. Exactly one
/// call per action id sees `created`, so a publisher that publishes on it
/// alone never publishes a resend or a racing duplicate twice.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The stored event.
    pub event: CommentEvent,
    /// True when this call created the event file.
    pub created: bool,
}

/// The record as a create read it.
#[derive(Debug, Clone)]
pub struct RecordRead {
    /// SHA-256 of the record bytes.
    pub rev: String,
    /// The record text.
    pub text: String,
    /// Its parts index.
    pub indexed: Arc<Indexed>,
}

/// The comment store of one clone.
#[derive(Debug)]
pub struct Store {
    common_dir: PathBuf,
    worktree: PathBuf,
    cache: ProjectionCache,
    writes: Mutex<()>,
}

impl Store {
    /// The store under the configured common directory.
    #[must_use]
    pub fn new(config: &Config) -> Self {
        Self {
            common_dir: config.common_dir.clone(),
            worktree: config.worktree.clone(),
            cache: ProjectionCache::default(),
            writes: Mutex::new(()),
        }
    }

    /// Opens a thread on a selection.
    ///
    /// # Errors
    /// `conflict` when `rev`, `proj_version` or the quoted text disagree with
    /// the record, `rate_limited` over the thread and event limits,
    /// `invalid_input` for an oversized body.
    pub fn create(
        &self,
        meta: &CommentMeta,
        create: &CommentCreate,
    ) -> Result<CommentEvent, Error> {
        self.create_written(meta, create).map(|done| done.event)
    }

    /// [`Self::create`], also reporting whether this call wrote the event.
    ///
    /// # Errors
    /// As [`Self::create`].
    pub fn create_written(
        &self,
        meta: &CommentMeta,
        create: &CommentCreate,
    ) -> Result<Written, Error> {
        self.create_read(meta, create).map(|(written, _)| written)
    }

    /// [`Self::create_written`], also giving what the write read of the
    /// record, so a caller can describe the record the comment was made on
    /// even if it was edited since.
    ///
    /// # Errors
    /// As [`Self::create`].
    pub fn create_read(
        &self,
        meta: &CommentMeta,
        create: &CommentCreate,
    ) -> Result<(Written, RecordRead), Error> {
        validate_create(create)?;
        let source = self.read_record(&create.path)?;
        let rev = sha256_hex(&source);
        let text = std::str::from_utf8(&source)
            .map_err(|_| Error::invalid_input("the record is not valid UTF-8"))?;
        let indexed = || {
            self.cache.get_or_index(&rev, &create.path, || {
                render_indexed(
                    text,
                    &RenderCtx::new(create.path.as_str()).with_root(&self.worktree),
                )
            })
        };
        let written = self.create_with(meta, create, &rev, indexed)?;
        let read = RecordRead {
            indexed: indexed(),
            text: text.to_owned(),
            rev,
        };
        Ok((written, read))
    }

    /// The revision and the parts index of the record at `path`, as the
    /// record is on disk now.
    ///
    /// # Errors
    /// As the record read of `/r/`: `invalid_input` for a path outside the
    /// repository or an oversized record, `not_found`, `policy`.
    pub fn indexed(&self, path: &str) -> Result<(String, Arc<Indexed>), Error> {
        index_record(&self.cache, &self.worktree, path)
    }

    /// Replies in an open thread.
    ///
    /// # Errors
    /// `not_found` for an unknown thread, `rate_limited` over the event limit.
    pub fn reply(&self, meta: &CommentMeta, reply: &CommentReply) -> Result<CommentEvent, Error> {
        self.reply_written(meta, reply).map(|done| done.event)
    }

    /// [`Self::reply`], also reporting whether this call wrote the event.
    ///
    /// # Errors
    /// As [`Self::reply`].
    pub fn reply_written(
        &self,
        meta: &CommentMeta,
        reply: &CommentReply,
    ) -> Result<Written, Error> {
        validate_body(&reply.body)?;
        let _writing = self.lock_writes();
        let record = self.locate(&reply.thread)?;
        let event = CommentEvent {
            body: reply.body.clone(),
            to: reply.to.clone(),
            ..self.base(meta, CommentKind::Reply, &reply.thread, &record)
        };
        self.append_checked(&record, event)
    }

    /// Sets a thread to `state` by writing a resolve or reopen event.
    ///
    /// # Errors
    /// `not_found` for an unknown thread.
    pub fn set_state(
        &self,
        meta: &CommentMeta,
        thread: &str,
        state: ThreadState,
    ) -> Result<CommentEvent, Error> {
        self.set_state_written(meta, thread, state)
            .map(|done| done.event)
    }

    /// [`Self::set_state`], also reporting whether this call wrote the event.
    ///
    /// # Errors
    /// As [`Self::set_state`].
    pub fn set_state_written(
        &self,
        meta: &CommentMeta,
        thread: &str,
        state: ThreadState,
    ) -> Result<Written, Error> {
        let kind = match state {
            ThreadState::Resolved => CommentKind::Resolve,
            ThreadState::Open => CommentKind::Reopen,
        };
        let _writing = self.lock_writes();
        let record = self.locate(thread)?;
        self.append_checked(&record, self.base(meta, kind, thread, &record))
    }

    /// The threads of a record, in thread id order.
    ///
    /// # Errors
    /// `unavailable` when the store is unreadable.
    pub fn threads(&self, record: &str) -> Result<Vec<Thread>, Error> {
        let mut events = read_events(&paths::comments_dir(&self.common_dir, record))?;
        events.retain(|event| event.record == record);
        Ok(fold(events))
    }

    /// One thread by id.
    ///
    /// # Errors
    /// `not_found` for an unknown thread.
    pub fn thread(&self, id: &str) -> Result<Thread, Error> {
        let record = self.locate(id)?;
        self.threads(&record)?
            .into_iter()
            .find(|thread| thread.id == id)
            .ok_or_else(|| unknown_thread(id))
    }

    /// The state of the `comments` topic for one record: its threads, and the
    /// id of the newest event, by creation time and then id, as the revision.
    ///
    /// # Errors
    /// `unavailable` when the store is unreadable.
    pub fn snapshot(&self, record: &str) -> Result<ProviderState, Error> {
        let threads = self.threads(record)?;
        let rev = threads
            .iter()
            .flat_map(|thread| &thread.events)
            .max_by_key(|event| order_key(event))
            .map(|event| event.id.clone());
        let state = serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "record": record,
            "threads": serde_json::to_value(&threads)?,
        });
        Ok(ProviderState { rev, state })
    }

    /// The hub's snapshot provider of the `comments` topic; its key is the record path.
    #[must_use]
    pub fn provider(self: &Arc<Self>) -> SnapshotProvider {
        let store = Arc::clone(self);
        Arc::new(move |record| store.snapshot(record))
    }

    /// Deletes every thread resolved more than 90 days before `now`, all of
    /// its event files together, and returns how many threads went. A
    /// reopened thread is open again and stays.
    ///
    /// # Errors
    /// `unavailable` when the store is unreadable, `internal` when a file
    /// cannot be removed.
    pub fn sweep(&self, now: jiff::Timestamp) -> Result<usize, Error> {
        let _writing = self.lock_writes();
        let cutoff = now
            .as_second()
            .saturating_sub(RESOLVED_RETENTION_DAYS * 86_400);
        let mut removed = 0;
        for dir in self.record_dirs()? {
            let mut dropped_here = false;
            for thread in fold(read_events(&dir)?) {
                if thread.state != ThreadState::Resolved {
                    continue;
                }
                // An event whose time cannot be read is kept: deleting on a guess loses comments.
                let resolved_at = thread
                    .events
                    .iter()
                    .rev()
                    .find(|event| event.kind == CommentKind::Resolve)
                    .and_then(|event| event.created.parse::<jiff::Timestamp>().ok());
                if resolved_at.is_none_or(|at| at.as_second() > cutoff) {
                    continue;
                }
                for event in &thread.events {
                    runfiles::remove(&dir.join(format!("{}.json", event.id)))?;
                }
                removed += 1;
                dropped_here = true;
            }
            // Fails only while a file is left, which is the dir's business.
            if dropped_here && fs::remove_dir(&dir).is_err() {
                tracing::debug!(dir = %dir.display(), "a comment directory still holds events");
            }
        }
        Ok(removed)
    }

    /// The create path with the record revision and projection supplied, so
    /// the checks run without reading or rendering a record.
    fn create_with(
        &self,
        meta: &CommentMeta,
        create: &CommentCreate,
        rev: &str,
        indexed: impl FnOnce() -> Arc<Indexed>,
    ) -> Result<Written, Error> {
        let _writing = self.lock_writes();
        let mut event = self.root_event(meta, create)?;
        let path = paths::comment_file(&self.common_dir, &create.path, &meta.action_id)?;
        if path.is_file() {
            return same_action(&path, &event);
        }
        // A view with no record open (the records overview) names the record top and no revision.
        let top = create.rev.is_empty() && create.part.as_deref() == Some(RECORD_TOP);
        if (create.rev != rev && !top) || create.proj_version != PROJ_VERSION {
            return Err(stale("the record changed since the selection was made"));
        }
        if let Some(anchor) = event.anchor.as_mut().filter(|_| top) {
            rev.clone_into(&mut anchor.rev);
        }
        self.check_thread_room(&create.path)?;
        self.check_event_room()?;
        let indexed = indexed();
        match create.part.as_deref() {
            None => {
                if !selects(&indexed.projection, create) {
                    return Err(stale("the selected text is not where the record has it"));
                }
            }
            Some(key) => {
                if let Some(anchor) = event.anchor.as_mut() {
                    bind_part(anchor, &indexed, key, create)?;
                }
            }
        }
        append(&path, event)
    }

    fn lock_writes(&self) -> std::sync::MutexGuard<'_, ()> {
        self.writes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn comments_root(&self) -> PathBuf {
        paths::console_dir(&self.common_dir).join("comments")
    }

    fn record_dirs(&self) -> Result<Vec<PathBuf>, Error> {
        let mut dirs = entries(&self.comments_root())?;
        dirs.retain(|path| path.is_dir());
        Ok(dirs)
    }

    /// An event of `kind` in `thread` with no body and no anchor.
    fn base(
        &self,
        meta: &CommentMeta,
        kind: CommentKind,
        thread: &str,
        record: &str,
    ) -> CommentEvent {
        CommentEvent {
            schema_version: SCHEMA_VERSION,
            id: meta.action_id.clone(),
            thread: thread.to_owned(),
            kind,
            record: record.to_owned(),
            anchor: None,
            body: String::new(),
            author: meta.author,
            credential: meta.credential,
            worktree: self.worktree.display().to_string(),
            branch: meta.branch.clone(),
            created: now_rfc3339(),
            to: None,
        }
    }

    fn root_event(
        &self,
        meta: &CommentMeta,
        create: &CommentCreate,
    ) -> Result<CommentEvent, Error> {
        let rest = meta
            .action_id
            .strip_prefix('c')
            .ok_or_else(|| Error::invalid_input("an action id starts with c"))?;
        Ok(CommentEvent {
            body: create.body.clone(),
            anchor: Some(Anchor {
                rev: create.rev.clone(),
                proj_version: create.proj_version,
                block: create.block.clone(),
                quote: Quote {
                    exact: create.exact.clone(),
                    prefix: create.prefix.clone(),
                    suffix: create.suffix.clone(),
                },
                pos: Pos {
                    start: create.start,
                    end: create.end,
                },
                part: None,
            }),
            to: create.to.clone(),
            ..self.base(
                meta,
                CommentKind::Comment,
                &format!("t{rest}"),
                &create.path,
            )
        })
    }

    /// The record of `thread`, found by its root event's file name.
    fn locate(&self, thread: &str) -> Result<String, Error> {
        let rest = thread
            .strip_prefix('t')
            .filter(|rest| paths::is_safe_component(rest))
            .ok_or_else(|| unknown_thread(thread))?;
        let file = format!("c{rest}.json");
        for dir in self.record_dirs()? {
            let path = dir.join(&file);
            if !path.is_file() {
                continue;
            }
            let root: CommentEvent = runfiles::read_versioned(&path, SCHEMA_VERSION)?;
            if root.kind == CommentKind::Comment && root.thread == thread {
                return Ok(root.record);
            }
        }
        Err(unknown_thread(thread))
    }

    /// Appends a reply, resolve or reopen: a repeated action id returns the
    /// stored event before any limit is read.
    fn append_checked(&self, record: &str, event: CommentEvent) -> Result<Written, Error> {
        let path = paths::comment_file(&self.common_dir, record, &event.id)?;
        if path.is_file() {
            return same_action(&path, &event);
        }
        self.check_event_room()?;
        append(&path, event)
    }

    fn check_thread_room(&self, record: &str) -> Result<(), Error> {
        if self.threads(record)?.len() >= limits::MAX_THREADS_PER_RECORD {
            return Err(Error::rate_limited(
                format!(
                    "a record holds at most {} threads",
                    limits::MAX_THREADS_PER_RECORD
                ),
                LIMIT_RETRY_SECONDS,
            ));
        }
        Ok(())
    }

    fn check_event_room(&self) -> Result<(), Error> {
        let mut total = 0;
        for dir in self.record_dirs()? {
            total += entries(&dir)?.iter().filter(|path| is_json(path)).count();
        }
        if total >= limits::MAX_EVENTS_PER_CLONE {
            return Err(Error::rate_limited(
                format!(
                    "a clone holds at most {} comment events",
                    limits::MAX_EVENTS_PER_CLONE
                ),
                LIMIT_RETRY_SECONDS,
            ));
        }
        Ok(())
    }

    /// The bytes of the record at the repo-relative `path`.
    fn read_record(&self, path: &str) -> Result<Vec<u8>, Error> {
        read_record_in(&self.worktree, path)
    }
}

/// The bytes of the record at the repo-relative `path` of `worktree`.
fn read_record_in(worktree: &Path, path: &str) -> Result<Vec<u8>, Error> {
    let relative = Path::new(path);
    if path.is_empty()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(Error::invalid_input("the path is not a repo-relative path"));
    }
    // The same policy as `/r/`: a symlink, `.git` or an ignored file is no record.
    let bytes = safe::read_record(worktree, path)?;
    if bytes.len() > limits::MAX_RECORD_BYTES {
        return Err(Error::invalid_input(
            "the record is too large to comment on",
        ));
    }
    Ok(bytes)
}

/// The revision and parts index of the record at `path` of `worktree`, cached in `cache`.
///
/// # Errors
/// `invalid_input` for a path outside the repository, an oversized record or
/// text that is not UTF-8; the record read's `not_found` and `policy`.
pub fn index_record(
    cache: &ProjectionCache,
    worktree: &Path,
    path: &str,
) -> Result<(String, Arc<Indexed>), Error> {
    let source = read_record_in(worktree, path)?;
    let rev = sha256_hex(&source);
    let text = std::str::from_utf8(&source)
        .map_err(|_| Error::invalid_input("the record is not valid UTF-8"))?;
    let indexed = cache.get_or_index(&rev, path, || {
        render_indexed(text, &RenderCtx::new(path).with_root(worktree))
    });
    Ok((rev, indexed))
}

/// `render_record` plus the targets the page adds around the record's own
/// blocks: the derived cards (overview, options, outcome, ledger, clarify,
/// contract, scenario and amendment cards) and the "Not filled" slot
/// placeholders. Each takes a comment under the key the page gives it.
#[must_use]
pub fn render_indexed(text: &str, ctx: &RenderCtx) -> Rendered {
    let mut rendered = render_record(text, ctx);
    let derived = parse_derived(text);
    // An ADR page shows every card; any other record only the overview, and
    // only from two rows (a title-only row is not shown).
    let adr = !derived.header.status.is_empty();
    let overview = derived.overview.rows.len() >= 2 + usize::from(derived.overview.titled);
    if adr || overview {
        let (_, parts) = render_derived(&derived, &|_: &str| Vec::new(), 0, &rendered.headings);
        for part in parts {
            let shown = adr || part.key.starts_with("decisions");
            if shown && rendered.parts.iter().all(|p| p.key != part.key) {
                rendered.parts.push(part);
            }
        }
    }
    rendered
        .parts
        .extend(review::parts::parts(text, &ctx.record, ctx.root.as_deref()));
    // The plan page puts its graph panel before the pipeline table.
    if rendered
        .blocks
        .iter()
        .any(|block| block.html.contains("<tr id=\"pipe-"))
        && views::has_graph(text)
    {
        rendered.parts.push(Part {
            key: "plan-dag".to_owned(),
            kind: TargetKind::Dag,
            label: "Plan graph".to_owned(),
            path: String::new(),
            lines: None,
            span: None,
        });
    }
    rendered
}

fn unknown_thread(id: &str) -> Error {
    Error::not_found(format!("no thread {id}"))
}

fn stale(message: &str) -> Error {
    Error {
        hint: Some("Reload the record and select the text again.".to_owned()),
        ..Error::conflict(message)
    }
}

fn is_json(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "json")
}

/// The sorted paths in `dir`; a missing directory holds nothing.
fn entries(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let listing = match fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(Error::unavailable(format!(
                "the comment store is unreadable: {error}"
            )));
        }
    };
    // An entry that vanished mid-listing is not a comment.
    let mut paths: Vec<PathBuf> = listing
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Where an event sits in a thread: by creation time, then id. An agent may
/// name its event (`c<request_id>`), so the id alone says nothing about age;
/// ordering by it would let a later, lower-sorting event lose a resolve or
/// leave the topic revision unchanged.
fn order_key(event: &CommentEvent) -> (Option<jiff::Timestamp>, &str) {
    (event.created.parse().ok(), event.id.as_str())
}

/// The events in `dir` in thread order ([`order_key`]). A file that cannot be
/// read, or whose name is not its event's id, is skipped and left where it is.
fn read_events(dir: &Path) -> Result<Vec<CommentEvent>, Error> {
    let mut events = Vec::new();
    for path in entries(dir)?.into_iter().filter(|path| is_json(path)) {
        match runfiles::read_versioned::<CommentEvent>(&path, SCHEMA_VERSION) {
            Ok(event) if path.file_stem().is_some_and(|stem| *stem == *event.id) => {
                events.push(event);
            }
            Ok(_) => {
                tracing::warn!(path = %path.display(), "skipping a comment event named for another id");
            }
            Err(error) => tracing::warn!(%error, "skipping an unreadable comment event"),
        }
    }
    events.sort_by(|a, b| order_key(a).cmp(&order_key(b)));
    Ok(events)
}

/// Groups ordered events into threads; a thread's state is its last
/// resolve or reopen, open when it has none.
fn fold(events: Vec<CommentEvent>) -> Vec<Thread> {
    let mut by_thread: BTreeMap<String, Vec<CommentEvent>> = BTreeMap::new();
    for event in events {
        by_thread
            .entry(event.thread.clone())
            .or_default()
            .push(event);
    }
    by_thread
        .into_iter()
        .map(|(id, events)| {
            let state = events
                .iter()
                .rev()
                .find_map(|event| match event.kind {
                    CommentKind::Resolve => Some(ThreadState::Resolved),
                    CommentKind::Reopen => Some(ThreadState::Open),
                    _ => None,
                })
                .unwrap_or(ThreadState::Open);
            let record = events
                .first()
                .map_or_else(String::new, |event| event.record.clone());
            Thread {
                id,
                record,
                state,
                events,
            }
        })
        .collect()
}

fn validate_body(body: &str) -> Result<(), Error> {
    if body.trim().is_empty() {
        return Err(Error::invalid_input("the comment body is empty"));
    }
    if body.chars().count() > limits::MAX_COMMENT_CHARS {
        return Err(Error::invalid_input(format!(
            "the comment body is longer than {} characters",
            limits::MAX_COMMENT_CHARS
        )));
    }
    Ok(())
}

fn validate_create(create: &CommentCreate) -> Result<(), Error> {
    validate_body(&create.body)?;
    // An element comment names its part and selects no text.
    let element = create.part.is_some() && create.exact.is_empty();
    if !element && (create.exact.is_empty() || create.start >= create.end) {
        return Err(Error::invalid_input("the selection is empty"));
    }
    if create.prefix.chars().count() > MAX_QUOTE_CONTEXT_CHARS
        || create.suffix.chars().count() > MAX_QUOTE_CONTEXT_CHARS
    {
        return Err(Error::invalid_input(format!(
            "the text around a selection is at most {MAX_QUOTE_CONTEXT_CHARS} characters"
        )));
    }
    Ok(())
}

/// True when `exact` is the text at `start..end` (UTF-16 code units) of the
/// block in the recomputed projection.
fn selects(projection: &Projection, create: &CommentCreate) -> bool {
    let Some(block) = projection
        .blocks
        .iter()
        .find(|block| block.key == create.block)
    else {
        return false;
    };
    let text: Vec<u16> = block.text.encode_utf16().collect();
    let to_usize = |n: u32| usize::try_from(n).unwrap_or(usize::MAX);
    text.get(to_usize(create.start)..to_usize(create.end))
        .is_some_and(|span| span.iter().copied().eq(create.exact.encode_utf16()))
}

/// Characters of a part's text an element comment keeps as its fallback quote.
const ELEMENT_QUOTE_CHARS: usize = 200;

fn utf16_len(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}

/// Writes the part the server found under `key` into `anchor`: an element
/// comment (empty `exact`) quotes the start of the part's text, a selection
/// must lie inside the part. Only the key comes from the browser.
fn bind_part(
    anchor: &mut Anchor,
    indexed: &Indexed,
    key: &str,
    create: &CommentCreate,
) -> Result<(), Error> {
    let row;
    let entry = if let Some(entry) = indexed.part(key) {
        entry
    } else {
        row = embedded_row(indexed, key)
            .ok_or_else(|| stale("the record has no such part any more"))?;
        &row
    };
    let whole = create.exact.is_empty();
    if whole {
        let exact = head(&entry.text, ELEMENT_QUOTE_CHARS);
        let start = entry.offset().unwrap_or(0);
        anchor.block.clone_from(&entry.block);
        anchor.pos = Pos {
            start,
            end: start.saturating_add(utf16_len(&exact)),
        };
        anchor.quote = Quote {
            exact,
            prefix: String::new(),
            suffix: String::new(),
        };
    } else {
        if !selects(&indexed.projection, create) {
            return Err(stale("the selected text is not where the record has it"));
        }
        if !inside(entry, create) {
            return Err(stale("the selection is outside the part it names"));
        }
    }
    anchor.part = Some(anchor_part(&indexed.parts, entry, whole));
    Ok(())
}

/// The part for `key` when it is a row of an embedded `relations` or `records`
/// element: the page writes those rows from live models, so the index lists
/// the embedding element and a row is a child of it by its key.
fn embedded_row(indexed: &Indexed, key: &str) -> Option<PartEntry> {
    let (host, tail) = key.rsplit_once('/')?;
    let parent = indexed.part(host)?;
    let kind = match (parent.kind.as_str(), parent.label.as_str()) {
        ("relations", _) => "relation",
        ("table", "Records") if tail.contains("--pipe-") => "records-cell",
        ("table", "Records") if tail.starts_with("rec-") => "records-row",
        _ => return None,
    };
    valid_key(key).then(|| {
        let mut row = PartEntry::new(
            key.to_owned(),
            kind.to_owned(),
            head(tail, 80),
            parent.lines,
        )
        .with_offset_of(parent);
        row.block.clone_from(&parent.block);
        row.parent = Some(parent.key.clone());
        row
    })
}

/// True when the selection of `create` lies in `entry`'s text.
fn inside(entry: &PartEntry, create: &CommentCreate) -> bool {
    if entry.block != create.block {
        return false;
    }
    match entry.offset() {
        Some(offset) => {
            create.start >= offset && create.end <= offset.saturating_add(utf16_len(&entry.text))
        }
        None => entry.text.contains(&create.exact),
    }
}

/// Creates the event file exclusively; losing the race to the same action
/// returns the stored event, not created.
fn append(path: &Path, event: CommentEvent) -> Result<Written, Error> {
    match runfiles::create_json(path, &event) {
        Ok(()) => Ok(Written {
            event,
            created: true,
        }),
        Err(RunFileError::Exists(_)) => same_action(path, &event),
        Err(error) => Err(error.into()),
    }
}

/// A repeated action id is `applied` with no second effect: the stored event
/// is the answer, unless the id belongs to another action.
fn same_action(path: &Path, wanted: &CommentEvent) -> Result<Written, Error> {
    let stored: CommentEvent = runfiles::read_versioned(path, SCHEMA_VERSION)?;
    if stored.kind == wanted.kind && stored.thread == wanted.thread {
        Ok(Written {
            event: stored,
            created: false,
        })
    } else {
        Err(Error::conflict(
            "this action id belongs to another comment action",
        ))
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |out, byte| format!("{out}{byte:02x}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::anchor::ProjectedBlock;
    use crate::console::error::ErrorClass;
    use tempfile::TempDir;

    const RECORD: &str = "docs/note.md";
    const TEXT: &str = "a\u{1F600}b The quick brown fox jumps";

    struct Fixture {
        _dir: TempDir,
        store: Store,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        // The record read asks git whether a file is ignored.
        assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
        let store = Store::new(&Config::new(dir.path(), dir.path()));
        Fixture { _dir: dir, store }
    }

    fn projection() -> Arc<Indexed> {
        Arc::new(Indexed {
            projection: Projection {
                rev: String::new(),
                proj_version: PROJ_VERSION,
                blocks: vec![ProjectedBlock {
                    key: "b1".to_owned(),
                    text: TEXT.to_owned(),
                }],
            }
            .with_rev("rev-1"),
            parts: Vec::new(),
        })
    }

    fn request() -> CommentCreate {
        let start = u32::try_from("a\u{1F600}b The ".encode_utf16().count()).unwrap();
        CommentCreate {
            path: RECORD.to_owned(),
            rev: "rev-1".to_owned(),
            proj_version: PROJ_VERSION,
            block: "b1".to_owned(),
            exact: "quick brown fox".to_owned(),
            prefix: "The ".to_owned(),
            suffix: " jumps".to_owned(),
            start,
            end: start + 15,
            body: "Why a fox?".to_owned(),
            part: None,
            view: None,
            seen: None,
            to: None,
        }
    }

    fn meta(n: u64) -> CommentMeta {
        CommentMeta {
            action_id: format!("c{n:026}"),
            author: Author::Human,
            credential: CommentCredential::Link,
            branch: "main".to_owned(),
        }
    }

    fn create(fx: &Fixture, n: u64) -> Result<CommentEvent, Error> {
        create_written(fx, n).map(|written| written.event)
    }

    fn create_written(fx: &Fixture, n: u64) -> Result<Written, Error> {
        fx.store
            .create_with(&meta(n), &request(), "rev-1", projection)
    }

    #[test]
    fn a_create_gives_back_the_record_bytes_it_anchored_on() {
        let fx = fixture();
        let root = &fx.store.worktree;
        std::fs::create_dir_all(root.join("docs")).unwrap();
        let text = "# Note\n\nThe first text.\n";
        std::fs::write(root.join(RECORD), text).unwrap();
        let top = CommentCreate {
            rev: String::new(),
            part: Some(RECORD_TOP.to_owned()),
            exact: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            start: 0,
            end: 0,
            block: String::new(),
            ..request()
        };
        let (written, read) = fx.store.create_read(&meta(1), &top).unwrap();
        std::fs::write(root.join(RECORD), "# Note\n\nEdited meanwhile.\n").unwrap();
        let anchor = written.event.anchor.as_ref().unwrap();
        assert_eq!(read.rev, sha256_hex(text.as_bytes()));
        assert_eq!(
            anchor.rev, read.rev,
            "the anchor and the read name one revision"
        );
        assert_eq!(read.text, text);
        assert!(read.indexed.part(RECORD_TOP).is_some());
    }

    fn files(fx: &Fixture) -> usize {
        fx.store
            .record_dirs()
            .unwrap()
            .iter()
            .map(|dir| entries(dir).unwrap().len())
            .sum()
    }

    fn reply_body(thread: &str) -> CommentReply {
        CommentReply {
            thread: thread.to_owned(),
            body: "an answer".to_owned(),
            to: None,
        }
    }

    /// Seeds an event file the store did not write, without the fsync a
    /// real write pays, so thousands of them stay quick.
    fn seed(fx: &Fixture, record: &str, id: &str, thread: &str, kind: CommentKind) {
        let event = CommentEvent {
            id: id.to_owned(),
            ..fx.store.base(&meta(0), kind, thread, record)
        };
        let path = paths::comment_file(&fx.store.common_dir, record, id).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_vec(&event).unwrap()).unwrap();
    }

    fn days_from_now(days: i64) -> jiff::Timestamp {
        jiff::Timestamp::from_second(jiff::Timestamp::now().as_second() + days * 86_400).unwrap()
    }

    #[test]
    fn a_root_comment_names_its_thread_after_its_id_and_keeps_the_anchor() {
        let fx = fixture();
        let event = create(&fx, 1).unwrap();
        assert_eq!(event.thread, format!("t{:026}", 1));
        assert_eq!(event.kind, CommentKind::Comment);
        let anchor = event.anchor.unwrap();
        assert_eq!(
            (anchor.rev.as_str(), anchor.quote.exact.as_str()),
            ("rev-1", "quick brown fox")
        );
        assert_eq!(anchor.pos.end - anchor.pos.start, 15);
    }

    #[test]
    fn the_receiver_the_server_resolved_is_stored_on_a_root_and_a_reply() {
        let fx = fixture();
        let mut asked = request();
        asked.to = Some("none".to_owned());
        let root = fx
            .store
            .create_with(&meta(1), &asked, "rev-1", projection)
            .unwrap()
            .event;
        assert_eq!(root.to.as_deref(), Some("none"));
        let mut reply = reply_body(&root.thread);
        reply.to = Some("0123abcd".to_owned());
        let stored = fx.store.reply(&meta(2), &reply).unwrap();
        assert_eq!(stored.to.as_deref(), Some("0123abcd"));
        assert_eq!(create(&fx, 3).unwrap().to, None, "absent stays absent");
    }

    #[test]
    fn a_repeated_action_id_returns_the_stored_event_and_writes_nothing() {
        let fx = fixture();
        let first = create(&fx, 1).unwrap();
        let again = create(&fx, 1).unwrap();
        assert_eq!(first, again);
        assert_eq!(files(&fx), 1);
    }

    #[test]
    fn a_resend_after_the_record_changed_is_still_applied() {
        let fx = fixture();
        let first = create(&fx, 1).unwrap();
        let again = fx
            .store
            .create_with(&meta(1), &request(), "rev-2", projection)
            .unwrap();
        assert_eq!(first, again.event);
        assert!(!again.created);
    }

    #[test]
    fn only_the_call_that_wrote_an_event_reports_created() {
        let fx = fixture();
        let first = create_written(&fx, 1).unwrap();
        assert!(first.created);
        assert!(!create_written(&fx, 1).unwrap().created);
        let thread = first.event.thread;
        let reply = |n| fx.store.reply_written(&meta(n), &reply_body(&thread));
        assert!(reply(2).unwrap().created);
        assert!(!reply(2).unwrap().created);
        let resolve = |n| {
            fx.store
                .set_state_written(&meta(n), &thread, ThreadState::Resolved)
        };
        assert!(resolve(3).unwrap().created);
        assert!(!resolve(3).unwrap().created);
    }

    #[test]
    fn an_action_id_of_another_action_is_a_conflict() {
        let fx = fixture();
        let root = create(&fx, 1).unwrap();
        let error = fx
            .store
            .set_state(&meta(1), &root.thread, ThreadState::Resolved)
            .unwrap_err();
        assert_eq!(error.class, ErrorClass::Conflict);
        assert_eq!(files(&fx), 1);
    }

    #[test]
    fn a_stale_rev_a_new_projection_version_or_a_moved_selection_is_a_conflict() {
        let fx = fixture();
        let stale_rev = fx
            .store
            .create_with(&meta(1), &request(), "rev-2", projection)
            .unwrap_err();
        let mut other_rules = request();
        other_rules.proj_version += 1;
        let new_rules = fx
            .store
            .create_with(&meta(1), &other_rules, "rev-1", projection)
            .unwrap_err();
        let mut moved = request();
        moved.start += 1;
        moved.end += 1;
        let moved = fx
            .store
            .create_with(&meta(1), &moved, "rev-1", projection)
            .unwrap_err();
        let mut gone = request();
        gone.block = "b9".to_owned();
        let gone = fx
            .store
            .create_with(&meta(1), &gone, "rev-1", projection)
            .unwrap_err();
        for error in [stale_rev, new_rules, moved, gone] {
            assert_eq!(error.class, ErrorClass::Conflict);
        }
        assert_eq!(files(&fx), 0);
    }

    #[test]
    fn a_selection_after_an_astral_character_is_checked_in_utf16_units() {
        let fx = fixture();
        let mut by_chars = request();
        by_chars.start -= 1;
        by_chars.end -= 1;
        let error = fx
            .store
            .create_with(&meta(1), &by_chars, "rev-1", projection)
            .unwrap_err();
        assert_eq!(error.class, ErrorClass::Conflict);
        assert!(create(&fx, 2).is_ok());
    }

    #[test]
    fn a_body_over_4000_characters_or_an_empty_one_is_invalid_input() {
        let fx = fixture();
        for body in ["x".repeat(4_001), "  ".to_owned()] {
            let error = validate_create(&CommentCreate { body, ..request() }).unwrap_err();
            assert_eq!(error.class, ErrorClass::InvalidInput);
        }
        assert!(
            validate_create(&CommentCreate {
                body: "\u{e9}".repeat(4_000),
                ..request()
            })
            .is_ok()
        );
        let error = fx
            .store
            .reply(&meta(1), &reply_body("t1"))
            .map(|_| ())
            .unwrap_err();
        assert_eq!(error.class, ErrorClass::NotFound);
        let error = fx.store.reply(
            &meta(1),
            &CommentReply {
                thread: "t1".to_owned(),
                body: "x".repeat(4_001),
                to: None,
            },
        );
        assert_eq!(error.unwrap_err().class, ErrorClass::InvalidInput);
    }

    #[test]
    fn a_selection_without_text_or_with_long_context_is_invalid_input() {
        let empty = CommentCreate {
            end: request().start,
            ..request()
        };
        let long = CommentCreate {
            prefix: "p".repeat(33),
            ..request()
        };
        for create in [empty, long] {
            assert_eq!(
                validate_create(&create).unwrap_err().class,
                ErrorClass::InvalidInput
            );
        }
        assert!(
            validate_create(&CommentCreate {
                prefix: "p".repeat(32),
                ..request()
            })
            .is_ok()
        );
    }

    #[test]
    fn a_path_that_leaves_the_worktree_is_invalid_input() {
        let fx = fixture();
        for path in ["", "/etc/passwd", "../outside.md", "a/../../b.md"] {
            let error = fx.store.read_record(path).unwrap_err();
            assert_eq!(error.class, ErrorClass::InvalidInput, "{path}");
        }
        assert_eq!(
            fx.store.read_record("missing.md").unwrap_err().class,
            ErrorClass::NotFound
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_or_ignored_record_is_refused_like_the_record_route() {
        let fx = fixture();
        let tree = &fx.store.worktree;
        std::fs::write(tree.join("note.md"), "# hi\n").unwrap();
        std::os::unix::fs::symlink(tree.join("note.md"), tree.join("link.md")).unwrap();
        std::fs::write(tree.join(".gitignore"), "hidden.md\n").unwrap();
        std::fs::write(tree.join("hidden.md"), "# secret\n").unwrap();
        for path in ["link.md", "hidden.md"] {
            assert!(fx.store.read_record(path).is_err(), "{path}");
        }
        assert!(fx.store.read_record("note.md").is_ok());
    }

    #[test]
    fn an_event_named_by_the_agent_sorts_by_time_not_by_id() {
        let fx = fixture();
        let root = create(&fx, 5).unwrap();
        let before = fx.store.snapshot(RECORD).unwrap().rev;
        let late = fx.store.reply(&meta(2), &reply_body(&root.thread)).unwrap();
        let after = fx.store.snapshot(RECORD).unwrap().rev;
        assert_ne!(before, after, "a later event with a lower id moves the rev");
        assert_eq!(after.as_deref(), Some(late.id.as_str()));
        let ids: Vec<_> = fx
            .store
            .thread(&root.thread)
            .unwrap()
            .events
            .into_iter()
            .map(|event| event.id)
            .collect();
        assert_eq!(ids, [root.id, late.id]);
    }

    #[test]
    fn a_reopen_with_a_lower_id_than_its_resolve_still_wins() {
        let fx = fixture();
        let root = create(&fx, 5).unwrap();
        fx.store
            .set_state(&meta(9), &root.thread, ThreadState::Resolved)
            .unwrap();
        fx.store
            .set_state(&meta(1), &root.thread, ThreadState::Open)
            .unwrap();
        assert_eq!(
            fx.store.thread(&root.thread).unwrap().state,
            ThreadState::Open
        );
    }

    #[test]
    fn a_record_is_read_from_the_worktree() {
        let fx = fixture();
        std::fs::write(fx.store.worktree.join("note.md"), "# hi\n").unwrap();
        assert_eq!(fx.store.read_record("note.md").unwrap(), b"# hi\n");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn replies_and_state_changes_fold_into_the_thread_in_id_order() {
        let fx = fixture();
        let root = create(&fx, 1).unwrap();
        let reply = fx.store.reply(&meta(2), &reply_body(&root.thread)).unwrap();
        assert_eq!(reply.record, RECORD);
        assert!(reply.anchor.is_none());
        fx.store
            .set_state(&meta(3), &root.thread, ThreadState::Resolved)
            .unwrap();
        assert_eq!(
            fx.store.thread(&root.thread).unwrap().state,
            ThreadState::Resolved
        );
        fx.store
            .set_state(&meta(4), &root.thread, ThreadState::Open)
            .unwrap();
        let thread = fx.store.thread(&root.thread).unwrap();
        assert_eq!(thread.state, ThreadState::Open);
        let kinds: Vec<_> = thread.events.iter().map(|event| event.kind).collect();
        assert_eq!(
            kinds,
            [
                CommentKind::Comment,
                CommentKind::Reply,
                CommentKind::Resolve,
                CommentKind::Reopen
            ]
        );
        assert_eq!(
            fx.store.reply(&meta(2), &reply_body(&root.thread)).unwrap(),
            reply
        );
        assert_eq!(files(&fx), 4);
    }

    #[test]
    fn an_unknown_or_hostile_thread_id_is_not_found() {
        let fx = fixture();
        create(&fx, 1).unwrap();
        for id in [
            "t00000000000000000000000009",
            "../x",
            "c00000000000000000000000001",
            "t",
        ] {
            assert_eq!(
                fx.store.thread(id).unwrap_err().class,
                ErrorClass::NotFound,
                "{id}"
            );
            assert_eq!(
                fx.store.reply(&meta(5), &reply_body(id)).unwrap_err().class,
                ErrorClass::NotFound
            );
        }
    }

    #[test]
    fn the_501st_thread_of_a_record_is_rate_limited_with_a_retry_hint() {
        let fx = fixture();
        for n in 1..=500 {
            seed(
                &fx,
                RECORD,
                &format!("c{n:026}"),
                &format!("t{n:026}"),
                CommentKind::Comment,
            );
        }
        let error = create(&fx, 900).unwrap_err();
        assert_eq!(error.class, ErrorClass::RateLimited);
        assert!(error.retry_after_seconds.is_some());
        let another = fx.store.create_with(
            &meta(901),
            &CommentCreate {
                path: "other.md".to_owned(),
                ..request()
            },
            "rev-1",
            projection,
        );
        assert!(another.is_ok());
    }

    #[test]
    fn the_clone_holds_at_most_20000_events_but_a_resend_still_answers() {
        let fx = fixture();
        let root = create(&fx, 1).unwrap();
        for n in 2..=20_000 {
            seed(
                &fx,
                "other.md",
                &format!("c{n:026}"),
                "t2",
                CommentKind::Reply,
            );
        }
        let error = fx
            .store
            .reply(&meta(40_000), &reply_body(&root.thread))
            .unwrap_err();
        assert_eq!(error.class, ErrorClass::RateLimited);
        assert!(error.retry_after_seconds.is_some());
        assert_eq!(create(&fx, 1).unwrap(), root);
    }

    #[test]
    fn the_sweep_deletes_threads_resolved_over_90_days_ago_whole() {
        let fx = fixture();
        let old = create(&fx, 1).unwrap();
        fx.store.reply(&meta(2), &reply_body(&old.thread)).unwrap();
        fx.store
            .set_state(&meta(3), &old.thread, ThreadState::Resolved)
            .unwrap();
        let open = create(&fx, 4).unwrap();
        let reopened = create(&fx, 5).unwrap();
        fx.store
            .set_state(&meta(6), &reopened.thread, ThreadState::Resolved)
            .unwrap();
        fx.store
            .set_state(&meta(7), &reopened.thread, ThreadState::Open)
            .unwrap();
        assert_eq!(fx.store.sweep(days_from_now(89)).unwrap(), 0);
        assert_eq!(files(&fx), 7);
        assert_eq!(fx.store.sweep(days_from_now(91)).unwrap(), 1);
        assert_eq!(
            fx.store.thread(&old.thread).unwrap_err().class,
            ErrorClass::NotFound
        );
        let left: Vec<_> = fx
            .store
            .threads(RECORD)
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(left, [open.thread, reopened.thread]);
        assert_eq!(files(&fx), 4);
    }

    #[test]
    fn the_sweep_removes_the_directory_of_a_record_it_emptied_and_frees_the_limit() {
        let fx = fixture();
        let root = create(&fx, 1).unwrap();
        fx.store
            .set_state(&meta(2), &root.thread, ThreadState::Resolved)
            .unwrap();
        assert_eq!(fx.store.sweep(days_from_now(91)).unwrap(), 1);
        assert_eq!(fx.store.record_dirs().unwrap().len(), 0);
        assert_eq!(fx.store.sweep(days_from_now(91)).unwrap(), 0);
        assert!(create(&fx, 3).is_ok());
    }

    #[test]
    fn the_sweep_keeps_what_it_cannot_date() {
        let fx = fixture();
        let root = create(&fx, 1).unwrap();
        let resolve = fx
            .store
            .set_state(&meta(2), &root.thread, ThreadState::Resolved)
            .unwrap();
        let path = paths::comment_file(&fx.store.common_dir, RECORD, &resolve.id).unwrap();
        let undated = CommentEvent {
            created: "not a time".to_owned(),
            ..resolve
        };
        runfiles::replace_json(&path, &undated).unwrap();
        assert_eq!(fx.store.sweep(days_from_now(400)).unwrap(), 0);
    }

    #[test]
    fn the_snapshot_carries_the_threads_and_the_newest_event_id_as_its_rev() {
        let fx = fixture();
        assert_eq!(fx.store.snapshot(RECORD).unwrap().rev, None);
        let root = create(&fx, 1).unwrap();
        let reply = fx.store.reply(&meta(2), &reply_body(&root.thread)).unwrap();
        let state = Arc::new(Store::new(&Config::new(
            &fx.store.worktree,
            &fx.store.common_dir,
        )));
        let answer = (state.provider())(RECORD).unwrap();
        assert_eq!(answer.rev.as_deref(), Some(reply.id.as_str()));
        assert_eq!(answer.state["record"], RECORD);
        assert_eq!(
            answer.state["threads"][0]["events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(answer.state["threads"][0]["state"], "open");
    }

    #[test]
    fn a_file_named_for_another_id_is_skipped_not_folded() {
        let fx = fixture();
        let root = create(&fx, 1).unwrap();
        let dir = paths::comments_dir(&fx.store.common_dir, RECORD);
        std::fs::copy(dir.join(format!("{}.json", root.id)), dir.join("c9.json")).unwrap();
        std::fs::write(dir.join("junk.json"), "{").unwrap();
        assert_eq!(fx.store.threads(RECORD).unwrap()[0].events.len(), 1);
    }
}
