//! `hex doctor`'s gate rows: one `gate` row (state, origin, paired, `kid`, pin
//! match, last head) and the browser-extension warning, shown only where the
//! console bundle is installed and the gate has a state directory. Each test
//! runs the built `hex doctor --json` against a fixture project and a fake
//! gate state laid out as the daemon leaves it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use hex_testkit::gate::{Forger, GateEnv};
use serde_json::{Value, json};

const HEAD: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
const ORIGIN: &str = "http://hex-gate.localhost:7741";

struct Fix {
    env: GateEnv,
    proj: PathBuf,
}

impl Fix {
    /// A project with the console bundle's MCP server declared, and an empty gate environment.
    fn new() -> Self {
        let env = GateEnv::new().unwrap_or_else(|error| panic!("gate env: {error}"));
        let proj = env.root().join("proj");
        put(&proj.join(".agents/memory/hex.md"), "# hex\n");
        let git = Command::new("git")
            .arg("-C")
            .arg(&proj)
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap_or_else(|error| panic!("git runs: {error}"));
        assert!(git.success(), "git init");
        let fix = Self { env, proj };
        fix.bundle(true);
        fix
    }

    /// Declares or removes the console bundle's `hex-mcp` server in the project's `.mcp.json`.
    fn bundle(&self, installed: bool) {
        let file = self.proj.join(".mcp.json");
        if installed {
            put(
                &file,
                &json!({"mcpServers": {"hex-mcp": {"command": "ocx", "args": []}}}).to_string(),
            );
        } else {
            let _ = fs::remove_file(file);
        }
    }

    /// The daemon's run file; `pid` is a process that lives unless a test says otherwise.
    fn gate_json(&self, pid: u32, state: &str, paired: bool, kid: &Value) {
        let body = json!({
            "schema_version": 1, "pid": pid, "version": "0.3.0", "protocol": [1, 1],
            "api_gate": [1, 1], "origin": ORIGIN, "control_port": 43211, "state": state,
            "paired": paired, "key": "ok", "kid": kid, "started": "2026-12-06T10:00:00Z"
        });
        put(&self.env.run_dir().join("gate.json"), &body.to_string());
    }

    fn head(&self) {
        put(
            &self.env.audit_head_path(),
            &json!({"seq": 7, "head": HEAD}).to_string(),
        );
    }

    /// A paired, running daemon with a matching pin and an audit head.
    fn paired(&self, key: &Forger) {
        key.install(&self.env)
            .unwrap_or_else(|error| panic!("install: {error}"));
        self.gate_json(std::process::id(), "running", true, &json!(key.kid()));
        self.head();
    }

    fn doctor(&self, flags: &[&str]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        self.env.apply(&mut command);
        let output = command
            .arg("--root")
            .arg(&self.proj)
            .arg("doctor")
            .args(flags)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap_or_else(|error| panic!("the hex binary runs: {error}"));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// The `checks` of `hex doctor --json`.
    fn checks(&self) -> Vec<Value> {
        let text = self.doctor(&["--json"]);
        let value: Value = serde_json::from_str(text.trim())
            .unwrap_or_else(|error| panic!("doctor --json: {error}: {text:?}"));
        value
            .get("checks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    /// The one row with `id`, `None` when absent.
    fn row(&self, id: &str) -> Option<(String, String)> {
        let rows: Vec<(String, String)> = self
            .checks()
            .iter()
            .filter(|check| check.get("id").and_then(Value::as_str) == Some(id))
            .map(|check| {
                let field = |key: &str| {
                    check
                        .get(key)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                (field("status"), field("detail"))
            })
            .collect();
        assert!(rows.len() <= 1, "at most one {id} row: {rows:?}");
        rows.into_iter().next()
    }

    /// The Claude extension's native-messaging manifest in a Chromium-family profile.
    fn extension(&self, profile: &str) -> PathBuf {
        let dir = self
            .env
            .config_home()
            .join(profile)
            .join("NativeMessagingHosts");
        let file = dir.join("com.anthropic.claude_code_browser_extension.json");
        put(
            &file,
            r#"{"name":"com.anthropic.claude_code_browser_extension"}"#,
        );
        file
    }
}

/// Writes `text` to `path`, creating its parent directories.
fn put(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| panic!("mkdir: {error}"));
    }
    fs::write(path, text).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn dead_pid() -> u32 {
    let mut child = Command::new("true")
        .spawn()
        .unwrap_or_else(|error| panic!("true runs: {error}"));
    let pid = child.id();
    child
        .wait()
        .unwrap_or_else(|error| panic!("true ends: {error}"));
    pid
}

fn has_row(rows: &[Value], id: &str) -> bool {
    rows.iter()
        .any(|check| check.get("id").and_then(Value::as_str) == Some(id))
}

#[test]
fn a_running_paired_gate_is_one_row_with_its_fields() {
    let fix = Fix::new();
    let key = Forger::new("doctor-key");
    fix.paired(&key);
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "ok", "{detail}");
    for part in [
        "running",
        ORIGIN,
        "paired yes",
        key.kid(),
        "pin match",
        "last head 7 abcdef012345",
    ] {
        assert!(detail.contains(part), "{part} in {detail}");
    }
    let text = fix.doctor(&[]);
    assert!(
        text.lines()
            .any(|line| line.starts_with("doctor: ok gate: ")),
        "{text}"
    );
}

#[test]
fn a_pin_for_another_key_is_a_warning_naming_both() {
    let fix = Fix::new();
    let key = Forger::new("doctor-key");
    let other = Forger::new("doctor-other");
    fix.paired(&key);
    fs::write(fix.env.pin_path(), other.pin_file(1, "human").to_string()).expect("write");
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "warn", "{detail}");
    assert!(detail.contains("pin mismatch"), "{detail}");
    assert!(
        detail.contains(key.kid()) && detail.contains(other.kid()),
        "{detail}"
    );
}

#[test]
fn a_missing_pin_beside_a_trust_file_is_a_warning() {
    let fix = Fix::new();
    let key = Forger::new("doctor-key");
    fix.paired(&key);
    fs::remove_file(fix.env.pin_path()).expect("remove");
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "warn", "{detail}");
    assert!(detail.contains("no pin"), "{detail}");
}

#[test]
fn a_running_gate_without_a_pairing_is_a_warning() {
    let fix = Fix::new();
    let key = Forger::new("doctor-key");
    fix.paired(&key);
    fix.gate_json(std::process::id(), "running", false, &json!(key.kid()));
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "warn", "{detail}");
    assert!(detail.contains("paired no"), "{detail}");
}

#[test]
fn a_gate_that_is_not_running_is_not_a_problem() {
    let fix = Fix::new();
    let key = Forger::new("doctor-key");
    fix.paired(&key);
    // A run file whose process is gone is a daemon that stopped without cleaning up.
    fix.gate_json(dead_pid(), "running", true, &json!(key.kid()));
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "ok", "{detail}");
    assert!(detail.contains("not running"), "{detail}");
    assert!(detail.contains("paired unknown"), "{detail}");
    assert!(detail.contains("pin match"), "{detail}");
    fs::remove_file(fix.env.run_dir().join("gate.json")).expect("remove");
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "ok", "{detail}");
    assert!(detail.contains("not running"), "{detail}");
}

#[test]
fn a_state_directory_with_nothing_in_it_is_a_quiet_row() {
    let fix = Fix::new();
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "ok", "{detail}");
    for part in ["not running", "no pin", "last head none"] {
        assert!(detail.contains(part), "{part} in {detail}");
    }
}

#[test]
fn a_chromium_profile_with_the_claude_extension_host_is_a_warning() {
    let fix = Fix::new();
    fix.paired(&Forger::new("doctor-key"));
    assert!(
        fix.row("gate_extension").is_none(),
        "no profile, no warning"
    );
    let first = fix.extension("google-chrome");
    let (status, detail) = fix.row("gate_extension").expect("the extension warning");
    assert_eq!(status, "warn");
    assert!(
        detail.contains(&first.to_string_lossy().into_owned()),
        "{detail}"
    );
    // Another family member, nested one level: still one row, naming both.
    let second = fix.extension("BraveSoftware/Brave-Browser");
    let (_, detail) = fix.row("gate_extension").expect("the extension warning");
    assert!(
        detail.contains(&second.to_string_lossy().into_owned()),
        "{detail}"
    );
    assert!(
        detail.contains(&first.to_string_lossy().into_owned()),
        "{detail}"
    );
}

#[test]
fn another_native_messaging_host_is_not_the_claude_extension() {
    let fix = Fix::new();
    fix.paired(&Forger::new("doctor-key"));
    let dir = fix.env.config_home().join("chromium/NativeMessagingHosts");
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("org.keepassxc.keepassxc_browser.json"), "{}").expect("write");
    fs::write(dir.join("com.anthropic.claude_notes.txt"), "x").expect("write");
    assert!(fix.row("gate_extension").is_none());
}

/// Without the console bundle, or without the gate's state directory, the
/// output is what it was before the gate existed.
#[test]
fn no_console_bundle_or_no_state_directory_means_no_row() {
    let fix = Fix::new();
    fix.paired(&Forger::new("doctor-key"));
    fix.extension("google-chrome");
    let with_gate = fix.checks();
    assert!(has_row(&with_gate, "gate"));

    fix.bundle(false);
    let without_bundle = fix.checks();
    assert!(
        !has_row(&without_bundle, "gate"),
        "no bundle: {without_bundle:?}"
    );
    assert!(!has_row(&without_bundle, "gate_extension"));

    fix.bundle(true);
    fs::remove_dir_all(fix.env.state_dir()).expect("remove");
    let without_state = fix.checks();
    assert!(
        !has_row(&without_state, "gate"),
        "no state dir: {without_state:?}"
    );
    assert!(!has_row(&without_state, "gate_extension"));
    assert_eq!(
        ids(&without_bundle),
        ids(&without_state),
        "the other rows are the same either way"
    );
}

fn ids(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter_map(|check| check.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_console_bundle_is_found_in_a_settings_file_too() {
    let fix = Fix::new();
    fix.paired(&Forger::new("doctor-key"));
    fix.bundle(false);
    assert!(fix.row("gate").is_none());
    let settings = fix.proj.join(".claude");
    fs::create_dir_all(&settings).expect("mkdir");
    fs::write(
        settings.join("settings.local.json"),
        json!({"hooks": {"PreToolUse": [{"hooks": [{"type": "mcp_tool", "server": "hex-mcp", "tool": "hex_hook_ingest"}]}]}})
            .to_string(),
    )
    .expect("write");
    assert!(fix.row("gate").is_some());
}

#[test]
fn an_unreadable_run_file_or_trust_file_never_breaks_doctor() {
    let fix = Fix::new();
    let key = Forger::new("doctor-key");
    fix.paired(&key);
    fs::write(fix.env.run_dir().join("gate.json"), "not json").expect("write");
    fs::write(fix.env.trust_path(), "{\"schema_version\": 1}").expect("write");
    fs::write(fix.env.audit_head_path(), "[]").expect("write");
    let (status, detail) = fix.row("gate").expect("a gate row");
    assert_eq!(status, "warn", "{detail}");
    assert!(
        detail.contains("trust file invalid") || detail.contains("trust file missing"),
        "{detail}"
    );
    assert!(detail.contains("last head none"), "{detail}");
}
