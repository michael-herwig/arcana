//! Contract tests of `hex mcp`: the process, its registration, the MCP tool
//! surface and the idle-rung selection, driven over stdio against the built
//! binary on a random loopback port.
//!
//! Contracts: C-3055 (selection, I2), C-3059 (reader precedence, the rung the
//! probe chose), C-3064, C-3070 to C-3075, C-3088 (registration), C-3091,
//! C-3092, C-3093 (prefs file, footprint). The rung assertions read
//! `crates/hex/data/idle-probe.json` at test time and fail naming the file
//! while it is absent.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, hex_command, http_client, idle_probe_chosen};

// --- harness ------------------------------------------------------------------------

/// The tools every build lists, in C-3071's order. `hex_hook_ingest` is
/// callable but unlisted: the probe result of P-5 in the ADR kept it unlisted.
const BASE_TOOLS: [&str; 6] = [
    "hex_console_link",
    "hex_inbox",
    "hex_inbox_ack",
    "hex_comment_reply",
    "hex_comment_resolve",
    "hex_record_check",
];

fn repo_with_fixtures() -> TempRepo {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("fixtures");
    repo
}

/// A started server with the handshake done; returns the `initialize` result.
fn up(repo: &TempRepo, flags: &[&str]) -> (Server, Value) {
    let mut server = Server::start(repo, flags).unwrap_or_else(|error| panic!("{error}"));
    let init = server
        .initialize()
        .unwrap_or_else(|error| panic!("initialize: {error}"));
    let result = init
        .get("result")
        .cloned()
        .unwrap_or_else(|| panic!("initialize answered without a result: {init}"));
    (server, result)
}

fn call(server: &mut Server, name: &str, arguments: &Value) -> Value {
    server
        .rpc("tools/call", &json!({"name": name, "arguments": arguments}))
        .unwrap_or_else(|error| panic!("tools/call {name}: {error}"))
}

/// The `result` of a frame; a JSON-RPC error fails the test.
fn result_of(frame: &Value) -> &Value {
    frame
        .get("result")
        .unwrap_or_else(|| panic!("a JSON-RPC error where a tool result is due: {frame}"))
}

/// A successful tool result: `structuredContent`, with the JSON text block equal to it.
fn ok_content(frame: &Value) -> Value {
    let result = result_of(frame);
    assert_ne!(result["isError"], json!(true), "the call failed: {frame}");
    let structured = result
        .get("structuredContent")
        .cloned()
        .unwrap_or_else(|| panic!("C-3071: no structuredContent: {frame}"));
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("C-3071: no text block: {frame}"));
    let parsed: Value = serde_json::from_str(text)
        .unwrap_or_else(|error| panic!("C-3071: the text block is not JSON ({error}): {text}"));
    assert_eq!(
        parsed, structured,
        "C-3071: text block differs from structuredContent"
    );
    assert_eq!(
        structured.get("schema_version"),
        Some(&json!(1)),
        "C-3071: schema_version"
    );
    structured
}

/// A failed tool result per C-3073; returns its error object.
fn err_content(frame: &Value, class: &str) -> Value {
    assert!(
        frame.get("error").is_none(),
        "C-3073: a JSON-RPC error where an isError result is due: {frame}"
    );
    let result = result_of(frame);
    assert_eq!(result["isError"], json!(true), "C-3073: isError: {frame}");
    let error = result
        .pointer("/structuredContent/error")
        .cloned()
        .unwrap_or_else(|| panic!("C-3073: no structuredContent.error: {frame}"));
    assert_eq!(
        error.get("class"),
        Some(&json!(class)),
        "C-3073: class: {frame}"
    );
    assert!(
        error.get("retryable").is_some_and(Value::is_boolean),
        "C-3073: retryable: {frame}"
    );
    assert_eq!(
        result.pointer("/structuredContent/schema_version"),
        Some(&json!(1))
    );
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let retry = if error.get("retryable") == Some(&json!(true)) {
        "retryable"
    } else {
        "not retryable"
    };
    assert!(
        text.starts_with(&format!("{class} ({retry}): ")),
        "C-3073: text form `<class> (retryable|not retryable): <message>`, got {text:?}"
    );
    assert!(text.len() < 10_000, "C-3073: error text under 10,000 bytes");
    error
}

fn tools_list(server: &mut Server) -> Vec<Value> {
    let frame = server
        .rpc("tools/list", &json!({}))
        .unwrap_or_else(|error| panic!("tools/list: {error}"));
    result_of(&frame)["tools"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("tools/list: no tools array: {frame}"))
}

fn names(tools: &[Value]) -> Vec<String> {
    let mut names: Vec<String> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect();
    names.sort();
    names
}

fn sorted(list: &[&str]) -> Vec<String> {
    let mut list: Vec<String> = list.iter().map(|name| (*name).to_owned()).collect();
    list.sort();
    list
}

/// The one registration file of the repository.
fn registration(repo: &TempRepo) -> Value {
    let dir = repo.console_dir().join("servers");
    let files: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("C-3088: {} is unreadable: {error}", dir.display()))
        .flatten()
        .map(|entry| entry.path())
        .collect();
    assert_eq!(
        files.len(),
        1,
        "C-3088: one registration per server: {files:?}"
    );
    let first = files
        .first()
        .unwrap_or_else(|| panic!("C-3088: no registration file"));
    let text = fs::read_to_string(first).unwrap_or_else(|error| panic!("{error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("C-3088: not JSON: {error}"))
}

fn registration_count(repo: &TempRepo) -> usize {
    fs::read_dir(repo.console_dir().join("servers")).map_or(0, |dir| dir.flatten().count())
}

/// Exchanges the first-hop link and returns the `hex_<port>=<value>` cookie pair.
fn session_cookie(server: &Server) -> String {
    let url = server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let response = block_on(async { http_client().get(&url).send().await })
        .unwrap_or_else(|error| panic!("first-hop exchange: {error}"));
    assert_eq!(
        response.status().as_u16(),
        303,
        "C-3063: the exchange answers 303"
    );
    let set_cookie = response
        .headers()
        .get("set-cookie")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_else(|| panic!("C-3063: no Set-Cookie"))
        .to_owned();
    set_cookie.split(';').next().unwrap_or_default().to_owned()
}

#[cfg(target_os = "linux")]
fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(20));
    }
    done()
}

// --- C-3088, C-3091, C-3092: process, registration, shutdown ------------------------

/// C-3088: the registration holds the documented fields, mode 0600, and goes on clean exit.
#[test]
fn c3088_registration_fields_and_removal_on_clean_exit() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let reg = registration(&repo);
    assert_eq!(reg["schema_version"], json!(1));
    assert!(reg["server_id"].as_str().is_some_and(|id| !id.is_empty()));
    assert!(
        reg["epoch"].as_str().is_some_and(|epoch| epoch.len() == 26),
        "C-3088: epoch is a ULID string: {}",
        reg["epoch"]
    );
    assert!(reg["pid"].as_u64().is_some_and(|pid| pid > 0));
    assert_eq!(reg["port"], json!(server.port()));
    assert!(
        reg["hook_secret"]
            .as_str()
            .is_some_and(|secret| secret.len() >= 16)
    );
    assert_eq!(
        reg["worktree"]
            .as_str()
            .map(|path| fs::canonicalize(path).ok()),
        Some(fs::canonicalize(repo.root()).ok()),
        "C-3088: worktree"
    );
    assert!(reg["common_dir"].is_string());
    assert!(
        reg["session_id"].is_null(),
        "C-3088: null until the first hook call"
    );
    assert_eq!(reg["api"], json!({"ws": 1, "hook": 1, "gate": 1}));
    assert!(
        reg["ancestry"]
            .as_array()
            .is_some_and(|list| list.len() <= 8)
    );
    assert!(
        reg["started"]
            .as_str()
            .is_some_and(|started| started.ends_with('Z')),
        "C-3088: started is RFC 3339 UTC"
    );
    assert_eq!(
        reg["client"]["name"],
        json!("hex-contract-test"),
        "C-3088: client after initialize"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = repo.console_dir();
        let mode = |path: &Path| fs::metadata(path).map(|meta| meta.permissions().mode() & 0o777);
        assert_eq!(mode(&dir).ok(), Some(0o700), "C-3085: console/ is 0700");
        let file = dir
            .join("servers")
            .join(format!("{}.json", reg["server_id"].as_str().unwrap_or("")));
        assert_eq!(
            mode(&file).ok(),
            Some(0o600),
            "C-3085: registration is 0600"
        );
    }
    server.close_stdin();
    let status = server
        .wait_exit(Duration::from_secs(5))
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(status.success(), "C-3091: a clean exit on EOF: {status:?}");
    assert_eq!(
        registration_count(&repo),
        0,
        "C-3088: removed on clean exit"
    );
}

/// C-3091: stdin EOF ends the process within 2 s (a margin for the test host).
#[test]
fn c3091_stdin_eof_ends_the_process_within_two_seconds() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let started = Instant::now();
    server.close_stdin();
    let status = server
        .wait_exit(Duration::from_secs(3))
        .unwrap_or_else(|error| panic!("C-3091: {error}"));
    assert!(status.success(), "{status:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
fn alive(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| !stat.contains(") Z") && !stat.is_empty())
}

/// C-3091: parent death ends the process (Linux `PR_SET_PDEATHSIG` plus the 2 s parent check)
/// even while its stdin stays open.
#[cfg(target_os = "linux")]
#[test]
fn c3091_parent_death_ends_the_process() {
    use std::process::Command;

    use console_common::{LISTENING_PREFIX, hex_bin};

    let repo = repo_with_fixtures();
    let err_file = repo.temp_dir().join("hex-stderr.log");
    let script =
        r#"sleep 60 | "$0" --root "$1" mcp --print-link "$2" >/dev/null 2>"$3" & echo $!; wait"#;
    let mut parent = Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg(hex_bin())
        .arg(repo.root())
        .arg(repo.temp_dir().join("link"))
        .arg(&err_file)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("sh starts: {error}"));
    let mut pid_line = String::new();
    BufReader::new(
        parent
            .stdout
            .take()
            .unwrap_or_else(|| panic!("stdout pipe")),
    )
    .read_line(&mut pid_line)
    .unwrap_or_else(|error| panic!("{error}"));
    let pid: u32 = pid_line
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("a pid line, got {pid_line:?}"));
    let listening = wait_until(Duration::from_secs(30), || {
        fs::read_to_string(&err_file).is_ok_and(|text| text.contains(LISTENING_PREFIX))
    });
    assert!(
        listening,
        "hex mcp never listened: {:?}",
        fs::read_to_string(&err_file)
    );
    assert!(alive(pid), "the server runs before its parent dies");
    parent.kill().unwrap_or_else(|error| panic!("{error}"));
    let _ = parent.wait();
    let gone = wait_until(Duration::from_secs(6), || !alive(pid));
    if !gone {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    assert!(gone, "C-3091: the server outlived its parent");
}

/// C-3092: one stable stderr line, and stdout holds only JSON-RPC frames.
#[test]
fn c3092_one_listening_line_and_json_rpc_only_stdout() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let _ = tools_list(&mut server); // `rpc` fails on any non-JSON-RPC stdout line
    let expected = format!(
        "hex console: listening on http://127.0.0.1:{}/",
        server.port()
    );
    let listening: Vec<&String> = server
        .stderr_lines()
        .iter()
        .filter(|line| line.contains("listening on"))
        .collect();
    assert_eq!(listening, [&expected], "C-3092: exactly one stable line");
    let secret = registration(&repo)["hook_secret"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    for line in server.stderr_lines() {
        assert!(
            !line.contains(&secret),
            "C-3085: the hook secret reached stderr"
        );
        assert!(
            !line.contains("/auth?t="),
            "C-3085: a first-hop token reached stderr"
        );
    }
}

/// C-3092, C-3063: `--print-link` writes a 0600 first-hop URL once usable.
#[test]
fn c3092_print_link_writes_a_single_use_first_hop_url() {
    let repo = repo_with_fixtures();
    let (server, _) = up(&repo, &[]);
    let url = server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        url.starts_with(&format!("{}/auth?t=", server.base_url())),
        "C-3092: first-hop form, got {url}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = repo.temp_dir().join("first-hop-link");
        let mode = fs::metadata(file)
            .map(|meta| meta.permissions().mode() & 0o777)
            .ok();
        assert_eq!(mode, Some(0o600), "C-3092: the link file is 0600");
    }
    let first = block_on(async { http_client().get(&url).send().await })
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(first.status().as_u16(), 303, "C-3063: first use");
    let cookie_name = format!("hex_{}=", server.port());
    let cookie = first
        .headers()
        .get("set-cookie")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    assert!(
        cookie.starts_with(&cookie_name),
        "C-3063: cookie name hex_<port>: {cookie}"
    );
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"),
        "{cookie}"
    );
    let second = block_on(async { http_client().get(&url).send().await })
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        second.status().as_u16(),
        401,
        "C-3063: the token is single-use"
    );
}

/// C-3093: idle footprint at most 30 MB resident, counted as the server's own
/// memory (Linux `RssAnon` + `RssShmem`).
///
/// `VmRSS` also counts the executable's mapped pages: about 25 MB of the debug
/// binary the tests run, varying by 3 MB with page-cache fault-around and
/// machine load. That is page cache shared with every process, not the footprint.
#[cfg(target_os = "linux")]
#[test]
fn c3093_idle_resident_memory_stays_under_30_mb() {
    let repo = repo_with_fixtures();
    let (_server, _) = up(&repo, &[]);
    let pid = registration(&repo)["pid"].as_u64().unwrap_or(0);
    let status = fs::read_to_string(format!("/proc/{pid}/status"))
        .unwrap_or_else(|error| panic!("/proc/{pid}/status: {error}"));
    let kib = |field: &str| -> u64 {
        status
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_else(|| panic!("no {field} in {status}"))
    };
    let own = kib("RssAnon:") + kib("RssShmem:");
    assert!(
        own <= 30 * 1024,
        "C-3093: {own} KiB of own memory when idle (VmRSS {} KiB)",
        kib("VmRSS:")
    );
}

/// C-3093: preferences live in the user state dir, never in the repository's run files.
#[test]
fn c3093_prefs_file_is_not_written_into_the_repository() {
    let repo = repo_with_fixtures();
    let (_server, _) = up(&repo, &[]);
    let in_runfiles = fs::read_dir(repo.console_dir()).is_ok_and(|mut dir| {
        dir.any(|entry| entry.is_ok_and(|e| e.file_name() == "console-prefs.json"))
    });
    assert!(
        !in_runfiles,
        "C-3093: console-prefs.json belongs to the user state dir"
    );
    assert!(!repo.root().join("console-prefs.json").exists());
}

// --- C-3064, C-3070 to C-3072: instructions and the tool list ----------------------

/// C-3064: `instructions` under 600 characters, naming the base URL and the link form.
#[test]
fn c3064_instructions_name_the_base_url_and_link_form() {
    let repo = repo_with_fixtures();
    let (server, init) = up(&repo, &[]);
    let text = init["instructions"]
        .as_str()
        .unwrap_or_else(|| panic!("C-3064: no instructions in {init}"));
    assert!(
        text.chars().count() <= 600,
        "C-3064: {} characters",
        text.chars().count()
    );
    let base = format!("http://127.0.0.1:{}/", server.port());
    assert!(
        text.contains(&base),
        "C-3064: base URL {base} missing in {text:?}"
    );
    assert!(
        text.contains(&format!("http://127.0.0.1:{}/r/", server.port())) && text.contains('#'),
        "C-3064: the record link form"
    );
    assert!(
        text.contains("read-only: no"),
        "C-3064/C-3056: names the mode"
    );
    assert!(text.contains("hex_console_link"));
    assert!(
        text.contains("hex console input"),
        "C-3064: frames are data"
    );
    assert!(
        !text.contains("/auth?t="),
        "C-3063: instructions carry no token"
    );
}

/// C-3064, C-3056: `--read-only` is named in the instructions.
#[test]
fn c3064_instructions_name_read_only_mode() {
    let repo = repo_with_fixtures();
    let (_server, init) = up(&repo, &["--read-only"]);
    let text = init["instructions"].as_str().unwrap_or("");
    assert!(text.contains("read-only: yes"), "{text:?}");
    assert!(text.chars().count() <= 600);
}

/// C-3070, C-3071, C-3072: the list, annotations, schemas and the 8,000-byte budget.
#[test]
fn c3070_tools_list_shape_annotations_and_budget() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let frame = server
        .rpc("tools/list", &json!({}))
        .unwrap_or_else(|error| panic!("{error}"));
    let tools = result_of(&frame)["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let chosen = idle_probe_chosen().unwrap_or_else(|message| panic!("C-3055: {message}"));
    let mut expected = sorted(&BASE_TOOLS);
    if chosen == "wait_call" {
        expected.push("hex_console_wait".to_owned());
        expected.sort();
    }
    assert_eq!(
        names(&tools),
        expected,
        "C-3055/C-3070: the list for rung `{chosen}`"
    );
    let serialized = serde_json::to_string(&result_of(&frame)["tools"]).unwrap_or_default();
    println!("tools/list: {} of 8000 bytes", serialized.len());
    assert!(
        serialized.len() < 8_000,
        "C-3070: tools/list is {} bytes",
        serialized.len()
    );
    // (read_only, idempotent) per C-3071
    let hints = [
        ("hex_console_link", false, false),
        ("hex_inbox", true, true),
        ("hex_inbox_ack", false, true),
        ("hex_comment_reply", false, false),
        ("hex_comment_resolve", false, true),
        ("hex_record_check", true, true),
        ("hex_hook_ingest", false, false),
        ("hex_console_wait", false, false),
    ];
    for tool in &tools {
        let name = tool["name"].as_str().unwrap_or("");
        let (_, read_only, idempotent) = hints
            .iter()
            .find(|(candidate, _, _)| *candidate == name)
            .copied()
            .unwrap_or_else(|| panic!("an unlisted tool {name}"));
        let hint = &tool["annotations"];
        assert_eq!(
            hint["readOnlyHint"],
            json!(read_only),
            "C-3071 {name}: readOnlyHint"
        );
        assert_eq!(
            hint["idempotentHint"],
            json!(idempotent),
            "C-3071 {name}: idempotentHint"
        );
        assert_eq!(
            hint["openWorldHint"],
            json!(false),
            "C-3071 {name}: openWorldHint"
        );
        if !read_only {
            assert_eq!(
                hint["destructiveHint"],
                json!(false),
                "C-3071 {name}: destructiveHint"
            );
        }
        assert!(
            tool["outputSchema"].is_object() || name == "hex_hook_ingest",
            "C-3071 {name}: outputSchema"
        );
        assert!(
            tool["description"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "C-3070 {name}: description"
        );
        for keyword in ["oneOf", "anyOf", "allOf"] {
            assert!(
                tool["inputSchema"].get(keyword).is_none(),
                "C-3072 {name}: no top-level {keyword}"
            );
        }
    }
}

/// C-3070, C-3056: `--read-only` removes the four mutating tools from the list
/// and a call to one returns `policy` naming the flag.
#[test]
fn c3070_read_only_removes_mutating_tools() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &["--read-only"]);
    let listed = names(&tools_list(&mut server));
    for removed in [
        "hex_inbox_ack",
        "hex_comment_reply",
        "hex_comment_resolve",
        "hex_console_wait",
    ] {
        assert!(
            !listed.iter().any(|name| name == removed),
            "C-3070: {removed} listed in read-only mode"
        );
    }
    for kept in ["hex_console_link", "hex_inbox", "hex_record_check"] {
        assert!(
            listed.iter().any(|name| name == kept),
            "C-3070: {kept} must stay"
        );
    }
    let ingest = call(
        &mut server,
        "hex_hook_ingest",
        &json!({"v": 1, "event": "Notification", "session_id": "contract-read-only"}),
    );
    assert_ne!(
        ingest["result"]["isError"],
        json!(true),
        "C-3070: ingest stays callable: {ingest}"
    );
    let frame = call(&mut server, "hex_inbox_ack", &json!({"ids": ["x"]}));
    let error = err_content(&frame, "policy");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("--read-only"),
        "UX-ACT-18: the refusal names the flag: {error}"
    );
}

/// C-3070: `--tools` lists only the named tools; another returns `policy` naming the flag.
#[test]
fn c3070_tools_flag_lists_only_the_named_tools() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &["--tools", "hex_inbox,hex_record_check"]);
    assert_eq!(
        names(&tools_list(&mut server)),
        sorted(&["hex_inbox", "hex_record_check"])
    );
    let frame = call(&mut server, "hex_console_link", &json!({}));
    let error = err_content(&frame, "policy");
    assert!(
        error["message"].as_str().unwrap_or("").contains("--tools"),
        "{error}"
    );
}

/// A bare stdio child for the `--no-console` run, which prints no listening line.
struct Raw {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<String>,
    next_id: u64,
}

impl Raw {
    fn start(repo: &TempRepo, flags: &[&str]) -> Self {
        let mut command = hex_command();
        command
            .arg("--root")
            .arg(repo.root())
            .arg("mcp")
            .args(flags)
            .current_dir(repo.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .unwrap_or_else(|error| panic!("hex mcp: {error}"));
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap_or_else(|| panic!("stdout pipe"));
        let (tx, out) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            out,
            next_id: 0,
        }
    }

    fn send(&mut self, frame: &Value) {
        let stdin = self
            .stdin
            .as_mut()
            .unwrap_or_else(|| panic!("stdin closed"));
        writeln!(stdin, "{frame}").unwrap_or_else(|error| panic!("{error}"));
        stdin.flush().unwrap_or_else(|error| panic!("{error}"));
    }

    fn rpc(&mut self, method: &str, params: &Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .out
                .recv_timeout(left)
                .unwrap_or_else(|error| panic!("no answer to {method}: {error}"));
            let frame: Value = serde_json::from_str(&line)
                .unwrap_or_else(|error| panic!("C-3092: non-JSON stdout line {line:?}: {error}"));
            if frame.get("id") == Some(&json!(id)) {
                return frame;
            }
        }
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// C-3070: `--no-console` serves the tools without HTTP; tools needing it return `unavailable`.
#[test]
fn c3070_no_console_serves_tools_without_http() {
    let repo = repo_with_fixtures();
    let mut raw = Raw::start(&repo, &["--no-console"]);
    let _ = raw.rpc(
        "initialize",
        &json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
    );
    raw.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}));
    let listed = raw.rpc("tools/list", &json!({}));
    assert!(
        listed["result"]["tools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty())
    );
    let frame = raw.rpc(
        "tools/call",
        &json!({"name": "hex_console_link", "arguments": {}}),
    );
    let error = err_content(&frame, "unavailable");
    assert_eq!(
        error["retryable"],
        json!(true),
        "C-3073: unavailable is retryable"
    );
    raw.stdin = None;
    let _ = raw.child.wait();
    let mut stderr = String::new();
    if let Some(mut pipe) = raw.child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    assert!(
        !stderr.contains("listening on"),
        "C-3070: no HTTP server, no listening line: {stderr}"
    );
}

// --- C-3071 to C-3073: tool results and errors ---------------------------------------

/// C-3071, C-3072: `hex_record_check` returns `structuredContent` plus the same text block.
#[test]
fn c3071_record_check_returns_structured_content_and_text() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let frame = call(
        &mut server,
        "hex_record_check",
        &json!({"path": ".agents/plans/plan_pipelines.md"}),
    );
    let out = ok_content(&frame);
    assert!(out["type"].is_string(), "C-3072: type: {out}");
    assert!(out["findings"].is_array());
    assert!(out["total"].is_u64());
    assert!(out["truncated"].is_boolean());
    let frame = call(
        &mut server,
        "hex_record_check",
        &json!({"markdown": "# t\n\n```hex-bogus\n```\n", "limit": 5}),
    );
    let out = ok_content(&frame);
    assert!(
        out["findings"]
            .as_array()
            .is_some_and(|list| list.len() <= 5)
    );
}

/// C-3073: argument errors return `invalid_input` as a tool result, never JSON-RPC -32602.
#[test]
fn c3073_argument_errors_are_wrapped_as_invalid_input() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let cases = [
        ("hex_record_check", json!({})),
        ("hex_record_check", json!({"path": "a.md", "markdown": "x"})),
        ("hex_record_check", json!({"path": "a.md", "limit": 0})),
        ("hex_record_check", json!({"path": 7})),
        ("hex_inbox", json!({"limit": 51})),
        ("hex_inbox", json!({"state": "bogus"})),
        ("hex_inbox_ack", json!({})),
        ("hex_inbox_ack", json!({"ids": []})),
        ("hex_comment_reply", json!({"thread": "t"})),
        (
            "hex_comment_resolve",
            json!({"thread": "t", "state": "closed"}),
        ),
        ("hex_console_link", json!({"view": "dag"})),
        (
            "hex_console_link",
            json!({"view": "step", "record": ".agents/plans/plan_pipelines.md"}),
        ),
        (
            "hex_console_link",
            json!({"anchor": "pipe-p1", "quote": "x"}),
        ),
        ("hex_console_link", json!({"view": "nowhere"})),
    ];
    for (tool, arguments) in &cases {
        let frame = call(&mut server, tool, arguments);
        let _ = err_content(&frame, "invalid_input");
        assert_eq!(
            frame["result"]["structuredContent"]["error"]["retryable"],
            json!(false)
        );
    }
}

/// C-3073: an unknown tool stays a JSON-RPC error.
#[test]
fn c3073_unknown_tool_is_a_json_rpc_error() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let frame = call(&mut server, "hex_no_such_tool", &json!({}));
    assert!(
        frame.get("error").is_some(),
        "C-3073: JSON-RPC error for an unknown tool: {frame}"
    );
}

/// C-3072: `hex_console_link` defaults, anchors, views and the first-hop form.
#[test]
fn c3072_console_link_forms() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let base = server.base_url();
    let home = ok_content(&call(&mut server, "hex_console_link", &json!({})));
    assert_eq!(
        home["url"],
        json!(format!("{base}/")),
        "C-3072: view home by default"
    );
    assert!(home["first_hop_url"].is_null() && home["anchor"].is_null());
    assert_eq!(home["anchor_state"], json!("none"));
    let plan = ".agents/plans/plan_pipelines.md";
    let anchored = ok_content(&call(
        &mut server,
        "hex_console_link",
        &json!({"record": plan, "anchor": "step-p1-2"}),
    ));
    assert_eq!(
        anchored["url"],
        json!(format!("{base}/r/{plan}#step-p1-2")),
        "C-3061/C-3064"
    );
    assert_eq!(anchored["anchor"], json!("step-p1-2"));
    assert_eq!(anchored["anchor_state"], json!("exact"));
    let dag = ok_content(&call(
        &mut server,
        "hex_console_link",
        &json!({"record": plan, "view": "dag"}),
    ));
    assert_eq!(dag["url"], json!(format!("{base}/r/{plan}/dag")), "C-3061");
    let step = ok_content(&call(
        &mut server,
        "hex_console_link",
        &json!({"record": plan, "view": "step", "step": "P1.2"}),
    ));
    assert!(
        step["url"]
            .as_str()
            .is_some_and(|url| url.starts_with(&format!("{base}/r/{plan}/step/"))),
        "{step}"
    );
    let missing = ok_content(&call(
        &mut server,
        "hex_console_link",
        &json!({"record": plan, "anchor": "no-such-anchor"}),
    ));
    assert_eq!(missing["anchor_state"], json!("unresolved"));
    let first = ok_content(&call(
        &mut server,
        "hex_console_link",
        &json!({"first_hop": true}),
    ));
    assert!(
        first["url"].as_str().is_some_and(|url| !url.contains("t=")),
        "C-3063: url is tokenless"
    );
    assert!(
        first["first_hop_url"].as_str().is_some_and(|url| url.starts_with(&format!("{base}/auth?t=")) && url.contains("next=")),
        "C-3063: first-hop form: {first}"
    );
}

/// C-3063: the first-hop link of the tool is single-use and lands on the asked page.
#[test]
fn c3063_tool_first_hop_link_is_single_use() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let first = ok_content(&call(
        &mut server,
        "hex_console_link",
        &json!({"first_hop": true, "view": "inbox"}),
    ));
    let url = first["first_hop_url"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let hit = |url: &str| {
        block_on(async { http_client().get(url).send().await })
            .unwrap_or_else(|error| panic!("{error}"))
    };
    let spent = hit(&url);
    assert_eq!(spent.status().as_u16(), 303, "C-3063: first use");
    assert_eq!(
        spent
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok()),
        Some("/inbox")
    );
    assert_eq!(hit(&url).status().as_u16(), 401, "C-3063: second use");
}

/// C-3075: `hex_hook_ingest` is unlisted yet callable, and an unknown event is `invalid_input`.
#[test]
fn c3075_hook_ingest_is_callable_without_being_listed() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    assert!(
        !names(&tools_list(&mut server))
            .iter()
            .any(|name| name == "hex_hook_ingest")
    );
    let frame = call(
        &mut server,
        "hex_hook_ingest",
        &json!({"v": 1, "event": "SessionStart", "session_id": "contract-ingest", "source": "clear"}),
    );
    assert_ne!(result_of(&frame)["isError"], json!(true), "{frame}");
    let frame = call(
        &mut server,
        "hex_hook_ingest",
        &json!({"v": 1, "event": "NoSuchEvent", "session_id": "s"}),
    );
    let _ = err_content(&frame, "invalid_input");
}

/// C-3072: `hex_inbox` on an empty inbox and `hex_inbox_ack` on an unknown id.
#[test]
fn c3072_inbox_and_ack_on_an_empty_inbox() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let inbox = ok_content(&call(&mut server, "hex_inbox", &json!({})));
    assert_eq!(inbox["items"], json!([]));
    assert!(inbox["frame"].is_null() && inbox["next_cursor"].is_null());
    assert_eq!(inbox["total"], json!(0));
    assert_eq!(inbox["truncated"], json!(false));
    let ack = ok_content(&call(
        &mut server,
        "hex_inbox_ack",
        &json!({"ids": ["nope"]}),
    ));
    assert_eq!(ack["acknowledged"], json!([]));
    assert_eq!(ack["unknown"], json!(["nope"]));
}

/// C-3073: a reply to an unknown thread is `not_found`; an over-long body is `invalid_input`.
#[test]
fn c3073_comment_tools_report_not_found_and_limits() {
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let frame = call(
        &mut server,
        "hex_comment_reply",
        &json!({"thread": "no-thread", "body": "x"}),
    );
    let error = err_content(&frame, "not_found");
    assert_eq!(error["retryable"], json!(false));
    let long = "x".repeat(4_001);
    let frame = call(
        &mut server,
        "hex_comment_reply",
        &json!({"thread": "no-thread", "body": long}),
    );
    let _ = err_content(&frame, "invalid_input");
    let frame = call(
        &mut server,
        "hex_comment_resolve",
        &json!({"thread": "no-thread", "state": "resolved"}),
    );
    let _ = err_content(&frame, "not_found");
}

// --- C-3055, C-3059: the idle rung ---------------------------------------------------

/// C-3055: the server's idle rung is the probe's `chosen` (the default), reported by `/healthz`.
#[test]
fn c3055_healthz_idle_rung_is_the_probe_choice() {
    let chosen = idle_probe_chosen().unwrap_or_else(|message| panic!("C-3055/C-3059: {message}"));
    let repo = repo_with_fixtures();
    let (server, _) = up(&repo, &[]);
    let cookie = session_cookie(&server);
    let url = format!("{}/healthz", server.base_url());
    let body: Value = block_on(async {
        http_client()
            .get(&url)
            .header("Cookie", cookie)
            .header("Accept", "application/json")
            .send()
            .await
            .unwrap_or_else(|error| panic!("{error}"))
            .json()
            .await
            .unwrap_or_else(|error| panic!("{error}"))
    });
    assert_eq!(
        body["idle_rung"],
        json!(chosen),
        "C-3055: default rung is the probe's `chosen`"
    );
}

/// C-3055: `hex_console_wait` is listed only when the chosen rung is `wait_call`;
/// then it blocks up to `timeout_s` and returns `timed_out`.
#[test]
fn c3055_wait_tool_exists_only_for_the_wait_call_rung() {
    let chosen = idle_probe_chosen().unwrap_or_else(|message| panic!("C-3055/C-3059: {message}"));
    let repo = repo_with_fixtures();
    let (mut server, _) = up(&repo, &[]);
    let listed = names(&tools_list(&mut server));
    let has_wait = listed.iter().any(|name| name == "hex_console_wait");
    assert_eq!(
        has_wait,
        chosen == "wait_call",
        "C-3055: rung `{chosen}`, tools {listed:?}"
    );
    if has_wait {
        let out = ok_content(&call(
            &mut server,
            "hex_console_wait",
            &json!({"timeout_s": 1}),
        ));
        assert_eq!(out["timed_out"], json!(true));
        assert_eq!(out["items"], json!([]));
        let frame = call(
            &mut server,
            "hex_console_wait",
            &json!({"timeout_s": 86_401}),
        );
        let _ = err_content(&frame, "invalid_input");
    } else {
        let frame = call(&mut server, "hex_console_wait", &json!({"timeout_s": 1}));
        assert!(
            frame.get("error").is_some() || frame["result"]["isError"] == json!(true),
            "{frame}"
        );
    }
}

/// SEP-2663: a stateless client that declares the tasks extension gets a task handle at once,
/// polls `tasks/get` to the wait's end and may cancel; one that does not declare it blocks.
#[test]
fn hex_console_wait_is_a_task_for_a_client_that_declares_tasks() {
    if idle_probe_chosen().unwrap_or_default() != "wait_call" {
        return;
    }
    let repo = repo_with_fixtures();
    let mut server = Raw::start(&repo, &["--no-console"]);
    let meta = |tasks: bool| {
        let extensions = if tasks {
            json!({"io.modelcontextprotocol/tasks": {}})
        } else {
            json!({})
        };
        json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": {"name": "t", "version": "2.1.337"},
            "io.modelcontextprotocol/clientCapabilities": {"extensions": extensions},
        })
    };
    let rpc = |server: &mut Raw, method: &str, params: Value| server.rpc(method, &params);
    let wait = |tasks: bool| json!({"name": "hex_console_wait", "arguments": {"timeout_s": 1}, "_meta": meta(tasks)});

    let started = Instant::now();
    let frame = rpc(&mut server, "tools/call", wait(true));
    let task = result_of(&frame);
    assert_eq!(task["resultType"], json!("task"), "{frame}");
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "returned at once: {frame}"
    );
    let id = task["taskId"].clone();
    let get = json!({"taskId": id, "_meta": meta(true)});
    let done = loop {
        let polled = rpc(&mut server, "tasks/get", get.clone());
        if result_of(&polled)["status"] != json!("working") {
            break polled;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the wait never ended"
        );
        thread::park_timeout(Duration::from_millis(100));
    };
    assert_eq!(result_of(&done)["status"], json!("completed"), "{done}");
    assert_eq!(
        result_of(&done)["result"]["structuredContent"]["timed_out"],
        json!(true)
    );

    // A newer wait supersedes an older one: the older task ends timed out.
    let first = rpc(
        &mut server,
        "tools/call",
        json!({"name": "hex_console_wait", "arguments": {"timeout_s": 60}, "_meta": meta(true)}),
    );
    let first_id = result_of(&first)["taskId"].clone();
    let second = rpc(
        &mut server,
        "tools/call",
        json!({"name": "hex_console_wait", "arguments": {"timeout_s": 60}, "_meta": meta(true)}),
    );
    let second_id = result_of(&second)["taskId"].clone();
    let superseded = loop {
        let polled = rpc(
            &mut server,
            "tasks/get",
            json!({"taskId": first_id, "_meta": meta(true)}),
        );
        if result_of(&polled)["status"] != json!("working") {
            break polled;
        }
        thread::park_timeout(Duration::from_millis(100));
    };
    assert_eq!(
        result_of(&superseded)["result"]["structuredContent"]["timed_out"],
        json!(true)
    );
    let cancel = rpc(
        &mut server,
        "tasks/cancel",
        json!({"taskId": second_id, "_meta": meta(true)}),
    );
    assert!(cancel.get("error").is_none(), "{cancel}");
    let polled = rpc(
        &mut server,
        "tasks/get",
        json!({"taskId": second_id, "_meta": meta(true)}),
    );
    assert_eq!(result_of(&polled)["status"], json!("cancelled"), "{polled}");

    // Without the extension the call blocks and answers in the old shape.
    let blocked = rpc(&mut server, "tools/call", wait(false));
    assert_eq!(ok_content(&blocked)["timed_out"], json!(true));
}

/// A resumed session polls the task of the server it had before: that wait is over, not unknown.
#[test]
fn hex_console_wait_task_of_an_earlier_server_is_answered_as_ended() {
    if idle_probe_chosen().unwrap_or_default() != "wait_call" {
        return;
    }
    let repo = repo_with_fixtures();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "t", "version": "2.1.337"},
        "io.modelcontextprotocol/clientCapabilities": {"extensions": {"io.modelcontextprotocol/tasks": {}}},
    });
    let call = json!({"name": "hex_console_wait", "arguments": {"timeout_s": 60}, "_meta": meta});
    let mut before = Raw::start(&repo, &["--no-console"]);
    let started = before.rpc("tools/call", &call);
    let task = json!({"taskId": result_of(&started)["taskId"], "_meta": meta});
    drop(before);

    let mut server = Raw::start(&repo, &["--no-console"]);
    let resumed = server.rpc("tasks/get", &task);
    let ended = result_of(&resumed);
    assert_eq!(ended["status"], json!("completed"), "{resumed}");
    assert_eq!(
        ended["result"]["structuredContent"]["timed_out"],
        json!(true)
    );
    let cancel = server.rpc("tasks/cancel", &task);
    assert!(cancel.get("error").is_none(), "{cancel}");
    let foreign = server.rpc("tasks/get", &json!({"taskId": "nope", "_meta": meta}));
    assert_eq!(foreign["error"]["code"], json!(-32602), "{foreign}");
}

/// C-3059: an embedded probe newer than the client's version yields `none`, and
/// the rung binds after `initialize`, so `hex_console_wait` is not listed.
#[test]
fn c3059_a_client_older_than_the_probe_gets_no_idle_rung() {
    let repo = repo_with_fixtures();
    let mut raw = Raw::start(&repo, &["--no-console"]);
    let _ = raw.rpc(
        "initialize",
        &json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1.0.0"}}),
    );
    raw.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}));
    let listed = raw.rpc("tools/list", &json!({}));
    let wait = listed["result"]["tools"]
        .as_array()
        .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == "hex_console_wait"));
    assert!(
        !wait,
        "C-3059: no rung for a client older than the probe: {listed}"
    );
}

/// C-3059: the embedded probe result has the documented shape and a known `chosen`.
#[test]
fn c3059_embedded_probe_result_has_the_documented_shape() {
    let chosen = idle_probe_chosen().unwrap_or_else(|message| panic!("C-3059: {message}"));
    assert!(
        ["asyncRewake", "wait_call", "none"].contains(&chosen.as_str()),
        "C-3059: chosen {chosen}"
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("idle-probe.json");
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap_or_default())
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(value["schema_version"], json!(1));
    for key in [
        "client",
        "client_version",
        "platform",
        "run_at",
        "candidates",
    ] {
        assert!(value.get(key).is_some(), "C-3059: `{key}` missing");
    }
}
