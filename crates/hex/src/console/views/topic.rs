//! The `record` topic: the snapshot of a record's blocks and the
//! `record.changed` event the watcher's touches turn into.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::console::ConsoleState;
use crate::console::error::{Error, ErrorClass};
use crate::console::hub::ProviderState;
use crate::console::model::AnchorState;
use crate::console::proto::{
    BlockUpdate, RecordChanged, RecordRemoved, ServerEvent, ThreadStateEvent, Topic,
};
use crate::console::records::RecordTouched;

use super::record::{Built, PageBlock, build};

/// Records whose baseline is kept at once. A record snapshotted and then left is dropped by the
/// next touch with nobody watching; this bounds the ones no touch ever reaches. A dropped
/// baseline only makes the next touch send everything.
const MAX_BASELINES: usize = 64;

/// Makes room in `map` for `key`: a full map of other records starts over.
fn make_room<V>(map: &mut HashMap<String, V>, key: &str) {
    if map.len() >= MAX_BASELINES && !map.contains_key(key) {
        map.clear();
    }
}

/// What clients last received of each record, to send only what changed.
pub(super) struct RecordTopic {
    state: Arc<ConsoleState>,
    seen: Mutex<HashMap<String, Vec<PageBlock>>>,
    /// The anchor state of each thread, by record, as clients last heard it.
    anchors: Mutex<HashMap<String, HashMap<String, AnchorState>>>,
}

impl RecordTopic {
    pub(super) fn new(state: &Arc<ConsoleState>) -> Self {
        Self {
            state: Arc::clone(state),
            seen: Mutex::new(HashMap::new()),
            anchors: Mutex::new(HashMap::new()),
        }
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<PageBlock>>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn anchors(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashMap<String, AnchorState>>> {
        self.anchors.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends `thread.state` for each thread whose anchor sits in another state
    /// than clients last heard. A thread never heard of counts as `anchored`,
    /// which the `comment` event that opened it carried.
    fn publish_anchor_states(&self, path: &str, built: &Built) {
        let moved: Vec<ThreadStateEvent> = {
            let mut all = self.anchors();
            make_room(&mut all, path);
            let known = all.entry(path.to_owned()).or_default();
            built
                .places
                .iter()
                .filter_map(|place| {
                    let now = place.anchor?;
                    let before = known.insert(place.thread.clone(), now);
                    (before.unwrap_or(AnchorState::Anchored) != now).then(|| ThreadStateEvent {
                        thread: place.thread.clone(),
                        state: place.state,
                        anchor_state: Some(now),
                    })
                })
                .collect()
        };
        for event in moved {
            self.state
                .hub
                .publish(Topic::Comments, path, ServerEvent::ThreadState(event));
        }
    }

    /// The full state of the record at `path`; it becomes the baseline of the next diff.
    pub(super) fn snapshot(&self, path: &str) -> Result<ProviderState, Error> {
        let built = build(&self.state, path)?;
        // A record outside the homes is watched from its first snapshot.
        self.state.records.track(path, &built.model.rev);
        let state = serde_json::to_value(RecordChanged {
            path: path.to_owned(),
            rev: built.model.rev.clone(),
            order: built.blocks.iter().map(|block| block.key.clone()).collect(),
            blocks: built.blocks.iter().map(update).collect(),
        })?;
        let mut seen = self.seen();
        make_room(&mut seen, path);
        seen.insert(path.to_owned(), built.blocks);
        drop(seen);
        Ok(ProviderState {
            rev: Some(built.model.rev),
            state,
        })
    }

    /// Publishes what the touch changed: only the blocks whose HTML differs
    /// from what clients hold, with every key in `order`. With nobody
    /// subscribed nothing is rendered and the baseline is dropped, so the next
    /// snapshot starts clean.
    pub(super) fn touched(&self, touch: &RecordTouched) {
        let hub = &self.state.hub;
        let watching_blocks = hub.subscribers(Topic::Record, &touch.path) > 0;
        let watching_threads = hub.subscribers(Topic::Comments, &touch.path) > 0;
        if !watching_threads {
            self.anchors().remove(&touch.path);
        }
        if !watching_blocks {
            self.seen().remove(&touch.path);
            if !watching_threads {
                return;
            }
        }
        match build(&self.state, &touch.path) {
            Ok(built) => {
                if watching_threads {
                    self.publish_anchor_states(&touch.path, &built);
                }
                if !watching_blocks {
                    return;
                }
                let before = {
                    let mut seen = self.seen();
                    make_room(&mut seen, &touch.path);
                    seen.insert(touch.path.clone(), built.blocks.clone())
                };
                let blocks = built
                    .blocks
                    .iter()
                    .filter(|block| {
                        before
                            .as_ref()
                            .is_none_or(|old| !old.iter().any(|known| known == *block))
                    })
                    .map(update)
                    .collect();
                hub.publish(
                    Topic::Record,
                    &touch.path,
                    ServerEvent::RecordChanged(RecordChanged {
                        path: touch.path.clone(),
                        rev: built.model.rev,
                        order: built.blocks.iter().map(|block| block.key.clone()).collect(),
                        blocks,
                    }),
                );
            }
            Err(error) if error.class == ErrorClass::NotFound => {
                self.seen().remove(&touch.path);
                hub.publish(
                    Topic::Record,
                    &touch.path,
                    ServerEvent::RecordRemoved(RecordRemoved {
                        path: touch.path.clone(),
                    }),
                );
            }
            Err(error) => {
                tracing::warn!(%error, path = %touch.path, "a touched record could not be rendered");
            }
        }
    }
}

fn update(block: &PageBlock) -> BlockUpdate {
    BlockUpdate {
        key: block.key.clone(),
        html: block.html.clone(),
    }
}

/// Registers the snapshot provider of the `record` topic and starts turning
/// the watcher's touches into `record.changed` events, until `token` is
/// cancelled. The caller holds the handle and awaits it at shutdown. Needs a
/// running tokio runtime.
pub fn register(state: &Arc<ConsoleState>, token: CancellationToken) -> JoinHandle<()> {
    let topic = Arc::new(RecordTopic::new(state));
    let provider = Arc::clone(&topic);
    state
        .hub
        .register_snapshot(Topic::Record, Arc::new(move |path| provider.snapshot(path)));
    // A reconnect of an unchanged record is answered from its revision alone.
    let probed = Arc::clone(state);
    state.hub.register_rev_probe(
        Topic::Record,
        Arc::new(move |path| {
            let rev = probed.records.view_model(path).ok()?.rev;
            // A record outside the homes is watched from its first subscribe.
            probed.records.track(path, &rev);
            Some(rev)
        }),
    );
    // Subscribed before the task starts, so no touch between here and the first poll is lost.
    let mut touches = state.records.subscribe_touched();
    // A comment moves the anchor marks in the record's blocks: render again as if the file was touched.
    let mut comments = state.hub.subscribe_comment_changes();
    let (marks, marks_token) = (Arc::clone(&topic), token.clone());
    tokio::spawn(async move {
        loop {
            let path = tokio::select! {
                () = marks_token.cancelled() => break,
                received = comments.recv() => match received {
                    Ok(path) => path,
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                },
            };
            let work = Arc::clone(&marks);
            let touch = RecordTouched {
                path,
                rev: String::new(),
            };
            if let Err(error) = tokio::task::spawn_blocking(move || work.touched(&touch)).await {
                tracing::warn!(%error, "rendering a commented record panicked");
            }
        }
    });
    tokio::spawn(async move {
        loop {
            let touch = tokio::select! {
                () = token.cancelled() => break,
                received = touches.recv() => received,
            };
            match touch {
                Ok(touch) => {
                    let work = Arc::clone(&topic);
                    if let Err(error) =
                        tokio::task::spawn_blocking(move || work.touched(&touch)).await
                    {
                        tracing::warn!(%error, "rendering a touched record panicked");
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    // The missed paths are unknown: dropping every baseline makes the next
                    // touch of any record send all its blocks.
                    tracing::warn!(missed, "record touches were dropped; baselines reset");
                    topic.seen().clear();
                }
                Err(RecvError::Closed) => break,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baselines_stay_bounded_and_a_known_record_keeps_its_own() {
        let mut map: HashMap<String, u8> = HashMap::new();
        for n in 0..MAX_BASELINES {
            make_room(&mut map, &format!("r{n}"));
            map.insert(format!("r{n}"), 1);
        }
        make_room(&mut map, "r0");
        assert_eq!(
            map.len(),
            MAX_BASELINES,
            "a record already held starts nothing over"
        );
        make_room(&mut map, "new");
        map.insert("new".to_owned(), 1);
        assert_eq!(map.len(), 1, "a full map starts over for a new record");
    }
}
