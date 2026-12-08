//! Pairing: how a browser becomes the human's browser. Triggers and the
//! platform rule, the file page, the single-use code and finish token, the
//! cookie, the pairings file and its cap, manual pairing at the terminal,
//! unpair, the device proof against the `WebCrypto` vectors, repair and renew.
//!
//! The origin layer wraps these routes in the daemon: here a request is sent
//! as if it had already passed it. Time, the opener and the socket owner are
//! injected, so no test sleeps and none starts a browser. Keys, codes and
//! cookies are made at run time. The terminal question is answered through
//! a reader and a writer, not a pseudo-terminal: the crate has no pty crate.

use std::io::Cursor;

use base64::Engine as _;
use hex::gate_daemon::pair::{
    self, Blocked, MAX_PAIRINGS, Offer, Os, Platform, ProofError, Settings, Skip, Trigger,
};
use hex::gate_daemon::state::{HostMode, Pairings, StaticConfig};
use serde_json::{Value, json};

#[path = "gate_common/mod.rs"]
mod common;

#[cfg(test)]
mod support {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use axum::Router;
    use axum::body::Body;
    use axum::http::{HeaderMap, Request};
    use base64::Engine as _;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
    use hex::gate::proto::{self, SessionSummary};
    use hex::gate_daemon::pair::{Opener, Pairing, Platform, Revoke, Settings, WallClock};
    use hex::gate_daemon::state::{GateState, StaticConfig};
    use hex_testkit::gate::{GateEnv, SocketSet, sha256_hex};
    use http_body_util::BodyExt;
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::{Signature, SigningKey};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::Os;
    use crate::common::state_fakes::{Fakes, fakes};

    pub(crate) const HOST: &str = "hex-gate.localhost:7741";
    pub(crate) const START_MS: u64 = 1_800_000_000_000;
    pub(crate) const DAY_MS: u64 = 86_400_000;
    pub(crate) const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64) Test/1.0";

    pub(crate) struct TestClock(AtomicU64);

    impl TestClock {
        pub(crate) fn advance(&self, ms: u64) {
            self.0.fetch_add(ms, Ordering::SeqCst);
        }
    }

    impl WallClock for TestClock {
        fn now_ms(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// Records every path the opener is handed; it can be told to fail.
    #[derive(Default)]
    pub(crate) struct Recorder {
        opened: Mutex<Vec<PathBuf>>,
        pub(crate) fail: AtomicBool,
    }

    impl Recorder {
        pub(crate) fn opened(&self) -> Vec<PathBuf> {
            self.opened
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl Opener for Recorder {
        fn open(&self, file: &Path) -> io::Result<()> {
            self.opened
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(file.to_owned());
            if self.fail.load(Ordering::SeqCst) {
                Err(io::Error::other("no browser"))
            } else {
                Ok(())
            }
        }
    }

    /// The owner of the sockets: every revoke closes the whole fake set.
    pub(crate) struct Closer {
        pub(crate) sockets: Arc<SocketSet>,
        calls: Mutex<Vec<(String, u16)>>,
    }

    impl Closer {
        pub(crate) fn calls(&self) -> Vec<(String, u16)> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl Revoke for Closer {
        fn revoke(&self, pairing: &str, close_code: u16) {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((pairing.to_owned(), close_code));
            self.sockets.close_all(close_code);
        }
    }

    pub(crate) fn linux() -> Platform {
        Platform {
            os: Os::Linux,
            display: true,
            wsl: false,
            ssh: false,
            macos_major: None,
        }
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

        /// The first `Set-Cookie` line, whole.
        pub(crate) fn set_cookie(&self) -> Option<String> {
            self.headers
                .get("set-cookie")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        }

        /// The value of the `hex_gate` cookie this reply sets.
        pub(crate) fn cookie(&self) -> Option<String> {
            let line = self.set_cookie()?;
            let first = line.split(';').next()?;
            first.strip_prefix("hex_gate=").map(str::to_owned)
        }

        /// The class of the error object.
        pub(crate) fn class(&self) -> String {
            self.json()["error"]["class"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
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

        pub(crate) fn sign(&self, message: &[u8]) -> Vec<u8> {
            let signature: Signature = self.key.sign(message);
            signature.to_bytes().to_vec()
        }

        /// The signature of the device proof, as the page sends it.
        pub(crate) fn proof(&self, purpose: &str, nonce: &str, binding: &str) -> String {
            let message = format!("hex-gate.device.v1\n{purpose}\n{nonce}\n{binding}");
            B64.encode(self.sign(message.as_bytes()))
        }
    }

    /// A browser that completed pairing.
    pub(crate) struct Paired {
        pub(crate) id: String,
        pub(crate) cookie: String,
        pub(crate) device: Device,
    }

    pub(crate) struct Rig {
        pub(crate) env: GateEnv,
        pub(crate) fakes: Fakes,
        pub(crate) state: Arc<GateState>,
        pub(crate) clock: Arc<TestClock>,
        pub(crate) opener: Arc<Recorder>,
        pub(crate) closer: Arc<Closer>,
        pub(crate) pairing: Arc<Pairing>,
        pub(crate) router: Router,
    }

    impl Rig {
        pub(crate) fn new() -> Self {
            Self::build(linux(), StaticConfig::default(), |_| {})
        }

        pub(crate) fn on(platform: Platform) -> Self {
            Self::build(platform, StaticConfig::default(), |_| {})
        }

        pub(crate) fn build(
            platform: Platform,
            config: StaticConfig,
            before: impl FnOnce(&GateEnv),
        ) -> Self {
            let env = GateEnv::new().expect("env");
            before(&env);
            let (state, fakes) = fakes(config);
            let clock = Arc::new(TestClock(AtomicU64::new(START_MS)));
            let opener = Arc::new(Recorder::default());
            let closer = Arc::new(Closer {
                sockets: Arc::new(SocketSet::new()),
                calls: Mutex::new(Vec::new()),
            });
            let pairing = Pairing::new(
                Settings {
                    state_dir: env.state_dir(),
                    run_dir: env.run_dir(),
                    platform,
                    opener: opener.clone(),
                    clock: clock.clone(),
                    revoke: closer.clone(),
                },
                &state,
            )
            .expect("pairing");
            let router = pairing.router();
            Self {
                env,
                fakes,
                state,
                clock,
                opener,
                closer,
                pairing,
                router,
            }
        }

        /// A second daemon on the same directories and the same clock.
        pub(crate) fn restart(&mut self, platform: Platform) {
            self.pairing = Pairing::new(
                Settings {
                    state_dir: self.env.state_dir(),
                    run_dir: self.env.run_dir(),
                    platform,
                    opener: self.opener.clone(),
                    clock: self.clock.clone(),
                    revoke: self.closer.clone(),
                },
                &self.state,
            )
            .expect("pairing");
            self.router = self.pairing.router();
        }

        pub(crate) fn advance(&self, ms: u64) {
            self.clock.advance(ms);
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
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
            {
                builder = builder.header("user-agent", BROWSER);
            }
            for (name, value) in headers {
                builder = builder.header(*name, *value);
            }
            let request = builder.body(Body::from(body)).expect("request");
            let Ok(response) = self.router.clone().oneshot(request).await;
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

        pub(crate) async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
            let cookie = cookie.map(|value| format!("hex_gate={value}"));
            let mut headers = Vec::new();
            if let Some(cookie) = &cookie {
                headers.push(("cookie", cookie.as_str()));
            }
            self.send("GET", path, &headers, Vec::new()).await
        }

        pub(crate) async fn post_json(
            &self,
            path: &str,
            cookie: Option<&str>,
            body: &Value,
        ) -> Reply {
            let cookie = cookie.map(|value| format!("hex_gate={value}"));
            let mut headers = vec![
                ("content-type", "application/json"),
                ("accept", "application/json"),
            ];
            if let Some(cookie) = &cookie {
                headers.push(("cookie", cookie.as_str()));
            }
            self.send("POST", path, &headers, body.to_string().into_bytes())
                .await
        }

        /// The file page's own submission: a form navigation.
        pub(crate) async fn submit_code(&self, code: &str) -> Reply {
            self.send(
                "POST",
                "/pair",
                &[
                    ("content-type", "application/x-www-form-urlencoded"),
                    ("accept", "text/html"),
                ],
                format!("code={code}").into_bytes(),
            )
            .await
        }

        /// Offers a pairing by the CLI and returns the code on the file page.
        pub(crate) fn offer_code(&self) -> String {
            let file = match self.pairing.offer(super::Trigger::Cli) {
                super::Offer::Opened { file } => file,
                other @ super::Offer::Skipped(_) => panic!("an offer was expected: {other:?}"),
            };
            code_of(&file)
        }

        /// A finish token: the code of a fresh offer, submitted.
        pub(crate) async fn fresh_token(&self) -> String {
            let reply = self.submit_code(&self.offer_code()).await;
            assert_eq!(reply.status, 200, "{}", reply.text());
            meta(&reply.text(), "hex-finish").expect("a finish token on the page")
        }

        pub(crate) async fn finish(&self, token: &str, jwk: &Value) -> Reply {
            self.post_json("/pair/finish", None, &json!({"token": token, "jwk": jwk}))
                .await
        }

        /// The whole automatic flow for `device`.
        pub(crate) async fn pair_in(&self, device: Device) -> Paired {
            let token = self.fresh_token().await;
            let reply = self.finish(&token, &device.jwk()).await;
            assert_eq!(reply.status, 200, "{}", reply.text());
            Paired {
                id: reply.json()["pairing"]
                    .as_str()
                    .expect("a pairing id")
                    .to_owned(),
                cookie: reply.cookie().expect("a cookie"),
                device,
            }
        }

        /// Every audit entry written so far.
        pub(crate) fn audit(&self) -> Vec<Value> {
            let chain = self
                .fakes
                .audit
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (1..=u64::try_from(chain.len()).unwrap_or(0))
                .filter_map(|seq| chain.line(seq))
                .map(|line| serde_json::from_slice(line).expect("audit line"))
                .collect()
        }

        pub(crate) fn audit_of(&self, event: &str) -> Vec<Value> {
            self.audit()
                .into_iter()
                .filter(|line| line["event"] == json!(event))
                .collect()
        }

        pub(crate) fn pairings_file(&self) -> Value {
            let bytes = fs::read(self.env.state_dir().join("pairings.json")).expect("pairings");
            serde_json::from_slice(&bytes).expect("pairings json")
        }

        pub(crate) fn offer_file(&self) -> Value {
            let bytes = fs::read(self.env.state_dir().join("pair-offer.json")).expect("offer");
            serde_json::from_slice(&bytes).expect("offer json")
        }

        pub(crate) fn summaries(&self) -> Vec<SessionSummary> {
            self.fakes
                .registry
                .server_ids()
                .iter()
                .filter_map(|id| self.fakes.registry.summary(id))
                .map(|summary| proto::from_slice(summary.to_string().as_bytes()).expect("summary"))
                .collect()
        }
    }

    /// The scripted summary of a session with one open decision per class.
    pub(crate) fn summary(server_id: &str, classes: &[&str]) -> Value {
        let decisions: Vec<Value> = classes
            .iter()
            .enumerate()
            .map(|(at, class)| {
                json!({
                    "id": format!("d{at}"),
                    "class": class,
                    "title": "A question",
                    "created": "2027-01-15T08:00:00Z",
                })
            })
            .collect();
        json!({
            "schema_version": 1,
            "server_id": server_id,
            "session_id": "sess",
            "worktree": "/work",
            "client": {"name": "claude", "version": "2"},
            "state": "live",
            "read_only": false,
            "total": decisions.len(),
            "decisions": decisions,
            "inbox": {"pending": 0},
            "truncated": false,
        })
    }

    /// The code the file page carries.
    pub(crate) fn code_of(file: &Path) -> String {
        let page = fs::read_to_string(file).expect("the file page");
        let (_, rest) = page
            .split_once("name=\"code\" value=\"")
            .expect("a code field");
        rest.split_once('"')
            .expect("the end of the code")
            .0
            .to_owned()
    }

    /// The `content` of `<meta name="NAME" content="…">`.
    pub(crate) fn meta(page: &str, name: &str) -> Option<String> {
        let (_, rest) = page.split_once(&format!("<meta name=\"{name}\" content=\""))?;
        Some(rest.split_once('"')?.0.to_owned())
    }

    pub(crate) fn sha256_of(text: &str) -> String {
        sha256_hex(text.as_bytes())
    }

    /// An environment lookup over fixed pairs.
    pub(crate) fn env<'a>(
        pairs: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| std::ffi::OsString::from(*value))
        }
    }

    #[cfg(unix)]
    pub(crate) fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).expect("metadata").permissions().mode() & 0o777
    }
}

use support::{DAY_MS, Device, Rig, START_MS, code_of, env, linux, meta, sha256_of, summary};

#[cfg(test)]
fn pair_files(rig: &Rig) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(rig.env.run_dir())
        .expect("run dir")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("pair-")
                        && std::path::Path::new(name)
                            .extension()
                            .is_some_and(|extension| extension == "html")
                })
        })
        .collect();
    files.sort();
    files
}

// ---------------------------------------------------------------- platform

#[test]
fn the_platform_rule_needs_a_display_off_wsl_and_off_ssh() {
    let on = |os: Os, vars: &[(&str, &str)]| Platform::from_env(os, None, env(vars));

    assert_eq!(
        on(Os::Linux, &[("DISPLAY", ":0")]).browser_allowed(),
        Ok(())
    );
    assert_eq!(
        on(Os::Linux, &[("WAYLAND_DISPLAY", "wayland-0")]).browser_allowed(),
        Ok(())
    );
    assert_eq!(
        on(Os::Linux, &[]).browser_allowed(),
        Err(Blocked::NoDisplay)
    );
    assert_eq!(
        on(Os::Linux, &[("DISPLAY", "")]).browser_allowed(),
        Err(Blocked::NoDisplay)
    );
    for wsl in [
        ("WSL_DISTRO_NAME", "Ubuntu"),
        ("WSL_INTEROP", "/run/WSL/1_interop"),
    ] {
        assert_eq!(
            on(Os::Linux, &[("DISPLAY", ":0"), wsl]).browser_allowed(),
            Err(Blocked::Wsl),
            "{wsl:?}"
        );
    }
    assert_eq!(
        on(
            Os::Linux,
            &[
                ("DISPLAY", ":0"),
                ("SSH_CONNECTION", "10.0.0.2 5000 10.0.0.1 22")
            ]
        )
        .browser_allowed(),
        Err(Blocked::Ssh)
    );
    // The two desktops need no display variable, and SSH still rules them out.
    for os in [Os::Macos, Os::Windows] {
        assert_eq!(on(os, &[]).browser_allowed(), Ok(()), "{os:?}");
        assert_eq!(
            on(os, &[("SSH_CONNECTION", "10.0.0.2 5000 10.0.0.1 22")]).browser_allowed(),
            Err(Blocked::Ssh),
            "{os:?}"
        );
    }
}

#[test]
fn a_debug_opener_stands_for_the_display_and_nothing_else() {
    if !cfg!(debug_assertions) {
        return;
    }
    let env_ = Rig::new().env;
    let settings = |vars: &[(&str, &str)]| {
        Settings::from_env(env_.state_dir(), env_.run_dir(), env(vars)).platform
    };
    assert!(settings(&[("HEX_GATE_OPENER", "/usr/bin/true")]).display);
    let blocked = settings(&[
        ("HEX_GATE_OPENER", "/usr/bin/true"),
        ("SSH_CONNECTION", "10.0.0.2 5000 10.0.0.1 22"),
    ]);
    assert_eq!(blocked.browser_allowed(), Err(Blocked::Ssh));
    if Os::current() == Os::Linux {
        assert!(!settings(&[]).display, "no stub and no display variable");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn the_opener_stub_receives_a_path_and_never_the_code() {
    use std::os::unix::fs::PermissionsExt;
    if !cfg!(debug_assertions) {
        return;
    }
    let rig = Rig::new();
    let log = rig.env.root().join("opened.log");
    let script = rig.env.root().join("opener.sh");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{}'\n", log.display()),
    )
    .expect("script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).expect("mode");
    let script_text = script.display().to_string();
    let settings = Settings::from_env(
        rig.env.state_dir(),
        rig.env.run_dir(),
        env(&[("HEX_GATE_OPENER", script_text.as_str())]),
    );
    let pairing = hex::gate_daemon::pair::Pairing::new(settings, &rig.state).expect("pairing");

    let Offer::Opened { file } = pairing.offer(Trigger::Cli) else {
        panic!("the stub opens");
    };
    let logged = std::fs::read_to_string(&log).expect("the stub ran");
    assert_eq!(logged.trim_end(), file.display().to_string());
    assert!(!logged.contains(&code_of(&file)));
}

// ----------------------------------------------------------------- offers

#[tokio::test]
async fn an_open_one_way_decision_offers_a_pairing_once_a_day() {
    let rig = Rig::new();
    rig.fakes
        .registry
        .add("srv", 4100, summary("srv", &["two_way", "one_way"]));
    let summaries = rig.summaries();

    assert!(matches!(
        rig.pairing.on_summaries(&summaries),
        Some(Offer::Opened { .. })
    ));
    assert_eq!(rig.opener.opened().len(), 1);

    rig.advance(DAY_MS - 1);
    assert_eq!(
        rig.pairing.on_summaries(&summaries),
        Some(Offer::Skipped(Skip::Recent))
    );
    assert_eq!(rig.opener.opened().len(), 1, "no second page within a day");

    rig.advance(1);
    assert!(matches!(
        rig.pairing.on_summaries(&summaries),
        Some(Offer::Opened { .. })
    ));
    assert_eq!(rig.opener.opened().len(), 2);
    assert_eq!(rig.offer_file()["last_offer_at"], json!(START_MS + DAY_MS));
}

#[tokio::test]
async fn a_two_way_decision_or_a_live_pairing_offers_nothing() {
    let rig = Rig::new();
    rig.fakes
        .registry
        .add("srv", 4100, summary("srv", &["two_way"]));
    assert_eq!(rig.pairing.on_summaries(&rig.summaries()), None);
    assert_eq!(rig.pairing.on_summaries(&[]), None);

    rig.fakes
        .registry
        .add("srv", 4100, summary("srv", &["one_way"]));
    let paired = rig.pair_in(Device::new()).await;
    let opened = rig.opener.opened().len();
    assert_eq!(
        rig.pairing.on_summaries(&rig.summaries()),
        Some(Offer::Skipped(Skip::Paired))
    );
    assert_eq!(rig.opener.opened().len(), opened);

    // Unpaired again, the same decision offers again.
    assert_eq!(rig.pairing.unpair(&[paired.id]).expect("unpaired"), 1);
    rig.advance(DAY_MS);
    assert!(matches!(
        rig.pairing.on_summaries(&rig.summaries()),
        Some(Offer::Opened { .. })
    ));
}

#[tokio::test]
async fn a_click_waits_a_minute_and_the_cli_never_waits() {
    let rig = Rig::new();
    rig.fakes
        .registry
        .add("srv", 4100, summary("srv", &["one_way"]));
    assert!(matches!(
        rig.pairing.on_summaries(&rig.summaries()),
        Some(Offer::Opened { .. })
    ));
    // A click is not held back by the day rule that an automatic offer set.
    assert!(matches!(
        rig.pairing.offer(Trigger::Click),
        Offer::Opened { .. }
    ));
    rig.advance(59_999);
    assert_eq!(
        rig.pairing.offer(Trigger::Click),
        Offer::Skipped(Skip::Recent)
    );
    rig.advance(1);
    assert!(matches!(
        rig.pairing.offer(Trigger::Click),
        Offer::Opened { .. }
    ));
    for _ in 0..3 {
        assert!(matches!(
            rig.pairing.offer(Trigger::Cli),
            Offer::Opened { .. }
        ));
    }
}

#[tokio::test]
async fn the_click_route_opens_a_page_and_hands_the_browser_nothing() {
    let rig = Rig::new();
    let reply = rig.post_json("/pair/request", None, &json!({})).await;
    assert_eq!(reply.status, 202, "{}", reply.text());
    let files = rig.opener.opened();
    assert_eq!(files.len(), 1);
    assert!(!reply.text().contains(&code_of(&files[0])));

    let again = rig.post_json("/pair/request", None, &json!({})).await;
    assert_eq!(again.status, 429);
    assert_eq!(again.class(), "rate_limited");
    assert_eq!(rig.opener.opened().len(), 1);
}

#[tokio::test]
async fn a_blocked_platform_opens_nothing_and_records_no_offer() {
    for (blocked, why) in [
        (
            Platform {
                display: false,
                ..linux()
            },
            Blocked::NoDisplay,
        ),
        (
            Platform {
                wsl: true,
                ..linux()
            },
            Blocked::Wsl,
        ),
        (
            Platform {
                ssh: true,
                ..linux()
            },
            Blocked::Ssh,
        ),
    ] {
        let rig = Rig::on(blocked);
        rig.fakes
            .registry
            .add("srv", 4100, summary("srv", &["one_way"]));
        for offer in [
            rig.pairing.on_summaries(&rig.summaries()),
            Some(rig.pairing.offer(Trigger::Cli)),
            Some(rig.pairing.offer(Trigger::Click)),
        ] {
            assert_eq!(offer, Some(Offer::Skipped(Skip::Platform(why))));
        }
        assert_eq!(rig.opener.opened(), Vec::<std::path::PathBuf>::new());
        assert_eq!(pair_files(&rig), Vec::<std::path::PathBuf>::new());
        assert!(!rig.env.state_dir().join("pair-offer.json").exists());
        rig.advance(10 * 60_000);
        assert!(!rig.pairing.stalled(), "no offer, nothing stalled");

        let click = rig.post_json("/pair/request", None, &json!({})).await;
        assert_eq!(click.status, 409);
        assert_eq!(click.class(), "conflict");
        assert!(click.text().contains("pair --manual"), "{}", click.text());
    }
    // A desktop needs no display variable.
    let mac = Rig::on(Platform {
        os: Os::Macos,
        display: false,
        ..linux()
    });
    assert!(matches!(
        mac.pairing.offer(Trigger::Cli),
        Offer::Opened { .. }
    ));
}

#[tokio::test]
async fn an_opener_that_fails_still_counts_as_an_offer() {
    let rig = Rig::new();
    rig.opener
        .fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        rig.pairing.offer(Trigger::Cli),
        Offer::Skipped(Skip::OpenFailed)
    );
    assert_eq!(rig.offer_file()["last_offer_at"], json!(START_MS));
    rig.advance(60_000);
    assert!(rig.pairing.stalled());
}

// -------------------------------------------------------------- file page

#[cfg(unix)]
#[tokio::test]
async fn the_file_page_is_private_and_carries_the_code_once() {
    let rig = Rig::new();
    let Offer::Opened { file } = rig.pairing.offer(Trigger::Cli) else {
        panic!("an offer");
    };
    assert_eq!(rig.opener.opened(), vec![file.clone()]);
    assert_eq!(file.parent(), Some(rig.env.run_dir().as_path()));
    let name = file.file_name().expect("a name").to_string_lossy();
    let id = name
        .strip_prefix("pair-")
        .and_then(|rest| rest.strip_suffix(".html"))
        .expect("pair-<id>.html");
    assert_eq!(id.len(), 16);
    assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(support::mode_of(&file), 0o600);

    let page = std::fs::read_to_string(&file).expect("page");
    let code = code_of(&file);
    assert_eq!(code.len(), 43, "256 bits as unpadded base64url");
    assert_eq!(page.matches(&code).count(), 1);
    assert!(page.starts_with("<!doctype html>"));
    assert!(page.contains("<form method=\"post\" action=\"http://hex-gate.localhost:7741/pair\">"));
    assert!(
        page.contains("<button type=\"submit\""),
        "the no-script path"
    );
    assert!(page.contains("<script>"));
    assert!(!page.contains("Safari"), "no Safari branch off macOS");
}

#[tokio::test]
async fn the_safari_branch_is_in_the_page_only_on_macos_before_26() {
    let page = |platform: Platform, config: StaticConfig| {
        let rig = Rig::build(platform, config, |_| {});
        let Offer::Opened { file } = rig.pairing.offer(Trigger::Cli) else {
            panic!("an offer");
        };
        std::fs::read_to_string(file).expect("page")
    };
    let mac = |major| Platform {
        os: Os::Macos,
        macos_major: major,
        ..linux()
    };
    let old = page(mac(Some(15)), StaticConfig::default());
    assert!(old.contains("Safari"));
    assert!(old.contains("http://localhost:7741/pair"));
    assert!(old.contains("http://hex-gate.localhost:7741/pair"));
    for platform in [mac(Some(26)), mac(None), linux()] {
        assert!(
            !page(platform, StaticConfig::default()).contains("Safari"),
            "{platform:?}"
        );
    }
    // A configured `localhost` host has nothing to switch to.
    let localhost = page(
        mac(Some(15)),
        StaticConfig {
            host_mode: HostMode::Localhost,
            ..StaticConfig::default()
        },
    );
    assert!(localhost.contains("action=\"http://localhost:7741/pair\""));
    assert!(!localhost.contains("hex-gate.localhost"));
    assert!(!localhost.contains("Safari"));
}

#[tokio::test]
async fn pairing_files_are_swept_at_start_and_when_the_code_expires() {
    let rig = Rig::build(linux(), StaticConfig::default(), |env| {
        std::fs::write(env.run_dir().join("pair-0123456789abcdef.html"), "old").expect("stale");
        std::fs::write(env.run_dir().join("gate.json"), "{}").expect("other");
    });
    assert!(pair_files(&rig).is_empty(), "a stale page is gone at start");
    assert!(
        rig.env.run_dir().join("gate.json").exists(),
        "only pairing pages are swept"
    );

    let Offer::Opened { file } = rig.pairing.offer(Trigger::Cli) else {
        panic!("an offer");
    };
    let code = code_of(&file);
    rig.advance(299_999);
    rig.pairing.maintain();
    assert!(file.exists(), "valid for the whole 300 s");
    rig.advance(1);
    rig.pairing.maintain();
    assert!(!file.exists(), "removed at the TTL");
    let late = rig.submit_code(&code).await;
    assert_eq!(late.status, 401);
    assert_eq!(late.class(), "unauthorized");
}

#[tokio::test]
async fn a_pairing_that_gets_no_post_is_reported_after_60_seconds() {
    let rig = Rig::new();
    assert!(!rig.pairing.stalled());
    let code = rig.offer_code();
    rig.advance(59_999);
    assert!(!rig.pairing.stalled());
    rig.advance(1);
    assert!(rig.pairing.stalled());
    let hint = rig.pairing.stall_hint();
    for word in ["snap", "flatpak", "pair --manual"] {
        assert!(hint.contains(word), "{hint}");
    }
    assert_eq!(rig.offer_file()["last_offer_at"], json!(START_MS));

    // Any `POST /pair`, even a refused one, shows the browser opened the page.
    assert_eq!(rig.submit_code("not-the-code").await.status, 401);
    assert!(!rig.pairing.stalled());
    assert_eq!(rig.offer_file()["last_post_at"], json!(START_MS + 60_000));
    assert_eq!(rig.submit_code(&code).await.status, 200);

    // The next offer starts the count again.
    rig.advance(1_000);
    let _ = rig.offer_code();
    rig.advance(60_000);
    assert!(rig.pairing.stalled());
}

// ------------------------------------------------------- code and finish

#[tokio::test]
async fn code_challenge_single_use() {
    let rig = Rig::new();
    let code = rig.offer_code();
    let file = rig.opener.opened()[0].clone();

    let first = rig.submit_code(&code).await;
    assert_eq!(first.status, 200);
    assert!(!file.exists(), "the page is deleted on use");
    let again = rig.submit_code(&code).await;
    assert_eq!(again.status, 401);
    assert_eq!(again.class(), "unauthorized");

    let paired = rig.pair_in(Device::new()).await;
    let challenge = |reply: support::Reply| {
        assert_eq!(reply.status, 200, "{}", reply.text());
        reply.json()["nonce"].as_str().expect("a nonce").to_owned()
    };
    let ask = || async {
        challenge(
            rig.post_json("/api/v1/challenge", Some(&paired.cookie), &json!({}))
                .await,
        )
    };

    // A good proof spends its challenge.
    let nonce = ask().await;
    let signature = paired.device.proof("enter", &nonce, "srv-1");
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", &nonce, &signature),
        Ok(())
    );
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", &nonce, &signature),
        Err(ProofError::Challenge)
    );

    // A bad proof spends it too.
    let nonce = ask().await;
    let other = Device::new().proof("enter", &nonce, "srv-1");
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", &nonce, &other),
        Err(ProofError::Signature)
    );
    let right = paired.device.proof("enter", &nonce, "srv-1");
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", &nonce, &right),
        Err(ProofError::Challenge)
    );

    // A challenge lasts 60 s and a nonce nobody issued is none.
    let nonce = ask().await;
    let signature = paired.device.proof("enter", &nonce, "srv-1");
    rig.advance(60_000);
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", &nonce, &signature),
        Err(ProofError::Challenge)
    );
    let nonce = ask().await;
    let signature = paired.device.proof("enter", &nonce, "srv-1");
    rig.advance(59_999);
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", &nonce, &signature),
        Ok(())
    );
    let made_up = paired.device.proof("enter", "AAAA", "srv-1");
    assert_eq!(
        rig.pairing
            .verify_proof(&paired.id, "enter", "srv-1", "AAAA", &made_up),
        Err(ProofError::Challenge)
    );
}

#[tokio::test]
async fn a_challenge_needs_a_paired_browser_and_a_known_purpose() {
    let rig = Rig::new();
    let unpaired = rig.post_json("/api/v1/challenge", None, &json!({})).await;
    assert_eq!(unpaired.status, 401);
    assert_eq!(unpaired.class(), "unauthorized");
    let wrong = rig
        .post_json("/api/v1/challenge", Some("not-a-cookie"), &json!({}))
        .await;
    assert_eq!(wrong.status, 401);

    let paired = rig.pair_in(Device::new()).await;
    let reply = rig
        .post_json("/api/v1/challenge", Some(&paired.cookie), &json!({}))
        .await;
    assert_eq!(reply.status, 200);
    let body = reply.json();
    assert_eq!(
        body["exp"],
        json!(std::time::Duration::from_millis(START_MS + 60_000).as_secs())
    );
    let nonce = body["nonce"].as_str().expect("a nonce");
    assert_eq!(nonce.len(), 32);
    let signature = paired.device.proof("bogus", nonce, "x");
    assert!(
        rig.pairing
            .verify_proof(&paired.id, "bogus", "x", nonce, &signature)
            .is_err(),
        "only enter, consent and renew are purposes"
    );
}

#[tokio::test]
async fn a_finish_token_works_once_and_for_60_seconds() {
    let rig = Rig::new();
    let token = rig.fresh_token().await;
    let device = Device::new();
    assert_eq!(rig.finish(&token, &device.jwk()).await.status, 200);
    let replay = rig.finish(&token, &Device::new().jwk()).await;
    assert_eq!(replay.status, 401);
    assert_eq!(replay.class(), "unauthorized");
    assert_eq!(rig.pairing.list().len(), 1);

    let token = rig.fresh_token().await;
    rig.advance(59_999);
    assert_eq!(rig.finish(&token, &Device::new().jwk()).await.status, 200);
    let token = rig.fresh_token().await;
    rig.advance(60_000);
    assert_eq!(rig.finish(&token, &Device::new().jwk()).await.status, 401);
    let nothing = rig.finish("", &device.jwk()).await;
    assert_eq!(nothing.status, 401);
    assert_eq!(rig.pairing.list().len(), 2);
}

#[tokio::test]
async fn the_pair_page_carries_the_finish_token_and_the_mode() {
    let rig = Rig::new();
    let code = rig.offer_code();
    let reply = rig.submit_code(&code).await;
    assert_eq!(reply.status, 200);
    assert!(
        reply
            .headers
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/html"))
    );
    let page = reply.text();
    assert_eq!(meta(&page, "hex-mode").as_deref(), Some("auto"));
    let token = meta(&page, "hex-finish").expect("a token");
    assert_eq!(token.len(), 43);
    assert_ne!(token, code);
    assert!(!page.contains(&code), "the code never comes back");
}

#[tokio::test]
async fn finish_sets_the_cookie_and_stores_only_its_hash() {
    let rig = Rig::new();
    let token = rig.fresh_token().await;
    let device = Device::new();
    let reply = rig.finish(&token, &device.jwk()).await;
    assert_eq!(reply.status, 200);

    let line = reply.set_cookie().expect("a cookie");
    let mut parts = line.split("; ");
    let value = parts
        .next()
        .and_then(|first| first.strip_prefix("hex_gate="))
        .expect("hex_gate")
        .to_owned();
    let mut attributes: Vec<&str> = parts.collect();
    attributes.sort_unstable();
    assert_eq!(
        attributes,
        ["HttpOnly", "Max-Age=2592000", "Path=/", "SameSite=Strict"],
        "host-only: no Domain; no Secure and no __Host- prefix, for Safari"
    );
    assert_eq!(value.len(), 43, "256 random bits as base64url");

    let id = reply.json()["pairing"].as_str().expect("an id").to_owned();
    assert!(id.starts_with('p') && id.len() == 27, "p and a ULID: {id}");

    let file = rig.pairings_file();
    assert_eq!(file["schema_version"], json!(1));
    let entries = file["pairings"].as_array().expect("pairings");
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry["id"], json!(id));
    assert_eq!(entry["origin"], json!("http://hex-gate.localhost:7741"));
    assert_eq!(entry["created"], json!("2027-01-15T08:00:00Z"));
    assert_eq!(entry["last_seen"], json!("2027-01-15T08:00:00Z"));
    assert_eq!(entry["cookie_sha256"], json!(sha256_of(&value)));
    assert_eq!(entry["device_jwk"], device.jwk());
    assert_eq!(entry["ua"], json!(support::BROWSER));
    assert!(
        !std::fs::read_to_string(rig.env.state_dir().join("pairings.json"))
            .expect("file")
            .contains(&value)
    );
    #[cfg(unix)]
    assert_eq!(
        support::mode_of(&rig.env.state_dir().join("pairings.json")),
        0o600
    );

    let logged = rig.audit_of("pair");
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0]["pairing"], json!(id));
    assert_eq!(logged[0]["origin"], json!("http://hex-gate.localhost:7741"));
    assert_eq!(logged[0]["method"], json!("auto"));
    assert!(rig.pairing.paired());
}

#[tokio::test]
async fn a_long_user_agent_is_cut_to_120_characters() {
    let rig = Rig::new();
    let token = rig.fresh_token().await;
    let agent = "U".repeat(300);
    let reply = rig
        .send(
            "POST",
            "/pair/finish",
            &[
                ("content-type", "application/json"),
                ("user-agent", agent.as_str()),
            ],
            json!({"token": token, "jwk": Device::new().jwk()})
                .to_string()
                .into_bytes(),
        )
        .await;
    assert_eq!(reply.status, 200);
    assert_eq!(
        rig.pairings_file()["pairings"][0]["ua"],
        json!("U".repeat(120))
    );
}

#[tokio::test]
async fn a_pairing_made_on_another_host_records_that_origin() {
    let config = StaticConfig {
        allowed_hosts: vec!["forward.example:9000".to_owned()],
        ..StaticConfig::default()
    };
    let rig = Rig::build(linux(), config, |_| {});
    for (host, origin) in [
        ("localhost:7741", "http://localhost:7741"),
        ("forward.example:9000", "http://forward.example:9000"),
    ] {
        let code = rig.offer_code();
        let reply = rig
            .send(
                "POST",
                "/pair",
                &[
                    ("host", host),
                    ("content-type", "application/x-www-form-urlencoded"),
                ],
                format!("code={code}").into_bytes(),
            )
            .await;
        assert_eq!(reply.status, 200, "{host}");
        let token = meta(&reply.text(), "hex-finish").expect("a token");
        let done = rig
            .send(
                "POST",
                "/pair/finish",
                &[("host", host), ("content-type", "application/json")],
                json!({"token": token, "jwk": Device::new().jwk()})
                    .to_string()
                    .into_bytes(),
            )
            .await;
        assert_eq!(done.status, 200, "{host}");
        let id = done.json()["pairing"].as_str().expect("id").to_owned();
        let listed = rig.pairing.list();
        let entry = listed.iter().find(|entry| entry.id == id).expect("listed");
        assert_eq!(entry.origin, origin);
    }
    let stranger = rig
        .send(
            "POST",
            "/pair",
            &[
                ("host", "evil.example:7741"),
                ("content-type", "application/x-www-form-urlencoded"),
            ],
            b"code=x".to_vec(),
        )
        .await;
    assert_eq!(stranger.status, 403);
}

#[tokio::test]
async fn an_authenticated_page_reissues_the_cookie_and_others_get_401() {
    let rig = Rig::new();
    let none = rig.get("/pair/lost", None).await;
    assert_eq!(none.status, 401);
    assert!(none.text().contains("This browser is not paired"));
    assert!(none.set_cookie().is_none());
    assert_eq!(rig.get("/pair/lost", Some("wrong")).await.status, 401);

    let paired = rig.pair_in(Device::new()).await;
    let page = rig.get("/pair/lost", Some(&paired.cookie)).await;
    assert_eq!(page.status, 200);
    assert!(page.text().contains("This browser lost its key"));
    assert_eq!(page.cookie().as_deref(), Some(paired.cookie.as_str()));
    let line = page.set_cookie().expect("re-issued");
    assert!(line.contains("Max-Age=2592000") && line.contains("HttpOnly"));
    assert!(rig.pairing.paired());

    // A second cookie of the same name is fine when one value is the stored one.
    let both = format!("hex_gate=stale; hex_gate={}", paired.cookie);
    let twice = rig
        .send(
            "GET",
            "/pair/lost",
            &[("cookie", both.as_str())],
            Vec::new(),
        )
        .await;
    assert_eq!(twice.status, 200);
}

#[tokio::test]
async fn the_device_key_is_read_as_a_jwk_by_hand_and_extras_are_ignored() {
    let rig = Rig::new();
    let device = Device::new();
    let mut jwk = device.jwk();
    jwk["alg"] = json!("ES256");
    jwk["ext"] = json!(true);
    jwk["key_ops"] = json!(["verify"]);
    jwk["kid"] = json!("any");
    let token = rig.fresh_token().await;
    let reply = rig.finish(&token, &jwk).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        rig.pairings_file()["pairings"][0]["device_jwk"],
        device.jwk(),
        "only kty, crv, x and y are kept"
    );

    let good = Device::new().jwk();
    let mut flipped_y = good.clone();
    let mut y = decode(good["y"].as_str().expect("y"));
    y[31] ^= 0x01;
    flipped_y["y"] = json!(base64::prelude::BASE64_URL_SAFE_NO_PAD.encode(&y));
    let cases: Vec<(&str, Value)> = vec![
        ("a private key", {
            let mut jwk = good.clone();
            jwk["d"] = json!("AAAA");
            jwk
        }),
        ("an RSA key", {
            let mut jwk = good.clone();
            jwk["kty"] = json!("RSA");
            jwk
        }),
        ("another curve", {
            let mut jwk = good.clone();
            jwk["crv"] = json!("P-384");
            jwk
        }),
        ("a short x", {
            let mut jwk = good.clone();
            jwk["x"] = json!("AAAA");
            jwk
        }),
        ("a missing y", {
            let mut jwk = good.clone();
            jwk.as_object_mut().expect("object").remove("y");
            jwk
        }),
        ("a padded x", {
            let mut jwk = good.clone();
            let x = jwk["x"].as_str().expect("x").to_owned();
            jwk["x"] = json!(format!("{x}="));
            jwk
        }),
        ("a point off the curve", flipped_y),
        ("no key", Value::Null),
    ];
    for (name, jwk) in cases {
        let token = rig.fresh_token().await;
        let reply = rig.finish(&token, &jwk).await;
        assert_eq!(reply.status, 400, "{name}");
        assert_eq!(reply.class(), "invalid_input", "{name}");
        // The token went with the attempt.
        assert_eq!(rig.finish(&token, &good).await.status, 401, "{name}");
    }
    assert_eq!(rig.pairing.list().len(), 1, "no refused key was stored");
}

#[tokio::test]
async fn persist_never_gates_pairing() {
    let rig = Rig::new();
    for persisted in [json!(false), json!(null), json!(true)] {
        let token = rig.fresh_token().await;
        let reply = rig
            .post_json(
                "/pair/finish",
                None,
                &json!({"token": token, "jwk": Device::new().jwk(), "persisted": persisted}),
            )
            .await;
        assert_eq!(reply.status, 200, "{persisted}");
    }
    let token = rig.fresh_token().await;
    let absent = rig.finish(&token, &Device::new().jwk()).await;
    assert_eq!(absent.status, 200);
    assert_eq!(rig.pairing.list().len(), 4);
}

// ------------------------------------------------------- limits and sweep

#[tokio::test]
async fn ten_attempts_a_minute_then_a_lockout_after_thirty_failures() {
    let rig = Rig::new();
    let try_code = |code: String| {
        let rig = &rig;
        async move { rig.post_json("/pair", None, &json!({"code": code})).await }
    };

    for attempt in 0..10 {
        let reply = try_code(format!("wrong-{attempt}")).await;
        assert_eq!(reply.status, 401, "{attempt}");
    }
    let eleventh = try_code(rig.pairing.manual_offer().code).await;
    assert_eq!(eleventh.status, 429, "even the right code waits");
    assert_eq!(eleventh.class(), "rate_limited");
    assert!(eleventh.json()["error"]["retry_after_seconds"].is_u64());
    assert!(eleventh.headers.contains_key("retry-after"));
    assert_eq!(eleventh.json()["error"]["retryable"], json!(true));

    rig.advance(60_000);
    for attempt in 10..20 {
        assert_eq!(try_code(format!("wrong-{attempt}")).await.status, 401);
    }
    rig.advance(60_000);
    for attempt in 20..29 {
        assert_eq!(try_code(format!("wrong-{attempt}")).await.status, 401);
    }
    assert_eq!(rig.audit_of("refused"), Vec::<Value>::new());
    // The 30th failure locks `/pair`.
    assert_eq!(try_code("wrong-29".to_owned()).await.status, 401);
    let locked = rig.audit_of("refused");
    assert_eq!(locked.len(), 1);
    assert_eq!(locked[0]["route"], json!("/pair"));
    assert_eq!(locked[0]["reason"], json!("locked"));

    // A fresh code does not help while the lock holds.
    rig.advance(61_000);
    let fresh = rig.pairing.manual_offer().code;
    assert_eq!(try_code(fresh.clone()).await.status, 429);
    rig.advance(15 * 60_000 - 61_001);
    assert_eq!(try_code(fresh).await.status, 429);
    rig.advance(1);
    let fresh = rig.pairing.manual_offer().code;
    assert_eq!(try_code(fresh).await.status, 202);
    assert_eq!(rig.audit_of("refused").len(), 1, "one entry per lock");
}

#[tokio::test]
async fn a_success_counts_as_an_attempt_in_the_window() {
    let rig = Rig::new();
    let try_code = |code: String| {
        let rig = &rig;
        async move { rig.post_json("/pair", None, &json!({"code": code})).await }
    };
    for attempt in 0..9 {
        assert_eq!(try_code(format!("wrong-{attempt}")).await.status, 401);
    }
    let code = rig.pairing.manual_offer().code;
    assert_eq!(try_code(code).await.status, 202, "the tenth attempt");
    assert_eq!(try_code("wrong-10".to_owned()).await.status, 429);
}

/// The auto code is 256 bits, so its failures buy an attacker nothing and
/// must not buy a stranger the owner's own pairing: only the manual code
/// counts toward the attempt window and the lock.
#[tokio::test]
async fn bad_auto_form_posts_never_block_the_owners_own_pairing() {
    let rig = Rig::new();
    let code = rig.offer_code();
    for attempt in 0..31 {
        assert_eq!(
            rig.submit_code(&format!("wrong-{attempt}")).await.status,
            401,
            "{attempt}"
        );
    }
    let right = rig.submit_code(&code).await;
    assert_eq!(right.status, 200, "{}", right.text());
    assert!(meta(&right.text(), "hex-finish").is_some());
    assert_eq!(rig.audit_of("refused"), Vec::<Value>::new(), "no lock");
}

/// The manual code's window is untouched by the auto form: a stranger posting
/// auto codes does not spend the human's tries.
#[tokio::test]
async fn auto_form_posts_do_not_spend_the_manual_codes_attempts() {
    let rig = Rig::new();
    for attempt in 0..12 {
        assert_eq!(
            rig.submit_code(&format!("wrong-{attempt}")).await.status,
            401
        );
    }
    let offer = rig.pairing.manual_offer();
    let manual = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    assert_eq!(manual.status, 202, "{}", manual.text());
}

#[tokio::test]
async fn the_33rd_pairing_is_refused_until_one_is_unpaired() {
    let rig = Rig::new();
    let mut paired = Vec::new();
    // A token taken early still meets the cap when it finishes late.
    let early = {
        for _ in 0..(MAX_PAIRINGS - 1) {
            rig.advance(7_000);
            paired.push(rig.pair_in(Device::new()).await);
        }
        rig.advance(7_000);
        rig.fresh_token().await
    };
    rig.advance(1_000);
    paired.push(rig.pair_in(Device::new()).await);
    assert_eq!(rig.pairing.list().len(), MAX_PAIRINGS);

    let late = rig.finish(&early, &Device::new().jwk()).await;
    assert_eq!(late.status, 409);
    assert_eq!(late.class(), "conflict");
    assert!(late.text().contains("unpair one first"), "{}", late.text());

    rig.advance(7_000);
    let code = rig.offer_code();
    let refused = rig.submit_code(&code).await;
    assert_eq!(refused.status, 409, "refused before a key is made");
    assert!(refused.text().contains("unpair one first"));
    assert_eq!(rig.pairing.list().len(), MAX_PAIRINGS);

    assert_eq!(
        rig.pairing
            .unpair(&[paired.remove(0).id])
            .expect("unpaired"),
        1
    );
    rig.advance(7_000);
    let again = rig.pair_in(Device::new()).await;
    assert_ne!(again.id, "");
    assert_eq!(rig.pairing.list().len(), MAX_PAIRINGS);
}

#[tokio::test]
async fn a_pairing_unused_for_400_days_expires() {
    let rig = Rig::new();
    let paired = rig.pair_in(Device::new()).await;
    rig.advance(399 * DAY_MS);
    assert_eq!(
        rig.get("/pair/lost", Some(&paired.cookie)).await.status,
        200,
        "use renews the 400 days"
    );
    rig.advance(400 * DAY_MS - 1);
    rig.pairing.maintain();
    assert!(rig.pairing.paired());
    assert_eq!(rig.audit_of("revoke"), Vec::<Value>::new());

    rig.advance(1);
    rig.pairing.maintain();
    assert!(!rig.pairing.paired());
    assert_eq!(rig.pairing.list(), Vec::new());
    let revoked = rig.audit_of("revoke");
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0]["pairing"], json!(paired.id));
    assert_eq!(revoked[0]["reason"], json!("expired"));
    assert_eq!(rig.closer.calls(), [(paired.id.clone(), 4103)]);
    assert_eq!(
        rig.get("/pair/lost", Some(&paired.cookie)).await.status,
        401
    );
}

#[tokio::test]
async fn unpair_closes_the_sockets_with_4103_and_logs_a_revoke() {
    let rig = Rig::new();
    let first = rig.pair_in(Device::new()).await;
    let second = rig.pair_in(Device::new()).await;
    let socket = rig.closer.sockets.open();
    assert_eq!(rig.closer.sockets.open_count(), 1);

    assert_eq!(
        rig.pairing
            .unpair(&["p-unknown".to_owned()])
            .expect("unpaired"),
        0
    );
    assert_eq!(rig.audit_of("revoke"), Vec::<Value>::new());
    assert_eq!(
        rig.pairing
            .unpair(std::slice::from_ref(&first.id))
            .expect("unpaired"),
        1
    );
    assert_eq!(
        rig.closer.sockets.closed(),
        [(socket, pair::CLOSE_PAIRING_REVOKED)]
    );
    assert_eq!(pair::CLOSE_PAIRING_REVOKED, 4103);
    assert_eq!(rig.closer.calls(), [(first.id.clone(), 4103)]);
    let revoked = rig.audit_of("revoke");
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0]["pairing"], json!(first.id));
    assert_eq!(revoked[0]["reason"], json!("unpair"));
    assert_eq!(rig.get("/pair/lost", Some(&first.cookie)).await.status, 401);
    assert_eq!(
        rig.get("/pair/lost", Some(&second.cookie)).await.status,
        200
    );

    assert_eq!(rig.pairing.unpair_all().expect("unpaired"), 1);
    assert!(!rig.pairing.paired());
    assert_eq!(rig.closer.calls().last(), Some(&(second.id.clone(), 4103)));
    assert_eq!(rig.pairings_file()["pairings"], json!([]));
    assert_eq!(rig.pairing.unpair_all().expect("unpaired"), 0);
}

/// The file is written before the memory changes: a write that fails ends
/// nothing, so the old credential cannot outlive a restart the owner was
/// told it would not.
#[cfg(unix)]
#[tokio::test]
async fn an_unpair_whose_file_write_fails_reports_it_and_ends_nothing() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    let rig = Rig::new();
    let paired = rig.pair_in(Device::new()).await;
    let _socket = rig.closer.sockets.open();
    let state = rig.env.state_dir();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).expect("read-only state");
    let one = rig.pairing.unpair(std::slice::from_ref(&paired.id));
    let every = rig.pairing.unpair_all();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).expect("writable state");

    assert!(one.is_err(), "the failure is reported: {one:?}");
    assert!(every.is_err(), "the failure is reported: {every:?}");
    assert!(rig.pairing.paired());
    assert_eq!(rig.pairing.list().len(), 1);
    assert_eq!(
        rig.pairings_file()["pairings"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        rig.get("/pair/lost", Some(&paired.cookie)).await.status,
        200
    );
    assert_eq!(rig.audit_of("revoke"), Vec::<Value>::new());
    assert!(rig.closer.calls().is_empty(), "no socket was told");
    assert_eq!(rig.closer.sockets.closed(), Vec::<(u64, u16)>::new());
    assert_eq!(rig.closer.sockets.open_count(), 1);

    assert_eq!(rig.pairing.unpair(&[paired.id]).expect("unpaired"), 1);
    assert_eq!(rig.pairings_file()["pairings"], json!([]));
}

#[tokio::test]
async fn pairings_and_the_offer_clock_survive_a_restart_and_codes_do_not() {
    let mut rig = Rig::new();
    let paired = rig.pair_in(Device::new()).await;
    let code = rig.offer_code();
    let page = rig.opener.opened().last().cloned().expect("a page");
    assert!(page.exists());

    rig.restart(linux());
    assert!(rig.pairing.paired());
    assert_eq!(rig.pairing.list().len(), 1);
    assert_eq!(
        rig.get("/pair/lost", Some(&paired.cookie)).await.status,
        200
    );
    assert!(!page.exists(), "the page of the old run is swept");
    assert_eq!(rig.submit_code(&code).await.status, 401);

    // The day rule reads the file, not memory.
    rig.fakes
        .registry
        .add("srv", 4100, summary("srv", &["one_way"]));
    assert_eq!(rig.pairing.unpair_all().expect("unpaired"), 1);
    assert_eq!(
        rig.pairing.on_summaries(&rig.summaries()),
        Some(Offer::Skipped(Skip::Recent))
    );
}

// ----------------------------------------------------------- device proof

#[cfg(test)]
fn vectors() -> Vec<Value> {
    let file: Value = serde_json::from_str(include_str!("fixtures/webcrypto-p256-vectors.json"))
        .expect("vector file");
    file["vectors"].as_array().expect("vectors").clone()
}

#[cfg(test)]
fn decode(text: &str) -> Vec<u8> {
    base64::prelude::BASE64_URL_SAFE_NO_PAD
        .decode(text)
        .expect("base64url")
}

#[test]
fn the_device_proof_verifies_every_probe_vector() {
    let vectors = vectors();
    assert_eq!(vectors.len(), 9);
    let mut engines: Vec<String> = Vec::new();
    for vector in &vectors {
        let engine = vector["engine"].as_str().expect("engine").to_owned();
        let jwk = pair::proof::parse_jwk(&vector["jwk"]).expect("a jwk");
        let message = vector["message_utf8"].as_str().expect("message");
        let signature = decode(vector["signature_b64url"].as_str().expect("signature"));
        assert_eq!(signature.len(), 64, "{engine}: IEEE P1363");
        assert_eq!(
            pair::proof::verify(&jwk, message.as_bytes(), &signature),
            Ok(()),
            "{engine}: {message:?}"
        );

        // The message is the one C-3321 builds from purpose, nonce and binding.
        let mut parts = message.splitn(4, '\n');
        assert_eq!(parts.next(), Some("hex-gate.device.v1"));
        let (purpose, nonce, binding) = (
            parts.next().expect("purpose"),
            parts.next().expect("nonce"),
            parts.next().expect("binding"),
        );
        assert_eq!(
            pair::proof::message(purpose, nonce, binding),
            message.as_bytes(),
            "{engine}"
        );
        engines.push(engine);
    }
    engines.sort();
    engines.dedup();
    assert_eq!(engines, ["chromium", "firefox", "webkit"]);
}

#[test]
fn the_device_proof_refuses_a_flipped_byte_a_wrong_key_and_a_wrong_message() {
    let vectors = vectors();
    for vector in &vectors {
        let jwk = pair::proof::parse_jwk(&vector["jwk"]).expect("a jwk");
        let message = vector["message_utf8"].as_str().expect("message").as_bytes();
        let signature = decode(vector["signature_b64url"].as_str().expect("signature"));
        for at in [0, 1, 31, 32, 33, 63] {
            let mut bad = signature.clone();
            bad[at] ^= 0x01;
            assert!(
                pair::proof::verify(&jwk, message, &bad).is_err(),
                "signature byte {at}"
            );
        }
        for at in [0, 8, message.len() - 1] {
            let mut bad = message.to_vec();
            bad[at] ^= 0x01;
            assert!(
                pair::proof::verify(&jwk, &bad, &signature).is_err(),
                "message byte {at}"
            );
        }
        let odd: [Vec<u8>; 4] = [
            signature[..63].to_vec(),
            vec![0u8; 64],
            Vec::new(),
            [signature.clone(), vec![0]].concat(),
        ];
        for bad in &odd {
            assert!(pair::proof::verify(&jwk, message, bad).is_err());
        }
    }
    // The first vector's signature is not valid under another vector's key.
    let other = pair::proof::parse_jwk(&Device::new().jwk()).expect("a jwk");
    let first = &vectors[0];
    assert!(
        pair::proof::verify(
            &other,
            first["message_utf8"].as_str().expect("message").as_bytes(),
            &decode(first["signature_b64url"].as_str().expect("signature")),
        )
        .is_err()
    );
}

#[test]
fn a_high_s_signature_is_accepted() {
    // The order of the P-256 group, big-endian.
    const ORDER: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63,
        0x25, 0x51,
    ];
    let mirrored = |signature: &[u8]| {
        let mut out = signature.to_vec();
        let mut borrow = 0i16;
        for at in (0..32).rev() {
            let mut digit = i16::from(ORDER[at]) - i16::from(signature[32 + at]) - borrow;
            borrow = i16::from(digit < 0);
            if digit < 0 {
                digit += 256;
            }
            out[32 + at] = u8::try_from(digit).expect("a byte");
        }
        out
    };
    let device = Device::new();
    let jwk = pair::proof::parse_jwk(&device.jwk()).expect("a jwk");
    let message = pair::proof::message("enter", "nonce", "binding");
    for _ in 0..8 {
        let signature = device.sign(&message);
        let flipped = mirrored(&signature);
        assert_ne!(signature, flipped);
        // One of the two has the high half of the order for `s`.
        assert_eq!(pair::proof::verify(&jwk, &message, &signature), Ok(()));
        assert_eq!(pair::proof::verify(&jwk, &message, &flipped), Ok(()));
    }
}

#[test]
fn a_jwk_is_parsed_strictly_but_its_extras_are_ignored() {
    let device = Device::new();
    let mut with_extras = device.jwk();
    with_extras["alg"] = json!("ES256");
    with_extras["ext"] = json!(true);
    let parsed = pair::proof::parse_jwk(&with_extras).expect("extras are ignored");
    assert_eq!(
        parsed,
        pair::proof::parse_jwk(&device.jwk()).expect("a jwk")
    );
    for (field, value) in [
        ("d", json!("AAAA")),
        ("kty", json!("OKP")),
        ("crv", json!("P-256K")),
        ("x", json!("short")),
        ("y", json!(5)),
    ] {
        let mut jwk = device.jwk();
        jwk[field] = value;
        assert!(pair::proof::parse_jwk(&jwk).is_err(), "{field}");
    }
    assert!(pair::proof::parse_jwk(&json!("a string")).is_err());
}

// ------------------------------------------------------------ renew, repair

#[tokio::test]
async fn renew_with_a_proof_issues_a_new_cookie_and_retires_the_old_one() {
    let rig = Rig::new();
    let paired = rig.pair_in(Device::new()).await;

    // The cookie is gone from the browser: the pairing id and the key are all it has.
    let ask = rig
        .post_json("/pair/renew", None, &json!({"pairing": paired.id}))
        .await;
    assert_eq!(ask.status, 200, "{}", ask.text());
    let nonce = ask.json()["nonce"].as_str().expect("a nonce").to_owned();
    let signature = paired.device.proof("renew", &nonce, &paired.id);
    let done = rig
        .post_json(
            "/pair/renew",
            None,
            &json!({"pairing": paired.id, "nonce": nonce, "signature": signature}),
        )
        .await;
    assert_eq!(done.status, 200, "{}", done.text());
    assert_eq!(done.json()["pairing"], json!(paired.id));
    let fresh = done.cookie().expect("a new cookie");
    assert_ne!(fresh, paired.cookie);
    let line = done.set_cookie().expect("cookie line");
    assert!(line.contains("Max-Age=2592000") && line.contains("HttpOnly"));

    assert_eq!(rig.get("/pair/lost", Some(&fresh)).await.status, 200);
    assert_eq!(
        rig.get("/pair/lost", Some(&paired.cookie)).await.status,
        401
    );
    assert_eq!(
        rig.pairings_file()["pairings"][0]["cookie_sha256"],
        json!(sha256_of(&fresh))
    );
    let logged = rig.audit_of("pair");
    assert_eq!(logged.last().expect("an entry")["method"], json!("renew"));
    assert_eq!(rig.pairing.list().len(), 1);
}

#[tokio::test]
async fn renew_without_a_proof_of_the_key_is_refused() {
    let rig = Rig::new();
    let paired = rig.pair_in(Device::new()).await;
    let challenge = || async {
        rig.post_json("/pair/renew", None, &json!({"pairing": paired.id}))
            .await
            .json()["nonce"]
            .as_str()
            .expect("a nonce")
            .to_owned()
    };
    let attempt = |nonce: String, signature: String| {
        let id = paired.id.clone();
        let rig = &rig;
        async move {
            rig.post_json(
                "/pair/renew",
                None,
                &json!({"pairing": id, "nonce": nonce, "signature": signature}),
            )
            .await
        }
    };

    let nonce = challenge().await;
    let stranger = Device::new().proof("renew", &nonce, &paired.id);
    assert_eq!(attempt(nonce, stranger).await.status, 401, "another key");

    let nonce = challenge().await;
    let wrong_purpose = paired.device.proof("enter", &nonce, &paired.id);
    assert_eq!(
        attempt(nonce, wrong_purpose).await.status,
        401,
        "another purpose"
    );

    let nonce = challenge().await;
    let wrong_binding = paired.device.proof("renew", &nonce, "p-someone-else");
    assert_eq!(
        attempt(nonce, wrong_binding).await.status,
        401,
        "another pairing"
    );

    let nonce = challenge().await;
    let good = paired.device.proof("renew", &nonce, &paired.id);
    assert_eq!(attempt(nonce.clone(), good.clone()).await.status, 200);
    assert_eq!(attempt(nonce, good).await.status, 401, "a replay");

    let nonce = challenge().await;
    let late = paired.device.proof("renew", &nonce, &paired.id);
    rig.advance(60_000);
    assert_eq!(attempt(nonce, late).await.status, 401, "after 60 s");

    let unknown = rig
        .post_json("/pair/renew", None, &json!({"pairing": "p-nobody"}))
        .await;
    assert_eq!(unknown.status, 401, "no challenge for a pairing nobody has");
    assert_eq!(rig.pairing.list().len(), 1);
}

#[tokio::test]
async fn repair_opens_a_page_at_most_once_in_five_minutes_and_a_cookie_cannot_enrol_a_key() {
    let rig = Rig::new();
    let old = rig.pair_in(Device::new()).await;
    let before = rig.opener.opened().len();

    let nobody = rig.post_json("/api/v1/repair", None, &json!({})).await;
    assert_eq!(nobody.status, 401);
    assert_eq!(rig.opener.opened().len(), before);

    let first = rig
        .post_json("/api/v1/repair", Some(&old.cookie), &json!({}))
        .await;
    assert_eq!(first.status, 202, "{}", first.text());
    assert_eq!(rig.opener.opened().len(), before + 1);
    let page = rig.opener.opened().last().cloned().expect("a page");
    let code = code_of(&page);
    assert!(
        !first.text().contains(&code),
        "the page opens in the owner's browser only"
    );
    assert_eq!(
        rig.pairing.list().len(),
        1,
        "nothing is enrolled by the click"
    );

    rig.advance(299_999);
    let early = rig
        .post_json("/api/v1/repair", Some(&old.cookie), &json!({}))
        .await;
    assert_eq!(early.status, 429);
    assert_eq!(early.class(), "rate_limited");
    assert_eq!(rig.opener.opened().len(), before + 1);

    // The page pairs the new key and replaces the pairing whose key was lost.
    let reply = rig.submit_code(&code).await;
    assert_eq!(reply.status, 200);
    let token = meta(&reply.text(), "hex-finish").expect("a token");
    let device = Device::new();
    let done = rig.finish(&token, &device.jwk()).await;
    assert_eq!(done.status, 200);
    let new_id = done.json()["pairing"].as_str().expect("id").to_owned();
    let listed = rig.pairing.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, new_id);
    assert_ne!(new_id, old.id);
    assert_eq!(
        rig.get("/pair/lost", done.cookie().as_deref()).await.status,
        200
    );
    assert_eq!(rig.get("/pair/lost", Some(&old.cookie)).await.status, 401);
    let methods: Vec<Value> = rig
        .audit_of("pair")
        .iter()
        .map(|line| line["method"].clone())
        .collect();
    assert_eq!(methods, [json!("auto"), json!("repair")]);
    let revoked = rig.audit_of("revoke");
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0]["pairing"], json!(old.id));
    assert_eq!(rig.closer.calls(), [(old.id.clone(), 4103)]);

    // Five minutes after the first click the next one opens again.
    rig.advance(1);
    let cookie = done.cookie().expect("cookie");
    let again = rig
        .post_json("/api/v1/repair", Some(&cookie), &json!({}))
        .await;
    assert_eq!(again.status, 202);
    assert_eq!(rig.opener.opened().len(), before + 2);
}

#[tokio::test]
async fn repair_on_a_blocked_platform_points_at_manual_pairing() {
    let mut rig = Rig::new();
    let paired = rig.pair_in(Device::new()).await;
    rig.restart(Platform {
        ssh: true,
        ..linux()
    });
    let reply = rig
        .post_json("/api/v1/repair", Some(&paired.cookie), &json!({}))
        .await;
    assert_eq!(reply.status, 409);
    assert!(reply.text().contains("pair --manual"));
}

// ------------------------------------------------------- manual pairing

fn ssh_session() -> Platform {
    Platform {
        display: false,
        ssh: true,
        ..linux()
    }
}

fn manual_rig() -> Rig {
    Rig::build(
        ssh_session(),
        StaticConfig {
            allowed_hosts: vec!["forward.example:9000".to_owned()],
            ..StaticConfig::default()
        },
        |_| {},
    )
}

#[tokio::test]
async fn manual_pairing_asks_at_the_terminal_and_y_completes() {
    let rig = manual_rig();
    assert_eq!(
        rig.pairing.offer(Trigger::Cli),
        Offer::Skipped(Skip::Platform(Blocked::Ssh)),
        "an SSH session never opens a browser"
    );
    let offer = rig.pairing.manual_offer();
    assert_eq!(offer.code.len(), 8);
    assert!(
        offer
            .code
            .bytes()
            .all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7'))
    );
    assert_eq!(
        offer.urls,
        [
            "http://hex-gate.localhost:7741/pair",
            "http://localhost:7741/pair",
            "http://forward.example:9000/pair",
        ]
    );
    assert_eq!(rig.opener.opened(), Vec::<std::path::PathBuf>::new());

    let page = rig.get("/pair", None).await;
    assert_eq!(page.status, 200);
    assert_eq!(meta(&page.text(), "hex-mode").as_deref(), Some("manual"));
    assert!(!page.text().contains(&offer.code));

    assert!(rig.pairing.pending_manual(&offer.code).is_none());
    let submitted = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    assert_eq!(submitted.status, 202, "{}", submitted.text());
    assert_eq!(submitted.json()["state"], json!("waiting"));
    let ticket = submitted.json()["ticket"]
        .as_str()
        .expect("a ticket")
        .to_owned();
    let poll = || async {
        rig.post_json("/pair", None, &json!({"ticket": ticket}))
            .await
    };
    assert_eq!(poll().await.status, 202, "nothing is approved yet");
    let second = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    assert_eq!(second.status, 401, "a code is single use");

    let pending = rig
        .pairing
        .pending_manual(&offer.code)
        .expect("a browser asks");
    assert_eq!(pending.ua, support::BROWSER);
    assert_eq!(pending.origin, "http://hex-gate.localhost:7741");
    let mut shown = Vec::new();
    let accepted =
        pair::ask_terminal(&pending, &mut Cursor::new("y\n"), &mut shown).expect("asked");
    assert!(accepted);
    assert_eq!(
        String::from_utf8(shown).expect("text"),
        format!(
            "Pair browser \"{}\" on http://hex-gate.localhost:7741? [y/N] ",
            support::BROWSER
        )
    );
    assert!(rig.pairing.confirm_manual(&offer.code, accepted).is_ok());

    let approved = poll().await;
    assert_eq!(approved.status, 200);
    assert_eq!(approved.json()["state"], json!("approved"));
    let token = approved.json()["finish"]
        .as_str()
        .expect("a token")
        .to_owned();
    assert_eq!(poll().await.status, 401, "the token is handed over once");

    assert!(!rig.pairing.paired(), "approved is not yet paired");
    let device = Device::new();
    let done = rig.finish(&token, &device.jwk()).await;
    assert_eq!(done.status, 200);
    assert!(rig.pairing.paired());
    assert_eq!(rig.audit_of("pair")[0]["method"], json!("manual"));
    assert_eq!(
        rig.get("/pair/lost", done.cookie().as_deref()).await.status,
        200
    );
}

#[tokio::test]
async fn manual_pairing_n_refuses_and_the_code_is_burned() {
    let rig = manual_rig();
    let offer = rig.pairing.manual_offer();
    let submitted = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    let ticket = submitted.json()["ticket"]
        .as_str()
        .expect("a ticket")
        .to_owned();
    let pending = rig.pairing.pending_manual(&offer.code).expect("pending");
    let mut shown = Vec::new();
    let accepted =
        pair::ask_terminal(&pending, &mut Cursor::new("N\n"), &mut shown).expect("asked");
    assert!(!accepted);
    assert!(rig.pairing.confirm_manual(&offer.code, accepted).is_ok());

    let polled = rig
        .post_json("/pair", None, &json!({"ticket": ticket}))
        .await;
    assert_eq!(polled.status, 403);
    assert_eq!(polled.class(), "unauthorized");
    assert!(!rig.pairing.paired());
    assert_eq!(rig.audit_of("pair"), Vec::<Value>::new());
    let retry = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    assert_eq!(retry.status, 401);
    assert!(rig.pairing.confirm_manual(&offer.code, true).is_err());
    assert!(rig.pairing.pending_manual(&offer.code).is_none());
}

#[test]
fn only_a_y_answers_yes_at_the_terminal() {
    let pending = pair::PendingBrowser {
        ua: "Browser".to_owned(),
        origin: "http://localhost:7741".to_owned(),
    };
    for (typed, yes) in [
        ("y\n", true),
        ("Y\n", true),
        (" y \n", true),
        ("n\n", false),
        ("N\n", false),
        ("\n", false),
        ("yes\n", false),
        ("ye\n", false),
        ("", false),
    ] {
        let mut shown = Vec::new();
        let got = pair::ask_terminal(&pending, &mut Cursor::new(typed), &mut shown).expect("asked");
        assert_eq!(got, yes, "{typed:?}");
    }
}

#[test]
fn the_prompt_cuts_the_agent_to_60_characters_and_strips_control_characters() {
    let ask = |ua: &str| {
        let pending = pair::PendingBrowser {
            ua: ua.to_owned(),
            origin: "http://localhost:7741".to_owned(),
        };
        let mut shown = Vec::new();
        pair::ask_terminal(&pending, &mut Cursor::new("N\n"), &mut shown).expect("asked");
        String::from_utf8(shown).expect("text")
    };
    let long = ask(&"A".repeat(100));
    assert!(long.contains(&format!("\"{}\"", "A".repeat(60))), "{long}");
    assert!(!long.contains(&"A".repeat(61)));
    let hostile = ask("evil\u{1b}[2J\u{7}\r\nbrowser");
    assert!(
        hostile.chars().all(|c| !c.is_control() || c == ' '),
        "{hostile:?}"
    );
    assert!(hostile.contains("evil"));
    assert_eq!(hostile.matches('\n').count(), 0, "one line, no newline");
}

/// What a hostile browser sends as its agent must not steer the human's
/// terminal: bidi controls, zero-width characters and line separators go
/// with the C0 and C1 controls.
#[test]
fn the_prompt_strips_bidi_zero_width_and_invisible_characters() {
    let pending = pair::PendingBrowser {
        ua: "Safe\u{202e}evil\u{2066}x\u{200b}y\u{feff}z\u{2028}w\u{e0041}v\u{fe0f}u\u{3164}t\u{115f}s\u{85}r"
            .to_owned(),
        origin: "http://localhost:7741".to_owned(),
    };
    let mut shown = Vec::new();
    pair::ask_terminal(&pending, &mut Cursor::new("N\n"), &mut shown).expect("asked");
    let shown = String::from_utf8(shown).expect("text");
    assert!(shown.contains("\"Safeevilxyzwvutsr\""), "{shown:?}");
    assert!(shown.is_ascii(), "only plain characters reach the terminal");
}

#[tokio::test]
async fn five_wrong_tries_burn_the_manual_code() {
    let rig = manual_rig();
    let offer = rig.pairing.manual_offer();
    for attempt in 0..5 {
        let wrong = rig
            .post_json("/pair", None, &json!({"code": format!("WRONG{attempt}A")}))
            .await;
        assert_eq!(wrong.status, 401, "{attempt}");
    }
    let right = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    assert_eq!(right.status, 401, "the code is burned");
    assert!(rig.pairing.pending_manual(&offer.code).is_none());

    let next = rig.pairing.manual_offer();
    assert_ne!(next.code, offer.code);
    let fine = rig
        .post_json("/pair", None, &json!({"code": next.code}))
        .await;
    assert_eq!(fine.status, 202);
}

#[tokio::test]
async fn a_manual_code_expires_after_300_seconds_and_a_new_offer_replaces_it() {
    let rig = manual_rig();
    let offer = rig.pairing.manual_offer();
    rig.advance(300_000);
    let late = rig
        .post_json("/pair", None, &json!({"code": offer.code}))
        .await;
    assert_eq!(late.status, 401);

    let old = rig.pairing.manual_offer();
    let new = rig.pairing.manual_offer();
    assert_ne!(old.code, new.code);
    assert_eq!(
        rig.post_json("/pair", None, &json!({"code": old.code}))
            .await
            .status,
        401,
        "one manual code is live at a time"
    );
}

#[tokio::test]
async fn a_host_of_no_gate_origin_is_refused() {
    let rig = Rig::new();
    assert_eq!(rig.get("/pair", None).await.status, 200);
    let stranger = rig
        .send("GET", "/pair", &[("host", "evil.example:7741")], Vec::new())
        .await;
    assert_eq!(stranger.status, 403);
}
