//! The DSSE wire the gate signs and the spine verifies: a payload type, the
//! body bytes and exactly one Ed25519 signature over the pre-authentication
//! encoding of both.

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};

use super::proto::{self, EnvelopeWire};
use super::verify::VerifyError;

/// The payload type of a relayed input action.
pub const TYPE_INPUT: &str = "application/vnd.hex.gate.input.v1+json";

/// The payload type of a confirmed consent.
pub const TYPE_CONSENT: &str = "application/vnd.hex.consent.v1+json";

/// The payload type of the daemon's signed `hello`.
pub const TYPE_HELLO: &str = "application/vnd.hex.gate.hello.v1+json";

/// The payload type of a trust-file record.
pub const TYPE_TRUST: &str = "application/vnd.hex.gate.trust.v1+json";

/// The largest envelope a verifier reads.
pub const MAX_BYTES: usize = 16 * 1024;

/// The length of an Ed25519 signature.
const SIG_BYTES: usize = 64;

/// A parsed wrapper: its signature is not yet checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    /// The payload type the signature covers.
    pub payload_type: String,
    /// The body bytes, decoded; never re-serialised.
    pub payload: Vec<u8>,
    /// The `kid` the signature claims.
    pub keyid: String,
    /// The 64 signature bytes.
    pub sig: Vec<u8>,
}

/// Parses the wrapper, refusing duplicate keys, unknown fields, an envelope
/// over [`MAX_BYTES`], base64 that is not unpadded base64url and any count of
/// signatures but one, which must be 64 bytes long.
///
/// # Errors
/// [`VerifyError::Malformed`] for any wrapper that does not parse.
pub fn parse(bytes: &[u8]) -> Result<Envelope, VerifyError> {
    if bytes.len() > MAX_BYTES {
        return Err(VerifyError::Malformed);
    }
    let wire: EnvelopeWire = proto::from_slice(bytes).map_err(|_| VerifyError::Malformed)?;
    let [signature] = wire.signatures.as_slice() else {
        return Err(VerifyError::Malformed);
    };
    let sig = BASE64_URL_SAFE_NO_PAD
        .decode(&signature.sig)
        .map_err(|_| VerifyError::Malformed)?;
    if sig.len() != SIG_BYTES {
        return Err(VerifyError::Malformed);
    }
    let payload = BASE64_URL_SAFE_NO_PAD
        .decode(&wire.payload)
        .map_err(|_| VerifyError::Malformed)?;
    Ok(Envelope {
        payload_type: wire.payload_type,
        payload,
        keyid: signature.keyid.clone(),
        sig,
    })
}

/// The pre-authentication encoding the signature covers:
/// `DSSEv1 <len type> <type> <len body> <body>`.
pub(super) fn pae(payload_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}
