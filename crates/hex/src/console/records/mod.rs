//! Records: type detection, plan and step state derived from the spine's
//! readers, and the watcher that publishes changes. Records never calls the
//! activity module; the caller passes the active agents in.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use tokio::sync::broadcast;
use tokio_util::sync::{CancellationToken, DropGuard};

use super::Config;
use super::error::Error;
use super::hub::{Hub, ProviderState};
use super::model::{ActiveAgents, RecordType};
use super::proto::{PlanStateData, ServerEvent, Topic, limits};
use crate::state::homes::{Homes, homes};
use crate::state::memory::MEMORY;
use crate::state::plans::active_plan_pointers;

mod detect;
pub mod legacy;
pub(crate) mod relations;
mod state;
mod watch;

/// How a record's type was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detected {
    /// The type.
    pub record_type: RecordType,
    /// True when the path is in one type's home and the content carries another's signature.
    pub unexpected_location: bool,
    /// True when no signature matched and the record shows as `untyped`.
    pub untyped: bool,
}

/// Everything a view needs of one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewModel {
    /// Repo-relative path.
    pub path: String,
    /// How the type was decided.
    pub detected: Detected,
    /// SHA-256 of the record bytes.
    pub rev: String,
    /// The record text.
    pub source: String,
}

/// A watched record changed on disk; views turn it into `record.changed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordTouched {
    /// Repo-relative path.
    pub path: String,
    /// SHA-256 of the new bytes.
    pub rev: String,
}

/// The type of the record at `rel_path` with text `source`, by the default
/// homes: the signature types a record whichever folder it sits in.
pub(crate) fn type_of(rel_path: &str, source: &str) -> RecordType {
    detect::detect(&homes(None), rel_path, source).record_type
}

/// Keeps the watcher alive; dropping it stops the watch.
#[derive(Debug)]
pub struct WatchHandle {
    _stop: DropGuard,
}

/// What the watcher thread and the snapshot provider share.
struct Core {
    root: PathBuf,
    homes: Homes,
    git_dir: PathBuf,
    common_dir: PathBuf,
    agents: Mutex<ActiveAgents>,
    /// Records outside the homes that a client holds open, with the rev it was given.
    tracked: Mutex<BTreeMap<String, String>>,
    /// Wakes the watcher thread when [`Records::track`] adds a path.
    wake: OnceLock<SyncSender<Vec<PathBuf>>>,
    /// The edges index of the latest homes revision.
    edges: relations::Cache,
}

/// Records outside the homes the watcher follows; a further one is not tracked.
const MAX_TRACKED: usize = 512;

impl Core {
    fn detect(&self, rel_path: &str, source: &str) -> Detected {
        // A record read stops one byte past the limit, so a longer source is
        // only part of its file: typing it would build plan pages from a fragment.
        if source.len() > limits::MAX_RECORD_BYTES {
            return Detected {
                record_type: RecordType::Generic,
                unexpected_location: false,
                untyped: true,
            };
        }
        detect::detect(&self.homes, rel_path, source)
    }

    fn agents(&self) -> ActiveAgents {
        self.agents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn plan_state(&self, rel_path: &str, agents: &ActiveAgents) -> Result<PlanStateData, Error> {
        let text = state::read_record(&self.root, rel_path)?;
        if self.detect(rel_path, &text).record_type != RecordType::Plan {
            return Err(Error::invalid_input(format!("{rel_path} is not a plan")));
        }
        state::plan_state(&self.root, rel_path, &text, agents)
    }

    /// The repo-relative path of the first `Active plan:` that is a file.
    fn active_plan(&self) -> Option<String> {
        let memory = self.root.join(MEMORY);
        active_plan_pointers(&self.root, memory.is_file().then_some(memory.as_path()))
            .into_iter()
            .filter(|pointer| pointer.exists)
            .find_map(|pointer| {
                [pointer.path.clone(), format!(".agents/{}", pointer.path)]
                    .into_iter()
                    .find(|rel| self.root.join(rel).is_file())
            })
    }
}

/// The git directory of the worktree at `root`: `.git` itself, or the target
/// of a `.git` file; the common directory when neither reads.
fn git_dir_of(root: &std::path::Path, common_dir: &std::path::Path) -> PathBuf {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return dot_git;
    }
    std::fs::read_to_string(&dot_git)
        .ok()
        .and_then(|text| {
            text.trim()
                .strip_prefix("gitdir:")
                .map(|dir| root.join(dir.trim()))
        })
        .unwrap_or_else(|| common_dir.to_path_buf())
}

/// The record store and watcher.
pub struct Records {
    core: Arc<Core>,
    hub: Arc<Hub>,
    touched: broadcast::Sender<RecordTouched>,
}

impl fmt::Debug for Records {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Records")
            .field("root", &self.core.root)
            .finish_non_exhaustive()
    }
}

/// Touched events a slow subscriber may fall behind by.
const TOUCHED_QUEUE: usize = 256;

impl Records {
    /// The records of the configured worktree, publishing to `hub`. Registers
    /// the snapshot provider of the plan topic on `hub`.
    #[must_use]
    pub fn new(config: &Config, hub: Arc<Hub>) -> Self {
        let memory = config.worktree.join(MEMORY);
        let core = Arc::new(Core {
            root: config.worktree.clone(),
            homes: homes(memory.is_file().then_some(memory.as_path())),
            git_dir: git_dir_of(&config.worktree, &config.common_dir),
            common_dir: config.common_dir.clone(),
            agents: Mutex::new(ActiveAgents::default()),
            tracked: Mutex::new(BTreeMap::new()),
            wake: OnceLock::new(),
            edges: relations::Cache::default(),
        });
        let provider = Arc::clone(&core);
        hub.register_snapshot(
            Topic::Plan,
            Arc::new(move |key| {
                let data = provider.plan_state(key, &provider.agents())?;
                let state = serde_json::to_value(&data)?;
                Ok(ProviderState {
                    rev: Some(data.rev),
                    state,
                })
            }),
        );
        Self {
            core,
            hub,
            touched: broadcast::channel(TOUCHED_QUEUE).0,
        }
    }

    /// Sets the agents that mark steps `active` in the plan state the watcher
    /// publishes and the plan snapshot serves. When the agent holding a step
    /// changes, each plan someone listens to gets its new state at once; a
    /// tool change alone does not move the plan state and publishes nothing.
    pub fn set_active_agents(&self, agents: ActiveAgents) {
        let holders = |set: &ActiveAgents| -> Vec<(String, String)> {
            set.by_step
                .iter()
                .map(|(step, agent)| (step.clone(), agent.agent_id.clone()))
                .collect()
        };
        let moved = {
            let mut held = self
                .core
                .agents
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let moved = holders(&held) != holders(&agents);
            *held = agents;
            moved
        };
        if moved {
            self.publish_plans(&self.core.agents());
        }
    }

    // shortcut: lists the plans home one level deep, so a plan nested lower gets no live push until the watcher sees a change
    fn publish_plans(&self, agents: &ActiveAgents) {
        let home = self.core.homes.plans.path.trim_matches('/');
        let Ok(entries) = std::fs::read_dir(self.core.root.join(home)) else {
            return;
        };
        let mut plans: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            })
            .map(|name| format!("{home}/{name}"))
            .collect();
        plans.sort();
        for rel in plans {
            if self.hub.subscribers(Topic::Plan, &rel) == 0 {
                continue;
            }
            let Ok(data) = self.core.plan_state(&rel, agents) else {
                continue;
            };
            if self.hub.rev(Topic::Plan, &rel).as_deref() != Some(data.rev.as_str()) {
                self.hub
                    .publish(Topic::Plan, &rel, ServerEvent::PlanState(data));
            }
        }
    }

    /// The edges index of the current homes revision.
    #[must_use]
    pub(crate) fn index(&self) -> Arc<relations::Index> {
        let core = &self.core;
        core.edges.get(&core.root, &core.homes, &core.git_dir)
    }

    /// The type of the record at `rel_path` with text `source`.
    #[must_use]
    pub fn detect(&self, rel_path: &str, source: &str) -> Detected {
        self.core.detect(rel_path, source)
    }

    /// Reads the record at `rel_path`.
    ///
    /// # Errors
    /// `not_found` for a missing record, `policy` for a forbidden path.
    pub fn view_model(&self, rel_path: &str) -> Result<ViewModel, Error> {
        let source = state::read_record(&self.core.root, rel_path)?;
        Ok(ViewModel {
            path: rel_path.to_owned(),
            detected: self.detect(rel_path, &source),
            rev: state::sha256_hex(source.as_bytes()),
            source,
        })
    }

    /// The pipeline of the active plan whose worktree holds `cwd`, with its
    /// first step not done (C-3044 rule 2). Only a `cwd` under the worktrees
    /// home reads the plan.
    // shortcut: the plan graph is re-read per call, so a cache keyed by plan rev when ingest shows it
    #[must_use]
    pub fn place(&self, cwd: &std::path::Path) -> Option<(String, Option<String>)> {
        let home = self.core.homes.path(&self.core.root, "worktrees")?;
        if !cwd.starts_with(home) {
            return None;
        }
        state::place(&self.core.root, &self.core.active_plan()?, cwd)
    }

    /// The live state of the plan at `rel_path`, with `agents` marking active steps.
    ///
    /// # Errors
    /// `not_found` for a missing plan, `invalid_input` when the file is not a plan.
    pub fn plan_state(
        &self,
        rel_path: &str,
        agents: &ActiveAgents,
    ) -> Result<PlanStateData, Error> {
        self.core.plan_state(rel_path, agents)
    }

    /// Starts the watcher; it runs until `token` is cancelled or the handle drops.
    ///
    /// # Errors
    /// `unavailable` when the watcher thread cannot start.
    pub fn watch(&self, token: CancellationToken) -> Result<WatchHandle, Error> {
        watch::start(
            Arc::clone(&self.core),
            Arc::clone(&self.hub),
            self.touched.clone(),
            token,
        )
    }

    /// Makes the watcher follow the record at `rel_path`, which a client opened
    /// with content of revision `rev`. The homes are watched anyway; a record
    /// outside them (`docs/notes.md`) is watched from now on, and an edit made
    /// since `rev` is published as soon as the watch is set.
    pub fn track(&self, rel_path: &str, rev: &str) {
        let core = &self.core;
        let mut tracked = core.tracked.lock().unwrap_or_else(PoisonError::into_inner);
        if tracked.contains_key(rel_path) || tracked.len() >= MAX_TRACKED {
            return;
        }
        tracked.insert(rel_path.to_owned(), rev.to_owned());
        drop(tracked);
        if let Some(wake) = core.wake.get() {
            // A full queue means the watcher is busy and takes the path with its next batch.
            let _ = wake.try_send(Vec::new());
        }
    }

    /// A receiver of [`RecordTouched`] events.
    #[must_use]
    pub fn subscribe_touched(&self) -> broadcast::Receiver<RecordTouched> {
        self.touched.subscribe()
    }
}
