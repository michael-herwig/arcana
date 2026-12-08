//! Wire types shared by the daemon, the session servers and the spine verbs.
//!
//! Every type refuses unknown fields. Read bytes from outside only through
//! [`from_slice`], which also refuses a duplicate key at any depth: serde
//! alone keeps the last of two equal keys, so a verifier and a signer could
//! otherwise read different bodies from the same bytes. Timestamps that the
//! records leave unspecified are RFC 3339 UTC strings; the audit `ts` is
//! Unix milliseconds and the envelope bodies carry Unix seconds.

use std::collections::HashSet;
use std::fmt;

use serde::de::{self, DeserializeOwned, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// Why bytes did not become a wire type.
#[derive(Debug)]
pub enum ReadError {
    /// An object repeats a key; the text names it and the position.
    Duplicate(String),
    /// Not JSON, not the expected shape, or carrying an unknown field.
    Invalid(serde_json::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(at) => write!(f, "duplicate JSON key: {at}"),
            Self::Invalid(e) => write!(f, "malformed JSON: {e}"),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Duplicate(_) => None,
            Self::Invalid(e) => Some(e),
        }
    }
}

impl From<serde_json::Error> for ReadError {
    fn from(e: serde_json::Error) -> Self {
        Self::Invalid(e)
    }
}

/// Parses `bytes` as one JSON document of type `T`, refusing a duplicate key
/// at any depth before `T` sees the bytes.
///
/// # Errors
/// [`ReadError::Duplicate`] for a repeated key, [`ReadError::Invalid`] for
/// anything else that does not parse as `T`.
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ReadError> {
    let mut de = serde_json::Deserializer::from_slice(bytes);
    // Only a duplicate key raises a data error here: the walk accepts any shape.
    NoDuplicates.deserialize(&mut de).map_err(|e| {
        if e.is_data() {
            ReadError::Duplicate(e.to_string())
        } else {
            ReadError::Invalid(e)
        }
    })?;
    de.end()?;
    Ok(serde_json::from_slice(bytes)?)
}

/// Walks a document and fails on the first object that repeats a key.
struct NoDuplicates;

impl<'de> DeserializeSeed<'de> for NoDuplicates {
    type Value = ();

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for NoDuplicates {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(NoDuplicates)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(de::Error::custom(format!("`{key}`")));
            }
            map.next_value_seed(NoDuplicates)?;
        }
        Ok(())
    }
}

/// A JSON value kept as the exact bytes it arrived in, because a digest or a
/// signature covers those bytes and a re-serialisation would change them.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Raw(Box<RawValue>);

impl Raw {
    /// Keeps `json` as it is.
    ///
    /// # Errors
    /// The text is not one JSON value.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        RawValue::from_string(json.to_owned()).map(Self)
    }

    /// The value's text, without the whitespace around it.
    #[must_use]
    pub fn get(&self) -> &str {
        self.0.get()
    }

    /// The value's bytes, the ones a digest covers.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.get().as_bytes()
    }
}

impl PartialEq for Raw {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl Eq for Raw {}

// ---------------------------------------------------------------------------
// Shared pieces
// ---------------------------------------------------------------------------

/// A session's interface versions: `api {ws, hook, gate}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Api {
    /// The WebSocket interface.
    pub ws: u32,
    /// The hook-ingest interface.
    pub hook: u32,
    /// The `/gate/v1` interface.
    pub gate: u32,
}

/// The client a session runs under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Client {
    /// The client's name.
    pub name: String,
    /// The client's version.
    pub version: String,
}

/// A position in the audit chain: `{seq, head}` for the log's last line, and
/// the contents of `audit.head`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditHead {
    /// The line's position, from 1.
    pub seq: u64,
    /// SHA-256 hex of that line's bytes.
    pub head: String,
}

/// A daemon's lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateState {
    /// Serving.
    Running,
    /// Refusing new requests and shutting down.
    Draining,
}

/// Whether the daemon holds its active signing key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    /// The key file is present.
    Ok,
    /// The active key's file is missing; nothing is signed.
    Missing,
}

// ---------------------------------------------------------------------------
// Envelope wire
// ---------------------------------------------------------------------------

/// One signature of an envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureWire {
    /// The `kid` the signature claims.
    pub keyid: String,
    /// Base64url, no padding, of the 64 signature bytes.
    pub sig: String,
}

/// The DSSE wrapper as it travels: payload and signatures still encoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeWire {
    /// The payload type the signature covers.
    #[serde(rename = "payloadType")]
    pub payload_type: String,
    /// Base64url, no padding, of the body bytes.
    pub payload: String,
    /// Exactly one entry on a valid envelope.
    pub signatures: Vec<SignatureWire>,
}

// ---------------------------------------------------------------------------
// Signed bodies
// ---------------------------------------------------------------------------

/// The body of a relayed input action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBody {
    /// Body version, 1.
    pub v: u32,
    /// The signing key; equals the envelope's `keyid`.
    pub kid: String,
    /// The receiving session server.
    pub server_id: String,
    /// The server's ULID epoch.
    pub epoch: String,
    /// The receiving session; never null.
    pub session_id: String,
    /// The action's id.
    pub action_id: String,
    /// The action's type.
    pub action_kind: String,
    /// SHA-256 hex of the raw `data` bytes as sent.
    pub data_sha256: String,
    /// The pairing id the input came through.
    pub pairing: String,
    /// 16 random bytes, base64url.
    pub nonce: String,
    /// Issued at, Unix seconds.
    pub iat: u64,
    /// Expires at, Unix seconds; `iat` + 60.
    pub exp: u64,
}

/// What a consent record's confirm click proved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    /// A click on the armed view.
    Click,
    /// Reserved; v1 builds none.
    Uv,
}

/// Where a consent's `consent` entry sits in the audit chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditPos {
    /// The entry's `seq`.
    pub seq: u64,
    /// The entry's `prev`.
    pub prev: String,
}

/// The body of a consent envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentBody {
    /// Body version, 1.
    pub v: u32,
    /// The signing key; equals the envelope's `keyid`.
    pub kid: String,
    /// `c` + ULID, upper case.
    pub record_id: String,
    /// The queue record's id.
    pub decision_id: String,
    /// SHA-256 hex of the exact `question.json` bytes.
    pub subject_sha256: String,
    /// A key of the record's `options`.
    pub option: String,
    /// SHA-256 hex of the note bytes, or null without a note.
    pub note_sha256: Option<String>,
    /// The receiving session.
    pub session_id: String,
    /// The receiving session server.
    pub server_id: String,
    /// The server's ULID epoch.
    pub epoch: String,
    /// SHA-256 hex of the real path of the git common dir.
    pub repo_id: String,
    /// The record's worktree.
    pub worktree: String,
    /// The record's branch.
    pub branch: String,
    /// The pairing id, `p` + ULID.
    pub pairing: String,
    /// The daemon origin that served the view.
    pub origin: String,
    /// What the click proved.
    pub presence: Presence,
    /// When the view was shown, Unix seconds.
    pub shown_at: u64,
    /// Issued at, Unix seconds.
    pub iat: u64,
    /// Expires at, Unix seconds; `iat` + 60.
    pub exp: u64,
    /// 16 random bytes, base64url.
    pub nonce: String,
    /// The position of the `consent` audit entry.
    pub audit: AuditPos,
}

/// The body of the daemon's signed `hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelloBody {
    /// Body version, 1.
    pub v: u32,
    /// The signing key.
    pub kid: String,
    /// The caller's 32-hex nonce, echoed.
    pub nonce: String,
    /// The gate origin.
    pub origin: String,
    /// The control listener's port.
    pub control_port: u16,
    /// The daemon's version.
    pub version: String,
    /// The `[min, max]` control protocol range.
    pub protocol: [u32; 2],
    /// The daemon's process id.
    pub pid: u32,
    /// Issued at, Unix seconds.
    pub iat: u64,
}

/// Why a trust record exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustRecordKind {
    /// The first key.
    Genesis,
    /// A replacement of the active key.
    Reset,
}

/// A key a trust record introduces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewKey {
    /// 32 hex characters of SHA-256(public key)[..16].
    pub kid: String,
    /// Base64url of the 32 public key bytes.
    #[serde(rename = "pub")]
    pub public: String,
}

/// The body of a trust record, signed by the new key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustRecordBody {
    /// Body version, 1.
    pub v: u32,
    /// Rises by 1 per record.
    pub seq: u64,
    /// Genesis or reset.
    pub kind: TrustRecordKind,
    /// The key it introduces.
    pub new: NewKey,
    /// The `kid`s it revokes.
    pub revoke: Vec<String>,
    /// When it was written.
    pub at: String,
}

// ---------------------------------------------------------------------------
// State files
// ---------------------------------------------------------------------------

/// `<R>/gate.json`: what a client needs to find the daemon; no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateFile {
    /// File version, 1.
    pub schema_version: u32,
    /// The daemon's process id.
    pub pid: u32,
    /// The daemon's version.
    pub version: String,
    /// The `[min, max]` control protocol range.
    pub protocol: [u32; 2],
    /// The `[min, max]` `api.gate` range it relays.
    pub api_gate: [u32; 2],
    /// The gate origin.
    pub origin: String,
    /// The control listener's port.
    pub control_port: u16,
    /// Serving or draining.
    pub state: GateState,
    /// True when a live pairing exists.
    pub paired: bool,
    /// Whether the signing key is present.
    pub key: KeyState,
    /// The active key; null while `key` is `missing` and none is known.
    pub kid: Option<String>,
    /// When the daemon started.
    pub started: String,
}

/// Whether a key may still verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustKeyStatus {
    /// The one key that verifies.
    Active,
    /// A key a reset replaced.
    Revoked,
}

/// One key of `trust.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustKeyEntry {
    /// 32 hex characters of SHA-256(public key)[..16].
    pub kid: String,
    /// Base64url of the 32 public key bytes.
    #[serde(rename = "pub")]
    pub public: String,
    /// Active or revoked.
    pub status: TrustKeyStatus,
    /// When the key was created.
    pub created: String,
    /// When a reset revoked it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<String>,
}

/// `<S>/trust.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustFile {
    /// File version, 1.
    pub schema_version: u32,
    /// The sequence number of the last record.
    pub seq: u64,
    /// Every key, exactly one of them active.
    pub keys: Vec<TrustKeyEntry>,
    /// The signed trust records.
    pub records: Vec<EnvelopeWire>,
}

/// Who wrote the pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinSource {
    /// Trust on first use.
    FirstRun,
    /// A key reset.
    KeyReset,
    /// `trust accept`.
    Human,
}

/// `<config dir>/hex/gate-pin.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinFile {
    /// File version, 1.
    pub schema_version: u32,
    /// The accepted key.
    pub kid: String,
    /// The trust `seq` it was accepted at.
    pub trust_seq: u64,
    /// When it was accepted.
    pub accepted_at: String,
    /// Who wrote it.
    pub accepted_by: PinSource,
}

// ---------------------------------------------------------------------------
// Control listener (`/control/v1`)
// ---------------------------------------------------------------------------

/// `POST /control/v1/register`. `Debug` hides `gate_secret`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    /// The session server's id.
    pub server_id: String,
    /// The server's ULID epoch.
    pub epoch: String,
    /// The session server's listening port, 1024 to 65535.
    pub port: u16,
    /// The session; null lists the server `unbound`.
    pub session_id: Option<String>,
    /// The session's worktree.
    pub worktree: String,
    /// The git common dir.
    pub common_dir: String,
    /// The client it runs under.
    pub client: Client,
    /// Its interface versions.
    pub api: Api,
    /// The `hex mcp` version.
    pub version: String,
    /// Its process id.
    pub pid: u32,
    /// The 256-bit secret the daemon presents to `/gate/v1`.
    pub gate_secret: String,
}

impl fmt::Debug for RegisterRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisterRequest")
            .field("server_id", &self.server_id)
            .field("epoch", &self.epoch)
            .field("port", &self.port)
            .field("session_id", &self.session_id)
            .field("worktree", &self.worktree)
            .field("common_dir", &self.common_dir)
            .field("client", &self.client)
            .field("api", &self.api)
            .field("version", &self.version)
            .field("pid", &self.pid)
            .field("gate_secret", &"<redacted>")
            .finish()
    }
}

/// `POST /control/v1/heartbeat` and `unregister`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerRef {
    /// The session server's id.
    pub server_id: String,
}

/// The answer of `POST /control/v1/drain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrainResponse {
    /// Body version, 1.
    pub schema_version: u32,
    /// Always true.
    pub draining: bool,
}

/// How a browser is paired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairMode {
    /// The daemon opens the file page.
    Auto,
    /// The human types a code.
    Manual,
}

/// `POST /control/v1/pair`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairRequest {
    /// Automatic or manual.
    pub mode: PairMode,
}

/// `POST /control/v1/pair/confirm`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairConfirm {
    /// The manual pairing code.
    pub code: String,
    /// The human's answer at the terminal.
    pub accept: bool,
}

/// `{ids}` of an unpair request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnpairIds {
    /// The pairing ids to remove.
    pub ids: Vec<String>,
}

/// `{all: true}` of an unpair request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnpairAll {
    /// Always true.
    pub all: bool,
}

/// `POST /control/v1/unpair`: named pairings or all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum UnpairRequest {
    /// `{ids}`.
    Ids(UnpairIds),
    /// `{all: true}`.
    All(UnpairAll),
}

/// `POST /control/v1/key/reset`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyResetRequest {
    /// The `kid` being replaced.
    pub confirm: String,
}

/// A session's liveness in the daemon's registry and `status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Registered and relayable.
    Live,
    /// Registered without a `session_id`.
    Unbound,
    /// Its `api.gate` lies outside the daemon's range.
    Incompatible,
}

/// A pairing as `status` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusPairing {
    /// `p` + ULID.
    pub id: String,
    /// The origin it was made on.
    pub origin: String,
    /// When it was made.
    pub created: String,
    /// When it was last used.
    pub last_seen: String,
}

/// A session as `status` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusSession {
    /// The session server's id.
    pub server_id: String,
    /// The session; null when unbound.
    pub session_id: Option<String>,
    /// The session's worktree.
    pub worktree: String,
    /// Live, unbound or incompatible.
    pub state: SessionState,
    /// Decisions waiting.
    pub open_decisions: u32,
}

/// `GET /control/v1/status` and the object `hex gate status` prints. It holds
/// no secret. With the control port unreachable only the fields read from
/// the state files are set and `reachable` is false.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusObject {
    /// A daemon process holds the lock.
    pub running: bool,
    /// The control port answered.
    pub reachable: bool,
    /// The daemon's version.
    pub version: Option<String>,
    /// The `[min, max]` control protocol range.
    pub protocol: Option<[u32; 2]>,
    /// The daemon's process id.
    pub pid: Option<u32>,
    /// The gate origin.
    pub origin: Option<String>,
    /// Every host the daemon accepts, `host:port`.
    pub hosts: Option<Vec<String>>,
    /// The control listener's port.
    pub control_port: Option<u16>,
    /// Serving or draining.
    pub state: Option<GateState>,
    /// The active key.
    pub kid: Option<String>,
    /// The trust file's `seq`.
    pub trust_seq: Option<u64>,
    /// The pinned key.
    pub pin_kid: Option<String>,
    /// Whether the signing key is present.
    pub key: Option<KeyState>,
    /// Live pairings.
    #[serde(default)]
    pub pairings: Vec<StatusPairing>,
    /// Registered sessions.
    #[serde(default)]
    pub sessions: Vec<StatusSession>,
    /// The audit log's last line.
    pub audit: Option<AuditHead>,
    /// No `POST /pair` arrived within 60 s of an offer.
    #[serde(default)]
    pub pairing_stalled: bool,
}

// ---------------------------------------------------------------------------
// Session-side routes (`/gate/v1`)
// ---------------------------------------------------------------------------

/// `GET /gate/v1/identity?challenge=...`: the answer that proves the
/// listener holds the session's secret, sent before any secret is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentityResponse {
    /// Body version, 1.
    pub schema_version: u32,
    /// The session server's id.
    pub server_id: String,
    /// The server's ULID epoch.
    pub epoch: String,
    /// Its interface versions.
    pub api: Api,
    /// Hex HMAC-SHA256 over the challenge, id, epoch and port.
    pub proof: String,
}

/// A decision's class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionClass {
    /// Reversible.
    TwoWay,
    /// Needs a signed consent.
    OneWay,
}

/// A decision in a session summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SummaryDecision {
    /// The queue record's id.
    pub id: String,
    /// Its class.
    pub class: DecisionClass,
    /// Its title, at most 200 characters; agent text.
    pub title: String,
    /// When it was created.
    pub created: String,
}

/// The inbox counts of a summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InboxCount {
    /// Items waiting.
    pub pending: u32,
}

/// `GET /gate/v1/summary`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSummary {
    /// Body version, 1.
    pub schema_version: u32,
    /// The session server's id.
    pub server_id: String,
    /// The session; null when unbound.
    pub session_id: Option<String>,
    /// The session's worktree.
    pub worktree: String,
    /// The client it runs under.
    pub client: Client,
    /// The session's state word, as the server names it.
    pub state: String,
    /// Started with `--read-only`.
    pub read_only: bool,
    /// At most 50 open decisions.
    pub decisions: Vec<SummaryDecision>,
    /// The inbox counts.
    pub inbox: InboxCount,
    /// How many decisions are open in all.
    pub total: u32,
    /// `decisions` was cut at 50.
    pub truncated: bool,
}

/// The action a relayed input carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputAction {
    /// The action's id.
    pub id: String,
    /// The action's type.
    #[serde(rename = "type")]
    pub kind: String,
    /// The payload, kept as received; the signed digest covers these bytes.
    pub data: Raw,
}

/// `POST /gate/v1/input`, at most 16 KiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputRequest {
    /// The signed envelope, kept as received for `gate::verify`.
    pub envelope: Raw,
    /// The action it signs.
    pub action: InputAction,
}

/// `POST /gate/v1/consent`, at most 16 KiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentRequest {
    /// The signed envelope, kept as received for `gate::verify`.
    pub envelope: Raw,
    /// The human's note; its hash is in the envelope.
    #[serde(default)]
    pub note: Option<String>,
}

/// What the session server did with a consent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentOutcome {
    /// The answer was written.
    Applied,
    /// A check refused it.
    Refused,
}

/// The answer of `POST /gate/v1/consent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentResponse {
    /// Applied or refused.
    pub outcome: ConsentOutcome,
    /// The refusal's slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

// ---------------------------------------------------------------------------
// `/healthz` gate object
// ---------------------------------------------------------------------------

/// `gate.state` of `/healthz`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthzState {
    /// A paired daemon answers.
    Running,
    /// The server is starting the daemon.
    Starting,
    /// No usable daemon.
    Unavailable,
    /// `console.gate: off`.
    Disabled,
}

/// `gate.reason` of `/healthz`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthzReason {
    /// No daemon runs.
    NotRunning,
    /// `ocx` failed to start it.
    OcxFailed,
    /// Another program holds the port.
    PortInUse,
    /// The port lies in an excluded range.
    PortExcluded,
    /// A state directory failed its checks.
    StateUnusable,
    /// A state file is newer than the daemon.
    StateTooNew,
    /// The versions do not overlap.
    Incompatible,
    /// The signing key is missing.
    KeyMissing,
    /// The trust file or the pin is missing.
    TrustMissing,
    /// The active key is not the pinned one.
    UntrustedKey,
    /// No live pairing.
    NotPaired,
    /// No `POST /pair` followed an offer.
    PairingStalled,
    /// `console.gate: off`.
    Disabled,
}

/// The `gate` object of `/healthz`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthzGate {
    /// The gate's state.
    pub state: HealthzState,
    /// The gate origin, when known.
    pub origin: Option<String>,
    /// The daemon's version, when known.
    pub version: Option<String>,
    /// Whether a live pairing exists, when known.
    pub paired: Option<bool>,
    /// Why the gate is not running, else null.
    pub reason: Option<HealthzReason>,
}

// ---------------------------------------------------------------------------
// Audit log lines
// ---------------------------------------------------------------------------

/// How a pairing was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairMethod {
    /// The file page.
    Auto,
    /// A typed code.
    Manual,
    /// A repair after a lost key.
    Repair,
    /// A silent cookie renewal.
    Renew,
}

/// Why a pairing was revoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevokeReason {
    /// `unpair`.
    Unpair,
    /// Unused for 400 days.
    Expired,
}

/// What a delivery came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// The session applied it.
    Applied,
    /// The session refused it.
    Refused,
    /// It did not arrive.
    Unavailable,
}

/// The only outcome a `relay` or `consent` entry is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignedOutcome {
    /// Signed; the verdict follows in `delivered`.
    Signed,
}

/// Fields of a `start` or `stop` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleEntry {
    /// The daemon's version.
    pub version: String,
    /// The active key.
    pub kid: String,
    /// Why, when it matters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Fields of a `pair` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairEntry {
    /// The pairing id.
    pub pairing: String,
    /// The origin it was made on.
    pub origin: String,
    /// How it was made.
    pub method: PairMethod,
}

/// Fields of a `revoke` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeEntry {
    /// The pairing id.
    pub pairing: String,
    /// Why it ended.
    pub reason: RevokeReason,
}

/// Fields of a `rotate` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotateEntry {
    /// Genesis or reset.
    pub kind: TrustRecordKind,
    /// The new active key.
    pub kid: String,
    /// The key it replaced. On the wire `prev` is the chain's field, so this
    /// one is `prev_kid`.
    #[serde(default, rename = "prev_kid", skip_serializing_if = "Option::is_none")]
    pub prev: Option<String>,
    /// The trust file's `seq` after the record.
    pub trust_seq: u64,
}

/// Fields of a `delivered` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveredEntry {
    /// The record id or the action id.
    #[serde(rename = "ref")]
    pub reference: String,
    /// The session server.
    pub server_id: String,
    /// What came of it.
    pub outcome: Delivery,
    /// The refusal's slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Fields of a `relay` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayEntry {
    /// The session server.
    pub server_id: String,
    /// The session.
    pub session_id: String,
    /// The pairing id.
    pub pairing: String,
    /// The action's type.
    pub action_kind: String,
    /// The action's id.
    pub action_id: String,
    /// SHA-256 hex of the action's `data` bytes.
    pub data_sha256: String,
    /// The envelope's nonce.
    pub nonce: String,
    /// SHA-256 hex of the envelope bytes; never the envelope.
    pub envelope_sha256: String,
    /// Always `signed`.
    pub outcome: SignedOutcome,
}

/// Fields of a `consent` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentEntry {
    /// The consent record's id.
    pub record_id: String,
    /// The queue record's id.
    pub decision_id: String,
    /// The session server.
    pub server_id: String,
    /// SHA-256 hex of the `question.json` bytes.
    pub subject_sha256: String,
    /// The chosen option key.
    pub option: String,
    /// The pairing id.
    pub pairing: String,
    /// The envelope's nonce.
    pub nonce: String,
    /// SHA-256 hex of the envelope bytes; never the envelope.
    pub envelope_sha256: String,
    /// Milliseconds from `shown_at` to the click.
    pub dwell_ms: u64,
    /// Always `signed`.
    pub outcome: SignedOutcome,
}

/// Fields of a `refused` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefusedEntry {
    /// The route that refused.
    pub route: String,
    /// The refusal's slug.
    pub reason: String,
    /// The decision involved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<String>,
    /// The pairing involved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing: Option<String>,
}

/// An audit event and its own fields, tagged by `event` on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AuditEvent {
    /// The daemon started.
    Start(LifecycleEntry),
    /// The daemon stopped.
    Stop(LifecycleEntry),
    /// A browser was paired.
    Pair(PairEntry),
    /// A pairing ended.
    Revoke(RevokeEntry),
    /// The signing key changed.
    Rotate(RotateEntry),
    /// A relay or consent reached its verdict.
    Delivered(DeliveredEntry),
    /// An input was signed, before the POST.
    Relay(RelayEntry),
    /// A consent was signed, before the POST.
    Consent(ConsentEntry),
    /// A request was refused.
    Refused(RefusedEntry),
}

/// One `audit.jsonl` line. Read it through [`from_slice`]; the line's bytes
/// are what the next `prev` hashes, so never re-serialise to hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Map<String, Value>")]
pub struct AuditLine {
    /// Line version, 1.
    pub v: u32,
    /// The line's position, from 1, across rotated files.
    pub seq: u64,
    /// Unix milliseconds.
    pub ts: u64,
    /// The event and its fields.
    #[serde(flatten)]
    pub event: AuditEvent,
    /// SHA-256 hex of the previous line's bytes; 64 zeros first.
    pub prev: String,
}

impl TryFrom<Map<String, Value>> for AuditLine {
    type Error = String;

    // The tag and flatten pair cannot refuse unknown fields in serde, so the
    // four chain fields are taken out here and the rest is the event's own.
    fn try_from(mut map: Map<String, Value>) -> Result<Self, String> {
        let v = take(&mut map, "v")?;
        let seq = take(&mut map, "seq")?;
        let ts = take(&mut map, "ts")?;
        let prev = take(&mut map, "prev")?;
        let event = serde_json::from_value(Value::Object(map)).map_err(|e| e.to_string())?;
        Ok(Self {
            v,
            seq,
            ts,
            event,
            prev,
        })
    }
}

fn take<T: DeserializeOwned>(map: &mut Map<String, Value>, key: &str) -> Result<T, String> {
    let value = map
        .remove(key)
        .ok_or_else(|| format!("missing field `{key}`"))?;
    serde_json::from_value(value).map_err(|e| format!("field `{key}`: {e}"))
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use super::*;

    const KID: &str = "0123456789abcdef0123456789abcdef";
    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    /// Parses `json`, requires the same JSON back, then requires an unknown
    /// field and a repeated key to be refused. `json` must be an object.
    fn check<T: Serialize + DeserializeOwned + Debug>(json: &str) {
        let value: T = from_slice(json.as_bytes()).unwrap();
        let expected: Value = serde_json::from_str(json).unwrap();
        assert_eq!(
            serde_json::to_value(&value).unwrap(),
            expected,
            "round trip"
        );

        let mut extra = expected.clone();
        extra
            .as_object_mut()
            .unwrap()
            .insert("zz_unknown".into(), 1.into());
        let err = from_slice::<T>(extra.to_string().as_bytes()).unwrap_err();
        assert!(matches!(err, ReadError::Invalid(_)), "unknown field: {err}");

        let (key, first) = expected.as_object().unwrap().iter().next().unwrap();
        let doubled = format!(
            "{{\"{key}\":{first},{}",
            json.trim_start().trim_start_matches('{')
        );
        let err = from_slice::<T>(doubled.as_bytes()).unwrap_err();
        assert!(
            matches!(err, ReadError::Duplicate(_)),
            "duplicate key: {err}"
        );
    }

    #[test]
    fn reader_refuses_a_duplicate_key_at_any_depth() {
        for json in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":{"b":1,"b":2}}"#,
            r#"{"a":[{"b":1},{"c":1,"c":1}]}"#,
        ] {
            let err = from_slice::<Value>(json.as_bytes()).unwrap_err();
            assert!(matches!(err, ReadError::Duplicate(_)), "{json}: {err}");
        }
        assert!(from_slice::<Value>(br#"{"a":{"b":1},"c":{"b":2}}"#).is_ok());
    }

    #[test]
    fn reader_refuses_a_duplicate_key_inside_a_kept_raw_value() {
        let json = br#"{"envelope":{"a":1,"a":2},"note":null}"#;
        assert!(matches!(
            from_slice::<ConsentRequest>(json),
            Err(ReadError::Duplicate(_))
        ));
    }

    #[test]
    fn reader_reports_syntax_and_trailing_bytes_as_invalid() {
        for json in ["{", r#"{"a":1} x"#, ""] {
            let err = from_slice::<Value>(json.as_bytes()).unwrap_err();
            assert!(matches!(err, ReadError::Invalid(_)), "{json:?}: {err}");
        }
    }

    #[test]
    fn envelope_wire_round_trips() {
        check::<EnvelopeWire>(&format!(
            r#"{{"payloadType":"application/vnd.hex.gate.input.v1+json","payload":"e30","signatures":[{{"keyid":"{KID}","sig":"c2ln"}}]}}"#
        ));
        check::<SignatureWire>(&format!(r#"{{"keyid":"{KID}","sig":"c2ln"}}"#));
    }

    #[test]
    fn input_body_round_trips() {
        check::<InputBody>(&format!(
            r#"{{"v":1,"kid":"{KID}","server_id":"s1","epoch":"01J0","session_id":"sess","action_id":"a1","action_kind":"comment","data_sha256":"{SHA}","pairing":"p01","nonce":"bm9uY2U","iat":100,"exp":160}}"#
        ));
    }

    #[test]
    fn consent_body_round_trips_with_and_without_a_note_hash() {
        let json = format!(
            r#"{{"v":1,"kid":"{KID}","record_id":"c01","decision_id":"d01","subject_sha256":"{SHA}","option":"a","note_sha256":NOTE,"session_id":"sess","server_id":"s1","epoch":"01J0","repo_id":"{SHA}","worktree":"/w","branch":"main","pairing":"p01","origin":"http://hex-gate.localhost:7741","presence":"click","shown_at":90,"iat":100,"exp":160,"nonce":"bm9uY2U","audit":{{"seq":7,"prev":"{ZEROS}"}}}}"#
        );
        check::<ConsentBody>(&json.replace("NOTE", "null"));
        check::<ConsentBody>(&json.replace("NOTE", &format!("\"{SHA}\"")));
        check::<AuditPos>(&format!(r#"{{"seq":7,"prev":"{ZEROS}"}}"#));
    }

    #[test]
    fn presence_keeps_the_reserved_value_parseable() {
        assert_eq!(from_slice::<Presence>(br#""uv""#).unwrap(), Presence::Uv);
        assert!(from_slice::<Presence>(br#""tap""#).is_err());
    }

    #[test]
    fn hello_and_trust_bodies_round_trip() {
        check::<HelloBody>(&format!(
            r#"{{"v":1,"kid":"{KID}","nonce":"00ff00ff00ff00ff00ff00ff00ff00ff","origin":"http://hex-gate.localhost:7741","control_port":43211,"version":"0.3.0","protocol":[1,1],"pid":42,"iat":100}}"#
        ));
        check::<TrustRecordBody>(&format!(
            r#"{{"v":1,"seq":2,"kind":"reset","new":{{"kid":"{KID}","pub":"cHVi"}},"revoke":["old"],"at":"2026-12-06T10:00:00Z"}}"#
        ));
    }

    #[test]
    fn gate_file_round_trips_with_a_key_and_without() {
        let json = r#"{"schema_version":1,"pid":42,"version":"0.3.0","protocol":[1,1],"api_gate":[1,1],"origin":"http://hex-gate.localhost:7741","control_port":43211,"state":"running","paired":false,"key":"KEY","kid":KID,"started":"2026-12-06T10:00:00Z"}"#;
        check::<GateFile>(
            &json
                .replace("KEY", "ok")
                .replace("KID", &format!("\"{KID}\"")),
        );
        check::<GateFile>(&json.replace("KEY", "missing").replace("KID", "null"));
    }

    #[test]
    fn trust_and_pin_files_round_trip() {
        check::<TrustFile>(&format!(
            r#"{{"schema_version":1,"seq":1,"keys":[{{"kid":"{KID}","pub":"cHVi","status":"active","created":"2026-12-06T10:00:00Z"}},{{"kid":"old","pub":"b2xk","status":"revoked","created":"2026-12-05T10:00:00Z","revoked_at":"2026-12-06T10:00:00Z"}}],"records":[{{"payloadType":"application/vnd.hex.gate.trust.v1+json","payload":"e30","signatures":[{{"keyid":"{KID}","sig":"c2ln"}}]}}]}}"#
        ));
        for by in ["first_run", "key_reset", "human"] {
            check::<PinFile>(&format!(
                r#"{{"schema_version":1,"kid":"{KID}","trust_seq":1,"accepted_at":"2026-12-06T10:00:00Z","accepted_by":"{by}"}}"#
            ));
        }
    }

    #[test]
    fn register_round_trips_and_hides_the_secret_from_debug() {
        let json = r#"{"server_id":"s1","epoch":"01J0","port":4000,"session_id":null,"worktree":"/w","common_dir":"/w/.git","client":{"name":"claude","version":"2"},"api":{"ws":1,"hook":1,"gate":1},"version":"0.3.0","pid":7,"gate_secret":"s3cr3t-value"}"#;
        check::<RegisterRequest>(json);
        let req: RegisterRequest = from_slice(json.as_bytes()).unwrap();
        assert!(!format!("{req:?}").contains("s3cr3t-value"));
        check::<RegisterRequest>(&json.replace("null", "\"sess\""));
        check::<Api>(r#"{"ws":1,"hook":1,"gate":1}"#);
        check::<Client>(r#"{"name":"claude","version":"2"}"#);
    }

    #[test]
    fn control_request_bodies_round_trip() {
        check::<ServerRef>(r#"{"server_id":"s1"}"#);
        check::<DrainResponse>(r#"{"schema_version":1,"draining":true}"#);
        check::<PairRequest>(r#"{"mode":"auto"}"#);
        check::<PairRequest>(r#"{"mode":"manual"}"#);
        check::<PairConfirm>(r#"{"code":"ABCD2345","accept":true}"#);
        check::<KeyResetRequest>(&format!(r#"{{"confirm":"{KID}"}}"#));
    }

    #[test]
    fn unpair_takes_ids_or_all_and_nothing_else() {
        check::<UnpairRequest>(r#"{"ids":["p1","p2"]}"#);
        check::<UnpairRequest>(r#"{"all":true}"#);
        assert!(from_slice::<UnpairRequest>(br#"{"ids":["p1"],"all":true}"#).is_err());
        assert!(from_slice::<UnpairRequest>(b"{}").is_err());
    }

    #[test]
    fn status_object_round_trips_reachable_and_partial() {
        check::<StatusObject>(&format!(
            r#"{{"running":true,"reachable":true,"version":"0.3.0","protocol":[1,1],"pid":42,"origin":"http://hex-gate.localhost:7741","hosts":["hex-gate.localhost:7741"],"control_port":43211,"state":"running","kid":"{KID}","trust_seq":1,"pin_kid":"{KID}","key":"ok","pairings":[{{"id":"p1","origin":"o","created":"c","last_seen":"l"}}],"sessions":[{{"server_id":"s1","session_id":null,"worktree":"/w","state":"unbound","open_decisions":2}},{{"server_id":"s2","session_id":"x","worktree":"/v","state":"incompatible","open_decisions":0}},{{"server_id":"s3","session_id":"y","worktree":"/u","state":"live","open_decisions":1}}],"audit":{{"seq":9,"head":"{SHA}"}},"pairing_stalled":false}}"#
        ));
        check::<StatusObject>(
            r#"{"running":false,"reachable":false,"version":null,"protocol":null,"pid":null,"origin":null,"hosts":null,"control_port":null,"state":null,"kid":null,"trust_seq":null,"pin_kid":null,"key":null,"pairings":[],"sessions":[],"audit":null,"pairing_stalled":false}"#,
        );
    }

    #[test]
    fn gate_v1_session_bodies_round_trip() {
        check::<IdentityResponse>(&format!(
            r#"{{"schema_version":1,"server_id":"s1","epoch":"01J0","api":{{"ws":1,"hook":1,"gate":1}},"proof":"{SHA}"}}"#
        ));
        check::<SessionSummary>(
            r#"{"schema_version":1,"server_id":"s1","session_id":"sess","worktree":"/w","client":{"name":"claude","version":"2"},"state":"live","read_only":false,"decisions":[{"id":"d1","class":"one_way","title":"Ship?","created":"2026-12-06T10:00:00Z"},{"id":"d2","class":"two_way","title":"Pick","created":"2026-12-06T10:01:00Z"}],"inbox":{"pending":3},"total":2,"truncated":false}"#,
        );
    }

    #[test]
    fn input_request_keeps_envelope_and_data_bytes_exactly() {
        let json = r#"{"envelope":{"payloadType":"t",  "payload":"e30","signatures":[]},"action":{"id":"a1","type":"comment","data": {"b":1,  "a":[1, 2]}}}"#;
        let req: InputRequest = from_slice(json.as_bytes()).unwrap();
        assert_eq!(req.action.data.get(), r#"{"b":1,  "a":[1, 2]}"#);
        assert_eq!(
            req.envelope.get(),
            r#"{"payloadType":"t",  "payload":"e30","signatures":[]}"#
        );
        assert_eq!(req.action.data.as_bytes(), br#"{"b":1,  "a":[1, 2]}"#);
        check::<InputRequest>(json);
        check::<InputAction>(r#"{"id":"a1","type":"comment","data":"x"}"#);
    }

    #[test]
    fn consent_request_and_response_round_trip() {
        check::<ConsentRequest>(
            r#"{"envelope":{"payloadType":"t","payload":"e30","signatures":[]},"note":"fine"}"#,
        );
        check::<ConsentRequest>(
            r#"{"envelope":{"payloadType":"t","payload":"e30","signatures":[]},"note":null}"#,
        );
        check::<ConsentResponse>(r#"{"outcome":"applied"}"#);
        check::<ConsentResponse>(r#"{"outcome":"refused","reason":"stale"}"#);
    }

    #[test]
    fn healthz_gate_round_trips_every_reason() {
        check::<HealthzGate>(
            r#"{"state":"running","origin":"http://hex-gate.localhost:7741","version":"0.3.0","paired":true,"reason":null}"#,
        );
        for state in ["starting", "unavailable", "disabled"] {
            check::<HealthzGate>(&format!(
                r#"{{"state":"{state}","origin":null,"version":null,"paired":null,"reason":"not_running"}}"#
            ));
        }
        for reason in [
            "not_running",
            "ocx_failed",
            "port_in_use",
            "port_excluded",
            "state_unusable",
            "state_too_new",
            "incompatible",
            "key_missing",
            "trust_missing",
            "untrusted_key",
            "not_paired",
            "pairing_stalled",
            "disabled",
        ] {
            check::<HealthzGate>(&format!(
                r#"{{"state":"unavailable","origin":null,"version":null,"paired":false,"reason":"{reason}"}}"#
            ));
        }
        assert!(from_slice::<HealthzReason>(br#""other""#).is_err());
    }

    /// An audit line: the chain fields around `event` and its own `fields`.
    fn line(event: &str, fields: &str) -> String {
        let comma = if fields.is_empty() { "" } else { "," };
        format!(
            r#"{{"v":1,"seq":3,"ts":1765000000000,"event":"{event}"{comma}{fields},"prev":"{ZEROS}"}}"#
        )
    }

    #[test]
    fn audit_lines_round_trip_for_every_event() {
        let entries = [
            ("start", format!(r#""version":"0.3.0","kid":"{KID}""#)),
            (
                "stop",
                format!(r#""version":"0.3.0","kid":"{KID}","reason":"idle""#),
            ),
            (
                "pair",
                r#""pairing":"p1","origin":"http://hex-gate.localhost:7741","method":"repair""#
                    .into(),
            ),
            ("revoke", r#""pairing":"p1","reason":"expired""#.into()),
            (
                "rotate",
                format!(r#""kind":"reset","kid":"{KID}","prev_kid":"old","trust_seq":2"#),
            ),
            (
                "rotate",
                format!(r#""kind":"genesis","kid":"{KID}","trust_seq":1"#),
            ),
            (
                "delivered",
                r#""ref":"d1","server_id":"s1","outcome":"unavailable""#.into(),
            ),
            (
                "delivered",
                r#""ref":"a1","server_id":"s1","outcome":"refused","reason":"stale""#.into(),
            ),
            (
                "relay",
                format!(
                    r#""server_id":"s1","session_id":"x","pairing":"p1","action_kind":"comment","action_id":"a1","data_sha256":"{SHA}","nonce":"bm9uY2U","envelope_sha256":"{SHA}","outcome":"signed""#
                ),
            ),
            (
                "consent",
                format!(
                    r#""record_id":"c1","decision_id":"d1","server_id":"s1","subject_sha256":"{SHA}","option":"a","pairing":"p1","nonce":"bm9uY2U","envelope_sha256":"{SHA}","dwell_ms":3200,"outcome":"signed""#
                ),
            ),
            (
                "refused",
                r#""route":"/api/v1/consent","reason":"origin","decision_id":"d1","pairing":"p1""#
                    .into(),
            ),
            ("refused", r#""route":"/pair","reason":"rate""#.into()),
        ];
        for (event, fields) in entries {
            check::<AuditLine>(&line(event, &fields));
        }
    }

    #[test]
    fn audit_line_refuses_unknown_events_and_missing_chain_fields() {
        assert!(from_slice::<AuditLine>(line("remote.link", "").as_bytes()).is_err());
        let no_prev =
            format!(r#"{{"v":1,"seq":1,"ts":1,"event":"stop","version":"1","kid":"{KID}"}}"#);
        assert!(from_slice::<AuditLine>(no_prev.as_bytes()).is_err());
        // A `signed` outcome is the only one a relay entry is written with.
        let relay = line("relay", "").replace(
            r#""event":"relay""#,
            r#""event":"relay","outcome":"applied""#,
        );
        assert!(from_slice::<AuditLine>(relay.as_bytes()).is_err());
    }

    #[test]
    fn audit_head_round_trips() {
        check::<AuditHead>(&format!(r#"{{"seq":9,"head":"{SHA}"}}"#));
    }
}
