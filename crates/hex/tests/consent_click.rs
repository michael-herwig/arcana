//! The consent click: the confirm view the gate serves and the click that
//! turns a human's decision into a signed envelope for the session that
//! asked.
//!
//! The daemon's pieces are real where the click depends on them: the pairing
//! module (cookie, device key, challenges), the session table and the
//! daemon's client to a session, behind the origin layer. The session is the
//! kit's `FakeSession`, serving the subject and answering the delivery as the
//! test scripts it. The signer and the audit log are the kit's models.
//!
//! The click's wire, as these tests fix it:
//! - `GET /confirm/<server id>/<decision id>` answers the view and carries
//!   the display nonce in `<meta name="hex-display-nonce">`.
//! - `POST /api/v1/consent {display_nonce, option, note?, device {nonce,
//!   sig}}`: `device.nonce` is a challenge of `POST /api/v1/challenge`, and
//!   `sig` the device proof of purpose `consent` over the binding display
//!   nonce, option key and note SHA-256 (or nothing).
//! - A refusal is a `ConsentResponse` with `outcome: refused` and a slug, a
//!   `refused` audit entry and no signature: `device_proof` and
//!   `display_nonce` and `too_early` answer 403, `stale` and `not_open` 409,
//!   `unknown_option` 400. A missing or unknown cookie answers 401.
//! - A signed click answers 200 with the session's verdict, and 502 with
//!   `outcome: unavailable` when the delivery did not arrive.
//!
//! The module reads time from a clock the test moves by hand: the arm is
//! 1,000 ms and a display nonce lives 10 minutes on it, so no test sleeps.
//! The audit log is the daemon's own, signing with the kit's key. Secrets,
//! keys and cookies are made at run time.

use std::time::Duration;

use axum::http::StatusCode;
use hex_testkit::gate::{Reply as Scripted, sha256_hex};
use serde_json::{Value, json};

#[path = "gate_common/mod.rs"]
mod common;

#[cfg(test)]
mod support {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use axum::Router;
    use axum::body::Body;
    use axum::http::{HeaderMap, Request};
    use base64::Engine as _;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
    use hex::gate::proto::{
        self, Api, AuditEvent, AuditLine, Client, ConsentBody, ConsentEntry, ConsentRequest,
        ConsentResponse, DeliveredEntry, RefusedEntry, RegisterRequest,
    };
    use hex::gate::{envelope, proto::Raw};
    use hex::gate_daemon::audit::{Log, Options};
    use hex::gate_daemon::consent::Consent;
    use hex::gate_daemon::control::{Clock, Control, SessionTable, SystemClock};
    use hex::gate_daemon::origin::{self, NoCredentials};
    use hex::gate_daemon::pair::{
        NoRevoke, Opener, Os, Pairing, Platform, Settings, SystemWallClock,
    };
    use hex::gate_daemon::state::{GateState, StaticConfig};
    use hex_testkit::gate::{
        FakeSession, Recorded, Reply as Scripted, SessionSpec, TYPE_CONSENT, now_secs, sha256_hex,
    };
    use http_body_util::BodyExt;
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::{Signature, SigningKey};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use crate::common::state_fakes::{KeySigner, fakes};

    pub(crate) const HOST: &str = "hex-gate.localhost:7741";
    pub(crate) const ORIGIN: &str = "http://hex-gate.localhost:7741";
    pub(crate) const SERVER: &str = "01hzconsentserver";
    pub(crate) const EPOCH: &str = "01J8K5M3N7P9Q2R4S6T8V0W1X3";
    pub(crate) const SESSION: &str = "session-consent-click";
    pub(crate) const DECISION: &str = "d01J8K5M3N7P9Q2R4S6T8V0W1X2";
    pub(crate) const CONTROL_PORT: u16 = 41_733;
    pub(crate) const ARM: Duration = Duration::from_millis(1_100);
    pub(crate) const CONSENT_PATH: &str = "/gate/v1/consent";
    pub(crate) const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64) Test/1.0";

    pub(crate) fn subject_path() -> String {
        format!("/gate/v1/subject/{DECISION}")
    }

    pub(crate) fn confirm_path() -> String {
        format!("/confirm/{SERVER}/{DECISION}")
    }

    /// A secret that differs per label.
    pub(crate) fn secret(label: &str) -> String {
        sha256_hex(format!("hex-gate.consent-click.test\0{label}").as_bytes())
    }

    /// The bytes of a `question.json` for a one-way decision with options
    /// `a` to `c`; `edit` changes the record before it is serialised.
    pub(crate) fn question(edit: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut record = json!({
            "schema_version": 1,
            "id": DECISION,
            "kind": "decision",
            "artifact": null,
            "goal": ".agents/goals/goal.md",
            "raised_by": "meta",
            "branch": "feature/consent-branch",
            "worktree": "/work/consent-tree",
            "created": "2027-01-15T08:00:00Z",
            "expires_at": "2027-01-22T08:00:00Z",
            "question": "QTEXT-7f3a: drop the legacy table?",
            "options": [
                {"key": "a", "label": "LABEL-a-4d2e drop it", "consequence": "CONSEQ-a-1 gone for good"},
                {"key": "b", "label": "LABEL-b-9c01 keep it", "consequence": "CONSEQ-b-2 stays"},
                {"key": "c", "label": "LABEL-c-5e77 archive it", "consequence": "CONSEQ-c-3 moved"},
            ],
            "recommended": "b",
            "rationale": "RATIONALE-91bc the table is unused",
            "blocks": {"steps": ["plan/s1"], "tracks": [], "paths": [], "symbols": []},
            "acts": [],
            "supersedes": null,
            "caused_by": null,
            "class": "one_way",
            "class_reasons": ["door.data_loss"],
            "doors_sha": null,
        });
        edit(&mut record);
        record.to_string().into_bytes()
    }

    /// A `consent` record: approve or reject one artifact revision.
    pub(crate) fn consent_question() -> Vec<u8> {
        question(|record| {
            record["kind"] = json!("consent");
            record["artifact"] = json!({"path": "docs/design.md", "blob_sha": "0123456789abcdef"});
            record["options"] = json!([
                {"key": "a", "label": "Approve", "consequence": "the design is approved"},
                {"key": "b", "label": "Reject", "consequence": "the design is rejected"},
            ]);
            record["recommended"] = json!("a");
        })
    }

    /// What `GET /gate/v1/subject/<id>` answers for `bytes` in `state`.
    pub(crate) fn subject_reply(state: &str, bytes: &[u8]) -> Scripted {
        Scripted::json(
            200,
            &json!({
                "schema_version": 1,
                "id": DECISION,
                "state": state,
                "question": B64.encode(bytes),
            }),
        )
    }

    pub(crate) struct Reply {
        pub(crate) status: u16,
        pub(crate) headers: HeaderMap,
        pub(crate) body: Vec<u8>,
    }

    impl Reply {
        pub(crate) fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap_or(Value::Null)
        }

        pub(crate) fn text(&self) -> String {
            String::from_utf8_lossy(&self.body).into_owned()
        }

        pub(crate) fn header(&self, name: &str) -> Option<String> {
            self.headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        }

        /// The body as a consent response, which allows no other field.
        pub(crate) fn verdict(&self) -> ConsentResponse {
            proto::from_slice(&self.body)
                .unwrap_or_else(|error| panic!("not a consent response ({error}): {}", self.text()))
        }
    }

    /// A browser's key: a P-256 key made at run time, as `WebCrypto` makes one.
    pub(crate) struct Device {
        key: SigningKey,
    }

    impl Device {
        pub(crate) fn new() -> Self {
            loop {
                let mut seed = [0u8; 32];
                getrandom::fill(&mut seed).expect("random bytes");
                if let Ok(key) = SigningKey::from_slice(&seed) {
                    return Self { key };
                }
            }
        }

        pub(crate) fn jwk(&self) -> Value {
            let point = self.key.verifying_key().to_sec1_point(false);
            let bytes = point.as_bytes();
            json!({
                "kty": "EC",
                "crv": "P-256",
                "x": B64.encode(&bytes[1..33]),
                "y": B64.encode(&bytes[33..65]),
            })
        }

        pub(crate) fn proof(&self, purpose: &str, nonce: &str, binding: &str) -> String {
            let message = format!("hex-gate.device.v1\n{purpose}\n{nonce}\n{binding}");
            let signature: Signature = self.key.sign(message.as_bytes());
            B64.encode(signature.to_bytes())
        }
    }

    /// A browser that completed pairing.
    pub(crate) struct Paired {
        pub(crate) id: String,
        pub(crate) cookie: String,
        pub(crate) device: Device,
    }

    #[derive(Default)]
    struct Recorder(Mutex<Vec<PathBuf>>);

    impl Opener for Recorder {
        fn open(&self, file: &Path) -> io::Result<()> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(file.to_owned());
            Ok(())
        }
    }

    /// A click as the page sends it, before the device proof is attached.
    #[derive(Clone, Copy)]
    pub(crate) struct Click<'a> {
        pub(crate) display: &'a str,
        pub(crate) option: &'a str,
        pub(crate) note: Option<&'a str>,
    }

    impl Click<'_> {
        /// The binding a device proof of purpose `consent` covers.
        pub(crate) fn binding(&self) -> String {
            format!(
                "{}\n{}\n{}",
                self.display,
                self.option,
                self.note.map_or_default(|note| sha256_hex(note.as_bytes()))
            )
        }
    }

    /// What the session received when a click was delivered.
    pub(crate) struct Delivery {
        pub(crate) request: ConsentRequest,
        pub(crate) body: ConsentBody,
        pub(crate) envelope: Vec<u8>,
        pub(crate) recorded: Recorded,
    }

    /// A clock the test moves by hand.
    pub(crate) struct ManualClock {
        base: Instant,
        offset: Mutex<Duration>,
    }

    impl ManualClock {
        fn new() -> Self {
            Self {
                base: Instant::now(),
                offset: Mutex::new(Duration::ZERO),
            }
        }

        pub(crate) fn advance(&self, by: Duration) {
            *self.offset.lock().unwrap_or_else(PoisonError::into_inner) += by;
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> Instant {
            self.base + *self.offset.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    pub(crate) struct Rig {
        pub(crate) clock: Arc<ManualClock>,
        pub(crate) session: FakeSession,
        pub(crate) secret: String,
        pub(crate) pairing: Arc<Pairing>,
        pub(crate) paired: Paired,
        pub(crate) app: Router,
        pub(crate) forger: hex_testkit::gate::Forger,
        pub(crate) env: hex_testkit::gate::GateEnv,
    }

    impl Rig {
        /// A paired browser, a registered session serving an open decision
        /// of `question` and accepting every consent.
        pub(crate) async fn new() -> Self {
            Self::with_question(&question(|_| {})).await
        }

        pub(crate) async fn with_question(bytes: &[u8]) -> Self {
            let env = hex_testkit::gate::GateEnv::new().expect("env");
            let (base, fakes) = fakes(StaticConfig::default());
            let forger = fakes.forger.clone();
            let log = Arc::new(
                Log::open(
                    &env.state_dir(),
                    Arc::new(KeySigner(forger.clone())),
                    Options::default(),
                )
                .expect("the audit log"),
            );
            let mut base = (*base).clone();
            base.audit = log.clone();
            let base = Arc::new(base);
            let secret = secret("session");
            let session =
                FakeSession::start(SessionSpec::new(SERVER, EPOCH, &secret)).expect("session");
            let table = Arc::new(SessionTable::new(Arc::new(SystemClock)));
            let pairing = Pairing::new(
                Settings {
                    state_dir: env.state_dir(),
                    run_dir: env.run_dir(),
                    platform: Platform {
                        os: Os::Linux,
                        display: true,
                        wsl: false,
                        ssh: false,
                        macos_major: None,
                    },
                    opener: Arc::new(Recorder::default()),
                    clock: Arc::new(SystemWallClock),
                    revoke: Arc::new(NoRevoke),
                },
                &base,
            )
            .expect("pairing");
            let mut state = (*base).clone();
            state.registry = table.clone();
            state.pairings = pairing.clone();
            let state = Arc::new(state);

            register(&state, &table, session.port(), &secret).await;
            let clock = Arc::new(ManualClock::new());
            let consent = Consent::new(
                Arc::clone(&state),
                pairing.clone(),
                Arc::clone(&table),
                log,
                clock.clone(),
            );
            let app = origin::checked(
                pairing.router().merge(consent.router()),
                &state,
                Arc::new(NoCredentials),
            );
            let mut rig = Self {
                forger,
                clock,
                session,
                secret,
                paired: Paired {
                    id: String::new(),
                    cookie: String::new(),
                    device: Device::new(),
                },
                pairing,
                app,
                env,
            };
            rig.paired = rig.pair_in(Device::new()).await;
            rig.serve("assumed", bytes);
            rig.deliver(Scripted::json(200, &json!({"outcome": "applied"})));
            rig
        }

        /// Moves the consent module's clock past the arm.
        pub(crate) fn arm(&self) {
            self.clock.advance(ARM);
        }

        /// The session serves `bytes` as the record's `question.json` in `state`.
        pub(crate) fn serve(&self, state: &str, bytes: &[u8]) {
            self.session
                .script("GET", &subject_path(), subject_reply(state, bytes));
        }

        /// The session answers every consent with `reply`.
        pub(crate) fn deliver(&self, reply: Scripted) {
            self.session.script("POST", CONSENT_PATH, reply);
        }

        pub(crate) async fn send(
            &self,
            method: &str,
            path: &str,
            headers: &[(&str, &str)],
            body: Vec<u8>,
        ) -> Reply {
            let mut builder = Request::builder().method(method).uri(path);
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("host"))
            {
                builder = builder.header("host", HOST);
            }
            for (name, value) in headers {
                builder = builder.header(*name, *value);
            }
            let request = builder
                .header("user-agent", BROWSER)
                .body(Body::from(body))
                .expect("request");
            let Ok(response) = self.app.clone().oneshot(request).await;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            let body = response
                .into_body()
                .collect()
                .await
                .expect("body")
                .to_bytes()
                .to_vec();
            Reply {
                status,
                headers,
                body,
            }
        }

        /// A same-origin `POST` as the page makes it, with `cookie` when given.
        pub(crate) async fn post(&self, path: &str, cookie: Option<&str>, body: &Value) -> Reply {
            let cookie = cookie.map(|value| format!("hex_gate={value}"));
            let mut headers = vec![
                ("content-type", "application/json"),
                ("origin", ORIGIN),
                ("sec-fetch-site", "same-origin"),
            ];
            if let Some(cookie) = &cookie {
                headers.push(("cookie", cookie.as_str()));
            }
            self.send("POST", path, &headers, body.to_string().into_bytes())
                .await
        }

        pub(crate) async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
            let cookie = cookie.map(|value| format!("hex_gate={value}"));
            let mut headers = vec![("sec-fetch-site", "same-origin")];
            if let Some(cookie) = &cookie {
                headers.push(("cookie", cookie.as_str()));
            }
            self.send("GET", path, &headers, Vec::new()).await
        }

        /// The whole automatic pairing for `device`.
        pub(crate) async fn pair_in(&self, device: Device) -> Paired {
            let file = match self.pairing.offer(hex::gate_daemon::pair::Trigger::Cli) {
                hex::gate_daemon::pair::Offer::Opened { file } => file,
                other @ hex::gate_daemon::pair::Offer::Skipped(_) => panic!("no offer: {other:?}"),
            };
            let page = fs::read_to_string(file).expect("the file page");
            let code = page
                .split_once("name=\"code\" value=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .expect("a code field")
                .0
                .to_owned();
            let submitted = self
                .send(
                    "POST",
                    "/pair",
                    &[
                        ("content-type", "application/x-www-form-urlencoded"),
                        ("accept", "text/html"),
                        ("origin", ORIGIN),
                        ("sec-fetch-site", "same-origin"),
                    ],
                    format!("code={code}").into_bytes(),
                )
                .await;
            assert_eq!(submitted.status, 200, "{}", submitted.text());
            let token = meta(&submitted.text(), "hex-finish").expect("a finish token");
            let finished = self
                .post(
                    "/pair/finish",
                    None,
                    &json!({"token": token, "jwk": device.jwk()}),
                )
                .await;
            assert_eq!(finished.status, 200, "{}", finished.text());
            let line = finished.header("set-cookie").expect("a cookie");
            let cookie = line
                .split(';')
                .next()
                .and_then(|first| first.strip_prefix("hex_gate="))
                .expect("a hex_gate cookie")
                .to_owned();
            Paired {
                id: finished.json()["pairing"]
                    .as_str()
                    .expect("a pairing id")
                    .to_owned(),
                cookie,
                device,
            }
        }

        /// Renders the confirm view as `who`; the display nonce it carries.
        pub(crate) async fn render_as(&self, who: &Paired) -> String {
            let page = self.get(&confirm_path(), Some(&who.cookie)).await;
            assert_eq!(page.status, 200, "{}", page.text());
            meta(&page.text(), "hex-display-nonce").expect("a display nonce on the view")
        }

        pub(crate) async fn render(&self) -> String {
            self.render_as(&self.paired).await
        }

        /// `count` views, each with its own display nonce.
        pub(crate) async fn render_many(&self, count: usize) -> Vec<String> {
            let mut nonces = Vec::new();
            for _ in 0..count {
                nonces.push(self.render().await);
            }
            nonces
        }

        /// A device challenge for `who`.
        pub(crate) async fn challenge(&self, who: &Paired) -> String {
            let reply = self
                .post("/api/v1/challenge", Some(&who.cookie), &json!({}))
                .await;
            assert_eq!(reply.status, 200, "{}", reply.text());
            reply.json()["nonce"].as_str().expect("a nonce").to_owned()
        }

        /// The click body `sent` with a device proof of `who` over `signed`.
        pub(crate) async fn body_for(
            &self,
            who: &Paired,
            sent: Click<'_>,
            signed: Click<'_>,
        ) -> Value {
            let nonce = self.challenge(who).await;
            let sig = who.device.proof("consent", &nonce, &signed.binding());
            let mut body = json!({
                "display_nonce": sent.display,
                "option": sent.option,
                "device": {"nonce": nonce, "sig": sig},
            });
            if let Some(note) = sent.note {
                body["note"] = json!(note);
            }
            body
        }

        /// `sent`, carried by `who`'s cookie and proved over `signed`.
        pub(crate) async fn click_signed(
            &self,
            who: &Paired,
            sent: Click<'_>,
            signed: Click<'_>,
        ) -> Reply {
            let body = self.body_for(who, sent, signed).await;
            self.post("/api/v1/consent", Some(&who.cookie), &body).await
        }

        /// An honest click: the browser signs what it sends.
        pub(crate) async fn click(&self, click: Click<'_>) -> Reply {
            self.click_signed(&self.paired, click, click).await
        }

        /// The log's lines, in order.
        pub(crate) fn lines(&self) -> Vec<AuditLine> {
            let bytes = fs::read(self.env.audit_path()).unwrap_or_default();
            bytes
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| proto::from_slice(line).expect("an audit line of the wire"))
                .collect()
        }

        pub(crate) fn consents(&self) -> Vec<(AuditLine, ConsentEntry)> {
            self.lines()
                .into_iter()
                .filter_map(|line| match line.event.clone() {
                    AuditEvent::Consent(entry) => Some((line, entry)),
                    _ => None,
                })
                .collect()
        }

        pub(crate) fn delivered(&self) -> Vec<(AuditLine, DeliveredEntry)> {
            self.lines()
                .into_iter()
                .filter_map(|line| match line.event.clone() {
                    AuditEvent::Delivered(entry) => Some((line, entry)),
                    _ => None,
                })
                .collect()
        }

        pub(crate) fn refusals(&self) -> Vec<RefusedEntry> {
            self.lines()
                .into_iter()
                .filter_map(|line| match line.event {
                    AuditEvent::Refused(entry) => Some(entry),
                    _ => None,
                })
                .collect()
        }

        /// The consents the session received, parsed and checked as signed.
        pub(crate) fn deliveries(&self) -> Vec<Delivery> {
            self.session
                .calls_to(CONSENT_PATH)
                .into_iter()
                .map(|recorded| {
                    let request: ConsentRequest =
                        proto::from_slice(&recorded.body).expect("a consent request of the wire");
                    let envelope = request.envelope.as_bytes().to_vec();
                    let parsed = envelope::parse(&envelope).expect("an envelope");
                    assert_eq!(parsed.payload_type, TYPE_CONSENT);
                    assert_eq!(parsed.keyid, self.forger.kid());
                    let resigned =
                        envelope::parse(&self.forger.sign(TYPE_CONSENT, &parsed.payload))
                            .expect("an envelope");
                    assert_eq!(parsed.sig, resigned.sig, "the daemon's key signed the body");
                    let body: ConsentBody =
                        proto::from_slice(&parsed.payload).expect("a consent body");
                    Delivery {
                        request,
                        body,
                        envelope,
                        recorded,
                    }
                })
                .collect()
        }

        /// Nothing was signed, logged as consent or delivered.
        pub(crate) fn assert_nothing_signed(&self) {
            assert_eq!(self.consents(), Vec::new(), "no consent entry");
            assert_eq!(self.delivered(), Vec::new(), "no delivered entry");
            assert_eq!(
                self.session.calls_to(CONSENT_PATH),
                Vec::new(),
                "nothing reached the session"
            );
        }

        /// `reply` refused the click with `slug` at `status`, said so in the
        /// log and signed nothing.
        pub(crate) fn assert_refused(&self, reply: &Reply, status: u16, slug: &str) {
            self.assert_refused_for(reply, status, slug, Some(DECISION));
        }

        /// As `assert_refused`, for a click whose decision the daemon cannot
        /// know: its display nonce is none it issued.
        pub(crate) fn assert_refused_for(
            &self,
            reply: &Reply,
            status: u16,
            slug: &str,
            decision: Option<&str>,
        ) {
            assert_eq!(reply.status, status, "{}", reply.text());
            let verdict = reply.verdict();
            assert_eq!(verdict.outcome, proto::ConsentOutcome::Refused);
            assert_eq!(verdict.reason.as_deref(), Some(slug));
            let refused = self.refusals();
            let last = refused.last().expect("a refused entry");
            assert_eq!(last.reason, slug);
            assert_eq!(last.route, "/api/v1/consent");
            assert_eq!(last.decision_id.as_deref(), decision);
            assert_eq!(last.pairing.as_deref(), Some(self.paired.id.as_str()));
            self.assert_nothing_signed();
        }

        /// The state's `now` is near the envelope's `iat`.
        pub(crate) fn near_now(seconds: u64) -> bool {
            now_secs().abs_diff(seconds) < 30
        }
    }

    /// Registers the fake session in the table through the control routes, as
    /// `hex mcp` does.
    async fn register(state: &Arc<GateState>, table: &Arc<SessionTable>, port: u16, secret: &str) {
        let token = self::secret("control-token");
        let control = Control::new(Arc::clone(state), Arc::clone(table), &token, CONTROL_PORT);
        let request = RegisterRequest {
            server_id: SERVER.to_owned(),
            epoch: EPOCH.to_owned(),
            port,
            session_id: Some(SESSION.to_owned()),
            worktree: "/work/consent-tree".to_owned(),
            common_dir: "/work/consent-tree/.git".to_owned(),
            client: Client {
                name: "claude".to_owned(),
                version: "1".to_owned(),
            },
            api: Api {
                ws: 1,
                hook: 1,
                gate: 1,
            },
            version: "0.1.0".to_owned(),
            pid: 4242,
            gate_secret: secret.to_owned(),
        };
        let call = Request::builder()
            .method("POST")
            .uri("/control/v1/register")
            .header("host", format!("127.0.0.1:{CONTROL_PORT}"))
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::to_vec(&request).expect("register body"),
            ))
            .expect("request");
        let Ok(response) = control.router().oneshot(call).await;
        assert_eq!(response.status().as_u16(), 200, "the session registers");
    }

    /// The `content` of `<meta name="NAME" content="…">`.
    pub(crate) fn meta(page: &str, name: &str) -> Option<String> {
        let (_, rest) = page.split_once(&format!("<meta name=\"{name}\" content=\""))?;
        Some(rest.split_once('"')?.0.to_owned())
    }

    /// The raw value of a delivered envelope, for its digest.
    pub(crate) fn raw_sha256(raw: &Raw) -> String {
        sha256_hex(raw.as_bytes())
    }

    /// The one item of `items`.
    pub(crate) fn only<T>(mut items: Vec<T>) -> T {
        assert_eq!(items.len(), 1, "exactly one expected");
        items.pop().expect("one item")
    }
}

type Edit = Box<dyn Fn(&mut Value)>;

use support::{
    Click, DECISION, EPOCH, ORIGIN, Rig, SERVER, SESSION, confirm_path, consent_question, meta,
    only, question, raw_sha256,
};

// ------------------------------------------------------------------ the view

#[tokio::test]
async fn the_view_needs_the_gate_cookie() {
    let rig = Rig::new().await;
    for cookie in [None, Some("not-a-cookie-anybody-holds")] {
        let page = rig.get(&confirm_path(), cookie).await;
        assert_eq!(page.status, StatusCode::UNAUTHORIZED.as_u16(), "{cookie:?}");
        assert_eq!(meta(&page.text(), "hex-display-nonce"), None);
        assert!(
            !page.text().contains("QTEXT-7f3a"),
            "no agent text unpaired"
        );
    }
}

#[tokio::test]
async fn the_view_of_an_unknown_session_or_decision_is_not_found() {
    let rig = Rig::new().await;
    let cookie = rig.paired.cookie.clone();
    for path in [
        format!("/confirm/01hznosuchserver/{DECISION}"),
        format!("/confirm/{SERVER}/d01J8K5M3N7P9Q2R4S6T8V0W1X9"),
    ] {
        let page = rig.get(&path, Some(&cookie)).await;
        assert_eq!(page.status, StatusCode::NOT_FOUND.as_u16(), "{path}");
        assert_eq!(meta(&page.text(), "hex-display-nonce"), None, "{path}");
    }
}

#[tokio::test]
async fn the_view_leads_with_spine_facts_and_boxes_the_agent_text() {
    let bytes = question(|record| {
        record["question"] = json!(
            "QTEXT-7f3a: ship <img src=x onerror=alert(1)> & see https://evil.example/x [steal](https://evil.example/y)"
        );
    });
    let rig = Rig::with_question(&bytes).await;
    let page = rig.get(&confirm_path(), Some(&rig.paired.cookie)).await;
    assert_eq!(page.status, 200, "{}", page.text());
    let html = page.text();
    assert!(
        page.header("content-type")
            .is_some_and(|value| value.starts_with("text/html")),
        "an HTML page"
    );

    let label = html
        .find("Written by the agent, not verified")
        .expect("the agent box is labelled");
    assert_eq!(
        html.matches("Written by the agent, not verified").count(),
        1,
        "one box holds all the agent text"
    );
    let subject = sha256_hex(&bytes);
    let subject_head: String = subject.chars().take(12).collect();
    for fact in [
        "one_way",
        "door.data_loss",
        "plan/s1",
        "feature/consent-branch",
        SERVER,
        &subject_head,
    ] {
        let at = html
            .find(fact)
            .unwrap_or_else(|| panic!("spine fact `{fact}` missing"));
        assert!(at < label, "`{fact}` comes before the agent box");
    }
    assert!(
        !html.contains(&subject.chars().take(13).collect::<String>()),
        "the view shows 12 hex of the subject, no more"
    );
    for text in [
        "QTEXT-7f3a",
        "RATIONALE-91bc",
        "LABEL-a-4d2e",
        "CONSEQ-b-2",
        "LABEL-c-5e77",
    ] {
        let at = html
            .find(text)
            .unwrap_or_else(|| panic!("agent text `{text}` missing"));
        assert!(at > label, "`{text}` sits in the box, after the label");
    }

    assert!(!html.contains("<img"), "markup in agent text is escaped");
    assert!(html.contains("&lt;img"));
    assert!(
        html.contains("https://evil.example/x"),
        "a link shows as text"
    );
    assert!(
        !html.contains("href=\"https://evil") && !html.contains("href=\"http://evil"),
        "a link in agent text is not one"
    );
    assert!(
        !html.contains("<a href=\"https://"),
        "no external link at all"
    );
}

#[tokio::test]
async fn the_view_carries_a_fresh_display_nonce_per_render() {
    let rig = Rig::new().await;
    let nonces = rig.render_many(3).await;
    assert!(nonces.iter().all(|nonce| nonce.len() >= 22), "{nonces:?}");
    let mut unique = nonces.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), nonces.len(), "a nonce is issued once");
    assert!(
        rig.session.calls_to(&support::subject_path()).len() >= 3,
        "each render fetched the subject through the session client"
    );
    assert!(
        rig.session.saw_bearer(&rig.secret),
        "with the session's bearer"
    );
}

#[tokio::test]
async fn the_view_carries_the_hardening_headers() {
    let rig = Rig::new().await;
    let page = rig.get(&confirm_path(), Some(&rig.paired.cookie)).await;
    let csp = page.header("content-security-policy").expect("a CSP");
    for part in [
        "default-src 'none'",
        "frame-ancestors 'none'",
        "form-action 'none'",
    ] {
        assert!(csp.contains(part), "{part} in {csp}");
    }
    assert!(csp.contains("script-src 'self'"));
    assert_eq!(page.header("x-frame-options").as_deref(), Some("DENY"));
    assert_eq!(
        page.header("cross-origin-opener-policy").as_deref(),
        Some("same-origin")
    );
    assert_eq!(
        page.header("referrer-policy").as_deref(),
        Some("no-referrer")
    );
    assert_eq!(page.header("cache-control").as_deref(), Some("no-store"));
}

#[tokio::test]
async fn a_subject_with_hostile_or_over_bound_text_is_refused_not_cut() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "a bidi override in a label",
            Box::new(|r| r["options"][0]["label"] = json!("TRUNCMARK approve\u{202e}evil")),
        ),
        (
            "a bidi isolate in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{2066}b")),
        ),
        (
            "a zero-width space in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{200b}b")),
        ),
        (
            "a word joiner in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{2060}b")),
        ),
        (
            "a C0 control in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{0007}b")),
        ),
        (
            "a C1 control in a consequence",
            Box::new(|r| r["options"][1]["consequence"] = json!("TRUNCMARK a\u{0085}b")),
        ),
        (
            "a Tag character in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{e0041}b")),
        ),
        (
            "the last Tag character in a label",
            Box::new(|r| r["options"][0]["label"] = json!("TRUNCMARK a\u{e007f}b")),
        ),
        (
            "a variation selector in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{fe0f}b")),
        ),
        (
            "a supplementary variation selector in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{e0100}b")),
        ),
        (
            "a line separator in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{2028}b")),
        ),
        (
            "a paragraph separator in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{2029}b")),
        ),
        (
            "a Hangul choseong filler in a consequence",
            Box::new(|r| r["options"][1]["consequence"] = json!("TRUNCMARK a\u{115f}b")),
        ),
        (
            "a Hangul filler in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{3164}b")),
        ),
        (
            "a halfwidth Hangul filler in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{ffa0}b")),
        ),
    ];
    assert_each_refused_unshown(cases).await;
}

#[tokio::test]
async fn a_subject_with_a_format_annotation_or_filler_character_is_refused_not_cut() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "a deprecated format character in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{206a}b")),
        ),
        (
            "the last deprecated format character in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{206f}b")),
        ),
        (
            "an interlinear annotation anchor in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{fff9}b")),
        ),
        (
            "an object replacement character in a label",
            Box::new(|r| r["options"][0]["label"] = json!("TRUNCMARK a\u{fffc}b")),
        ),
        (
            "a Khmer inherent vowel in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{17b4}b")),
        ),
        (
            "a Khmer inherent vowel AA in a consequence",
            Box::new(|r| r["options"][1]["consequence"] = json!("TRUNCMARK a\u{17b5}b")),
        ),
        (
            "a blank Braille pattern in the question",
            Box::new(|r| r["question"] = json!("TRUNCMARK a\u{2800}b")),
        ),
        (
            "a musical begin-beam in the rationale",
            Box::new(|r| r["rationale"] = json!("TRUNCMARK a\u{1d173}b")),
        ),
        (
            "a musical end-phrase in a label",
            Box::new(|r| r["options"][0]["label"] = json!("TRUNCMARK a\u{1d17a}b")),
        ),
    ];
    assert_each_refused_unshown(cases).await;
}

#[tokio::test]
async fn a_subject_with_over_bound_text_is_refused_not_cut() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "a question over 2,000 characters",
            Box::new(|r| r["question"] = json!(format!("TRUNCMARK{}", "q".repeat(2_000)))),
        ),
        (
            "a rationale over 2,000 characters",
            Box::new(|r| r["rationale"] = json!(format!("TRUNCMARK{}", "r".repeat(2_000)))),
        ),
        (
            "a label over 200 characters",
            Box::new(|r| r["options"][2]["label"] = json!(format!("TRUNCMARK{}", "l".repeat(200)))),
        ),
        (
            "a consequence over 500 characters",
            Box::new(|r| {
                r["options"][2]["consequence"] = json!(format!("TRUNCMARK{}", "c".repeat(500)));
            }),
        ),
    ];
    assert_each_refused_unshown(cases).await;
}

/// Each edit of the served record makes the view refuse and show no part of it.
async fn assert_each_refused_unshown(cases: Vec<(&str, Edit)>) {
    let rig = Rig::new().await;
    for (what, edit) in cases {
        rig.serve("parked", &question(|r| edit(r)));
        let page = rig.get(&confirm_path(), Some(&rig.paired.cookie)).await;
        let html = page.text();
        assert!(
            (400..500).contains(&page.status),
            "{what}: refused, got {}",
            page.status
        );
        assert_eq!(meta(&html, "hex-display-nonce"), None, "{what}: no nonce");
        assert!(
            !html.contains("TRUNCMARK"),
            "{what}: no part of it is shown"
        );
    }
    rig.assert_nothing_signed();
}

#[tokio::test]
async fn a_subject_at_the_bounds_is_shown_whole() {
    let rig = Rig::new().await;
    let at_bound = question(|r| {
        r["question"] = json!("q".repeat(2_000));
        r["rationale"] = json!("r".repeat(2_000));
        r["options"][0]["label"] = json!("l".repeat(200));
        r["options"][0]["consequence"] = json!("c".repeat(500));
    });
    rig.serve("parked", &at_bound);
    let page = rig.get(&confirm_path(), Some(&rig.paired.cookie)).await;
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(page.text().contains(&"q".repeat(2_000)), "nothing is cut");
}

// ------------------------------------------------- credentials and the origin

#[tokio::test]
async fn a_click_without_the_cookie_is_401_and_nothing_is_signed() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    let click = Click {
        display: &nonce,
        option: "a",
        note: None,
    };
    let body = rig.body_for(&rig.paired, click, click).await;
    for cookie in [None, Some("not-a-cookie-anybody-holds")] {
        let reply = rig.post("/api/v1/consent", cookie, &body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNAUTHORIZED.as_u16(),
            "{cookie:?}"
        );
    }
    rig.assert_nothing_signed();
}

#[tokio::test]
async fn a_click_from_another_origin_or_site_is_403_and_nothing_is_signed() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    let click = Click {
        display: &nonce,
        option: "a",
        note: None,
    };
    let body = rig.body_for(&rig.paired, click, click).await.to_string();
    let cookie = format!("hex_gate={}", rig.paired.cookie);
    let variants: [(&str, Option<&str>, Option<&str>); 6] = [
        ("an absent Origin", None, Some("same-origin")),
        (
            "a foreign Origin",
            Some("http://evil.example"),
            Some("same-origin"),
        ),
        (
            "a sibling session host",
            Some("http://s-01hzconsentserver.hex-gate.localhost:7741"),
            Some("same-site"),
        ),
        ("a null Origin", Some("null"), Some("same-origin")),
        ("an absent Sec-Fetch-Site", Some(ORIGIN), None),
        ("a same-site request", Some(ORIGIN), Some("same-site")),
    ];
    for (at, (what, origin, site)) in variants.into_iter().enumerate() {
        let mut headers = vec![
            ("content-type", "application/json"),
            ("cookie", cookie.as_str()),
        ];
        headers.extend(origin.map(|value| ("origin", value)));
        headers.extend(site.map(|value| ("sec-fetch-site", value)));
        let reply = rig
            .send(
                "POST",
                "/api/v1/consent",
                &headers,
                body.clone().into_bytes(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN.as_u16(), "{what}");
        // The entry is written before the refusal is answered.
        let refused = rig.refusals();
        assert_eq!(refused.len(), at + 1, "{what}: one refused entry each");
        let entry = refused.last().expect("a refused entry");
        assert_eq!(entry.route, "/api/v1/consent", "{what}");
        assert_eq!(entry.reason, "cross_origin", "{what}");
    }
    rig.assert_nothing_signed();
}

#[tokio::test]
async fn a_burst_of_forged_clicks_is_403_each_and_logs_at_most_sixteen() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    let click = Click {
        display: &nonce,
        option: "a",
        note: None,
    };
    let body = rig.body_for(&rig.paired, click, click).await.to_string();
    let cookie = format!("hex_gate={}", rig.paired.cookie);
    let headers = [
        ("content-type", "application/json"),
        ("cookie", cookie.as_str()),
        ("origin", "http://evil.example"),
        ("sec-fetch-site", "cross-site"),
    ];
    for at in 0..40 {
        let reply = rig
            .send(
                "POST",
                "/api/v1/consent",
                &headers,
                body.clone().into_bytes(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN.as_u16(), "forgery {at}");
    }
    let logged = rig.refusals().len();
    assert!(
        (1..=16).contains(&logged),
        "{logged} refused entries for 40 forgeries"
    );
    rig.assert_nothing_signed();
}

// ------------------------------------------------------------ the signed click

#[tokio::test]
async fn paired_request_accepted_and_logged() {
    let rig = Rig::new().await;
    let page = rig.get(&confirm_path(), Some(&rig.paired.cookie)).await;
    let nonce = meta(&page.text(), "hex-display-nonce").expect("a display nonce");
    rig.arm();

    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let verdict = reply.verdict();
    assert_eq!(verdict.outcome, hex::gate::proto::ConsentOutcome::Applied);
    assert_eq!(verdict.reason, None);

    let deliveries = rig.deliveries();
    let [delivery] = deliveries.as_slice() else {
        panic!("one consent reached the session: {}", deliveries.len());
    };
    assert_eq!(delivery.recorded.bearer(), Some(rig.secret.as_str()));
    assert!(delivery.envelope.len() <= 16 * 1024);
    assert_eq!(delivery.request.note, None);

    let body = &delivery.body;
    assert_eq!(body.v, 1);
    assert_eq!(body.kid, rig.forger.kid());
    let ulid = body.record_id.strip_prefix('c').expect("`c` and a ULID");
    assert_eq!(ulid.len(), 26, "{}", body.record_id);
    assert_eq!(ulid, ulid.to_ascii_uppercase(), "the ULID is upper case");
    assert_eq!(body.decision_id, DECISION);
    assert_eq!(body.option, "a");
    assert_eq!(body.note_sha256, None);
    assert_eq!(body.session_id, SESSION);
    assert_eq!(body.server_id, SERVER);
    assert_eq!(body.epoch, EPOCH);
    assert_eq!(body.repo_id.len(), 64);
    assert!(
        body.repo_id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_eq!(body.worktree, "/work/consent-tree");
    assert_eq!(body.branch, "feature/consent-branch");
    assert_eq!(body.pairing, rig.paired.id);
    assert_eq!(body.origin, ORIGIN);
    assert_eq!(body.presence, hex::gate::proto::Presence::Click);
    assert_eq!(body.exp, body.iat + 60);
    assert!(Rig::near_now(body.iat), "issued now");
    assert!(body.iat >= body.shown_at, "shown before the click");
    let nonce_bytes = base64::Engine::decode(&base64::prelude::BASE64_URL_SAFE_NO_PAD, &body.nonce)
        .expect("a base64url nonce");
    assert_eq!(nonce_bytes.len(), 16);

    let consents = rig.consents();
    let [(line, entry)] = consents.as_slice() else {
        panic!("one consent entry: {}", consents.len());
    };
    assert_eq!(entry.record_id, body.record_id);
    assert_eq!(entry.decision_id, DECISION);
    assert_eq!(entry.server_id, SERVER);
    assert_eq!(entry.option, "a");
    assert_eq!(entry.pairing, rig.paired.id);
    assert_eq!(entry.nonce, body.nonce);
    assert_eq!(entry.subject_sha256, body.subject_sha256);
    assert_eq!(
        entry.envelope_sha256,
        raw_sha256(&delivery.request.envelope)
    );
    assert!(
        entry.dwell_ms >= 1_000,
        "the click came past the arm: {}",
        entry.dwell_ms
    );
    assert_eq!(body.audit.seq, line.seq, "the body names its entry");
    assert_eq!(body.audit.prev, line.prev);

    let delivered = rig.delivered();
    let [(after, done)] = delivered.as_slice() else {
        panic!("one delivered entry: {}", delivered.len());
    };
    assert!(after.seq > line.seq, "the verdict follows the signed entry");
    assert_eq!(done.reference, body.record_id);
    assert_eq!(done.server_id, SERVER);
    assert_eq!(done.outcome, hex::gate::proto::Delivery::Applied);
    assert_eq!(done.reason, None);
    assert_eq!(rig.refusals(), Vec::new());
}

#[tokio::test]
async fn the_signed_body_is_built_from_the_bytes_the_session_served_at_the_click() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    let before = rig.session.calls_to(&support::subject_path()).len();
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "c",
            note: None,
        })
        .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let after = rig.session.calls_to(&support::subject_path()).len();
    assert!(
        after > before,
        "the click re-fetched the subject through the client"
    );
    let bytes = question(|_| {});
    let delivery = only(rig.deliveries());
    assert_eq!(delivery.body.subject_sha256, sha256_hex(&bytes));
    assert_eq!(delivery.body.option, "c");
}

#[tokio::test]
async fn a_note_travels_as_data_and_only_its_hash_is_signed_and_logged() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    let note = "looks fine to me, go ahead";
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "b",
            note: Some(note),
        })
        .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let delivery = only(rig.deliveries());
    assert_eq!(delivery.request.note.as_deref(), Some(note));
    assert_eq!(delivery.body.note_sha256, Some(sha256_hex(note.as_bytes())));
    let log = serde_json::to_string(
        &rig.lines()
            .iter()
            .map(|line| format!("{line:?}"))
            .collect::<Vec<_>>(),
    )
    .expect("log text");
    assert!(
        !log.contains(note),
        "no line of the log holds the comment body"
    );
}

#[tokio::test]
async fn a_consent_record_offering_only_a_and_b_refuses_c_and_takes_b() {
    let rig = Rig::with_question(&consent_question()).await;
    let nonces = rig.render_many(2).await;
    rig.arm();
    let refused = rig
        .click(Click {
            display: &nonces[0],
            option: "c",
            note: None,
        })
        .await;
    rig.assert_refused(&refused, 400, "unknown_option");
    let taken = rig
        .click(Click {
            display: &nonces[1],
            option: "b",
            note: None,
        })
        .await;
    assert_eq!(taken.status, 200, "{}", taken.text());
    let delivery = only(rig.deliveries());
    assert_eq!(delivery.body.option, "b");
}

#[tokio::test]
async fn an_option_not_in_the_record_is_refused() {
    let rig = Rig::new().await;
    let options = ["d", "f", "z", "A", "", "a ", "ab"];
    let nonces = rig.render_many(options.len()).await;
    rig.arm();
    for (option, nonce) in options.iter().zip(&nonces) {
        let reply = rig
            .click(Click {
                display: nonce,
                option,
                note: None,
            })
            .await;
        rig.assert_refused(&reply, 400, "unknown_option");
    }
    assert_eq!(
        rig.refusals().len(),
        options.len(),
        "each refusal is logged"
    );
}

#[tokio::test]
async fn no_route_signs_caller_supplied_bytes() {
    let rig = Rig::new().await;
    let extras: [(&str, Value); 5] = [
        ("subject_sha256", json!(sha256_hex(b"another subject"))),
        (
            "envelope",
            json!({"payloadType": "x", "payload": "e30", "signatures": []}),
        ),
        ("question", json!("QTEXT-forged")),
        ("worktree", json!("/somewhere/else")),
        ("session_id", json!("another-session")),
    ];
    let nonces = rig.render_many(extras.len()).await;
    rig.arm();
    for ((name, value), nonce) in extras.iter().zip(&nonces) {
        let click = Click {
            display: nonce,
            option: "a",
            note: None,
        };
        let mut body = rig.body_for(&rig.paired, click, click).await;
        body[*name] = value.clone();
        let reply = rig
            .post("/api/v1/consent", Some(&rig.paired.cookie), &body)
            .await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST.as_u16(),
            "an extra `{name}`"
        );
    }
    rig.assert_nothing_signed();
    for method in ["PUT", "PATCH", "DELETE", "GET"] {
        let reply = rig
            .send(
                method,
                "/api/v1/consent",
                &[("origin", ORIGIN), ("sec-fetch-site", "same-origin")],
                Vec::new(),
            )
            .await;
        assert!(
            matches!(reply.status, 404 | 405),
            "{method} signs nothing: {}",
            reply.status
        );
    }
    rig.assert_nothing_signed();
}

// ---------------------------------------------------------------- the checks

#[tokio::test]
async fn the_device_proof_is_checked_first() {
    let rig = Rig::new().await;
    // Everything after the proof is wrong too: no such display nonce, no arm,
    // a changed subject and an option nobody offered.
    rig.serve("assumed", &question(|r| r["question"] = json!("changed")));
    let stranger = support::Device::new();
    let who = support::Paired {
        id: rig.paired.id.clone(),
        cookie: rig.paired.cookie.clone(),
        device: stranger,
    };
    let click = Click {
        display: "no-such-display-nonce",
        option: "z",
        note: None,
    };
    let reply = rig.click_signed(&who, click, click).await;
    rig.assert_refused_for(&reply, 403, "device_proof", None);
}

#[tokio::test]
async fn the_device_proof_binds_the_option_the_note_the_nonce_and_the_device() {
    fn honest(nonce: &str) -> Click<'_> {
        Click {
            display: nonce,
            option: "a",
            note: Some("fine"),
        }
    }

    let rig = Rig::new().await;
    let nonces = rig.render_many(5).await;
    rig.arm();

    // An option changed after signing.
    let sent = Click {
        option: "b",
        ..honest(&nonces[0])
    };
    let reply = rig
        .click_signed(&rig.paired, sent, honest(&nonces[0]))
        .await;
    rig.assert_refused(&reply, 403, "device_proof");

    // A note changed after signing.
    let sent = Click {
        note: Some("changed"),
        ..honest(&nonces[1])
    };
    let reply = rig
        .click_signed(&rig.paired, sent, honest(&nonces[1]))
        .await;
    rig.assert_refused(&reply, 403, "device_proof");

    // A note dropped after signing.
    let sent = Click {
        note: None,
        ..honest(&nonces[2])
    };
    let reply = rig
        .click_signed(&rig.paired, sent, honest(&nonces[2]))
        .await;
    rig.assert_refused(&reply, 403, "device_proof");

    // A key of another browser under this browser's cookie.
    let thief = support::Paired {
        id: rig.paired.id.clone(),
        cookie: rig.paired.cookie.clone(),
        device: support::Device::new(),
    };
    let reply = rig
        .click_signed(&thief, honest(&nonces[3]), honest(&nonces[3]))
        .await;
    rig.assert_refused(&reply, 403, "device_proof");

    // A proof over another display nonce.
    let reply = rig
        .click_signed(&rig.paired, honest(&nonces[4]), honest(&nonces[3]))
        .await;
    rig.assert_refused(&reply, 403, "device_proof");
}

#[tokio::test]
async fn a_replayed_device_proof_is_refused() {
    let rig = Rig::new().await;
    let nonces = rig.render_many(2).await;
    rig.arm();
    let click = Click {
        display: &nonces[0],
        option: "a",
        note: None,
    };
    let body = rig.body_for(&rig.paired, click, click).await;
    let first = rig
        .post("/api/v1/consent", Some(&rig.paired.cookie), &body)
        .await;
    assert_eq!(first.status, 200, "{}", first.text());

    // The same challenge and signature, carried to a view that was never used.
    let mut replay = body.clone();
    replay["display_nonce"] = json!(nonces[1]);
    let again = rig
        .post("/api/v1/consent", Some(&rig.paired.cookie), &replay)
        .await;
    assert_eq!(again.status, 403, "{}", again.text());
    assert_eq!(again.verdict().reason.as_deref(), Some("device_proof"));
    assert_eq!(rig.deliveries().len(), 1, "one effect");
}

#[tokio::test]
async fn the_display_nonce_is_checked_second() {
    let rig = Rig::new().await;
    // A good proof, an option nobody offered and a changed subject: the
    // nonce is the first of the three to fail.
    rig.serve("assumed", &question(|r| r["question"] = json!("changed")));
    let click = Click {
        display: "no-such-display-nonce",
        option: "z",
        note: None,
    };
    let reply = rig.click(click).await;
    rig.assert_refused_for(&reply, 403, "display_nonce", None);
}

#[tokio::test]
async fn click_before_arm_refused() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    rig.assert_refused(&reply, 403, "too_early");
}

#[tokio::test]
async fn a_click_before_the_arm_is_refused_before_the_subject_and_the_option_are_looked_at() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.serve("withdrawn", &question(|r| r["question"] = json!("changed")));
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "z",
            note: None,
        })
        .await;
    rig.assert_refused(&reply, 403, "too_early");
}

#[tokio::test]
async fn a_display_nonce_lives_ten_minutes() {
    let rig = Rig::new().await;
    let nonces = rig.render_many(2).await;
    rig.clock.advance(Duration::from_secs(9 * 60 + 59));
    let inside = rig
        .click(Click {
            display: &nonces[0],
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(inside.status, 200, "{}", inside.text());
    rig.clock.advance(Duration::from_secs(2));
    let outside = rig
        .click(Click {
            display: &nonces[1],
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(outside.status, 403, "{}", outside.text());
    assert_eq!(outside.verdict().reason.as_deref(), Some("display_nonce"));
    assert_eq!(rig.deliveries().len(), 1, "the late click signed nothing");
}

#[tokio::test]
async fn display_nonce_single_use() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    let click = Click {
        display: &nonce,
        option: "a",
        note: None,
    };
    let first = rig.click(click).await;
    assert_eq!(first.status, 200, "{}", first.text());
    let second = rig.click(click).await;
    assert_eq!(second.status, 403, "{}", second.text());
    assert_eq!(second.verdict().reason.as_deref(), Some("display_nonce"));
    assert_eq!(rig.deliveries().len(), 1, "the record is answered once");
    assert_eq!(rig.consents().len(), 1, "and signed once");
}

#[tokio::test]
async fn the_display_nonce_is_bound_to_the_pairing() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    let other = rig.pair_in(support::Device::new()).await;
    assert_ne!(other.id, rig.paired.id);
    rig.arm();
    let reply = rig
        .click_signed(
            &other,
            Click {
                display: &nonce,
                option: "a",
                note: None,
            },
            Click {
                display: &nonce,
                option: "a",
                note: None,
            },
        )
        .await;
    assert_eq!(reply.status, 403, "{}", reply.text());
    assert_eq!(reply.verdict().reason.as_deref(), Some("display_nonce"));
    rig.assert_nothing_signed();
    // The nonce is still its owner's.
    let owned = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(owned.status, 200, "{}", owned.text());
}

#[tokio::test]
async fn a_changed_subject_is_refused_stale_before_the_option_is_looked_at() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    rig.serve(
        "assumed",
        &question(|r| r["rationale"] = json!("changed after the render")),
    );
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "z",
            note: None,
        })
        .await;
    rig.assert_refused(&reply, 409, "stale");
}

#[tokio::test]
async fn a_subject_the_session_serves_unshowable_at_the_click_is_refused_unshowable() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    rig.serve(
        "parked",
        &question(|r| r["question"] = json!("changed a\u{200b}b")),
    );
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    rig.assert_refused(&reply, 422, "unshowable");
}

#[tokio::test]
async fn a_note_over_the_bound_is_refused_and_nothing_is_signed() {
    let rig = Rig::new().await;
    let nonces = rig.render_many(2).await;
    rig.arm();
    let long = "n".repeat(2_001);
    let reply = rig
        .click(Click {
            display: &nonces[0],
            option: "a",
            note: Some(&long),
        })
        .await;
    assert_eq!(reply.status, 400, "{}", reply.text());
    rig.assert_nothing_signed();
    let at_bound = "n".repeat(2_000);
    let taken = rig
        .click(Click {
            display: &nonces[1],
            option: "a",
            note: Some(&at_bound),
        })
        .await;
    assert_eq!(taken.status, 200, "{}", taken.text());
}

#[tokio::test]
async fn a_record_that_is_no_longer_open_is_refused_not_open() {
    let rig = Rig::new().await;
    let states = ["superseded", "withdrawn", "applied", "frozen", "answered"];
    let nonces = rig.render_many(states.len()).await;
    rig.arm();
    for (state, nonce) in states.iter().zip(&nonces) {
        rig.serve(state, &question(|_| {}));
        // An option nobody offered: the state is looked at first.
        let reply = rig
            .click(Click {
                display: nonce,
                option: "z",
                note: None,
            })
            .await;
        assert_eq!(reply.status, 409, "{state}: {}", reply.text());
        assert_eq!(
            reply.verdict().reason.as_deref(),
            Some("not_open"),
            "{state}"
        );
    }
    rig.assert_nothing_signed();
    assert_eq!(rig.refusals().len(), states.len());
}

#[tokio::test]
async fn an_open_record_is_taken_parked_or_assumed() {
    let rig = Rig::new().await;
    let nonces = rig.render_many(2).await;
    rig.arm();
    for (state, nonce) in ["parked", "assumed"].iter().zip(&nonces) {
        rig.serve(state, &question(|_| {}));
        let reply = rig
            .click(Click {
                display: nonce,
                option: "a",
                note: None,
            })
            .await;
        assert_eq!(reply.status, 200, "{state}: {}", reply.text());
    }
}

// --------------------------------------------------------------- the delivery

#[tokio::test]
async fn delivery_applied_is_logged_delivered() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let (_, done) = only(rig.delivered());
    assert_eq!(done.outcome, hex::gate::proto::Delivery::Applied);
}

#[tokio::test]
async fn delivery_refused_is_logged_delivered_with_the_reason() {
    let rig = Rig::new().await;
    rig.deliver(Scripted::json(
        200,
        &json!({"outcome": "refused", "reason": "replay"}),
    ));
    let nonce = rig.render().await;
    rig.arm();
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let verdict = reply.verdict();
    assert_eq!(verdict.outcome, hex::gate::proto::ConsentOutcome::Refused);
    assert_eq!(verdict.reason.as_deref(), Some("replay"));
    let (_, done) = only(rig.delivered());
    assert_eq!(done.outcome, hex::gate::proto::Delivery::Refused);
    assert_eq!(done.reason.as_deref(), Some("replay"));
    assert_eq!(rig.consents().len(), 1, "the signed entry stays");
}

#[tokio::test]
async fn a_read_only_session_answering_policy_is_a_refused_delivery() {
    let rig = Rig::new().await;
    rig.deliver(Scripted::json(
        403,
        &json!({"error": {"class": "policy", "retryable": false, "message": "console is read-only"}}),
    ));
    let nonce = rig.render().await;
    rig.arm();
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    let verdict = reply.verdict();
    assert_eq!(verdict.outcome, hex::gate::proto::ConsentOutcome::Refused);
    assert_eq!(verdict.reason.as_deref(), Some("policy"));
    let (_, done) = only(rig.delivered());
    assert_eq!(done.outcome, hex::gate::proto::Delivery::Refused);
    assert_eq!(done.reason.as_deref(), Some("policy"));
}

#[tokio::test]
async fn delivery_unavailable_is_logged_delivered_and_answered_502() {
    let rig = Rig::new().await;
    rig.deliver(Scripted::json(
        503,
        &json!({"error": {"class": "unavailable", "retryable": true, "message": "not ready"}}),
    ));
    let nonce = rig.render().await;
    rig.arm();
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(reply.status, 502, "{}", reply.text());
    assert_eq!(reply.json()["outcome"], json!("unavailable"));
    let (signed, _) = only(rig.consents());
    let (after, done) = only(rig.delivered());
    assert!(
        after.seq > signed.seq,
        "signed before the delivery was tried"
    );
    assert_eq!(done.outcome, hex::gate::proto::Delivery::Unavailable);
}

#[tokio::test]
async fn a_session_that_cannot_be_reached_for_the_subject_signs_nothing() {
    let rig = Rig::new().await;
    let nonce = rig.render().await;
    rig.arm();
    rig.session
        .script("GET", &support::subject_path(), Scripted::status(500));
    let reply = rig
        .click(Click {
            display: &nonce,
            option: "a",
            note: None,
        })
        .await;
    assert_eq!(reply.status, 502, "{}", reply.text());
    assert_eq!(reply.json()["outcome"], json!("unavailable"));
    rig.assert_nothing_signed();
}

#[tokio::test]
async fn the_router_without_a_consent_module_refuses_both_routes() {
    use tower::ServiceExt as _;
    let (state, _fakes) =
        crate::common::state_fakes::fakes(hex::gate_daemon::state::StaticConfig::default());
    let app = hex::gate_daemon::consent::router(state);
    for (method, path) in [
        (
            "GET",
            format!("/confirm/{}/{}", support::SERVER, support::DECISION),
        ),
        ("POST", "/api/v1/consent".to_owned()),
    ] {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(&path)
            .header("host", support::HOST)
            .body(axum::body::Body::empty())
            .expect("request");
        let Ok(response) = app.clone().oneshot(request).await;
        assert_eq!(
            response.status(),
            StatusCode::NOT_IMPLEMENTED,
            "{method} {path}"
        );
    }
}
