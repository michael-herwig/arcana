//! The device proof: the browser's P-256 key, read from its JWK by hand,
//! and the check of a `WebCrypto` signature over the proof message.

use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use serde_json::{Value, json};

/// Why a proof was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProofError {
    /// No live challenge was issued to this pairing under that nonce.
    #[error("no such challenge")]
    Challenge,
    /// The signature does not verify under the pairing's key.
    #[error("the signature does not verify")]
    Signature,
    /// The purpose is none of `enter`, `consent` and `renew`.
    #[error("unknown purpose")]
    Purpose,
    /// No pairing has that id.
    #[error("no such pairing")]
    Pairing,
}

/// Why a JWK was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum JwkError {
    /// Not an object.
    #[error("the key is not an object")]
    Shape,
    /// A private key, or a key of another type or curve.
    #[error("the key is private or not P-256")]
    Kind,
    /// A coordinate is not 32 bytes of unpadded base64url.
    #[error("a coordinate is malformed")]
    Coordinate,
    /// The point is not on the curve.
    #[error("the point is not on the curve")]
    Point,
}

/// A public P-256 key as a browser exports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceJwk {
    x: String,
    y: String,
    key: VerifyingKey,
}

impl DeviceJwk {
    /// The four members the pairings file keeps: `kty`, `crv`, `x`, `y`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({"kty": "EC", "crv": "P-256", "x": self.x, "y": self.y})
    }
}

/// Reads a JWK: `kty` `EC`, `crv` `P-256`, a `x` and a `y` of 32 bytes each
/// in unpadded base64url, a point on the curve, and no `d`. Every other
/// member (`alg`, `ext`, `key_ops`, `kid`) is ignored, as Firefox adds `alg`.
///
/// # Errors
/// [`JwkError`] names the first thing wrong with it.
pub fn parse_jwk(value: &Value) -> Result<DeviceJwk, JwkError> {
    let object = value.as_object().ok_or(JwkError::Shape)?;
    let text = |name: &str| object.get(name).and_then(Value::as_str);
    if object.contains_key("d") || text("kty") != Some("EC") || text("crv") != Some("P-256") {
        return Err(JwkError::Kind);
    }
    let coordinate = |name: &str| -> Result<(String, Vec<u8>), JwkError> {
        let encoded = text(name).ok_or(JwkError::Coordinate)?;
        let bytes = B64.decode(encoded).map_err(|_| JwkError::Coordinate)?;
        if bytes.len() == 32 {
            Ok((encoded.to_owned(), bytes))
        } else {
            Err(JwkError::Coordinate)
        }
    };
    let (x, x_bytes) = coordinate("x")?;
    let (y, y_bytes) = coordinate("y")?;
    let mut point = Vec::with_capacity(65);
    point.push(0x04);
    point.extend_from_slice(&x_bytes);
    point.extend_from_slice(&y_bytes);
    let key = VerifyingKey::from_sec1_bytes(&point).map_err(|_| JwkError::Point)?;
    Ok(DeviceJwk { x, y, key })
}

/// The message a device signs: `hex-gate.device.v1`, the purpose, the nonce
/// and the binding, one per line.
#[must_use]
pub fn message(purpose: &str, nonce: &str, binding: &str) -> Vec<u8> {
    format!("hex-gate.device.v1\n{purpose}\n{nonce}\n{binding}").into_bytes()
}

/// Verifies an IEEE P1363 signature (`r` then `s`, 64 bytes) over `message`
/// with SHA-256. A high `s` is accepted: `WebCrypto` may emit one.
///
/// # Errors
/// [`ProofError::Signature`] for a malformed or non-verifying signature.
pub fn verify(jwk: &DeviceJwk, message: &[u8], signature: &[u8]) -> Result<(), ProofError> {
    let signature = Signature::from_slice(signature).map_err(|_| ProofError::Signature)?;
    jwk.key
        .verify(message, &signature.normalize_s())
        .map_err(|_| ProofError::Signature)
}

/// True for the three purposes a challenge can serve.
pub(crate) fn known_purpose(purpose: &str) -> bool {
    matches!(purpose, "enter" | "consent" | "renew")
}
