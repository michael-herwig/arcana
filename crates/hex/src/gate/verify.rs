//! Envelope verification: the one function every verifier calls, in `live`
//! mode at receipt and in `stored` mode afterwards.

use std::fmt;

use ed25519_dalek::Signature;

use super::envelope::{self, TYPE_CONSENT, TYPE_INPUT};
use super::proto::{self, ConsentBody, InputBody};
use super::trust::{KeyStatus, Pin, Trust, kid_of};

/// How strictly the time window is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// At receipt: `iat` and `exp` are checked against `now`.
    Live,
    /// Later: the same checks without the time window.
    Stored,
}

/// What a verified envelope must be bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expect<'a> {
    /// The only payload type the caller accepts.
    pub payload_type: &'a str,
    /// The server the body must name, when the caller has one.
    pub server_id: Option<&'a str>,
    /// The server epoch the body must name, when the caller has one.
    pub epoch: Option<&'a str>,
    /// The session the body must name, when the caller has one.
    pub session_id: Option<&'a str>,
    /// The time to check the window against, in Unix seconds.
    pub now: u64,
    /// Whether the window is checked.
    pub mode: Mode,
}

/// The body of an envelope whose signature and bindings checked out. Callers
/// store the envelope as received and never re-serialise these bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    payload: Vec<u8>,
}

impl Verified {
    /// The verified body bytes.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

/// Why verification failed; [`VerifyError::slug`] is the name the verbs print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// The wrapper or the body does not parse.
    Malformed,
    /// The payload type is not the one the caller expects.
    WrongType,
    /// The pin, the trust file or the key does not match.
    UntrustedKey,
    /// The key was replaced by a reset.
    RevokedKey,
    /// The signature does not verify.
    BadSignature,
    /// The body names another server, epoch or session.
    BindingMismatch,
    /// `now` is outside `iat` and `exp`.
    Expired,
    /// The body's `v` is not supported.
    UnsupportedVersion,
    /// The trust file or the pin is absent.
    TrustMissing,
}

impl VerifyError {
    /// The slug as the verbs and the wire print it.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::WrongType => "wrong_type",
            Self::UntrustedKey => "untrusted_key",
            Self::RevokedKey => "revoked_key",
            Self::BadSignature => "bad_signature",
            Self::BindingMismatch => "binding_mismatch",
            Self::Expired => "expired",
            Self::UnsupportedVersion => "unsupported_version",
            Self::TrustMissing => "trust_missing",
        }
    }
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "envelope refused: {}", self.slug())
    }
}

impl std::error::Error for VerifyError {}

/// Verifies `envelope` against the trust file and the pin: the wrapper
/// parses, the type and the pin match, the key is the active one and its
/// `kid` matches its public key, `verify_strict` holds over the
/// pre-authentication encoding, the body parses with its `kid` equal to the
/// signing key's and the bindings hold, and in [`Mode::Live`] the window
/// holds.
///
/// # Errors
/// The [`VerifyError`] of the first step that fails.
pub fn verify(
    envelope: &[u8],
    trust: &Trust,
    pin: &Pin,
    expect: &Expect<'_>,
) -> Result<Verified, VerifyError> {
    let wrapper = envelope::parse(envelope)?;
    if wrapper.payload_type != expect.payload_type {
        return Err(VerifyError::WrongType);
    }
    let active = trust.active().ok_or(VerifyError::UntrustedKey)?;
    if active.kid != pin.kid {
        return Err(VerifyError::UntrustedKey);
    }
    let key = trust
        .keys
        .iter()
        .find(|key| key.kid == wrapper.keyid)
        .ok_or(VerifyError::UntrustedKey)?;
    if key.status == KeyStatus::Revoked {
        return Err(VerifyError::RevokedKey);
    }
    // The kid is recomputed here, not trusted from the file: a trust file
    // that names the pinned kid over another key must not verify for it.
    if key.kid != pin.kid || key.kid != kid_of(&key.public) || key.public.is_weak() {
        return Err(VerifyError::UntrustedKey);
    }
    let signature = Signature::from_slice(&wrapper.sig).map_err(|_| VerifyError::BadSignature)?;
    key.public
        .verify_strict(
            &envelope::pae(&wrapper.payload_type, &wrapper.payload),
            &signature,
        )
        .map_err(|_| VerifyError::BadSignature)?;

    let claims = Claims::read(expect.payload_type, &wrapper.payload)?;
    if claims.kid != wrapper.keyid {
        return Err(VerifyError::BindingMismatch);
    }
    if claims.v != 1 {
        return Err(VerifyError::UnsupportedVersion);
    }
    let bound = |want: Option<&str>, got: &str| want.is_none_or(|want| want == got);
    if !(bound(expect.server_id, &claims.server_id)
        && bound(expect.epoch, &claims.epoch)
        && bound(expect.session_id, &claims.session_id))
    {
        return Err(VerifyError::BindingMismatch);
    }
    if expect.mode == Mode::Live
        && (claims.iat > expect.now.saturating_add(MAX_SKEW_SECS) || expect.now > claims.exp)
    {
        return Err(VerifyError::Expired);
    }
    Ok(Verified {
        payload: wrapper.payload,
    })
}

/// How far ahead of `now` an `iat` may lie, in seconds.
const MAX_SKEW_SECS: u64 = 60;

/// The fields of a signed body that verification reads.
struct Claims {
    v: u32,
    kid: String,
    server_id: String,
    epoch: String,
    session_id: String,
    iat: u64,
    exp: u64,
}

impl Claims {
    /// Reads `body` as the body of `payload_type`, refusing unknown fields,
    /// duplicate keys and a type that carries no scope.
    fn read(payload_type: &str, body: &[u8]) -> Result<Self, VerifyError> {
        match payload_type {
            TYPE_INPUT => {
                let body: InputBody =
                    proto::from_slice(body).map_err(|_| VerifyError::Malformed)?;
                Ok(Self {
                    v: body.v,
                    kid: body.kid,
                    server_id: body.server_id,
                    epoch: body.epoch,
                    session_id: body.session_id,
                    iat: body.iat,
                    exp: body.exp,
                })
            }
            TYPE_CONSENT => {
                let body: ConsentBody =
                    proto::from_slice(body).map_err(|_| VerifyError::Malformed)?;
                Ok(Self {
                    v: body.v,
                    kid: body.kid,
                    server_id: body.server_id,
                    epoch: body.epoch,
                    session_id: body.session_id,
                    iat: body.iat,
                    exp: body.exp,
                })
            }
            _ => Err(VerifyError::WrongType),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slug_of_the_record_is_distinct() {
        let all = [
            VerifyError::Malformed,
            VerifyError::WrongType,
            VerifyError::UntrustedKey,
            VerifyError::RevokedKey,
            VerifyError::BadSignature,
            VerifyError::BindingMismatch,
            VerifyError::Expired,
            VerifyError::UnsupportedVersion,
            VerifyError::TrustMissing,
        ];
        let mut slugs: Vec<_> = all.iter().map(|error| error.slug()).collect();
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), all.len());
    }
}
