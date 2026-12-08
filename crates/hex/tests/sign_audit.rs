//! The daemon's key, trust file, pin and signing, and the audit log it
//! appends to, checked against the test kit's independent verifier: every
//! envelope is verified with a PAE the kit builds, every file is read back
//! through the `hex` wire types, and every chain is recomputed from the bytes.
//! The round trip through the library's own `verify` and `check_links` is the
//! pipeline test's, not this file's.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signature, VerifyingKey};
use hex::gate::proto::{
    self, AuditHead, EnvelopeWire, KeyState, PinFile, PinSource, TrustFile, TrustKeyStatus,
    TrustRecordBody, TrustRecordKind,
};
use hex::gate_daemon::audit::{Log, Options};
use hex::gate_daemon::sign::{self, Keyring, NoSigner};
use hex::gate_daemon::state::{AuditLog, Signer};
use hex::paths::Dirs;
use hex_testkit::gate::{
    AuditChain, ConsentSpec, Forger, GateEnv, TYPE_CONSENT, TYPE_HELLO, TYPE_INPUT, TYPE_TRUST,
    pae, sha256_hex,
};
use serde_json::{Value, json};

const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const SIGNABLE: [&str; 4] = [TYPE_INPUT, TYPE_CONSENT, TYPE_HELLO, TYPE_TRUST];

#[cfg(test)]
fn env() -> GateEnv {
    GateEnv::new().expect("env")
}

#[cfg(test)]
fn dirs(env: &GateEnv) -> Dirs {
    Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
}

#[cfg(test)]
fn decode(text: &str) -> Vec<u8> {
    BASE64_URL_SAFE_NO_PAD.decode(text).expect("base64url")
}

#[cfg(test)]
fn start(env: &GateEnv) -> Keyring {
    Keyring::open(&dirs(env)).expect("open")
}

#[cfg(test)]
fn read_trust(env: &GateEnv) -> TrustFile {
    proto::from_slice(&fs::read(env.trust_path()).expect("trust file")).expect("trust json")
}

#[cfg(test)]
fn read_pin(env: &GateEnv) -> PinFile {
    proto::from_slice(&fs::read(env.pin_path()).expect("pin file")).expect("pin json")
}

#[cfg(test)]
fn key_file(env: &GateEnv, kid: &str) -> PathBuf {
    env.state_dir().join("key").join(format!("{kid}.json"))
}

#[cfg(test)]
fn public_of(env: &GateEnv, kid: &str) -> VerifyingKey {
    let trust = read_trust(env);
    let entry = trust
        .keys
        .iter()
        .find(|key| key.kid == kid)
        .expect("kid in trust file");
    let bytes: [u8; 32] = decode(&entry.public).try_into().expect("32 bytes");
    VerifyingKey::from_bytes(&bytes).expect("public key")
}

#[cfg(test)]
fn active_kid(env: &GateEnv) -> String {
    read_trust(env)
        .keys
        .iter()
        .find(|key| key.status == TrustKeyStatus::Active)
        .expect("one active key")
        .kid
        .clone()
}

/// Verifies `envelope` the way the kit's verifier does: one signature over a
/// PAE the kit builds, under `public`.
#[cfg(test)]
fn verifies(envelope: &[u8], public: &VerifyingKey) -> bool {
    let wire: EnvelopeWire = proto::from_slice(envelope).expect("envelope wire");
    let [signature] = wire.signatures.as_slice() else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(&decode(&signature.sig)) else {
        return false;
    };
    let signed = pae(&wire.payload_type, &decode(&wire.payload));
    public.verify_strict(&signed, &signature).is_ok()
}

#[cfg(test)]
fn envelope_of(record: &EnvelopeWire) -> Vec<u8> {
    serde_json::to_vec(record).expect("envelope bytes")
}

#[cfg(unix)]
#[cfg(test)]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

/// The audit files in chain order: `audit.jsonl`, then `audit-<n>.jsonl`.
#[cfg(test)]
fn log_files(env: &GateEnv) -> Vec<PathBuf> {
    let mut numbered = Vec::new();
    let mut first = None;
    for entry in fs::read_dir(env.state_dir()).expect("state dir") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        if name == "audit.jsonl" {
            first = Some(path);
        } else if let Some(n) = name
            .strip_prefix("audit-")
            .and_then(|rest| rest.strip_suffix(".jsonl"))
            .and_then(|digits| digits.parse::<u64>().ok())
        {
            numbered.push((n, path));
        }
    }
    numbered.sort();
    first
        .into_iter()
        .chain(numbered.into_iter().map(|(_, path)| path))
        .collect()
}

/// Every line of every audit file, without its newline.
#[cfg(test)]
fn read_lines(env: &GateEnv) -> Vec<Vec<u8>> {
    log_files(env)
        .iter()
        .flat_map(|path| {
            let bytes = fs::read(path).expect("audit file");
            assert!(
                bytes.is_empty() || bytes.ends_with(b"\n"),
                "{}",
                path.display()
            );
            bytes
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(<[u8]>::to_vec)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
fn parse(line: &[u8]) -> Value {
    serde_json::from_slice(line).expect("audit line json")
}

/// Recomputes the chain from the bytes: `seq` from 1, `prev` the hash of the
/// line before.
#[cfg(test)]
fn assert_chain(lines: &[Vec<u8>]) {
    let mut prev = ZEROS.to_owned();
    for (index, line) in lines.iter().enumerate() {
        let value = parse(line);
        assert_eq!(value["v"], json!(1));
        assert_eq!(value["seq"], json!(index + 1), "seq of line {}", index + 1);
        assert_eq!(value["prev"], json!(prev), "prev of line {}", index + 1);
        prev = sha256_hex(line);
    }
}

#[cfg(test)]
fn open_log(env: &GateEnv, signer: Arc<dyn Signer>, options: Options) -> Log {
    Log::open(&env.state_dir(), signer, options).expect("open log")
}

#[cfg(test)]
fn plain_log(env: &GateEnv) -> Log {
    open_log(env, Arc::new(NoSigner), Options::default())
}

#[cfg(test)]
fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock");
    u64::try_from(since.as_millis()).expect("ms")
}

// ---------------------------------------------------------------------------
// Key, trust and pin
// ---------------------------------------------------------------------------

#[test]
fn genesis_writes_key_trust_and_pin() {
    let env = env();
    let ring = start(&env);
    assert_eq!(ring.key_state(), KeyState::Ok);
    let kid = ring.kid().expect("active kid");

    let key: Value = serde_json::from_slice(&fs::read(key_file(&env, &kid)).expect("key file"))
        .expect("key json");
    assert_eq!(key["v"], json!(1));
    assert_eq!(key["kid"], json!(kid));
    assert_eq!(key["alg"], json!("ed25519"));
    assert_eq!(decode(key["seed"].as_str().expect("seed")).len(), 32);

    let trust = read_trust(&env);
    assert_eq!((trust.schema_version, trust.seq), (1, 1));
    let [entry] = trust.keys.as_slice() else {
        panic!("one key, got {}", trust.keys.len());
    };
    assert_eq!(entry.kid, kid);
    assert_eq!(entry.status, TrustKeyStatus::Active);
    assert_eq!(entry.revoked_at, None);
    let [record] = trust.records.as_slice() else {
        panic!("one record, got {}", trust.records.len());
    };
    assert_eq!(record.payload_type, TYPE_TRUST);
    assert!(verifies(&envelope_of(record), &public_of(&env, &kid)));
    let body: TrustRecordBody = proto::from_slice(&decode(&record.payload)).expect("record body");
    assert_eq!(
        (body.v, body.seq, body.kind),
        (1, 1, TrustRecordKind::Genesis)
    );
    assert_eq!(
        (body.new.kid.as_str(), body.new.public.as_str()),
        (kid.as_str(), entry.public.as_str())
    );
    assert_eq!(body.revoke, Vec::<String>::new());

    let pin = read_pin(&env);
    assert_eq!((pin.schema_version, pin.trust_seq), (1, 1));
    assert_eq!(pin.kid, kid);
    assert_eq!(pin.accepted_by, PinSource::FirstRun);
}

#[cfg(unix)]
#[test]
fn genesis_files_are_private() {
    let env = env();
    let kid = start(&env).kid().expect("kid");
    for path in [key_file(&env, &kid), env.trust_path(), env.pin_path()] {
        assert_eq!(mode(&path), 0o600, "{}", path.display());
    }
    assert_eq!(mode(&env.state_dir().join("key")), 0o700);
}

#[test]
fn the_kid_is_the_hash_prefix_of_the_public_key() {
    let env = env();
    let kid = start(&env).kid().expect("kid");
    assert_eq!(kid.len(), 32);
    assert!(
        kid.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    let entry = read_trust(&env).keys.remove(0);
    let digest = sha256_hex(&decode(&entry.public));
    assert_eq!(Some(kid.as_str()), digest.get(..32));
}

#[test]
fn a_second_start_loads_the_same_key_and_rewrites_nothing() {
    let env = env();
    let kid = start(&env).kid().expect("kid");
    let before = (
        fs::read(env.trust_path()).expect("trust"),
        fs::read(env.pin_path()).expect("pin"),
        fs::read(key_file(&env, &kid)).expect("key"),
    );
    let again = start(&env);
    assert_eq!(again.kid(), Some(kid.clone()));
    assert_eq!(fs::read(env.trust_path()).expect("trust"), before.0);
    assert_eq!(fs::read(env.pin_path()).expect("pin"), before.1);
    assert_eq!(fs::read(key_file(&env, &kid)).expect("key"), before.2);
}

#[test]
fn a_missing_key_file_starts_with_key_missing_and_signs_nothing() {
    let env = env();
    let kid = start(&env).kid().expect("kid");
    fs::remove_file(key_file(&env, &kid)).expect("remove key");
    let trust = fs::read(env.trust_path()).expect("trust");
    let pin = fs::read(env.pin_path()).expect("pin");

    let ring = start(&env);
    assert_eq!(ring.key_state(), KeyState::Missing);
    assert_eq!(ring.kid(), None);
    for payload_type in SIGNABLE {
        assert!(ring.sign(payload_type, b"{}").is_err(), "{payload_type}");
    }
    assert_eq!(fs::read(env.trust_path()).expect("trust"), trust);
    assert_eq!(fs::read(env.pin_path()).expect("pin"), pin);
    assert!(!key_file(&env, &kid).exists(), "no key is regenerated");
}

#[test]
fn pin_without_trust_never_adopts_genesis() {
    let env = env();
    let planted = Forger::new("pinned-before");
    let pin = planted.pin_file(1, "first_run").to_string();
    fs::write(env.pin_path(), &pin).expect("plant pin");

    let ring = start(&env);
    assert_eq!(ring.key_state(), KeyState::Missing);
    assert_eq!(ring.kid(), None);
    assert!(ring.sign(TYPE_HELLO, b"{}").is_err());
    assert!(!env.trust_path().exists(), "no genesis trust file");
    assert!(!env.state_dir().join("key").exists(), "no key generated");
    assert_eq!(fs::read_to_string(env.pin_path()).expect("pin"), pin);
}

#[test]
fn reset_writes_a_signed_record_revokes_the_old_key_and_deletes_its_seed() {
    let env = env();
    let old = start(&env).kid().expect("old kid");
    let old_public = public_of(&env, &old);

    let ring = sign::reset(&dirs(&env), &old).expect("reset");
    let new = ring.kid().expect("new kid");
    assert_ne!(new, old);
    assert_eq!(ring.key_state(), KeyState::Ok);
    assert!(!key_file(&env, &old).exists(), "the old seed is deleted");
    assert!(key_file(&env, &new).exists());

    let trust = read_trust(&env);
    assert_eq!(trust.seq, 2);
    assert_eq!(trust.keys.len(), 2);
    let revoked = trust
        .keys
        .iter()
        .find(|key| key.kid == old)
        .expect("old key");
    assert_eq!(revoked.status, TrustKeyStatus::Revoked);
    assert!(revoked.revoked_at.is_some());
    assert_eq!(active_kid(&env), new);
    let [genesis, reset] = trust.records.as_slice() else {
        panic!("two records, got {}", trust.records.len());
    };
    assert_eq!(genesis.payload_type, TYPE_TRUST);
    assert!(verifies(&envelope_of(genesis), &old_public));
    assert!(
        verifies(&envelope_of(reset), &public_of(&env, &new)),
        "signed by the new key"
    );
    let body: TrustRecordBody = proto::from_slice(&decode(&reset.payload)).expect("reset body");
    assert_eq!((body.seq, body.kind), (2, TrustRecordKind::Reset));
    assert_eq!(body.new.kid, new);
    assert_eq!(body.revoke, vec![old.clone()]);

    let pin = read_pin(&env);
    assert_eq!(
        (pin.kid.as_str(), pin.trust_seq, pin.accepted_by),
        (new.as_str(), 2, PinSource::KeyReset)
    );

    let envelope = ring.sign(TYPE_HELLO, b"{}").expect("sign");
    assert!(verifies(&envelope, &public_of(&env, &new)));
    assert!(
        !verifies(&envelope, &old_public),
        "the old key no longer signs"
    );
}

#[test]
fn reset_refuses_a_confirmation_that_is_not_the_active_kid() {
    let env = env();
    let old = start(&env).kid().expect("kid");
    let (trust, pin) = (
        fs::read(env.trust_path()).expect("trust"),
        fs::read(env.pin_path()).expect("pin"),
    );
    for wrong in [Forger::new("other").kid(), "", "0"] {
        assert!(sign::reset(&dirs(&env), wrong).is_err(), "{wrong:?}");
    }
    assert_eq!(fs::read(env.trust_path()).expect("trust"), trust);
    assert_eq!(fs::read(env.pin_path()).expect("pin"), pin);
    assert!(key_file(&env, &old).exists());
    assert_eq!(start(&env).kid(), Some(old));
}

#[test]
fn reset_recovers_a_lost_key_file() {
    let env = env();
    let old = start(&env).kid().expect("kid");
    fs::remove_file(key_file(&env, &old)).expect("remove key");

    let ring = sign::reset(&dirs(&env), &old).expect("reset");
    assert_eq!(ring.key_state(), KeyState::Ok);
    let new = ring.kid().expect("new kid");
    assert_ne!(new, old);
    assert_eq!(active_kid(&env), new);
    assert_eq!(read_pin(&env).kid, new);
}

#[test]
fn accept_pins_the_active_kid_as_the_human_and_nothing_else() {
    let env = env();
    let kid = start(&env).kid().expect("kid");
    fs::write(
        env.pin_path(),
        Forger::new("stale").pin_file(1, "human").to_string(),
    )
    .expect("plant another pin");

    sign::accept(&dirs(&env), &kid).expect("accept");
    let pin = read_pin(&env);
    assert_eq!(
        (pin.kid.as_str(), pin.trust_seq, pin.accepted_by),
        (kid.as_str(), 1, PinSource::Human)
    );

    let before = fs::read(env.pin_path()).expect("pin");
    assert!(sign::accept(&dirs(&env), Forger::new("stale").kid()).is_err());
    assert_eq!(fs::read(env.pin_path()).expect("pin"), before);
}

// ---------------------------------------------------------------------------
// Signing
// ---------------------------------------------------------------------------

#[test]
fn the_four_envelope_types_are_signed_and_verify_under_the_active_key() {
    let env = env();
    let ring = start(&env);
    let kid = ring.kid().expect("kid");
    let public = public_of(&env, &kid);
    for payload_type in SIGNABLE {
        let body = json!({"v": 1, "kid": kid}).to_string();
        let envelope = ring
            .sign(payload_type, body.as_bytes())
            .expect(payload_type);
        assert!(envelope.len() <= 16 * 1024);
        assert!(verifies(&envelope, &public), "{payload_type}");
        let wire: EnvelopeWire = proto::from_slice(&envelope).expect("wire");
        assert_eq!(wire.payload_type, payload_type);
        assert_eq!(decode(&wire.payload), body.as_bytes());
        let [signature] = wire.signatures.as_slice() else {
            panic!("exactly one signature");
        };
        assert_eq!(signature.keyid, kid);
        assert_eq!(decode(&signature.sig).len(), 64);
    }
}

#[test]
fn no_other_type_is_signed() {
    let env = env();
    let ring = start(&env);
    for payload_type in [
        "",
        "application/json",
        "application/vnd.hex.gate.input.v2+json",
        "application/vnd.hex.gate.INPUT.v1+json",
        "application/vnd.hex.gate.input.v1+json ",
        "application/vnd.hex.gate.pin.v1+json",
        "text/plain",
    ] {
        assert!(ring.sign(payload_type, b"{}").is_err(), "{payload_type:?}");
    }
}

#[test]
fn an_envelope_over_16_kib_is_refused() {
    let env = env();
    let ring = start(&env);
    let body = json!({"pad": "x".repeat(20 * 1024)}).to_string();
    assert!(ring.sign(TYPE_HELLO, body.as_bytes()).is_err());
    let small = json!({"pad": "x".repeat(4 * 1024)}).to_string();
    assert!(ring.sign(TYPE_HELLO, small.as_bytes()).is_ok());
}

#[test]
fn without_a_key_nothing_is_signed() {
    assert_eq!(NoSigner.kid(), None);
    assert!(NoSigner.sign(TYPE_HELLO, b"{}").is_err());
}

// ---------------------------------------------------------------------------
// The log writer
// ---------------------------------------------------------------------------

#[test]
fn lines_are_appended_in_order_and_chain_from_seq_1() {
    let env = env();
    let log = plain_log(&env);
    let before = now_ms();
    let mut receipts = Vec::new();
    for (n, event) in ["start", "pair", "revoke", "stop"].into_iter().enumerate() {
        receipts.push(
            log.append(event, json!({"n": n, "pairing": "p1"}))
                .expect(event),
        );
    }
    let after = now_ms();

    let lines = read_lines(&env);
    assert_eq!(lines.len(), 4);
    assert_chain(&lines);
    for (index, (line, receipt)) in lines.iter().zip(&receipts).enumerate() {
        let value = parse(line);
        assert_eq!(
            value["event"],
            json!(["start", "pair", "revoke", "stop"][index])
        );
        assert_eq!(value["n"], json!(index));
        assert_eq!(value["pairing"], json!("p1"));
        let ts = value["ts"].as_u64().expect("ts in unix ms");
        assert!(
            (before..=after).contains(&ts),
            "ts {ts} outside {before}..={after}"
        );
        assert_eq!(receipt.seq, u64::try_from(index + 1).expect("seq"));
        assert_eq!(receipt.head, sha256_hex(line));
    }
}

#[cfg(unix)]
#[test]
fn the_log_file_is_private() {
    let env = env();
    plain_log(&env).append("start", json!({})).expect("append");
    assert_eq!(mode(&env.audit_path()), 0o600);
}

#[test]
fn every_line_is_synced_before_append_returns() {
    let env = env();
    let counter = Arc::new(AtomicU64::new(0));
    let options = Options {
        sync_counter: Some(Arc::clone(&counter)),
        ..Options::default()
    };
    let ring = Arc::new(start(&env));
    let log = open_log(&env, ring, options);
    for n in 1..=5 {
        log.append("pair", json!({"n": n})).expect("append");
        assert_eq!(counter.load(Ordering::SeqCst), n);
    }
    log.sign_and_append(TYPE_HELLO, |_, _| json!({"v": 1}), "relay", json!({}))
        .expect("signed");
    assert_eq!(counter.load(Ordering::SeqCst), 6);
    assert_eq!(read_lines(&env).len(), 6);
}

#[test]
fn a_failed_append_is_not_counted_as_synced() {
    let env = env();
    let counter = Arc::new(AtomicU64::new(0));
    let options = Options {
        sync_counter: Some(Arc::clone(&counter)),
        ..Options::default()
    };
    let log = open_log(&env, Arc::new(NoSigner), options);
    assert!(log.append("pair", json!({"seq": 9})).is_err());
    assert_eq!(counter.load(Ordering::SeqCst), 0);
}

#[test]
fn the_file_is_opened_for_append() {
    let env = env();
    let log = plain_log(&env);
    log.append("start", json!({})).expect("append");
    fs::OpenOptions::new()
        .write(true)
        .open(env.audit_path())
        .expect("open")
        .set_len(0)
        .expect("truncate behind the writer");
    log.append("pair", json!({})).expect("append");
    let bytes = fs::read(env.audit_path()).expect("log");
    assert!(
        !bytes.contains(&0),
        "a write at a stale offset leaves a hole"
    );
    assert_eq!(read_lines(&env).len(), 1);
    assert_eq!(parse(&read_lines(&env)[0])["seq"], json!(2));
}

#[test]
fn caller_fields_never_overwrite_the_chain() {
    let env = env();
    let log = plain_log(&env);
    for key in ["v", "seq", "ts", "event", "prev"] {
        assert!(log.append("pair", json!({ key: 1 })).is_err(), "{key}");
    }
    assert_eq!(read_lines(&env), Vec::<Vec<u8>>::new());
    assert_eq!(log.append("pair", json!({})).expect("append").seq, 1);
}

#[test]
fn a_line_over_64_kib_is_refused_and_takes_no_seq() {
    let env = env();
    let log = plain_log(&env);
    assert!(
        log.append("pair", json!({"pad": "x".repeat(70_000)}))
            .is_err()
    );
    assert_eq!(read_lines(&env), Vec::<Vec<u8>>::new());
    assert_eq!(
        log.append("pair", json!({"pad": "x".repeat(60_000)}))
            .expect("fits")
            .seq,
        1
    );
    assert_eq!(log.append("pair", json!({})).expect("next").seq, 2);
}

#[test]
fn the_log_rotates_into_numbered_files_without_breaking_the_chain() {
    let env = env();
    let limit = 1_000;
    let log = open_log(
        &env,
        Arc::new(NoSigner),
        Options {
            rotate_bytes: limit,
            ..Options::default()
        },
    );
    for n in 0..30 {
        log.append("pair", json!({"n": n, "pairing": "p-rotation"}))
            .expect("append");
    }
    let files = log_files(&env);
    assert!(files.len() >= 3, "{files:?}");
    assert_eq!(
        files[0].file_name().and_then(|n| n.to_str()),
        Some("audit.jsonl")
    );
    assert_eq!(
        files[1].file_name().and_then(|n| n.to_str()),
        Some("audit-1.jsonl")
    );
    assert_eq!(
        files[2].file_name().and_then(|n| n.to_str()),
        Some("audit-2.jsonl")
    );
    let line_cap = 300;
    for path in &files[..files.len() - 1] {
        let size = fs::metadata(path).expect("metadata").len();
        assert!(
            size + line_cap > limit && size <= limit + line_cap,
            "{} is {size}",
            path.display()
        );
    }
    #[cfg(unix)]
    for path in &files {
        assert_eq!(mode(path), 0o600, "{}", path.display());
    }
    let lines = read_lines(&env);
    assert_eq!(lines.len(), 30);
    assert_chain(&lines);
}

#[test]
fn the_default_rotation_size_is_64_mib() {
    assert_eq!(Options::default().rotate_bytes, 64 * 1024 * 1024);
}

#[test]
fn a_restart_continues_the_chain_across_rotated_files() {
    let env = env();
    let options = || Options {
        rotate_bytes: 800,
        ..Options::default()
    };
    let first = open_log(&env, Arc::new(NoSigner), options());
    for n in 0..12 {
        first.append("pair", json!({"n": n})).expect("append");
    }
    drop(first);
    assert!(log_files(&env).len() >= 2);
    let second = open_log(&env, Arc::new(NoSigner), options());
    assert_eq!(second.append("stop", json!({})).expect("append").seq, 13);
    let lines = read_lines(&env);
    assert_eq!(lines.len(), 13);
    assert_chain(&lines);
}

#[test]
fn drain_writes_the_head_and_a_restart_continues_from_it() {
    let env = env();
    let log = plain_log(&env);
    for event in ["start", "pair", "stop"] {
        log.append(event, json!({})).expect(event);
    }
    log.drain().expect("drain");

    let head: AuditHead =
        proto::from_slice(&fs::read(env.audit_head_path()).expect("head")).expect("head json");
    let lines = read_lines(&env);
    assert_eq!(head.seq, 3);
    assert_eq!(head.head, sha256_hex(&lines[2]));
    #[cfg(unix)]
    assert_eq!(mode(&env.audit_head_path()), 0o600);
    drop(log);

    let again = plain_log(&env);
    let receipt = again.append("start", json!({})).expect("append");
    assert_eq!(receipt.seq, 4);
    let lines = read_lines(&env);
    assert_chain(&lines);
    assert_eq!(parse(&lines[3])["prev"], json!(head.head));
}

#[test]
fn a_restart_without_a_drain_continues_from_the_last_line() {
    let env = env();
    let log = plain_log(&env);
    log.append("start", json!({})).expect("append");
    log.append("pair", json!({})).expect("append");
    drop(log);
    assert!(!env.audit_head_path().exists());
    assert_eq!(
        plain_log(&env)
            .append("stop", json!({}))
            .expect("append")
            .seq,
        3
    );
    assert_chain(&read_lines(&env));
}

#[cfg(test)]
fn chain_of(events: &[&str]) -> AuditChain {
    let mut chain = AuditChain::new();
    for event in events {
        chain.append(event, &json!({}));
    }
    chain
}

#[test]
fn truncated_log_exits_audit_rewind() {
    let env = env();
    let mut chain = chain_of(&["start", "pair", "stop"]);
    chain.write_head(&env).expect("head");
    chain.truncate(2);
    chain.write(&env).expect("log");
    let log_bytes = fs::read(env.audit_path()).expect("log");

    let error = Log::open(&env.state_dir(), Arc::new(NoSigner), Options::default())
        .expect_err("a log shorter than the head is refused");
    assert_eq!(error.reason(), "audit_rewind");
    assert_eq!(
        fs::read(env.audit_path()).expect("log"),
        log_bytes,
        "the log is left as found"
    );
}

#[test]
fn a_line_rewritten_at_the_head_seq_is_an_audit_rewind() {
    let env = env();
    let mut chain = chain_of(&["start", "pair", "stop"]);
    chain.write_head(&env).expect("head");
    assert!(chain.edit_line(2, |line| {
        line.insert("event".to_owned(), json!("forged"));
    }));
    assert!(chain.rechain_after(2));
    chain.write(&env).expect("log");

    let error = Log::open(&env.state_dir(), Arc::new(NoSigner), Options::default())
        .expect_err("a rewritten tail is refused");
    assert_eq!(error.reason(), "audit_rewind");
}

#[test]
fn a_log_longer_than_the_head_is_a_crash_not_a_rewind() {
    let env = env();
    let chain = chain_of(&["start", "pair", "stop"]);
    chain.write(&env).expect("log");
    let mut earlier = chain.clone();
    earlier.truncate(2);
    earlier.write_head(&env).expect("head");

    let log = plain_log(&env);
    assert_eq!(log.append("start", json!({})).expect("append").seq, 4);
    assert_chain(&read_lines(&env));
}

// ---------------------------------------------------------------------------
// Signing under the log lock
// ---------------------------------------------------------------------------

#[cfg(test)]
fn consent_body(kid: &str, seq: u64, prev: &str) -> Value {
    let mut spec = ConsentSpec::new("C01", "decision-1", "a");
    spec.audit_seq = seq;
    spec.audit_prev = prev.to_owned();
    spec.body(kid)
}

#[test]
fn sign_and_append_signs_the_position_it_writes_and_stores_only_the_hash() {
    let env = env();
    let ring = Arc::new(start(&env));
    let kid = ring.kid().expect("kid");
    let log = open_log(&env, ring, Options::default());
    log.append("start", json!({})).expect("append");

    let seen = Mutex::new(None);
    let (envelope, receipt) = log
        .sign_and_append(
            TYPE_CONSENT,
            |seq, prev| {
                *seen.lock().expect("lock") = Some((seq, prev.to_owned()));
                consent_body(&kid, seq, prev)
            },
            "consent",
            json!({"record_id": "C01", "outcome": "signed"}),
        )
        .expect("signed");

    let lines = read_lines(&env);
    assert_chain(&lines);
    let line = parse(&lines[1]);
    assert_eq!(receipt.seq, 2);
    assert_eq!(receipt.head, sha256_hex(&lines[1]));
    assert_eq!(
        seen.into_inner().expect("lock"),
        Some((2, sha256_hex(&lines[0])))
    );
    assert_eq!(line["event"], json!("consent"));
    assert_eq!(line["record_id"], json!("C01"));
    assert_eq!(line["outcome"], json!("signed"));
    assert_eq!(line["envelope_sha256"], json!(sha256_hex(&envelope)));
    assert!(
        !lines[1].windows(8).any(|w| w == b"payload\""),
        "no envelope in the log"
    );

    assert!(verifies(&envelope, &public_of(&env, &kid)));
    let wire: EnvelopeWire = proto::from_slice(&envelope).expect("wire");
    assert_eq!(wire.payload_type, TYPE_CONSENT);
    let body: Value = serde_json::from_slice(&decode(&wire.payload)).expect("body");
    assert_eq!(
        body["audit"],
        json!({"seq": 2, "prev": sha256_hex(&lines[0])})
    );
}

#[test]
fn a_signature_that_fails_writes_no_line_and_takes_no_seq() {
    let env = env();
    let ring = Arc::new(start(&env));
    let log = open_log(&env, ring, Options::default());
    let refused = log.sign_and_append(
        "application/x-unsignable",
        |_, _| json!({"v": 1}),
        "consent",
        json!({}),
    );
    assert!(refused.is_err());
    assert_eq!(read_lines(&env), Vec::<Vec<u8>>::new());
    assert_eq!(log.append("start", json!({})).expect("append").seq, 1);

    let unkeyed = plain_log(&env);
    assert!(
        unkeyed
            .sign_and_append(TYPE_HELLO, |_, _| json!({"v": 1}), "relay", json!({}))
            .is_err()
    );
    assert_eq!(read_lines(&env).len(), 1);
}

#[test]
fn append_and_sign_and_append_share_one_lock_and_one_chain() {
    let env = env();
    let ring = Arc::new(start(&env));
    let kid = ring.kid().expect("kid");
    let log = open_log(&env, ring, Options::default());
    let positions = Mutex::new(Vec::new());

    std::thread::scope(|scope| {
        for worker in 0..4_u64 {
            let (log, positions, kid) = (&log, &positions, &kid);
            scope.spawn(move || {
                for n in 0..20_u64 {
                    if n % 2 == 0 {
                        log.append("pair", json!({"worker": worker, "n": n}))
                            .expect("append");
                    } else {
                        log.sign_and_append(
                            TYPE_CONSENT,
                            |seq, prev| {
                                positions.lock().expect("lock").push((seq, prev.to_owned()));
                                consent_body(kid, seq, prev)
                            },
                            "consent",
                            json!({"worker": worker}),
                        )
                        .expect("signed");
                    }
                }
            });
        }
    });

    let lines = read_lines(&env);
    assert_eq!(lines.len(), 80);
    assert_chain(&lines);
    let positions = positions.into_inner().expect("lock");
    assert_eq!(positions.len(), 40);
    for (seq, prev) in positions {
        let line = parse(&lines[usize::try_from(seq - 1).expect("index")]);
        assert_eq!(line["event"], json!("consent"));
        assert_eq!(
            line["prev"],
            json!(prev),
            "the body signed the prev that was written"
        );
    }
}
