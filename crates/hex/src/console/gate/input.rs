//! What a session holds of its gate daemon, and the input receipt: the
//! daemon relays a human's action in a signed envelope, this session verifies
//! it and dispatches it with credential `paired`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use sha2::{Digest, Sha256};

use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::model::Credential;
use crate::console::proto::{Ack, AckOutcome, ActionClass, ClientAction};
use crate::console::ws::run_as;
use crate::gate::envelope::TYPE_INPUT;
use crate::gate::proto::{self, Client, InputBody, InputRequest};
use crate::gate::trust::Watch;
use crate::gate::verify::{Expect, Mode, verify};

/// The source of "now" for envelope windows and the nonce store.
pub type Clock = Arc<dyn Fn() -> SystemTime + Send + Sync>;

/// How far ahead of the clock the verifier accepts an `iat`; this mirrors the
/// private skew in `gate::verify`, and the input tests refuse `iat` 61 s ahead,
/// so a change there fails them.
const VERIFIER_SKEW_SECS: u64 = 60;

/// How long an envelope is valid after `iat`: the daemon signs `exp = iat + 60`.
const ENVELOPE_LIFE_SECS: u64 = 60;

/// How long a seen nonce is remembered: from the earliest second an envelope is
/// accepted (`iat` a full skew ahead) to its `exp`, plus a margin. A shorter
/// window forgets the nonce while the envelope still verifies, and the replay applies.
const NONCE_WINDOW_SECS: u64 = VERIFIER_SKEW_SECS + ENVELOPE_LIFE_SECS + 5;

/// What a registered session holds of its daemon: the secret it proves and
/// checks, the trust files it follows, the client it runs under, and the
/// nonces it has seen. One link serves every connection, so the nonce store
/// survives a reconnect.
pub struct Link {
    secret: String,
    watch: Mutex<Watch>,
    client: Client,
    clock: Clock,
    /// The clock and the monotonic time read together, so the trust files'
    /// re-read throttle follows the injected clock.
    base: (SystemTime, Instant),
    seen: Mutex<HashMap<String, u64>>,
}

impl Link {
    /// A link proving `secret`, following the trust files of `watch`.
    #[must_use]
    pub fn new(secret: &str, watch: Watch, client: Client) -> Self {
        Self {
            secret: secret.to_owned(),
            watch: Mutex::new(watch),
            client,
            clock: Arc::new(SystemTime::now),
            base: (SystemTime::now(), Instant::now()),
            seen: Mutex::new(HashMap::new()),
        }
    }

    /// The link with `clock` as its time.
    #[must_use]
    pub fn with_clock(self, clock: Clock) -> Self {
        let base = (clock(), Instant::now());
        Self {
            clock,
            base,
            ..self
        }
    }

    /// The client the session runs under.
    pub(super) const fn client(&self) -> &Client {
        &self.client
    }

    /// Whether `headers` carry exactly one `Authorization: Bearer` with this
    /// link's secret. The comparison takes the same time wherever the values
    /// differ.
    pub(super) fn bearer_ok(&self, headers: &HeaderMap) -> bool {
        let mut values = headers.get_all(AUTHORIZATION).iter();
        let (Some(value), None) = (values.next(), values.next()) else {
            return false;
        };
        value
            .to_str()
            .ok()
            .and_then(|text| text.strip_prefix("Bearer "))
            .is_some_and(|presented| same_secret(presented, &self.secret))
    }

    /// The identity proof for `challenge` on `port`: the hex HMAC-SHA256 of
    /// the label, the challenge, the server, the epoch and the port.
    pub(super) fn proof(&self, challenge: &str, server_id: &str, epoch: &str, port: u16) -> String {
        let message = format!("hex-gate.identity.v1\n{challenge}\n{server_id}\n{epoch}\n{port}");
        to_hex(&hmac_sha256(self.secret.as_bytes(), message.as_bytes()))
    }

    fn now(&self) -> SystemTime {
        (self.clock)()
    }

    /// Runs `f` on the trust watch under its lock.
    pub(super) fn with_watch<T>(&self, f: impl FnOnce(&mut Watch) -> T) -> T {
        f(&mut lock(&self.watch))
    }

    pub(super) fn now_secs(&self) -> u64 {
        self.now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }

    /// The monotonic time that matches [`Self::now`].
    pub(super) fn instant(&self) -> Instant {
        let elapsed = self
            .now()
            .duration_since(self.base.0)
            .unwrap_or(Duration::ZERO);
        self.base.1.checked_add(elapsed).unwrap_or(self.base.1)
    }

    /// Remembers `nonce`; false when it was seen within the window.
    pub(super) fn first_sight(&self, nonce: &str) -> bool {
        let now = self.now_secs();
        let mut seen = lock(&self.seen);
        seen.retain(|_, at| now.saturating_sub(*at) <= NONCE_WINDOW_SECS);
        if seen.contains_key(nonce) {
            return false;
        }
        seen.insert(nonce.to_owned(), now);
        true
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The links of the sessions this process serves, by server id.
static LINKS: LazyLock<Mutex<HashMap<String, Arc<Link>>>> = LazyLock::new(Mutex::default);

/// Arms `state`'s gate routes with `link`; a link armed before is replaced.
pub fn arm(state: &ConsoleState, link: Link) {
    lock(&LINKS).insert(state.config.server_id.clone(), Arc::new(link));
}

/// The link of `state`, when one was armed.
pub(super) fn armed(state: &ConsoleState) -> Option<Arc<Link>> {
    lock(&LINKS).get(&state.config.server_id).cloned()
}

// --- the receipt -------------------------------------------------------------

/// Receives one relayed input action: the checks of the receipt in order, then
/// the dispatch with credential `paired`. Every refusal is an ack that names
/// its slug and changed nothing; none is ever relabelled `link`. Blocking: the
/// stores read and write files.
#[must_use]
pub(super) fn receive(state: &ConsoleState, link: &Link, body: &[u8]) -> Ack {
    let request: InputRequest = match proto::from_slice(body) {
        Ok(request) => request,
        Err(_) => return refuse("", &refusal("malformed")),
    };
    let id = request.action.id.clone();
    match admit(state, link, &request) {
        Ok(action) => run_as(state, &id, action, Credential::Paired),
        Err(error) => refuse(&id, &error),
    }
}

fn refusal(slug: &str) -> Error {
    Error::policy(format!("input refused: {slug}"))
}

fn refuse(id: &str, error: &Error) -> Ack {
    Ack::refused(id, AckOutcome::NotApplied, error.to_object())
}

/// The checks of C-3343 in their order; the action to run when all pass.
fn admit(state: &ConsoleState, link: &Link, request: &InputRequest) -> Result<ClientAction, Error> {
    if state.config.read_only {
        return Err(Error::policy("the console is read-only"));
    }
    let Some(session_id) = state.session.snapshot().session_id else {
        return Err(Error::conflict("the session is not bound yet"));
    };
    let expect = Expect {
        payload_type: TYPE_INPUT,
        server_id: Some(&state.config.server_id),
        epoch: Some(&state.config.epoch),
        session_id: Some(&session_id),
        now: link.now_secs(),
        mode: Mode::Live,
    };
    let verified = link.with_watch(|watch| {
        let (trust, pin) = watch
            .check(link.instant())
            .map_err(|error| refusal(error.slug()))?;
        verify(request.envelope.as_bytes(), trust, pin, &expect)
            .map_err(|error| refusal(error.slug()))
    })?;
    let body: InputBody =
        proto::from_slice(verified.payload()).map_err(|_| refusal("malformed"))?;
    let action = &request.action;
    let digest = to_hex(Sha256::digest(action.data.as_bytes()).as_slice());
    if body.action_id != action.id || body.action_kind != action.kind || body.data_sha256 != digest
    {
        return Err(refusal("binding_mismatch"));
    }
    if !link.first_sight(&body.nonce) {
        return Err(refusal("replay"));
    }
    relayable(&action.kind, action.data.get())
}

/// The console action the relayed input names. Only input actions travel the
/// gate: a read action or a local preference is refused.
fn relayable(kind: &str, data: &str) -> Result<ClientAction, Error> {
    let data: serde_json::Value = serde_json::from_str(data).map_err(|_| refusal("malformed"))?;
    let action: ClientAction = serde_json::from_value(serde_json::json!({
        "type": kind,
        "data": data,
    }))
    .map_err(|_| refusal("malformed"))?;
    match action.class() {
        ActionClass::Input | ActionClass::InputOrRatify
            if !matches!(action, ClientAction::PrefsSet(_)) =>
        {
            Ok(action)
        }
        _ => Err(refusal("not_input")),
    }
}

// --- primitives ----------------------------------------------------------------

/// Lower-case hex.
fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

/// HMAC-SHA256 (RFC 2104).
fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
    const BLOCK: usize = 64;
    let hashed;
    let key = if key.len() > BLOCK {
        hashed = Sha256::digest(key);
        hashed.as_slice()
    } else {
        key
    };
    let mut block = [0_u8; BLOCK];
    for (slot, byte) in block.iter_mut().zip(key) {
        *slot = *byte;
    }
    let inner = Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .to_vec()
}

/// Whether `presented` is `secret`: both are hashed to one length and the
/// digests folded, so neither the length nor the first differing byte shows
/// in the time.
fn same_secret(presented: &str, secret: &str) -> bool {
    let a = Sha256::digest(presented.as_bytes());
    let b = Sha256::digest(secret.as_bytes());
    a.iter()
        .zip(b.iter())
        .fold(0_u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 4231, test case 2.
    #[test]
    fn hmac_matches_the_published_vector() {
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            to_hex(&mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    /// RFC 4231, test case 6: a key longer than the block is hashed first.
    #[test]
    fn hmac_hashes_a_key_longer_than_the_block() {
        let mac = hmac_sha256(
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
        );
        assert_eq!(
            to_hex(&mac),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn secrets_compare_by_value() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "abcd"));
        assert!(!same_secret("", "abc"));
    }
}
