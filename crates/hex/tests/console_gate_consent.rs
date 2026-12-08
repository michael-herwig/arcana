//! The consent receipt of the session server: the daemon's `POST
//! /gate/v1/consent {envelope, note?}` after a click, the checks in their
//! order, the envelope stored before the answer is written, the audit heads
//! that survive a restart, and the latch after a key reset. The session runs
//! in this process on a loopback port with an injected clock; envelopes, the
//! trust files, the pin and the audit log are forged by the test kit.
//!
//! The wire these tests fix: the verdict of a check is a 200 `{outcome:
//! applied}` or `{outcome: refused, reason: <slug>}`, and only an
//! unavailable store or log answers an error. The audit log lies beside the trust file
//! (`audit.jsonl` next to `trust.json`), as the daemon writes them. The
//! envelope is stored under `hex/consent/` by the decision's id, the name the
//! queue's `signature.record_id` carries.
//!
//! Contracts: 0031 C-3105 to C-3108, C-3110 to C-3112, C-3120 (receipt, heads,
//! single use, staleness, `uv`), 0033 C-3324 (latch), C-3331 (heads), C-3328
//! (what the daemon sends).

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;
#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use common::loopfix::{LoopFix, sample_event, sample_question};
use console_common::{block_on, http_client};
use hex::console::error::{ErrorBody, ErrorClass};
use hex::console::gate::input::{self as gate_input, Clock, Link};
use hex::console::gate::{heads as gate_heads, latch as gate_latch};
use hex::console::http::{self, Credentials};
use hex::console::inbox::InboxFilter;
use hex::console::model::{Credential, InboxItem, InboxKind};
use hex::console::{Config, ConsoleState};
use hex::gate::proto::Client;
use hex::gate::trust::Watch;
use hex::queue::answer::TrustFiles;
use hex::queue::fold;
use hex::queue::store::{self, Stored};
use hex::queue::types::{
    Artifact, Class, Credential as AnswerCredential, EventKind, Kind, QuestionOption, State,
    Surface,
};
use hex::rundir::RunDir;
use hex::ulid;
use hex_testkit::gate::{
    AuditChain, ConsentSpec, Forger, GateEnv, InputSpec, TYPE_CONSENT, TYPE_INPUT, now_secs,
    sha256_hex,
};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const SESSION: &str = "s-1";

/// A change a test makes to a click's body before it is signed.
type Edit = dyn Fn(&mut ConsentSpec);
/// How a test turns a click's body into the envelope it sends.
type Sign<'a> = Box<dyn Fn(&ConsentSpec) -> Vec<u8> + 'a>;

// --- small helpers --------------------------------------------------------------------

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

/// A nonce no other click of this process uses.
fn fresh_nonce() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&COUNTER.fetch_add(1, Ordering::SeqCst).to_be_bytes());
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

// --- the session under test -----------------------------------------------------------

/// The runtime that serves the console; dropping it stops the server.
struct Live {
    runtime: Option<tokio::runtime::Runtime>,
    cancel: CancellationToken,
    _server: JoinHandle<std::io::Result<()>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// What outlives a session server: the repository, the gate's files and the
/// daemon's audit log.
struct World {
    fix: LoopFix,
    env: GateEnv,
    forger: Forger,
    audit: Mutex<AuditChain>,
}

impl World {
    /// A repository, a trusted and pinned daemon key and an empty log. With
    /// `reset`, an older key was revoked by the reset that made this one.
    fn new(reset: bool) -> Arc<Self> {
        let fix = LoopFix::new();
        fix.session(&[("queue", json!(1))]);
        let forger = Forger::new("daemon");
        let env = must(GateEnv::new(), "the gate environment");
        if reset {
            let old = Forger::new("old");
            let chain = Forger::trust_file(&[&old, &forger]);
            must(fs::write(env.trust_path(), chain.to_string()), "trust");
            must(
                fs::write(env.pin_path(), forger.pin_file(2, "key_reset").to_string()),
                "pin",
            );
        } else {
            must(forger.install(&env), "the trust and the pin");
        }
        Arc::new(Self {
            fix,
            env,
            forger,
            audit: Mutex::new(AuditChain::new()),
        })
    }

    fn chain(&self) -> std::sync::MutexGuard<'_, AuditChain> {
        self.audit.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn common(&self) -> PathBuf {
        self.fix.common_dir()
    }

    /// Rewrites the trust file and the pin as a reset to `new` would.
    fn reset_to(&self, new: &Forger) {
        let chain = Forger::trust_file(&[&self.forger, new]);
        must(fs::write(self.env.trust_path(), chain.to_string()), "trust");
        must(
            fs::write(
                self.env.pin_path(),
                new.pin_file(2, "key_reset").to_string(),
            ),
            "pin",
        );
    }

    /// Puts the first key's trust file and pin back.
    fn restore(&self) {
        must(
            fs::write(
                self.env.trust_path(),
                Forger::trust_file(&[&self.forger]).to_string(),
            ),
            "trust",
        );
        must(
            fs::write(
                self.env.pin_path(),
                self.forger.pin_file(1, "first_run").to_string(),
            ),
            "pin",
        );
    }
}

struct Opts {
    bound: bool,
    read_only: bool,
}

impl Opts {
    const fn new() -> Self {
        Self {
            bound: true,
            read_only: false,
        }
    }
}

struct Fx {
    world: Arc<World>,
    state: Arc<ConsoleState>,
    secret: String,
    clock: Arc<AtomicU64>,
    port: u16,
    _live: Live,
}

fn clock_of(seconds: &Arc<AtomicU64>) -> Clock {
    let seconds = Arc::clone(seconds);
    Arc::new(move || UNIX_EPOCH + Duration::from_secs(seconds.load(Ordering::SeqCst)))
}

fn fx() -> Fx {
    boot(&World::new(false), &Opts::new())
}

/// A session server over `world`, as one process start brings it up: a fresh
/// server id and epoch, a new nonce store, the trust files read now.
fn boot(world: &Arc<World>, opts: &Opts) -> Fx {
    let mut config = Config::new(world.fix.root(), world.common());
    config.read_only = opts.read_only;
    let state = Arc::new(ConsoleState::new(config));
    if opts.bound {
        state.session.set_session(SESSION, true);
    }
    let runtime = must(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build(),
        "a runtime",
    );
    let listener = must(runtime.block_on(http::bind(&state)), "the listener binds");
    let port = state.port();
    let cancel = CancellationToken::new();
    let server = runtime.spawn(http::serve(
        listener,
        Arc::clone(&state),
        Arc::new(Credentials::new()),
        cancel.clone(),
    ));
    let secret = format!("{}{}", ulid::next(), ulid::next());
    let clock = Arc::new(AtomicU64::new(now_secs()));
    let watch = must(
        Watch::start(
            &world.env.trust_path(),
            &world.env.pin_path(),
            Instant::now(),
        ),
        "the watch starts",
    );
    let client = Client {
        name: "claude".to_owned(),
        version: "2.1.0".to_owned(),
    };
    gate_input::arm(
        &state,
        Link::new(&secret, watch, client).with_clock(clock_of(&clock)),
    );
    Fx {
        world: Arc::clone(world),
        state,
        secret,
        clock,
        port,
        _live: Live {
            runtime: Some(runtime),
            cancel,
            _server: server,
        },
    }
}

// --- requests -------------------------------------------------------------------------

struct Reply {
    status: u16,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        must(serde_json::from_slice(&self.body), "a JSON body")
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn call(url: &str, secret: &str, body: Vec<u8>) -> Reply {
    block_on(async {
        let response = must(
            http_client()
                .request(Method::POST, url)
                .bearer_auth(secret)
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .body(body)
                .send()
                .await,
            "the request is answered",
        );
        let status = response.status().as_u16();
        let body = must(response.bytes().await, "the body reads").to_vec();
        Reply { status, body }
    })
}

/// `{"envelope": <as signed>, "note": ...}` with the envelope's exact bytes.
fn consent_body(envelope: &[u8], note: Option<&str>) -> Vec<u8> {
    let mut body = br#"{"envelope":"#.to_vec();
    body.extend_from_slice(envelope);
    if let Some(note) = note {
        body.extend_from_slice(br#","note":"#);
        body.extend_from_slice(must(serde_json::to_string(note), "a note").as_bytes());
    }
    body.push(b'}');
    body
}

fn consent_question() -> hex::queue::types::Question {
    let mut question = sample_question(&ulid::record_id());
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

impl Fx {
    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/gate/v1/consent", self.port)
    }

    fn post(&self, body: Vec<u8>) -> Reply {
        call(&self.url(), &self.secret, body)
    }

    fn now(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }

    fn advance(&self, seconds: u64) {
        self.clock.fetch_add(seconds, Ordering::SeqCst);
    }

    fn server_id(&self) -> &str {
        &self.state.config.server_id
    }

    fn epoch(&self) -> &str {
        &self.state.config.epoch
    }

    fn files(&self) -> TrustFiles {
        TrustFiles::new(self.world.env.trust_path(), self.world.env.pin_path())
    }

    // --- records ---

    /// Raises an open one-way consent record and returns its id.
    fn raise(&self) -> String {
        let question = consent_question();
        self.world.fix.write_question(&question);
        question.id
    }

    fn raise_two_way(&self) -> String {
        let question = sample_question(&ulid::record_id());
        self.world.fix.write_question(&question);
        question.id
    }

    fn record_dir(&self, id: &str) -> PathBuf {
        self.world.common().join("hex").join("queue").join(id)
    }

    fn question_bytes(&self, id: &str) -> Option<Vec<u8>> {
        fs::read(self.record_dir(id).join("question.json")).ok()
    }

    fn envelope_file(&self, id: &str) -> PathBuf {
        self.world
            .common()
            .join("hex")
            .join("consent")
            .join(format!("{id}.json"))
    }

    fn stored(&self, id: &str) -> Stored {
        let all = must(store::read_all(&self.world.common()), "the queue reads");
        some(
            all.into_iter().find(|stored| stored.question.id == id),
            "the record exists",
        )
    }

    /// The folded state, with signed answers proved against the trust files.
    fn state_of(&self, id: &str) -> State {
        let queue = some(
            must(
                store::read_queue_with(&self.world.common(), Some(&self.files())),
                "the queue reads",
            ),
            "a queue",
        );
        let folded = must(fold::fold_all(&queue.records, &fold::now()), "the fold");
        some(
            folded.into_iter().find(|view| view.question.id == id),
            "the record folds",
        )
        .state
    }

    fn items(&self) -> Vec<InboxItem> {
        must(
            self.state.inbox.list(&InboxFilter {
                state: None,
                limit: 100,
                cursor: None,
            }),
            "the inbox lists",
        )
        .items
    }

    fn head_file(&self) -> PathBuf {
        self.world
            .common()
            .join("hex")
            .join("console")
            .join("gate-head.json")
    }

    // --- clicks ---

    /// The body of a click on `option` of `decision`, bound to this session
    /// and signed over the question's exact bytes; its audit position is the
    /// next line of the log.
    fn spec(&self, decision: &str, option: &str) -> ConsentSpec {
        let mut spec = ConsentSpec::new(&format!("c{}", ulid::next()), decision, option);
        spec.subject_sha256 = sha256_hex(
            &self
                .question_bytes(decision)
                .unwrap_or_else(|| decision.as_bytes().to_vec()),
        );
        SESSION.clone_into(&mut spec.session_id);
        self.server_id().clone_into(&mut spec.server_id);
        self.epoch().clone_into(&mut spec.epoch);
        spec.repo_id = sha256_hex(self.world.common().to_string_lossy().as_bytes());
        ".".clone_into(&mut spec.worktree);
        spec.nonce = fresh_nonce();
        spec.iat = self.now();
        spec.exp = spec.iat + 60;
        spec.shown_at = spec.iat.saturating_sub(5);
        self.position(&mut spec);
        spec
    }

    /// Points `spec` at the next line of the log.
    fn position(&self, spec: &mut ConsentSpec) {
        let chain = self.world.chain();
        spec.audit_seq = u64::try_from(chain.len() + 1).unwrap_or(u64::MAX);
        spec.audit_prev = chain.prev_hash();
    }

    /// Appends the `consent` entry the daemon writes for `envelope`, then
    /// writes the log.
    fn log(&self, spec: &ConsentSpec, envelope: &[u8]) {
        let mut chain = self.world.chain();
        chain.append(
            "consent",
            &json!({
                "record_id": spec.record_id,
                "decision_id": spec.decision_id,
                "server_id": spec.server_id,
                "subject_sha256": spec.subject_sha256,
                "option": spec.option,
                "pairing": spec.pairing,
                "nonce": spec.nonce,
                "envelope_sha256": sha256_hex(envelope),
                "dwell_ms": 4200,
                "outcome": "signed",
            }),
        );
        must(chain.write(&self.world.env), "the log is written");
    }

    /// Fills the log with `count` lines of another event.
    fn pad(&self, count: usize) {
        let mut chain = self.world.chain();
        for _ in 0..count {
            chain.append(
                "start",
                &json!({"version": "0.1.0", "kid": self.world.forger.kid()}),
            );
        }
        must(chain.write(&self.world.env), "the log is written");
    }

    /// `(seq, head)` of the log as it stands.
    fn chain_head(&self) -> (u64, String) {
        self.world.chain().head()
    }

    /// Signs `spec` as `sign` makes an envelope of it, and logs the entry the
    /// daemon would have written before it sent the envelope.
    fn seal_as(&self, spec: &ConsentSpec, sign: &dyn Fn(&ConsentSpec) -> Vec<u8>) -> Vec<u8> {
        let envelope = sign(spec);
        self.log(spec, &envelope);
        envelope
    }

    /// An honest envelope: signed by the daemon's key and logged.
    fn seal(&self, spec: &ConsentSpec) -> Vec<u8> {
        self.seal_as(spec, &|spec| self.world.forger.consent(spec))
    }

    /// One honest click, signed, logged and delivered.
    fn click(&self, decision: &str, option: &str) -> (Reply, Vec<u8>) {
        let envelope = self.seal(&self.spec(decision, option));
        let reply = self.post(consent_body(&envelope, None));
        (reply, envelope)
    }

    /// An envelope body of `spec` as JSON, for a test that breaks the body.
    fn body_of(&self, spec: &ConsentSpec) -> Value {
        spec.body(self.world.forger.kid())
    }

    fn sign_json(&self, payload_type: &str, body: &Value) -> Vec<u8> {
        self.world.forger.sign_json(payload_type, body)
    }

    // --- verdicts ---

    /// Nothing of `decision` was stored, answered or announced.
    fn assert_untouched(&self, decision: &str) {
        assert!(
            !self.envelope_file(decision).exists(),
            "no envelope is stored for a refused receipt"
        );
        assert!(self.stored(decision).answer.is_none(), "no answer");
        assert!(self.items().is_empty(), "no inbox item");
    }
}

fn assert_applied(reply: &Reply) {
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(reply.json(), json!({"outcome": "applied"}));
}

/// The reply refuses with `slug`: a 200 verdict `refused` that names it.
fn assert_refused(reply: &Reply, slug: &str) {
    assert_eq!(reply.status, 200, "{slug}: {}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"outcome": "refused", "reason": slug}),
        "{slug}"
    );
}

/// The reply is a verdict `applied`.
fn is_applied(reply: &Reply) -> bool {
    reply.status == 200 && reply.json() == json!({"outcome": "applied"})
}

/// The reply is an error of `class` and answers no verdict.
fn assert_error(reply: &Reply, class: ErrorClass) {
    assert_eq!(reply.status, class.http_status(), "{}", reply.text());
    let body: ErrorBody = must(serde_json::from_slice(&reply.body), "an error body");
    assert_eq!(body.error.class, class);
}

// --- the receipt ----------------------------------------------------------------------

mod consent_receipt {
    use super::*;

    /// A valid envelope is stored whole, then answered with credential `signed`, the gate
    /// origin and the envelope's reference, and announced to the agent through the inbox.
    #[test]
    fn a_valid_consent_is_stored_then_answered_and_announced() {
        let fx = fx();
        let id = fx.raise();
        fx.pad(2);
        let (reply, envelope) = fx.click(&id, "a");
        assert_applied(&reply);

        assert_eq!(
            must(fs::read(fx.envelope_file(&id)), "the envelope file"),
            envelope,
            "the envelope is kept as received"
        );
        let answer = some(fx.stored(&id).answer, "an answer");
        assert_eq!(answer.credential, AnswerCredential::Signed);
        assert_eq!(answer.option, "a");
        assert_eq!(answer.note, None);
        let signature = some(answer.signature, "a signature reference");
        assert_eq!(signature.payload_type, TYPE_CONSENT);
        assert_eq!(signature.kid, fx.world.forger.kid());
        assert_eq!(signature.record_id, id);
        assert_eq!(signature.envelope_sha256, sha256_hex(&envelope));
        assert_eq!(answer.origin.surface, Surface::Gate);
        assert_eq!(answer.origin.server_id.as_deref(), Some(fx.server_id()));
        assert_eq!(answer.origin.epoch.as_deref(), Some(fx.epoch()));
        assert_eq!(fx.state_of(&id), State::Answered, "the fold counts it");

        let items = fx.items();
        let [item] = items.as_slice() else {
            panic!("one inbox item, got {items:?}");
        };
        assert_eq!(item.kind, InboxKind::DecisionAnswer);
        assert_eq!(item.credential, Credential::Signed);
        assert_eq!(item.decision.as_deref(), Some(id.as_str()));
        assert_eq!(item.proposal, None);
    }

    #[cfg(unix)]
    #[test]
    fn the_envelope_file_is_private_in_a_private_directory() {
        use std::os::unix::fs::PermissionsExt;
        let fx = fx();
        let id = fx.raise();
        assert_applied(&fx.click(&id, "a").0);
        let mode = |path: &std::path::Path| {
            must(fs::metadata(path), "metadata").permissions().mode() & 0o777
        };
        assert_eq!(mode(&fx.envelope_file(&id)), 0o600);
        assert_eq!(
            mode(some(fx.envelope_file(&id).parent(), "a parent")),
            0o700
        );
    }

    /// An inbox item that cannot be written after the decision was answered does not undo the
    /// answer: the receipt still applies.
    #[test]
    fn a_failed_announcement_still_applies_the_answered_decision() {
        let fx = fx();
        let id = fx.raise();
        let spec = fx.spec(&id, "a");
        let envelope = fx.seal(&spec);
        // Wherever the inbox files the item, an unreadable one of its name is there.
        let common = fx.world.common();
        for dir in [
            hex::console::paths::inbox_dir(&common, SESSION),
            hex::console::paths::inbox_unbound_dir(&common, fx.server_id()),
        ] {
            let dir = must(dir, "an inbox directory");
            must(fs::create_dir_all(&dir), "the inbox directory exists");
            must(
                fs::write(dir.join(format!("{}.json", spec.record_id)), b"not json"),
                "an unreadable item",
            );
        }
        assert_applied(&fx.post(consent_body(&envelope, None)));
        assert_eq!(
            fx.state_of(&id),
            State::Answered,
            "the decision is answered"
        );
    }

    /// A body is read up to 24 KiB, the 16 KiB frame cap plus the signed envelope's room.
    #[test]
    fn the_body_cap_leaves_room_for_the_envelope() {
        let fx = fx();
        let id = fx.raise();
        let envelope = fx.seal(&fx.spec(&id, "a"));
        let mut over = consent_body(&envelope, None);
        over.resize(24 * 1024 + 1, b' ');
        assert_eq!(fx.post(over).status, 413, "over the cap");
        let mut within = consent_body(&envelope, None);
        within.resize(20 * 1024, b' ');
        assert_applied(&fx.post(within));
    }

    /// Signed answers are accepted for a two-way decision as well (0031 C-3103).
    #[test]
    fn a_two_way_decision_takes_a_signed_answer() {
        let fx = fx();
        let id = fx.raise_two_way();
        assert_applied(&fx.click(&id, "b").0);
        let answer = some(fx.stored(&id).answer, "an answer");
        assert_eq!(answer.credential, AnswerCredential::Signed);
        assert_eq!(answer.option, "b");
    }

    /// The note travels as data: its hash is in the envelope, the text in the request.
    #[test]
    fn the_note_binds_by_its_hash() {
        let fx = fx();
        let id = fx.raise();
        let note = "ship it, with the changelog entry";

        // Every refusal spends its envelope's nonce, so each attempt signs its own.
        let hashed = || {
            let mut spec = fx.spec(&id, "a");
            spec.note_sha256 = Some(sha256_hex(note.as_bytes()));
            fx.seal(&spec)
        };
        assert_refused(&fx.post(consent_body(&hashed(), None)), "note_mismatch");
        assert_refused(
            &fx.post(consent_body(&hashed(), Some("another note"))),
            "note_mismatch",
        );
        fx.assert_untouched(&id);

        let bare = fx.seal(&fx.spec(&id, "a"));
        assert_refused(&fx.post(consent_body(&bare, Some(note))), "note_mismatch");
        fx.assert_untouched(&id);

        assert_applied(&fx.post(consent_body(&hashed(), Some(note))));
        assert_eq!(
            fx.stored(&id).answer.and_then(|a| a.note).as_deref(),
            Some(note)
        );
    }

    /// A wrong `server_id`, `epoch`, `session_id` or `decision_id` is `binding_mismatch`, and
    /// the refusals leave a later valid envelope free to apply.
    #[test]
    fn binding_mismatch_per_field() {
        let fx = fx();
        let id = fx.raise();
        let edits: [(&str, &Edit); 4] = [
            ("server_id", &|spec| {
                "another-server".clone_into(&mut spec.server_id);
            }),
            ("epoch", &|spec| spec.epoch = ulid::next()),
            ("session_id", &|spec| {
                "s-other".clone_into(&mut spec.session_id);
            }),
            ("decision_id", &|spec| spec.decision_id = ulid::record_id()),
        ];
        for (field, edit) in edits {
            let mut spec = fx.spec(&id, "a");
            edit(&mut spec);
            let reply = fx.post(consent_body(&fx.seal(&spec), None));
            assert_refused(&reply, "binding_mismatch");
            fx.assert_untouched(&id);
            assert!(!fx.envelope_file(&spec.decision_id).exists(), "{field}");
        }
        assert_applied(&fx.click(&id, "a").0);
    }

    /// The first envelope is the answer. A second one, with a fresh nonce and a valid log
    /// entry, is `replay`, and so is the first one sent again; the stored envelope stays.
    #[test]
    fn second_envelope_refused_replay() {
        let fx = fx();
        let id = fx.raise();
        let (reply, first) = fx.click(&id, "a");
        assert_applied(&reply);

        let second = fx.seal(&fx.spec(&id, "b"));
        assert_refused(&fx.post(consent_body(&second, None)), "replay");
        assert_refused(&fx.post(consent_body(&first, None)), "replay");

        assert_eq!(must(fs::read(fx.envelope_file(&id)), "the file"), first);
        let answer = some(fx.stored(&id).answer, "the first answer stands");
        assert_eq!(answer.option, "a");
        assert_eq!(
            some(answer.signature, "a reference").envelope_sha256,
            sha256_hex(&first)
        );
        assert_eq!(fx.items().len(), 1, "one announcement");
    }

    /// An answer the fold no longer counts (its key was revoked by a reset) leaves the
    /// decision `parked`, and a fresh envelope of the new key answers it; once that answer
    /// counts, the next envelope is `replay` again.
    #[test]
    fn a_decision_folded_back_to_parked_takes_a_fresh_consent() {
        let fx = fx();
        let id = fx.raise();
        let (reply, first) = fx.click(&id, "a");
        assert_applied(&reply);
        assert_eq!(fx.state_of(&id), State::Answered);

        let next = Forger::new("next");
        fx.world.reset_to(&next);
        let restarted = boot(&fx.world, &Opts::new());
        assert_eq!(
            restarted.state_of(&id),
            State::Parked,
            "the old key no longer proves it"
        );
        assert!(
            restarted.stored(&id).answer.is_some(),
            "the old answer is still on file"
        );

        let fresh = restarted.seal_as(&restarted.spec(&id, "b"), &|spec| next.consent(spec));
        assert_applied(&restarted.post(consent_body(&fresh, None)));
        assert_eq!(restarted.state_of(&id), State::Answered);
        let answer = some(restarted.stored(&id).answer, "the fresh answer");
        assert_eq!(answer.option, "b");
        assert_eq!(
            some(answer.signature, "a reference").envelope_sha256,
            sha256_hex(&fresh)
        );
        assert_ne!(sha256_hex(&first), sha256_hex(&fresh));

        let third = restarted.seal_as(&restarted.spec(&id, "a"), &|spec| next.consent(spec));
        assert_refused(&restarted.post(consent_body(&third, None)), "replay");
        assert_eq!(some(restarted.stored(&id).answer, "the answer").option, "b");
    }

    /// An envelope signed over other `question.json` bytes is `stale`.
    #[test]
    fn changed_question_bytes_refused_stale() {
        let fx = fx();
        let id = fx.raise();
        let mut bytes = some(fx.question_bytes(&id), "the question");
        let last = some(bytes.last_mut(), "a byte");
        *last ^= 1;
        let mut spec = fx.spec(&id, "a");
        spec.subject_sha256 = sha256_hex(&bytes);
        let reply = fx.post(consent_body(&fx.seal(&spec), None));
        assert_refused(&reply, "stale");
        fx.assert_untouched(&id);
    }

    /// A withdrawn, applied or superseded record is `not_open`.
    #[test]
    fn terminal_record_refused_not_open() {
        let fx = fx();
        let withdrawn = fx.raise();
        fx.world
            .fix
            .append_event(&sample_event(&withdrawn, EventKind::Withdrawn, json!({})));
        let applied = fx.raise();
        fx.world.fix.append_event(&sample_event(
            &applied,
            EventKind::Applied,
            json!({"outcome": "confirmed"}),
        ));
        let old = fx.raise();
        let mut newer = consent_question();
        newer.supersedes = Some(old.clone());
        fx.world.fix.write_question(&newer);

        for id in [&withdrawn, &applied, &old] {
            let reply = fx.click(id, "a").0;
            assert_refused(&reply, "not_open");
            assert!(!fx.envelope_file(id).exists(), "nothing stored for {id}");
            assert!(fx.stored(id).answer.is_none());
        }
        assert!(fx.items().is_empty(), "nothing was announced");
    }

    /// The envelope is stored before the answer is written. An option the record does not
    /// list passes every receipt check and is refused by the queue, leaving the stored
    /// envelope without an answer: what a crash between the two leaves.
    #[test]
    fn the_envelope_is_stored_before_the_queue_answers() {
        let fx = fx();
        let id = fx.raise();
        let envelope = fx.seal(&fx.spec(&id, "z"));
        let reply = fx.post(consent_body(&envelope, None));
        assert_refused(&reply, "answer_refused");
        assert_eq!(
            must(fs::read(fx.envelope_file(&id)), "the stored file"),
            envelope
        );
        assert!(fx.stored(&id).answer.is_none(), "no answer was written");
        assert!(fx.items().is_empty(), "nothing was announced");
    }

    /// A stored envelope without an answer is a crashed receipt's: the next one replaces it.
    #[test]
    fn a_crashed_receipt_is_replaced() {
        let fx = fx();
        let id = fx.raise();
        let crashed = fx.seal(&fx.spec(&id, "z"));
        assert_refused(&fx.post(consent_body(&crashed, None)), "answer_refused");
        assert_eq!(
            must(fs::read(fx.envelope_file(&id)), "the leftover"),
            crashed
        );

        let (reply, next) = fx.click(&id, "a");
        assert_applied(&reply);
        assert_eq!(must(fs::read(fx.envelope_file(&id)), "the file"), next);
        let answer = some(fx.stored(&id).answer, "an answer");
        assert_eq!(
            some(answer.signature, "a reference").envelope_sha256,
            sha256_hex(&next)
        );
    }

    /// A leftover that is not even an envelope is replaced as well.
    #[test]
    fn a_leftover_of_any_bytes_is_replaced() {
        let fx = fx();
        let id = fx.raise();
        let run = must(RunDir::open(&fx.world.common(), true), "the run directory");
        must(
            run.replace(&["consent"], &format!("{id}.json"), b"half an envelope"),
            "the leftover",
        );
        let (reply, envelope) = fx.click(&id, "a");
        assert_applied(&reply);
        assert_eq!(must(fs::read(fx.envelope_file(&id)), "the file"), envelope);
    }

    /// Receipts for one record run one at a time: of several envelopes sent together one
    /// applies, the others are `replay`, and the stored envelope is the one the answer cites.
    #[test]
    fn two_receipts_for_one_record_are_serialised() {
        let fx = fx();
        let id = fx.raise();
        let envelopes: Vec<Vec<u8>> = (0..6).map(|_| fx.seal(&fx.spec(&id, "a"))).collect();
        let barrier = Barrier::new(envelopes.len());
        let (url, secret) = (fx.url(), fx.secret.clone());
        let replies: Vec<Reply> = std::thread::scope(|scope| {
            let workers: Vec<_> = envelopes
                .iter()
                .map(|envelope| {
                    let (barrier, url, secret) = (&barrier, &url, &secret);
                    scope.spawn(move || {
                        barrier.wait();
                        call(url, secret, consent_body(envelope, None))
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| must(worker.join().map_err(|_| "a worker panicked"), "a join"))
                .collect()
        });
        let applied = replies.iter().filter(|reply| is_applied(reply)).count();
        assert_eq!(applied, 1, "exactly one applies");
        for reply in replies.iter().filter(|reply| !is_applied(reply)) {
            assert_refused(reply, "replay");
        }
        let stored = must(fs::read(fx.envelope_file(&id)), "the envelope file");
        let answer = some(fx.stored(&id).answer, "an answer");
        assert_eq!(
            some(answer.signature, "a reference").envelope_sha256,
            sha256_hex(&stored),
            "the answer cites the envelope that is stored"
        );
        assert!(envelopes.contains(&stored));
        assert_eq!(fx.items().len(), 1);
        assert_eq!(fx.state_of(&id), State::Answered);
    }

    /// An envelope of the relay type is refused on the consent route.
    #[test]
    fn a_relay_envelope_on_the_consent_route_is_refused() {
        let fx = fx();
        let id = fx.raise();
        let mut input = InputSpec::new(fx.server_id(), fx.epoch(), SESSION, "act-1");
        input.iat = fx.now();
        input.exp = input.iat + 60;
        let relay = fx.seal_as(&fx.spec(&id, "a"), &|_| fx.world.forger.input(&input));
        assert_refused(&fx.post(consent_body(&relay, None)), "wrong_type");

        let spec = fx.spec(&id, "a");
        let retyped = fx.seal_as(&spec, &|spec| fx.sign_json(TYPE_INPUT, &fx.body_of(spec)));
        assert_refused(&fx.post(consent_body(&retyped, None)), "wrong_type");
        fx.assert_untouched(&id);
    }

    /// One slug per failure of `gate::verify` on this route; each leaves nothing stored and
    /// burns nothing, so an honest envelope still applies afterwards.
    #[test]
    fn every_verify_refusal_answers_policy_with_its_slug() {
        let fx = boot(&World::new(true), &Opts::new());
        let id = fx.raise();
        let kid = fx.world.forger.kid().to_owned();
        let broken: [(&str, Sign<'_>); 8] = [
            (
                "expired",
                Box::new(|spec| {
                    let mut late = spec.clone();
                    late.iat -= 120;
                    late.exp -= 120;
                    fx.world.forger.consent(&late)
                }),
            ),
            (
                "bad_signature",
                Box::new(|spec| {
                    let mut parts = fx
                        .world
                        .forger
                        .parts(TYPE_CONSENT, spec.body(&kid).to_string().as_bytes());
                    if let Some(first) = parts.sig.first_mut() {
                        *first ^= 1;
                    }
                    parts.to_bytes()
                }),
            ),
            (
                "malformed",
                Box::new(|spec| {
                    let mut body = spec.body(&kid);
                    body["extra"] = json!(1);
                    fx.sign_json(TYPE_CONSENT, &body)
                }),
            ),
            ("malformed", Box::new(|_| br#"{"nope":true}"#.to_vec())),
            (
                "unsupported_version",
                Box::new(|spec| {
                    let mut body = spec.body(&kid);
                    body["v"] = json!(2);
                    fx.sign_json(TYPE_CONSENT, &body)
                }),
            ),
            (
                "untrusted_key",
                Box::new(|spec| Forger::new("stranger").consent(spec)),
            ),
            (
                "revoked_key",
                Box::new(|spec| Forger::new("old").consent(spec)),
            ),
            (
                "wrong_type",
                Box::new(|spec| fx.sign_json(TYPE_INPUT, &spec.body(&kid))),
            ),
        ];
        for (slug, sign) in &broken {
            let envelope = fx.seal_as(&fx.spec(&id, "a"), sign.as_ref());
            assert_refused(&fx.post(consent_body(&envelope, None)), slug);
            fx.assert_untouched(&id);
        }
        assert_applied(&fx.click(&id, "a").0);
    }

    /// A key that is in no trust file signed this envelope: it is refused, whatever the log
    /// and the record say.
    #[test]
    fn an_envelope_signed_by_an_unpinned_key_is_refused() {
        let fx = fx();
        let id = fx.raise();
        let stranger = Forger::new("unpinned");
        let envelope = fx.seal_as(&fx.spec(&id, "a"), &|spec| stranger.consent(spec));
        assert_refused(&fx.post(consent_body(&envelope, None)), "untrusted_key");
        fx.assert_untouched(&id);
    }

    /// The trust file is read again at receipt: once gone, nothing verifies.
    #[test]
    fn a_missing_trust_file_refuses_trust_missing() {
        let fx = fx();
        let id = fx.raise();
        let other = fx.raise();
        assert_applied(&fx.click(&id, "a").0);
        must(
            fs::remove_file(fx.world.env.trust_path()),
            "the trust file goes",
        );
        fx.advance(2);
        let reply = fx.click(&other, "a").0;
        assert_refused(&reply, "trust_missing");
        assert!(fx.stored(&other).answer.is_none());
    }

    /// Presence `uv` is reserved: a receipt that meets it refuses `unsupported_version`.
    #[test]
    fn a_uv_presence_is_refused_unsupported_version() {
        let fx = fx();
        let id = fx.raise();
        let envelope = fx.seal_as(&fx.spec(&id, "a"), &|spec| {
            let mut body = fx.body_of(spec);
            body["presence"] = json!("uv");
            fx.sign_json(TYPE_CONSENT, &body)
        });
        assert_refused(
            &fx.post(consent_body(&envelope, None)),
            "unsupported_version",
        );
        fx.assert_untouched(&id);
    }

    /// A body that is not `{envelope, note?}`, or that repeats a key, is `malformed`.
    #[test]
    fn a_malformed_request_is_refused() {
        let fx = fx();
        let id = fx.raise();
        let envelope = fx.seal(&fx.spec(&id, "a"));
        let text = must(String::from_utf8(envelope.clone()), "utf-8");
        let bodies: [Vec<u8>; 5] = [
            b"not json".to_vec(),
            b"{}".to_vec(),
            format!(r#"{{"envelope":{text},"extra":1}}"#).into_bytes(),
            format!(r#"{{"envelope":{text},"envelope":{text}}}"#).into_bytes(),
            br#"{"envelope":"a string, not an envelope"}"#.to_vec(),
        ];
        for body in bodies {
            assert_refused(&fx.post(body), "malformed");
            fx.assert_untouched(&id);
        }
        assert_applied(&fx.post(consent_body(&envelope, None)));
    }

    /// A session that has no id yet cannot bind an envelope to it: nothing applies.
    #[test]
    fn an_unbound_session_applies_nothing() {
        let world = World::new(false);
        let fx = boot(
            &world,
            &Opts {
                bound: false,
                ..Opts::new()
            },
        );
        let id = fx.raise();
        let reply = fx.click(&id, "a").0;
        assert_error(&reply, ErrorClass::Unavailable);
        fx.assert_untouched(&id);
        fx.state.session.set_session(SESSION, true);
        assert_applied(&fx.click(&id, "a").0);
    }

    /// The checks run in the recorded order: an envelope broken in two ways is refused for the
    /// earlier one.
    #[test]
    fn the_checks_run_in_the_recorded_order() {
        let fx = fx();
        let stale_bytes = |id: &str| {
            let mut bytes = some(fx.question_bytes(id), "the question");
            let last = some(bytes.last_mut(), "a byte");
            *last ^= 1;
            sha256_hex(&bytes)
        };
        let post =
            |spec: &ConsentSpec, note: Option<&str>| fx.post(consent_body(&fx.seal(spec), note));

        // verify before the bindings: expired, for a decision that does not exist.
        let mut spec = fx.spec(&ulid::record_id(), "a");
        spec.iat -= 120;
        spec.exp -= 120;
        assert_refused(&post(&spec, None), "expired");

        // the bindings before the nonce: the nonce of an applied click, a decision that does not exist.
        let spent = fx.raise();
        let first = fx.spec(&spent, "a");
        assert_applied(&post(&first, None));
        let mut spec = fx.spec(&ulid::record_id(), "a");
        spec.nonce.clone_from(&first.nonce);
        assert_refused(&post(&spec, None), "binding_mismatch");

        // the nonce before the note: a spent nonce on an open record, a note hash that fits no note.
        let open = fx.raise();
        let mut spec = fx.spec(&open, "a");
        spec.nonce.clone_from(&first.nonce);
        spec.note_sha256 = Some(sha256_hex(b"a note"));
        assert_refused(&post(&spec, None), "replay");

        // the note before the subject.
        let mut spec = fx.spec(&open, "a");
        spec.note_sha256 = Some(sha256_hex(b"a note"));
        spec.subject_sha256 = stale_bytes(&open);
        assert_refused(&post(&spec, None), "note_mismatch");

        // the subject before the record's state.
        let withdrawn = fx.raise();
        fx.world
            .fix
            .append_event(&sample_event(&withdrawn, EventKind::Withdrawn, json!({})));
        let mut spec = fx.spec(&withdrawn, "a");
        spec.subject_sha256 = stale_bytes(&withdrawn);
        assert_refused(&post(&spec, None), "stale");

        // the record's state before the audit check: withdrawn, and the log has no such entry.
        let spec = fx.spec(&withdrawn, "a");
        let unlogged = fx.world.forger.consent(&spec);
        assert_refused(&fx.post(consent_body(&unlogged, None)), "not_open");

        // and the audit check last: an open record whose entry is absent.
        let spec = fx.spec(&open, "a");
        let unlogged = fx.world.forger.consent(&spec);
        assert_refused(&fx.post(consent_body(&unlogged, None)), "not_logged");

        assert_eq!(fx.items().len(), 1, "only the first click announced");
        assert!(fx.stored(&open).answer.is_none());
    }
}

// --- the audit check and the heads ----------------------------------------------------

mod audit {
    use super::*;

    /// An envelope whose log line is not there, or says something else, is `not_logged`.
    #[test]
    fn envelope_without_entry_refused_not_logged() {
        let fx = fx();
        let id = fx.raise();
        fx.pad(3);

        // The log ends before the position the envelope names.
        let spec = fx.spec(&id, "a");
        let ahead = fx.world.forger.consent(&spec);
        assert_refused(&fx.post(consent_body(&ahead, None)), "not_logged");

        // The line is there and is another event.
        let spec = fx.spec(&id, "a");
        let envelope = fx.world.forger.consent(&spec);
        fx.pad(1);
        assert_refused(&fx.post(consent_body(&envelope, None)), "not_logged");

        // The line is a consent entry for another envelope of the same click.
        let spec = fx.spec(&id, "a");
        let envelope = fx.world.forger.consent(&spec);
        let other = fx.world.forger.consent(&ConsentSpec {
            option: "b".into(),
            ..spec.clone()
        });
        fx.log(&spec, &other);
        assert_refused(&fx.post(consent_body(&envelope, None)), "not_logged");

        // The line carries the envelope's hash and another nonce.
        let spec = fx.spec(&id, "a");
        let envelope = fx.world.forger.consent(&spec);
        fx.log(
            &ConsentSpec {
                nonce: fresh_nonce(),
                ..spec.clone()
            },
            &envelope,
        );
        assert_refused(&fx.post(consent_body(&envelope, None)), "not_logged");

        fx.assert_untouched(&id);
        assert_applied(&fx.click(&id, "a").0);
    }

    /// With no log to read, nothing applies.
    #[test]
    fn a_missing_log_applies_nothing() {
        let fx = fx();
        let first = fx.raise();
        assert_applied(&fx.click(&first, "a").0);
        let id = fx.raise();
        let envelope = fx.seal(&fx.spec(&id, "a"));
        must(fs::remove_file(fx.world.env.audit_path()), "the log goes");
        let reply = fx.post(consent_body(&envelope, None));
        assert_refused(&reply, "not_logged");
        assert!(!fx.envelope_file(&id).exists());
        assert!(fx.stored(&id).answer.is_none());
    }

    /// A line edited at or below the head this session stored, with the chain mended after it,
    /// is `audit_fork`: the log no longer reaches the head the session saw.
    #[test]
    fn edited_line_below_head_refused_audit_fork() {
        for below in [2_u64, 0] {
            let fx = fx();
            let first = fx.raise();
            fx.pad(3);
            assert_applied(&fx.click(&first, "a").0);
            let (seen, head) = fx.chain_head();
            assert_eq!(
                gate_heads::last(&fx.state).ok().flatten().as_deref(),
                Some(head.as_str())
            );

            // A forger rewrites a line at or below the head and re-links the lines after it.
            let line = seen - below;
            {
                let mut chain = fx.world.chain();
                assert!(chain.edit_line(line, |map| {
                    map.insert("ts".to_owned(), json!(1));
                }));
                assert!(chain.rechain_after(line));
                must(chain.write(&fx.world.env), "the rewritten log");
            }
            let second = fx.raise();
            fx.pad(2);
            let (reply, _) = fx.click(&second, "a");
            assert_refused(&reply, "audit_fork");
            assert!(!fx.envelope_file(&second).exists());
            assert!(fx.stored(&second).answer.is_none());
            assert_eq!(
                gate_heads::last(&fx.state).ok().flatten().as_deref(),
                Some(head.as_str()),
                "a refused receipt leaves the head"
            );
            assert_eq!(fx.items().len(), 1);
        }
    }

    /// A line edited between the head and the entry breaks the links the check reads.
    #[test]
    fn a_break_between_the_head_and_the_entry_is_an_audit_fork() {
        let fx = fx();
        let first = fx.raise();
        assert_applied(&fx.click(&first, "a").0);
        fx.pad(4);
        let (seen, _) = fx.chain_head();
        {
            let mut chain = fx.world.chain();
            assert!(chain.edit_line(seen - 1, |map| {
                map.insert("ts".to_owned(), json!(7));
            }));
            must(chain.write(&fx.world.env), "the edited log");
        }
        let second = fx.raise();
        // A mended chain would hide the edit, so the entry follows the line as edited.
        let spec = fx.spec(&second, "a");
        let envelope = fx.world.forger.consent(&spec);
        fx.log(&spec, &envelope);
        assert_refused(&fx.post(consent_body(&envelope, None)), "audit_fork");
        fx.assert_untouched_after_first(&second, &first);
    }

    /// A long, honest stretch of the log between two receipts is read and linked as a whole.
    #[test]
    fn an_honest_gap_between_two_heads_is_read_through() {
        let fx = fx();
        let first = fx.raise();
        assert_applied(&fx.click(&first, "a").0);
        fx.pad(25);
        let second = fx.raise();
        assert_applied(&fx.click(&second, "b").0);
        let (seq, head) = fx.chain_head();
        assert_eq!(
            gate_heads::last(&fx.state).ok().flatten(),
            Some(head.clone())
        );
        let file: Value = must(
            serde_json::from_slice(&must(fs::read(fx.head_file()), "the head file")),
            "the head file parses",
        );
        assert_eq!(file["seq"], json!(seq));
        assert_eq!(file["head"], json!(head));
    }
}

impl Fx {
    /// `decision` is untouched and `answered` still holds its first answer.
    fn assert_untouched_after_first(&self, decision: &str, answered: &str) {
        assert!(!self.envelope_file(decision).exists());
        assert!(self.stored(decision).answer.is_none());
        assert!(self.stored(answered).answer.is_some());
        assert_eq!(self.items().len(), 1);
    }
}

mod heads {
    use super::*;

    #[test]
    fn a_session_that_received_nothing_holds_no_head() {
        let fx = fx();
        assert_eq!(gate_heads::last(&fx.state).ok(), Some(None));
        assert!(!fx.head_file().exists());
    }

    /// The head is the last `(seq, head)` the receipt read, in a private run file that moves
    /// forward with each receipt.
    #[test]
    fn the_head_follows_each_receipt() {
        let fx = fx();
        let mut last_seq = 0;
        for option in ["a", "b"] {
            fx.pad(2);
            let id = fx.raise();
            assert_applied(&fx.click(&id, option).0);
            let (seq, head) = fx.chain_head();
            assert!(seq > last_seq);
            last_seq = seq;
            assert_eq!(
                gate_heads::last(&fx.state).ok().flatten(),
                Some(head.clone())
            );
            let file: Value = must(
                serde_json::from_slice(&must(fs::read(fx.head_file()), "the head file")),
                "the head file parses",
            );
            assert_eq!(file["schema_version"], json!(1));
            assert_eq!(file["seq"], json!(seq));
            assert_eq!(file["head"], json!(head));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = must(fs::metadata(fx.head_file()), "metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    /// A restart keeps the head: a new server over the same repository reads it, and a log that
    /// forked below it is caught by the new process.
    #[test]
    fn the_head_survives_a_restart() {
        let first = fx();
        let id = first.raise();
        first.pad(3);
        assert_applied(&first.click(&id, "a").0);
        let (seen, head) = first.chain_head();

        let again = boot(&first.world, &Opts::new());
        assert_ne!(again.epoch(), first.epoch(), "a new process, a new epoch");
        assert_eq!(
            gate_heads::last(&again.state).ok().flatten(),
            Some(head.clone())
        );

        {
            let mut chain = again.world.chain();
            assert!(chain.edit_line(seen - 1, |map| {
                map.insert("ts".to_owned(), json!(3));
            }));
            assert!(chain.rechain_after(seen - 1));
            must(chain.write(&again.world.env), "the rewritten log");
        }
        let next = again.raise();
        let (reply, _) = again.click(&next, "a");
        assert_refused(&reply, "audit_fork");
        assert_eq!(gate_heads::last(&again.state).ok().flatten(), Some(head));
    }

    /// A head file that cannot be read is no head: the receipt fails closed instead of starting
    /// over, which would let a rewritten log pass.
    #[test]
    fn a_corrupt_head_file_fails_closed() {
        let fx = fx();
        let first = fx.raise();
        assert_applied(&fx.click(&first, "a").0);
        must(
            fs::write(fx.head_file(), b"{ not json"),
            "the head is damaged",
        );
        assert!(gate_heads::last(&fx.state).is_err());
        let second = fx.raise();
        let (reply, _) = fx.click(&second, "a");
        assert_error(&reply, ErrorClass::Unavailable);
        assert!(fx.stored(&second).answer.is_none());
    }

    /// Receipts for different records in parallel may arrive out of order: all apply, and the
    /// head ends at the last line of the log.
    #[test]
    fn parallel_receipts_for_distinct_records_keep_the_highest_head() {
        let fx = fx();
        let ids: Vec<String> = (0..5).map(|_| fx.raise()).collect();
        let envelopes: Vec<Vec<u8>> = ids.iter().map(|id| fx.seal(&fx.spec(id, "a"))).collect();
        let (_, head) = fx.chain_head();
        let barrier = Barrier::new(envelopes.len());
        let (url, secret) = (fx.url(), fx.secret.clone());
        let verdicts: Vec<bool> = std::thread::scope(|scope| {
            let workers: Vec<_> = envelopes
                .iter()
                .rev()
                .map(|envelope| {
                    let (barrier, url, secret) = (&barrier, &url, &secret);
                    scope.spawn(move || {
                        barrier.wait();
                        is_applied(&call(url, secret, consent_body(envelope, None)))
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| must(worker.join().map_err(|_| "a worker panicked"), "a join"))
                .collect()
        });
        assert!(verdicts.iter().all(|applied| *applied), "{verdicts:?}");
        assert_eq!(gate_heads::last(&fx.state).ok().flatten(), Some(head));
        for id in &ids {
            assert_eq!(fx.state_of(id), State::Answered);
        }
    }
}

// --- the latch ------------------------------------------------------------------------

mod latch {
    use super::*;

    /// A key reset latches the session: an envelope of the old key and one of the new key are
    /// both refused, restoring the files does not lift it, and a restart does.
    #[test]
    fn key_reset_latches_old_and_new() {
        let fx = fx();
        let first = fx.raise();
        assert!(!gate_latch::latched(&fx.state));
        assert_applied(&fx.click(&first, "a").0);
        assert!(
            !gate_latch::latched(&fx.state),
            "an ordinary receipt latches nothing"
        );

        let next = Forger::new("next");
        fx.world.reset_to(&next);
        fx.advance(2);
        let id = fx.raise();
        let old = fx.seal(&fx.spec(&id, "a"));
        assert_refused(&fx.post(consent_body(&old, None)), "untrusted_key");
        assert!(gate_latch::latched(&fx.state));
        let new = fx.seal_as(&fx.spec(&id, "a"), &|spec| next.consent(spec));
        assert_refused(&fx.post(consent_body(&new, None)), "untrusted_key");
        assert!(fx.stored(&id).answer.is_none());
        assert!(!fx.envelope_file(&id).exists());

        fx.world.restore();
        fx.advance(2);
        let again = fx.seal(&fx.spec(&id, "a"));
        assert_refused(&fx.post(consent_body(&again, None)), "untrusted_key");

        let restarted = boot(&fx.world, &Opts::new());
        assert!(!gate_latch::latched(&restarted.state));
        let (reply, _) = restarted.click(&id, "a");
        assert_applied(&reply);
    }

    /// After a reset the restarted session follows the new key and refuses the old one.
    #[test]
    fn a_restart_after_a_reset_follows_the_new_key_only() {
        let fx = fx();
        let next = Forger::new("next");
        fx.world.reset_to(&next);
        let restarted = boot(&fx.world, &Opts::new());
        let id = restarted.raise();
        let old = restarted.seal(&restarted.spec(&id, "a"));
        assert_refused(&restarted.post(consent_body(&old, None)), "revoked_key");
        let new = restarted.seal_as(&restarted.spec(&id, "a"), &|spec| next.consent(spec));
        assert_applied(&restarted.post(consent_body(&new, None)));
    }
}
