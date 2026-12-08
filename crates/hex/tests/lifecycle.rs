//! The daemon's life through the binary: the order it starts in and the
//! `gate.json` it writes, one instance per user, a state directory it will
//! not trust, version skew between two builds, a crash and its respawn, the
//! drain on a signal, on idle and on a changed lock identity, and the log it
//! keeps without a secret in it.
//!
//! Every test runs the real `hex gate` daemon against a throwaway `GateEnv` and its
//! own port, chosen in `gate.toml`. Debug builds read a few variables the
//! timers and the version answer to; a release build ignores them. Waits are
//! conditions with a deadline, never a fixed pause, except where a test must
//! show that something did not happen.

#[cfg(test)]
mod support {
    use std::fmt::Display;
    use std::fs::{self, File, TryLockError};
    use std::io::{self, Read as _};
    use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitStatus, Output, Stdio};
    use std::time::{Duration, Instant};

    use hex::gate::proto::{self, GateFile};
    use hex::paths::Dirs;
    use hex_testkit::gate::GateEnv;

    /// The longest a test waits for something that must happen. It bounds a
    /// hang, never an assertion about speed.
    pub(crate) const GUARD: Duration = Duration::from_secs(30);

    /// `Result::expect` for helpers.
    pub(crate) fn ok<T, E: Display>(result: Result<T, E>, what: &str) -> T {
        result.unwrap_or_else(|error| panic!("{what}: {error}"))
    }

    /// Polls `probe` until it gives a value, or fails the test at the deadline.
    pub(crate) async fn until<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + GUARD;
        loop {
            if let Some(found) = probe() {
                return found;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A free port on both loopback families, found by binding and letting go.
    pub(crate) fn free_port() -> u16 {
        loop {
            let v4 = ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)), "bind a port");
            let port = ok(v4.local_addr(), "the port").port();
            match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
                Err(error) if error.kind() == io::ErrorKind::AddrInUse => {}
                _ => return port,
            }
        }
    }

    pub(crate) fn private_file(path: &Path, bytes: &[u8]) {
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

    pub(crate) fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    fn layout(env: &GateEnv) -> Dirs {
        Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
    }

    /// One user environment, one port and the commands that run in them.
    pub(crate) struct Rig {
        pub(crate) env: GateEnv,
        pub(crate) dirs: Dirs,
        pub(crate) port: u16,
    }

    impl Rig {
        /// A rig whose `gate.toml` names a free port.
        pub(crate) fn new() -> Self {
            let env = ok(GateEnv::new(), "the gate environment");
            let dirs = layout(&env);
            ok(fs::create_dir_all(dirs.config()), "create the config dir");
            let rig = Self {
                env,
                dirs,
                port: free_port(),
            };
            private_file(
                &rig.dirs.config().join("gate.toml"),
                format!("port = {}\n", rig.port).as_bytes(),
            );
            rig
        }

        /// `hex gate <args>` in this rig's environment.
        pub(crate) fn cmd(&self, args: &[&str]) -> Command {
            let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
            command.arg("gate");
            self.env.apply(&mut command);
            command.args(args);
            command
        }

        /// Runs `hex gate <args>` to its end, with `vars` set.
        pub(crate) fn run(&self, args: &[&str], vars: &[(&str, &str)]) -> Output {
            let mut command = self.cmd(args);
            command.envs(vars.iter().copied()).stdin(Stdio::null());
            ok(command.output(), "hex gate runs")
        }

        pub(crate) fn run_path(&self, name: &str) -> PathBuf {
            self.dirs.run().join(name)
        }

        pub(crate) fn state_path(&self, name: &str) -> PathBuf {
            self.dirs.state().join(name)
        }

        pub(crate) fn gate_json(&self) -> Option<GateFile> {
            let bytes = fs::read(self.run_path("gate.json")).ok()?;
            proto::from_slice(&bytes).ok()
        }

        pub(crate) fn token(&self) -> Option<String> {
            fs::read_to_string(self.run_path("control.token")).ok()
        }

        /// Every log file, newest first, as one text.
        pub(crate) fn log_text(&self) -> String {
            let mut out = String::new();
            for name in ["gate.log", "gate.log.1", "gate.log.2"] {
                if let Ok(part) = fs::read_to_string(self.state_path("log").join(name)) {
                    out.push_str(&part);
                }
            }
            out
        }

        /// The `phase=` values of the current log, in order.
        pub(crate) fn phases(&self) -> Vec<String> {
            let current = fs::read_to_string(self.state_path("log").join("gate.log"));
            current
                .unwrap_or_default()
                .lines()
                .filter_map(|line| line.split_once("phase="))
                .filter_map(|(_, rest)| rest.split_whitespace().next())
                .map(str::to_owned)
                .collect()
        }

        /// True when the log, rotated files included, says the daemon `pid`
        /// wrote `gate.json` and served after it. A small `HEX_GATE_LOG_BYTES`
        /// can rotate the `serving` line out of `gate.log` before a poll sees it.
        pub(crate) fn served_by(&self, pid: u32) -> bool {
            let mut text = String::new();
            for name in ["gate.log.2", "gate.log.1", "gate.log"] {
                if let Ok(part) = fs::read_to_string(self.state_path("log").join(name)) {
                    text.push_str(&part);
                }
            }
            let pid = format!("pid={pid}");
            let phase = |line: &str, name: &str| {
                line.split_whitespace()
                    .any(|word| word == format!("phase={name}"))
            };
            text.lines()
                .skip_while(|line| {
                    !(phase(line, "gate") && line.split_whitespace().any(|word| word == pid))
                })
                .any(|line| phase(line, "serving"))
        }

        /// True when nothing holds `gate.lock`: no daemon runs.
        pub(crate) fn lock_is_free(&self) -> bool {
            let opened = File::options()
                .read(true)
                .write(true)
                .open(self.run_path("gate.lock"));
            match opened {
                Ok(file) => match file.try_lock() {
                    Ok(()) => true,
                    Err(TryLockError::WouldBlock) => false,
                    Err(TryLockError::Error(error)) => panic!("lock check: {error}"),
                },
                Err(error) if error.kind() == io::ErrorKind::NotFound => true,
                Err(error) => panic!("open the lock file: {error}"),
            }
        }

        /// The audit log's lines, parsed.
        pub(crate) fn audit_lines(&self) -> Vec<serde_json::Value> {
            fs::read_to_string(self.state_path("audit.jsonl"))
                .unwrap_or_default()
                .lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect()
        }

        /// The last audit line's event and reason.
        pub(crate) fn last_audit(&self) -> (String, Option<String>) {
            let lines = self.audit_lines();
            let last = lines.last().cloned().unwrap_or_default();
            let field = |name: &str| last.get(name).and_then(|v| v.as_str()).map(str::to_owned);
            (field("event").unwrap_or_default(), field("reason"))
        }

        pub(crate) async fn until_gone(&self) {
            until("the daemon to release its lock", || {
                self.lock_is_free().then_some(())
            })
            .await;
        }
    }

    impl Drop for Rig {
        /// A daemon a test started detached is drained, and killed when it will not drain.
        fn drop(&mut self) {
            if self.lock_is_free() {
                return;
            }
            let _ = self.cmd(&["stop"]).stdin(Stdio::null()).output();
            #[cfg(unix)]
            if !self.lock_is_free()
                && let Some(file) = self.gate_json()
            {
                kill(file.pid, Signal::KILL);
            }
        }
    }

    /// A `hex gate serve` this test owns: killed when the test lets go.
    pub(crate) struct Served {
        pub(crate) child: Child,
    }

    impl Served {
        pub(crate) fn spawn(rig: &Rig, vars: &[(&str, &str)]) -> Self {
            let mut command = rig.cmd(&["serve"]);
            command
                .envs(vars.iter().copied())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            Self {
                child: ok(command.spawn(), "serve starts"),
            }
        }

        pub(crate) fn pid(&self) -> u32 {
            self.child.id()
        }

        pub(crate) fn exited(&mut self) -> Option<ExitStatus> {
            ok(self.child.try_wait(), "poll the daemon")
        }

        pub(crate) fn stderr(&mut self) -> String {
            let mut out = String::new();
            if let Some(mut pipe) = self.child.stderr.take() {
                let _ = pipe.read_to_string(&mut out);
            }
            out
        }

        /// Waits until the daemon serves: its `gate.json` names this process
        /// and the log says it is serving.
        pub(crate) async fn ready(&mut self, rig: &Rig) -> GateFile {
            let pid = self.pid();
            let deadline = Instant::now() + GUARD;
            loop {
                if let Some(status) = self.exited() {
                    panic!("the daemon ended with {status}: {}", self.stderr());
                }
                if rig.served_by(pid)
                    && let Some(file) = rig.gate_json().filter(|file| file.pid == pid)
                {
                    return file;
                }
                assert!(Instant::now() < deadline, "the daemon never served");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        pub(crate) async fn exit(&mut self) -> ExitStatus {
            let deadline = Instant::now() + GUARD;
            loop {
                if let Some(status) = self.exited() {
                    return status;
                }
                assert!(Instant::now() < deadline, "the daemon did not end");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }

    impl Drop for Served {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// Both loopback families held on `port`, as a squatter holds them.
    pub(crate) fn squat(port: u16) -> Vec<TcpListener> {
        let mut held = vec![ok(
            TcpListener::bind((Ipv4Addr::LOCALHOST, port)),
            "hold the IPv4 port",
        )];
        if let Ok(v6) = TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            held.push(v6);
        }
        held
    }

    #[cfg(unix)]
    pub(crate) use rustix::process::Signal;

    /// Sends `signal` to `pid`.
    #[cfg(unix)]
    pub(crate) fn kill(pid: u32, signal: Signal) {
        let pid = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw);
        if let Some(pid) = pid {
            let _ = rustix::process::kill_process(pid, signal);
        }
    }
}

use std::fs;
use std::time::Duration;

use hex::gate::envelope::{self, TYPE_HELLO};
use hex::gate::proto::{self, GateState as Lifecycle, HelloBody, KeyState};
use hex::gate::trust;
use hex_testkit::gate::{AuditChain, FakeSession, SessionSpec, pae, sha256_hex};
use serde_json::json;
use support::{Rig, Served, ok, private_file, squat, text, until};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn http() -> reqwest::Client {
    reqwest::Client::new()
}

// ---------------------------------------------------------------------
// Start order and gate.json
// ---------------------------------------------------------------------

#[tokio::test]
async fn the_daemon_starts_in_the_recorded_order_and_writes_gate_json() {
    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &[]);
    let file = daemon.ready(&rig).await;

    assert_eq!(file.schema_version, 1);
    assert_eq!(file.pid, daemon.pid());
    assert_eq!(file.version, VERSION);
    assert_eq!(file.protocol, [1, 1]);
    assert_eq!(file.api_gate, [1, 1]);
    assert_eq!(
        file.origin,
        format!("http://hex-gate.localhost:{}", rig.port)
    );
    assert_eq!(file.state, Lifecycle::Running);
    assert!(!file.paired);
    assert_eq!(file.key, KeyState::Ok);
    assert!(file.kid.as_deref().is_some_and(|kid| is_hex(kid, 32)));
    assert!(file.control_port > 1023 && file.control_port != rig.port);
    assert!(file.started.starts_with("20") && file.started.ends_with('Z'));

    assert_eq!(
        rig.phases(),
        [
            "dirs", "lock", "audit", "key", "origin", "control", "token", "gate", "serving"
        ]
    );

    let token = rig.token().expect("a control token");
    assert!(is_hex(&token, 64), "the token is 256 bits of hex");
    let json = ok(fs::read(rig.run_path("gate.json")), "gate.json");
    assert!(!text(&json).contains(&token), "gate.json holds no secret");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [
            rig.run_path("gate.json"),
            rig.run_path("control.token"),
            rig.run_path("gate.lock"),
            rig.state_path("log").join("gate.log"),
        ] {
            let mode = ok(fs::metadata(&path), "metadata").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{}", path.display());
        }
    }

    // The control listener answers a hello its own trust files verify.
    let nonce = "00112233445566778899aabbccddeeff";
    let url = format!(
        "http://127.0.0.1:{}/control/v1/hello?nonce={nonce}",
        file.control_port
    );
    let answer = ok(http().get(url).send().await, "hello");
    assert_eq!(answer.status(), 200);
    let bytes = ok(answer.bytes().await, "hello body");
    let wrapper = ok(envelope::parse(&bytes), "a hello envelope");
    let hello: HelloBody = ok(proto::from_slice(&wrapper.payload), "the hello body");
    assert_eq!(Some(hello.kid.as_str()), file.kid.as_deref());
    assert_eq!(hello.pid, file.pid);
    assert_eq!(hello.nonce, nonce);
    let trust_file = ok(
        trust::load_trust(&rig.state_path("trust.json")),
        "trust.json",
    );
    let pin = ok(
        trust::load_pin(&rig.dirs.config().join("gate-pin.json")),
        "gate-pin.json",
    );
    // `verify` reads consent and input bodies only: a hello's signature is
    // checked here against the key the pin names.
    assert_eq!(wrapper.payload_type, TYPE_HELLO);
    let active = trust_file.active().expect("an active key");
    assert_eq!(active.kid, pin.kid);
    assert_eq!(active.kid, wrapper.keyid);
    let signature = ok(
        ed25519_dalek::Signature::from_slice(&wrapper.sig),
        "a signature",
    );
    ok(
        active
            .public
            .verify_strict(&pae(TYPE_HELLO, &wrapper.payload), &signature),
        "the hello verifies against the daemon's own trust and pin",
    );

    // The origin answers the self-probe by its gate host.
    let probe = ok(
        http()
            .get(format!(
                "http://127.0.0.1:{}/_gate/probe?n=abc123",
                rig.port
            ))
            .header("host", format!("hex-gate.localhost:{}", rig.port))
            .send()
            .await,
        "probe",
    );
    assert_eq!(probe.status(), 200);
    assert!(is_hex(ok(probe.text().await, "probe body").trim(), 64));
}

#[tokio::test]
async fn a_first_start_audits_the_genesis_before_start_and_a_second_adds_start_only() {
    let rig = Rig::new();
    let mut first = Served::spawn(&rig, &[]);
    let file = first.ready(&rig).await;

    let lines = rig.audit_lines();
    let events: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.get("event").and_then(|e| e.as_str()))
        .collect();
    assert_eq!(events, ["rotate", "start"]);
    let rotate = &lines[0];
    assert_eq!(rotate["kind"], "genesis");
    assert_eq!(rotate["kid"].as_str(), file.kid.as_deref());
    assert_eq!(lines[1]["kid"].as_str(), file.kid.as_deref());
    let trust_file = ok(
        trust::load_trust(&rig.state_path("trust.json")),
        "trust.json",
    );
    assert_eq!(rotate["trust_seq"], trust_file.seq);
    assert!(rotate.get("prev_kid").is_none());

    let stop = rig.run(&["stop"], &[]);
    assert_eq!(stop.status.code(), Some(0), "{}", text(&stop.stderr));
    rig.until_gone().await;
    let mut second = Served::spawn(&rig, &[]);
    let again = second.ready(&rig).await;
    assert_eq!(again.kid, file.kid);

    let events: Vec<String> = rig
        .audit_lines()
        .iter()
        .filter_map(|line| {
            line.get("event")
                .and_then(|e| e.as_str())
                .map(str::to_owned)
        })
        .filter(|event| event != "stop")
        .collect();
    assert_eq!(events, ["rotate", "start", "start"]);
}

#[tokio::test]
async fn a_start_over_a_key_whose_genesis_was_never_audited_writes_it_before_start() {
    let rig = Rig::new();
    let mut first = Served::spawn(&rig, &[]);
    let file = first.ready(&rig).await;
    let stop = rig.run(&["stop"], &[]);
    assert_eq!(stop.status.code(), Some(0), "{}", text(&stop.stderr));
    rig.until_gone().await;
    // The state a death between the trust file and the audit append leaves: key and trust, no log.
    for name in ["audit.jsonl", "audit.head"] {
        ok(fs::remove_file(rig.state_path(name)), name);
    }

    let mut second = Served::spawn(&rig, &[]);
    let again = second.ready(&rig).await;
    assert_eq!(again.kid, file.kid);

    let lines = rig.audit_lines();
    let events: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.get("event").and_then(|e| e.as_str()))
        .collect();
    assert_eq!(events, ["rotate", "start"]);
    assert_eq!(lines[0]["kind"], "genesis");
    assert_eq!(lines[0]["kid"].as_str(), file.kid.as_deref());
    assert_eq!(lines[0]["trust_seq"], 1);
}

#[tokio::test]
async fn gate_toml_sets_the_port_and_an_unknown_key_is_config_invalid() {
    let rig = Rig::new();
    private_file(
        &rig.dirs.config().join("gate.toml"),
        format!("port = {}\nbogus = 1\n", rig.port).as_bytes(),
    );
    let out = rig.run(&["serve"], &[]);
    assert_eq!(out.status.code(), Some(3));
    let err = text(&out.stderr);
    assert!(err.contains("config_invalid"), "{err}");
    assert!(err.contains("gate.toml"), "{err}");
    assert!(!rig.run_path("gate.json").exists());
}

#[tokio::test]
async fn a_second_serve_exits_1_conflict_and_leaves_the_first_alone() {
    let rig = Rig::new();
    let mut first = Served::spawn(&rig, &[]);
    let file = first.ready(&rig).await;
    let token = rig.token();
    let json = ok(fs::read(rig.run_path("gate.json")), "gate.json");

    for args in [&["serve"][..], &["serve", "--detached"]] {
        let out = rig.run(args, &[]);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let err = text(&out.stderr);
        assert!(err.contains("conflict"), "{err}");
    }

    assert!(first.exited().is_none(), "the first daemon still runs");
    assert_eq!(rig.token(), token);
    assert_eq!(ok(fs::read(rig.run_path("gate.json")), "gate.json"), json);
    assert_eq!(rig.gate_json().map(|f| f.pid), Some(file.pid));
}

// ---------------------------------------------------------------------
// A start that stops early stops at the right place
// ---------------------------------------------------------------------

#[tokio::test]
async fn a_rewound_audit_log_stops_the_start_before_the_key_is_touched() {
    let rig = Rig::new();
    let mut chain = AuditChain::new();
    for event in ["start", "pair", "stop"] {
        chain.append(event, &json!({}));
    }
    let head = chain.head_json();
    chain.truncate(2);
    private_file(&rig.state_path("audit.jsonl"), &chain.to_bytes());
    private_file(&rig.state_path("audit.head"), head.to_string().as_bytes());

    let out = rig.run(&["serve"], &[]);
    assert_eq!(out.status.code(), Some(3));
    let err = text(&out.stderr);
    assert!(
        err.contains("state_unusable") && err.contains("audit_rewind"),
        "{err}"
    );
    assert!(rig.run_path("gate.lock").exists(), "the lock came first");
    for later in ["key", "trust.json"] {
        assert!(
            !rig.state_path(later).exists(),
            "{later} is after the audit check"
        );
    }
    assert!(!rig.dirs.config().join("gate-pin.json").exists());
    assert!(!rig.run_path("control.token").exists());
    assert!(!rig.run_path("gate.json").exists());
    assert!(rig.lock_is_free());
}

#[tokio::test]
async fn a_held_port_exits_3_port_in_use_after_the_key_and_before_the_token() {
    let rig = Rig::new();
    let held = squat(rig.port);
    let out = rig.run(&["serve"], &[]);
    assert_eq!(out.status.code(), Some(3));
    let err = text(&out.stderr);
    assert!(err.contains("port_in_use"), "{err}");
    assert!(rig.state_path("trust.json").exists(), "the key came first");
    assert!(!rig.run_path("control.token").exists());
    assert!(!rig.run_path("gate.json").exists());
    drop(held);

    // One family alone is enough to refuse the start.
    for family in 0..2 {
        let v6 = family == 1;
        let listener = if v6 {
            std::net::TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, rig.port))
        } else {
            std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, rig.port))
        };
        let Ok(listener) = listener else { continue };
        let out = rig.run(&["serve"], &[]);
        assert_eq!(out.status.code(), Some(3), "family {family}");
        assert!(text(&out.stderr).contains("port_in_use"), "family {family}");
        drop(listener);
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_state_directory_that_cannot_be_trusted_exits_3_naming_the_path() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let real = |rig: &Rig, name: &str| {
        let dir = rig.env.root().join(name);
        ok(fs::create_dir(&dir), "create a directory");
        ok(
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)),
            "restrict it",
        );
        dir
    };
    let refuse = |rig: &Rig, var: Option<(&str, &std::path::Path)>, named: &std::path::Path| {
        let mut command = rig.cmd(&["serve"]);
        if let Some((name, value)) = var {
            command.env(name, value);
        }
        let out = ok(command.output(), "serve");
        assert_eq!(out.status.code(), Some(3), "{}", named.display());
        let err = text(&out.stderr);
        assert!(err.contains("state_unusable"), "{err}");
        assert!(err.contains(&named.display().to_string()), "{err}");
        assert!(!rig.run_path("gate.json").exists());
    };

    // XDG_STATE_HOME is a symlink.
    let rig = Rig::new();
    let target = real(&rig, "elsewhere");
    let link = rig.env.root().join("state-link");
    ok(symlink(&target, &link), "symlink");
    refuse(&rig, Some(("XDG_STATE_HOME", &link)), &link);

    // `<S>` itself is a symlink.
    let rig = Rig::new();
    let target = real(&rig, "elsewhere");
    ok(fs::remove_dir(rig.dirs.state()), "remove the state dir");
    ok(symlink(&target, rig.dirs.state()), "symlink");
    refuse(&rig, None, rig.dirs.state());

    // The runtime base is a symlink.
    let rig = Rig::new();
    let target = real(&rig, "elsewhere");
    let link = rig.env.root().join("run-link");
    ok(symlink(&target, &link), "symlink");
    refuse(&rig, Some(("XDG_RUNTIME_DIR", &link)), &link);

    // The base lies inside a git work tree.
    let rig = Rig::new();
    ok(fs::create_dir(rig.env.root().join(".git")), "create .git");
    refuse(&rig, None, rig.env.state_home());

    // Another user's directory: root owns `/usr`. A root test run owns it too.
    if !rustix::process::geteuid().is_root() {
        let rig = Rig::new();
        refuse(
            &rig,
            Some(("XDG_STATE_HOME", std::path::Path::new("/usr"))),
            std::path::Path::new("/usr"),
        );
    }
}

// ---------------------------------------------------------------------
// start, stop, version skew and crash recovery
// ---------------------------------------------------------------------

#[tokio::test]
async fn start_spawns_a_detached_daemon_finds_it_again_and_stop_drains_it() {
    let rig = Rig::new();
    let out = rig.run(&["start"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("started"),
        "{}",
        text(&out.stdout)
    );
    let file = rig.gate_json().expect("gate.json after start");
    assert_eq!(file.state, Lifecycle::Running);
    assert!(!rig.lock_is_free());

    // The daemon leads its own session: no ocx and no `hex mcp` parent holds it.
    #[cfg(target_os = "linux")]
    {
        let stat = ok(
            fs::read_to_string(format!("/proc/{}/stat", file.pid)),
            "stat",
        );
        let after_name = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
        let session: Vec<&str> = after_name.split_whitespace().collect();
        assert_eq!(session.get(3).copied(), Some(file.pid.to_string().as_str()));
    }

    let again = rig.run(&["start"], &[]);
    assert_eq!(again.status.code(), Some(0));
    assert!(
        text(&again.stdout).contains("already"),
        "{}",
        text(&again.stdout)
    );
    assert_eq!(rig.gate_json().map(|f| f.pid), Some(file.pid));

    let stop = rig.run(&["stop"], &[]);
    assert_eq!(stop.status.code(), Some(0), "{}", text(&stop.stderr));
    rig.until_gone().await;
    assert_eq!(
        rig.last_audit(),
        ("stop".to_owned(), Some("control".to_owned()))
    );

    let stopped = rig.run(&["stop"], &[]);
    assert_eq!(stopped.status.code(), Some(0));
    assert!(
        text(&stopped.stdout).contains("already stopped"),
        "{}",
        text(&stopped.stdout)
    );
}

#[tokio::test]
async fn start_against_a_held_port_exits_3_port_in_use() {
    let rig = Rig::new();
    let held = squat(rig.port);
    let out = rig.run(&["start"], &[]);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        text(&out.stderr).contains("port_in_use"),
        "{}",
        text(&out.stderr)
    );
    assert!(rig.lock_is_free());
    drop(held);
}

#[tokio::test]
async fn the_newest_build_wins_and_a_daemon_is_never_downgraded() {
    let rig = Rig::new();
    let old = [("HEX_GATE_VERSION", "0.0.9")];

    let first = rig.run(&["start"], &old);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let old_daemon = rig.gate_json().expect("the old daemon");
    assert_eq!(old_daemon.version, "0.0.9");

    // A newer start drains the older daemon and spawns its own.
    let replaced = rig.run(&["start"], &[]);
    assert_eq!(
        replaced.status.code(),
        Some(0),
        "{}",
        text(&replaced.stderr)
    );
    assert!(
        text(&replaced.stdout).contains("replaced"),
        "{}",
        text(&replaced.stdout)
    );
    let new_daemon = rig.gate_json().expect("the new daemon");
    assert_eq!(new_daemon.version, VERSION);
    assert_ne!(new_daemon.pid, old_daemon.pid);
    assert_eq!(rig.last_audit().0, "start");

    // An older start finds the newer daemon and leaves it be.
    let already = rig.run(&["start"], &old);
    assert_eq!(already.status.code(), Some(0), "{}", text(&already.stderr));
    assert!(
        text(&already.stdout).contains("already"),
        "{}",
        text(&already.stdout)
    );
    assert_eq!(rig.gate_json().map(|f| f.pid), Some(new_daemon.pid));

    // A protocol outside the daemon's range is incompatible, with no drain.
    let stop = rig.run(&["stop"], &[]);
    assert_eq!(stop.status.code(), Some(0));
    rig.until_gone().await;
    let narrow = [("HEX_GATE_PROTOCOL", "2,2")];
    let started = rig.run(&["start"], &narrow);
    assert_eq!(started.status.code(), Some(0), "{}", text(&started.stderr));
    let pid = rig.gate_json().map(|f| f.pid);
    let out = rig.run(&["start"], &[]);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        text(&out.stderr).contains("incompatible"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(rig.gate_json().map(|f| f.pid), pid, "nothing was drained");
    assert!(!rig.lock_is_free());
}

#[cfg(unix)]
#[tokio::test]
async fn a_killed_daemon_leaves_a_stale_file_and_the_next_start_respawns_it() {
    use support::{Signal, kill};

    let rig = Rig::new();
    let out = rig.run(&["start"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let before = rig.gate_json().expect("gate.json");
    let token = rig.token();

    kill(before.pid, Signal::KILL);
    rig.until_gone().await;
    assert_eq!(
        rig.gate_json().map(|f| f.pid),
        Some(before.pid),
        "the crash leaves gate.json behind"
    );

    // `start` believes the lock, not the file.
    let out = rig.run(&["start"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("started"),
        "{}",
        text(&out.stdout)
    );
    let after = rig.gate_json().expect("gate.json");
    assert_ne!(after.pid, before.pid);
    assert_eq!(after.state, Lifecycle::Running);
    assert_ne!(rig.token(), token, "the token is new per start");
    assert!(!rig.lock_is_free());
}

#[cfg(unix)]
#[tokio::test]
async fn a_new_daemon_removes_the_dead_ones_files_before_it_binds() {
    use support::{Signal, kill};

    let rig = Rig::new();
    let out = rig.run(&["start"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let before = rig.gate_json().expect("gate.json");
    kill(before.pid, Signal::KILL);
    rig.until_gone().await;
    assert!(rig.run_path("gate.json").exists(), "the crash leaves it");
    assert!(
        rig.run_path("control.token").exists(),
        "the crash leaves it"
    );

    // A start that dies at the bind never reaches the writes of its own.
    let held = squat(rig.port);
    let out = rig.run(&["serve"], &[]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(
        !rig.run_path("gate.json").exists(),
        "a racing start must not read the dead daemon's gate.json"
    );
    assert!(
        !rig.run_path("control.token").exists(),
        "or its control token"
    );
    drop(held);
}

// ---------------------------------------------------------------------
// Drain
// ---------------------------------------------------------------------

#[cfg(unix)]
#[tokio::test]
async fn a_signal_drains_and_is_then_re_raised() {
    use std::os::unix::process::ExitStatusExt;

    use support::{Signal, kill};

    for (signal, number) in [(Signal::TERM, 15), (Signal::INT, 2)] {
        let rig = Rig::new();
        let mut daemon = Served::spawn(&rig, &[]);
        daemon.ready(&rig).await;
        kill(daemon.pid(), signal);
        let status = daemon.exit().await;
        assert_eq!(status.signal(), Some(number), "{status}");

        assert!(rig.lock_is_free());
        assert!(!rig.run_path("gate.json").exists());
        assert!(!rig.run_path("control.token").exists());
        let lines = rig.audit_lines();
        let events: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.get("event").and_then(|e| e.as_str()))
            .collect();
        assert_eq!(events, ["rotate", "start", "stop"]);
        assert_eq!(rig.last_audit().1.as_deref(), Some("signal"));
        let raw = ok(
            fs::read_to_string(rig.state_path("audit.jsonl")),
            "audit log",
        );
        let last = raw.lines().last().expect("a last line");
        let head: serde_json::Value = ok(
            serde_json::from_slice(&ok(fs::read(rig.state_path("audit.head")), "audit.head")),
            "audit.head",
        );
        assert_eq!(head.get("seq").and_then(serde_json::Value::as_u64), Some(3));
        assert_eq!(
            head.get("head").and_then(|v| v.as_str()),
            Some(sha256_hex(last.as_bytes()).as_str())
        );
    }
}

#[tokio::test]
async fn the_control_drain_answers_the_contract_body_and_the_daemon_drains() {
    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &[]);
    let file = daemon.ready(&rig).await;
    let token = rig.token().expect("token");

    let answer = ok(
        http()
            .post(format!(
                "http://127.0.0.1:{}/control/v1/drain",
                file.control_port
            ))
            .bearer_auth(&token)
            .json(&json!({}))
            .send()
            .await,
        "drain",
    );
    assert_eq!(answer.status(), 200);
    let body: serde_json::Value = ok(answer.json().await, "the drain body");
    assert_eq!(body, json!({"schema_version": 1, "draining": true}));

    let status = daemon.exit().await;
    assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
    assert_eq!(
        rig.last_audit(),
        ("stop".to_owned(), Some("control".to_owned()))
    );
}

/// A client that stops halfway through its request headers, on the origin and
/// on the control port, holds a connection a drain cannot finish; the daemon
/// still ends within the record's 5 s, with the audit head written and the
/// lock released. A drain that adds time beyond the 5 s fails here.
#[tokio::test]
async fn a_drain_with_a_stalled_connection_ends_within_5_seconds() {
    use std::io::Write as _;
    use std::net::TcpStream;
    use std::time::Instant;

    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &[]);
    let file = daemon.ready(&rig).await;
    let token = rig.token().expect("token");

    let origin_port: u16 = ok(
        file.origin.rsplit(':').next().unwrap_or_default().parse(),
        "the origin's port",
    );
    let mut stalled = Vec::new();
    for port in [file.control_port, origin_port] {
        let mut stream = ok(TcpStream::connect(("127.0.0.1", port)), "connect");
        ok(
            stream.write_all(b"GET /x HTTP/1.1\r\nHost: x\r\n"),
            "half a request",
        );
        stalled.push(stream);
    }

    let answer = ok(
        http()
            .post(format!(
                "http://127.0.0.1:{}/control/v1/drain",
                file.control_port
            ))
            .bearer_auth(&token)
            .json(&json!({}))
            .send()
            .await,
        "drain",
    );
    assert_eq!(answer.status(), 200);
    let began = Instant::now();
    let status = daemon.exit().await;
    let took = began.elapsed();

    assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
    assert!(
        took < Duration::from_millis(5500),
        "the drain took {took:?}, the record bounds it at 5 s"
    );
    assert!(
        took >= Duration::from_millis(4500),
        "the drain took {took:?}: the stalled sockets no longer hold it to its 5 s bound"
    );
    assert!(rig.lock_is_free());
    assert!(rig.state_path("audit.head").exists());
    drop(stalled);
}

#[tokio::test]
async fn an_idle_daemon_drains_and_exits_0() {
    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &[("HEX_GATE_IDLE_MS", "300")]);
    daemon.ready(&rig).await;
    let status = daemon.exit().await;
    assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
    assert!(rig.lock_is_free());
    assert!(!rig.run_path("gate.json").exists());
    assert_eq!(
        rig.last_audit(),
        ("stop".to_owned(), Some("idle".to_owned()))
    );
    let head = ok(
        fs::read(rig.state_path("audit.head")),
        "audit.head persisted",
    );
    assert!(text(&head).contains("\"seq\":3"), "{}", text(&head));
}

#[tokio::test]
async fn a_registered_session_holds_the_idle_drain_off() {
    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &[("HEX_GATE_IDLE_MS", "400")]);
    let file = daemon.ready(&rig).await;
    let token = rig.token().expect("token");

    let secret = sha256_hex(b"hex-gate.lifecycle.test\0session");
    let session = ok(
        FakeSession::start(SessionSpec::new("srv-idle", "epoch-1", &secret)),
        "a fake session",
    );
    let base = format!("http://127.0.0.1:{}/control/v1", file.control_port);
    let register = json!({
        "server_id": "srv-idle", "epoch": "epoch-1", "port": session.port(),
        "session_id": "sess", "worktree": "/work/tree", "common_dir": "/work/tree/.git",
        "client": {"name": "claude", "version": "1"},
        "api": {"ws": 1, "hook": 1, "gate": 1},
        "version": VERSION, "pid": 4242, "gate_secret": secret,
    });
    let post = |path: &str, body: &serde_json::Value| {
        http()
            .post(format!("{base}/{path}"))
            .bearer_auth(&token)
            .json(body)
            .send()
    };
    assert_eq!(
        ok(post("register", &register).await, "register").status(),
        200
    );

    // Several idle periods pass with a session listed: the daemon stays.
    tokio::time::sleep(Duration::from_millis(2000)).await;
    assert!(
        daemon.exited().is_none(),
        "a listed session keeps the daemon"
    );

    let gone = json!({"server_id": "srv-idle"});
    assert_eq!(
        ok(post("unregister", &gone).await, "unregister").status(),
        200
    );
    let status = daemon.exit().await;
    assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
    assert_eq!(rig.last_audit().1.as_deref(), Some("idle"));
}

#[tokio::test]
async fn the_identity_tick_drains_on_a_changed_token_or_lock_file() {
    let vars = [("HEX_GATE_TICK_MS", "100")];

    // Unchanged files survive many ticks.
    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &vars);
    daemon.ready(&rig).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(daemon.exited().is_none(), "nothing changed");

    // A token that is not the one the daemon wrote.
    private_file(&rig.run_path("control.token"), "f".repeat(64).as_bytes());
    let status = daemon.exit().await;
    assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
    assert_eq!(
        rig.last_audit(),
        ("stop".to_owned(), Some("identity".to_owned()))
    );

    // A lock file that was unlinked: another daemon could now take a new one.
    #[cfg(unix)]
    {
        let rig = Rig::new();
        let mut daemon = Served::spawn(&rig, &vars);
        daemon.ready(&rig).await;
        ok(
            fs::remove_file(rig.run_path("gate.lock")),
            "unlink the lock file",
        );
        let status = daemon.exit().await;
        assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
        assert_eq!(
            rig.last_audit(),
            ("stop".to_owned(), Some("identity".to_owned()))
        );
    }
}

#[tokio::test]
async fn the_daemon_probes_its_own_port_on_the_interval() {
    let rig = Rig::new();
    let mut daemon = Served::spawn(&rig, &[("HEX_GATE_PROBE_MS", "100")]);
    daemon.ready(&rig).await;
    until("three probes that found only this daemon", || {
        let probes = rig.log_text().matches("self-probe=ours").count();
        (probes >= 3).then_some(())
    })
    .await;
}

// ---------------------------------------------------------------------
// The log
// ---------------------------------------------------------------------

#[tokio::test]
async fn the_log_rotates_at_its_size_keeps_three_files_and_holds_no_secret() {
    let rig = Rig::new();
    let limit = 1024_u64;
    let vars = [("HEX_GATE_LOG_BYTES", "1024")];
    let cookie = sha256_hex(b"hex-gate.lifecycle.test\0cookie");
    let nonce = sha256_hex(b"hex-gate.lifecycle.test\0nonce");
    let mut secrets = vec![cookie.clone(), nonce.clone()];

    for _ in 0..6 {
        let mut daemon = Served::spawn(&rig, &vars);
        let file = daemon.ready(&rig).await;
        let token = rig.token().expect("token");
        let seed = {
            let kid = file.kid.clone().expect("kid");
            let key = ok(
                fs::read_to_string(rig.state_path("key").join(format!("{kid}.json"))),
                "the key file",
            );
            let value: serde_json::Value = ok(serde_json::from_str(&key), "key json");
            value
                .get("seed")
                .and_then(|s| s.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        assert_ne!(seed, "", "the key file holds a seed");
        secrets.extend([token.clone(), seed]);

        // Requests that carry a cookie, a query and a bearer token.
        let gate = format!("hex-gate.localhost:{}", rig.port);
        let _ = http()
            .get(format!(
                "http://127.0.0.1:{}/_gate/probe?n={nonce}",
                rig.port
            ))
            .header("host", &gate)
            .header("cookie", format!("hex_gate={cookie}"))
            .send()
            .await;
        let _ = http()
            .get(format!(
                "http://127.0.0.1:{}/control/v1/status",
                file.control_port
            ))
            .bearer_auth(&token)
            .send()
            .await;

        let stop = rig.run(&["stop"], &[]);
        assert_eq!(stop.status.code(), Some(0), "{}", text(&stop.stderr));
        let status = daemon.exit().await;
        assert_eq!(status.code(), Some(0), "{}", daemon.stderr());
    }

    let logs = rig.state_path("log");
    let mut names: Vec<String> = ok(fs::read_dir(&logs), "the log dir")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["gate.log", "gate.log.1", "gate.log.2"]);
    for name in &names {
        let path = logs.join(name);
        let content = ok(fs::read_to_string(&path), "a log file");
        assert!(
            u64::try_from(content.len()).unwrap_or(u64::MAX) <= limit,
            "{name}"
        );
        for secret in &secrets {
            assert!(!content.contains(secret.as_str()), "{name} holds a secret");
        }
        assert!(!content.contains("Bearer"), "{name}");
        assert!(!content.contains("hex_gate="), "{name}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = ok(fs::metadata(&path), "metadata").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{name}");
        }
    }
}
