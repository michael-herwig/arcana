//! Rule I, the gate: the agent stays out of the gate daemon's state, the
//! consent and queue run files, the daemon's verbs and its loopback ports.
//! Every clause denies; none asks. The rule is a pattern match over the call's
//! text and the guard is hardening: a script file, text built at run time and
//! any tool the client does not send here pass. The boundary is `signed`
//! consent, not this rule.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use super::bounded::Session;
use super::console::has_word;
use super::queue::{self, MAX_SHELL_DEPTH, norm, shell_texts};
use super::segments::{segments, strip, tokens};
use super::{Context, Decision, Failure};
use crate::paths;
use crate::py::resolve;

/// The gate's port until `gate.toml` or the daemon's run file says otherwise.
const DEFAULT_PORT: u16 = 7741;
/// The suffix of the gate origin and of every relayed session origin.
const HOST: &str = "hex-gate.localhost";
/// The most a state file is read for.
const READ_LIMIT: u64 = 64 * 1024;
/// How deep and how long an argument text of a tool call is read.
const MAX_DEPTH: usize = 8;
const MAX_TEXTS: usize = 256;
/// Server prefixes of browser-automation tools; their tool sets drift, so the prefix arms the rule.
const PREFIXES: [&str; 3] = [
    "mcp__claude-in-chrome__",
    "mcp__playwright__browser_",
    "mcp__chrome-devtools__",
];
/// Tools that run script text, which can reach the gate with no URL argument.
const SCRIPT_TOOLS: [&str; 4] = [
    "javascript_tool",
    "browser_evaluate",
    "browser_run_code_unsafe",
    "evaluate_script",
];

const STATE: &str =
    "hex-guard: the gate's state, run and configuration files are off limits to the agent.";
const RUN: &str = "hex-guard: the consent and queue run files are written only by `hex consent` and `hex queue`; the agent may not touch them.";
const VERB: &str = "hex-guard: only `status`, `version` and `audit verify` of the gate daemon are for the agent; the other commands are the human's.";
const PORT: &str = "hex-guard: the gate daemon's host and ports are off limits to the agent.";
const HOOK: &str =
    "hex-guard: `hex hook` records what the human typed; the client runs it, the agent may not.";

/// True when `name` is a tool call this rule reads: a browser-automation server's tool, or a script tool of any server.
pub(super) fn armed(name: &str) -> bool {
    PREFIXES.iter().any(|prefix| name.starts_with(prefix)) || script_tool(name)
}

fn script_tool(name: &str) -> bool {
    name.strip_prefix("mcp__")
        .and_then(|rest| rest.rsplit_once("__"))
        .is_some_and(|(_, tool)| SCRIPT_TOOLS.contains(&tool))
}

/// True when `text` could name a gate path: every one holds `gate`.
fn mentions_gate(text: &str) -> bool {
    text.to_lowercase().contains("gate")
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// True when `dir` occurs in `text` as a whole path component: a name character does not follow it.
fn holds(text: &str, dir: &str) -> bool {
    text.match_indices(dir).any(|(at, _)| {
        !text
            .get(at + dir.len()..)
            .and_then(|rest| rest.chars().next())
            .is_some_and(name_char)
    })
}

/// `word` with a literal `$HOME`, `${HOME}` and a leading or `=`-led `~` replaced by `home`.
fn expand(word: &str, home: &str) -> String {
    let word = word.replace("${HOME}", home).replace("$HOME", home);
    let chars: Vec<char> = word.chars().collect();
    let mut out = String::with_capacity(word.len());
    for (at, &c) in chars.iter().enumerate() {
        let led = at
            .checked_sub(1)
            .and_then(|before| chars.get(before))
            .is_none_or(|p| matches!(p, '=' | ':' | ' ' | '\t' | '\'' | '"' | '('));
        let ends = chars
            .get(at + 1)
            .is_none_or(|n| matches!(n, '/' | ' ' | '\t' | '\'' | '"' | ')'));
        if c == '~' && led && ends {
            out.push_str(home);
        } else {
            out.push(c);
        }
    }
    out
}

/// Directories and files a word may name, as comparison text.
struct Tree {
    /// The normalised paths, directories and files alike.
    paths: Vec<String>,
    /// A word that holds none of these cannot name the tree, so it is not resolved.
    hints: &'static [&'static str],
    home: String,
}

impl Tree {
    fn new(paths: &[&Path], hints: &'static [&'static str]) -> Self {
        Self {
            paths: paths
                .iter()
                .map(|path| norm(&resolve(path).to_string_lossy()))
                .collect(),
            hints,
            home: std::env::var("HOME").unwrap_or_default(),
        }
    }

    /// `P_gate`: `<S>/**`, `<R>/**`, `<config dir>/hex/gate.toml` and `gate-pin.json`. `None` without a home.
    fn gate() -> Option<Self> {
        let dirs = paths::dirs().ok()?;
        let toml = dirs.config().join("gate.toml");
        let pin = dirs.config().join("gate-pin.json");
        Some(Self::new(
            &[dirs.state(), dirs.run(), toml.as_path(), pin.as_path()],
            &["gate"],
        ))
    }

    /// `P_run`: `<git common dir>/hex/consent/**` and `<git common dir>/hex/queue/**`.
    fn run(session: &Session, ctx: &Context<'_>) -> Result<Option<Self>, Failure> {
        Ok(queue::common(session, ctx)?.map(|common| {
            let hex = common.join("hex");
            let (consent, queue) = (hex.join("consent"), hex.join("queue"));
            Self::new(
                &[consent.as_path(), queue.as_path()],
                &["hex/consent", "hex/queue"],
            )
        }))
    }

    /// True when `word`, with `~` and `$HOME` expanded and resolved against `cwd`, is inside the tree.
    /// A `--flag=path` word carries its path after the first `=`.
    fn names(&self, cwd: &str, word: &str) -> bool {
        let word = expand(word, &self.home);
        [word.as_str(), word.split_once('=').map_or("", |(_, v)| v)]
            .iter()
            .any(|part| self.hits(cwd, part))
    }

    fn hits(&self, cwd: &str, part: &str) -> bool {
        let text = norm(part);
        if !self.hints.iter().any(|hint| text.contains(hint)) {
            return false;
        }
        let resolved = norm(&resolve(&Path::new(cwd).join(part)).to_string_lossy());
        [text, resolved]
            .iter()
            .any(|seen| self.paths.iter().any(|path| holds(seen, path)))
    }
}

/// What a state file holds, `None` when it is missing, unreadable or over the limit.
fn small(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(READ_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// The gate's port, the `port` of `gate.toml`, the port of the origin in the daemon's run file and its `control_port`.
fn gate_ports() -> Vec<u16> {
    let mut ports = vec![DEFAULT_PORT];
    let Ok(dirs) = paths::dirs() else {
        return ports;
    };
    if let Some(table) = small(&dirs.config().join("gate.toml"))
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
    {
        ports.extend(
            table
                .get("port")
                .and_then(toml::Value::as_integer)
                .and_then(|port| u16::try_from(port).ok()),
        );
    }
    if let Some(Value::Object(file)) = small(&dirs.run().join("gate.json"))
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        let number = |value: Option<&Value>| {
            value
                .and_then(Value::as_u64)
                .and_then(|port| u16::try_from(port).ok())
        };
        ports.extend(number(file.get("control_port")));
        ports.extend(
            file.get("origin")
                .and_then(Value::as_str)
                .and_then(|origin| origin.rsplit(':').next())
                .and_then(|port| port.trim_end_matches('/').parse::<u16>().ok()),
        );
    }
    ports
}

/// `inet_aton`: one to four parts, each decimal, `0x` hexadecimal or `0` octal, the last filling the rest.
fn inet_aton(host: &str) -> Option<u64> {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() > 4 {
        return None;
    }
    let mut values = Vec::new();
    for part in &parts {
        let (digits, radix) = match (part.strip_prefix("0x"), part.strip_prefix('0')) {
            (Some(hex), _) => (hex, 16),
            (None, Some(octal)) if !octal.is_empty() => (octal, 8),
            _ => (*part, 10),
        };
        values.push(u64::from_str_radix(digits, radix).ok()?);
    }
    let (last, head) = values.split_last()?;
    if head.iter().any(|&part| part > 255) || *last >= 1 << (8 * (5 - parts.len())) {
        return None;
    }
    let high = head
        .iter()
        .enumerate()
        .fold(0, |sum, (at, &part)| sum | part << (8 * (3 - at)));
    Some(high | last)
}

/// True for a host that is the loopback interface: `localhost`, `*.localhost`, `127.0.0.0/8` in any
/// IPv4 form, `0.0.0.0`, `::1` and the mapped forms. `host` is lower case.
fn loopback(host: &str) -> bool {
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    if host == "localhost" || host.ends_with(".localhost") || host == "::1" {
        return true;
    }
    inet_aton(host.strip_prefix("::ffff:").unwrap_or(host))
        .is_some_and(|address| address >> 24 == 127 || address == 0)
}

/// The host that ends at byte `end` of `text`: a bracketed IPv6 literal or a run of name characters.
fn host_before(text: &str, end: usize) -> &str {
    let head = text.get(..end).unwrap_or_default();
    if head.ends_with(']') {
        return head
            .rfind('[')
            .and_then(|start| head.get(start..))
            .unwrap_or_default();
    }
    let start = head
        .char_indices()
        .rev()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
        .map_or(0, |(at, c)| at + c.len_utf8());
    head.get(start..).unwrap_or_default()
}

/// Every port that follows a loopback host in `text` as `host:port`, `host port` or `host/port`.
fn loopback_ports(text: &str) -> Vec<u16> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    for (at, byte) in bytes.iter().enumerate() {
        if !matches!(byte, b':' | b' ' | b'\t' | b'/') {
            continue;
        }
        let digits = bytes
            .iter()
            .skip(at + 1)
            .take_while(|b| b.is_ascii_digit())
            .count();
        let port = text
            .get(at + 1..at + 1 + digits)
            .and_then(|run| run.parse::<u16>().ok());
        if let Some(port) = port
            && loopback(host_before(text, at))
        {
            found.push(port);
        }
    }
    found
}

/// Every run of digits in `text` that is a port number.
fn digit_runs(text: &str) -> Vec<u16> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter_map(|run| run.parse::<u16>().ok())
        .collect()
}

/// True when `text` names the gate: its host, or its port or control port on a loopback host.
/// `scripted` text runs in a page, so a port number alone names the gate.
fn names_gate(text: &str, scripted: bool) -> bool {
    let lower = text.to_lowercase();
    if lower.contains(HOST) {
        return true;
    }
    let candidates = if scripted {
        digit_runs(&lower)
    } else {
        loopback_ports(&lower)
    };
    !candidates.is_empty() && {
        let ports = gate_ports();
        candidates.iter().any(|port| ports.contains(port))
    }
}

fn basename(word: &str) -> &str {
    word.rsplit(['/', '\\']).next().unwrap_or(word)
}

/// The words after the `gate` verb when `rest`, the words after a `hex` program, name it. Options and
/// the value of `--root` may come first, read as [`names_hook`] reads them.
fn gate_words(rest: &[String]) -> Option<&[String]> {
    let mut index = 0;
    while let Some(word) = rest.get(index) {
        if word.len() > 2 && "--root".starts_with(word.as_str()) {
            index += 2;
        } else if word.starts_with('-') {
            index += 1;
        } else {
            return (word == "gate").then(|| rest.get(index + 1..).unwrap_or_default());
        }
    }
    None
}

/// True for the verbs of the gate the agent may run: `status`, `version`, `audit verify`, or none.
fn agent_verb(subcommand: &[String]) -> bool {
    let mut words = subcommand.iter().filter(|word| !word.starts_with('-'));
    match words.next().map(String::as_str) {
        None | Some("status" | "version") => true,
        Some("audit") => words.next().is_some_and(|word| word == "verify"),
        Some(_) => false,
    }
}

/// True when `argv`, a `hex` command line, runs a gate verb the agent may not.
fn hex_runs_gate_verb(argv: &[String]) -> bool {
    gate_words(argv.get(1..).unwrap_or_default()).is_some_and(|rest| !agent_verb(rest))
}

/// True when the stripped words of a segment run a gate verb the agent may not: `hex gate`, or `ocx`
/// running the `arcana/hex` package with `hex gate` or any program other than `hex` after its `--`.
fn runs_gate_verb(argv: &[String]) -> bool {
    let Some(first) = argv.first() else {
        return false;
    };
    if is_hex(first) {
        return hex_runs_gate_verb(argv);
    }
    let ocx = basename(first).to_lowercase().trim_end_matches(".exe") == "ocx";
    if !(ocx && argv.iter().any(|word| word.contains("arcana/hex"))) {
        return false;
    }
    let program = after_dashes(argv);
    match program.first() {
        None => false,
        Some(word) if is_hex(word) => hex_runs_gate_verb(program),
        // A shell or another program in the package's environment can reach `hex gate`.
        Some(_) => true,
    }
}

/// True when `rest`, the words after a `hex` program, name the `hook` verb: options and the value of
/// `--root` may come first. The CLI infers long options, so `--ro` and `--r` take the value too;
/// treating only the exact `--root` as value-taking would read the value as the verb and allow
/// `hex --ro . hook ...`. `--root` is the only global option with a value.
fn names_hook(rest: &[String]) -> bool {
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        if word.len() > 2 && "--root".starts_with(word.as_str()) {
            words.next();
        } else if !word.starts_with('-') {
            return word == "hook";
        }
    }
    false
}

fn is_hex(program: &str) -> bool {
    matches!(basename(program).to_lowercase().as_str(), "hex" | "hex.exe")
}

/// The words after the first `--` of `argv`, none when there is no `--`.
fn after_dashes(argv: &[String]) -> &[String] {
    argv.iter()
        .position(|word| word == "--")
        .and_then(|dash| argv.get(dash + 1..))
        .unwrap_or_default()
}

/// True when `argv`, a `cargo` command line, is `cargo run` whose program arguments name the `hook`
/// verb. A `+toolchain` word and cargo's global options may come before `run`.
fn cargo_runs_hook(argv: &[String]) -> bool {
    const GLOBAL_VALUE: [&str; 4] = ["-C", "-Z", "--config", "--color"];
    let mut words = argv.iter().skip(1);
    let run = loop {
        match words.next() {
            Some(word) if GLOBAL_VALUE.contains(&word.as_str()) => {
                words.next();
            }
            Some(word) if word.starts_with('-') || word.starts_with('+') => {}
            other => break other,
        }
    };
    run.is_some_and(|word| word == "run") && names_hook(after_dashes(argv))
}

/// True when the stripped words of a segment run `hex hook`: `hex` or a path ending in `/hex`, `cargo run
/// -- hook`, an `ocx` launch whose words after its first `--` do, or, to `depth` levels, text a shell
/// is given to run.
fn runs_hex_hook(argv: &[String], depth: usize) -> bool {
    let Some(first) = argv.first() else {
        return false;
    };
    if is_hex(first) {
        return names_hook(argv.get(1..).unwrap_or_default());
    }
    let program = basename(first).to_lowercase();
    let program = program.trim_end_matches(".exe");
    if program == "cargo" {
        return cargo_runs_hook(argv);
    }
    if program == "ocx" {
        return runs_hex_hook(strip(after_dashes(argv)), depth);
    }
    depth < MAX_SHELL_DEPTH
        && shell_texts(argv).iter().any(|text| {
            segments(text)
                .is_some_and(|segs| segs.iter().any(|seg| runs_hex_hook(strip(seg), depth + 1)))
        })
}

/// True when the stripped words of a segment run `hex consent` or `hex queue`.
fn runs_hex_verb(argv: &[String]) -> bool {
    argv.iter().enumerate().any(|(at, word)| {
        basename(word) == "hex"
            && argv
                .iter()
                .skip(at + 1)
                .find(|next| !next.starts_with('-'))
                .is_some_and(|verb| verb == "consent" || verb == "queue")
    })
}

/// The words between separators, redirection targets kept as words and heredoc bodies not skipped.
fn words_by_segment(words: &[String]) -> Vec<Vec<String>> {
    let is_punct = |word: &str| word.chars().all(|c| "();<>|&\n".contains(c));
    let mut segments = vec![Vec::new()];
    for word in words {
        if !is_punct(word) {
            if let Some(seg) = segments.last_mut() {
                seg.push(word.clone());
            }
        } else if !word.contains(['<', '>']) {
            segments.push(Vec::new());
        }
    }
    segments.retain(|seg| !seg.is_empty());
    segments
}

/// Rule I for a `Bash` command: gate paths, consent and queue run files, gate verbs, loopback ports.
pub(super) fn bash(
    session: &Session,
    ctx: &Context<'_>,
    command: &str,
) -> Result<Option<Decision>, Failure> {
    let words =
        tokens(command).unwrap_or_else(|| command.split_whitespace().map(str::to_owned).collect());
    if names_gate(&words.join(" "), false) {
        return Ok(Some(Decision::deny(PORT)));
    }
    if words.iter().any(|word| mentions_gate(word))
        && Tree::gate().is_some_and(|tree| words.iter().any(|word| tree.names(ctx.cwd, word)))
    {
        return Ok(Some(Decision::deny(STATE)));
    }
    let loose = words_by_segment(&words);
    // Heredoc bodies are text, not commands, so the verbs are read from the parsed segments.
    let parsed = segments(command).unwrap_or_else(|| loose.clone());
    if parsed.iter().any(|seg| runs_gate_verb(strip(seg))) {
        return Ok(Some(Decision::deny(VERB)));
    }
    if parsed.iter().any(|seg| runs_hex_hook(strip(seg), 0)) {
        return Ok(Some(Decision::deny(HOOK)));
    }
    let hinted = |word: &String| {
        let text = norm(word);
        has_word(&text, "hex/consent") || has_word(&text, "hex/queue")
    };
    let naming: Vec<&Vec<String>> = loose
        .iter()
        .filter(|seg| seg.iter().any(hinted) && !runs_hex_verb(strip(seg)))
        .collect();
    if naming.is_empty() {
        return Ok(None);
    }
    let Some(run) = Tree::run(session, ctx)? else {
        return Ok(None);
    };
    Ok(naming
        .iter()
        .any(|seg| seg.iter().any(|word| run.names(ctx.cwd, word)))
        .then(|| Decision::deny(RUN)))
}

/// Rule I for an edit tool: a target under `P_gate` or `P_run`.
pub(super) fn edit(
    session: &Session,
    ctx: &Context<'_>,
    target: &Path,
) -> Result<Option<Decision>, Failure> {
    let path = target.to_string_lossy();
    if mentions_gate(&path) && Tree::gate().is_some_and(|tree| tree.names(ctx.cwd, &path)) {
        return Ok(Some(Decision::deny(STATE)));
    }
    let text = norm(&path);
    if !(has_word(&text, "hex/consent") || has_word(&text, "hex/queue")) {
        return Ok(None);
    }
    Ok(Tree::run(session, ctx)?
        .is_some_and(|run| run.names(ctx.cwd, &path))
        .then(|| Decision::deny(RUN)))
}

/// Rule I for `Read`, `Grep` and `Glob`: a path, search root or pattern under `P_gate`.
pub(super) fn look(ctx: &Context<'_>, texts: &[String]) -> Option<Decision> {
    if !texts.iter().any(|text| mentions_gate(text)) {
        return None;
    }
    let tree = Tree::gate()?;
    texts
        .iter()
        .any(|text| tree.names(ctx.cwd, text))
        .then(|| Decision::deny(STATE))
}

/// Rule I for `WebFetch`: a URL naming the gate's host or a gate port.
pub(super) fn fetch(url: &str) -> Option<Decision> {
    names_gate(url, false).then(|| Decision::deny(PORT))
}

/// Every string in `value`, depth and count bounded.
fn strings<'a>(value: &'a Value, depth: usize, out: &mut Vec<&'a str>) {
    if depth > MAX_DEPTH || out.len() >= MAX_TEXTS {
        return;
    }
    match value {
        Value::String(text) => out.push(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, depth + 1, out)),
        Value::Object(map) => map.values().for_each(|item| strings(item, depth + 1, out)),
        _ => {}
    }
}

/// Rule I for an armed browser-automation tool: an argument naming the gate; for a script tool, any
/// argument text naming the gate host or a gate port.
pub(super) fn mcp(name: &str, input: Option<&Value>) -> Option<Decision> {
    let mut texts = Vec::new();
    strings(input?, 0, &mut texts);
    let scripted = script_tool(name);
    texts
        .iter()
        .any(|text| names_gate(text, scripted))
        .then(|| Decision::deny(PORT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_loopback_form_is_a_loopback_host() {
        for host in [
            "localhost",
            "foo.localhost",
            "s-x.hex-gate.localhost",
            "127.0.0.1",
            "127.1",
            "0x7f000001",
            "2130706433",
            "127.000.000.001",
            "0177.0.0.1",
            "0x7f.1",
            "0.0.0.0",
            "[::1]",
            "::1",
            "[::ffff:127.0.0.1]",
            "localhost.",
        ] {
            assert!(loopback(host), "{host}");
        }
        for host in [
            "128.0.0.1",
            "example.com",
            "notlocalhost",
            "127.0.0.1.example.com",
            "1.2.3.4.5",
            "256.1",
            "[::2]",
            "",
        ] {
            assert!(!loopback(host), "{host}");
        }
    }

    #[test]
    fn a_port_is_found_after_a_loopback_host_only() {
        assert_eq!(loopback_ports("curl http://127.1:7741/x"), [7741]);
        assert_eq!(loopback_ports("nc localhost 4242"), [4242]);
        assert_eq!(loopback_ports("echo >/dev/tcp/127.0.0.1/80"), [80]);
        assert_eq!(loopback_ports("curl http://[::1]:7741/"), [7741]);
        for text in [
            "curl http://example.com:7741/",
            "curl localhost:77410",
            "echo 7741",
        ] {
            assert_eq!(loopback_ports(text), Vec::<u16>::new(), "{text}");
        }
    }

    #[test]
    fn a_word_expands_home_in_the_places_a_shell_does() {
        let at = |word: &str| expand(word, "/h");
        assert_eq!(at("~/x"), "/h/x");
        assert_eq!(at("~"), "/h");
        assert_eq!(at("--dir=~/x"), "--dir=/h/x");
        assert_eq!(at("$HOME/x"), "/h/x");
        assert_eq!(at("${HOME}/x"), "/h/x");
        assert_eq!(at("a~/x"), "a~/x");
        assert_eq!(at("~user/x"), "~user/x");
    }

    #[test]
    fn a_directory_holds_a_path_only_up_to_a_name_boundary() {
        assert!(holds("/h/.state/hex-gate/x", "/h/.state/hex-gate"));
        assert!(holds("cat /h/.state/hex-gate", "/h/.state/hex-gate"));
        assert!(!holds("/h/.state/hex-gate-notes", "/h/.state/hex-gate"));
        assert!(!holds("/h/.state/hex-gate.bak", "/h/.state/hex-gate"));
    }

    #[test]
    fn only_the_listed_verbs_of_the_gate_are_the_agents() {
        let words = |text: &str| -> Vec<String> { text.split(' ').map(str::to_owned).collect() };
        for allowed in [
            "hex gate",
            "hex gate status",
            "hex gate --json status",
            "hex gate version",
            "hex gate audit verify --repo .",
            "hex --root . gate status",
            "ocx package exec ocx.sh/arcana/hex:1 -- hex gate status",
            "ocx package exec ocx.sh/arcana/hex:1 -- hex status",
            "ocx package exec ocx.sh/arcana/hex:1",
            "echo hex gate pair",
            "hex status",
            "hex mcp",
        ] {
            assert!(!runs_gate_verb(&words(allowed)), "{allowed}");
        }
        for denied in [
            "hex gate pair",
            "hex gate audit",
            "hex gate --json key reset",
            "hex --root . gate pair",
            "hex --ro . gate pair",
            "hex --json gate stop",
            "./target/debug/hex gate serve",
            "ocx package exec ocx.sh/arcana/hex:1 -- hex gate pair",
            "ocx package exec ghcr.io/michael-herwig/arcana/hex-cli:1 -- hex gate pair",
            "ocx package exec ocx.sh/arcana/hex:1 -- sh",
        ] {
            assert!(runs_gate_verb(&words(denied)), "{denied}");
        }
    }

    #[test]
    fn browser_tools_are_armed_by_server_prefix_and_script_tools_by_name() {
        for name in [
            "mcp__claude-in-chrome__navigate",
            "mcp__claude-in-chrome__anything_new",
            "mcp__playwright__browser_click",
            "mcp__chrome-devtools__take_snapshot",
            "mcp__other__javascript_tool",
            "mcp__plugin_playwright_playwright__browser_evaluate",
        ] {
            assert!(armed(name), "{name}");
        }
        for name in [
            "mcp__playwright__navigate",
            "mcp__github__create_issue",
            "Bash",
            "javascript_tool",
        ] {
            assert!(!armed(name), "{name}");
        }
    }
}
