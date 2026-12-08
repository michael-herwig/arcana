//! The contract of the gate's shared types and verbs: what the kit's signer
//! and fakes write parses through the wire types, the reader refuses a
//! repeated key, no tracked skill names the gate package, and the consent
//! verbs are registered.

use std::fmt::Debug;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use hex::gate::proto::{
    self, AuditEvent, AuditHead, AuditLine, ConsentBody, ConsentResponse, DrainResponse,
    EnvelopeWire, GateFile, HealthzGate, HelloBody, IdentityResponse, InputBody, InputRequest,
    PairRequest, PinFile, PinSource, Presence, ReadError, ServerRef, SessionSummary, TrustFile,
    TrustKeyStatus, TrustRecordBody, TrustRecordKind,
};
use hex_testkit::gate::{
    AuditChain, ConsentSpec, FakeDaemon, FakeSession, Forger, GateEnv, InputSpec, SessionSpec,
    sha256_hex,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn decode(text: &str) -> Vec<u8> {
    BASE64_URL_SAFE_NO_PAD
        .decode(text)
        .unwrap_or_else(|error| panic!("base64url: {error}"))
}

/// An envelope's wrapper and its body, both read through the wire reader.
fn open<T: DeserializeOwned>(envelope: &[u8]) -> (EnvelopeWire, T) {
    let wire: EnvelopeWire =
        proto::from_slice(envelope).unwrap_or_else(|error| panic!("wrapper parses: {error}"));
    assert_eq!(wire.signatures.len(), 1, "exactly one signature");
    let sig_lengths: Vec<usize> = wire
        .signatures
        .iter()
        .map(|sig| decode(&sig.sig).len())
        .collect();
    assert_eq!(sig_lengths, [64]);
    let body = proto::from_slice(&decode(&wire.payload))
        .unwrap_or_else(|error| panic!("body parses: {error}"));
    (wire, body)
}

#[test]
fn the_kit_signer_writes_bodies_the_wire_types_read() {
    let forger = Forger::new("wire");

    let mut input = InputSpec::new("srv", "epoch", "sess", "act-1");
    input.data = br#"{"option":"a"}"#.to_vec();
    let (wire, body): (_, InputBody) = open(&forger.input(&input));
    assert_eq!(wire.signatures[0].keyid, forger.kid());
    assert_eq!(wire.payload_type, "application/vnd.hex.gate.input.v1+json");
    assert_eq!((body.v, body.kid.as_str()), (1, forger.kid()));
    assert_eq!(body.server_id, "srv");
    assert_eq!(body.action_id, "act-1");
    assert_eq!(body.exp, body.iat + 60);
    assert_eq!(decode(&body.nonce).len(), 16);

    let (wire, body): (_, ConsentBody) = open(&forger.consent(&ConsentSpec::new("C01", "d1", "a")));
    assert_eq!(wire.payload_type, "application/vnd.hex.consent.v1+json");
    assert_eq!(body.presence, Presence::Click);
    assert_eq!((body.note_sha256, body.audit.seq), (None, 1));

    let (wire, body): (_, HelloBody) = open(&forger.hello(&"ab".repeat(16), "http://o", 4242, 7));
    assert_eq!(wire.payload_type, "application/vnd.hex.gate.hello.v1+json");
    assert_eq!(
        (body.control_port, body.protocol, body.iat),
        (4242, [1, 1], 7)
    );
}

#[test]
fn the_kit_trust_and_pin_files_are_read_by_the_wire_types() {
    let (old, new) = (Forger::new("old"), Forger::new("new"));
    let trust: TrustFile =
        proto::from_slice(Forger::trust_file(&[&old, &new]).to_string().as_bytes())
            .expect("trust parses");
    assert_eq!(trust.seq, 2);
    assert_eq!(trust.keys[0].status, TrustKeyStatus::Revoked);
    assert_eq!(trust.keys[1].status, TrustKeyStatus::Active);
    assert_eq!(trust.keys[1].public, new.public_b64());
    let kinds: Vec<(u64, TrustRecordKind)> = trust
        .records
        .iter()
        .map(|record| {
            let body: TrustRecordBody =
                proto::from_slice(&decode(&record.payload)).expect("record body");
            (body.seq, body.kind)
        })
        .collect();
    assert_eq!(
        kinds,
        [(1, TrustRecordKind::Genesis), (2, TrustRecordKind::Reset)]
    );

    let pin: PinFile =
        proto::from_slice(new.pin_file(2, "key_reset").to_string().as_bytes()).expect("pin");
    assert_eq!(
        (pin.kid.as_str(), pin.accepted_by),
        (new.kid(), PinSource::KeyReset)
    );
}

#[test]
fn the_kit_audit_chain_is_read_line_by_line_and_the_chain_holds() {
    let digest = sha256_hex(b"x");
    let mut chain = AuditChain::new();
    let entries = [
        ("start", json!({"version": "0.1.0", "kid": "k"})),
        (
            "pair",
            json!({"pairing": "p1", "origin": "o", "method": "auto"}),
        ),
        (
            "relay",
            json!({"server_id": "s", "session_id": "x", "pairing": "p1", "action_kind": "k",
                   "action_id": "a1", "data_sha256": digest, "nonce": "n",
                   "envelope_sha256": digest, "outcome": "signed"}),
        ),
        (
            "delivered",
            json!({"ref": "a1", "server_id": "s", "outcome": "applied"}),
        ),
        ("refused", json!({"route": "/pair", "reason": "rate"})),
    ];
    for (event, fields) in &entries {
        chain.append(event, fields);
    }
    let mut previous = "0".repeat(64);
    for (index, (expected, _)) in entries.iter().enumerate() {
        let seq = u64::try_from(index + 1).expect("small");
        let bytes = chain.line(seq).expect("line");
        let line: AuditLine = proto::from_slice(bytes).expect("line parses");
        assert_eq!((line.seq, line.prev.as_str()), (seq, previous.as_str()));
        let named = match line.event {
            AuditEvent::Start(_) => "start",
            AuditEvent::Pair(_) => "pair",
            AuditEvent::Relay(_) => "relay",
            AuditEvent::Delivered(_) => "delivered",
            AuditEvent::Refused(_) => "refused",
            _ => "other",
        };
        assert_eq!(named, *expected);
        previous = sha256_hex(bytes);
    }
    let head: AuditHead =
        proto::from_slice(chain.head_json().to_string().as_bytes()).expect("head parses");
    assert_eq!((head.seq, head.head), (5, previous));
}

fn get(port: u16, target: &str) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .unwrap_or_else(|error| panic!("connect {port}: {error}"));
    write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .unwrap_or_else(|error| panic!("write: {error}"));
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .unwrap_or_else(|error| panic!("read: {error}"));
    match raw.split_once("\r\n\r\n") {
        Some((_, body)) => body.to_owned(),
        None => panic!("no header separator in {raw:?}"),
    }
}

#[test]
fn the_kit_fakes_answer_in_the_shapes_the_wire_types_read() {
    let session = FakeSession::start(SessionSpec::new("srv", "epoch", "secret")).expect("session");
    let challenge = "00112233445566778899aabbccddeeff";
    let identity: IdentityResponse = proto::from_slice(
        get(
            session.port(),
            &format!("/gate/v1/identity?challenge={challenge}"),
        )
        .as_bytes(),
    )
    .expect("identity parses");
    assert_eq!(
        identity.proof,
        FakeSession::identity_proof("secret", challenge, "srv", "epoch", session.port())
    );

    let daemon = FakeDaemon::start(&Forger::new("daemon"), "token", "http://o").expect("daemon");
    let hello: (EnvelopeWire, HelloBody) =
        open(get(daemon.port(), "/control/v1/hello?nonce=00ff").as_bytes());
    assert_eq!(hello.1.nonce, "00ff");
    assert_eq!(hello.1.control_port, daemon.port());
}

/// Parses `json`, requires the same JSON back, then requires an unknown field
/// and a repeated key to be refused.
fn check<T: Serialize + DeserializeOwned + Debug>(json: &str) {
    let value: T =
        proto::from_slice(json.as_bytes()).unwrap_or_else(|error| panic!("{json}: {error}"));
    let expected: Value = serde_json::from_str(json).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        serde_json::to_value(&value).unwrap_or_else(|error| panic!("{error}")),
        expected
    );

    let Some(object) = expected.as_object() else {
        panic!("{json} is not an object")
    };
    let mut extra = object.clone();
    extra.insert("zz_unknown".into(), 1.into());
    assert!(matches!(
        proto::from_slice::<T>(Value::Object(extra).to_string().as_bytes()),
        Err(ReadError::Invalid(_))
    ));

    let Some((key, first)) = object.iter().next() else {
        panic!("{json} has no key")
    };
    let doubled = format!(
        "{{\"{key}\":{first},{}",
        json.trim_start().trim_start_matches('{')
    );
    assert!(matches!(
        proto::from_slice::<T>(doubled.as_bytes()),
        Err(ReadError::Duplicate(_))
    ));
}

#[test]
fn the_wire_types_round_trip_through_the_reader() {
    check::<ServerRef>(r#"{"server_id":"s1"}"#);
    check::<DrainResponse>(r#"{"schema_version":1,"draining":true}"#);
    check::<PairRequest>(r#"{"mode":"manual"}"#);
    check::<ConsentResponse>(r#"{"outcome":"refused","reason":"stale"}"#);
    check::<HealthzGate>(
        r#"{"state":"running","origin":"http://hex-gate.localhost:7741","version":"0.1.0","paired":true,"reason":null}"#,
    );
    check::<GateFile>(
        r#"{"schema_version":1,"pid":42,"version":"0.1.0","protocol":[1,1],"api_gate":[1,1],"origin":"http://hex-gate.localhost:7741","control_port":43211,"state":"running","paired":false,"key":"missing","kid":null,"started":"2026-12-06T10:00:00Z"}"#,
    );
    check::<SessionSummary>(
        r#"{"schema_version":1,"server_id":"s1","session_id":null,"worktree":"/w","client":{"name":"claude","version":"2"},"state":"unbound","read_only":true,"decisions":[{"id":"d1","class":"one_way","title":"Ship?","created":"2026-12-06T10:00:00Z"}],"inbox":{"pending":0},"total":1,"truncated":false}"#,
    );
    check::<InputRequest>(
        r#"{"envelope":{"payloadType":"t","payload":"e30","signatures":[]},"action":{"id":"a1","type":"comment","data":{"b":1,  "a":[1, 2]}}}"#,
    );
}

#[test]
fn a_repeated_key_is_refused_at_every_depth_and_in_kept_bytes() {
    for json in [
        r#"{"a":1,"a":2}"#,
        r#"{"a":{"b":1,"b":2}}"#,
        r#"{"a":[{"b":1},{"c":1,"c":1}]}"#,
    ] {
        assert!(
            matches!(
                proto::from_slice::<Value>(json.as_bytes()),
                Err(ReadError::Duplicate(_))
            ),
            "{json}"
        );
    }
    assert!(proto::from_slice::<Value>(br#"{"a":{"b":1},"c":{"b":2}}"#).is_ok());

    // A signed body read twice differently is the forgery the reader exists to stop.
    let forger = Forger::new("duplicates");
    let body = forger.hello("00", "o", 1, 1);
    let doubled = String::from_utf8(body).expect("utf8").replacen(
        "\"payload\"",
        "\"payload\":\"e30\",\"payload\"",
        1,
    );
    assert!(matches!(
        proto::from_slice::<EnvelopeWire>(doubled.as_bytes()),
        Err(ReadError::Duplicate(_))
    ));
    let kept = br#"{"envelope":{"a":1,"a":2},"action":{"id":"a","type":"t","data":1}}"#;
    assert!(matches!(
        proto::from_slice::<InputRequest>(kept),
        Err(ReadError::Duplicate(_))
    ));
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn no_tracked_skill_file_names_the_gate_package() {
    let listed = Command::new("git")
        .current_dir(root())
        .args(["ls-files", "-z", "--", "hex"])
        .output()
        .expect("git runs");
    assert!(listed.status.success(), "git ls-files failed");
    let stdout = String::from_utf8_lossy(&listed.stdout);
    let files: Vec<&str> = stdout.split('\0').filter(|name| !name.is_empty()).collect();
    assert!(!files.is_empty(), "the hex bundle has tracked files");
    // Split so this file does not name the package it scans for.
    let needle = concat!("ocx.sh/hex/", "gate:");
    let hits: Vec<&&str> = files
        .iter()
        .filter(|name| {
            std::fs::read(root().join(name))
                .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(needle))
        })
        .collect();
    assert!(
        hits.is_empty(),
        "the gate invocation is compiled in: {hits:?}"
    );
}

fn hex(env: &GateEnv, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    env.apply(&mut command)
        .args(args)
        .current_dir(env.root())
        .env("GIT_CEILING_DIRECTORIES", env.root())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("HEX_INVOCATION")
        .output()
        .unwrap_or_else(|error| panic!("hex starts: {error}"))
}

#[test]
fn the_consent_verbs_are_registered() {
    let env = GateEnv::new().expect("env");
    let help = hex(&env, &["consent", "--help"]);
    assert_eq!(help.status.code(), Some(0));
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("verify") && text.contains("log"), "{text}");
}
