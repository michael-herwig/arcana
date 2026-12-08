//! The trust file (the keys the daemon signs with, one of them active) and
//! the pin (the key the human accepted). A verifier needs both to agree.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::VerifyingKey;
use sha2::{Digest, Sha256};

use super::proto::{self, PinFile, TrustFile, TrustKeyStatus, TrustRecordBody};
use super::verify::VerifyError;

/// The largest trust or pin file read; a bigger one is not a file the daemon wrote.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// How often a running session may read the files again.
const REREAD_EVERY: Duration = Duration::from_secs(1);

/// Whether a key may still verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStatus {
    /// The one key that verifies.
    Active,
    /// A key a reset replaced.
    Revoked,
}

/// One key of the trust file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustKey {
    /// The 32 hex characters of SHA-256(public key)[..16], recomputed at load.
    pub kid: String,
    /// The public key.
    pub public: VerifyingKey,
    /// Whether it may verify.
    pub status: KeyStatus,
}

/// The loaded trust file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    /// The sequence number of the last record.
    pub seq: u64,
    /// Every key, exactly one of them active.
    pub keys: Vec<TrustKey>,
}

impl Trust {
    /// The key that verifies, if the file names one.
    #[must_use]
    pub fn active(&self) -> Option<&TrustKey> {
        self.keys.iter().find(|key| key.status == KeyStatus::Active)
    }
}

/// The loaded pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The key the human accepted.
    pub kid: String,
    /// The trust sequence number the pin was written at.
    pub trust_seq: u64,
}

/// The `kid` of `public`: the first 16 bytes of its SHA-256 as 32 lower-case hex characters.
#[must_use]
pub fn kid_of(public: &VerifyingKey) -> String {
    Sha256::digest(public.as_bytes())
        .iter()
        .take(16)
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

/// Reads a state file of at most [`MAX_FILE_BYTES`]; any failure to read is
/// the same refusal as an absent file.
fn read_state_file(path: &Path) -> Result<Vec<u8>, VerifyError> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| VerifyError::TrustMissing)?;
    if u64::try_from(bytes.len()).is_ok_and(|len| len > MAX_FILE_BYTES) {
        return Err(VerifyError::TrustMissing);
    }
    Ok(bytes)
}

/// Loads `<state dir>/trust.json`: weak keys refused, exactly one key active,
/// `seq` contiguous, every `kid` recomputed from its public key.
///
/// # Errors
/// [`VerifyError::TrustMissing`] for an absent, unreadable or unparseable
/// file and [`VerifyError::UntrustedKey`] for one that breaks a rule above.
pub fn load_trust(path: &Path) -> Result<Trust, VerifyError> {
    let file: TrustFile =
        proto::from_slice(&read_state_file(path)?).map_err(|_| VerifyError::TrustMissing)?;
    if file.schema_version != 1 {
        return Err(VerifyError::TrustMissing);
    }
    check_records(&file)?;
    let mut keys = Vec::with_capacity(file.keys.len());
    for entry in &file.keys {
        let bytes: [u8; 32] = BASE64_URL_SAFE_NO_PAD
            .decode(&entry.public)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(VerifyError::UntrustedKey)?;
        let public = VerifyingKey::from_bytes(&bytes).map_err(|_| VerifyError::UntrustedKey)?;
        if public.is_weak() || entry.kid != kid_of(&public) {
            return Err(VerifyError::UntrustedKey);
        }
        if keys.iter().any(|key: &TrustKey| key.kid == entry.kid) {
            return Err(VerifyError::UntrustedKey);
        }
        keys.push(TrustKey {
            kid: entry.kid.clone(),
            public,
            status: match entry.status {
                TrustKeyStatus::Active => KeyStatus::Active,
                TrustKeyStatus::Revoked => KeyStatus::Revoked,
            },
        });
    }
    let active = keys
        .iter()
        .filter(|key| key.status == KeyStatus::Active)
        .count();
    if active != 1 {
        return Err(VerifyError::UntrustedKey);
    }
    Ok(Trust {
        seq: file.seq,
        keys,
    })
}

/// The records run 1, 2, 3 and so on, and the file's `seq` is the last of them.
fn check_records(file: &TrustFile) -> Result<(), VerifyError> {
    if u64::try_from(file.records.len()) != Ok(file.seq) || file.records.is_empty() {
        return Err(VerifyError::UntrustedKey);
    }
    for (expected, record) in (1_u64..).zip(&file.records) {
        let payload = BASE64_URL_SAFE_NO_PAD
            .decode(&record.payload)
            .map_err(|_| VerifyError::UntrustedKey)?;
        let body: TrustRecordBody =
            proto::from_slice(&payload).map_err(|_| VerifyError::UntrustedKey)?;
        if body.seq != expected {
            return Err(VerifyError::UntrustedKey);
        }
    }
    Ok(())
}

/// Loads `<config dir>/hex/gate-pin.json`.
///
/// # Errors
/// [`VerifyError::TrustMissing`] for an absent, unreadable or unparseable file.
pub fn load_pin(path: &Path) -> Result<Pin, VerifyError> {
    let file: PinFile =
        proto::from_slice(&read_state_file(path)?).map_err(|_| VerifyError::TrustMissing)?;
    if file.schema_version != 1 {
        return Err(VerifyError::TrustMissing);
    }
    Ok(Pin {
        kid: file.kid,
        trust_seq: file.trust_seq,
    })
}

/// What a file looked like when it was last read.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

fn stamp(path: &Path) -> Result<Stamp, VerifyError> {
    let meta = fs::metadata(path).map_err(|_| VerifyError::TrustMissing)?;
    Ok(Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

/// The trust and pin files a running session server follows: it pins the
/// active `kid` and the `seq` at start, re-reads both files when their size
/// or mtime changed (at most once a second), and latches on any change of
/// `kid` or `seq`.
#[derive(Debug)]
pub struct Watch {
    trust_path: PathBuf,
    pin_path: PathBuf,
    trust: Trust,
    pin: Pin,
    kid: String,
    seq: u64,
    stamps: (Stamp, Stamp),
    last_read: Instant,
    /// Why the last read refused, until a later read succeeds.
    refusal: Option<VerifyError>,
    latched: bool,
}

impl Watch {
    /// The trust file and the pin file it follows.
    #[must_use]
    pub fn paths(&self) -> (&Path, &Path) {
        (&self.trust_path, &self.pin_path)
    }

    /// Loads both files and pins `(kid, seq)`.
    ///
    /// # Errors
    /// [`VerifyError::TrustMissing`] when either file is absent and
    /// [`VerifyError::UntrustedKey`] when the pin is for another key.
    pub fn start(trust_path: &Path, pin_path: &Path, now: Instant) -> Result<Self, VerifyError> {
        let stamps = (stamp(trust_path), stamp(pin_path));
        let trust = load_trust(trust_path)?;
        let pin = load_pin(pin_path)?;
        let (stamps, kid) = match (stamps, trust.active()) {
            ((Ok(trust_stamp), Ok(pin_stamp)), Some(active)) if active.kid == pin.kid => {
                ((trust_stamp, pin_stamp), active.kid.clone())
            }
            _ => return Err(VerifyError::UntrustedKey),
        };
        Ok(Self {
            trust_path: trust_path.to_path_buf(),
            pin_path: pin_path.to_path_buf(),
            seq: trust.seq,
            trust,
            pin,
            kid,
            stamps,
            last_read: now,
            refusal: None,
            latched: false,
        })
    }

    /// The `(kid, seq)` pinned at start.
    #[must_use]
    pub fn pinned(&self) -> (&str, u64) {
        (&self.kid, self.seq)
    }

    /// Whether a change of `kid` or `seq` latched this watcher.
    #[must_use]
    pub fn latched(&self) -> bool {
        self.latched
    }

    /// The current trust and pin, re-read first when a second has passed
    /// since the last read and a file's size or mtime changed.
    ///
    /// # Errors
    /// [`VerifyError::UntrustedKey`] once latched, and the load error of a
    /// file that no longer reads, until a later read succeeds.
    pub fn check(&mut self, now: Instant) -> Result<(&Trust, &Pin), VerifyError> {
        if !self.latched && now.saturating_duration_since(self.last_read) >= REREAD_EVERY {
            self.last_read = now;
            self.refusal = self.reread().err();
        }
        match self.refusal {
            Some(error) => Err(error),
            None => Ok((&self.trust, &self.pin)),
        }
    }

    fn reread(&mut self) -> Result<(), VerifyError> {
        let stamps = (stamp(&self.trust_path)?, stamp(&self.pin_path)?);
        if stamps == self.stamps && self.refusal.is_none() {
            return Ok(());
        }
        let trust = load_trust(&self.trust_path)?;
        let pin = load_pin(&self.pin_path)?;
        if trust.active().map(|key| key.kid.as_str()) != Some(self.kid.as_str())
            || trust.seq != self.seq
            || pin.kid != self.kid
        {
            self.latched = true;
            return Err(VerifyError::UntrustedKey);
        }
        self.trust = trust;
        self.pin = pin;
        self.stamps = stamps;
        Ok(())
    }
}
