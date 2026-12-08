//! One WebSocket connection after the upgrade: `welcome`, the `hello`
//! deadline, one `snapshot` per subscription, then the live events of the
//! subscribed topics, each stamped with this connection's `seq`, and the
//! client's input actions answered with acks.
//!
//! The connection owns the hub receivers and is the only path to the socket:
//! before an ack or a snapshot it sends every event published so far, in hub
//! publish order across topics, so an ack never overtakes the events its
//! action published.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::Arc;
use std::task::Poll;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use serde_json::Value;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::task::JoinHandle;

use super::actions;
use super::env::{Env, Slot};
use crate::console::error::Error;
use crate::console::hub::{Hub, HubEvent, Receiver, SnapshotBody};
use crate::console::proto::{
    Ack, AckOutcome, ClientAction, ClientEnvelope, CloseCode, Hello, SCHEMA_VERSION,
    ServerEnvelope, ServerEvent, ServerInfo, Snapshot, Subscription, Topic, Welcome, limits,
};
use crate::console::{ConsoleState, error::ErrorObject};

/// Subscriptions one connection may hold; a page subscribes to a handful of topics.
const MAX_SUBSCRIPTIONS: usize = 64;

type Key = (Topic, String);

/// How long a closing connection waits for the peer's close frame.
pub(super) const CLOSE_WAIT: Duration = Duration::from_secs(1);

/// Client actions admitted per second, counted over a sliding window.
#[derive(Default)]
pub(super) struct Window(VecDeque<Instant>);

impl Window {
    /// True and counted when fewer than the limit were admitted in the last second.
    pub(super) fn admit(&mut self, now: Instant) -> bool {
        let room =
            self.within(now, Duration::from_secs(1)) < limits::MAX_ACTIONS_PER_SECOND as usize;
        if room {
            self.record(now);
        }
        room
    }

    /// How many were counted in the last `span`.
    fn within(&mut self, now: Instant, span: Duration) -> usize {
        while self
            .0
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= span)
        {
            self.0.pop_front();
        }
        self.0.len()
    }

    fn record(&mut self, now: Instant) {
        self.0.push_back(now);
    }
}

/// Subscribes whose snapshot failed that one connection may make per
/// [`FAILED_SUBSCRIBE_SPAN`]: each names a key of the client's choosing, and
/// without a bound a client walks the hub through unlimited keys.
const MAX_FAILED_SUBSCRIBES: usize = 16;
const FAILED_SUBSCRIBE_SPAN: Duration = Duration::from_secs(10);

/// Why the connection loop stopped.
enum End {
    /// The peer is gone; nothing to send.
    Closed,
    /// Close the socket with this code.
    Close(CloseCode),
}

/// A client frame the server cannot read.
enum Reject {
    Version,
    Malformed { id: Option<String>, why: String },
}

/// Client frames read and not yet handled. A client past this is not reading
/// its acks as fast as it sends, so the connection closes with 4008.
const MAX_QUEUED_FRAMES: usize = 256;

/// A client frame, judged when it was read and handled in arrival order.
enum Queued {
    Frame(Box<ClientEnvelope>),
    /// An input action over the rate limit: answered `rate_limited`, never run.
    Limited(String),
    Reject(Reject),
}

/// The input action in flight on the blocking pool.
struct Running {
    id: String,
    task: JoinHandle<Ack>,
}

/// Whether `action` changes state, and so counts against the rate limit.
fn is_input(action: &ClientAction) -> bool {
    !matches!(
        action,
        ClientAction::Hello(_)
            | ClientAction::Subscribe(_)
            | ClientAction::Unsubscribe(_)
            | ClientAction::Unknown
    )
}

pub(super) struct Conn {
    socket: WebSocket,
    state: Arc<ConsoleState>,
    env: Env,
    /// True on a socket the gate relays: reads pass and input acks `policy`.
    relayed: bool,
    seq: u64,
    subs: HashMap<Key, Receiver>,
    /// Events taken from the receivers and not yet sent, with their bytes.
    pending: VecDeque<(Arc<HubEvent>, usize)>,
    /// Bytes of `pending`.
    pending_bytes: usize,
    /// Frames read while an action runs; at most [`MAX_QUEUED_FRAMES`].
    queue: VecDeque<Queued>,
    running: Option<Running>,
    actions: Window,
    /// Subscribes whose snapshot failed, against [`MAX_FAILED_SUBSCRIBES`].
    failed: Window,
    /// True from a ping until its pong.
    awaiting_pong: bool,
    missed_pongs: u32,
}

/// Frees the hub channel of `key` when dropped with no receiver left; with
/// one left it does nothing.
struct Release {
    hub: Arc<Hub>,
    key: Key,
}

impl Drop for Release {
    fn drop(&mut self) {
        self.hub.release(self.key.0, &self.key.1);
    }
}

impl Drop for Conn {
    /// Frees the hub channels this connection was the last to hear. Runs on
    /// every exit, including a task dropped mid-run, or each closed socket
    /// would leave its keys in the hub.
    fn drop(&mut self) {
        for ((topic, name), events) in self.subs.drain() {
            drop(events);
            self.state.hub.release(topic, &name);
        }
    }
}

/// Serves `socket` until either side closes it or the server stops. The
/// slot is held until then, so the cap counts live connections.
pub(super) async fn serve(
    socket: WebSocket,
    state: Arc<ConsoleState>,
    env: Env,
    slot: Slot,
    relayed: bool,
) {
    let shutdown = env.shutdown.clone();
    let mut conn = Conn {
        socket,
        state,
        env,
        relayed,
        seq: 0,
        subs: HashMap::new(),
        pending: VecDeque::new(),
        pending_bytes: 0,
        queue: VecDeque::new(),
        running: None,
        actions: Window::default(),
        failed: Window::default(),
        awaiting_pong: false,
        missed_pongs: 0,
    };
    let end = tokio::select! {
        end = conn.run() => end,
        () = shutdown.cancelled() => End::Close(CloseCode::ShuttingDown),
    };
    if let End::Close(code) = end {
        conn.close(code).await;
    }
    drop(slot);
}

/// Resolves with the next event of any subscription, and never with none
/// subscribed. A receiver that fell behind resolves with `Lagged`: the
/// connection then closes with 4008 instead of buffering without bound.
async fn next_event(subs: &mut HashMap<Key, Receiver>) -> (Key, Result<Arc<HubEvent>, RecvError>) {
    // The waits live across polls; dropping one would drop its waker.
    let mut waits: Vec<_> = subs
        .iter_mut()
        .map(|(key, events)| {
            let key = key.clone();
            Box::pin(async move { (key, events.recv().await) })
        })
        .collect();
    std::future::poll_fn(|cx| {
        for wait in &mut waits {
            if let Poll::Ready(got) = wait.as_mut().poll(cx) {
                return Poll::Ready(got);
            }
        }
        Poll::Pending
    })
    .await
}

/// Resolves with the ack of the running action, and never with none running.
async fn finished(running: &mut Option<Running>) -> Ack {
    let Some(run) = running.as_mut() else {
        return std::future::pending().await;
    };
    let got = (&mut run.task).await;
    // No await between the join and the take, so a cancelled select never re-polls a joined handle.
    let id = running.take().map_or_default(|run| run.id);
    got.unwrap_or_else(|error| {
        let error = Error::internal(format!("action task failed: {error}"));
        Ack::refused(id, AckOutcome::Unknown, error.to_object())
    })
}

/// Reads a client frame. The version is checked before the shape, so a
/// future client's frame closes with 4009 rather than failing to parse.
fn parse(text: &str) -> Result<ClientEnvelope, Reject> {
    let value: Value = serde_json::from_str(text).map_err(|error| Reject::Malformed {
        id: None,
        why: error.to_string(),
    })?;
    let id = value.get("id").and_then(Value::as_str).map(str::to_owned);
    if let Some(version) = value.get("schema_version")
        && version.as_u64() != Some(u64::from(SCHEMA_VERSION))
    {
        return Err(Reject::Version);
    }
    serde_json::from_value(value).map_err(|error| Reject::Malformed {
        id,
        why: error.to_string(),
    })
}

/// The hub key of a subscription: keyed topics need a key, the others have none.
fn hub_key(subscription: &Subscription) -> Result<Key, Error> {
    let topic = subscription.topic;
    if !topic.keyed() {
        return Ok((topic, String::new()));
    }
    match subscription.key.as_deref() {
        Some(key) if !key.is_empty() => Ok((topic, key.to_owned())),
        _ => Err(Error::invalid_input(format!(
            "topic {} needs a key",
            topic.as_str()
        ))),
    }
}

impl Conn {
    async fn run(&mut self) -> End {
        match self.open().await {
            Ok(()) => {}
            Err(end) => return end,
        }
        let period = self.env.ping_interval;
        let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let step = tokio::select! {
                frame = self.socket.recv() => match frame {
                    Some(Ok(Message::Text(text))) => self.enqueue(text.as_str()),
                    Some(Ok(Message::Pong(_))) => {
                        self.awaiting_pong = false;
                        self.missed_pongs = 0;
                        Ok(())
                    }
                    Some(Ok(Message::Close(_))) | None => Err(End::Closed),
                    Some(Err(_)) => Err(End::Close(CloseCode::TooBig)),
                    Some(Ok(_)) => Ok(()),
                },
                ack = finished(&mut self.running), if self.running.is_some() => {
                    self.send_ack(&ack).await
                }
                (key, got) = next_event(&mut self.subs) => self.received(key, got).await,
                _ = ping.tick() => self.ping().await,
            };
            let step = match step {
                Ok(()) => self.drive().await,
                Err(end) => Err(end),
            };
            if let Err(end) = step {
                return end;
            }
        }
    }

    /// `welcome`, the `hello` and its snapshots.
    async fn open(&mut self) -> Result<(), End> {
        let session = self.state.session.snapshot();
        self.push(ServerEvent::Welcome(Welcome {
            server: ServerInfo {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                session_id: session.session_id,
                idle_rung: self.state.idle_rung(),
                read_only: self.state.config.read_only,
            },
        }))
        .await?;
        let (id, hello) = self.hello().await?;
        for subscription in hello.subscriptions {
            self.subscribe(subscription, &id).await?;
        }
        if !hello.pending_actions.is_empty() {
            let state = Arc::clone(&self.state);
            let ids = hello.pending_actions;
            let acks = tokio::task::spawn_blocking(move || actions::pending(&state, &ids))
                .await
                .map_err(|error| tracing::warn!(%error, "the pending actions could not be read"))
                .unwrap_or_default();
            for ack in acks {
                self.send_ack(&ack).await?;
            }
        }
        Ok(())
    }

    /// The first client frame: a `hello` within the deadline.
    async fn hello(&mut self) -> Result<(String, Hello), End> {
        let first = tokio::time::timeout(self.env.hello_timeout, self.next_text()).await;
        let text = match first {
            Ok(text) => text?,
            Err(_elapsed) => return Err(End::Close(CloseCode::NoHello)),
        };
        match parse(&text) {
            Ok(ClientEnvelope {
                id,
                action: ClientAction::Hello(hello),
                ..
            }) => Ok((id, hello)),
            Err(Reject::Version) => Err(End::Close(CloseCode::UnsupportedVersion)),
            Ok(_) | Err(Reject::Malformed { .. }) => Err(End::Close(CloseCode::NoHello)),
        }
    }

    /// The next text frame. A read error under the 16 KiB frame cap is the
    /// oversized frame; any other finds the peer gone, so the close goes unseen.
    async fn next_text(&mut self) -> Result<String, End> {
        loop {
            match self.socket.recv().await {
                Some(Ok(Message::Text(text))) => return Ok(text.as_str().to_owned()),
                Some(Ok(Message::Close(_))) | None => return Err(End::Closed),
                Some(Err(_)) => return Err(End::Close(CloseCode::TooBig)),
                Some(Ok(_)) => {}
            }
        }
    }

    /// Reads one client frame: parses it and stamps the rate limit now, so
    /// the limit measures the client's send rate and not how fast the
    /// stores answer. Handling follows in [`Self::drive`], in arrival order.
    fn enqueue(&mut self, text: &str) -> Result<(), End> {
        let item = match parse(text) {
            Ok(envelope) if is_input(&envelope.action) && !self.actions.admit(Instant::now()) => {
                Queued::Limited(envelope.id)
            }
            Ok(envelope) => Queued::Frame(Box::new(envelope)),
            Err(Reject::Malformed { id: None, .. }) => return Ok(()),
            Err(reject) => Queued::Reject(reject),
        };
        if self.queue.len() >= MAX_QUEUED_FRAMES {
            return Err(End::Close(CloseCode::SlowConsumer));
        }
        self.queue.push_back(item);
        Ok(())
    }

    /// Handles queued frames in order until one input action is in flight;
    /// its ack goes out when it finishes, before the next frame is handled.
    async fn drive(&mut self) -> Result<(), End> {
        while self.running.is_none() {
            let Some(item) = self.queue.pop_front() else {
                return Ok(());
            };
            match item {
                Queued::Frame(envelope) => self.frame(*envelope).await?,
                Queued::Limited(id) => {
                    let error = Error::rate_limited(
                        format!(
                            "at most {} actions per second",
                            limits::MAX_ACTIONS_PER_SECOND
                        ),
                        limits::ACTION_RETRY_AFTER_SECONDS,
                    );
                    self.refuse(&id, &error).await?;
                }
                Queued::Reject(Reject::Version) => {
                    return Err(End::Close(CloseCode::UnsupportedVersion));
                }
                Queued::Reject(Reject::Malformed { id, why }) => {
                    if let Some(id) = id {
                        self.refuse(&id, &Error::invalid_input(why)).await?;
                    }
                }
            }
        }
        Ok(())
    }

    async fn frame(&mut self, envelope: ClientEnvelope) -> Result<(), End> {
        match envelope.action {
            ClientAction::Subscribe(subscription) => {
                self.subscribe(subscription, &envelope.id).await
            }
            ClientAction::Unsubscribe(subscription) => {
                // Events of the topic still pending are dropped when they come up.
                if let Ok(key) = hub_key(&subscription) {
                    self.unlisten(&key);
                }
                Ok(())
            }
            // A repeated `hello` and an action type from a newer client are ignored.
            ClientAction::Hello(_) | ClientAction::Unknown => Ok(()),
            input => {
                self.start(envelope.id, input);
                Ok(())
            }
        }
    }

    /// Starts one input action against the stores; the loop keeps reading meanwhile.
    fn start(&mut self, id: String, action: ClientAction) {
        let state = Arc::clone(&self.state);
        let prefs = self.env.prefs.clone();
        #[cfg(test)]
        let slow = self.env.slow_actions;
        let re = id.clone();
        let relayed = self.relayed;
        // The stores read and write files; keep them off the async workers.
        let task = tokio::task::spawn_blocking(move || {
            #[cfg(test)]
            super::env::pause(slow);
            if relayed {
                actions::relayed_refusal(&id)
            } else {
                actions::run(&state, prefs.as_deref(), &id, action)
            }
        });
        self.running = Some(Running { id: re, task });
    }

    /// A ping, or the close when two went unanswered.
    async fn ping(&mut self) -> Result<(), End> {
        if self.awaiting_pong {
            self.missed_pongs += 1;
            if self.missed_pongs >= limits::MAX_MISSED_PONGS {
                return Err(End::Close(CloseCode::GoingAway));
            }
        }
        self.awaiting_pong = true;
        self.send_frame(Message::Ping(Bytes::new())).await
    }

    /// Stops listening to `key` and frees its hub channel when none is left.
    fn unlisten(&mut self, key: &Key) {
        if let Some(events) = self.subs.remove(key) {
            drop(events);
            self.state.hub.release(key.0, &key.1);
        }
    }

    /// Answers one subscription with one `snapshot`, or an ack naming why not.
    async fn subscribe(&mut self, subscription: Subscription, re: &str) -> Result<(), End> {
        let key = match hub_key(&subscription) {
            Ok(key) => key,
            Err(error) => return self.refuse(re, &error).await,
        };
        if !self.subs.contains_key(&key) && self.subs.len() >= MAX_SUBSCRIPTIONS {
            let error = Error::invalid_input(format!(
                "a connection holds at most {MAX_SUBSCRIPTIONS} subscriptions"
            ));
            return self.refuse(re, &error).await;
        }
        if self.failed.within(Instant::now(), FAILED_SUBSCRIBE_SPAN) >= MAX_FAILED_SUBSCRIBES {
            let error = Error::rate_limited(
                format!(
                    "too many subscribes failed; at most {MAX_FAILED_SUBSCRIBES} in {FAILED_SUBSCRIBE_SPAN:?}"
                ),
                FAILED_SUBSCRIBE_SPAN.as_secs(),
            );
            return self.refuse(re, &error).await;
        }
        // Events published before this subscribe reach the client before its snapshot.
        self.flush().await?;
        // Listen before reading the state: an event published while the
        // snapshot builds is queued behind it, never lost.
        // Declared before `events`, so it runs after the receiver dropped, on every exit including a cancelled await.
        let release = Release {
            hub: Arc::clone(&self.state.hub),
            key: key.clone(),
        };
        let events = self.state.hub.subscribe(key.0, &key.1);
        let hub = Arc::clone(&self.state.hub);
        let (topic, name, rev) = (key.0, key.1.clone(), subscription.rev);
        // Providers read files; keep them off the async workers.
        let answer =
            tokio::task::spawn_blocking(move || hub.snapshot(topic, &name, rev.as_deref()))
                .await
                .unwrap_or_else(|error| {
                    Err(Error::internal(format!("snapshot task failed: {error}")))
                });
        match answer {
            Ok(answer) => {
                let (state, unchanged, refetch) = match answer.body {
                    SnapshotBody::Unchanged => (None, Some(true), None),
                    SnapshotBody::Full(state) => (Some(state), None, None),
                    SnapshotBody::Refetch => (None, None, Some(true)),
                };
                self.push(ServerEvent::Snapshot(Snapshot {
                    topic: key.0,
                    key: key.1.clone(),
                    rev: answer.rev,
                    seq_head: self.seq,
                    state,
                    unchanged,
                    refetch,
                }))
                .await?;
                // Registered after the snapshot: what `events` caught meanwhile follows it.
                self.subs.insert(key, events);
                Ok(())
            }
            Err(error) => {
                // The channel lives only for this attempt unless another subscription holds the key.
                drop(events);
                drop(release);
                self.failed.record(Instant::now());
                self.refuse(re, &error).await
            }
        }
    }

    /// An event from `next_event`, sent with every other event published so far.
    async fn received(
        &mut self,
        key: Key,
        got: Result<Arc<HubEvent>, RecvError>,
    ) -> Result<(), End> {
        match got {
            Ok(event) => self.stage(event)?,
            Err(RecvError::Lagged(_)) => return Err(End::Close(CloseCode::SlowConsumer)),
            Err(RecvError::Closed) => self.unlisten(&key),
        }
        self.flush().await
    }

    /// Holds `event` for sending; too many waiting bytes close the connection with 4008.
    fn stage(&mut self, event: Arc<HubEvent>) -> Result<(), End> {
        // An event that cannot be serialised is skipped by `push`, so it weighs nothing.
        let size = serde_json::to_vec(&event.event).map_or(0, |bytes| bytes.len());
        self.pending_bytes += size;
        if self.pending_bytes > limits::MAX_OUTBOUND_BYTES {
            return Err(End::Close(CloseCode::SlowConsumer));
        }
        self.pending.push_back((event, size));
        Ok(())
    }

    /// Takes every event the receivers hold into `pending`, in publish order.
    fn intake(&mut self) -> Result<(), End> {
        let mut taken = Vec::new();
        for events in self.subs.values_mut() {
            loop {
                match events.try_recv() {
                    Ok(event) => taken.push(event),
                    Err(TryRecvError::Lagged(_)) => {
                        return Err(End::Close(CloseCode::SlowConsumer));
                    }
                    Err(TryRecvError::Empty | TryRecvError::Closed) => break,
                }
            }
        }
        for event in taken {
            self.stage(event)?;
        }
        self.pending
            .make_contiguous()
            .sort_by_key(|(event, _)| event.seq);
        Ok(())
    }

    /// Sends every event published so far. Acks and snapshots go through
    /// here first: an ack sent past a waiting event would reach the client
    /// before the event its own action published.
    async fn flush(&mut self) -> Result<(), End> {
        loop {
            // Re-read after each send: a slow socket must not hide a growing backlog.
            self.intake()?;
            let Some((event, size)) = self.pending.pop_front() else {
                return Ok(());
            };
            self.pending_bytes -= size;
            // An event of a topic left since is dropped here.
            if self.subs.contains_key(&(event.topic, event.key.clone())) {
                self.push(event.event.clone()).await?;
            }
        }
    }

    /// Sends `event` as the next `seq`.
    async fn push(&mut self, event: ServerEvent) -> Result<(), End> {
        let envelope = ServerEnvelope::new(self.seq + 1, event);
        let text = match serde_json::to_string(&envelope) {
            Ok(text) => text,
            Err(error) => {
                // Skipped before `seq` moves, so the client sees no gap.
                tracing::warn!(%error, "a console event could not be serialised");
                return Ok(());
            }
        };
        self.seq += 1;
        self.send(text).await
    }

    async fn refuse(&mut self, re: &str, error: &Error) -> Result<(), End> {
        let object: ErrorObject = error.to_object();
        self.send_ack(&Ack::refused(re, AckOutcome::NotApplied, object))
            .await
    }

    async fn send_ack(&mut self, ack: &Ack) -> Result<(), End> {
        self.flush().await?;
        match serde_json::to_string(ack) {
            Ok(text) => self.send(text).await,
            Err(error) => {
                tracing::warn!(%error, "an ack could not be serialised");
                Ok(())
            }
        }
    }

    async fn send(&mut self, text: String) -> Result<(), End> {
        self.send_frame(Message::text(text)).await
    }

    /// Writes one frame, giving up after the time two pings would take. A peer
    /// that stops reading blocks the write, and with it the one task that
    /// also answers pings, so no missed pong would ever close the socket and
    /// the connection would hold its slot for ever.
    async fn send_frame(&mut self, message: Message) -> Result<(), End> {
        let limit = self
            .env
            .ping_interval
            .saturating_mul(limits::MAX_MISSED_PONGS);
        match tokio::time::timeout(limit, self.socket.send(message)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(End::Closed),
            Err(_elapsed) => Err(End::Close(CloseCode::SlowConsumer)),
        }
    }

    /// Sends the close frame, then reads until the peer's close frame, its
    /// end of stream, or [`CLOSE_WAIT`]. Dropping the socket at once resets
    /// the TCP connection, which `WebKit` reports as a failed socket.
    async fn close(&mut self, code: CloseCode) {
        let frame = CloseFrame {
            code: code.code(),
            reason: format!("{code:?}").into(),
        };
        let handshake = async {
            // The peer may be gone already; the close is best effort.
            if self.socket.send(Message::Close(Some(frame))).await.is_err() {
                return;
            }
            while let Some(Ok(message)) = self.socket.recv().await {
                if matches!(message, Message::Close(_)) {
                    return;
                }
            }
        };
        // A peer that never answers must not hold the connection, or the shutdown, open.
        let _bounded = tokio::time::timeout(CLOSE_WAIT, handshake).await;
    }
}
