//! The watcher: directory watches over the record homes, the git refs and
//! `HEAD`, content hashes to drop no-op writes, and a poll as the safety net.
//! It publishes [`RecordTouched`], `record.removed` and `plan.state`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use super::relations::{is_active, kind_word, meta};
use super::state::sha256_hex;
use super::{Core, RecordTouched, WatchHandle};
use crate::console::error::Error;
use crate::console::hub::Hub;
use crate::console::model::RecordType;
use crate::console::proto::{RecordChange, RecordRemoved, RecordsChanged, ServerEvent, Topic};
use crate::state::homes::Homes;

type Deb = Debouncer<RecommendedWatcher, RecommendedCache>;

/// Quiet time before the debouncer reports a burst of events.
const DEBOUNCE: Duration = Duration::from_millis(50);
/// How often the thread looks at the cancel token while idle.
const TICK: Duration = Duration::from_millis(200);
/// Full rescan interval while the watches work.
const POLL_WATCHING: Duration = Duration::from_secs(5);
/// Full rescan interval while a watch could not be set up.
const POLL_DEGRADED: Duration = Duration::from_millis(250);
/// Event batches queued between the watcher callback and the thread.
const QUEUE: usize = 256;
/// Directory depth below a home that a scan follows.
const MAX_DEPTH: usize = 12;

/// Starts the watcher thread. The baseline is read and the watches are set
/// before this returns, so a write after it is seen.
pub(super) fn start(
    core: Arc<Core>,
    hub: Arc<Hub>,
    touched: broadcast::Sender<RecordTouched>,
    token: CancellationToken,
) -> Result<WatchHandle, Error> {
    let stop = CancellationToken::new();
    let (tx, rx) = mpsc::sync_channel(QUEUE);
    let dirty = Arc::new(AtomicBool::new(false));
    let debouncer = {
        let (tx, dirty) = (tx.clone(), Arc::clone(&dirty));
        new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
            let paths = if let Ok(events) = result {
                events.into_iter().flat_map(|e| e.event.paths).collect()
            } else {
                dirty.store(true, Ordering::Release);
                Vec::new()
            };
            if tx.try_send(paths).is_err() {
                dirty.store(true, Ordering::Release);
            }
        })
        .ok()
    };
    let dirs = home_dirs(&core.root, &core.homes);
    // A second watcher keeps the first one's wake channel; its own paths wait for a scan.
    let _ = core.wake.set(tx.clone());
    let mut watcher = Watcher {
        core,
        hub,
        touched,
        token,
        stop: stop.clone(),
        dirs,
        known: BTreeMap::new(),
        metas: BTreeMap::new(),
        plans: BTreeSet::new(),
        plan_revs: BTreeMap::new(),
        refs: String::new(),
        debouncer,
        watched: BTreeMap::new(),
        degraded: true,
        last_scan: Instant::now(),
        adopted: BTreeSet::new(),
        _tx: tx,
    };
    watcher.adopt_tracked();
    watcher.sync_watches();
    watcher.baseline();
    std::thread::Builder::new()
        .name("hex-records-watch".to_owned())
        .spawn(move || watcher.run(&rx, &dirty))
        .map_err(|error| {
            Error::unavailable(format!("the records watcher did not start: {error}"))
        })?;
    Ok(WatchHandle {
        _stop: stop.drop_guard(),
    })
}

/// The record homes under the root, nested ones folded into their parent.
fn home_dirs(root: &Path, homes: &Homes) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = [
        &homes.plans,
        &homes.adrs,
        &homes.research,
        &homes.discussions,
        &homes.goals,
        &homes.specs,
        &homes.reviews,
    ]
    .into_iter()
    .map(|home| home.path.trim_matches('/'))
    // A home of "." is the whole worktree: watching it would walk `target/`.
    .filter(|path| !path.is_empty() && *path != ".")
    .map(|path| root.join(path))
    .collect();
    dirs.sort();
    dirs.dedup();
    let all = dirs.clone();
    dirs.retain(|dir| {
        !all.iter()
            .any(|other| other != dir && dir.starts_with(other))
    });
    dirs
}

fn files_under(dir: &Path, md_only: bool, out: &mut Vec<PathBuf>, depth: usize) {
    // An unreadable directory is skipped: the next scan tries it again.
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                files_under(&path, md_only, out, depth + 1);
            }
        } else if kind.is_file() && (!md_only || path.extension().is_some_and(|e| e == "md")) {
            out.push(path);
        }
    }
}

/// One hash over every loose ref, `packed-refs` and `HEAD`.
fn refs_signature(core: &Core) -> String {
    let mut files = Vec::new();
    files_under(&core.common_dir.join("refs"), false, &mut files, 0);
    files.sort();
    files.push(core.git_dir.join("HEAD"));
    files.push(core.common_dir.join("packed-refs"));
    let mut buf = Vec::new();
    for file in files {
        buf.extend(file.to_string_lossy().as_bytes());
        buf.push(0);
        if let Ok(bytes) = fs::read(&file) {
            buf.extend(bytes);
        }
        buf.push(0);
    }
    sha256_hex(&buf)
}

enum Kind {
    Git,
    Record(String),
    /// Something under a home that is not a record, or a home's ancestor.
    Home,
    Other,
}

struct Watcher {
    core: Arc<Core>,
    hub: Arc<Hub>,
    touched: broadcast::Sender<RecordTouched>,
    token: CancellationToken,
    stop: CancellationToken,
    dirs: Vec<PathBuf>,
    known: BTreeMap<String, String>,
    /// Kind, title, state and open count of each typed record, to tell what moved.
    metas: BTreeMap<String, (RecordType, String, String, usize)>,
    plans: BTreeSet<String>,
    plan_revs: BTreeMap<String, String>,
    refs: String,
    debouncer: Option<Deb>,
    watched: BTreeMap<PathBuf, bool>,
    degraded: bool,
    last_scan: Instant,
    /// Records outside the homes taken from `Core::tracked`, each watched through its directory.
    adopted: BTreeSet<String>,
    // Keeps the channel open when no debouncer holds a sender.
    _tx: SyncSender<Vec<PathBuf>>,
}

impl Watcher {
    fn run(mut self, rx: &Receiver<Vec<PathBuf>>, dirty: &AtomicBool) {
        loop {
            let batch = match rx.recv_timeout(TICK) {
                Ok(paths) => Some(paths),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if self.stopped() {
                return;
            }
            let overflow = dirty.swap(false, Ordering::AcqRel);
            if batch.is_none() && !overflow && self.last_scan.elapsed() < self.poll() {
                continue;
            }
            self.handle(batch.as_deref(), overflow);
        }
    }

    /// The caller's token was cancelled or the handle dropped.
    fn stopped(&self) -> bool {
        self.token.is_cancelled() || self.stop.is_cancelled()
    }

    fn poll(&self) -> Duration {
        if self.degraded {
            POLL_DEGRADED
        } else {
            POLL_WATCHING
        }
    }

    /// The watches the homes and git directories need now: a missing home is
    /// covered by its nearest existing ancestor until it appears.
    fn desired(&self) -> BTreeMap<PathBuf, bool> {
        let mut want: BTreeMap<PathBuf, bool> = BTreeMap::new();
        let mut add = |path: PathBuf, recursive: bool| {
            want.entry(path)
                .and_modify(|r| *r |= recursive)
                .or_insert(recursive);
        };
        let parents: Vec<PathBuf> = self
            .adopted
            .iter()
            .filter_map(|rel| self.core.root.join(rel).parent().map(Path::to_path_buf))
            .collect();
        for (dir, recursive) in self
            .dirs
            .iter()
            .map(|dir| (dir, true))
            .chain(parents.iter().map(|dir| (dir, false)))
        {
            let mut at = dir.as_path();
            while !at.is_dir() {
                match at.parent() {
                    Some(parent) => at = parent,
                    None => break,
                }
            }
            add(at.to_path_buf(), recursive && at == dir);
        }
        let refs = self.core.common_dir.join("refs");
        if refs.is_dir() {
            add(refs, true);
        }
        add(self.core.common_dir.clone(), false);
        add(self.core.git_dir.clone(), false);
        want
    }

    /// Brings the watches in line with the disk; true when any changed.
    fn sync_watches(&mut self) -> bool {
        let want = self.desired();
        let Some(debouncer) = self.debouncer.as_mut() else {
            return false;
        };
        let mut changed = false;
        let stale: Vec<PathBuf> = self
            .watched
            .iter()
            .filter(|(path, rec)| want.get(*path) != Some(*rec) || !path.is_dir())
            .map(|(path, _)| path.clone())
            .collect();
        for path in stale {
            // The directory may be gone already, which drops its watch.
            let _ = debouncer.unwatch(&path);
            self.watched.remove(&path);
            changed = true;
        }
        for (path, recursive) in want {
            if self.watched.contains_key(&path) {
                continue;
            }
            let mode = if recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            if debouncer.watch(&path, mode).is_ok() {
                self.watched.insert(path, recursive);
                changed = true;
            }
        }
        self.degraded = self.watched.len() < self.desired().len();
        changed
    }

    fn baseline(&mut self) {
        let mut files = Vec::new();
        for dir in &self.dirs {
            files_under(dir, true, &mut files, 0);
        }
        for path in files {
            let rel = rel_of(&self.core.root, &path);
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let kind = self.core.detect(&rel, &text).record_type;
            if kind == RecordType::Plan {
                self.plans.insert(rel.clone());
            }
            self.remember(&rel, kind, &text);
            self.known.insert(rel, sha256_hex(text.as_bytes()));
        }
        self.refs = refs_signature(&self.core);
        self.last_scan = Instant::now();
    }

    fn classify(&self, path: &Path) -> Kind {
        let core = &self.core;
        if path.starts_with(&core.common_dir) || path.starts_with(&core.git_dir) {
            let name = path.file_name().and_then(|n| n.to_str());
            let is_ref = path.starts_with(core.common_dir.join("refs"))
                || matches!(name, Some("HEAD" | "packed-refs"));
            return if is_ref { Kind::Git } else { Kind::Other };
        }
        if self.dirs.iter().any(|dir| path.starts_with(dir)) {
            return if path.extension().is_some_and(|e| e == "md") {
                Kind::Record(rel_of(&core.root, path))
            } else {
                Kind::Home
            };
        }
        if self.dirs.iter().any(|dir| dir.starts_with(path)) {
            return Kind::Home;
        }
        let rel = rel_of(&core.root, path);
        if self.adopted.contains(&rel) {
            return Kind::Record(rel);
        }
        if self
            .adopted
            .iter()
            .any(|tracked| core.root.join(tracked).starts_with(path))
        {
            return Kind::Home;
        }
        Kind::Other
    }

    /// Takes the records `Records::track` added since the last call; each starts
    /// at the rev its client was given, so an edit made since is published.
    /// True when it took any.
    fn adopt_tracked(&mut self) -> bool {
        let tracked = self
            .core
            .tracked
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut any = false;
        for (rel, rev) in tracked.iter() {
            if self.adopted.insert(rel.clone()) {
                self.known.entry(rel.clone()).or_insert_with(|| rev.clone());
                any = true;
            }
        }
        any
    }

    /// One wake: `paths` are the debounced event paths, `None` a poll tick.
    fn handle(&mut self, paths: Option<&[PathBuf]>, overflow: bool) {
        let adopted = self.adopt_tracked();
        let mut full = overflow || paths.is_none() || adopted;
        let mut git = full;
        let mut files = BTreeSet::new();
        for path in paths.unwrap_or_default() {
            // A watched directory that reports itself may have lost its watch.
            if self.watched.remove(path).is_some() {
                if let Some(debouncer) = self.debouncer.as_mut() {
                    // The watch may be gone with the directory already.
                    let _ = debouncer.unwatch(path);
                }
                full = true;
            }
            match self.classify(path) {
                Kind::Git => git = true,
                Kind::Record(rel) => {
                    files.insert(rel);
                }
                Kind::Home => full = true,
                Kind::Other => {}
            }
        }
        if self.sync_watches() {
            full = true;
            git = true;
        }
        if full {
            self.scan_all();
        } else {
            for rel in files {
                self.check_file(&rel);
            }
        }
        if git {
            self.check_refs();
        }
    }

    fn scan_all(&mut self) {
        self.last_scan = Instant::now();
        let mut files = Vec::new();
        for dir in &self.dirs {
            files_under(dir, true, &mut files, 0);
        }
        files.extend(
            self.adopted
                .iter()
                .map(|rel| self.core.root.join(rel))
                .filter(|path| path.is_file()),
        );
        files.sort();
        files.dedup();
        let found: BTreeSet<String> = files
            .iter()
            .map(|path| rel_of(&self.core.root, path))
            .collect();
        for rel in &found {
            self.check_file(rel);
        }
        let gone: Vec<String> = self
            .known
            .keys()
            .filter(|rel| !found.contains(*rel))
            .cloned()
            .collect();
        for rel in gone {
            self.remove(&rel);
        }
    }

    fn check_file(&mut self, rel: &str) {
        let path = self.core.root.join(rel);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.remove(rel);
                return;
            }
            Ok(_) | Err(_) => return,
        }
        let Ok(bytes) = fs::read(&path) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let rev = sha256_hex(text.as_bytes());
        if self.known.get(rel) == Some(&rev) || self.stopped() {
            return;
        }
        let created = self.known.insert(rel.to_owned(), rev.clone()).is_none();
        let kind = self.core.detect(rel, &text).record_type;
        let is_plan = kind == RecordType::Plan;
        self.announce(rel, kind, &text, created);
        if is_plan {
            self.plans.insert(rel.to_owned());
        } else {
            self.plans.remove(rel);
            self.plan_revs.remove(rel);
        }
        // No receiver is a normal state: views subscribe when a page opens.
        let _ = self.touched.send(RecordTouched {
            path: rel.to_owned(),
            rev,
        });
        if is_plan {
            self.publish_plan(rel);
        }
    }

    /// Notes the record's overview facts; false for a file that is no typed record.
    fn remember(&mut self, rel: &str, kind: RecordType, text: &str) -> bool {
        if kind == RecordType::Generic {
            self.metas.remove(rel);
            return false;
        }
        let (title, state, open) = meta(kind, text);
        self.metas
            .insert(rel.to_owned(), (kind, title, state, open));
        true
    }

    /// Tells the records topic what happened to `rel`; nothing for an untyped file.
    fn announce(&mut self, rel: &str, kind: RecordType, text: &str, created: bool) {
        let before = self.metas.get(rel).cloned();
        if !self.remember(rel, kind, text) {
            return;
        }
        let Some((kind, title, state, open)) = self.metas.get(rel).cloned() else {
            return;
        };
        let active = is_active(kind, &state);
        let prev = before.map(|(_, _, state, _)| state);
        let moved = prev.as_ref().filter(|old| **old != state).cloned();
        self.hub.publish(
            Topic::Records,
            "",
            ServerEvent::RecordsChanged(RecordsChanged {
                change: if created {
                    RecordChange::Created
                } else {
                    RecordChange::Changed
                },
                path: rel.to_owned(),
                kind: kind_word(kind).to_owned(),
                title,
                state,
                prev_state: moved,
                open: u32::try_from(open).unwrap_or(u32::MAX),
                active,
                updated: jiff::Timestamp::now()
                    .strftime("%Y-%m-%dT%H:%M:%SZ")
                    .to_string(),
            }),
        );
    }

    fn remove(&mut self, rel: &str) {
        if self.known.remove(rel).is_none() || self.stopped() {
            return;
        }
        if let Some((kind, title, state, open)) = self.metas.remove(rel) {
            self.hub.publish(
                Topic::Records,
                "",
                ServerEvent::RecordsChanged(RecordsChanged {
                    change: RecordChange::Removed,
                    path: rel.to_owned(),
                    kind: kind_word(kind).to_owned(),
                    title,
                    state,
                    prev_state: None,
                    open: u32::try_from(open).unwrap_or(u32::MAX),
                    active: false,
                    updated: String::new(),
                }),
            );
        }
        self.plans.remove(rel);
        self.plan_revs.remove(rel);
        self.hub.publish(
            Topic::Record,
            rel,
            ServerEvent::RecordRemoved(RecordRemoved {
                path: rel.to_owned(),
            }),
        );
    }

    /// Publishes the plan's state when someone listens and it differs from
    /// the last publish; a plan that does not parse keeps its last state.
    fn publish_plan(&mut self, rel: &str) {
        if self.hub.subscribers(Topic::Plan, rel) == 0 {
            self.plan_revs.remove(rel);
            return;
        }
        let Ok(data) = self.core.plan_state(rel, &self.core.agents()) else {
            return;
        };
        if self.plan_revs.get(rel) == Some(&data.rev) || self.stopped() {
            return;
        }
        self.plan_revs.insert(rel.to_owned(), data.rev.clone());
        self.hub
            .publish(Topic::Plan, rel, ServerEvent::PlanState(data));
    }

    fn check_refs(&mut self) {
        let signature = refs_signature(&self.core);
        if signature == self.refs {
            return;
        }
        self.refs = signature;
        for rel in self.plans.clone() {
            self.publish_plan(&rel);
        }
    }
}

/// The repo-relative, `/`-separated form of `path`.
fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::homes::homes;

    #[test]
    fn the_reviews_home_is_watched() {
        let dirs = home_dirs(Path::new("/r"), &homes(None));
        assert!(
            dirs.contains(&PathBuf::from("/r/.agents/reviews")),
            "{dirs:?}"
        );
    }
}
