//! The daemon wired through the built binary: the module routers sit behind
//! the origin checks, a session that reports an open `one_way` decision gets
//! one pairing offer, `status` reads the pairings, the trust file, the pin
//! and the audit log, and a key reset changes the key the daemon signs with.
//!
//! Every test runs the real `hex gate serve` against a throwaway `GateEnv`
//! and its own port. Debug builds read the variables the timers and the
//! opener answer to; a release build ignores them. Keys, cookies and device
//! keys are made at run time.

use std::fs;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use hex::gate::envelope::{self, TYPE_HELLO};
use hex::gate::proto::{self, GateFile};
use hex::paths::Dirs;
#[cfg(unix)]
use hex_testkit::gate::Reply;
use hex_testkit::gate::{FakeSession, GateEnv, SessionSpec, sha256_hex};
use p256::ecdsa::SigningKey;
use serde_json::{Value, json};

const GUARD: Duration = Duration::from_secs(30);
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

async fn until<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + GUARD;
    loop {
        if let Some(found) = probe() {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn free_port() -> u16 {
    loop {
        let v4 = ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)), "bind a port");
        let port = ok(v4.local_addr(), "the port").port();
        match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {}
            _ => return port,
        }
    }
}

fn private_file(path: &Path, bytes: &[u8]) {
    ok(fs::write(path, bytes), "write a file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ok(
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)),
            "restrict a file",
        );
    }
}

fn layout(env: &GateEnv) -> Dirs {
    Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
}

/// One user environment, one port and the daemon that runs in them.
struct Rig {
    env: GateEnv,
    dirs: Dirs,
    port: u16,
    child: Option<Child>,
}

impl Rig {
    fn new() -> Self {
        let env = ok(GateEnv::new(), "the gate environment");
        let dirs = layout(&env);
        ok(fs::create_dir_all(dirs.config()), "create the config dir");
        let rig = Self {
            env,
            dirs,
            port: free_port(),
            child: None,
        };
        private_file(
            &rig.dirs.config().join("gate.toml"),
            format!("port = {}\n", rig.port).as_bytes(),
        );
        rig
    }

    fn run_path(&self, name: &str) -> PathBuf {
        self.dirs.run().join(name)
    }

    fn state_path(&self, name: &str) -> PathBuf {
        self.dirs.state().join(name)
    }

    /// Starts `hex gate serve` with `vars` and waits until it serves.
    async fn serve(&mut self, vars: &[(&str, &str)]) -> GateFile {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command.arg("gate");
        self.env.apply(&mut command);
        // A session that opens no browser by itself would hide the offer.
        for name in ["SSH_CONNECTION", "WSL_DISTRO_NAME", "WSL_INTEROP"] {
            command.env_remove(name);
        }
        command
            .args(["serve"])
            .envs(vars.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = ok(command.spawn(), "serve starts");
        let pid = child.id();
        self.child = Some(child);
        until("the daemon to serve", || {
            let serving = fs::read_to_string(self.state_path("log").join("gate.log"))
                .is_ok_and(|log| log.contains("phase=serving"));
            let file: GateFile = proto::from_slice(&fs::read(self.run_path("gate.json")).ok()?)
                .ok()
                .filter(|file: &GateFile| file.pid == pid)?;
            serving.then_some(file)
        })
        .await
    }

    fn token(&self) -> String {
        ok(
            fs::read_to_string(self.run_path("control.token")),
            "the control token",
        )
    }

    /// The audit log's lines, parsed.
    fn audit_lines(&self) -> Vec<Value> {
        fs::read_to_string(self.state_path("audit.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn http() -> reqwest::Client {
    reqwest::Client::new()
}

/// A request to the origin listener with `host` as its `Host`.
fn origin_get(rig: &Rig, host: &str, path: &str) -> reqwest::RequestBuilder {
    http()
        .get(format!("http://127.0.0.1:{}{path}", rig.port))
        .header("host", host)
}

fn gate_host(rig: &Rig) -> String {
    format!("hex-gate.localhost:{}", rig.port)
}

/// `GET /control/v1/status` as the daemon's own CLI asks it.
async fn status(rig: &Rig, file: &GateFile) -> Value {
    let answer = ok(
        http()
            .get(format!(
                "http://127.0.0.1:{}/control/v1/status",
                file.control_port
            ))
            .bearer_auth(rig.token())
            .send()
            .await,
        "status",
    );
    assert_eq!(answer.status(), 200);
    ok(answer.json().await, "the status body")
}

/// A summary body as a session server answers `GET /gate/v1/summary`.
#[cfg(unix)]
fn summary(server_id: &str, classes: &[&str]) -> Value {
    let decisions: Vec<Value> = classes
        .iter()
        .enumerate()
        .map(|(at, class)| {
            json!({
                "id": format!("d{at}"),
                "class": class,
                "title": "a decision",
                "created": "2026-12-06T10:00:00Z",
            })
        })
        .collect();
    json!({
        "schema_version": 1,
        "server_id": server_id,
        "session_id": "sess",
        "worktree": "/work/tree",
        "client": {"name": "claude", "version": "1"},
        "state": "idle",
        "read_only": false,
        "decisions": decisions,
        "inbox": {"pending": 0},
        "total": classes.len(),
        "truncated": false,
    })
}

/// Registers `session` with the daemon behind `file`.
async fn register(rig: &Rig, file: &GateFile, session: &FakeSession) {
    let spec = session.spec();
    let body = json!({
        "server_id": spec.server_id, "epoch": spec.epoch, "port": session.port(),
        "session_id": "sess", "worktree": "/work/tree", "common_dir": "/work/tree/.git",
        "client": {"name": "claude", "version": "1"},
        "api": {"ws": 1, "hook": 1, "gate": 1},
        "version": VERSION, "pid": 4242, "gate_secret": spec.secret,
    });
    let answer = ok(
        http()
            .post(format!(
                "http://127.0.0.1:{}/control/v1/register",
                file.control_port
            ))
            .bearer_auth(rig.token())
            .json(&body)
            .send()
            .await,
        "register",
    );
    assert_eq!(answer.status(), 200, "register");
}

fn fake_session(server_id: &str) -> FakeSession {
    let secret = sha256_hex(format!("hex-gate.wiring.test\0{server_id}").as_bytes());
    ok(
        FakeSession::start(SessionSpec::new(server_id, "epoch-1", &secret)),
        "a fake session",
    )
}

// ---------------------------------------------------------------------
// The module routers behind the origin checks
// ---------------------------------------------------------------------

#[tokio::test]
async fn a_started_daemon_serves_pair_behind_the_origin_checks() {
    let mut rig = Rig::new();
    rig.serve(&[]).await;
    let host = gate_host(&rig);

    let page = ok(origin_get(&rig, &host, "/pair").send().await, "GET /pair");
    assert_eq!(page.status(), 200);
    // The headers are the origin layer's: no module sets them.
    let header = |name: &str| {
        page.headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    assert_eq!(header("x-frame-options").as_deref(), Some("DENY"));
    assert_eq!(header("cache-control").as_deref(), Some("no-store"));
    assert!(
        header("content-security-policy").is_some_and(|policy| policy.contains(&host)),
        "the CSP names the host"
    );

    let foreign = ok(
        origin_get(&rig, &format!("evil.example:{}", rig.port), "/pair")
            .send()
            .await,
        "a foreign Host",
    );
    assert_eq!(foreign.status(), 403);

    let cross_site = ok(
        origin_get(&rig, &host, "/pair")
            .header("sec-fetch-site", "cross-site")
            .send()
            .await,
        "a cross-site fetch",
    );
    assert_eq!(cross_site.status(), 403);

    // A state-changing request from nowhere is refused before the module.
    let bare_post = ok(
        http()
            .post(format!("http://127.0.0.1:{}/pair/finish", rig.port))
            .header("host", &host)
            .body("{}")
            .send()
            .await,
        "a POST without an origin",
    );
    assert_eq!(bare_post.status(), 403);
}

#[tokio::test]
async fn the_overview_and_the_consent_view_answer_from_the_wired_modules() {
    let mut rig = Rig::new();
    rig.serve(&[]).await;
    let host = gate_host(&rig);

    // The overview refuses an unpaired browser.
    let overview = ok(origin_get(&rig, &host, "/").send().await, "GET /");
    assert_eq!(overview.status(), 401);
    // The confirm view is the consent module's, no longer a 501.
    let confirm = ok(
        origin_get(&rig, &host, "/confirm/srv/d1").send().await,
        "GET /confirm",
    );
    assert_eq!(confirm.status(), 401, "an unpaired browser gets no view");
}

#[tokio::test]
async fn a_session_host_request_reaches_the_relay_not_a_stub() {
    let mut rig = Rig::new();
    let file = rig.serve(&[]).await;
    let session = fake_session("srv-wire");
    register(&rig, &file, &session).await;

    let host = format!("s-srv-wire.hex-gate.localhost:{}", rig.port);
    let relayed = ok(
        origin_get(&rig, &host, "/").send().await,
        "GET on a session",
    );
    // No `hex_gs` cookie: the relay's own refusal, not the stub's 501.
    assert_eq!(relayed.status(), 401);
    // The entry route belongs to the overview and refuses a request with no ticket.
    let enter = ok(
        origin_get(&rig, &host, "/_gate/enter").send().await,
        "GET /_gate/enter",
    );
    assert_eq!(enter.status(), 401);
    // The origin checks cover the session host too.
    let bare_post = ok(
        http()
            .post(format!("http://127.0.0.1:{}/", rig.port))
            .header("host", &host)
            .body("{}")
            .send()
            .await,
        "a POST without an origin",
    );
    assert_eq!(bare_post.status(), 403);
}

// ---------------------------------------------------------------------
// The pairing offer
// ---------------------------------------------------------------------

/// A script that stands in for the browser: it appends its argument to `marker`.
#[cfg(unix)]
fn opener_script(rig: &Rig) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let marker = rig.env.root().join("opened.txt");
    let script = rig.env.root().join("opener.sh");
    let text = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n",
        marker.display()
    );
    ok(fs::write(&script, text), "write the opener");
    ok(
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)),
        "make the opener runnable",
    );
    (script, marker)
}

#[cfg(unix)]
#[tokio::test]
async fn an_open_one_way_summary_offers_pairing_once() {
    let mut rig = Rig::new();
    let (script, marker) = opener_script(&rig);
    let script = script.display().to_string();
    let file = rig
        .serve(&[
            ("HEX_GATE_OPENER", script.as_str()),
            ("HEX_GATE_POLL_MS", "100"),
        ])
        .await;

    let session = fake_session("srv-offer");
    session.script(
        "GET",
        "/gate/v1/summary",
        Reply::json(200, &summary("srv-offer", &["one_way"])),
    );
    register(&rig, &file, &session).await;

    let opened = until("the pairing page to open", || {
        fs::read_to_string(&marker)
            .ok()
            .filter(|text| !text.is_empty())
    })
    .await;
    let page = opened.trim();
    assert!(
        Path::new(page).starts_with(rig.dirs.run())
            && Path::new(page)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("html")),
        "the opener got the page in the runtime directory: {page}"
    );

    // The session keeps reporting the decision; the daemon keeps polling and
    // does not open another page within the day.
    let polled = session.calls_to("/gate/v1/summary").len();
    until("three more polls", || {
        (session.calls_to("/gate/v1/summary").len() >= polled + 3).then_some(())
    })
    .await;
    let lines = fs::read_to_string(&marker).unwrap_or_default();
    assert_eq!(lines.lines().count(), 1, "one offer: {lines}");
    assert!(
        rig.state_path("pair-offer.json").exists(),
        "the offer clock is written"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_two_way_summary_offers_nothing() {
    let mut rig = Rig::new();
    let (script, marker) = opener_script(&rig);
    let script = script.display().to_string();
    let file = rig
        .serve(&[
            ("HEX_GATE_OPENER", script.as_str()),
            ("HEX_GATE_POLL_MS", "100"),
        ])
        .await;
    let session = fake_session("srv-two");
    session.script(
        "GET",
        "/gate/v1/summary",
        Reply::json(200, &summary("srv-two", &["two_way"])),
    );
    register(&rig, &file, &session).await;

    until("three polls", || {
        (session.calls_to("/gate/v1/summary").len() >= 3).then_some(())
    })
    .await;
    assert!(!marker.exists(), "no page was opened");
}

// ---------------------------------------------------------------------
// status
// ---------------------------------------------------------------------

/// `pairings.json` with one browser whose key is made now.
fn seed_pairing(rig: &Rig, id: &str) {
    let key = loop {
        let mut seed = [0_u8; 32];
        ok(getrandom::fill(&mut seed), "random bytes");
        if let Ok(key) = SigningKey::from_slice(&seed) {
            break key;
        }
    };
    let point = key.verifying_key().to_sec1_point(false);
    let bytes = point.as_bytes();
    let now = hex::console::now_rfc3339();
    let stamp = format!("{}Z", now.get(..19).unwrap_or_default());
    let table = json!({
        "schema_version": 1,
        "pairings": [{
            "id": id,
            "origin": format!("http://hex-gate.localhost:{}", rig.port),
            "created": stamp,
            "last_seen": stamp,
            "cookie_sha256": sha256_hex(format!("cookie\0{id}").as_bytes()),
            "device_jwk": {
                "kty": "EC", "crv": "P-256",
                "x": B64.encode(bytes.get(1..33).unwrap_or_default()),
                "y": B64.encode(bytes.get(33..65).unwrap_or_default()),
            },
            "ua": "a test browser",
        }],
    });
    ok(rig.dirs.prepare(), "prepare the state directories");
    private_file(
        &rig.state_path("pairings.json"),
        table.to_string().as_bytes(),
    );
}

#[tokio::test]
async fn status_names_the_pairings_the_kid_the_trust_and_the_audit_head() {
    let mut rig = Rig::new();
    seed_pairing(&rig, "pr-wire-1");
    let file = rig.serve(&[]).await;
    assert!(file.paired, "gate.json says a pairing is live");

    let body = status(&rig, &file).await;
    let pairings = body["pairings"].as_array().expect("pairings");
    assert_eq!(pairings.len(), 1);
    assert_eq!(pairings[0]["id"], "pr-wire-1");
    let kid = file.kid.clone().expect("a kid");
    assert_eq!(body["kid"], kid.as_str());
    assert_eq!(body["key"], "ok");
    assert_eq!(body["trust_seq"], 1);
    assert_eq!(body["pin_kid"], kid.as_str());
    assert_eq!(body["pairing_stalled"], false);

    // The head is the daemon's own last line: the `start` entry.
    let lines = rig.audit_lines();
    let last = lines.last().expect("an audit line");
    assert_eq!(body["audit"]["seq"], last["seq"]);
    let text = fs::read_to_string(rig.state_path("audit.jsonl")).expect("the log");
    let last_line = text.lines().last().expect("a last line");
    assert_eq!(
        body["audit"]["head"],
        sha256_hex(last_line.as_bytes()).as_str()
    );
}

// ---------------------------------------------------------------------
// gate.json follows the pairings
// ---------------------------------------------------------------------

/// A POST to the control port with the daemon's token.
async fn control_post(rig: &Rig, file: &GateFile, path: &str, body: &Value) -> Value {
    let answer = ok(
        http()
            .post(format!("http://127.0.0.1:{}{path}", file.control_port))
            .bearer_auth(rig.token())
            .json(body)
            .send()
            .await,
        path,
    );
    assert_eq!(answer.status(), 200, "{path}");
    ok(answer.json().await, "the control body")
}

/// A POST to the gate host as the pairing page itself sends it.
async fn page_post(rig: &Rig, path: &str, body: &Value) -> reqwest::Response {
    let host = gate_host(rig);
    ok(
        http()
            .post(format!("http://127.0.0.1:{}{path}", rig.port))
            .header("host", &host)
            .header("origin", format!("http://{host}"))
            .header("sec-fetch-site", "same-origin")
            .header("sec-fetch-mode", "cors")
            .header("user-agent", "a wiring browser")
            .json(body)
            .send()
            .await,
        path,
    )
}

fn text_field(body: &Value, name: &str) -> String {
    let found = body.get(name).and_then(Value::as_str);
    ok(found.ok_or(name), "a text field").to_owned()
}

/// The browser's half of a manual pairing, after the terminal said yes.
async fn pair_manually(rig: &Rig, file: &GateFile) {
    let offer = control_post(rig, file, "/control/v1/pair", &json!({"mode": "manual"})).await;
    let code = text_field(&offer, "code");
    let submitted = page_post(rig, "/pair", &json!({"code": code})).await;
    assert_eq!(submitted.status(), 202, "the code is taken");
    let submitted: Value = ok(submitted.json().await, "the ticket body");
    let ticket = text_field(&submitted, "ticket");
    let confirmed = control_post(
        rig,
        file,
        "/control/v1/pair/confirm",
        &json!({"code": code, "accept": true}),
    )
    .await;
    assert_eq!(confirmed.get("schema_version"), Some(&json!(1)));

    let approved = page_post(rig, "/pair", &json!({"ticket": ticket})).await;
    assert_eq!(approved.status(), 200, "the pairing is approved");
    let approved: Value = ok(approved.json().await, "the approval body");
    let token = text_field(&approved, "finish");

    let key = loop {
        let mut seed = [0_u8; 32];
        ok(getrandom::fill(&mut seed), "random bytes");
        if let Ok(key) = SigningKey::from_slice(&seed) {
            break key;
        }
    };
    let point = key.verifying_key().to_sec1_point(false);
    let bytes = point.as_bytes();
    let jwk = json!({
        "kty": "EC", "crv": "P-256",
        "x": B64.encode(bytes.get(1..33).unwrap_or_default()),
        "y": B64.encode(bytes.get(33..65).unwrap_or_default()),
    });
    let done = page_post(rig, "/pair/finish", &json!({"token": token, "jwk": jwk})).await;
    assert_eq!(done.status(), 200, "the pairing finishes");
}

fn gate_file_paired(rig: &Rig) -> Option<bool> {
    let file: GateFile = proto::from_slice(&fs::read(rig.run_path("gate.json")).ok()?).ok()?;
    Some(file.paired)
}

#[tokio::test]
async fn gate_json_paired_follows_a_completed_pairing_and_an_unpair() {
    let mut rig = Rig::new();
    let file = rig.serve(&[("HEX_GATE_POLL_MS", "100")]).await;
    assert!(!file.paired, "nothing is paired at the start");

    pair_manually(&rig, &file).await;
    until("gate.json to say a pairing is live", || {
        gate_file_paired(&rig).filter(|paired| *paired)
    })
    .await;

    let ended = control_post(&rig, &file, "/control/v1/unpair", &json!({"all": true})).await;
    assert_eq!(ended["removed"].as_array().map(Vec::len), Some(1));
    until("gate.json to say no pairing is live", || {
        gate_file_paired(&rig).filter(|paired| !*paired)
    })
    .await;
    let after: GateFile =
        proto::from_slice(&ok(fs::read(rig.run_path("gate.json")), "read gate.json"))
            .expect("gate.json");
    assert_eq!(after.pid, file.pid, "the rest of the file is unchanged");
    assert_eq!(after.control_port, file.control_port);
    assert_eq!(after.kid, file.kid);
}

// ---------------------------------------------------------------------
// key reset
// ---------------------------------------------------------------------

async fn hello_kid(file: &GateFile) -> String {
    let nonce = "00112233445566778899aabbccddeeff";
    let answer = ok(
        http()
            .get(format!(
                "http://127.0.0.1:{}/control/v1/hello?nonce={nonce}",
                file.control_port
            ))
            .send()
            .await,
        "hello",
    );
    assert_eq!(answer.status(), 200, "hello");
    let bytes = ok(answer.bytes().await, "hello body");
    let wrapper = ok(envelope::parse(&bytes), "the hello envelope");
    assert_eq!(wrapper.payload_type, TYPE_HELLO);
    wrapper.keyid
}

#[tokio::test]
async fn a_key_reset_changes_the_key_the_daemon_signs_with_and_logs_a_rotate_entry() {
    let mut rig = Rig::new();
    let file = rig.serve(&[]).await;
    let old = file.kid.clone().expect("a kid");
    assert_eq!(hello_kid(&file).await, old);
    let url = format!(
        "http://127.0.0.1:{}/control/v1/key/reset",
        file.control_port
    );

    let wrong = ok(
        http()
            .post(&url)
            .bearer_auth(rig.token())
            .json(&json!({"confirm": "0".repeat(32)}))
            .send()
            .await,
        "a reset with the wrong kid",
    );
    assert_eq!(wrong.status(), 409);
    assert_eq!(hello_kid(&file).await, old, "nothing changed");

    let reset = ok(
        http()
            .post(&url)
            .bearer_auth(rig.token())
            .json(&json!({"confirm": old}))
            .send()
            .await,
        "a reset",
    );
    assert_eq!(reset.status(), 200);
    let body: Value = ok(reset.json().await, "the reset body");
    let new = body["kid"].as_str().expect("a new kid").to_owned();
    assert_ne!(new, old);
    assert_eq!(body["old_kid"], old.as_str());
    assert_eq!(body["trust_seq"], 2);

    // The served signer changed before the answer came.
    assert_eq!(hello_kid(&file).await, new);
    let after = status(&rig, &file).await;
    assert_eq!(after["kid"], new.as_str());
    assert_eq!(after["pin_kid"], new.as_str());
    assert_eq!(after["trust_seq"], 2);

    let lines = rig.audit_lines();
    let rotate = lines
        .iter()
        .find(|line| line["event"] == "rotate" && line["kind"] != "genesis")
        .expect("a rotate entry after the genesis");
    assert_eq!(rotate["kind"], "reset");
    assert_eq!(rotate["kid"], new.as_str());
    assert_eq!(rotate["prev_kid"], old.as_str());
    assert_eq!(rotate["trust_seq"], 2);
    assert!(
        !serde_json::to_string(rotate)
            .unwrap_or_default()
            .contains("seed"),
        "no key material in the entry"
    );
    assert_eq!(after["audit"]["seq"], lines.last().expect("a line")["seq"]);
}

fn gate_file_now(rig: &Rig) -> GateFile {
    ok(
        proto::from_slice(&ok(fs::read(rig.run_path("gate.json")), "read gate.json")),
        "gate.json parses",
    )
}

/// Runs `hex gate start` in the rig's environment: its exit code and stdout.
fn start_command(rig: &Rig) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command.arg("gate");
    rig.env.apply(&mut command);
    let out = ok(command.arg("start").output(), "start runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// The daemon's `hello` names the key it signs with; `gate.json` must name
/// the same one after a reset, through a pairing change and for `start`,
/// which checks the running daemon's `hello` against it.
#[tokio::test]
async fn gate_json_names_the_new_kid_after_a_key_reset_and_keeps_it() {
    let mut rig = Rig::new();
    let file = rig.serve(&[("HEX_GATE_POLL_MS", "100")]).await;
    let old = file.kid.clone().expect("a kid");

    let reset = control_post(
        &rig,
        &file,
        "/control/v1/key/reset",
        &json!({"confirm": old}),
    )
    .await;
    let new = text_field(&reset, "kid");
    assert_ne!(new, old);
    assert_eq!(hello_kid(&file).await, new);
    assert_eq!(
        gate_file_now(&rig).kid.as_deref(),
        Some(new.as_str()),
        "gate.json names the new kid at once"
    );

    // The upkeep rewrite for a pairing change must not write the old kid back.
    pair_manually(&rig, &file).await;
    until("gate.json to say a pairing is live", || {
        gate_file_paired(&rig).filter(|paired| *paired)
    })
    .await;
    assert_eq!(gate_file_now(&rig).kid.as_deref(), Some(new.as_str()));

    let (code, stdout) = start_command(&rig);
    assert_eq!(code, Some(0), "start accepts the daemon after a reset");
    assert_eq!(stdout, format!("already running (pid {})\n", file.pid));
}
