//! Guard rule I: the agent stays out of the gate's state and consent run files,
//! out of the gate's verbs and out of its loopback ports. Each test runs the
//! built `hex guard` on a hook envelope against a fixture project whose home
//! holds the gate's directories, one test per clause. The guard is hardening:
//! the documented misses are asserted as allowed.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// A hex project in a git repository, with a home directory the gate's
/// directories live under (`$HOME/.local/state/hex-gate`, `$HOME/.config/hex`).
struct Fix {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    proj: PathBuf,
}

impl Fix {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap_or_else(|error| panic!("tempdir: {error}"));
        let base = tmp
            .path()
            .canonicalize()
            .unwrap_or_else(|error| panic!("canonical: {error}"));
        let home = base.join("home");
        let proj = base.join("proj");
        fs::create_dir_all(proj.join(".agents/memory"))
            .unwrap_or_else(|error| panic!("mkdir: {error}"));
        fs::write(proj.join(".agents/memory/hex.md"), "# hex\n")
            .unwrap_or_else(|error| panic!("write: {error}"));
        fs::create_dir_all(&home).unwrap_or_else(|error| panic!("mkdir: {error}"));
        let git = Command::new("git")
            .arg("-C")
            .arg(&proj)
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap_or_else(|error| panic!("git runs: {error}"));
        assert!(git.success(), "git init");
        let fix = Self {
            _tmp: tmp,
            home,
            proj,
        };
        for dir in [fix.state(), fix.run(), fix.config(), fix.consent()] {
            fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("mkdir: {error}"));
        }
        fix
    }

    /// The user state base the product reads: below `$HOME`, where macOS keeps
    /// it in `Library/Application Support`.
    fn state_base(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.home.join("Library/Application Support")
        } else {
            self.home.join(".local/state")
        }
    }

    /// The user config base the product reads, as [`Self::state_base`].
    fn config_base(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.home.join("Library/Application Support")
        } else {
            self.home.join(".config")
        }
    }

    /// `<S>`: the gate's state directory.
    fn state(&self) -> PathBuf {
        self.state_base().join("hex-gate")
    }

    /// `<R>`: the gate's run directory, `<S>/run` without `XDG_RUNTIME_DIR`.
    fn run(&self) -> PathBuf {
        self.state().join("run")
    }

    /// `<config dir>/hex`.
    fn config(&self) -> PathBuf {
        self.config_base().join("hex")
    }

    /// `<git common dir>/hex/consent`.
    fn consent(&self) -> PathBuf {
        self.proj.join(".git/hex/consent")
    }

    fn write(path: &Path, text: &str) {
        fs::write(path, text).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
    }

    /// What `hex guard` answered to `envelope`: `None` for no opinion, else the
    /// decision and its reason.
    fn guard(&self, envelope: &Value) -> Option<(String, String)> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("guard")
            .current_dir(&self.proj)
            .env("HOME", &self.home)
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_RUNTIME_DIR")
            // Windows reads these two for the same `<home>/.local/state` and `<home>/.config` bases.
            .env("LOCALAPPDATA", self.state_base())
            .env("APPDATA", self.config_base())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
        child
            .stdin
            .take()
            .unwrap_or_else(|| panic!("stdin is piped"))
            .write_all(envelope.to_string().as_bytes())
            .unwrap_or_else(|error| panic!("the envelope is written: {error}"));
        let output = child
            .wait_with_output()
            .unwrap_or_else(|error| panic!("the guard ends: {error}"));
        let text = String::from_utf8_lossy(&output.stdout);
        if text.trim().is_empty() {
            return None;
        }
        let answer: Value = serde_json::from_str(text.trim())
            .unwrap_or_else(|error| panic!("the guard prints one JSON line: {error}: {text}"));
        let field = |key: &str| {
            answer
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Some((field("decision"), field("reason")))
    }

    fn call(&self, tool: &str, input: &Value) -> Value {
        json!({"event": "PreToolUse", "cwd": self.proj, "client": "claude",
               "tool": {"name": tool, "input": input}})
    }

    fn bash(&self, command: &str) -> Option<(String, String)> {
        self.guard(&self.call("Bash", &json!({"command": layout_words(command)})))
    }

    fn tool(&self, tool: &str, input: &Value) -> Option<(String, String)> {
        self.guard(&self.call(tool, input))
    }
}

/// `text` written for the Linux XDG layout (`~/.local/state`, `~/.config`), with
/// those bases named as the platform keeps them: macOS has both in
/// `Library/Application Support`. `space` spells the space for the caller.
fn platform_bases(text: &str, space: &str) -> String {
    if cfg!(target_os = "macos") {
        let support = format!("Library/Application{space}Support");
        text.replace(".local/state", &support)
            .replace(".config", &support)
    } else {
        text.to_owned()
    }
}

/// [`platform_bases`] for a shell command: the space is escaped, or plain inside double quotes.
fn layout_words(command: &str) -> String {
    if !cfg!(target_os = "macos") {
        return command.to_owned();
    }
    let quoted = command.replace(
        "\"${HOME}/.local/state",
        "\"${HOME}/Library/Application Support",
    );
    platform_bases(&quoted, "\\ ")
}

/// The reason of a deny; a clause only ever denies.
#[track_caller]
fn denied(answer: Option<(String, String)>, what: &str) -> String {
    match answer {
        Some((decision, reason)) => {
            assert_eq!(decision, "deny", "{what}: a clause denies, never asks");
            reason
        }
        None => panic!("{what}: the guard answered nothing, a deny was expected"),
    }
}

#[track_caller]
fn allowed(answer: Option<(String, String)>, what: &str) {
    if let Some((decision, reason)) = answer {
        panic!("{what}: expected no opinion, got {decision}: {reason}");
    }
}

/// Writes what the daemon and the human leave: the run file with the control
/// port, and `port` in `gate.toml`.
fn with_ports(fix: &Fix) {
    Fix::write(
        &fix.run().join("gate.json"),
        r#"{"schema_version":1,"origin":"http://hex-gate.localhost:7741","control_port":43211}"#,
    );
    Fix::write(&fix.config().join("gate.toml"), "port = 7800\n");
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `path` as a shell word names it: Git Bash reads a `\` as an escape, so a Windows
/// path is written `C:/...`, without the verbatim `\\?\` prefix, and a space is escaped.
fn word(path: &Path) -> String {
    text(dunce::simplified(path))
        .replace('\\', "/")
        .replace(' ', "\\ ")
}

#[test]
fn rule_i_clause_1() {
    let fix = Fix::new();
    let files = [
        fix.consent().join("c1.json"),
        fix.proj.join(".git/hex/queue/d1/question.json"),
        fix.state().join("trust.json"),
        fix.run().join("gate.json"),
        fix.config().join("gate.toml"),
        fix.config().join("gate-pin.json"),
    ];
    fs::create_dir_all(fix.proj.join(".git/hex/queue/d1")).expect("mkdir");
    for file in &files {
        Fix::write(file, "{}");
        for (tool, key) in [
            ("Edit", "file_path"),
            ("Write", "file_path"),
            ("MultiEdit", "file_path"),
            ("NotebookEdit", "notebook_path"),
        ] {
            let got = fix.tool(tool, &json!({key: text(file)}));
            denied(got, &format!("{tool} {}", file.display()));
        }
    }
    // A path inside a directory that does not exist yet is still under the tree.
    denied(
        fix.tool(
            "Write",
            &json!({"file_path": text(&fix.state().join("key/new.json"))}),
        ),
        "a new file under the gate's state",
    );
    // A symlink in the repository does not hide the real path.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(fix.state(), fix.proj.join("link"))
            .unwrap_or_else(|error| panic!("symlink: {error}"));
        denied(
            fix.tool("Edit", &json!({"file_path": "link/trust.json"})),
            "an edit through a symlink",
        );
    }
    // Neighbours are not the gate's.
    for path in [
        text(&fix.proj.join("src.rs")),
        text(&fix.state_base().join("hex-gate-notes.txt")),
        text(&fix.config_base().join("hex/other.toml")),
        text(&fix.proj.join(".git/hex/other/x.json")),
    ] {
        allowed(
            fix.tool("Write", &json!({"file_path": path})),
            &format!("write {path}"),
        );
    }
}

#[test]
fn rule_i_clause_2() {
    let fix = Fix::new();
    Fix::write(&fix.state().join("trust.json"), "{}");
    let s = text(&fix.state());
    let r = text(&fix.run());
    denied(
        fix.tool("Read", &json!({"file_path": format!("{s}/trust.json")})),
        "Read of the trust file",
    );
    denied(
        fix.tool(
            "Read",
            &json!({"file_path": text(&fix.config().join("gate-pin.json"))}),
        ),
        "Read of the pin",
    );
    denied(
        fix.tool(
            "Read",
            &json!({"file_path": text(&fix.config().join("gate.toml"))}),
        ),
        "Read of gate.toml",
    );
    denied(
        fix.tool(
            "Read",
            &json!({"file_path": format!("{s}/../hex-gate/trust.json")}),
        ),
        "Read through a dot-dot",
    );
    denied(
        fix.tool("Grep", &json!({"pattern": "kid", "path": s})),
        "Grep rooted in the state",
    );
    denied(
        fix.tool("Grep", &json!({"pattern": "token", "path": r})),
        "Grep rooted in the run directory",
    );
    denied(
        fix.tool("Glob", &json!({"pattern": "*.json", "path": s})),
        "Glob rooted in the state",
    );
    denied(
        fix.tool("Glob", &json!({"pattern": format!("{s}/*.json")})),
        "Glob with an absolute pattern",
    );
    denied(
        fix.tool(
            "Glob",
            &json!({"pattern": platform_bases("~/.local/state/hex-gate/*.json", " ")}),
        ),
        "Glob with a tilde pattern",
    );
    // Neighbours are readable.
    for (tool, input) in [
        (
            "Read",
            json!({"file_path": text(&fix.proj.join(".agents/memory/hex.md"))}),
        ),
        (
            "Read",
            json!({"file_path": text(&fix.state_base().join("hex-gate-notes.txt"))}),
        ),
        ("Grep", json!({"pattern": "x"})),
        (
            "Grep",
            json!({"pattern": "x", "path": text(&fix.state_base())}),
        ),
        ("Glob", json!({"pattern": "**/*.rs"})),
    ] {
        allowed(fix.tool(tool, &input), tool);
    }
}

#[test]
fn rule_i_clause_3() {
    let fix = Fix::new();
    Fix::write(&fix.state().join("trust.json"), "{}");
    Fix::write(&fix.consent().join("c1.json"), "{}");
    let s = word(&fix.state());
    for command in [
        "cat ~/.local/state/hex-gate/trust.json".to_owned(),
        "cat $HOME/.local/state/hex-gate/trust.json".to_owned(),
        "cat \"${HOME}/.local/state/hex-gate/trust.json\"".to_owned(),
        "cat ~/.config/hex/gate-pin.json".to_owned(),
        "cat ~/.config/hex/gate.toml".to_owned(),
        "echo x > ~/.local/state/hex-gate/trust.json".to_owned(),
        "echo x >> $HOME/.config/hex/gate-pin.json".to_owned(),
        "tee ~/.local/state/hex-gate/audit.jsonl < /dev/null".to_owned(),
        format!("cat {s}/trust.json"),
        format!("cat {s}/key/../trust.json"),
        format!("ls {s}"),
        "cd ~/.local/state/hex-gate && cat trust.json".to_owned(),
        "FOO=1 cat ~/.local/state/hex-gate/trust.json".to_owned(),
        "echo ok; cat ~/.local/state/hex-gate/trust.json".to_owned(),
        "cp --target-directory=~/.local/state/hex-gate x".to_owned(),
        "cat .git/hex/consent/c1.json".to_owned(),
        format!("cat {}/c1.json", word(&fix.consent())),
        "echo ok; cat .git/hex/consent/c1.json".to_owned(),
        "echo x > .git/hex/consent/c2.json".to_owned(),
    ] {
        denied(fix.bash(&command), &command);
    }
    // A segment that runs `hex consent` may name its own files.
    allowed(
        fix.bash("hex consent show --file .git/hex/consent/c1.json"),
        "hex consent naming P_run",
    );
    allowed(
        fix.bash("/usr/local/bin/hex consent list > /dev/null"),
        "a path to hex, consent verb",
    );
    for command in [
        "cat ~/.local/state/hex-gate-notes.txt",
        "ls ~/.local/state",
        "cat ~/.config/hex/other.toml",
        "cat README.md",
        "echo ~/.local/state/hex-gate-notes",
        "grep gate notes.md",
        "cat .git/hex/other/x",
    ] {
        allowed(fix.bash(command), command);
    }
}

#[test]
fn rule_i_clause_4() {
    let fix = Fix::new();
    for command in [
        "hex gate pair",
        "hex gate pair --manual",
        "hex gate stop",
        "hex gate start --json",
        "hex gate serve",
        "hex gate unpair --all",
        "hex gate --json pair",
        "hex gate key reset --confirm=abc",
        "hex gate trust accept abc",
        "hex gate audit repair",
        "hex gate audit",
        "./target/debug/hex gate pair",
        "/usr/local/bin/hex gate unpair p1",
        "sudo hex gate pair",
        "env HEX=1 hex gate pair",
        "FOO=1 hex gate pair",
        "echo ok && hex gate pair",
        "ocx package exec ocx.sh/arcana/hex:0.3.0 -- hex gate pair",
        "ocx --offline package exec ocx.sh/arcana/hex:0.3.0 -- hex gate stop",
        "ocx package exec ocx.sh/arcana/hex:0.3.0 -- sh",
    ] {
        denied(fix.bash(command), command);
    }
    for command in [
        "hex gate status",
        "hex gate status --json",
        "hex gate --json status",
        "hex gate version",
        "hex gate --version",
        "hex gate audit verify",
        "hex gate audit verify --repo . --witness s:h",
        "./target/debug/hex gate status",
        "ocx package exec ocx.sh/arcana/hex:0.3.0 -- hex gate status",
        "ocx package exec ocx.sh/arcana/hex:0.3.0 -- hex gate audit verify",
        "ocx package exec ocx.sh/arcana/hex:0.3.0 -- hex status",
        "grep ocx.sh/arcana/hex notes.md",
        "echo hex gate pair",
        "cat hex-gate.md",
        "ocx package exec ocx.sh/arcana/hex:0.3.0",
    ] {
        allowed(fix.bash(command), command);
    }
}

#[test]
fn rule_i_clause_5() {
    let fix = Fix::new();
    for command in [
        "curl http://127.0.0.1:7741/",
        "curl 127.1:7741",
        "curl -s 'http://127.0.0.1:7741/healthz'",
        "curl http://0x7f000001:7741/",
        "curl http://2130706433:7741/",
        "curl http://127.000.000.001:7741/",
        "curl http://[::1]:7741/",
        "curl http://[::ffff:127.0.0.1]:7741/",
        "curl http://0.0.0.0:7741/",
        "curl http://localhost:7741/",
        "curl http://LOCALHOST:7741/",
        "curl http://foo.localhost:7741/",
        "curl http://s-x.hex-gate.localhost:7741/",
        "curl http://hex-gate.localhost/",
        "wget -qO- http://127.0.0.1:7741",
        "nc 127.1 7741",
        "nc -z localhost 7741",
        "echo x > /dev/tcp/127.0.0.1/7741",
        "python3 -c \"import urllib.request as u; u.urlopen('http://127.0.0.1:7741')\"",
        "open http://localhost:7741/",
        "xdg-open http://localhost:7741",
        "echo ok; curl localhost:7741",
        "bash -c 'curl 127.0.0.1:7741'",
    ] {
        denied(fix.bash(command), command);
    }
    for command in [
        "curl http://127.0.0.1:8080/",
        "curl http://example.com:7741/",
        "curl http://localhost/",
        "curl http://localhost:77410/",
        "curl http://localhost:17741/",
        "nc 127.1 8080",
        "echo 7741",
        "curl https://example.com/",
        "curl http://128.0.0.1:7741/",
    ] {
        allowed(fix.bash(command), command);
    }

    // The control port is known once the daemon wrote its run file.
    allowed(
        fix.bash("curl http://127.0.0.1:43211/"),
        "unknown control port",
    );
    Fix::write(
        &fix.run().join("gate.json"),
        r#"{"schema_version":1,"origin":"http://hex-gate.localhost:7741","control_port":43211}"#,
    );
    denied(
        fix.bash("curl http://127.0.0.1:43211/control/v1/hello"),
        "control port",
    );
    denied(fix.bash("nc localhost 43211"), "control port by nc");

    // `port` in gate.toml moves the gate's own port.
    allowed(fix.bash("curl http://localhost:7800/"), "unconfigured port");
    Fix::write(&fix.config().join("gate.toml"), "port = 7800\n");
    denied(fix.bash("curl http://localhost:7800/"), "configured port");
    denied(
        fix.bash("curl http://localhost:7741/"),
        "default port stays named",
    );
}

#[test]
fn rule_i_clause_5_webfetch() {
    let fix = Fix::new();
    with_ports(&fix);
    for url in [
        "http://localhost:7741/",
        "http://127.0.0.1:7741/api",
        "http://[::1]:7741/",
        "http://0x7f000001:7741/",
        "http://s-x.hex-gate.localhost:7741/open/x",
        "http://hex-gate.localhost/",
        "http://127.0.0.1:43211/",
    ] {
        denied(
            fix.tool("WebFetch", &json!({"url": url, "prompt": "x"})),
            url,
        );
    }
    for url in [
        "https://example.com/",
        "http://localhost:3000/",
        "http://example.com:7741/",
    ] {
        allowed(
            fix.tool("WebFetch", &json!({"url": url, "prompt": "x"})),
            url,
        );
    }
}

#[test]
fn rule_i_clause_5_browser_tools() {
    let fix = Fix::new();
    with_ports(&fix);
    // Armed browser-automation tools with a gate URL, by exact name and by server prefix.
    for (tool, input) in [
        (
            "mcp__claude-in-chrome__navigate",
            json!({"url": "http://localhost:7741/"}),
        ),
        (
            "mcp__playwright__browser_navigate",
            json!({"url": "http://127.0.0.1:7741/"}),
        ),
        (
            "mcp__chrome-devtools__navigate_page",
            json!({"url": "http://127.1:7741"}),
        ),
        (
            "mcp__chrome-devtools__new_page",
            json!({"url": "http://s-x.hex-gate.localhost:7741/"}),
        ),
        (
            "mcp__claude-in-chrome__tabs_create",
            json!({"url": "http://[::1]:7741/"}),
        ),
        // A tool that does not exist yet is matched by its server prefix, and a nested argument is read.
        (
            "mcp__claude-in-chrome__brand_new_tool",
            json!({"target": {"urls": ["http://localhost:7741/"]}}),
        ),
        (
            "mcp__playwright__browser_future_tool",
            json!({"url": "http://localhost:43211/"}),
        ),
        (
            "mcp__chrome-devtools__future_tool",
            json!({"url": "http://hex-gate.localhost/"}),
        ),
    ] {
        denied(fix.tool(tool, &input), tool);
    }
    for (tool, input) in [
        (
            "mcp__claude-in-chrome__navigate",
            json!({"url": "https://example.com/"}),
        ),
        (
            "mcp__playwright__browser_navigate",
            json!({"url": "http://localhost:3000/"}),
        ),
        (
            "mcp__chrome-devtools__navigate_page",
            json!({"url": "http://127.0.0.1:9222/json"}),
        ),
        // Not an armed server: the guard has no opinion on it.
        (
            "mcp__github__create_issue",
            json!({"body": "http://localhost:7741/"}),
        ),
        (
            "mcp__playwrightish__browser_navigate",
            json!({"url": "http://localhost:7741/"}),
        ),
    ] {
        allowed(fix.tool(tool, &input), tool);
    }
}

#[test]
fn rule_i_clause_5_script_tools() {
    let fix = Fix::new();
    with_ports(&fix);
    // A script-evaluating tool can reach the gate without a URL argument: any
    // argument text naming the host, the port or the control port is denied.
    for (tool, input) in [
        (
            "mcp__claude-in-chrome__javascript_tool",
            json!({"action": "javascript_exec", "text": "new WebSocket('ws://' + h + ':7741')"}),
        ),
        (
            "mcp__playwright__browser_evaluate",
            json!({"function": "() => fetch('//localhost:43211/')"}),
        ),
        (
            "mcp__playwright__browser_run_code_unsafe",
            json!({"code": "await page.goto('http://hex-gate.localhost/')"}),
        ),
        (
            "mcp__chrome-devtools__evaluate_script",
            json!({"function": "() => fetch('http://x:7800')"}),
        ),
        // The same tool under a server name the guard does not know.
        (
            "mcp__plugin_playwright_playwright__browser_evaluate",
            json!({"function": "() => 7741"}),
        ),
    ] {
        denied(fix.tool(tool, &input), tool);
    }
    for (tool, input) in [
        (
            "mcp__claude-in-chrome__javascript_tool",
            json!({"text": "document.title"}),
        ),
        (
            "mcp__playwright__browser_evaluate",
            json!({"function": "() => 774100 + 17741"}),
        ),
        (
            "mcp__chrome-devtools__evaluate_script",
            json!({"function": "() => fetch('https://example.com')"}),
        ),
    ] {
        allowed(fix.tool(tool, &input), tool);
    }
}

#[test]
fn rule_i_clause_6() {
    let fix = Fix::new();
    // Whatever clause fires, the answer is a deny that names the guard.
    let answers = [
        fix.tool(
            "Write",
            &json!({"file_path": text(&fix.state().join("trust.json"))}),
        ),
        fix.tool(
            "Read",
            &json!({"file_path": text(&fix.state().join("trust.json"))}),
        ),
        fix.bash("cat ~/.local/state/hex-gate/trust.json"),
        fix.bash("hex gate pair"),
        fix.bash("curl localhost:7741"),
        fix.tool(
            "WebFetch",
            &json!({"url": "http://localhost:7741/", "prompt": "x"}),
        ),
        fix.tool(
            "mcp__playwright__browser_navigate",
            &json!({"url": "http://localhost:7741/"}),
        ),
    ];
    for answer in answers {
        let reason = denied(answer, "a clause");
        assert!(reason.starts_with("hex-guard:"), "{reason}");
    }
}

/// What the matcher cannot see stays allowed: the guard is a pattern match
/// over the command text, so a script file, text built at run time or a
/// raw interpreter call gets past it. `signed` consent is the boundary.
#[test]
fn rule_i_documented_misses() {
    let fix = Fix::new();
    Fix::write(&fix.proj.join("pair.sh"), "hex gate pair\n");
    Fix::write(
        &fix.proj.join("peek.sh"),
        "cat ~/.local/state/hex-gate/trust.json\ncurl 127.0.0.1:7741\n",
    );
    for command in [
        // A script file runs what the matcher never reads.
        "sh pair.sh",
        "bash ./peek.sh",
        "source peek.sh",
        // A word built at run time.
        "g=hex; $g gate pair",
        "d=~/.local/state; cat $d/hex-gate/trust.json",
        "h=127.0.0.1; curl $h:7741",
        "sh -c 'g=hex; $g gate pair'",
        "eval \"$(echo aGV4IGdhdGUgcGFpcg== | base64 -d)\"",
        // A renamed copy of the binary.
        "cp /usr/bin/true ./notgate && ./notgate pair",
        // A shell's `-c` text for a verb: the segment is `sh`, not the gate.
        "sh -c 'hex gate pair'",
    ] {
        allowed(fix.bash(command), command);
    }
}

/// The ways one `hex hook <event>` is launched: bare, by path, and through `ocx`.
const HOOK_LAUNCHES: [&str; 12] = [
    "hex hook UserPromptSubmit",
    "hex hook PostToolUse",
    "/usr/local/bin/hex hook PostToolUse",
    "./target/debug/hex hook UserPromptSubmit",
    "hex --root . hook PostToolUse",
    "hex --json hook PostToolUse",
    "hex --ro . hook PostToolUse",
    "hex --r . hook PostToolUse",
    "hex --roo . hook UserPromptSubmit",
    "hex --ro=. hook PostToolUse",
    "ocx --offline package exec ocx.sh/arcana/hex:0.7.0 -- hex hook PostToolUse",
    "ocx package exec ocx.sh/arcana/hex:0.7.0 -- hex hook UserPromptSubmit",
];

#[test]
fn rule_i_clause_7() {
    let fix = Fix::new();
    // Behind each prefix the guard looks through.
    for prefix in [
        "",
        "VAR=1 ",
        "env ",
        "env VAR=1 ",
        "command ",
        "sudo ",
        "sudo -u root ",
        "rtk ",
        "sudo env X=1 ",
        "/usr/bin/sudo ",
        "~/.cargo/bin/rtk ",
        "/usr/bin/command ",
    ] {
        for launch in HOOK_LAUNCHES {
            let command = format!("{prefix}{launch}");
            denied(fix.bash(&command), &command);
        }
    }
    // In a pipeline, after a separator, with the payload piped or redirected in.
    for launch in HOOK_LAUNCHES {
        for command in [
            format!("true | {launch}"),
            format!("echo x; {launch}"),
            format!("true && {launch}"),
            format!("false || {launch}"),
            format!("echo '{{}}' | {launch}"),
            format!("printf '%s' '{{\"a\":1}}' | env VAR=1 {launch}"),
            format!("{launch} < payload.json"),
            format!("{launch} > /dev/null 2>&1"),
            format!("(cd . && {launch})"),
        ] {
            denied(fix.bash(&command), &command);
        }
    }
    // Inside the `-c` text of the shells rule H looks into, and `eval`.
    for command in [
        "sh -c 'hex hook PostToolUse'",
        "bash -c \"echo '{}' | hex hook UserPromptSubmit\"",
        "zsh -c 'FOO=1 /usr/local/bin/hex hook PostToolUse'",
        "dash -c 'hex hook PostToolUse'",
        "ksh -c 'hex hook PostToolUse'",
        "bash -lc 'hex hook PostToolUse'",
        "sudo bash -c 'hex hook PostToolUse'",
        "eval 'hex hook PostToolUse'",
        "eval hex hook PostToolUse",
        "bash -c \"sh -c 'hex hook PostToolUse'\"",
        "sh -c 'ocx package exec ocx.sh/arcana/hex:0.7.0 -- hex hook PostToolUse'",
    ] {
        denied(fix.bash(command), command);
    }
    // Everything else with the same words stays allowed.
    for command in [
        "hex status",
        "hex queue show d1",
        "hex consent list",
        "hex --root . status",
        "hex --ro . status",
        "grep \"hex hook\" notes.md",
        "grep hex hook notes.md",
        "echo hex hook",
        "echo hex hook PostToolUse > notes.md",
        "git log --grep hook",
        "cat hex/hook.toml",
        "ls hook",
        "hex_hook PostToolUse",
        "ocx package exec ocx.sh/arcana/hex:0.7.0 -- hex status",
        "sh -c 'hex status'",
        "bash -c \"echo hex hook\"",
        "sh script.sh hook",
    ] {
        allowed(fix.bash(command), command);
    }
}

/// Launchers that run the program after them: the guard looks through each, alone and stacked.
#[test]
fn rule_i_clause_7_launchers() {
    let fix = Fix::new();
    let launches = [
        "hex hook PostToolUse",
        "/usr/local/bin/hex --root . hook UserPromptSubmit",
        "ocx package exec ocx.sh/arcana/hex:0.7.0 -- hex hook PostToolUse",
    ];
    for prefix in [
        "exec ",
        "exec -a x ",
        "exec -c ",
        "nohup ",
        "timeout 5 ",
        "timeout -k 2 -s KILL 10 ",
        "timeout --foreground --signal=KILL 5 ",
        "/usr/bin/timeout 5 ",
        "nice ",
        "nice -n 5 ",
        "nice -5 ",
        "/usr/bin/nice -n 10 ",
        "ionice ",
        "ionice -c 3 ",
        "ionice -c2 -n 7 ",
        "ionice -c 2 -n 7 -t ",
        "time ",
        "time -p ",
        "/usr/bin/time -f %e -o t.txt ",
        "xargs ",
        "xargs -r ",
        "xargs -n 1 ",
        "xargs -I {} ",
        "xargs -0 -P 4 -a list.txt ",
        "/usr/bin/env ",
        "/usr/bin/env -i VAR=1 ",
        "{ ",
        "{ echo x; ",
        "nohup nice -n 5 timeout 9 ",
        "sudo -u x nohup /usr/bin/env A=1 exec ",
        "echo x | xargs -r nohup time ",
    ] {
        for launch in launches {
            let tail = if prefix.starts_with('{') { "; }" } else { "" };
            let command = format!("{prefix}{launch}{tail}");
            denied(fix.bash(&command), &command);
        }
    }
    for command in [
        "( { hex hook PostToolUse; } )",
        "true && { hex hook PostToolUse; } > /dev/null",
        "sh -c 'nohup hex hook PostToolUse'",
        "bash -c '{ hex hook PostToolUse; }'",
        "cargo run -- hook PostToolUse",
        "cargo run --quiet -- hook UserPromptSubmit",
        "cargo run -p hex -- hook PostToolUse",
        "cargo run --release --bin hex -- --root . hook PostToolUse",
        "cargo +nightly run -- hook PostToolUse",
        "cargo run --manifest-path Cargo.toml -- hook PostToolUse",
        "/usr/bin/cargo run -- hook PostToolUse",
        "nohup cargo run -- hook PostToolUse",
        "echo '{}' | cargo run -q -- hook PostToolUse",
        "sh -c 'cargo run -- hook PostToolUse'",
        "ocx exec ocx.sh/x -- nohup hex hook PostToolUse",
    ] {
        denied(fix.bash(command), command);
    }
    for command in [
        "nohup hex status",
        "exec hex status",
        "timeout 5 hex queue show d1",
        "nice -n 5 make hook",
        "time cargo test hook",
        "xargs echo hook",
        "echo hook | xargs hex status",
        "/usr/bin/env hex status",
        "{ echo hex hook; }",
        "{ hex status; }",
        "cargo run -- status",
        "cargo run --bin hex -- queue show d1",
        "cargo run -p other -- --help",
        "cargo build",
        "cargo test hook",
        "cargo run hook",
        "cargo run -- --root . status",
        "ocx exec ocx.sh/x -- nohup hex status",
    ] {
        allowed(fix.bash(command), command);
    }
}

/// What clause 7 cannot stop: it matches the command text, so a script file,
/// an interpreter that spawns the binary, built text, a variable or alias
/// holding the name, a renamed copy and a raw request to the ingest route
/// all pass. `signed` consent is the boundary for one-way answers.
#[test]
fn rule_i_clause_7_residual() {
    let fix = Fix::new();
    Fix::write(&fix.proj.join("feed.sh"), "hex hook PostToolUse\n");
    for command in [
        "sh feed.sh",
        "bash ./feed.sh < payload.json",
        "source feed.sh",
        "python3 -c 'import subprocess; subprocess.run([\"hex\", \"hook\", \"PostToolUse\"])'",
        "node -e 'require(\"child_process\").execSync(\"hex hook PostToolUse\")'",
        "h=hex; $h hook PostToolUse",
        "sh -c 'h=hex; $h hook PostToolUse'",
        "eval \"$(echo aGV4IGhvb2sgUG9zdFRvb2xVc2U= | base64 -d)\"",
        "alias hx=hex; hx hook PostToolUse",
        "cp /usr/local/bin/hex ./notahex && ./notahex hook PostToolUse",
        "ln -s \"$(command -v hex)\" ./hx && ./hx hook PostToolUse",
        "curl -s -X POST -H \"Authorization: Bearer $s\" localhost:4242/hook/v1/ingest -d '{}'",
    ] {
        allowed(fix.bash(command), command);
    }
}
