//! The daemon's key: generation, the trust file and pin it writes, and the
//! signing of the four envelope types. This crate holds the only signing key;
//! `hex` verifies.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::console::now_rfc3339;
use crate::gate::envelope::{MAX_BYTES, TYPE_CONSENT, TYPE_HELLO, TYPE_INPUT, TYPE_TRUST};
use crate::gate::proto::{
    self, EnvelopeWire, KeyState, NewKey, PinFile, PinSource, SignatureWire, TrustFile,
    TrustKeyEntry, TrustKeyStatus, TrustRecordBody, TrustRecordKind,
};
use crate::paths::{self, Dirs, PathsError};
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signer as _, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::gate_daemon::state::{HandleError, Signer};

/// The only payload types this daemon signs.
const SIGNABLE: [&str; 4] = [TYPE_INPUT, TYPE_CONSENT, TYPE_HELLO, TYPE_TRUST];

/// The most a state file this module reads may hold.
const FILE_LIMIT: usize = 1024 * 1024;

/// Why the key, the trust file or the pin could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum SignError {
    /// A state path failed its checks or an operating-system call.
    #[error(transparent)]
    Paths(#[from] PathsError),
    /// A file operation outside the state-path checks failed.
    #[error("{}: {source}", path.display())]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The operating-system error.
        source: io::Error,
    },
    /// The operating system gave no random bytes.
    #[error("no random bytes for a key: {0}")]
    Random(getrandom::Error),
    /// A state file does not hold what the record says it holds.
    #[error("{what} is unusable: {why}")]
    Invalid {
        /// The file or value.
        what: &'static str,
        /// What is wrong with it.
        why: String,
    },
    /// There is no trust file to reset or accept from.
    #[error("there is no trust file")]
    NoTrust,
    /// The confirmation is not the `kid` of the active key.
    #[error("the confirmation is not the active key id")]
    Confirm,
}

impl SignError {
    fn invalid(what: &'static str, why: impl fmt::Display) -> Self {
        Self::Invalid {
            what,
            why: why.to_string(),
        }
    }
}

/// No key is loaded: the state before the key file is read, and while it is missing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSigner;

impl Signer for NoSigner {
    fn kid(&self) -> Option<String> {
        None
    }

    fn sign(&self, _payload_type: &str, _body: &[u8]) -> Result<Vec<u8>, HandleError> {
        Err(HandleError("the gate has no signing key".to_owned()))
    }
}

/// `<S>/key/<kid>.json`: `{v: 1, kid, alg: "ed25519", seed: b64url(32)}`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    v: u32,
    kid: String,
    alg: String,
    seed: String,
}

struct Active {
    kid: String,
    key: SigningKey,
}

/// The daemon's signing key, or the knowledge that it has none.
pub struct Keyring {
    active: Option<Active>,
}

impl fmt::Debug for Keyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keyring")
            .field("kid", &self.active.as_ref().map(|active| &active.kid))
            .finish_non_exhaustive()
    }
}

impl Keyring {
    const fn missing() -> Self {
        Self { active: None }
    }

    /// Loads the key, or at a first start writes it with the genesis record
    /// and the pin. The active key's file missing, or a pin without a trust
    /// file, starts the daemon with no key and writes nothing: a genesis is
    /// never adopted over an existing pin.
    ///
    /// # Errors
    /// [`SignError`] when a state file is refused, unreadable or inconsistent.
    pub fn open(dirs: &Dirs) -> Result<Self, SignError> {
        let Some(trust_bytes) = read_optional(&trust_path(dirs))? else {
            // Any entry named like the pin blocks a genesis, even one whose
            // mode or type the read checks would refuse: adopting a new key
            // beside a pin the daemon cannot judge would replace what the human accepted.
            if exists(&pin_path(dirs))? {
                return Ok(Self::missing());
            }
            return genesis(dirs);
        };
        let trust = parse_trust(&trust_bytes)?;
        let active = active_entry(&trust)?;
        let public = public_of(active)?;
        remove_revoked_seeds(dirs, &trust)?;
        let Some(key_bytes) = read_optional(&key_path(dirs, &active.kid)?)? else {
            return Ok(Self::missing());
        };
        let file: KeyFile = proto::from_slice(&key_bytes)
            .map_err(|error| SignError::invalid("the key file", error))?;
        let key = key_from_file(&file, &active.kid)?;
        if key.verifying_key() != public {
            return Err(SignError::invalid(
                "the key file",
                "its key is not the trust file's",
            ));
        }
        Ok(Self {
            active: Some(Active {
                kid: active.kid.clone(),
                key,
            }),
        })
    }

    /// Whether the active key is loaded.
    #[must_use]
    pub const fn key_state(&self) -> KeyState {
        if self.active.is_some() {
            KeyState::Ok
        } else {
            KeyState::Missing
        }
    }
}

impl Signer for Keyring {
    fn kid(&self) -> Option<String> {
        self.active.as_ref().map(|active| active.kid.clone())
    }

    fn sign(&self, payload_type: &str, body: &[u8]) -> Result<Vec<u8>, HandleError> {
        if !SIGNABLE.contains(&payload_type) {
            return Err(HandleError(format!(
                "the gate does not sign {payload_type:?}"
            )));
        }
        let Some(active) = &self.active else {
            return Err(HandleError("the gate has no signing key".to_owned()));
        };
        envelope(&active.key, &active.kid, payload_type, body)
    }
}

/// The envelope of `body`: one signature over its PAE, at most
/// [`MAX_BYTES`] long.
fn envelope(
    key: &SigningKey,
    kid: &str,
    payload_type: &str,
    body: &[u8],
) -> Result<Vec<u8>, HandleError> {
    let signature = key.sign(&pae(payload_type, body)).to_bytes();
    let wire = EnvelopeWire {
        payload_type: payload_type.to_owned(),
        payload: BASE64_URL_SAFE_NO_PAD.encode(body),
        signatures: vec![SignatureWire {
            keyid: kid.to_owned(),
            sig: BASE64_URL_SAFE_NO_PAD.encode(signature),
        }],
    };
    let bytes = serde_json::to_vec(&wire).map_err(|error| HandleError(error.to_string()))?;
    if bytes.len() > MAX_BYTES {
        return Err(HandleError(format!(
            "the envelope is {} bytes, over the {MAX_BYTES} limit",
            bytes.len()
        )));
    }
    Ok(bytes)
}

/// The DSSE pre-authentication encoding: `DSSEv1 <len type> <type> <len body> <body>`.
fn pae(payload_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// Replaces the active key: writes a new key and a signed `reset` record,
/// marks the old key revoked, deletes its seed and rewrites the pin. Works
/// when the old key's file is already gone.
///
/// # Errors
/// [`SignError::Confirm`] when `confirm` is not the active `kid`;
/// [`SignError::NoTrust`] before a first start; any other [`SignError`] when
/// a state file is refused or cannot be written.
pub fn reset(dirs: &Dirs, confirm: &str) -> Result<Keyring, SignError> {
    let bytes = read_optional(&trust_path(dirs))?.ok_or(SignError::NoTrust)?;
    let mut trust = parse_trust(&bytes)?;
    let old = active_entry(&trust)?.kid.clone();
    if confirm != old {
        return Err(SignError::Confirm);
    }
    let (key, kid) = new_key()?;
    write_key(dirs, &key, &kid)?;
    let now = now_rfc3339();
    let seq = trust.seq + 1;
    let record = trust_record(
        &key,
        &kid,
        seq,
        TrustRecordKind::Reset,
        std::slice::from_ref(&old),
        &now,
    )?;
    for entry in &mut trust.keys {
        if entry.kid == old {
            entry.status = TrustKeyStatus::Revoked;
            entry.revoked_at = Some(now.clone());
        }
    }
    trust.keys.push(key_entry(&key, &kid, &now));
    trust.records.push(record);
    trust.seq = seq;
    write_json(&trust_path(dirs), &trust)?;
    write_pin(dirs, &kid, seq, PinSource::KeyReset)?;
    remove_if_present(&key_path(dirs, &old)?)?;
    Ok(Keyring {
        active: Some(Active { kid, key }),
    })
}

/// Writes the pin for the active key as the human's act (`trust accept`).
///
/// # Errors
/// [`SignError::Confirm`] when `kid` is not the active key's;
/// [`SignError::NoTrust`] without a trust file; any other [`SignError`] when
/// a state file is refused or cannot be written.
pub fn accept(dirs: &Dirs, kid: &str) -> Result<(), SignError> {
    let bytes = read_optional(&trust_path(dirs))?.ok_or(SignError::NoTrust)?;
    let trust = parse_trust(&bytes)?;
    if active_entry(&trust)?.kid != kid {
        return Err(SignError::Confirm);
    }
    write_pin(dirs, kid, trust.seq, PinSource::Human)
}

/// The first start: key, then trust file with the genesis record, then pin.
fn genesis(dirs: &Dirs) -> Result<Keyring, SignError> {
    let (key, kid) = new_key()?;
    write_key(dirs, &key, &kid)?;
    let now = now_rfc3339();
    let record = trust_record(&key, &kid, 1, TrustRecordKind::Genesis, &[], &now)?;
    let trust = TrustFile {
        schema_version: 1,
        seq: 1,
        keys: vec![key_entry(&key, &kid, &now)],
        records: vec![record],
    };
    write_json(&trust_path(dirs), &trust)?;
    write_pin(dirs, &kid, 1, PinSource::FirstRun)?;
    Ok(Keyring {
        active: Some(Active { kid, key }),
    })
}

/// A key from the operating system's random source and its `kid`.
fn new_key() -> Result<(SigningKey, String), SignError> {
    let mut seed = [0_u8; 32];
    getrandom::fill(&mut seed).map_err(SignError::Random)?;
    let key = SigningKey::from_bytes(&seed);
    seed.fill(0);
    let kid = kid_of(key.verifying_key().as_bytes());
    Ok((key, kid))
}

/// Lower-case hex of the first 16 bytes of SHA-256(public key): 32 characters.
fn kid_of(public: &[u8; 32]) -> String {
    Sha256::digest(public)
        .iter()
        .take(16)
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

fn key_entry(key: &SigningKey, kid: &str, now: &str) -> TrustKeyEntry {
    TrustKeyEntry {
        kid: kid.to_owned(),
        public: BASE64_URL_SAFE_NO_PAD.encode(key.verifying_key().as_bytes()),
        status: TrustKeyStatus::Active,
        created: now.to_owned(),
        revoked_at: None,
    }
}

/// A trust record signed by the key it introduces.
fn trust_record(
    key: &SigningKey,
    kid: &str,
    seq: u64,
    purpose: TrustRecordKind,
    revoke: &[String],
    now: &str,
) -> Result<EnvelopeWire, SignError> {
    let record = TrustRecordBody {
        v: 1,
        seq,
        kind: purpose,
        new: NewKey {
            kid: kid.to_owned(),
            public: BASE64_URL_SAFE_NO_PAD.encode(key.verifying_key().as_bytes()),
        },
        revoke: revoke.to_vec(),
        at: now.to_owned(),
    };
    let body =
        serde_json::to_vec(&record).map_err(|error| SignError::invalid("a trust record", error))?;
    let bytes = envelope(key, kid, TYPE_TRUST, &body)
        .map_err(|error| SignError::invalid("a trust record", error))?;
    proto::from_slice(&bytes).map_err(|error| SignError::invalid("a trust record", error))
}

fn write_pin(dirs: &Dirs, kid: &str, trust_seq: u64, by: PinSource) -> Result<(), SignError> {
    let pin = PinFile {
        schema_version: 1,
        kid: kid.to_owned(),
        trust_seq,
        accepted_at: now_rfc3339(),
        accepted_by: by,
    };
    write_json(&pin_path(dirs), &pin)
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), SignError> {
    let bytes =
        serde_json::to_vec(value).map_err(|error| SignError::invalid("a state file", error))?;
    paths::write_private(path, &bytes)?;
    Ok(())
}

fn write_key(dirs: &Dirs, key: &SigningKey, kid: &str) -> Result<(), SignError> {
    ensure_key_dir(dirs)?;
    let file = KeyFile {
        v: 1,
        kid: kid.to_owned(),
        alg: "ed25519".to_owned(),
        seed: BASE64_URL_SAFE_NO_PAD.encode(key.to_bytes()),
    };
    write_json(&key_path(dirs, kid)?, &file)
}

/// `<S>/key`, created 0700 and refused when it is a symlink or another type.
fn ensure_key_dir(dirs: &Dirs) -> Result<(), SignError> {
    let dir = key_dir(dirs);
    match create_private_dir(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(source) => return Err(SignError::Io { path: dir, source }),
    }
    let meta = std::fs::symlink_metadata(&dir).map_err(|source| SignError::Io {
        path: dir.clone(),
        source,
    })?;
    if meta.is_dir() {
        Ok(())
    } else {
        Err(SignError::invalid(
            "the key directory",
            "it is a symlink or not a directory",
        ))
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new().mode(paths::DIR_MODE).create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir(dir)
}

fn parse_trust(bytes: &[u8]) -> Result<TrustFile, SignError> {
    let trust: TrustFile =
        proto::from_slice(bytes).map_err(|error| SignError::invalid("the trust file", error))?;
    if trust.schema_version != 1 {
        return Err(SignError::invalid(
            "the trust file",
            format!("schema_version {}", trust.schema_version),
        ));
    }
    Ok(trust)
}

/// The one active key of the trust file.
fn active_entry(trust: &TrustFile) -> Result<&TrustKeyEntry, SignError> {
    let mut active = trust
        .keys
        .iter()
        .filter(|entry| entry.status == TrustKeyStatus::Active);
    match (active.next(), active.next()) {
        (Some(entry), None) => Ok(entry),
        _ => Err(SignError::invalid(
            "the trust file",
            "it does not hold exactly one active key",
        )),
    }
}

/// The public key of `entry`, refused when its `kid` is not derived from it or
/// when it is a weak key.
fn public_of(entry: &TrustKeyEntry) -> Result<VerifyingKey, SignError> {
    let bytes: [u8; 32] = BASE64_URL_SAFE_NO_PAD
        .decode(&entry.public)
        .ok()
        .and_then(|raw| raw.try_into().ok())
        .ok_or_else(|| SignError::invalid("the trust file", "a public key is not 32 bytes"))?;
    let public = VerifyingKey::from_bytes(&bytes)
        .map_err(|_| SignError::invalid("the trust file", "a public key is not a point"))?;
    if public.is_weak() || kid_of(&bytes) != entry.kid {
        return Err(SignError::invalid(
            "the trust file",
            "a key is weak or its kid is not derived from it",
        ));
    }
    Ok(public)
}

fn key_from_file(file: &KeyFile, kid: &str) -> Result<SigningKey, SignError> {
    let seed: [u8; 32] = BASE64_URL_SAFE_NO_PAD
        .decode(&file.seed)
        .ok()
        .and_then(|raw| raw.try_into().ok())
        .ok_or_else(|| SignError::invalid("the key file", "the seed is not 32 bytes"))?;
    if file.v != 1 || file.alg != "ed25519" || file.kid != kid {
        return Err(SignError::invalid(
            "the key file",
            "version, algorithm or kid differ from the trust file",
        ));
    }
    Ok(SigningKey::from_bytes(&seed))
}

/// Deletes the seed of every revoked key: a reset interrupted after the trust
/// file was written still ends with the old seed gone.
fn remove_revoked_seeds(dirs: &Dirs, trust: &TrustFile) -> Result<(), SignError> {
    for entry in &trust.keys {
        if entry.status == TrustKeyStatus::Revoked {
            remove_if_present(&key_path(dirs, &entry.kid)?)?;
        }
    }
    Ok(())
}

fn remove_if_present(path: &Path) -> Result<(), SignError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(SignError::Io {
            path: path.to_owned(),
            source,
        }),
    }
}

/// The file's bytes, or `None` when it does not exist.
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, SignError> {
    match paths::read_private(path, FILE_LIMIT) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// True when anything, a symlink included, is named `path`.
fn exists(path: &Path) -> Result<bool, SignError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(SignError::Io {
            path: path.to_owned(),
            source,
        }),
    }
}

/// True when `error` is the operating system's "no such file".
pub(crate) fn is_not_found(error: &PathsError) -> bool {
    std::error::Error::source(error)
        .and_then(|source| source.downcast_ref::<io::Error>())
        .is_some_and(|source| source.kind() == io::ErrorKind::NotFound)
}

fn trust_path(dirs: &Dirs) -> PathBuf {
    dirs.state().join("trust.json")
}

fn pin_path(dirs: &Dirs) -> PathBuf {
    dirs.config().join("gate-pin.json")
}

fn key_dir(dirs: &Dirs) -> PathBuf {
    dirs.state().join("key")
}

/// The key file of `kid`. A `kid` that is not 32 lower-case hex characters
/// is refused: it names a path, and a trust file edited to say `../x` must
/// not make the daemon read or delete outside `<S>/key`.
fn key_path(dirs: &Dirs, kid: &str) -> Result<PathBuf, SignError> {
    if kid.len() != 32
        || !kid
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(SignError::invalid(
            "a key id",
            "not 32 lower-case hex characters",
        ));
    }
    Ok(key_dir(dirs).join(format!("{kid}.json")))
}
