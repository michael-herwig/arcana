//! `gate::verify` and the files it trusts: one forged envelope per slug, the
//! pin rules, the trust loader, and the watcher that latches a running
//! session when the key or the sequence moves. Envelopes, trust files and
//! pins are forged by the test kit; clocks are injected, nothing sleeps.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] bodies unwrap and index fixtures they just built"
)]

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::VerifyingKey;
use hex::gate::envelope::{self, MAX_BYTES, TYPE_CONSENT, TYPE_HELLO, TYPE_INPUT, TYPE_TRUST};
use hex::gate::trust::{self, KeyStatus, Pin, Trust, TrustKey, Watch};
use hex::gate::verify::{Expect, Mode, Verified, VerifyError, verify};
use hex_testkit::gate::{ConsentSpec, Forger, GateEnv, InputSpec, sha256_hex};
use serde_json::{Value, json};

const NOW: u64 = 1_800_000_000;

type InputEdit = fn(&mut InputSpec);
type ConsentEdit = fn(&mut ConsentSpec);

/// The group order of Ed25519, little endian.
const GROUP_ORDER: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];

fn b64(bytes: &[u8]) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

fn public_of(forger: &Forger) -> VerifyingKey {
    VerifyingKey::from_bytes(&forger.public_bytes()).expect("a valid public key")
}

/// A trust file's content for `chain`: the last key active, the rest revoked.
fn trust_of(chain: &[&Forger]) -> Trust {
    let keys = chain
        .iter()
        .enumerate()
        .map(|(index, forger)| TrustKey {
            kid: forger.kid().to_owned(),
            public: public_of(forger),
            status: if index + 1 == chain.len() {
                KeyStatus::Active
            } else {
                KeyStatus::Revoked
            },
        })
        .collect();
    Trust {
        seq: u64::try_from(chain.len()).expect("a short chain"),
        keys,
    }
}

fn pin_of(forger: &Forger, trust_seq: u64) -> Pin {
    Pin {
        kid: forger.kid().to_owned(),
        trust_seq,
    }
}

fn input_spec() -> InputSpec {
    let mut spec = InputSpec::new("srv", "epoch", "sess", "act-1");
    spec.iat = NOW;
    spec.exp = NOW + 60;
    spec
}

fn consent_spec() -> ConsentSpec {
    let mut spec = ConsentSpec::new("C01", "d1", "a");
    spec.server_id = "srv".into();
    spec.epoch = "epoch".into();
    spec.session_id = "sess".into();
    spec.iat = NOW;
    spec.exp = NOW + 60;
    spec
}

fn expect(payload_type: &'static str, mode: Mode) -> Expect<'static> {
    Expect {
        payload_type,
        server_id: Some("srv"),
        epoch: Some("epoch"),
        session_id: Some("sess"),
        now: NOW,
        mode,
    }
}

fn live_input() -> Expect<'static> {
    expect(TYPE_INPUT, Mode::Live)
}

/// One key, trusted and pinned.
struct Fixture {
    signer: Forger,
    trust: Trust,
    pin: Pin,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let signer = Forger::new(label);
        Self {
            trust: trust_of(&[&signer]),
            pin: pin_of(&signer, 1),
            signer,
        }
    }

    fn verify(&self, envelope: &[u8], expect: &Expect<'_>) -> Result<Verified, VerifyError> {
        verify(envelope, &self.trust, &self.pin, expect)
    }

    fn input(&self) -> Vec<u8> {
        self.signer.input(&input_spec())
    }

    fn consent(&self) -> Vec<u8> {
        self.signer.consent(&consent_spec())
    }
}

fn refused(result: Result<Verified, VerifyError>) -> VerifyError {
    result.expect_err("the envelope is refused")
}

// ---------------------------------------------------------------------------
// Verify: the happy path and the bytes it hands back
// ---------------------------------------------------------------------------

#[test]
fn a_signed_input_verifies_and_hands_back_the_bytes_it_checked() {
    let fx = Fixture::new("signer");
    // Pretty-printed, so a re-serialisation would not give the same bytes.
    let body = serde_json::to_vec_pretty(&input_spec().body(fx.signer.kid())).expect("body");
    let envelope = fx.signer.sign(TYPE_INPUT, &body);
    let verified = fx.verify(&envelope, &live_input()).expect("verifies");
    assert_eq!(verified.payload(), body.as_slice());
}

#[test]
fn a_signed_consent_verifies_on_the_consent_route() {
    let fx = Fixture::new("signer");
    let verified = fx
        .verify(&fx.consent(), &expect(TYPE_CONSENT, Mode::Live))
        .expect("verifies");
    let body: Value = serde_json::from_slice(verified.payload()).expect("json");
    assert_eq!(body["decision_id"], json!("d1"));
}

#[test]
fn an_absent_binding_is_not_checked() {
    let fx = Fixture::new("signer");
    let mut spec = input_spec();
    spec.server_id = "other".to_owned();
    spec.session_id = "elsewhere".to_owned();
    let envelope = fx.signer.input(&spec);
    let loose = Expect {
        server_id: None,
        session_id: None,
        ..live_input()
    };
    assert!(fx.verify(&envelope, &loose).is_ok());
    assert_eq!(
        refused(fx.verify(&envelope, &live_input())),
        VerifyError::BindingMismatch
    );
}

// ---------------------------------------------------------------------------
// binding_mismatch
// ---------------------------------------------------------------------------

#[test]
fn binding_mismatch_per_field() {
    let fx = Fixture::new("signer");
    let input_edits: [(&str, InputEdit); 3] = [
        ("server_id", |spec| spec.server_id = "other".into()),
        ("epoch", |spec| spec.epoch = "other".into()),
        ("session_id", |spec| spec.session_id = "other".into()),
    ];
    for (field, edit) in input_edits {
        let mut spec = input_spec();
        edit(&mut spec);
        assert_eq!(
            refused(fx.verify(&fx.signer.input(&spec), &live_input())),
            VerifyError::BindingMismatch,
            "input {field}"
        );
    }
    let consent_edits: [(&str, ConsentEdit); 3] = [
        ("server_id", |spec| spec.server_id = "other".into()),
        ("epoch", |spec| spec.epoch = "other".into()),
        ("session_id", |spec| spec.session_id = "other".into()),
    ];
    for (field, edit) in consent_edits {
        let mut spec = consent_spec();
        edit(&mut spec);
        assert_eq!(
            refused(fx.verify(&fx.signer.consent(&spec), &expect(TYPE_CONSENT, Mode::Live))),
            VerifyError::BindingMismatch,
            "consent {field}"
        );
    }
}

#[test]
fn a_body_kid_other_than_the_signing_key_is_a_binding_mismatch() {
    let fx = Fixture::new("signer");
    let other = Forger::new("other");
    let envelope = fx
        .signer
        .sign_json(TYPE_INPUT, &input_spec().body(other.kid()));
    assert_eq!(
        refused(fx.verify(&envelope, &live_input())),
        VerifyError::BindingMismatch
    );
}

// ---------------------------------------------------------------------------
// expired and the two modes
// ---------------------------------------------------------------------------

#[test]
fn expired_live_refused() {
    let fx = Fixture::new("signer");
    let envelope = fx.input();
    let at = |now: u64| Expect {
        now,
        ..live_input()
    };
    assert!(fx.verify(&envelope, &at(NOW + 60)).is_ok(), "now == exp");
    assert_eq!(
        refused(fx.verify(&envelope, &at(NOW + 61))),
        VerifyError::Expired
    );
}

#[test]
fn an_iat_more_than_sixty_seconds_ahead_is_refused_live() {
    let fx = Fixture::new("signer");
    let mut spec = input_spec();
    spec.iat = NOW + 60;
    spec.exp = NOW + 120;
    assert!(
        fx.verify(&fx.signer.input(&spec), &live_input()).is_ok(),
        "iat == now + 60"
    );
    spec.iat = NOW + 61;
    spec.exp = NOW + 121;
    assert_eq!(
        refused(fx.verify(&fx.signer.input(&spec), &live_input())),
        VerifyError::Expired
    );
}

#[test]
fn stored_differs_from_live_only_by_the_time_window() {
    let fx = Fixture::new("signer");
    let stored = |now: u64| Expect {
        now,
        mode: Mode::Stored,
        ..live_input()
    };
    let envelope = fx.input();
    assert!(fx.verify(&envelope, &stored(NOW + 10_000)).is_ok());
    let mut future = input_spec();
    future.iat = NOW + 5_000;
    future.exp = NOW + 5_060;
    assert!(fx.verify(&fx.signer.input(&future), &stored(NOW)).is_ok());

    let expired = Expect {
        now: NOW + 10_000,
        ..live_input()
    };
    assert_eq!(
        refused(fx.verify(&envelope, &expired)),
        VerifyError::Expired
    );

    // Every other check still binds in stored mode.
    let mut wrong = input_spec();
    wrong.session_id = "other".to_owned();
    assert_eq!(
        refused(fx.verify(&fx.signer.input(&wrong), &stored(NOW + 10_000))),
        VerifyError::BindingMismatch
    );
    let mut tampered = fx.signer.parts(
        TYPE_INPUT,
        &serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body"),
    );
    tampered.payload.push(b' ');
    assert_eq!(
        refused(fx.verify(&tampered.to_bytes(), &stored(NOW))),
        VerifyError::BadSignature
    );
}

// ---------------------------------------------------------------------------
// wrong_type
// ---------------------------------------------------------------------------

#[test]
fn relay_type_on_consent_route_refused() {
    let fx = Fixture::new("signer");
    assert_eq!(
        refused(fx.verify(&fx.input(), &expect(TYPE_CONSENT, Mode::Live))),
        VerifyError::WrongType
    );
}

#[test]
fn consent_type_on_the_relay_route_refused() {
    let fx = Fixture::new("signer");
    assert_eq!(
        refused(fx.verify(&fx.consent(), &live_input())),
        VerifyError::WrongType
    );
}

#[test]
fn a_hello_trust_or_unknown_type_signed_by_the_active_key_is_wrong_on_both_routes() {
    let fx = Fixture::new("signer");
    let hello = fx.signer.hello("00ff", "http://o", 1, NOW);
    let trust_record = fx.signer.trust_record(1, "genesis", &[]).to_bytes();
    let unknown = fx
        .signer
        .sign_json("application/x-unknown", &input_spec().body(fx.signer.kid()));
    for (label, envelope) in [
        (TYPE_HELLO, hello),
        (TYPE_TRUST, trust_record),
        ("unknown", unknown),
    ] {
        for route in [TYPE_INPUT, TYPE_CONSENT] {
            assert_eq!(
                refused(fx.verify(&envelope, &expect(route, Mode::Live))),
                VerifyError::WrongType,
                "{label} on {route}"
            );
        }
    }
}

#[test]
fn the_signed_type_is_the_one_in_the_wrapper() {
    let fx = Fixture::new("signer");
    let mut parts = fx.signer.parts(
        TYPE_INPUT,
        &serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body"),
    );
    parts.payload_type = TYPE_CONSENT.to_owned();
    let relabelled = parts.to_bytes();
    assert_eq!(
        refused(fx.verify(&relabelled, &expect(TYPE_CONSENT, Mode::Live))),
        VerifyError::BadSignature
    );
    assert_eq!(
        refused(fx.verify(&relabelled, &live_input())),
        VerifyError::WrongType
    );
}

// ---------------------------------------------------------------------------
// untrusted_key, revoked_key, bad_signature
// ---------------------------------------------------------------------------

#[test]
fn swapped_pub_under_pinned_kid_refused() {
    let pinned = Forger::new("pinned");
    let attacker = Forger::new("attacker");
    // The trust file names the pinned kid but holds the attacker's key.
    let trust = Trust {
        seq: 1,
        keys: vec![TrustKey {
            kid: pinned.kid().to_owned(),
            public: public_of(&attacker),
            status: KeyStatus::Active,
        }],
    };
    let pin = pin_of(&pinned, 1);
    let mut parts = attacker.parts(
        TYPE_INPUT,
        &serde_json::to_vec(&input_spec().body(pinned.kid())).expect("body"),
    );
    parts.keyid = pinned.kid().to_owned();
    let forged = parts.to_bytes();
    assert_eq!(
        refused(verify(&forged, &trust, &pin, &live_input())),
        VerifyError::UntrustedKey
    );

    // With the pinned key's own public key in place the same bytes fail on the signature.
    let honest = trust_of(&[&pinned]);
    assert_eq!(
        refused(verify(&forged, &honest, &pin, &live_input())),
        VerifyError::BadSignature
    );
}

#[test]
fn a_key_the_trust_file_does_not_hold_is_untrusted() {
    let fx = Fixture::new("signer");
    let stranger = Forger::new("stranger");
    assert_eq!(
        refused(fx.verify(&stranger.input(&input_spec()), &live_input())),
        VerifyError::UntrustedKey
    );
}

#[test]
fn a_pin_for_another_key_refuses_even_the_active_key() {
    let signer = Forger::new("signer");
    let accepted = Forger::new("accepted");
    let trust = trust_of(&[&signer]);
    let pin = pin_of(&accepted, 1);
    assert_eq!(
        refused(verify(
            &signer.input(&input_spec()),
            &trust,
            &pin,
            &live_input()
        )),
        VerifyError::UntrustedKey
    );
}

#[test]
fn a_revoked_key_is_refused_revoked_and_the_replacement_verifies() {
    let (old, new) = (Forger::new("old"), Forger::new("new"));
    let trust = trust_of(&[&old, &new]);
    let pin = pin_of(&new, 2);
    assert_eq!(
        refused(verify(
            &old.input(&input_spec()),
            &trust,
            &pin,
            &live_input()
        )),
        VerifyError::RevokedKey
    );
    assert!(verify(&new.input(&input_spec()), &trust, &pin, &live_input()).is_ok());
}

#[test]
fn a_changed_body_or_signature_is_a_bad_signature() {
    let fx = Fixture::new("signer");
    let body = serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body");

    let mut tampered = fx.signer.parts(TYPE_INPUT, &body);
    tampered.payload.push(b' ');
    assert_eq!(
        refused(fx.verify(&tampered.to_bytes(), &live_input())),
        VerifyError::BadSignature
    );

    let mut flipped = fx.signer.parts(TYPE_INPUT, &body);
    flipped.sig[0] ^= 1;
    assert_eq!(
        refused(fx.verify(&flipped.to_bytes(), &live_input())),
        VerifyError::BadSignature
    );

    let mut other = Forger::new("other").parts(TYPE_INPUT, &body);
    other.keyid = fx.signer.kid().to_owned();
    assert_eq!(
        refused(fx.verify(&other.to_bytes(), &live_input())),
        VerifyError::BadSignature
    );
}

#[test]
fn a_malleated_signature_is_refused() {
    let fx = Fixture::new("signer");
    let body = serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body");
    let mut parts = fx.signer.parts(TYPE_INPUT, &body);
    // S + L is the same point equation with a non-canonical scalar.
    let mut carry = 0_u16;
    for (byte, order) in parts.sig[32..].iter_mut().zip(GROUP_ORDER) {
        let sum = u16::from(*byte) + u16::from(order) + carry;
        *byte = u8::try_from(sum & 0xff).expect("a byte");
        carry = sum >> 8;
    }
    assert_eq!(carry, 0, "S + L stays below 2^256");
    assert_eq!(
        refused(fx.verify(&parts.to_bytes(), &live_input())),
        VerifyError::BadSignature
    );
}

#[test]
fn a_weak_key_signature_that_only_the_lax_check_accepts_is_refused() {
    // The identity point as a public key and as R, with S = 0, satisfies the
    // lax verification equation for every message.
    let mut identity = [0_u8; 32];
    identity[0] = 1;
    let kid: String = sha256_hex(&identity).chars().take(32).collect();
    let trust = Trust {
        seq: 1,
        keys: vec![TrustKey {
            kid: kid.clone(),
            public: VerifyingKey::from_bytes(&identity).expect("the identity encodes a point"),
            status: KeyStatus::Active,
        }],
    };
    let pin = Pin {
        kid: kid.clone(),
        trust_seq: 1,
    };
    let signer = Forger::new("any");
    let mut parts = signer.parts(
        TYPE_INPUT,
        &serde_json::to_vec(&input_spec().body(&kid)).expect("body"),
    );
    parts.keyid = kid;
    parts.sig = [identity.to_vec(), vec![0_u8; 32]].concat();
    let error = refused(verify(&parts.to_bytes(), &trust, &pin, &live_input()));
    assert!(
        matches!(error, VerifyError::BadSignature | VerifyError::UntrustedKey),
        "got {error:?}"
    );
}

// ---------------------------------------------------------------------------
// malformed and unsupported_version
// ---------------------------------------------------------------------------

fn wrapper_value(envelope: &[u8]) -> Value {
    serde_json::from_slice(envelope).expect("a wrapper")
}

fn malformed_wrappers(fx: &Fixture) -> Vec<(&'static str, Vec<u8>)> {
    let good = fx.input();
    let text = String::from_utf8(good.clone()).expect("utf8");
    let mut unknown_field = wrapper_value(&good);
    unknown_field["extra"] = json!(1);
    let mut two_signatures = wrapper_value(&good);
    let first = two_signatures["signatures"][0].clone();
    two_signatures["signatures"]
        .as_array_mut()
        .expect("signatures")
        .push(first);
    let mut no_signature = wrapper_value(&good);
    no_signature["signatures"] = json!([]);
    let mut bad_base64 = wrapper_value(&good);
    bad_base64["payload"] = json!("not base64!");
    let mut padded = wrapper_value(&good);
    padded["payload"] = json!(format!("{}=", padded["payload"].as_str().expect("payload")));
    let padding = vec![b' '; MAX_BYTES];
    let body = serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body");
    let oversize = fx.signer.parts(TYPE_INPUT, &[body, padding].concat());
    vec![
        ("not json", b"not json".to_vec()),
        ("empty", Vec::new()),
        ("an array", b"[]".to_vec()),
        (
            "duplicate payloadType",
            text.replacen('{', r#"{"payloadType":"x","#, 1).into_bytes(),
        ),
        (
            "duplicate signatures key",
            text.replacen('{', r#"{"signatures":[],"#, 1).into_bytes(),
        ),
        (
            "unknown wrapper field",
            unknown_field.to_string().into_bytes(),
        ),
        ("two signatures", two_signatures.to_string().into_bytes()),
        ("no signature", no_signature.to_string().into_bytes()),
        ("bad base64", bad_base64.to_string().into_bytes()),
        ("padded base64", padded.to_string().into_bytes()),
        ("over 16 KiB", oversize.to_bytes()),
    ]
}

#[test]
fn a_wrapper_that_does_not_parse_is_malformed() {
    let fx = Fixture::new("signer");
    for (label, bytes) in malformed_wrappers(&fx) {
        assert_eq!(
            envelope::parse(&bytes).expect_err(label),
            VerifyError::Malformed,
            "parse: {label}"
        );
        assert_eq!(
            refused(fx.verify(&bytes, &live_input())),
            VerifyError::Malformed,
            "verify: {label}"
        );
    }
}

#[test]
fn a_wrapper_parses_to_its_parts_without_checking_the_signature() {
    let fx = Fixture::new("signer");
    let body = serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body");
    let mut parts = fx.signer.parts(TYPE_INPUT, &body);
    parts.sig[0] ^= 1;
    let parsed = envelope::parse(&parts.to_bytes()).expect("parses");
    assert_eq!(parsed.payload_type, TYPE_INPUT);
    assert_eq!(parsed.payload, body);
    assert_eq!(parsed.keyid, fx.signer.kid());
    assert_eq!(parsed.sig, parts.sig);
}

#[test]
fn a_signature_of_the_wrong_length_is_refused() {
    let fx = Fixture::new("signer");
    let mut parts = fx.signer.parts(
        TYPE_INPUT,
        &serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body"),
    );
    parts.sig.pop();
    let error = refused(fx.verify(&parts.to_bytes(), &live_input()));
    assert!(
        matches!(error, VerifyError::Malformed | VerifyError::BadSignature),
        "got {error:?}"
    );
}

fn signed_body(fx: &Fixture, body: &[u8]) -> Vec<u8> {
    fx.signer.sign(TYPE_INPUT, body)
}

#[test]
fn a_signed_body_that_does_not_parse_is_malformed() {
    let fx = Fixture::new("signer");
    let good = input_spec().body(fx.signer.kid());
    let text = good.to_string();
    let mut unknown = good.clone();
    unknown["extra"] = json!(true);
    let mut wrong_type = good.clone();
    wrong_type["exp"] = json!("soon");
    let mut missing = good.clone();
    missing.as_object_mut().expect("object").remove("nonce");
    let mut null_session = good;
    null_session["session_id"] = Value::Null;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("not json", b"not json".to_vec()),
        ("an array", b"[]".to_vec()),
        (
            "duplicate key",
            text.replacen('{', r#"{"v":1,"#, 1).into_bytes(),
        ),
        ("unknown field", unknown.to_string().into_bytes()),
        ("wrong type", wrong_type.to_string().into_bytes()),
        ("missing field", missing.to_string().into_bytes()),
        ("null session", null_session.to_string().into_bytes()),
    ];
    for (label, body) in cases {
        assert_eq!(
            refused(fx.verify(&signed_body(&fx, &body), &live_input())),
            VerifyError::Malformed,
            "{label}"
        );
    }
}

#[test]
fn a_consent_body_with_an_unknown_field_is_malformed() {
    let fx = Fixture::new("signer");
    let mut body = consent_spec().body(fx.signer.kid());
    body["extra"] = json!(1);
    let envelope = fx.signer.sign_json(TYPE_CONSENT, &body);
    assert_eq!(
        refused(fx.verify(&envelope, &expect(TYPE_CONSENT, Mode::Live))),
        VerifyError::Malformed
    );
}

#[test]
fn an_unsupported_body_version_is_refused_for_both_bodies() {
    let fx = Fixture::new("signer");
    let mut input = input_spec().body(fx.signer.kid());
    input["v"] = json!(2);
    assert_eq!(
        refused(fx.verify(&fx.signer.sign_json(TYPE_INPUT, &input), &live_input())),
        VerifyError::UnsupportedVersion
    );
    let mut consent = consent_spec().body(fx.signer.kid());
    consent["v"] = json!(0);
    assert_eq!(
        refused(fx.verify(
            &fx.signer.sign_json(TYPE_CONSENT, &consent),
            &expect(TYPE_CONSENT, Mode::Live)
        )),
        VerifyError::UnsupportedVersion
    );
}

#[test]
fn every_slug_has_a_forged_fixture_that_prints_it() {
    let fx = Fixture::new("signer");
    let (old, new) = (Forger::new("old"), Forger::new("new"));
    let rotated = trust_of(&[&old, &new]);
    let rotated_pin = pin_of(&new, 2);
    let mut v2 = input_spec().body(fx.signer.kid());
    v2["v"] = json!(2);
    let mut other_session = input_spec();
    other_session.session_id = "other".to_owned();
    let mut tampered = fx.signer.parts(
        TYPE_INPUT,
        &serde_json::to_vec(&input_spec().body(fx.signer.kid())).expect("body"),
    );
    tampered.payload.push(b' ');
    let expired = Expect {
        now: NOW + 61,
        ..live_input()
    };
    let slugs = [
        refused(fx.verify(b"nope", &live_input())),
        refused(fx.verify(&fx.consent(), &live_input())),
        refused(fx.verify(&Forger::new("stranger").input(&input_spec()), &live_input())),
        refused(verify(
            &old.input(&input_spec()),
            &rotated,
            &rotated_pin,
            &live_input(),
        )),
        refused(fx.verify(&tampered.to_bytes(), &live_input())),
        refused(fx.verify(&fx.signer.input(&other_session), &live_input())),
        refused(fx.verify(&fx.input(), &expired)),
        refused(fx.verify(&fx.signer.sign_json(TYPE_INPUT, &v2), &live_input())),
    ]
    .map(VerifyError::slug);
    assert_eq!(
        slugs,
        [
            "malformed",
            "wrong_type",
            "untrusted_key",
            "revoked_key",
            "bad_signature",
            "binding_mismatch",
            "expired",
            "unsupported_version",
        ]
    );
    assert_eq!(VerifyError::TrustMissing.slug(), "trust_missing");
}

// ---------------------------------------------------------------------------
// Files: trust.json and gate-pin.json
// ---------------------------------------------------------------------------

fn put(path: &Path, value: &Value) {
    fs::write(path, value.to_string()).expect("write a file");
}

fn put_at(path: &Path, bytes: &[u8], mtime: SystemTime) {
    fs::write(path, bytes).expect("write a file");
    File::options()
        .write(true)
        .open(path)
        .expect("open for the mtime")
        .set_modified(mtime)
        .expect("set the mtime");
}

fn mtime_of(path: &Path) -> SystemTime {
    fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("mtime")
}

/// Writes the trust file for `chain` and a pin for its last key.
fn install(env: &GateEnv, chain: &[&Forger]) {
    put(&env.trust_path(), &Forger::trust_file(chain));
    let last = chain.last().expect("a key");
    put(
        &env.pin_path(),
        &last.pin_file(u64::try_from(chain.len()).expect("short"), "first_run"),
    );
}

fn load_error(trust: &Value) -> Option<VerifyError> {
    let env = GateEnv::new().expect("env");
    put(&env.trust_path(), trust);
    trust::load_trust(&env.trust_path()).err()
}

#[test]
fn a_genesis_trust_file_loads_with_one_active_key() {
    let env = GateEnv::new().expect("env");
    let signer = Forger::new("genesis");
    install(&env, &[&signer]);
    let trust = trust::load_trust(&env.trust_path()).expect("loads");
    assert_eq!(trust.seq, 1);
    assert_eq!(trust.keys.len(), 1);
    assert_eq!(trust.keys[0].kid, signer.kid());
    assert_eq!(trust.keys[0].status, KeyStatus::Active);
    assert_eq!(trust.keys[0].public, public_of(&signer));
}

#[test]
fn a_reset_chain_loads_with_the_old_key_revoked() {
    let env = GateEnv::new().expect("env");
    let (old, new) = (Forger::new("old"), Forger::new("new"));
    install(&env, &[&old, &new]);
    let trust = trust::load_trust(&env.trust_path()).expect("loads");
    assert_eq!(trust.seq, 2);
    let status: Vec<_> = trust
        .keys
        .iter()
        .map(|key| (key.kid.as_str(), key.status))
        .collect();
    assert_eq!(
        status,
        [
            (old.kid(), KeyStatus::Revoked),
            (new.kid(), KeyStatus::Active)
        ]
    );
}

#[test]
fn a_kid_that_is_not_the_hash_of_its_pub_is_refused_at_load() {
    let mut file = Forger::trust_file(&[&Forger::new("a")]);
    file["keys"][0]["kid"] = json!("0".repeat(32));
    assert_eq!(load_error(&file), Some(VerifyError::UntrustedKey));
}

#[test]
fn zero_or_two_active_keys_are_refused_at_load() {
    let (old, new) = (Forger::new("old"), Forger::new("new"));
    let mut none = Forger::trust_file(&[&old, &new]);
    none["keys"][1]["status"] = json!("revoked");
    assert_eq!(load_error(&none), Some(VerifyError::UntrustedKey));
    let mut two = Forger::trust_file(&[&old, &new]);
    two["keys"][0]["status"] = json!("active");
    assert_eq!(load_error(&two), Some(VerifyError::UntrustedKey));
    let mut empty = Forger::trust_file(&[&old]);
    empty["keys"] = json!([]);
    assert_eq!(load_error(&empty), Some(VerifyError::UntrustedKey));
}

#[test]
fn a_weak_or_malformed_public_key_is_refused_at_load() {
    let mut identity = [0_u8; 32];
    identity[0] = 1;
    let mut weak = Forger::trust_file(&[&Forger::new("a")]);
    weak["keys"][0]["pub"] = json!(b64(&identity));
    weak["keys"][0]["kid"] = json!(sha256_hex(&identity).chars().take(32).collect::<String>());
    assert_eq!(load_error(&weak), Some(VerifyError::UntrustedKey));

    let mut short = Forger::trust_file(&[&Forger::new("a")]);
    short["keys"][0]["pub"] = json!(b64(&[7_u8; 16]));
    assert_eq!(load_error(&short), Some(VerifyError::UntrustedKey));
}

#[test]
fn a_seq_that_is_not_contiguous_is_refused_at_load() {
    let (old, new) = (Forger::new("old"), Forger::new("new"));
    let mut skipped = Forger::trust_file(&[&old, &new]);
    skipped["records"][1] = new.trust_record(3, "reset", &[old.kid()]).to_value();
    skipped["seq"] = json!(3);
    assert_eq!(load_error(&skipped), Some(VerifyError::UntrustedKey));

    let mut ahead = Forger::trust_file(&[&old, &new]);
    ahead["seq"] = json!(3);
    assert_eq!(load_error(&ahead), Some(VerifyError::UntrustedKey));

    let mut behind = Forger::trust_file(&[&old, &new]);
    behind["seq"] = json!(1);
    assert_eq!(load_error(&behind), Some(VerifyError::UntrustedKey));
}

#[test]
fn a_trust_file_that_does_not_read_is_never_accepted() {
    let good = Forger::trust_file(&[&Forger::new("a")]);
    assert_eq!(load_error(&good), None, "the untouched file loads");
    let mut unknown = good.clone();
    unknown["extra"] = json!(1);
    let mut version = good.clone();
    version["schema_version"] = json!(2);
    for (label, file) in [("unknown field", unknown), ("schema version", version)] {
        assert!(load_error(&file).is_some(), "{label}");
    }
    let env = GateEnv::new().expect("env");
    let text = good.to_string();
    for (label, bytes) in [
        ("not json", "not json".to_owned()),
        ("duplicate key", text.replacen('{', r#"{"seq":1,"#, 1)),
    ] {
        fs::write(env.trust_path(), bytes).expect("write");
        assert!(trust::load_trust(&env.trust_path()).is_err(), "{label}");
    }
}

#[test]
fn an_absent_trust_file_is_trust_missing() {
    let env = GateEnv::new().expect("env");
    assert_eq!(
        trust::load_trust(&env.trust_path()).err(),
        Some(VerifyError::TrustMissing)
    );
}

#[test]
fn a_pin_loads_and_an_unreadable_one_does_not() {
    let env = GateEnv::new().expect("env");
    let signer = Forger::new("pinned");
    put(&env.pin_path(), &signer.pin_file(3, "human"));
    let pin = trust::load_pin(&env.pin_path()).expect("loads");
    assert_eq!(pin, pin_of(&signer, 3));

    let mut unknown = signer.pin_file(3, "human");
    unknown["extra"] = json!(1);
    let mut version = signer.pin_file(3, "human");
    version["schema_version"] = json!(2);
    for (label, file) in [("unknown field", unknown), ("schema version", version)] {
        put(&env.pin_path(), &file);
        assert!(trust::load_pin(&env.pin_path()).is_err(), "{label}");
    }
    fs::write(env.pin_path(), "not json").expect("write");
    assert!(trust::load_pin(&env.pin_path()).is_err());
}

// ---------------------------------------------------------------------------
// The four pin cases
// ---------------------------------------------------------------------------

#[test]
fn pin_missing_trust_present_refused_trust_missing() {
    let env = GateEnv::new().expect("env");
    install(&env, &[&Forger::new("a")]);
    fs::remove_file(env.pin_path()).expect("remove the pin");
    assert!(trust::load_trust(&env.trust_path()).is_ok());
    assert_eq!(
        trust::load_pin(&env.pin_path()).err(),
        Some(VerifyError::TrustMissing)
    );
    assert_eq!(
        Watch::start(&env.trust_path(), &env.pin_path(), Instant::now()).err(),
        Some(VerifyError::TrustMissing)
    );
}

#[test]
fn pin_present_trust_missing_refused_trust_missing() {
    let env = GateEnv::new().expect("env");
    install(&env, &[&Forger::new("a")]);
    fs::remove_file(env.trust_path()).expect("remove the trust file");
    assert!(trust::load_pin(&env.pin_path()).is_ok());
    assert_eq!(
        trust::load_trust(&env.trust_path()).err(),
        Some(VerifyError::TrustMissing)
    );
    assert_eq!(
        Watch::start(&env.trust_path(), &env.pin_path(), Instant::now()).err(),
        Some(VerifyError::TrustMissing)
    );
}

#[test]
fn both_missing_fails_closed() {
    let env = GateEnv::new().expect("env");
    assert_eq!(
        trust::load_trust(&env.trust_path()).err(),
        Some(VerifyError::TrustMissing)
    );
    assert_eq!(
        trust::load_pin(&env.pin_path()).err(),
        Some(VerifyError::TrustMissing)
    );
    assert_eq!(
        Watch::start(&env.trust_path(), &env.pin_path(), Instant::now()).err(),
        Some(VerifyError::TrustMissing)
    );
}

#[test]
fn a_pin_for_another_kid_than_the_active_key_is_untrusted() {
    let env = GateEnv::new().expect("env");
    let (active, accepted) = (Forger::new("active"), Forger::new("accepted"));
    put(&env.trust_path(), &Forger::trust_file(&[&active]));
    put(&env.pin_path(), &accepted.pin_file(1, "human"));
    assert_eq!(
        Watch::start(&env.trust_path(), &env.pin_path(), Instant::now()).err(),
        Some(VerifyError::UntrustedKey)
    );
}

// ---------------------------------------------------------------------------
// The watcher and the latch
// ---------------------------------------------------------------------------

fn after(start: Instant, millis: u64) -> Instant {
    start + Duration::from_millis(millis)
}

/// A watcher over a genesis key installed in a fresh environment.
fn watched() -> (GateEnv, Forger, Watch, Instant) {
    let env = GateEnv::new().expect("env");
    let signer = Forger::new("first");
    install(&env, &[&signer]);
    let start = Instant::now();
    let watch = Watch::start(&env.trust_path(), &env.pin_path(), start).expect("starts");
    (env, signer, watch, start)
}

#[test]
fn the_watcher_pins_the_kid_and_the_seq_it_started_with() {
    let (_env, signer, watch, _start) = watched();
    assert_eq!(watch.pinned(), (signer.kid(), 1));
    assert!(!watch.latched());
}

#[test]
fn the_watcher_hands_out_the_trust_and_pin_that_verify_envelopes() {
    let (_env, signer, mut watch, start) = watched();
    let (trust, pin) = watch.check(after(start, 10)).expect("holds");
    let verified = verify(&signer.input(&input_spec()), trust, pin, &live_input());
    assert!(verified.is_ok());
}

#[test]
fn a_key_reset_latches_the_session_and_stays_latched() {
    let (env, first, mut watch, start) = watched();
    let second = Forger::new("second");
    let original = mtime_of(&env.trust_path());
    install(&env, &[&first, &second]);
    put_at(
        &env.trust_path(),
        Forger::trust_file(&[&first, &second])
            .to_string()
            .as_bytes(),
        original + Duration::from_secs(5),
    );

    assert_eq!(
        watch.check(after(start, 1_000)).err(),
        Some(VerifyError::UntrustedKey)
    );
    assert!(watch.latched());
    assert_eq!(
        watch.check(after(start, 1_001)).err(),
        Some(VerifyError::UntrustedKey)
    );

    // Putting the first key back does not unlatch it: only a restart does.
    put_at(
        &env.trust_path(),
        Forger::trust_file(&[&first]).to_string().as_bytes(),
        original + Duration::from_secs(9),
    );
    put(&env.pin_path(), &first.pin_file(1, "human"));
    assert_eq!(
        watch.check(after(start, 60_000)).err(),
        Some(VerifyError::UntrustedKey)
    );
    assert!(watch.latched());
}

#[test]
fn a_new_pin_for_another_kid_latches_even_with_the_trust_file_unchanged() {
    let (env, _first, mut watch, start) = watched();
    let other = Forger::new("other");
    let original = mtime_of(&env.pin_path());
    put_at(
        &env.pin_path(),
        other.pin_file(1, "human").to_string().as_bytes(),
        original + Duration::from_secs(5),
    );
    assert_eq!(
        watch.check(after(start, 1_000)).err(),
        Some(VerifyError::UntrustedKey)
    );
    assert!(watch.latched());
}

#[test]
fn a_changed_seq_under_the_same_kid_latches() {
    let (env, signer, mut watch, start) = watched();
    let original = mtime_of(&env.trust_path());
    let mut file = Forger::trust_file(&[&signer]);
    file["seq"] = json!(2);
    file["records"]
        .as_array_mut()
        .expect("records")
        .push(signer.trust_record(2, "reset", &[]).to_value());
    put_at(
        &env.trust_path(),
        file.to_string().as_bytes(),
        original + Duration::from_secs(5),
    );
    assert_eq!(
        watch.check(after(start, 1_000)).err(),
        Some(VerifyError::UntrustedKey)
    );
    assert!(watch.latched());
}

#[test]
fn the_files_are_read_again_at_most_once_a_second() {
    let (env, first, mut watch, start) = watched();
    let second = Forger::new("second");
    let original = mtime_of(&env.trust_path());
    put_at(
        &env.trust_path(),
        Forger::trust_file(&[&first, &second])
            .to_string()
            .as_bytes(),
        original + Duration::from_secs(5),
    );
    assert!(watch.check(after(start, 999)).is_ok(), "inside the second");
    assert!(!watch.latched());
    assert_eq!(
        watch.check(after(start, 1_000)).err(),
        Some(VerifyError::UntrustedKey)
    );
}

#[test]
fn a_touch_that_changes_nothing_does_not_latch() {
    let (env, _signer, mut watch, start) = watched();
    let bytes = fs::read(env.trust_path()).expect("read");
    let original = mtime_of(&env.trust_path());
    put_at(&env.trust_path(), &bytes, original + Duration::from_secs(5));
    assert!(watch.check(after(start, 2_000)).is_ok());
    assert!(!watch.latched());
}

#[test]
fn a_file_with_the_same_size_and_mtime_is_not_read_again() {
    let (env, first, mut watch, start) = watched();
    let original = mtime_of(&env.trust_path());
    let swapped = Forger::trust_file(&[&Forger::new("second")]).to_string();
    assert_eq!(
        u64::try_from(swapped.len()).expect("small"),
        fs::metadata(env.trust_path()).expect("metadata").len(),
        "the replacement has the same size"
    );
    put_at(&env.trust_path(), swapped.as_bytes(), original);
    assert!(watch.check(after(start, 10_000)).is_ok());
    assert!(!watch.latched());
    assert_eq!(watch.pinned().0, first.kid());
}

#[test]
fn a_trust_file_that_vanishes_after_start_is_refused_trust_missing() {
    let (env, _signer, mut watch, start) = watched();
    fs::remove_file(env.trust_path()).expect("remove");
    assert_eq!(
        watch.check(after(start, 1_000)).err(),
        Some(VerifyError::TrustMissing)
    );
}
