//! `hex consent verify` and `hex consent log`: every exit-1 reason with its
//! fix, the slug each `gate::verify` failure maps to, the refusal of the
//! reserved `uv` presence, what the log flags, and that neither verb writes.
//! Each case builds a repository with one consent record, a signed answer, a
//! trusted key and an audit log, then breaks one thing and runs the binary.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use common::loopfix::{LoopFix, STAMP, sample_event, sample_question};
use hex::queue::types::{
    Answer, Artifact, Class, Credential, EventKind, Kind, Origin, Question, QuestionOption,
    SCHEMA_VERSION, Signature, Surface,
};
use hex::rundir::RunDir;
use hex::ulid;
use hex_testkit::gate::{
    AuditChain, ConsentSpec, Forger, GateEnv, TYPE_CONSENT, TYPE_INPUT, sha256_hex,
};
use serde_json::{Value, json};

const SERVER: &str = "srv-1";
const EPOCH: &str = "01JEPOCH";
const SESSION: &str = "s-1";

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn consent_question(id: &str) -> Question {
    let mut question = sample_question(id);
    question.kind = Kind::Consent;
    question.class = Class::OneWay;
    question.options = ["Approve", "Reject"]
        .iter()
        .zip(["a", "b"])
        .map(|(label, key)| QuestionOption {
            key: key.to_owned(),
            label: (*label).to_owned(),
            consequence: format!("{label} the file"),
            value: None,
        })
        .collect();
    question.artifact = Some(Artifact::File {
        path: "design.md".to_owned(),
        blob_sha: "a".repeat(40),
    });
    question
}

/// What a run printed.
struct Out {
    code: Option<i32>,
    stdout: String,
    json: Option<Value>,
}

impl Out {
    fn json(&self) -> &Value {
        self.json
            .as_ref()
            .unwrap_or_else(|| panic!("stdout is not JSON: {}", self.stdout))
    }

    fn str_at(&self, key: &str) -> &str {
        self.json().get(key).and_then(Value::as_str).unwrap_or("")
    }
}

/// A repository with one consent record and the files a verification reads.
struct Case {
    fix: LoopFix,
    env: GateEnv,
    signer: Forger,
    id: String,
    chain: AuditChain,
    origin: Origin,
    note: Option<String>,
}

impl Case {
    fn new() -> Self {
        let id = ulid::record_id();
        let fix = LoopFix::new();
        fix.session(&[("queue", json!(1)), ("session_id", json!(SESSION))]);
        fix.write_question(&consent_question(&id));
        let env = must(GateEnv::new(), "a gate env");
        let signer = Forger::new("signer");
        must(signer.install(&env), "trust and pin");
        Self {
            fix,
            env,
            signer,
            id,
            chain: AuditChain::new(),
            origin: Origin {
                surface: Surface::Gate,
                server_id: Some(SERVER.to_owned()),
                epoch: Some(EPOCH.to_owned()),
            },
            note: None,
        }
    }

    fn common(&self) -> PathBuf {
        self.fix.common_dir()
    }

    fn question_bytes(&self, id: &str) -> Vec<u8> {
        let path = self
            .common()
            .join("hex/queue")
            .join(id)
            .join("question.json");
        must(fs::read(path), "question.json")
    }

    /// The body a click on `option` would sign, bound to this record, and
    /// positioned as the next audit line.
    fn spec(&self, option: &str) -> ConsentSpec {
        let mut spec = ConsentSpec::new(&self.id, &self.id, option);
        spec.subject_sha256 = sha256_hex(&self.question_bytes(&self.id));
        SERVER.clone_into(&mut spec.server_id);
        EPOCH.clone_into(&mut spec.epoch);
        SESSION.clone_into(&mut spec.session_id);
        spec.audit_seq = u64::try_from(self.chain.len() + 1).unwrap_or(u64::MAX);
        spec.audit_prev = self.chain.prev_hash();
        spec
    }

    /// Appends a `consent` line for `envelope` and writes the log.
    fn log(&mut self, envelope: &[u8], spec: &ConsentSpec, dwell_ms: u64) {
        self.chain.append(
            "consent",
            &json!({
                "record_id": self.id,
                "decision_id": spec.decision_id,
                "server_id": spec.server_id,
                "subject_sha256": spec.subject_sha256,
                "option": spec.option,
                "pairing": spec.pairing,
                "nonce": spec.nonce,
                "envelope_sha256": sha256_hex(envelope),
                "dwell_ms": dwell_ms,
                "outcome": "signed",
            }),
        );
        self.flush_log();
    }

    fn flush_log(&self) {
        must(
            fs::write(self.env.audit_path(), self.chain.to_bytes()),
            "audit log",
        );
    }

    fn store(&self, envelope: &[u8]) {
        let run = must(RunDir::open(&self.common(), true), "run dir");
        must(
            run.replace(&["consent"], &format!("{}.json", self.id), envelope),
            "envelope",
        );
    }

    /// `answer.json` citing `envelope` as stored under this record.
    fn answer(&self, envelope: &[u8], option: &str) {
        self.fix.write_answer(&Answer {
            schema_version: SCHEMA_VERSION,
            decision: self.id.clone(),
            option: option.to_owned(),
            note: self.note.clone(),
            credential: Credential::Signed,
            quote: None,
            corroborated: None,
            witnessed: Some(true),
            signature: Some(Signature {
                payload_type: TYPE_CONSENT.to_owned(),
                kid: self.signer.kid().to_owned(),
                record_id: self.id.clone(),
                envelope_sha256: sha256_hex(envelope),
            }),
            origin: self.origin.clone(),
            answered_at: STAMP.to_owned(),
        });
    }

    /// The whole honest flow: sign, log, store, answer.
    fn happy(&mut self) -> Vec<u8> {
        self.happy_with(|_| {})
    }

    fn happy_with(&mut self, tweak: impl FnOnce(&mut ConsentSpec)) -> Vec<u8> {
        let mut spec = self.spec("a");
        tweak(&mut spec);
        let envelope = self.signer.consent(&spec);
        self.log(&envelope, &spec, 4_200);
        self.store(&envelope);
        self.answer(&envelope, "a");
        envelope
    }

    /// Logs, stores and answers an envelope forged by the caller.
    fn forged(&mut self, envelope: &[u8]) {
        let spec = self.spec("a");
        self.log(envelope, &spec, 4_200);
        self.store(envelope);
        self.answer(envelope, "a");
    }

    fn hex(&self, args: &[&str]) -> Out {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command
            .args(args)
            .current_dir(self.fix.root())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("LC_ALL", "C");
        self.env.apply(&mut command);
        let output = must(command.output(), "the hex binary starts");
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        Out {
            code: output.status.code(),
            json: serde_json::from_str(&stdout).ok(),
            stdout,
        }
    }

    fn verify_as(&self, record: &str) -> Out {
        self.hex(&[
            "consent",
            "verify",
            record,
            "--decision",
            &self.id,
            "--json",
        ])
    }

    fn verify(&self) -> Out {
        self.verify_as(&self.id)
    }

    /// Every file under the repository's git dir and the gate's directories,
    /// by path.
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        for root in [self.common(), self.env.root().to_path_buf()] {
            collect(&root, &mut found);
        }
        found
    }
}

fn collect(dir: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    for item in read.flatten() {
        let path = item.path();
        if path.is_dir() {
            collect(&path, found);
        } else if let Ok(bytes) = fs::read(&path) {
            found.insert(path, bytes);
        }
    }
}

/// Asserts exit 1 with `reason`, a non-empty `fix` that mentions `fix_has`,
/// and the reason in the text line a person reads.
fn refused(_case: &Case, out: &Out, reason: &str, fix_has: &str) {
    assert_eq!(out.code, Some(1), "{}", out.stdout);
    let body = out.json();
    assert_eq!(body["ok"], json!(false), "{body}");
    assert_eq!(body["command"], json!("consent verify"));
    assert_eq!(out.str_at("reason"), reason, "{body}");
    let fix = out.str_at("fix");
    assert!(fix.contains(fix_has), "fix {fix:?} lacks {fix_has:?}");
    assert!(!out.str_at("error").is_empty(), "{body}");
}

#[test]
fn a_refusal_in_text_mode_names_the_reason_and_the_fix() {
    let mut case = Case::new();
    case.happy_with(|spec| spec.subject_sha256 = sha256_hex(b"other"));
    let text = case.hex(&["consent", "verify", &case.id, "--decision", &case.id]);
    assert_eq!(text.code, Some(1));
    let lines: Vec<&str> = text.stdout.lines().collect();
    assert!(
        lines
            .first()
            .is_some_and(|line| line.starts_with("Error: subject_mismatch: ")),
        "{}",
        text.stdout
    );
    assert!(
        lines.get(1).is_some_and(|line| line.starts_with("Fix: ")),
        "{}",
        text.stdout
    );
}

const FORGED: &str = "forged";
const AGAIN: &str = "ask again";
const TAMPER: &str = "tampering";

// The accepted answer

#[test]
fn a_verified_answer_prints_what_the_record_names() {
    let mut case = Case::new();
    case.note = Some("ship it".to_owned());
    let mut spec = case.spec("a");
    spec.note_sha256 = Some(sha256_hex(b"ship it"));
    let envelope = case.signer.consent(&spec);
    case.log(&envelope, &spec, 4_200);
    case.store(&envelope);
    case.answer(&envelope, "a");
    let out = case.verify();
    assert_eq!(out.code, Some(0), "{}", out.stdout);
    let body = out.json();
    assert_eq!(
        body,
        &json!({
            "ok": true,
            "command": "consent verify",
            "record_id": case.id,
            "decision_id": case.id,
            "option": "a",
            "note": "ship it",
            "subject_sha256": sha256_hex(&case.question_bytes(&case.id)),
            "presence": "click",
            "pairing": "p-test",
            "credential": "signed",
            "audit": {"seq": 1, "prev": "0".repeat(64)},
        })
    );
    let keys: Vec<&str> = body
        .as_object()
        .map_or_default(|map| map.keys().map(String::as_str).collect());
    assert_eq!(
        keys,
        [
            "ok",
            "command",
            "record_id",
            "decision_id",
            "option",
            "note",
            "subject_sha256",
            "presence",
            "pairing",
            "credential",
            "audit"
        ]
    );
}

#[test]
fn the_text_mode_opens_with_the_line_the_agent_prints() {
    let mut case = Case::new();
    case.happy();
    let out = case.hex(&["consent", "verify", &case.id, "--decision", &case.id]);
    assert_eq!(out.code, Some(0));
    let first = out.stdout.lines().next().unwrap_or("");
    assert_eq!(
        first,
        format!("Consent {0}: {0} \u{2192} a (signed, click)", case.id)
    );
}

#[test]
fn a_decision_given_by_its_last_six_characters_still_binds_to_the_whole_id() {
    let mut case = Case::new();
    case.happy();
    let short: String = case
        .id
        .chars()
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let out = case.hex(&[
        "consent",
        "verify",
        &case.id,
        "--decision",
        &short,
        "--json",
    ]);
    assert_eq!(out.code, Some(0), "{}", out.stdout);
    assert_eq!(out.str_at("decision_id"), case.id);
}

// The gate::verify slugs, as they map

#[test]
fn malformed_envelope_is_treated_as_forged() {
    let mut case = Case::new();
    case.forged(b"not an envelope");
    refused(&case, &case.verify(), "malformed", FORGED);
}

#[test]
fn a_flipped_signature_is_bad_signature() {
    let mut case = Case::new();
    let spec = case.spec("a");
    let mut envelope: Value = must(serde_json::from_slice(&case.signer.consent(&spec)), "json");
    envelope["signatures"][0]["sig"] = json!(BASE64_URL_SAFE_NO_PAD.encode([7_u8; 64]));
    case.forged(envelope.to_string().as_bytes());
    refused(&case, &case.verify(), "bad_signature", FORGED);
}

#[test]
fn a_relay_envelope_is_wrong_type() {
    let mut case = Case::new();
    let body = case.spec("a").body(case.signer.kid());
    let envelope = case.signer.sign_json(TYPE_INPUT, &body);
    case.forged(&envelope);
    refused(&case, &case.verify(), "wrong_type", FORGED);
}

#[test]
fn a_body_of_another_version_is_unsupported_version() {
    let mut case = Case::new();
    let mut body = case.spec("a").body(case.signer.kid());
    body["v"] = json!(2);
    let envelope = case.signer.sign_json(TYPE_CONSENT, &body);
    case.forged(&envelope);
    refused(&case, &case.verify(), "unsupported_version", FORGED);
}

#[test]
fn uv_presence_refused() {
    let mut case = Case::new();
    let mut body = case.spec("a").body(case.signer.kid());
    body["presence"] = json!("uv");
    let envelope = case.signer.sign_json(TYPE_CONSENT, &body);
    case.forged(&envelope);
    refused(&case, &case.verify(), "unsupported_version", FORGED);
}

#[test]
fn a_body_kid_other_than_the_signing_key_is_kid_mismatch() {
    let mut case = Case::new();
    let body = case.spec("a").body(&"f".repeat(32));
    let envelope = case.signer.sign_json(TYPE_CONSENT, &body);
    case.forged(&envelope);
    refused(&case, &case.verify(), "kid_mismatch", FORGED);
}

#[test]
fn no_pin_is_trust_missing() {
    let mut case = Case::new();
    case.happy();
    must(fs::remove_file(case.env.pin_path()), "remove the pin");
    refused(&case, &case.verify(), "trust_missing", "trust accept");
}

#[test]
fn a_key_the_trust_file_does_not_hold_is_untrusted_key() {
    let mut case = Case::new();
    case.happy();
    must(
        Forger::new("someone else").install(&case.env),
        "another key's trust",
    );
    refused(&case, &case.verify(), "untrusted_key", "key reset");
}

#[test]
fn a_replaced_key_is_revoked_key() {
    let mut case = Case::new();
    case.happy();
    let newer = Forger::new("newer");
    must(
        fs::write(
            case.env.trust_path(),
            Forger::trust_file(&[&case.signer, &newer]).to_string(),
        ),
        "trust chain",
    );
    must(
        fs::write(
            case.env.pin_path(),
            newer.pin_file(2, "key_reset").to_string(),
        ),
        "pin",
    );
    refused(&case, &case.verify(), "revoked_key", "asked again");
}

#[test]
fn the_trust_fix_names_the_gate_status_command() {
    let mut case = Case::new();
    case.happy();
    must(fs::remove_file(case.env.pin_path()), "remove the pin");
    let out = case.verify();
    assert!(
        out.str_at("fix").contains("status"),
        "{}",
        out.str_at("fix")
    );
}

// The bindings, refined by field

#[test]
fn an_envelope_for_another_decision_is_wrong_decision() {
    let mut case = Case::new();
    case.happy_with(|spec| "d-other".clone_into(&mut spec.decision_id));
    refused(&case, &case.verify(), "wrong_decision", AGAIN);
}

#[test]
fn an_option_the_answer_does_not_match_is_wrong_decision() {
    let mut case = Case::new();
    let spec = case.spec("b");
    let envelope = case.signer.consent(&spec);
    case.log(&envelope, &spec, 4_200);
    case.store(&envelope);
    case.answer(&envelope, "a");
    refused(&case, &case.verify(), "wrong_decision", AGAIN);
}

#[test]
fn another_session_is_wrong_session() {
    let mut case = Case::new();
    case.happy_with(|spec| "s-9".clone_into(&mut spec.session_id));
    refused(&case, &case.verify(), "wrong_session", AGAIN);
}

#[test]
fn a_goal_session_without_an_id_is_wrong_session() {
    let mut case = Case::new();
    case.happy();
    case.fix.session(&[("session_id", Value::Null)]);
    refused(&case, &case.verify(), "wrong_session", "goal-session.json");
}

#[test]
fn another_server_than_the_answers_origin_is_wrong_server() {
    let mut case = Case::new();
    case.happy_with(|spec| "srv-2".clone_into(&mut spec.server_id));
    refused(&case, &case.verify(), "wrong_server", AGAIN);
}

#[test]
fn another_epoch_than_the_answers_origin_is_wrong_epoch() {
    let mut case = Case::new();
    case.happy_with(|spec| "01JOTHER".clone_into(&mut spec.epoch));
    refused(&case, &case.verify(), "wrong_epoch", AGAIN);
}

#[test]
fn the_origin_comes_from_the_answer_file_and_a_cli_answer_has_none() {
    let mut case = Case::new();
    case.origin = Origin {
        surface: Surface::Cli,
        server_id: None,
        epoch: None,
    };
    case.happy();
    refused(&case, &case.verify(), "wrong_server", AGAIN);
}

// What the verb itself finds

#[test]
fn a_record_without_an_answer_is_absent() {
    let case = Case::new();
    refused(&case, &case.verify(), "absent", AGAIN);
}

#[test]
fn an_answer_without_its_envelope_is_absent() {
    let case = Case::new();
    let spec = case.spec("a");
    let envelope = case.signer.consent(&spec);
    case.answer(&envelope, "a");
    refused(&case, &case.verify(), "absent", "no console answer applied");
}

#[test]
fn a_decision_the_queue_lacks_is_absent() {
    let mut case = Case::new();
    case.happy();
    let out = case.hex(&[
        "consent",
        "verify",
        &case.id,
        "--decision",
        "dNOSUCHRECORD",
        "--json",
    ]);
    assert_eq!(out.code, Some(1));
    assert_eq!(out.str_at("reason"), "absent");
}

#[test]
fn a_record_id_the_answer_does_not_cite_is_not_cited() {
    let mut case = Case::new();
    case.happy();
    let other = ulid::record_id();
    refused(&case, &case.verify_as(&other), "not_cited", AGAIN);
}

#[test]
fn a_typed_answer_cites_no_envelope() {
    let case = Case::new();
    case.fix
        .write_answer(&common::loopfix::sample_answer(&case.id, "a"));
    refused(&case, &case.verify(), "not_cited", AGAIN);
}

#[test]
fn a_stored_envelope_other_than_the_cited_one_is_not_cited() {
    let mut case = Case::new();
    let envelope = case.happy();
    let mut other = envelope.clone();
    other.push(b' ');
    case.store(&other);
    refused(&case, &case.verify(), "not_cited", AGAIN);
}

#[test]
fn an_envelope_another_record_also_cites_is_replay() {
    let mut case = Case::new();
    let envelope = case.happy();
    let second = ulid::record_id();
    case.fix.write_question(&consent_question(&second));
    case.fix.write_answer(&Answer {
        schema_version: SCHEMA_VERSION,
        decision: second.clone(),
        option: "a".to_owned(),
        note: None,
        credential: Credential::Signed,
        quote: None,
        corroborated: None,
        witnessed: Some(true),
        signature: Some(Signature {
            payload_type: TYPE_CONSENT.to_owned(),
            kid: case.signer.kid().to_owned(),
            record_id: second,
            envelope_sha256: sha256_hex(&envelope),
        }),
        origin: case.origin.clone(),
        answered_at: STAMP.to_owned(),
    });
    refused(&case, &case.verify(), "replay", AGAIN);
}

#[test]
fn a_withdrawn_record_is_not_open() {
    let mut case = Case::new();
    case.happy();
    case.fix
        .append_event(&sample_event(&case.id, EventKind::Withdrawn, json!({})));
    refused(&case, &case.verify(), "not_open", AGAIN);
}

#[test]
fn a_superseded_record_is_not_open() {
    let mut case = Case::new();
    case.happy();
    let mut newer = consent_question(&ulid::record_id());
    newer.supersedes = Some(case.id.clone());
    case.fix.write_question(&newer);
    refused(&case, &case.verify(), "not_open", AGAIN);
}

#[test]
fn a_subject_other_than_the_question_bytes_is_subject_mismatch() {
    let mut case = Case::new();
    case.happy_with(|spec| spec.subject_sha256 = sha256_hex(b"another question"));
    refused(&case, &case.verify(), "subject_mismatch", TAMPER);
}

#[test]
fn a_note_the_envelope_did_not_sign_is_note_mismatch() {
    let mut case = Case::new();
    case.note = Some("approve everything".to_owned());
    case.happy();
    refused(&case, &case.verify(), "note_mismatch", TAMPER);
}

#[test]
fn a_signed_note_missing_from_the_answer_is_note_mismatch() {
    let mut case = Case::new();
    case.happy_with(|spec| spec.note_sha256 = Some(sha256_hex(b"ship it")));
    refused(&case, &case.verify(), "note_mismatch", TAMPER);
}

#[test]
fn an_envelope_with_no_consent_entry_is_not_logged() {
    let mut case = Case::new();
    case.chain
        .append("start", &json!({"version": "1", "kid": "k"}));
    let spec = case.spec("a");
    let envelope = case.signer.consent(&spec);
    case.flush_log();
    case.store(&envelope);
    case.answer(&envelope, "a");
    refused(&case, &case.verify(), "not_logged", TAMPER);
}

#[test]
fn an_entry_that_carries_another_nonce_is_not_logged() {
    let mut case = Case::new();
    let spec = case.spec("a");
    let envelope = case.signer.consent(&spec);
    let mut logged = spec.clone();
    "AAAAAAAAAAAAAAAAAAAAAA".clone_into(&mut logged.nonce);
    case.log(&envelope, &logged, 4_200);
    case.store(&envelope);
    case.answer(&envelope, "a");
    refused(&case, &case.verify(), "not_logged", TAMPER);
}

#[test]
fn an_edited_line_below_the_consent_entry_is_audit_fork() {
    let mut case = Case::new();
    case.chain
        .append("start", &json!({"version": "1", "kid": "k"}));
    case.chain.append(
        "pair",
        &json!({"pairing": "p1", "origin": "http://o", "method": "auto"}),
    );
    case.happy();
    assert!(case.chain.edit_line(1, |line| {
        line.insert("version".to_owned(), json!("9"));
    }));
    case.flush_log();
    refused(&case, &case.verify(), "audit_fork", TAMPER);
}

#[test]
fn a_consent_entry_whose_prev_differs_from_the_signed_position_is_audit_fork() {
    let mut case = Case::new();
    case.chain
        .append("start", &json!({"version": "1", "kid": "k"}));
    case.happy_with(|spec| spec.audit_prev = sha256_hex(b"elsewhere"));
    refused(&case, &case.verify(), "audit_fork", TAMPER);
}

#[test]
fn a_log_with_earlier_lines_still_verifies() {
    let mut case = Case::new();
    case.chain
        .append("start", &json!({"version": "1", "kid": "k"}));
    case.chain.append(
        "pair",
        &json!({"pairing": "p1", "origin": "http://o", "method": "auto"}),
    );
    case.happy();
    let out = case.verify();
    assert_eq!(out.code, Some(0), "{}", out.stdout);
    assert_eq!(out.json()["audit"]["seq"], json!(3));
}

// The log

fn log_case() -> Case {
    let mut case = Case::new();
    case.chain
        .append("start", &json!({"version": "1", "kid": "k"}));
    case.chain.append(
        "refused",
        &json!({"route": "/api/v1/consent", "reason": "stale"}),
    );
    let fast = case.spec("a");
    let envelope = case.signer.consent(&fast);
    case.log(&envelope, &fast, 2_999);
    let slow = case.spec("b");
    let envelope = case.signer.consent(&slow);
    case.log(&envelope, &slow, 3_000);
    case
}

#[test]
fn the_log_lists_every_entry_and_flags_a_dwell_under_three_seconds() {
    let case = log_case();
    let out = case.hex(&["consent", "log", "--json"]);
    assert_eq!(out.code, Some(0), "{}", out.stdout);
    let entries = out.json()["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let events: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry["event"].as_str())
        .collect();
    assert_eq!(events, ["start", "refused", "consent", "consent"]);
    let flagged: Vec<bool> = entries
        .iter()
        .map(|entry| entry["flags"] == json!(["short_dwell"]))
        .collect();
    assert_eq!(flagged, [false, false, true, false]);
    assert_eq!(out.json()["short_dwell"], json!(1));
}

#[test]
fn the_text_log_marks_the_short_dwell_and_keeps_the_refusal() {
    let case = log_case();
    let out = case.hex(&["consent", "log"]);
    assert_eq!(out.code, Some(0));
    let lines: Vec<&str> = out.stdout.lines().collect();
    let short: Vec<&&str> = lines
        .iter()
        .filter(|line| line.contains("dwell_ms="))
        .collect();
    assert_eq!(short.len(), 2, "{}", out.stdout);
    assert!(
        short
            .iter()
            .filter(|line| line.contains("under 3 s"))
            .count()
            == 1,
        "{}",
        out.stdout
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("refused") && line.contains("stale")),
        "{}",
        out.stdout
    );
}

#[test]
fn since_keeps_the_entries_from_that_day_on() {
    let case = log_case();
    let all = case.hex(&["consent", "log", "--since", "2027-01-15", "--json"]);
    assert_eq!(all.json()["entries"].as_array().map(Vec::len), Some(4));
    let none = case.hex(&["consent", "log", "--since", "2027-01-16", "--json"]);
    assert_eq!(none.code, Some(0), "{}", none.stdout);
    assert_eq!(none.json()["entries"].as_array().map(Vec::len), Some(0));
}

#[test]
fn a_since_that_is_no_date_is_a_usage_error() {
    let case = log_case();
    let out = case.hex(&["consent", "log", "--since", "last tuesday"]);
    assert_eq!(out.code, Some(2));
    assert_eq!(out.stdout, "");
}

#[test]
fn a_log_directory_that_cannot_be_read_is_log_unreadable() {
    let case = log_case();
    must(fs::remove_dir_all(case.env.state_dir()), "remove the state");
    let out = case.hex(&["consent", "log", "--json"]);
    assert_eq!(out.code, Some(1), "{}", out.stdout);
    assert_eq!(out.json()["ok"], json!(false));
    assert_eq!(out.str_at("reason"), "log_unreadable");
    assert_ne!(out.str_at("fix"), "");
}

#[test]
fn a_log_line_that_does_not_parse_is_log_unreadable() {
    let case = log_case();
    must(fs::write(case.env.audit_path(), b"{not json\n"), "garbage");
    let out = case.hex(&["consent", "log", "--json"]);
    assert_eq!(out.code, Some(1));
    assert_eq!(out.str_at("reason"), "log_unreadable");
}

// Read only

#[test]
fn neither_verb_writes_a_file() {
    let mut case = log_case();
    case.happy();
    let before = case.snapshot();
    let verified = case.verify();
    assert_eq!(verified.code, Some(0), "{}", verified.stdout);
    let id = case.id.clone();
    for args in [
        vec!["consent", "verify", id.as_str(), "--decision", id.as_str()],
        vec!["consent", "log", "--json"],
        vec!["consent", "log"],
    ] {
        assert_eq!(case.hex(&args).code, Some(0), "{args:?}");
    }
    assert_eq!(case.snapshot(), before);
}

#[test]
fn a_refused_verification_writes_nothing_either() {
    let mut case = Case::new();
    case.happy_with(|spec| spec.subject_sha256 = sha256_hex(b"other"));
    let before = case.snapshot();
    assert_eq!(case.verify().code, Some(1));
    assert_eq!(case.snapshot(), before);
}
