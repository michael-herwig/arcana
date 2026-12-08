//! The `hex gate` command line through the real binary: the commands and
//! their tiers, `status` with and without a daemon, `audit verify`, the exit
//! codes, the JSON object every command prints under `--json`, the schemas
//! that describe those objects, and the printed hints.
//!
//! Every test runs the binary against a throwaway `GateEnv`. Tests that start
//! the daemon need a `TMPDIR` outside any git work tree on this machine:
//! `env TMPDIR=/dev/shm/t7tmp cargo nextest run -p hex --test cli`.
//! The `ux-cli` matrix and `json_output_check.py` run from the repository's
//! skills directory and need `python3`.
//!
//! The usage code is 2 and a bare call prints usage and exits 2: the record
//! carves both out of the matrix's default of 0 and 64, so the matrix runs
//! without its bare-invocation check and a test here holds that call.
//!
//! The checker reads an error's class from `code` or `kind`; the record
//! names the key `class`. The JSON test filters that one finding and no other.

#[cfg(test)]
mod support {
    use std::collections::BTreeMap;
    use std::fmt::Display;
    use std::fs::{self, File, TryLockError};
    use std::io;
    use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::Arc;

    use hex::gate::envelope::TYPE_CONSENT;
    use hex::gate::proto::{self, GateFile};
    use hex::gate::trust::{self, Pin, Trust};
    use hex::gate::verify::{Expect, Mode, VerifyError, verify};
    use hex::gate_daemon::audit::{Log, Options};
    use hex::gate_daemon::sign::Keyring;
    use hex::gate_daemon::state::{AuditLog as _, Signer as _};
    use hex::paths::Dirs;
    use hex_testkit::gate::{AuditChain, ConsentSpec, GateEnv, now_secs};
    use serde_json::{Value, json};

    pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

    /// A key id no daemon ever made.
    pub(crate) const STRANGER: &str = "00000000000000000000000000000000";

    /// The keys of the `status` object, in the record's order.
    pub(crate) const STATUS_KEYS: [&str; 17] = [
        "running",
        "reachable",
        "version",
        "protocol",
        "pid",
        "origin",
        "hosts",
        "control_port",
        "state",
        "kid",
        "trust_seq",
        "pin_kid",
        "key",
        "pairings",
        "sessions",
        "audit",
        "pairing_stalled",
    ];

    pub(crate) fn ok<T, E: Display>(result: Result<T, E>, what: &str) -> T {
        result.unwrap_or_else(|error| panic!("{what}: {error}"))
    }

    pub(crate) fn is_hex(text: &str, len: usize) -> bool {
        text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit())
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

    pub(crate) fn private_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            ok(fs::create_dir_all(parent), "create a directory");
        }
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

    #[cfg(unix)]
    fn private_dir(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        ok(
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)),
            "restrict a directory",
        );
    }

    #[cfg(not(unix))]
    fn private_dir(_path: &Path) {}

    fn layout(env: &GateEnv) -> Dirs {
        Dirs::from_bases(env.state_home(), env.config_home(), env.runtime_dir())
    }

    /// What one run of the binary printed and returned.
    #[derive(Debug)]
    pub(crate) struct Out {
        pub(crate) code: i32,
        pub(crate) stdout: String,
        pub(crate) stderr: String,
    }

    impl Out {
        /// Stdout as exactly one JSON object.
        pub(crate) fn object(&self) -> Value {
            let mut stream = serde_json::Deserializer::from_str(&self.stdout).into_iter::<Value>();
            let first = match stream.next() {
                Some(Ok(value)) => value,
                other => panic!("stdout is not one JSON value ({other:?}): {self:?}"),
            };
            assert!(
                stream.next().is_none(),
                "more than one JSON value: {self:?}"
            );
            assert!(first.is_object(), "not an object: {self:?}");
            first
        }

        /// The one object, checked against the committed schema `file`; an
        /// object with `ok: false` is checked against `error.json`.
        pub(crate) fn checked(&self, file: &str) -> Value {
            let doc = self.object();
            let file = if doc["ok"] == json!(false) {
                "error.json"
            } else {
                file
            };
            let found = violations(&schema(file), &doc);
            assert!(found.is_empty(), "{file}: {found:#?}\n{doc}");
            doc
        }

        /// A failed run: the exit code, one error object with `class` and the
        /// exit code in it, and nothing else on stdout.
        pub(crate) fn failed(&self, code: i32, class: &str) -> Value {
            assert_eq!(self.code, code, "{self:?}");
            let doc = self.checked("error.json");
            assert_eq!(doc["schema_version"], json!(1), "{doc}");
            assert_eq!(doc["ok"], json!(false), "{doc}");
            assert!(
                doc["command"].as_str().is_some_and(|name| !name.is_empty()),
                "{doc}"
            );
            let error = &doc["error"];
            assert_eq!(error["class"], json!(class), "{doc}");
            assert_eq!(error["exit"], json!(code), "{doc}");
            assert!(error["retryable"].is_boolean(), "{doc}");
            assert!(
                error["message"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "{doc}"
            );
            doc
        }

        /// A successful run of `command`: exit 0 and the result object.
        pub(crate) fn succeeded(&self, command: &str, file: &str) -> Value {
            assert_eq!(self.code, 0, "{self:?}");
            let doc = self.checked(file);
            assert_eq!(doc["schema_version"], json!(1), "{doc}");
            assert_eq!(doc["ok"], json!(true), "{doc}");
            assert_eq!(doc["command"], json!(command), "{doc}");
            doc
        }

        /// A failed text-mode run: the exit code and an `error:` line first.
        pub(crate) fn failed_text(&self, code: i32) {
            assert_eq!(self.code, code, "{self:?}");
            let first = self.stderr.lines().find(|line| !line.trim().is_empty());
            assert!(
                first.is_some_and(|line| line.starts_with("error:")),
                "{self:?}"
            );
        }

        /// The stderr lines that start with `prefix`.
        pub(crate) fn lines(&self, prefix: &str) -> Vec<&str> {
            self.stderr
                .lines()
                .filter(|line| line.starts_with(prefix))
                .collect()
        }
    }

    /// The seeded keys: the daemon's real key, trust file and pin.
    pub(crate) struct Seed {
        pub(crate) ring: Arc<Keyring>,
        pub(crate) kid: String,
    }

    /// One user environment and the commands that run in it.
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

        /// The built `hex`; every call names its `gate` subcommand first.
        pub(crate) fn exe() -> &'static str {
            env!("CARGO_BIN_EXE_hex")
        }

        /// `program` in this rig's environment.
        pub(crate) fn command(&self, program: &str) -> Command {
            let mut command = Command::new(program);
            self.env.apply(&mut command);
            command.stdin(Stdio::null());
            command
        }

        /// Runs `hex gate <args>` to its end, with `vars` set.
        pub(crate) fn run(&self, args: &[&str], vars: &[(&str, &str)]) -> Out {
            let mut command = self.command(Self::exe());
            command.arg("gate").args(args).envs(vars.iter().copied());
            out_of(&ok(command.output(), "hex gate runs"))
        }

        /// `run` with `--json` after the arguments.
        pub(crate) fn json(&self, args: &[&str]) -> Out {
            let mut all = args.to_vec();
            all.push("--json");
            self.run(&all, &[])
        }

        pub(crate) fn run_path(&self, name: &str) -> PathBuf {
            self.dirs.run().join(name)
        }

        pub(crate) fn state_path(&self, name: &str) -> PathBuf {
            self.dirs.state().join(name)
        }

        pub(crate) fn pin_path(&self) -> PathBuf {
            self.dirs.config().join("gate-pin.json")
        }

        pub(crate) fn trust_path(&self) -> PathBuf {
            self.state_path("trust.json")
        }

        pub(crate) fn gate_json(&self) -> Option<GateFile> {
            let bytes = fs::read(self.run_path("gate.json")).ok()?;
            proto::from_slice(&bytes).ok()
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

        /// The daemon's key, trust file and pin, written by the real keyring.
        pub(crate) fn seed_keys(&self) -> Seed {
            let ring = Arc::new(ok(Keyring::open(&self.dirs), "the keyring"));
            let kid = ring.kid().expect("a seeded key has a kid");
            Seed { ring, kid }
        }

        /// The audit log in this rig's state directory, signing with `seed`.
        pub(crate) fn open_log(&self, seed: &Seed) -> Log {
            ok(
                Log::open(self.dirs.state(), seed.ring.clone(), Options::default()),
                "the audit log",
            )
        }

        /// A log with a `start` line, drained so `audit.head` names it.
        pub(crate) fn seed_log(&self, seed: &Seed) -> (u64, String) {
            let log = self.open_log(seed);
            let receipt = ok(
                log.append("start", json!({"version": VERSION, "kid": seed.kid})),
                "append",
            );
            ok(log.drain(), "drain");
            (receipt.seq, receipt.head)
        }

        /// Writes `chain` as the log; `audit.head` names its last line when
        /// `head` is set.
        pub(crate) fn install_chain(&self, chain: &AuditChain, head: bool) {
            private_file(&self.state_path("audit.jsonl"), &chain.to_bytes());
            if head {
                private_file(
                    &self.state_path("audit.head"),
                    chain.head_json().to_string().as_bytes(),
                );
            }
        }

        /// Every file of the state and config directories, by path.
        pub(crate) fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
            let mut files = BTreeMap::new();
            collect(self.dirs.state(), &mut files);
            collect(self.dirs.config(), &mut files);
            files
        }

        pub(crate) fn trust(&self) -> Result<Trust, VerifyError> {
            trust::load_trust(&self.trust_path())
        }

        pub(crate) fn pin(&self) -> Result<Pin, VerifyError> {
            trust::load_pin(&self.pin_path())
        }

        /// `envelope` through the library's own verifier, against this rig's
        /// trust file and pin.
        pub(crate) fn verifies(&self, envelope: &[u8]) -> Result<(), VerifyError> {
            let trust = self.trust()?;
            let pin = self.pin()?;
            verify(
                envelope,
                &trust,
                &pin,
                &Expect {
                    payload_type: TYPE_CONSENT,
                    server_id: Some("server-test"),
                    epoch: Some("epoch-test"),
                    session_id: Some("session-test"),
                    now: now_secs(),
                    mode: Mode::Stored,
                },
            )
            .map(|_| ())
        }
    }

    impl Drop for Rig {
        /// A daemon a test started detached is drained, and killed when it will not drain.
        fn drop(&mut self) {
            if self.lock_is_free() {
                return;
            }
            let _ = self.run(&["stop"], &[]);
            #[cfg(unix)]
            if !self.lock_is_free()
                && let Some(file) = self.gate_json()
                && let Some(pid) = i32::try_from(file.pid)
                    .ok()
                    .and_then(rustix::process::Pid::from_raw)
            {
                let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
            }
        }
    }

    fn out_of(output: &std::process::Output) -> Out {
        Out {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn collect(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, into);
            } else if let Ok(bytes) = fs::read(&path) {
                into.insert(path, bytes);
            }
        }
    }

    /// A lock on `gate.lock`, held as a running daemon holds it.
    pub(crate) struct HeldLock {
        _file: File,
    }

    impl HeldLock {
        pub(crate) fn take(rig: &Rig) -> Self {
            let path = rig.run_path("gate.lock");
            private_file(&path, b"");
            let file = ok(
                File::options().read(true).write(true).open(&path),
                "open the lock",
            );
            ok(file.try_lock(), "take the lock");
            Self { _file: file }
        }
    }

    /// A `gate.json` for a daemon whose control port nothing listens on.
    pub(crate) fn write_dead_gate_json(rig: &Rig, kid: &str) -> u16 {
        let control_port = free_port();
        let file = json!({
            "schema_version": 1,
            "pid": std::process::id(),
            "version": VERSION,
            "protocol": [1, 1],
            "api_gate": [1, 1],
            "origin": format!("http://hex-gate.localhost:{}", rig.port),
            "control_port": control_port,
            "state": "running",
            "paired": false,
            "key": "ok",
            "kid": kid,
            "started": "2026-12-06T10:00:00Z",
        });
        private_file(&rig.run_path("gate.json"), file.to_string().as_bytes());
        private_file(&rig.run_path("control.token"), "ab".repeat(32).as_bytes());
        control_port
    }

    /// A chain of `lines` valid audit lines: a `start`, then `pair` lines.
    pub(crate) fn sample_chain(kid: &str, lines: u64) -> AuditChain {
        let mut chain = AuditChain::new();
        chain.append("start", &json!({"version": VERSION, "kid": kid}));
        for n in 2..=lines {
            chain.append(
                "pair",
                &json!({
                    "pairing": format!("p-{n}"),
                    "origin": "http://hex-gate.localhost:7741",
                    "method": "auto",
                }),
            );
        }
        chain
    }

    /// Signs a consent through the log, so the entry and the envelope name
    /// each other; `delivered` appends the verdict line after it.
    pub(crate) fn log_consent(
        seed: &Seed,
        log: &Log,
        record: &str,
        delivered: Option<&str>,
    ) -> Vec<u8> {
        let build = |seq: u64, prev: &str| {
            let mut spec = ConsentSpec::new(record, "decision-1", "a");
            spec.audit_seq = seq;
            spec.audit_prev = prev.to_owned();
            spec.body(&seed.kid)
        };
        let fields = json!({
            "record_id": record,
            "decision_id": "decision-1",
            "server_id": "server-test",
            "subject_sha256": "0".repeat(64),
            "option": "a",
            "pairing": "p-test",
            "nonce": "bm9uY2U",
            "dwell_ms": 5000,
            "outcome": "signed",
        });
        let (envelope, _) = ok(
            log.sign_and_append(TYPE_CONSENT, build, "consent", fields),
            "sign a consent",
        );
        if let Some(outcome) = delivered {
            ok(
                log.append(
                    "delivered",
                    json!({"ref": record, "server_id": "server-test", "outcome": outcome}),
                ),
                "append a verdict",
            );
        }
        envelope
    }

    /// A signed consent envelope no log line names.
    pub(crate) fn loose_envelope(seed: &Seed) -> Vec<u8> {
        let body = ConsentSpec::new("rec-loose", "decision-1", "a").body(&seed.kid);
        ok(
            seed.ring.sign(TYPE_CONSENT, body.to_string().as_bytes()),
            "sign a consent",
        )
    }

    /// A git repository whose common directory holds the consent receipts.
    pub(crate) struct Repo {
        dir: tempfile::TempDir,
    }

    impl Repo {
        pub(crate) fn new() -> Self {
            let dir = ok(tempfile::tempdir(), "a repository directory");
            let made = ok(
                Command::new("git")
                    .args(["init", "--quiet"])
                    .arg(dir.path())
                    .output(),
                "git runs",
            );
            assert!(made.status.success(), "git init failed: {made:?}");
            Self { dir }
        }

        pub(crate) fn path(&self) -> String {
            self.dir.path().display().to_string()
        }

        /// Stores `bytes` as the receipt of `record`, 0600 in 0700 directories.
        pub(crate) fn store(&self, record: &str, bytes: &[u8]) {
            let hex_dir = self.dir.path().join(".git").join("hex");
            let consent = hex_dir.join("consent");
            ok(fs::create_dir_all(&consent), "create the consent dir");
            private_dir(&hex_dir);
            private_dir(&consent);
            private_file(&consent.join(format!("{record}.json")), bytes);
        }

        pub(crate) fn remove(&self, record: &str) {
            let path = self
                .dir
                .path()
                .join(".git")
                .join("hex")
                .join("consent")
                .join(format!("{record}.json"));
            ok(fs::remove_file(path), "remove a receipt");
        }
    }

    // -----------------------------------------------------------------
    // The committed schemas and the validator that reads them
    // -----------------------------------------------------------------

    pub(crate) fn schemas_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("gate-schemas")
    }

    pub(crate) fn schema(file: &str) -> Value {
        let path = schemas_dir().join(file);
        let bytes = ok(fs::read(&path), &format!("the schema {}", path.display()));
        ok(serde_json::from_slice(&bytes), "the schema parses")
    }

    fn has_type(value: &Value, name: &str) -> bool {
        match name {
            "null" => value.is_null(),
            "boolean" => value.is_boolean(),
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            _ => false,
        }
    }

    /// What `value` breaks in `schema`. The validator reads the keywords the
    /// committed schemas use and reports any other as a finding, so a schema
    /// never rests on a keyword nothing checks.
    pub(crate) fn violations(schema: &Value, value: &Value) -> Vec<String> {
        let mut found = Vec::new();
        check(schema, value, "$", &mut found);
        found
    }

    fn check(schema: &Value, value: &Value, at: &str, found: &mut Vec<String>) {
        let Some(map) = schema.as_object() else {
            found.push(format!("{at}: a schema is not an object"));
            return;
        };
        for (key, rule) in map {
            match key.as_str() {
                "$schema" | "$id" | "title" | "description" | "$comment" | "default"
                | "examples" | "x-schema-version" => {}
                "type" => {
                    let names: Vec<&str> = rule.as_str().map_or_else(
                        || {
                            rule.as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .collect()
                        },
                        |name| vec![name],
                    );
                    if !names.iter().any(|name| has_type(value, name)) {
                        found.push(format!("{at}: not of type {names:?}"));
                    }
                }
                "const" => {
                    if value != rule {
                        found.push(format!("{at}: not the constant {rule}"));
                    }
                }
                "enum" => {
                    if !rule.as_array().is_some_and(|all| all.contains(value)) {
                        found.push(format!("{at}: not one of {rule}"));
                    }
                }
                "required" => {
                    let names = rule
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str);
                    for name in names {
                        if value
                            .as_object()
                            .is_some_and(|object| !object.contains_key(name))
                        {
                            found.push(format!("{at}: `{name}` is missing"));
                        }
                    }
                }
                "properties" => {
                    let known = rule.as_object();
                    for (name, sub) in known.into_iter().flatten() {
                        if let Some(inner) = value.get(name) {
                            check(sub, inner, &format!("{at}.{name}"), found);
                        }
                    }
                }
                "additionalProperties" => {
                    let known = map.get("properties").and_then(Value::as_object);
                    let extras = value.as_object().into_iter().flatten().filter(|(name, _)| {
                        !known.is_some_and(|known| known.contains_key(name.as_str()))
                    });
                    for (name, inner) in extras {
                        match rule {
                            Value::Bool(false) => {
                                found.push(format!("{at}: `{name}` is not allowed"));
                            }
                            Value::Bool(true) => {}
                            sub => check(sub, inner, &format!("{at}.{name}"), found),
                        }
                    }
                }
                "items" => {
                    for (index, inner) in value.as_array().into_iter().flatten().enumerate() {
                        check(rule, inner, &format!("{at}[{index}]"), found);
                    }
                }
                "minItems" | "maxItems" | "minLength" | "maxLength" => {
                    bound(key, rule, value, at, found);
                }
                "anyOf" | "oneOf" => {
                    let matches = rule
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|sub| violations(sub, value).is_empty())
                        .count();
                    let bad = if key == "anyOf" {
                        matches == 0
                    } else {
                        matches != 1
                    };
                    if bad {
                        found.push(format!("{at}: {key} matched {matches} branches"));
                    }
                }
                other => found.push(format!(
                    "{at}: keyword `{other}` is not read by this validator"
                )),
            }
        }
    }

    /// `minItems`, `maxItems`, `minLength` and `maxLength`.
    fn bound(key: &str, rule: &Value, value: &Value, at: &str, found: &mut Vec<String>) {
        let wanted = rule.as_u64().unwrap_or(0);
        let have = match key {
            "minItems" | "maxItems" => value.as_array().map(Vec::len),
            _ => value.as_str().map(|text| text.chars().count()),
        };
        let have = have.map(|count| u64::try_from(count).unwrap_or(u64::MAX));
        let broken = have.is_some_and(|have| {
            if key.starts_with("min") {
                have < wanted
            } else {
                have > wanted
            }
        });
        if broken {
            found.push(format!("{at}: {key} {wanted} broken"));
        }
    }
}

use std::fs;

use hex::gate::audit::{self as gate_audit, FIRST_PREV};
use hex::gate::invocation;
use hex::gate::proto::{self, AuditHead, PinFile, PinSource};
use hex::gate::verify::VerifyError;
use hex::gate_daemon::sign::Keyring;
use hex::gate_daemon::state::{AuditLog as _, Signer as _};
use hex_testkit::gate::{AuditChain, sha256_hex};
use serde_json::{Value, json};
use support::{
    HeldLock, Out, Repo, Rig, STATUS_KEYS, STRANGER, VERSION, is_hex, log_consent, loose_envelope,
    ok, sample_chain, schema, schemas_dir, squat, violations, write_dead_gate_json,
};

/// Every command of the surface, as the root help lists them.
const COMMANDS: [&str; 10] = [
    "start", "serve", "stop", "status", "pair", "unpair", "key", "trust", "audit", "version",
];

/// Every schema file the surface commits.
const SCHEMA_FILES: [&str; 10] = [
    "error.json",
    "result-audit-verify.json",
    "result-key-reset.json",
    "result-pair.json",
    "result-start.json",
    "result-status.json",
    "result-stop.json",
    "result-trust-accept.json",
    "result-unpair.json",
    "result-version.json",
];

fn pin_file(rig: &Rig) -> PinFile {
    let bytes = ok(fs::read(rig.pin_path()), "the pin file");
    ok(proto::from_slice(&bytes), "the pin parses")
}

/// The command names under the `Commands:` heading of a help text.
fn listed(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| !line.ends_with("Commands:"))
        .skip(1)
        .take_while(|line| line.starts_with(' ') && !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

// ---------------------------------------------------------------------
// Usage, help and version
// ---------------------------------------------------------------------

#[test]
fn a_bare_call_prints_usage_and_exits_2() {
    let rig = Rig::new();
    let out = rig.run(&[], &[]);
    assert_eq!(out.code, 2, "{out:?}");
    assert!(
        format!("{}{}", out.stdout, out.stderr).contains("Usage:"),
        "{out:?}"
    );
}

#[test]
fn an_unknown_command_is_a_usage_error_that_suggests_the_nearest() {
    let rig = Rig::new();
    let out = rig.run(&["star"], &[]);
    out.failed_text(2);
    assert!(out.stderr.contains("start"), "{out:?}");
}

#[test]
fn bogus_flag_with_json_prints_one_object_and_exits_2() {
    let rig = Rig::new();
    let after = rig.run(&["--bogus", "--json"], &[]);
    let before = rig.run(&["--json", "--bogus"], &[]);
    let doc = after.failed(2, "invalid_input");
    assert!(
        doc["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("--bogus")),
        "{doc}"
    );
    assert_eq!(before.stdout, after.stdout);
    assert_eq!(before.code, 2);
    let unknown = rig.json(&["nope"]);
    unknown.failed(2, "invalid_input");
}

#[test]
fn the_root_help_lists_every_command_and_each_group_its_verbs() {
    let rig = Rig::new();
    let root = rig.run(&["--help"], &[]);
    assert_eq!(root.code, 0, "{root:?}");
    let names = listed(&root.stdout);
    for command in COMMANDS {
        assert!(
            names.iter().any(|name| name == command),
            "{command}: {names:?}"
        );
    }
    for (group, verb) in [("key", "reset"), ("trust", "accept"), ("audit", "verify")] {
        let help = rig.run(&[group, "--help"], &[]);
        assert_eq!(help.code, 0, "{help:?}");
        assert_eq!(listed(&help.stdout), [verb], "{group}");
        let bare = rig.run(&[group], &[]);
        assert_eq!(bare.code, 2, "a group alone is a usage error: {bare:?}");
    }
}

#[test]
fn version_prints_the_crate_version_in_text_and_json() {
    let rig = Rig::new();
    for args in [&["version"][..], &["--version"]] {
        let out = rig.run(args, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("hex gate {VERSION}\n"), "{args:?}");
        assert_eq!(out.stderr, "", "{args:?}");
    }
    let after = rig.run(&["version", "--json"], &[]);
    let before = rig.run(&["--json", "version"], &[]);
    assert_eq!(after.stdout, before.stdout);
    let doc = after.succeeded("version", "result-version.json");
    assert_eq!(doc["version"], json!(VERSION));
    assert_eq!(doc["envelope"], json!(1));
    for key in ["protocol", "api_gate"] {
        let range = doc[key].as_array().expect("a range");
        let ends: Vec<u64> = range.iter().filter_map(Value::as_u64).collect();
        assert!(ends.len() == 2 && ends[0] <= ends[1], "{key}: {doc}");
    }
}

#[test]
fn a_command_that_needs_an_argument_is_a_usage_error() {
    let rig = Rig::new();
    for args in [
        &["unpair"][..],
        &["unpair", "p-1", "--all"],
        &["trust", "accept"],
        &["audit", "verify", "--witness", "nope"],
        &["audit", "verify", "--witness", "x:y"],
    ] {
        let out = rig.json(args);
        out.failed(2, "invalid_input");
    }
}

// ---------------------------------------------------------------------
// stop, start and status
// ---------------------------------------------------------------------

#[test]
fn stop_when_stopped_exits_0_already_stopped() {
    let rig = Rig::new();
    let text = rig.run(&["stop"], &[]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(text.stdout.contains("already stopped"), "{text:?}");
    let json = rig.json(&["stop"]);
    json.succeeded("stop", "result-stop.json");
}

#[test]
fn status_without_a_daemon_exits_3_and_reads_the_state_files_itself() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let (seq, head) = rig.seed_log(&seed);

    let out = rig.json(&["status"]);
    let doc = out.failed(3, "unavailable");
    let partial = doc["error"]["partial"]
        .as_object()
        .expect("a partial status");
    let mut keys: Vec<&str> = partial.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = STATUS_KEYS.to_vec();
    want.sort_unstable();
    assert_eq!(keys, want, "{doc}");
    assert_eq!(partial["running"], json!(false));
    assert_eq!(partial["reachable"], json!(false));
    assert_eq!(partial["pid"], Value::Null);
    assert_eq!(partial["control_port"], Value::Null);
    assert_eq!(partial["kid"], json!(seed.kid));
    assert_eq!(partial["pin_kid"], json!(seed.kid));
    assert_eq!(partial["trust_seq"], json!(1));
    assert_eq!(partial["audit"], json!({"seq": seq, "head": head}));
    assert_eq!(partial["pairings"], json!([]));
    assert_eq!(partial["sessions"], json!([]));

    let text = rig.run(&["status"], &[]);
    text.failed_text(3);
}

#[test]
fn status_with_a_held_lock_and_a_dead_control_port_is_running_but_unreachable() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let _lock = HeldLock::take(&rig);
    let control_port = write_dead_gate_json(&rig, &seed.kid);

    let out = rig.json(&["status"]);
    let doc = out.failed(3, "unavailable");
    let partial = &doc["error"]["partial"];
    assert_eq!(partial["running"], json!(true), "{doc}");
    assert_eq!(partial["reachable"], json!(false), "{doc}");
    assert_eq!(partial["pid"], json!(std::process::id()), "{doc}");
    assert_eq!(partial["control_port"], json!(control_port), "{doc}");
    assert_eq!(partial["version"], json!(VERSION), "{doc}");
    assert_eq!(partial["kid"], json!(seed.kid), "{doc}");
    assert!(
        !out.stdout.contains(&"ab".repeat(32)),
        "the control token never reaches the output"
    );
}

#[test]
fn start_status_stop_round_trip_in_json() {
    let rig = Rig::new();
    let started = rig.json(&["start"]);
    started.succeeded("start", "result-start.json");
    let file = rig.gate_json().expect("the daemon wrote gate.json");

    let status = rig.json(&["status"]);
    let doc = status.succeeded("status", "result-status.json");
    let mut keys: Vec<&str> = doc
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut want: Vec<&str> = STATUS_KEYS.to_vec();
    want.extend(["schema_version", "ok", "command"]);
    want.sort_unstable();
    assert_eq!(keys, want, "{doc}");
    assert_eq!(doc["running"], json!(true));
    assert_eq!(doc["reachable"], json!(true));
    assert_eq!(doc["version"], json!(VERSION));
    assert_eq!(doc["pid"], json!(file.pid));
    assert_eq!(
        doc["origin"],
        json!(format!("http://hex-gate.localhost:{}", rig.port))
    );
    assert_eq!(doc["control_port"], json!(file.control_port));
    assert_eq!(doc["state"], json!("running"));
    assert_eq!(doc["key"], json!("ok"));
    assert_eq!(doc["kid"], json!(file.kid));
    assert_eq!(doc["pin_kid"], doc["kid"]);
    assert_eq!(doc["trust_seq"], json!(1));
    assert_eq!(doc["pairings"], json!([]));
    assert_eq!(doc["sessions"], json!([]));
    assert_eq!(doc["pairing_stalled"], json!(false));
    assert!(
        doc["audit"]["seq"].as_u64().is_some_and(|seq| seq >= 1),
        "{doc}"
    );
    assert!(
        doc["audit"]["head"]
            .as_str()
            .is_some_and(|head| is_hex(head, 64)),
        "{doc}"
    );
    let token = fs::read_to_string(rig.run_path("control.token")).expect("a token");
    assert!(
        !status.stdout.contains(token.trim()),
        "status holds no secret"
    );

    let stopped = rig.json(&["stop"]);
    stopped.succeeded("stop", "result-stop.json");
    assert!(rig.lock_is_free(), "the daemon drained");

    let after = rig.json(&["status"]);
    let doc = after.failed(3, "unavailable");
    assert_eq!(doc["error"]["partial"]["running"], json!(false), "{doc}");
    assert_eq!(doc["error"]["partial"]["kid"], json!(file.kid), "{doc}");
}

#[test]
fn start_on_a_held_port_exits_3_port_in_use() {
    let rig = Rig::new();
    let _held = squat(rig.port);
    let out = rig.json(&["start"]);
    let doc = out.failed(3, "port_in_use");
    assert!(
        doc["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains(&rig.port.to_string())),
        "{doc}"
    );
    rig.run(&["start"], &[]).failed_text(3);
}

#[test]
fn pairing_commands_without_a_daemon_exit_3_unavailable() {
    let rig = Rig::new();
    for args in [
        &["pair"][..],
        &["pair", "--manual"],
        &["unpair", "p-1"],
        &["unpair", "--all"],
    ] {
        rig.json(args).failed(3, "unavailable");
        rig.run(args, &[]).failed_text(3);
    }
}

// ---------------------------------------------------------------------
// start, stop, pair, unpair and key reset against a running daemon
// ---------------------------------------------------------------------

#[test]
fn start_and_stop_report_the_pid_the_daemon_has() {
    let rig = Rig::new();
    let text = rig.run(&["start"], &[]);
    assert_eq!(text.code, 0, "{text:?}");
    let file = rig.gate_json().expect("the daemon wrote gate.json");
    assert_eq!(text.stdout, format!("started (pid {})\n", file.pid));

    let again = rig.json(&["start"]);
    let doc = again.succeeded("start", "result-start.json");
    assert_eq!(doc["outcome"], json!("already"), "{doc}");
    assert_eq!(doc["pid"], json!(file.pid), "{doc}");
    assert_eq!(doc.get("replaced_pid"), None, "{doc}");

    let stopped = rig.json(&["stop"]);
    let doc = stopped.succeeded("stop", "result-stop.json");
    assert_eq!(doc["stopped"], json!(true), "{doc}");
    assert_eq!(doc["pid"], json!(file.pid), "{doc}");
    assert!(rig.lock_is_free(), "the daemon drained");

    let none = rig.json(&["stop"]);
    let doc = none.succeeded("stop", "result-stop.json");
    assert_eq!(doc["stopped"], json!(false), "{doc}");
    assert_eq!(doc["pid"], Value::Null, "{doc}");
    assert_eq!(rig.run(&["stop"], &[]).stdout, "already stopped\n");
}

#[test]
fn start_json_names_a_failure_in_its_own_class_without_a_child() {
    let rig = Rig::new();
    let _held = squat(rig.port);
    let doc = rig.json(&["start"]).failed(3, "port_in_use");
    let hint = doc["error"]["hint"].as_str().expect("a hint");
    assert!(hint.contains("port"), "{doc}");
}

/// `pairings.json` holding one browser whose device key is made now.
#[cfg(unix)]
fn seed_pairing(rig: &Rig, id: &str) {
    let key = loop {
        let mut seed = [0_u8; 32];
        ok(getrandom::fill(&mut seed), "random bytes");
        if let Ok(key) = p256::ecdsa::SigningKey::from_slice(&seed) {
            break key;
        }
    };
    let point = key.verifying_key().to_sec1_point(false);
    let bytes = point.as_bytes();
    let now = hex::console::now_rfc3339();
    let stamp = format!("{}Z", now.get(..19).unwrap_or_default());
    let b64 = base64::prelude::BASE64_URL_SAFE_NO_PAD;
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
                "x": base64::Engine::encode(&b64, bytes.get(1..33).unwrap_or_default()),
                "y": base64::Engine::encode(&b64, bytes.get(33..65).unwrap_or_default()),
            },
            "ua": "a test browser",
        }],
    });
    ok(rig.dirs.prepare(), "prepare the state directories");
    support::private_file(
        &rig.state_path("pairings.json"),
        table.to_string().as_bytes(),
    );
}

/// Starts the daemon in a session that may open a browser, with `opener`
/// standing in for it.
#[cfg(unix)]
fn start_with_opener(rig: &Rig, opener: &std::path::Path) {
    let mut command = rig.command(Rig::exe());
    for name in ["SSH_CONNECTION", "WSL_DISTRO_NAME", "WSL_INTEROP"] {
        command.env_remove(name);
    }
    command
        .args(["gate", "start"])
        .env("HEX_GATE_OPENER", opener);
    let started = ok(command.output(), "start runs");
    assert!(started.status.success(), "{started:?}");
}

#[cfg(unix)]
#[test]
fn pair_and_unpair_pass_against_a_running_daemon() {
    use std::os::unix::fs::PermissionsExt;

    let rig = Rig::new();
    seed_pairing(&rig, "p-cli-1");
    let marker = rig.env.root().join("opened.txt");
    let opener = rig.env.root().join("opener.sh");
    ok(
        fs::write(
            &opener,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n",
                marker.display()
            ),
        ),
        "write the opener",
    );
    ok(
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)),
        "make the opener runnable",
    );
    start_with_opener(&rig, &opener);

    let doc = rig.json(&["pair"]).succeeded("pair", "result-pair.json");
    assert_eq!(doc["mode"], json!("auto"), "{doc}");
    assert_eq!(doc["code"], Value::Null, "{doc}");

    // Without a terminal `--manual` has nobody to ask.
    let manual = rig.json(&["pair", "--manual"]);
    manual.failed(2, "invalid_input");
    let text = rig.run(&["pair", "--manual"], &[]);
    text.failed_text(2);
    assert!(text.stderr.contains("terminal"), "{text:?}");

    let status = rig.json(&["status"]);
    let status = status.succeeded("status", "result-status.json");
    assert_eq!(status["pairings"][0]["id"], json!("p-cli-1"), "{status}");

    let none = rig.json(&["unpair", "p-missing"]);
    let doc = none.succeeded("unpair", "result-unpair.json");
    assert_eq!(doc["removed"], json!([]), "{doc}");

    let ended = rig.json(&["unpair", "p-cli-1"]);
    let doc = ended.succeeded("unpair", "result-unpair.json");
    assert_eq!(doc["removed"][0]["id"], json!("p-cli-1"), "{doc}");
    let status = rig.json(&["status"]);
    let status = status.succeeded("status", "result-status.json");
    assert_eq!(status["pairings"], json!([]), "{status}");
    let text = rig.run(&["unpair", "--all"], &[]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(text.stdout.contains("no such pairing"), "{text:?}");
}

#[test]
fn key_reset_pass_against_a_running_daemon() {
    let rig = Rig::new();
    assert_eq!(rig.run(&["start"], &[]).code, 0);
    let file = rig.gate_json().expect("gate.json");
    let old = file.kid.expect("a kid");

    let refused = rig.json(&["key", "reset", &format!("--confirm={STRANGER}")]);
    refused.failed(1, "policy");
    let confirm = format!("--confirm={old}");
    let done = rig.json(&["key", "reset", &confirm]);
    let doc = done.succeeded("key reset", "result-key-reset.json");
    let fresh = doc["kid"].as_str().expect("a new kid").to_owned();
    assert!(is_hex(&fresh, 32) && fresh != old, "{doc}");

    let status = rig.json(&["status"]);
    let status = status.succeeded("status", "result-status.json");
    assert_eq!(status["kid"], json!(fresh), "{status}");
}

// ---------------------------------------------------------------------
// trust accept
// ---------------------------------------------------------------------

#[test]
fn trust_accept_without_force_exits_1_with_try_and_override() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    ok(fs::remove_file(rig.pin_path()), "delete the pin");
    let before = rig.snapshot();
    let prefix = invocation::prefix();

    let out = rig.run(&["trust", "accept", &seed.kid], &[]);
    out.failed_text(1);
    let (tries, overrides) = (out.lines("Try: "), out.lines("Override: "));
    assert_eq!((tries.len(), overrides.len()), (1, 1), "{out:?}");
    let position = |prefix: &str| out.stderr.lines().position(|line| line.starts_with(prefix));
    assert!(position("Try: ") < position("Override: "), "{out:?}");
    assert!(tries[0].starts_with(&format!("Try: {prefix} ")), "{out:?}");
    assert!(!tries[0].contains("--force"), "{out:?}");
    assert_eq!(
        overrides[0],
        format!("Override: {prefix} trust accept {} --force", seed.kid)
    );
    assert_eq!(rig.snapshot(), before, "a refusal writes nothing");

    let json = rig.json(&["trust", "accept", &seed.kid]);
    let doc = json.failed(1, "policy");
    assert!(
        doc["error"]["hint"]
            .as_str()
            .is_some_and(|hint| hint.contains(&prefix)),
        "{doc}"
    );
    assert_eq!(rig.snapshot(), before);
}

#[test]
fn trust_accept_restores_a_deleted_pin_so_the_next_verify_passes() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let envelope = loose_envelope(&seed);
    assert_eq!(
        rig.verifies(&envelope),
        Ok(()),
        "verifies with the first-run pin"
    );

    ok(fs::remove_file(rig.pin_path()), "delete the pin");
    assert_eq!(rig.verifies(&envelope), Err(VerifyError::TrustMissing));

    let out = rig.json(&["trust", "accept", &seed.kid, "--force"]);
    out.succeeded("trust accept", "result-trust-accept.json");
    let pin = pin_file(&rig);
    assert_eq!(pin.kid, seed.kid);
    assert_eq!(pin.trust_seq, 1);
    assert_eq!(pin.accepted_by, PinSource::Human);
    assert_eq!(rig.verifies(&envelope), Ok(()), "the next verify passes");
}

#[test]
fn trust_accept_of_another_kid_is_refused_and_writes_nothing() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    ok(fs::remove_file(rig.pin_path()), "delete the pin");
    let before = rig.snapshot();
    let out = rig.json(&["trust", "accept", STRANGER, "--force"]);
    out.failed(1, "policy");
    assert_eq!(rig.snapshot(), before);
    assert_ne!(seed.kid, STRANGER);
}

#[test]
fn trust_accept_dry_run_predicts_the_real_run_and_writes_nothing() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    ok(fs::remove_file(rig.pin_path()), "delete the pin");
    let before = rig.snapshot();

    let refused = rig.run(&["trust", "accept", &seed.kid, "--dry-run"], &[]);
    refused.failed_text(1);
    assert_eq!(refused.lines("Try: ").len(), 1, "{refused:?}");

    let text = rig.run(&["trust", "accept", &seed.kid, "--force", "--dry-run"], &[]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(text.stdout.contains("would"), "{text:?}");
    let json = rig.json(&["trust", "accept", &seed.kid, "--force", "--dry-run"]);
    json.succeeded("trust accept", "result-trust-accept.json");
    assert_eq!(rig.snapshot(), before, "a dry run writes nothing");
}

// ---------------------------------------------------------------------
// key reset
// ---------------------------------------------------------------------

#[test]
fn key_reset_without_a_matching_confirm_exits_1_with_try_and_override() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let before = rig.snapshot();
    let prefix = invocation::prefix();

    let missing = rig.run(&["key", "reset"], &[]);
    missing.failed_text(1);
    let (tries, overrides) = (missing.lines("Try: "), missing.lines("Override: "));
    assert_eq!((tries.len(), overrides.len()), (1, 1), "{missing:?}");
    assert!(
        tries[0].starts_with(&format!("Try: {prefix} ")),
        "{missing:?}"
    );
    assert!(!tries[0].contains("--confirm"), "{missing:?}");
    assert_eq!(
        overrides[0],
        format!("Override: {prefix} key reset --confirm={}", seed.kid)
    );
    rig.json(&["key", "reset"]).failed(1, "policy");

    let wrong = format!("--confirm={STRANGER}");
    rig.json(&["key", "reset", &wrong]).failed(1, "policy");
    rig.json(&["key", "reset", &wrong, "--dry-run"])
        .failed(1, "policy");
    assert_eq!(rig.snapshot(), before, "a refusal changes nothing");
}

#[test]
fn key_reset_dry_run_changes_nothing() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let before = rig.snapshot();
    let confirm = format!("--confirm={}", seed.kid);

    let text = rig.run(&["key", "reset", &confirm, "--dry-run"], &[]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(text.stdout.contains("would"), "{text:?}");
    let json = rig.json(&["key", "reset", &confirm, "--dry-run"]);
    json.succeeded("key reset", "result-key-reset.json");
    assert_eq!(rig.snapshot(), before);
}

#[test]
fn key_reset_replaces_the_key_and_the_pin() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let old = loose_envelope(&seed);
    assert_eq!(rig.verifies(&old), Ok(()));

    let confirm = format!("--confirm={}", seed.kid);
    let out = rig.json(&["key", "reset", &confirm]);
    let doc = out.succeeded("key reset", "result-key-reset.json");
    let fresh = doc["kid"].as_str().expect("the new kid").to_owned();
    assert!(is_hex(&fresh, 32) && fresh != seed.kid, "{doc}");

    let trust = rig.trust().expect("the trust file");
    assert_eq!(
        trust.active().map(|key| key.kid.as_str()),
        Some(fresh.as_str())
    );
    assert_eq!(trust.seq, 2);
    let pin = pin_file(&rig);
    assert_eq!(
        (pin.kid.as_str(), pin.accepted_by),
        (fresh.as_str(), PinSource::KeyReset)
    );
    assert!(
        !rig.state_path("key")
            .join(format!("{}.json", seed.kid))
            .exists()
    );
    assert_eq!(rig.verifies(&old), Err(VerifyError::RevokedKey));
    let reopened = ok(Keyring::open(&rig.dirs), "reopen the keyring");
    assert_eq!(reopened.kid().as_deref(), Some(fresh.as_str()));

    let again = rig.json(&["key", "reset", &confirm]);
    again.failed(1, "policy");
}

// ---------------------------------------------------------------------
// audit verify
// ---------------------------------------------------------------------

#[test]
fn audit_verify_passes_a_clean_log_and_reports_its_head() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let chain = sample_chain(&seed.kid, 5);
    rig.install_chain(&chain, true);

    let text = rig.run(&["audit", "verify"], &[]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(!text.stdout.trim().is_empty(), "{text:?}");
    let out = rig.json(&["audit", "verify"]);
    let doc = out.succeeded("audit verify", "result-audit-verify.json");
    let (seq, head) = chain.head();
    assert_eq!(
        (doc["seq"].as_u64(), doc["head"].as_str()),
        (Some(seq), Some(head.as_str()))
    );
}

#[test]
fn audit_verify_exits_1_on_fork() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let mut chain = sample_chain(&seed.kid, 5);
    assert!(chain.edit_line(2, |line| {
        line.insert("origin".to_owned(), json!("http://other.localhost:7741"));
    }));
    rig.install_chain(&chain, false);

    let doc = rig.json(&["audit", "verify"]).failed(1, "audit_fork");
    assert!(
        doc["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains('3')),
        "the message names the line where the chain breaks: {doc}"
    );
    let text = rig.run(&["audit", "verify"], &[]);
    text.failed_text(1);
    assert!(text.stderr.contains("audit_fork"), "{text:?}");
}

#[test]
fn audit_verify_exits_1_when_the_log_no_longer_reaches_the_recorded_head() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let original = sample_chain(&seed.kid, 5);

    // A consistent rewrite: every link holds, the last line is not the one
    // the drain recorded.
    let mut rewritten = original.clone();
    assert!(rewritten.edit_line(2, |line| {
        line.insert("origin".to_owned(), json!("http://other.localhost:7741"));
    }));
    assert!(rewritten.rechain_after(2));
    rig.install_chain(&rewritten, false);
    private_head(&rig, &original);
    rig.json(&["audit", "verify"]).failed(1, "audit_rewind");

    // A log cut back below the recorded head.
    let mut cut = original.clone();
    cut.truncate(3);
    rig.install_chain(&cut, false);
    private_head(&rig, &original);
    rig.json(&["audit", "verify"]).failed(1, "audit_rewind");
}

fn private_head(rig: &Rig, chain: &AuditChain) {
    support::private_file(
        &rig.state_path("audit.head"),
        chain.head_json().to_string().as_bytes(),
    );
    let recorded: AuditHead = ok(
        proto::from_slice(&ok(fs::read(rig.state_path("audit.head")), "audit.head")),
        "audit.head parses",
    );
    assert_eq!(recorded.seq, chain.head().0);
}

#[test]
fn audit_verify_checks_a_witnessed_head() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let chain = sample_chain(&seed.kid, 5);
    rig.install_chain(&chain, true);
    let at = |seq: u64| {
        let line = chain.line(seq).expect("a line");
        format!("{seq}:{}", sha256_hex(line))
    };

    for seq in [1, 3, 5] {
        let out = rig.json(&["audit", "verify", "--witness", &at(seq)]);
        out.succeeded("audit verify", "result-audit-verify.json");
    }
    let wrong = format!("3:{}", sha256_hex(b"not the line"));
    rig.json(&["audit", "verify", "--witness", &wrong])
        .failed(1, "audit_fork");
    let beyond = format!("9:{}", sha256_hex(b"a line that is not there"));
    rig.json(&["audit", "verify", "--witness", &beyond])
        .failed(1, "audit_rewind");

    // A session that witnessed line 3 before the log was edited below it.
    let witnessed = at(3);
    let mut rewritten = chain.clone();
    assert!(rewritten.edit_line(2, |line| {
        line.insert("origin".to_owned(), json!("http://other.localhost:7741"));
    }));
    assert!(rewritten.rechain_after(2));
    rig.install_chain(&rewritten, false);
    rig.json(&["audit", "verify", "--witness", &witnessed])
        .failed(1, "audit_fork");
}

/// A logged consent that was delivered, its receipt, and the repository.
fn consent_rig(delivered: &str) -> (Rig, support::Seed, Vec<u8>, Repo) {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let log = rig.open_log(&seed);
    ok(
        log.append("start", json!({"version": VERSION, "kid": seed.kid})),
        "append",
    );
    let envelope = log_consent(&seed, &log, "rec-1", Some(delivered));
    ok(log.drain(), "drain");
    (rig, seed, envelope, Repo::new())
}

#[test]
fn audit_verify_repo_passes_with_the_stored_receipt() {
    let (rig, _seed, envelope, repo) = consent_rig("applied");
    repo.store("rec-1", &envelope);
    let out = rig.json(&["audit", "verify", "--repo", &repo.path()]);
    out.succeeded("audit verify", "result-audit-verify.json");
    let plain = rig.run(&["audit", "verify"], &[]);
    assert_eq!(
        plain.code, 0,
        "without --repo no receipt is read: {plain:?}"
    );
}

#[test]
fn audit_verify_repo_exits_1_on_a_mismatched_receipt() {
    let (rig, _seed, envelope, repo) = consent_rig("applied");
    let mut changed = envelope;
    changed.push(b' ');
    repo.store("rec-1", &changed);
    let doc = rig
        .json(&["audit", "verify", "--repo", &repo.path()])
        .failed(1, "envelope_mismatch");
    assert!(
        doc["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("rec-1")),
        "{doc}"
    );
}

#[test]
fn audit_verify_repo_exits_1_on_a_missing_receipt_that_was_applied() {
    let (rig, _seed, envelope, repo) = consent_rig("applied");
    repo.store("rec-1", &envelope);
    repo.remove("rec-1");
    let doc = rig
        .json(&["audit", "verify", "--repo", &repo.path()])
        .failed(1, "envelope_missing");
    assert!(
        doc["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("rec-1")),
        "{doc}"
    );
}

#[test]
fn audit_verify_repo_does_not_expect_a_receipt_for_a_consent_never_delivered() {
    for verdict in ["unavailable", "refused"] {
        let (rig, _seed, _envelope, repo) = consent_rig(verdict);
        let out = rig.json(&["audit", "verify", "--repo", &repo.path()]);
        out.succeeded("audit verify", "result-audit-verify.json");
    }
}

#[test]
fn signed_output_verifies_with_gate_verify() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let log = rig.open_log(&seed);
    ok(
        log.append("start", json!({"version": VERSION, "kid": seed.kid})),
        "append",
    );
    let first = log_consent(&seed, &log, "rec-1", Some("applied"));
    let second = log_consent(&seed, &log, "rec-2", Some("applied"));
    let receipt = ok(
        log.append("stop", json!({"version": VERSION, "kid": seed.kid})),
        "append",
    );
    ok(log.drain(), "drain");

    // The daemon's own envelopes pass the library verifier in stored mode.
    for envelope in [&first, &second] {
        assert_eq!(rig.verifies(envelope), Ok(()));
    }
    assert_eq!(rig.verifies(b"{}"), Err(VerifyError::Malformed));

    // The log passes the library's reader and link check up to its head.
    let entries = ok(
        gate_audit::read(rig.dirs.state(), 1, u64::MAX),
        "the log reads",
    );
    assert_eq!(entries.len(), 6);
    let head = ok(
        gate_audit::check_links(FIRST_PREV, &entries),
        "the links hold",
    );
    assert_eq!(head, receipt.head);
    let recorded: AuditHead = ok(
        proto::from_slice(&ok(fs::read(rig.state_path("audit.head")), "audit.head")),
        "audit.head parses",
    );
    assert_eq!(
        (recorded.seq, recorded.head.as_str()),
        (receipt.seq, head.as_str())
    );

    // Each consent line and its envelope name each other, and the signed body
    // names the line it will be written as.
    for (record, envelope) in [("rec-1", &first), ("rec-2", &second)] {
        let line = entries
            .iter()
            .find(|entry| {
                entry.event == "consent"
                    && String::from_utf8_lossy(&entry.raw).contains(&format!("\"{record}\""))
            })
            .expect("the consent line");
        let value: Value = ok(serde_json::from_slice(&line.raw), "the line parses");
        assert_eq!(value["envelope_sha256"], json!(sha256_hex(envelope)));
        let wire: Value = ok(serde_json::from_slice(envelope), "the envelope parses");
        let body = base64_url_decode(wire["payload"].as_str().expect("a payload"));
        let body: Value = ok(serde_json::from_slice(&body), "the body parses");
        assert_eq!(body["audit"]["seq"], json!(line.seq));
        assert_eq!(body["audit"]["prev"], json!(line.prev));
    }

    // The command line agrees with the library.
    let repo = Repo::new();
    repo.store("rec-1", &first);
    repo.store("rec-2", &second);
    let out = rig.json(&["audit", "verify", "--repo", &repo.path()]);
    let doc = out.succeeded("audit verify", "result-audit-verify.json");
    assert_eq!(doc["seq"], json!(receipt.seq));
    assert_eq!(doc["head"], json!(receipt.head));
}

fn base64_url_decode(text: &str) -> Vec<u8> {
    use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
    ok(BASE64_URL_SAFE_NO_PAD.decode(text), "base64url")
}

// ---------------------------------------------------------------------
// Hints
// ---------------------------------------------------------------------

/// Every run that fails with a hint, in text and in JSON.
fn failing_runs(rig: &Rig, seed: &support::Seed, fork: &Rig) -> Vec<Out> {
    let kid = seed.kid.as_str();
    let confirm = format!("--confirm={STRANGER}");
    let held = squat(rig.port);
    let mut runs = Vec::new();
    for json in [false, true] {
        for args in [
            vec!["--bogus"],
            vec!["nope"],
            vec!["status"],
            vec!["pair"],
            vec!["unpair", "p-1"],
            vec!["trust", "accept", kid],
            vec!["trust", "accept", STRANGER, "--force"],
            vec!["key", "reset"],
            vec!["key", "reset", &confirm],
            vec!["start"],
        ] {
            let mut all = args;
            if json {
                all.push("--json");
            }
            runs.push(rig.run(&all, &[]));
        }
        let mut verify = vec!["audit", "verify"];
        if json {
            verify.push("--json");
        }
        runs.push(fork.run(&verify, &[]));
    }
    drop(held);
    runs
}

fn hints(out: &Out) -> Vec<String> {
    let mut found: Vec<String> = ["help:", "Try:", "Override:"]
        .iter()
        .flat_map(|prefix| out.lines(prefix))
        .map(str::to_owned)
        .collect();
    let doc = serde_json::from_str::<Value>(out.stdout.trim()).ok();
    if let Some(hint) = doc
        .as_ref()
        .and_then(|doc| doc.pointer("/error/hint"))
        .and_then(Value::as_str)
    {
        found.push(hint.to_owned());
    }
    found
}

#[test]
fn every_hint_names_the_gate_in_the_full_invocation_form() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let fork = Rig::new();
    let fork_seed = fork.seed_keys();
    let mut chain = sample_chain(&fork_seed.kid, 4);
    assert!(chain.edit_line(2, |line| {
        line.insert("origin".to_owned(), json!("http://other.localhost:7741"));
    }));
    fork.install_chain(&chain, false);

    let prefix = invocation::prefix();
    let mut named = 0;
    for out in failing_runs(&rig, &seed, &fork) {
        assert!(
            (1..=3).contains(&out.code),
            "never 64 to 82, never 0: {out:?}"
        );
        for hint in hints(&out) {
            named += 1;
            assert!(
                !hint.replace(&prefix, "").contains("hex gate"),
                "a hint names the gate without the full invocation: {hint:?}"
            );
        }
    }
    assert!(named >= 10, "the runs carry hints: {named}");
}

#[cfg(debug_assertions)]
#[test]
fn the_override_variable_changes_the_printed_invocation_in_a_debug_build() {
    let rig = Rig::new();
    let seed = rig.seed_keys();
    let custom = "./target/debug/hex gate";
    let out = rig.run(
        &["trust", "accept", &seed.kid],
        &[("HEX_GATE_INVOCATION", custom)],
    );
    out.failed_text(1);
    assert!(
        out.lines("Try: ")
            .iter()
            .all(|line| line.starts_with(&format!("Try: {custom} "))),
        "{out:?}"
    );
    assert_eq!(
        out.lines("Override: "),
        [format!(
            "Override: {custom} trust accept {} --force",
            seed.kid
        )]
    );
    assert!(!out.stderr.contains("ocx package exec"), "{out:?}");
}

// ---------------------------------------------------------------------
// The ux-cli matrix and the machine-output check
// ---------------------------------------------------------------------

#[cfg(unix)]
mod checks {
    use std::path::PathBuf;

    use super::support::{Out, private_file};
    use super::{Rig, STRANGER, ok};

    fn skills() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.claude/skills")
    }

    fn python(script: &str, args: &[String], rig: &Rig) -> Out {
        let mut command = rig.command("python3");
        command.arg("-I").arg(skills().join(script)).args(args);
        let output = ok(command.output(), "python3 runs");
        Out {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    #[test]
    fn the_ux_cli_matrix_passes_with_usage_code_2() {
        let rig = Rig::new();
        let flags = rig.env.root().join("matrix-flags.tsv");
        private_file(&flags, b"--json\n");
        let inventory = rig.env.root().join("matrix-inventory.tsv");
        let rows = format!("trust accept\tT1\ttrust accept {STRANGER}\nkey reset\tT3\n");
        private_file(&inventory, rows.as_bytes());
        let bin = match rig.env.runtime_dir() {
            Some(runtime) => format!(
                "env XDG_RUNTIME_DIR={} {} gate",
                runtime.display(),
                Rig::exe()
            ),
            None => format!("{} gate", Rig::exe()),
        };
        let args: Vec<String> = [
            "--bin",
            bin.as_str(),
            "--usage-code",
            "2",
            "--only",
            "help,groups,shape,version,typo,global,act",
            "--must-only",
            "--flag-values",
            &flags.display().to_string(),
            "--inventory",
            &inventory.display().to_string(),
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
        let out = python("ux-cli/checks/cli_matrix.py", &args, &rig);
        assert_eq!(out.code, 0, "{out:?}");
    }

    /// The finding the record's own spelling of an error's class causes: the
    /// checker reads `code` or `kind`, the record names `class`.
    const CLASS_SPELLING: &str = "error class (`code` or `kind`) is not a lower-case slug";

    fn check_json(rig: &Rig, cases: &[(&str, &str)]) {
        let mut args = vec!["--format-flag=--json".to_owned()];
        for (flag, spec) in cases {
            args.push(format!("--{flag}={spec}"));
        }
        args.push("--".to_owned());
        args.push(Rig::exe().to_owned());
        args.push("gate".to_owned());
        let out = python(
            "ux-agent-interfaces/checks/json_output_check.py",
            &args,
            rig,
        );
        assert!(
            out.code == 0 || out.code == 1,
            "the checker could not run: {out:?}"
        );
        let other: Vec<&str> = out
            .stdout
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.contains(CLASS_SPELLING))
            .collect();
        assert!(other.is_empty(), "{cases:?}: {other:#?}");
    }

    #[test]
    fn json_output_check_passes_for_every_command() {
        let rig = Rig::new();
        check_json(
            &rig,
            &[
                ("success", "version"),
                ("not-found", "status"),
                ("usage", "--bogus"),
            ],
        );
        check_json(&rig, &[("success", "stop"), ("not-found", "pair")]);
        check_json(&rig, &[("not-found", "unpair p-1"), ("usage", "unpair")]);

        let seeded = Rig::new();
        let seed = seeded.seed_keys();
        let chain = super::sample_chain(&seed.kid, 4);
        seeded.install_chain(&chain, true);
        let accept = format!("trust accept {} --force --dry-run", seed.kid);
        let refused = format!("trust accept {}", seed.kid);
        let reset = format!("key reset --confirm={} --dry-run", seed.kid);
        check_json(
            &seeded,
            &[
                ("success", "audit verify"),
                ("not-found", &refused),
                ("usage", "audit verify --witness nope"),
            ],
        );
        check_json(
            &seeded,
            &[
                ("success", &accept),
                ("not-found", "key reset"),
                ("usage", "key reset --bogus"),
            ],
        );
        check_json(
            &seeded,
            &[
                ("success", &reset),
                (
                    "not-found",
                    "trust accept 00000000000000000000000000000000 --force",
                ),
            ],
        );

        let forked = Rig::new();
        let fork_seed = forked.seed_keys();
        let mut broken = super::sample_chain(&fork_seed.kid, 4);
        assert!(broken.edit_line(2, |line| {
            line.insert(
                "origin".to_owned(),
                serde_json::json!("http://other.localhost:7741"),
            );
        }));
        forked.install_chain(&broken, false);
        check_json(&forked, &[("not-found", "audit verify")]);

        let squatted = Rig::new();
        let _held = super::squat(squatted.port);
        check_json(&squatted, &[("not-found", "start")]);
    }
}

// ---------------------------------------------------------------------
// The committed schemas
// ---------------------------------------------------------------------

#[test]
fn every_schema_is_committed_versioned_and_rendered_as_the_workspace_renders_them() {
    for file in SCHEMA_FILES {
        let path = schemas_dir().join(file);
        let text = ok(fs::read_to_string(&path), &format!("the schema {file}"));
        let parsed: Value = ok(serde_json::from_str(&text), "the schema parses");
        assert_eq!(
            parsed.get(hex::console::schemas::VERSION_KEY),
            Some(&json!(1)),
            "{file} carries no schema version"
        );
        assert_eq!(
            hex::console::schemas::render(&parsed),
            text,
            "{file} is not in the rendered form"
        );
        if file != "error.json" {
            assert_eq!(
                parsed["properties"]["schema_version"]["const"],
                json!(1),
                "{file}"
            );
            assert_eq!(parsed["properties"]["ok"]["const"], json!(true), "{file}");
            assert_eq!(parsed["additionalProperties"], json!(false), "{file}");
        }
    }
    let mut on_disk: Vec<String> = ok(fs::read_dir(schemas_dir()), "the schemas directory")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    on_disk.sort();
    assert_eq!(
        on_disk, SCHEMA_FILES,
        "no schema without a command and no command without one"
    );
}

#[test]
fn the_error_schema_describes_the_error_object_of_the_record() {
    let error = schema("error.json");
    let doc = json!({
        "schema_version": 1,
        "ok": false,
        "command": "status",
        "error": {
            "class": "unavailable",
            "retryable": true,
            "retry_after_seconds": 2,
            "message": "no daemon answered",
            "hint": "start it",
            "exit": 3,
            "partial": {"running": false},
        },
    });
    assert_eq!(violations(&error, &doc), Vec::<String>::new());
    for (name, change) in [
        ("class", "/error/class"),
        ("retryable", "/error/retryable"),
        ("message", "/error/message"),
        ("exit", "/error/exit"),
    ] {
        let mut broken = doc.clone();
        let (parent, key) = change.rsplit_once('/').expect("a pointer");
        broken
            .pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .expect("an object")
            .remove(key);
        assert!(
            !violations(&error, &broken).is_empty(),
            "{name} is required"
        );
    }
    let mut extra = doc;
    extra["error"]["trace"] = json!("x");
    assert!(
        !violations(&error, &extra).is_empty(),
        "no field beyond the record's"
    );
}

#[test]
fn the_test_validator_rejects_what_a_schema_forbids() {
    let schema = json!({
        "type": "object",
        "required": ["a"],
        "properties": {"a": {"type": "integer"}, "b": {"enum": ["x", "y"]}},
        "additionalProperties": false,
    });
    assert_eq!(
        violations(&schema, &json!({"a": 1, "b": "x"})),
        Vec::<String>::new()
    );
    for bad in [
        json!({}),
        json!({"a": "1"}),
        json!({"a": 1, "b": "z"}),
        json!({"a": 1, "c": 2}),
        json!([]),
    ] {
        assert!(!violations(&schema, &bad).is_empty(), "{bad}");
    }
    let unknown = json!({"type": "object", "patternProperties": {}});
    assert!(
        !violations(&unknown, &json!({})).is_empty(),
        "an unread keyword is a finding"
    );
}
