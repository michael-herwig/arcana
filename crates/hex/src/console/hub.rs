//! The hub: fan-out of server events to the subscribers of a topic, the
//! revision each topic stands at, and the registry of snapshot providers.
//! Publishers never know who listens; a topic with no subscriber costs a
//! revision update and nothing else.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tokio::sync::broadcast;

use super::error::Error;
use super::model::{Author, excerpt};
use super::proto::{ServerEvent, ThreadReply, Topic, limits};

/// Events a subscriber may fall behind by before its receiver reports `Lagged`.
pub const DEFAULT_QUEUE: usize = limits::MAX_OUTBOUND_EVENTS;

/// One published event with the topic's revision after it.
#[derive(Debug, Clone, PartialEq)]
pub struct HubEvent {
    /// Position in the hub's publish order, across every topic.
    pub seq: u64,
    /// The topic.
    pub topic: Topic,
    /// The key, `""` for a topic without one.
    pub key: String,
    /// The topic's revision after this event, when it has one.
    pub rev: Option<String>,
    /// The event.
    pub event: ServerEvent,
}

/// A subscriber's queue. `recv` and `try_recv` report `Lagged(n)` when `n`
/// events were dropped because the subscriber fell behind; the socket closes
/// with 4008 then.
pub type Receiver = broadcast::Receiver<Arc<HubEvent>>;

/// What a snapshot provider returns: the topic's revision and its full state.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderState {
    /// The revision of `state`; `None` for a topic without one.
    pub rev: Option<String>,
    /// The state a client replaces its copy with.
    pub state: Value,
}

/// Builds the state of one key of a topic.
pub type SnapshotProvider = Arc<dyn Fn(&str) -> Result<ProviderState, Error> + Send + Sync>;

/// The current revision of one key of a topic, found without building its state.
pub type RevProbe = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The body of a snapshot answer.
#[derive(Debug, Clone, PartialEq)]
pub enum SnapshotBody {
    /// The client's `rev` matches.
    Unchanged,
    /// The full state.
    Full(Value),
    /// The state does not fit a frame: the client fetches it over HTTP.
    Refetch,
}

/// The answer to one subscription.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotAnswer {
    /// The topic's revision now.
    pub rev: Option<String>,
    /// What the client gets.
    pub body: SnapshotBody,
}

type Key = (Topic, String);

#[derive(Default)]
struct Inner {
    channels: HashMap<Key, broadcast::Sender<Arc<HubEvent>>>,
    revs: HashMap<Key, String>,
    counters: HashMap<Topic, u64>,
    published: u64,
    providers: HashMap<Topic, SnapshotProvider>,
    probes: HashMap<Topic, RevProbe>,
}

/// The fan-out hub. Cheap to share behind an `Arc`.
pub struct Hub {
    capacity: usize,
    inner: Mutex<Inner>,
    /// The record path of every comment or thread-state event, for the views that must redraw anchors.
    comment_taps: broadcast::Sender<String>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    /// A hub whose subscribers queue [`DEFAULT_QUEUE`] events.
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_QUEUE)
    }

    /// A hub whose subscribers queue `capacity` events; at least 1.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            inner: Mutex::new(Inner::default()),
            comment_taps: broadcast::channel(capacity.max(1)).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn key(topic: Topic, key: &str) -> Key {
        (topic, if topic.keyed() { key } else { "" }.to_owned())
    }

    /// Publishes `event` to the subscribers of `(topic, key)` and moves the
    /// topic's revision: `record.changed` sets the record's `rev`,
    /// `record.removed` clears it, `comment` sets the last event id,
    /// `plan.state` sets the plan's `rev`, and every event on `inbox` or
    /// `activity` counts up. A topic nobody listens to only has its revision updated.
    pub fn publish(&self, topic: Topic, key: &str, event: ServerEvent) {
        // A page that does not watch the record's comments still hears of an agent's reply.
        let reply = match (&event, topic) {
            (ServerEvent::Comment(push), Topic::Comments) if push.event.author == Author::Agent => {
                Some(ThreadReply {
                    record: push.event.record.clone(),
                    thread: push.event.thread.clone(),
                    id: push.event.id.clone(),
                    excerpt: excerpt(&push.event.body),
                })
            }
            _ => None,
        };
        if topic == Topic::Comments
            && matches!(event, ServerEvent::Comment(_) | ServerEvent::ThreadState(_))
        {
            // No receiver is a normal state.
            let _ = self.comment_taps.send(key.to_owned());
        }
        self.publish_one(topic, key, event);
        if let Some(reply) = reply {
            self.publish_one(Topic::Inbox, "", ServerEvent::ThreadReply(reply));
        }
    }

    fn publish_one(&self, topic: Topic, key: &str, event: ServerEvent) {
        let key = Self::key(topic, key);
        let mut inner = self.lock();
        let rev = match (&event, topic) {
            (ServerEvent::RecordChanged(changed), _) => Some(changed.rev.clone()),
            (ServerEvent::RecordRemoved(_), _) => None,
            (ServerEvent::Comment(push), _) => Some(push.event.id.clone()),
            (ServerEvent::PlanState(state), _) => Some(state.rev.clone()),
            (_, Topic::Inbox | Topic::Activity | Topic::Records) => {
                let counter = inner.counters.entry(topic).or_insert(0);
                *counter += 1;
                Some(counter.to_string())
            }
            _ => inner.revs.get(&key).cloned(),
        };
        match &rev {
            Some(rev) => {
                inner.revs.insert(key.clone(), rev.clone());
            }
            None => {
                inner.revs.remove(&key);
            }
        }
        inner.published += 1;
        // Assigned and sent under one lock, so channel order follows `seq`.
        let message = Arc::new(HubEvent {
            seq: inner.published,
            topic,
            key: key.1.clone(),
            rev,
            event,
        });
        // A send fails only when every receiver is gone; the channel goes with them.
        let sent = inner.channels.get(&key).map(|sender| sender.send(message));
        if matches!(sent, Some(Err(_))) {
            inner.channels.remove(&key);
        }
    }

    /// A receiver of the record path of each comment or thread-state event published from now on.
    #[must_use]
    pub fn subscribe_comment_changes(&self) -> broadcast::Receiver<String> {
        self.comment_taps.subscribe()
    }

    /// A receiver of the events of `(topic, key)` published from now on.
    #[must_use]
    pub fn subscribe(&self, topic: Topic, key: &str) -> Receiver {
        let key = Self::key(topic, key);
        let mut inner = self.lock();
        let capacity = self.capacity;
        inner
            .channels
            .entry(key)
            .or_insert_with(|| broadcast::channel(capacity).0)
            .subscribe()
    }

    /// Drops the channel of `(topic, key)` when no receiver is left. Call it
    /// after dropping a receiver: keys a client names are its own choice, and
    /// a channel nobody listens to is otherwise freed only by a later publish.
    pub fn release(&self, topic: Topic, key: &str) {
        let key = Self::key(topic, key);
        let mut inner = self.lock();
        if inner
            .channels
            .get(&key)
            .is_some_and(|sender| sender.receiver_count() == 0)
        {
            inner.channels.remove(&key);
        }
    }

    /// How many `(topic, key)` channels exist.
    #[cfg(test)]
    pub(crate) fn channels(&self) -> usize {
        self.lock().channels.len()
    }

    /// How many receivers listen to `(topic, key)`.
    #[must_use]
    pub fn subscribers(&self, topic: Topic, key: &str) -> usize {
        self.lock()
            .channels
            .get(&Self::key(topic, key))
            .map_or(0, broadcast::Sender::receiver_count)
    }

    /// The revision `(topic, key)` stands at since the last publish, if any.
    #[must_use]
    pub fn rev(&self, topic: Topic, key: &str) -> Option<String> {
        self.lock().revs.get(&Self::key(topic, key)).cloned()
    }

    /// Registers the provider of `topic`'s snapshots, replacing an earlier one.
    pub fn register_snapshot(&self, topic: Topic, provider: SnapshotProvider) {
        self.lock().providers.insert(topic, provider);
    }

    /// Registers a cheap revision probe for `topic`: a subscribe whose client
    /// holds the revision the probe names is answered `Unchanged` without
    /// building the state, so a reconnect of an unchanged record costs no render.
    pub fn register_rev_probe(&self, topic: Topic, probe: RevProbe) {
        self.lock().probes.insert(topic, probe);
    }

    /// The snapshot of `(topic, key)` for a client holding `client_rev`:
    /// `Unchanged` when the revisions match, `Refetch` when the state exceeds
    /// a server frame, else `Full`.
    ///
    /// # Errors
    /// `unavailable` when no provider is registered for `topic`, or the
    /// provider's own error.
    pub fn snapshot(
        &self,
        topic: Topic,
        key: &str,
        client_rev: Option<&str>,
    ) -> Result<SnapshotAnswer, Error> {
        let key = if topic.keyed() { key } else { "" };
        let (provider, probe) = {
            let inner = self.lock();
            (
                inner.providers.get(&topic).cloned(),
                inner.probes.get(&topic).cloned(),
            )
        };
        let provider = provider.ok_or_else(|| {
            Error::unavailable(format!("no snapshot provider for topic {}", topic.as_str()))
        })?;
        if let (Some(client), Some(probe)) = (client_rev, probe)
            && probe(key).as_deref() == Some(client)
        {
            return Ok(SnapshotAnswer {
                rev: Some(client.to_owned()),
                body: SnapshotBody::Unchanged,
            });
        }
        let state = provider(key)?;
        let body = if state.rev.is_some() && state.rev.as_deref() == client_rev {
            SnapshotBody::Unchanged
        } else if serde_json::to_vec(&state.state)?.len() > limits::MAX_SERVER_FRAME_BYTES {
            SnapshotBody::Refetch
        } else {
            SnapshotBody::Full(state.state)
        };
        Ok(SnapshotAnswer {
            rev: state.rev,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;

    use super::*;

    fn counted(hub: &Hub, rev: &'static str) -> Arc<AtomicUsize> {
        let built = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&built);
        hub.register_snapshot(
            Topic::Record,
            Arc::new(move |_| {
                seen.fetch_add(1, Ordering::Relaxed);
                Ok(ProviderState {
                    rev: Some(rev.to_owned()),
                    state: json!({}),
                })
            }),
        );
        built
    }

    #[test]
    fn a_probe_that_names_the_clients_revision_skips_the_build() {
        let hub = Hub::new();
        let built = counted(&hub, "r1");
        hub.register_rev_probe(Topic::Record, Arc::new(|_| Some("r1".to_owned())));
        let answer = hub
            .snapshot(Topic::Record, "a.md", Some("r1"))
            .expect("snapshot");
        assert_eq!(answer.body, SnapshotBody::Unchanged);
        assert_eq!(answer.rev.as_deref(), Some("r1"));
        assert_eq!(built.load(Ordering::Relaxed), 0, "nothing was built");
        let other = hub
            .snapshot(Topic::Record, "a.md", Some("r0"))
            .expect("snapshot");
        assert!(matches!(other.body, SnapshotBody::Full(_)));
        let first = hub.snapshot(Topic::Record, "a.md", None).expect("snapshot");
        assert!(matches!(first.body, SnapshotBody::Full(_)));
        assert_eq!(built.load(Ordering::Relaxed), 2);
    }
}
