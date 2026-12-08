//! The test-only signer: Ed25519 keys from a label, DSSE envelopes of any
//! payload type with any scope, `iat`, `exp` and body, the trust and pin
//! files that vouch for a key, and chained audit lines with the rewrites a
//! forger would try. Wire shapes are written by hand from the record.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signer as _, SigningKey};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::GateEnv;
use super::GateKitError;
use super::env::write_private;

/// The payload type of a relayed input action.
pub const TYPE_INPUT: &str = "application/vnd.hex.gate.input.v1+json";
/// The payload type of a confirmed consent.
pub const TYPE_CONSENT: &str = "application/vnd.hex.consent.v1+json";
/// The payload type of the daemon's signed `hello`.
pub const TYPE_HELLO: &str = "application/vnd.hex.gate.hello.v1+json";
/// The payload type of a trust-file record.
pub const TYPE_TRUST: &str = "application/vnd.hex.gate.trust.v1+json";

/// A fixed timestamp for fields a test does not vary.
const FIXED_AT: &str = "2026-01-01T00:00:00Z";
/// The `prev` of the first audit line.
const FIRST_PREV: &str = "0000000000000000000000000000000000000000000000000000000000000000";
/// The audit clock's origin: line `n` is stamped this plus `n` milliseconds.
const AUDIT_EPOCH_MS: u64 = 1_800_000_000_000;

/// Seconds since the Unix epoch.
#[must_use]
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The DSSE pre-authentication encoding the signature covers:
/// `DSSEv1 <len type> <type> <len body> <body>`.
#[must_use]
pub fn pae(payload_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn b64(bytes: &[u8]) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

/// Lower-case hex of `bytes`.
pub(super) fn hex_lower(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

/// SHA-256 of `bytes`, lower-case hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(Sha256::digest(bytes).as_slice())
}

/// The `kid` of a public key: the first 16 bytes of its SHA-256, in hex.
fn kid_of(public: &[u8]) -> String {
    sha256_hex(public).chars().take(32).collect()
}

/// A wrapper before it is serialised; every field may be changed to forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeParts {
    /// The payload type the signature covers.
    pub payload_type: String,
    /// The body bytes, decoded.
    pub payload: Vec<u8>,
    /// The `kid` the signature claims.
    pub keyid: String,
    /// The signature bytes.
    pub sig: Vec<u8>,
}

impl EnvelopeParts {
    /// The wrapper as JSON: `payloadType`, base64url `payload`, one signature.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "payloadType": self.payload_type,
            "payload": b64(&self.payload),
            "signatures": [{"keyid": self.keyid, "sig": b64(&self.sig)}],
        })
    }

    /// The wrapper's bytes, as a signer sends them.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        self.to_value().to_string().into_bytes()
    }
}

/// An Ed25519 key and the envelopes, files and records it signs.
#[derive(Debug, Clone)]
pub struct Forger {
    key: SigningKey,
    kid: String,
}

impl Forger {
    /// A key whose seed is the SHA-256 of `label`: the same label is the
    /// same key in every run, and no seed is written down.
    #[must_use]
    pub fn new(label: &str) -> Self {
        let mut seed_input = b"hex-testkit.forger.v1\0".to_vec();
        seed_input.extend_from_slice(label.as_bytes());
        let seed: [u8; 32] = Sha256::digest(&seed_input).into();
        let key = SigningKey::from_bytes(&seed);
        let kid = kid_of(key.verifying_key().as_bytes());
        Self { key, kid }
    }

    /// The key id: 32 hex characters of SHA-256(public key)`[..16]`.
    #[must_use]
    pub fn kid(&self) -> &str {
        &self.kid
    }

    /// The 32 public key bytes.
    #[must_use]
    pub fn public_bytes(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    /// The public key as it stands in `trust.json`: base64url, no padding.
    #[must_use]
    pub fn public_b64(&self) -> String {
        b64(&self.public_bytes())
    }

    /// Signs `message` as is: no PAE, for a test that builds its own.
    #[must_use]
    pub fn sign_raw(&self, message: &[u8]) -> [u8; 64] {
        self.key.sign(message).to_bytes()
    }

    /// The wrapper of `body` as `payload_type`, signed over its PAE and
    /// claiming this key's `kid`.
    #[must_use]
    pub fn parts(&self, payload_type: &str, body: &[u8]) -> EnvelopeParts {
        EnvelopeParts {
            payload_type: payload_type.to_owned(),
            payload: body.to_vec(),
            keyid: self.kid.clone(),
            sig: self.sign_raw(&pae(payload_type, body)).to_vec(),
        }
    }

    /// The envelope bytes of `body` as `payload_type`; the type may be any.
    #[must_use]
    pub fn sign(&self, payload_type: &str, body: &[u8]) -> Vec<u8> {
        self.parts(payload_type, body).to_bytes()
    }

    /// [`Forger::sign`] over the compact serialisation of `body`.
    #[must_use]
    pub fn sign_json(&self, payload_type: &str, body: &Value) -> Vec<u8> {
        self.sign(payload_type, body.to_string().as_bytes())
    }

    /// An input envelope for `spec`, its `kid` this key's.
    #[must_use]
    pub fn input(&self, spec: &InputSpec) -> Vec<u8> {
        self.sign_json(TYPE_INPUT, &spec.body(&self.kid))
    }

    /// A consent envelope for `spec`, its `kid` this key's.
    #[must_use]
    pub fn consent(&self, spec: &ConsentSpec) -> Vec<u8> {
        self.sign_json(TYPE_CONSENT, &spec.body(&self.kid))
    }

    /// The `hello` envelope the control listener answers with.
    #[must_use]
    pub fn hello(&self, nonce: &str, origin: &str, control_port: u16, iat: u64) -> Vec<u8> {
        let body = json!({
            "v": 1,
            "kid": self.kid,
            "nonce": nonce,
            "origin": origin,
            "control_port": control_port,
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": [1, 1],
            "pid": std::process::id(),
            "iat": iat,
        });
        self.sign_json(TYPE_HELLO, &body)
    }

    /// A trust record, signed by this key as the new key: `kind` is
    /// `genesis` or `reset`, `revoke` the `kid`s it retires.
    #[must_use]
    pub fn trust_record(&self, seq: u64, kind: &str, revoke: &[&str]) -> EnvelopeParts {
        let body = json!({
            "v": 1,
            "seq": seq,
            "kind": kind,
            "new": {"kid": self.kid, "pub": self.public_b64()},
            "revoke": revoke,
            "at": FIXED_AT,
        });
        self.parts(TYPE_TRUST, body.to_string().as_bytes())
    }

    /// `trust.json` for a chain of keys: `chain[0]` is the genesis, each later
    /// key a reset that revokes the one before it, the last one active.
    #[must_use]
    pub fn trust_file(chain: &[&Self]) -> Value {
        let mut keys = Vec::new();
        let mut records = Vec::new();
        for (index, forger) in chain.iter().enumerate() {
            let seq = u64::try_from(index + 1).unwrap_or(u64::MAX);
            let active = index + 1 == chain.len();
            let mut entry = json!({
                "kid": forger.kid,
                "pub": forger.public_b64(),
                "status": if active { "active" } else { "revoked" },
                "created": FIXED_AT,
            });
            let previous = index.checked_sub(1).and_then(|at| chain.get(at));
            if !active && let Some(map) = entry.as_object_mut() {
                map.insert("revoked_at".to_owned(), json!(FIXED_AT));
            }
            keys.push(entry);
            let record = match previous {
                Some(old) => forger.trust_record(seq, "reset", &[old.kid()]),
                None => forger.trust_record(seq, "genesis", &[]),
            };
            records.push(record.to_value());
        }
        json!({
            "schema_version": 1,
            "seq": chain.len(),
            "keys": keys,
            "records": records,
        })
    }

    /// `gate-pin.json` accepting this key at `trust_seq`; `accepted_by` is
    /// `first_run`, `key_reset` or `human`.
    #[must_use]
    pub fn pin_file(&self, trust_seq: u64, accepted_by: &str) -> Value {
        json!({
            "schema_version": 1,
            "kid": self.kid,
            "trust_seq": trust_seq,
            "accepted_at": FIXED_AT,
            "accepted_by": accepted_by,
        })
    }

    /// Writes this key's genesis `trust.json` and a first-run pin, 0600.
    ///
    /// # Errors
    /// [`GateKitError`] when a file cannot be written.
    pub fn install(&self, env: &GateEnv) -> Result<(), GateKitError> {
        write_private(
            &env.trust_path(),
            Value::to_string(&Self::trust_file(&[self])).as_bytes(),
        )?;
        write_private(
            &env.pin_path(),
            self.pin_file(1, "first_run").to_string().as_bytes(),
        )
    }
}

/// The fields of an input envelope body; set any of them wrong to forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputSpec {
    /// The receiving session server.
    pub server_id: String,
    /// The server's ULID epoch.
    pub epoch: String,
    /// The receiving session.
    pub session_id: String,
    /// The action's id.
    pub action_id: String,
    /// The action's type.
    pub action_kind: String,
    /// The raw `data` bytes; the body signs their SHA-256.
    pub data: Vec<u8>,
    /// The pairing id.
    pub pairing: String,
    /// 16 random bytes, base64url.
    pub nonce: String,
    /// Issued at, Unix seconds.
    pub iat: u64,
    /// Expires at, Unix seconds.
    pub exp: u64,
}

impl InputSpec {
    /// A spec for `server_id`, `epoch` and `session_id`, issued now and valid
    /// for 60 seconds; the action and nonce derive from `action_id`.
    #[must_use]
    pub fn new(server_id: &str, epoch: &str, session_id: &str, action_id: &str) -> Self {
        let now = now_secs();
        Self {
            server_id: server_id.to_owned(),
            epoch: epoch.to_owned(),
            session_id: session_id.to_owned(),
            action_id: action_id.to_owned(),
            action_kind: "decision.answer".to_owned(),
            data: b"{}".to_vec(),
            pairing: "p-test".to_owned(),
            nonce: nonce_for(action_id),
            iat: now,
            exp: now + 60,
        }
    }

    /// The body JSON with `kid` as the signing key.
    #[must_use]
    pub fn body(&self, kid: &str) -> Value {
        json!({
            "v": 1,
            "kid": kid,
            "server_id": self.server_id,
            "epoch": self.epoch,
            "session_id": self.session_id,
            "action_id": self.action_id,
            "action_kind": self.action_kind,
            "data_sha256": sha256_hex(&self.data),
            "pairing": self.pairing,
            "nonce": self.nonce,
            "iat": self.iat,
            "exp": self.exp,
        })
    }
}

/// The fields of a consent envelope body; set any of them wrong to forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentSpec {
    /// `c` + ULID, upper case.
    pub record_id: String,
    /// The queue record's id.
    pub decision_id: String,
    /// SHA-256 hex of the exact `question.json` bytes.
    pub subject_sha256: String,
    /// A key of the record's options.
    pub option: String,
    /// SHA-256 hex of the note bytes, or none.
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
    /// The pairing id.
    pub pairing: String,
    /// The daemon origin that served the view.
    pub origin: String,
    /// When the view was shown, Unix seconds.
    pub shown_at: u64,
    /// Issued at, Unix seconds.
    pub iat: u64,
    /// Expires at, Unix seconds.
    pub exp: u64,
    /// 16 random bytes, base64url.
    pub nonce: String,
    /// The `consent` audit entry's `seq`.
    pub audit_seq: u64,
    /// The `consent` audit entry's `prev`.
    pub audit_prev: String,
}

impl ConsentSpec {
    /// A spec answering `decision_id` with `option`, issued now and valid for
    /// 60 seconds, its audit position the first line of an empty chain.
    #[must_use]
    pub fn new(record_id: &str, decision_id: &str, option: &str) -> Self {
        let now = now_secs();
        Self {
            record_id: record_id.to_owned(),
            decision_id: decision_id.to_owned(),
            subject_sha256: sha256_hex(decision_id.as_bytes()),
            option: option.to_owned(),
            note_sha256: None,
            session_id: "session-test".to_owned(),
            server_id: "server-test".to_owned(),
            epoch: "epoch-test".to_owned(),
            repo_id: sha256_hex(b"repo"),
            worktree: "/work".to_owned(),
            branch: "main".to_owned(),
            pairing: "p-test".to_owned(),
            origin: "http://hex-gate.localhost:7741".to_owned(),
            shown_at: now.saturating_sub(5),
            iat: now,
            exp: now + 60,
            nonce: nonce_for(record_id),
            audit_seq: 1,
            audit_prev: FIRST_PREV.to_owned(),
        }
    }

    /// The body JSON with `kid` as the signing key.
    #[must_use]
    pub fn body(&self, kid: &str) -> Value {
        json!({
            "v": 1,
            "kid": kid,
            "record_id": self.record_id,
            "decision_id": self.decision_id,
            "subject_sha256": self.subject_sha256,
            "option": self.option,
            "note_sha256": self.note_sha256,
            "session_id": self.session_id,
            "server_id": self.server_id,
            "epoch": self.epoch,
            "repo_id": self.repo_id,
            "worktree": self.worktree,
            "branch": self.branch,
            "pairing": self.pairing,
            "origin": self.origin,
            "presence": "click",
            "shown_at": self.shown_at,
            "iat": self.iat,
            "exp": self.exp,
            "nonce": self.nonce,
            "audit": {"seq": self.audit_seq, "prev": self.audit_prev},
        })
    }
}

/// 16 bytes derived from `seed`, base64url: a nonce a test can predict.
fn nonce_for(seed: &str) -> String {
    b64(Sha256::digest(seed.as_bytes())
        .iter()
        .take(16)
        .copied()
        .collect::<Vec<u8>>()
        .as_slice())
}

/// An audit log held as lines: appended with the chain intact, then rewritten
/// the ways a forger would.
#[derive(Debug, Clone, Default)]
pub struct AuditChain {
    lines: Vec<Vec<u8>>,
}

impl AuditChain {
    /// An empty log.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// How many lines the log holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// True before the first append.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The hash the next line carries as `prev`: 64 zeros on an empty log.
    #[must_use]
    pub fn prev_hash(&self) -> String {
        self.lines
            .last()
            .map_or_else(|| FIRST_PREV.to_owned(), |line| sha256_hex(line))
    }

    /// `(seq, head)` of the last line; `seq` is 0 and `head` 64 zeros when
    /// the log is empty.
    #[must_use]
    pub fn head(&self) -> (u64, String) {
        (
            u64::try_from(self.lines.len()).unwrap_or(u64::MAX),
            self.prev_hash(),
        )
    }

    /// `audit.head`'s content for the last line.
    #[must_use]
    pub fn head_json(&self) -> Value {
        let (seq, head) = self.head();
        json!({"seq": seq, "head": head})
    }

    /// Appends one line: `{v, seq, ts, event, ...fields, prev}`. `fields` is
    /// an object; any other value adds no field. Returns the line's `seq`
    /// and the new head.
    pub fn append(&mut self, event: &str, fields: &Value) -> (u64, String) {
        let seq = u64::try_from(self.lines.len() + 1).unwrap_or(u64::MAX);
        let mut line = Map::new();
        line.insert("v".to_owned(), json!(1));
        line.insert("seq".to_owned(), json!(seq));
        line.insert("ts".to_owned(), json!(AUDIT_EPOCH_MS + seq));
        line.insert("event".to_owned(), json!(event));
        if let Some(extra) = fields.as_object() {
            line.extend(
                extra
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        }
        line.insert("prev".to_owned(), json!(self.prev_hash()));
        self.lines
            .push(Value::Object(line).to_string().into_bytes());
        self.head()
    }

    /// The bytes of line `seq` (from 1) without its newline.
    #[must_use]
    pub fn line(&self, seq: u64) -> Option<&[u8]> {
        let index = usize::try_from(seq.checked_sub(1)?).ok()?;
        self.lines.get(index).map(Vec::as_slice)
    }

    /// The file's bytes: every line and its newline.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        self.lines
            .iter()
            .flat_map(|line| line.iter().copied().chain(std::iter::once(b'\n')))
            .collect()
    }

    /// Edits line `seq` in place and leaves every later `prev` as it was, so
    /// the chain breaks at the next line (or, on the last line, only the head
    /// differs). False when no such line exists or it does not parse.
    pub fn edit_line(&mut self, seq: u64, edit: impl FnOnce(&mut Map<String, Value>)) -> bool {
        let Some(index) = seq.checked_sub(1).and_then(|at| usize::try_from(at).ok()) else {
            return false;
        };
        let Some(slot) = self.lines.get_mut(index) else {
            return false;
        };
        let Ok(mut line) = serde_json::from_slice::<Map<String, Value>>(slot) else {
            return false;
        };
        edit(&mut line);
        *slot = Value::Object(line).to_string().into_bytes();
        true
    }

    /// Recomputes `prev` on every line after `seq`, so an edit at `seq` leaves
    /// a chain that holds and a head that moved: a rewrite a forger would
    /// make. False when a line does not parse.
    pub fn rechain_after(&mut self, seq: u64) -> bool {
        let Some(from) = usize::try_from(seq).ok() else {
            return false;
        };
        for index in from..self.lines.len() {
            let Some(prev) = index
                .checked_sub(1)
                .and_then(|at| self.lines.get(at))
                .map(|line| sha256_hex(line))
            else {
                return false;
            };
            let Some(slot) = self.lines.get_mut(index) else {
                return false;
            };
            let Ok(mut line) = serde_json::from_slice::<Map<String, Value>>(slot) else {
                return false;
            };
            line.insert("prev".to_owned(), json!(prev));
            *slot = Value::Object(line).to_string().into_bytes();
        }
        true
    }

    /// Keeps the first `keep` lines: a truncated log, shorter than the head
    /// a drain recorded.
    pub fn truncate(&mut self, keep: usize) {
        self.lines.truncate(keep);
    }

    /// Writes `audit.jsonl`, 0600.
    ///
    /// # Errors
    /// [`GateKitError`] when the file cannot be written.
    pub fn write(&self, env: &GateEnv) -> Result<(), GateKitError> {
        write_private(&env.audit_path(), &self.to_bytes())
    }

    /// Writes `audit.head` for the last line, 0600.
    ///
    /// # Errors
    /// [`GateKitError`] when the file cannot be written.
    pub fn write_head(&self, env: &GateEnv) -> Result<(), GateKitError> {
        write_private(
            &env.audit_head_path(),
            self.head_json().to_string().as_bytes(),
        )
    }
}

#[cfg(test)]
mod tests {
    use base64::prelude::BASE64_URL_SAFE_NO_PAD;
    use ed25519_dalek::{Signature, VerifyingKey};

    use super::*;

    fn decode(text: &str) -> Vec<u8> {
        BASE64_URL_SAFE_NO_PAD.decode(text).expect("base64url")
    }

    /// Verifies an envelope's bytes the way a verifier would, with the
    /// signature over a PAE built independently of the forger's.
    fn verifies(envelope: &[u8], public: &VerifyingKey) -> bool {
        let wire: Value = serde_json::from_slice(envelope).expect("envelope json");
        let payload_type = wire["payloadType"].as_str().expect("type");
        let body = decode(wire["payload"].as_str().expect("payload"));
        let sig = decode(wire["signatures"][0]["sig"].as_str().expect("sig"));
        let signature = Signature::from_slice(&sig).expect("64 bytes");
        let mut signed = format!(
            "DSSEv1 {} {payload_type} {} ",
            payload_type.len(),
            body.len()
        )
        .into_bytes();
        signed.extend_from_slice(&body);
        public.verify_strict(&signed, &signature).is_ok()
    }

    #[test]
    fn the_same_label_is_the_same_key_and_another_label_another() {
        let (a, again, b) = (Forger::new("a"), Forger::new("a"), Forger::new("b"));
        assert_eq!(a.kid(), again.kid());
        assert_ne!(a.kid(), b.kid());
        assert_eq!(a.kid().len(), 32);
        assert!(
            a.kid()
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );
    }

    #[test]
    fn the_kid_is_the_hash_prefix_of_the_public_key() {
        let forger = Forger::new("kid");
        let digest = sha256_hex(&forger.public_bytes());
        assert_eq!(Some(forger.kid()), digest.get(..32));
        assert_eq!(decode(&forger.public_b64()), forger.public_bytes());
    }

    #[test]
    fn pae_follows_the_dsse_encoding() {
        assert_eq!(pae("t/x", b"hello"), b"DSSEv1 3 t/x 5 hello");
        assert_eq!(pae("", b""), b"DSSEv1 0  0 ");
    }

    #[test]
    fn a_signed_envelope_verifies_under_its_own_key_only() {
        let (forger, other) = (Forger::new("signer"), Forger::new("other"));
        let envelope = forger.sign("application/x-any", b"{\"a\":1}");
        let public = VerifyingKey::from_bytes(&forger.public_bytes()).expect("key");
        let wrong = VerifyingKey::from_bytes(&other.public_bytes()).expect("key");
        assert!(verifies(&envelope, &public));
        assert!(!verifies(&envelope, &wrong));
    }

    #[test]
    fn a_changed_type_or_body_breaks_the_signature() {
        let forger = Forger::new("tamper");
        let public = VerifyingKey::from_bytes(&forger.public_bytes()).expect("key");
        let mut parts = forger.parts(TYPE_INPUT, b"{}");
        parts.payload_type = TYPE_CONSENT.to_owned();
        assert!(!verifies(&parts.to_bytes(), &public));
        let mut parts = forger.parts(TYPE_INPUT, b"{}");
        parts.payload = b"{ }".to_vec();
        assert!(!verifies(&parts.to_bytes(), &public));
        parts.keyid = Forger::new("other").kid().to_owned();
        assert_eq!(
            parts.to_value()["signatures"][0]["keyid"],
            json!(Forger::new("other").kid())
        );
    }

    #[test]
    fn an_input_envelope_carries_the_scope_and_the_data_hash() {
        let forger = Forger::new("input");
        let mut spec = InputSpec::new("srv", "epoch", "sess", "act-1");
        spec.data = b"{\"option\":\"a\"}".to_vec();
        spec.exp = spec.iat + 5;
        let wire: Value = serde_json::from_slice(&forger.input(&spec)).expect("json");
        assert_eq!(wire["payloadType"], json!(TYPE_INPUT));
        let body: Value =
            serde_json::from_slice(&decode(wire["payload"].as_str().expect("payload")))
                .expect("body");
        assert_eq!(body["kid"], json!(forger.kid()));
        assert_eq!(body["server_id"], json!("srv"));
        assert_eq!(
            body["data_sha256"],
            json!(sha256_hex(b"{\"option\":\"a\"}"))
        );
        assert_eq!(body["exp"].as_u64(), Some(spec.iat + 5));
        assert_eq!(body["nonce"].as_str().map(|n| decode(n).len()), Some(16));
    }

    #[test]
    fn a_consent_envelope_signs_the_audit_position() {
        let forger = Forger::new("consent");
        let mut spec = ConsentSpec::new("C01", "d1", "a");
        spec.audit_seq = 7;
        let wire: Value = serde_json::from_slice(&forger.consent(&spec)).expect("json");
        assert_eq!(wire["payloadType"], json!(TYPE_CONSENT));
        let body: Value =
            serde_json::from_slice(&decode(wire["payload"].as_str().expect("payload")))
                .expect("body");
        assert_eq!(body["audit"]["seq"], json!(7));
        assert_eq!(body["presence"], json!("click"));
        assert_eq!(body["note_sha256"], Value::Null);
    }

    #[test]
    fn hello_echoes_the_nonce_and_the_port() {
        let forger = Forger::new("hello");
        let wire: Value =
            serde_json::from_slice(&forger.hello("00ff", "http://o", 4242, 99)).expect("json");
        assert_eq!(wire["payloadType"], json!(TYPE_HELLO));
        let body: Value =
            serde_json::from_slice(&decode(wire["payload"].as_str().expect("payload")))
                .expect("body");
        assert_eq!(body["nonce"], json!("00ff"));
        assert_eq!(body["control_port"], json!(4242));
        assert_eq!(body["iat"], json!(99));
    }

    #[test]
    fn a_trust_chain_has_one_active_key_and_a_contiguous_seq() {
        let (old, new) = (Forger::new("old"), Forger::new("new"));
        let file = Forger::trust_file(&[&old, &new]);
        assert_eq!(file["seq"], json!(2));
        assert_eq!(file["keys"][0]["status"], json!("revoked"));
        assert_eq!(file["keys"][1]["status"], json!("active"));
        assert_eq!(file["keys"][1]["kid"], json!(new.kid()));
        let records = file["records"].as_array().expect("records");
        assert_eq!(records.len(), 2);
        let reset = serde_json::from_slice::<Value>(&decode(
            records[1]["payload"].as_str().expect("payload"),
        ))
        .expect("body");
        assert_eq!(reset["kind"], json!("reset"));
        assert_eq!(reset["seq"], json!(2));
        assert_eq!(reset["revoke"], json!([old.kid()]));
        assert_eq!(reset["new"]["pub"], json!(new.public_b64()));
    }

    #[test]
    fn install_writes_trust_and_a_matching_pin() {
        let env = GateEnv::new().expect("env");
        let forger = Forger::new("install");
        forger.install(&env).expect("install");
        let trust: Value =
            serde_json::from_slice(&std::fs::read(env.trust_path()).expect("trust")).expect("json");
        let pin: Value =
            serde_json::from_slice(&std::fs::read(env.pin_path()).expect("pin")).expect("json");
        assert_eq!(trust["keys"][0]["kid"], pin["kid"]);
        assert_eq!(pin["accepted_by"], json!("first_run"));
        assert_eq!(pin["trust_seq"], trust["seq"]);
    }

    #[test]
    fn audit_lines_chain_by_the_hash_of_the_line_before() {
        let mut chain = AuditChain::new();
        assert_eq!(chain.head(), (0, FIRST_PREV.to_owned()));
        chain.append("start", &json!({"version": "1"}));
        let first = chain.line(1).expect("line").to_vec();
        let (seq, head) = chain.append("pair", &json!({"pairing": "p1"}));
        assert_eq!(seq, 2);
        let second: Value = serde_json::from_slice(chain.line(2).expect("line")).expect("json");
        assert_eq!(second["prev"], json!(sha256_hex(&first)));
        assert_eq!(second["event"], json!("pair"));
        assert_eq!(second["pairing"], json!("p1"));
        assert_eq!(head, sha256_hex(chain.line(2).expect("line")));
        let first_line: Value = serde_json::from_slice(&first).expect("json");
        assert_eq!(first_line["prev"], json!(FIRST_PREV));
        assert_eq!(first_line["seq"], json!(1));
        assert!(chain.to_bytes().ends_with(b"\n"));
        assert_eq!(
            String::from_utf8_lossy(&chain.to_bytes()).lines().count(),
            2
        );
    }

    #[test]
    fn an_edit_below_the_head_breaks_the_next_link_until_it_is_rechained() {
        let mut chain = AuditChain::new();
        for event in ["start", "pair", "relay", "stop"] {
            chain.append(event, &json!({}));
        }
        let before = chain.head();
        assert!(chain.edit_line(2, |line| {
            line.insert("event".to_owned(), json!("revoke"));
        }));
        let third: Value = serde_json::from_slice(chain.line(3).expect("line")).expect("json");
        assert_ne!(
            third["prev"],
            json!(sha256_hex(chain.line(2).expect("line")))
        );
        assert_eq!(chain.head(), before, "the last line is untouched");
        assert!(chain.rechain_after(2));
        let third: Value = serde_json::from_slice(chain.line(3).expect("line")).expect("json");
        assert_eq!(
            third["prev"],
            json!(sha256_hex(chain.line(2).expect("line")))
        );
        assert_ne!(chain.head(), before, "a consistent rewrite moves the head");
    }

    #[test]
    fn truncation_leaves_a_shorter_log_and_head_files_record_the_last_line() {
        let env = GateEnv::new().expect("env");
        let mut chain = AuditChain::new();
        for event in ["start", "pair", "stop"] {
            chain.append(event, &json!({}));
        }
        chain.write(&env).expect("log");
        chain.write_head(&env).expect("head");
        let recorded: Value =
            serde_json::from_slice(&std::fs::read(env.audit_head_path()).expect("head"))
                .expect("json");
        assert_eq!(recorded["seq"], json!(3));
        chain.truncate(2);
        assert_eq!(chain.head().0, 2);
        assert!(!chain.edit_line(9, |_| {}));
        assert_eq!(chain.line(3), None);
    }
}
