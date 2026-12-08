//! The thirteen checks of `hex doctor`, each answering one `{id, status, detail}`,
//! and one `console` row per live console server whose hooks are not firing.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::settings::{Guard, MANAGED, SettingsFile, allow, allow_rule, home_dir};
use crate::console::model::Registration;
use crate::console::paths;
use crate::forge;
use crate::git;
use crate::guard::live_registrations;
use crate::invocation;
use crate::proc::{self, EnvFilter};
use crate::py::{py_strip, re, repr};
use crate::state::homes::{Homes, TICK_RE, homes};
use crate::state::memory::{find_memory, pointers};

/// The unattended-run permission whose absence `doctor` reports.
pub(super) const UNATTENDED: &str = "Workflow(hex-drive)";
const FIXED_IN: [u128; 3] = [2, 56, 1];
const CVE: &str = "CVE-2026-111760";
const PROBE: &str = "hex-probe";
/// The workers and workflows homes are the defaults; a project that moves them is not probed there.
const FIXED_VERSIONED: [&str; 2] = [".agents/workers", ".agents/workflows"];

static VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\Agit version ([0-9]+)\.([0-9]+)\.([0-9]+)(.*)\z"));
static WINDOWS_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\A\.windows\.[0-9]+\z"));
static SLASH_COMMAND_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\A/[\w-]+\z"));
static NOT_A_PATH_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[\s\x1c-\x1f*?<>{}$:]"));
static SKILL_NAME_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\A[\w.:-]+\z"));

/// One check's answer.
#[derive(Debug)]
pub(super) struct Check {
    id: &'static str,
    pub(super) status: &'static str,
    detail: String,
}

impl Check {
    pub(super) fn new(id: &'static str, status: &'static str, detail: impl Into<String>) -> Self {
        Self {
            id,
            status,
            detail: detail.into(),
        }
    }

    pub(super) fn to_json(&self) -> Value {
        json!({"id": self.id, "status": self.status, "detail": self.detail})
    }

    pub(super) fn line(&self) -> String {
        format!("doctor: {} {}: {}", self.status, self.id, self.detail)
    }
}

/// What `git --version` says about the git CVE.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GitVersion {
    pub(crate) status: &'static str,
    pub(crate) detail: String,
}

fn dotted(version: &[u128; 3]) -> String {
    format!("{}.{}.{}", version[0], version[1], version[2])
}

/// Classifies the text `git --version` printed.
#[must_use]
pub(crate) fn git_version_status(text: &str) -> GitVersion {
    let text = py_strip(text);
    let unknown = |detail: String| GitVersion {
        status: "unknown",
        detail,
    };
    let Some(caps) = VERSION_RE.captures(text) else {
        return unknown(format!("cannot parse {}", repr(text)));
    };
    let number = |i: usize| caps[i].parse::<u128>().unwrap_or(u128::MAX);
    let version = [number(1), number(2), number(3)];
    let fixed = dotted(&FIXED_IN);
    let suffix = py_strip(&caps[4]);
    // Git for Windows builds upstream git under its own suffix: the base version decides.
    if !suffix.is_empty() && !WINDOWS_RE.is_match(suffix) {
        return unknown(format!(
            "vendor build {}: cannot tell whether {CVE} is fixed (needs {fixed} or a backport)",
            repr(text)
        ));
    }
    if version >= FIXED_IN {
        return GitVersion {
            status: "ok",
            detail: format!("{CVE} is fixed in {fixed}"),
        };
    }
    if version[..2] == FIXED_IN[..2] {
        return GitVersion {
            status: "fail",
            detail: format!(
                "{text}: {} is vulnerable to {CVE} (fixed in {fixed})",
                dotted(&version)
            ),
        };
    }
    unknown(format!(
        "unknown backport: {} is an older line than {fixed}; check your distribution for a {CVE} fix",
        dotted(&version)
    ))
}

fn on_path(name: &str) -> bool {
    find_on_path(name).is_some()
}

/// The executable extensions Windows tries when `PATHEXT` is unset.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// The extensions of a `PATHEXT` value, each with its dot; the default list when unset or empty.
fn pathext_list(pathext: Option<&str>) -> Vec<String> {
    let parse = |text: &str| -> Vec<String> {
        text.split(';')
            .filter(|ext| ext.starts_with('.'))
            .map(str::to_owned)
            .collect()
    };
    let list = parse(pathext.unwrap_or_default());
    if list.is_empty() {
        parse(DEFAULT_PATHEXT)
    } else {
        list
    }
}

/// The files `name` can be in each `path` directory, in lookup order. An empty `exts` is the
/// literal name (Unix); otherwise `name` plus each extension, and `name` itself when it already
/// ends in one, as `cmd` resolves a bare `ocx` to `ocx.exe` and never to a file named `ocx`.
fn path_candidates(path: &std::ffi::OsStr, exts: &[String], name: &str) -> Vec<PathBuf> {
    let lower = name.to_ascii_lowercase();
    std::env::split_paths(path)
        .flat_map(|dir| {
            if exts.is_empty() {
                return vec![dir.join(name)];
            }
            let literal = exts
                .iter()
                .any(|ext| lower.ends_with(&ext.to_ascii_lowercase()))
                .then(|| dir.join(name));
            literal
                .into_iter()
                .chain(exts.iter().map(|ext| dir.join(format!("{name}{ext}"))))
                .collect()
        })
        .collect()
}

/// The first executable `name` on `PATH`; on Windows also `name` plus each `PATHEXT` extension.
pub(super) fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts = if cfg!(windows) {
        pathext_list(std::env::var("PATHEXT").ok().as_deref())
    } else {
        Vec::new()
    };
    path_candidates(&path, &exts, name)
        .into_iter()
        .find(|file| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                file.is_file()
            }
        })
}

fn excluded(files: &[SettingsFile]) -> bool {
    let want = format!("{} *", invocation::prefix());
    files.iter().any(|f| {
        f.object("sandbox")
            .and_then(|sb| sb.get("excludedCommands"))
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|e| e.as_str() == Some(want.as_str())))
    })
}

pub(super) fn sandbox(files: &[SettingsFile]) -> Check {
    let linux = cfg!(target_os = "linux");
    for f in files {
        if let Some(error) = &f.error {
            return Check::new(
                "sandbox",
                "unknown",
                format!("cannot read {}: {error}", f.path.display()),
            );
        }
        let Some(enabled) = f
            .object("sandbox")
            .and_then(|sb| sb.get("enabled"))
            .and_then(Value::as_bool)
        else {
            continue;
        };
        let bwrap = match (linux, on_path("bwrap")) {
            (false, _) => "n/a",
            (true, true) => "on PATH",
            (true, false) => "not on PATH",
        };
        let detail = format!(
            "sandbox.enabled is {enabled} in {}; bwrap: {bwrap}",
            f.path.display()
        );
        if !enabled {
            return Check::new("sandbox", "warn", detail);
        }
        let mut parts = vec![detail];
        if linux && bwrap != "on PATH" {
            parts.push("Claude Code cannot start the sandbox here and runs unsandboxed unless failIfUnavailable is set".to_owned());
        }
        if !excluded(files) {
            parts.push(format!(
                "git writes under .git/worktrees fail inside the sandbox; the spine must run outside it: add \"excludedCommands\": [\"{} *\"] to sandbox",
                invocation::prefix()
            ));
        }
        let status = if parts.len() > 1 { "warn" } else { "ok" };
        return Check::new("sandbox", status, parts.join("; "));
    }
    Check::new(
        "sandbox",
        "unknown",
        "not discoverable: no settings file sets sandbox.enabled",
    )
}

pub(super) fn git_version() -> Check {
    let ran = proc::run(
        &["git", "--version"],
        None,
        EnvFilter {
            remove: &[],
            set: &[("LC_ALL", "C")],
        },
        None,
        Duration::from_secs(30),
    );
    if !ran.present || ran.timed_out {
        return Check::new("git-version", "fail", "git is not runnable");
    }
    if ran.code != 0 {
        return Check::new(
            "git-version",
            "fail",
            format!("git --version exited {}", ran.code),
        );
    }
    let found = git_version_status(&ran.stdout);
    Check::new("git-version", found.status, found.detail)
}

pub(super) fn forge_merge(root: &Path) -> Check {
    let det = forge::detect(root, None);
    if det.forge == forge::Kind::None {
        return Check::new(
            "forge-merge",
            "unknown",
            "no forge detected: the merge control cannot be checked",
        );
    }
    let merge = forge::reads::can_merge(root, &det);
    let detail = merge.get("detail").and_then(Value::as_str).unwrap_or("");
    match merge.get("value").and_then(Value::as_str) {
        Some("no") => Check::new(
            "forge-merge",
            "ok",
            format!("the login cannot merge: the forge-side control holds. {detail}"),
        ),
        Some("yes") => Check::new(
            "forge-merge",
            "warn",
            format!("the login can merge: protect the trunk on the forge. {detail}"),
        ),
        _ => Check::new(
            "forge-merge",
            "unknown",
            format!("cannot tell whether the login can merge. {detail}"),
        ),
    }
}

pub(super) fn allow_rule_check(files: &[SettingsFile]) -> Check {
    let rule = allow_rule();
    if files.iter().any(|f| allow(f).contains(&rule)) {
        Check::new("allow-rule", "ok", "present in permissions.allow")
    } else {
        Check::new(
            "allow-rule",
            "warn",
            format!("missing from permissions.allow: {rule}"),
        )
    }
}

/// The unattended permissions missing from every file, and the check on them.
pub(super) fn unattended(files: &[SettingsFile]) -> (Check, Vec<&'static str>) {
    let present = files
        .iter()
        .any(|f| allow(f).iter().any(|a| a == UNATTENDED));
    let missing = if present { vec![] } else { vec![UNATTENDED] };
    let note = "an unattended run also needs allow rules for the project's own test and build commands, which doctor cannot know";
    let lead = if missing.is_empty() {
        "all present".to_owned()
    } else {
        format!("missing from permissions.allow: {}", missing.join(", "))
    };
    let status = if missing.is_empty() { "ok" } else { "warn" };
    (
        Check::new("unattended", status, format!("{lead}; {note}")),
        missing,
    )
}

/// `Some(true)` ignored, `Some(false)` not, `None` when git could not decide.
fn ignored(root: &Path, rel: &str) -> Option<bool> {
    match git::run(root, &["check-ignore", "-q", rel]).code {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

fn ignore_source(root: &Path, rel: &str) -> String {
    let out = git::run(root, &["check-ignore", "-v", rel]);
    if out.success() && !py_strip(&out.stdout).is_empty() {
        py_strip(out.stdout.split('\t').next().unwrap_or("")).to_owned()
    } else {
        "unknown source".to_owned()
    }
}

/// The project root (the directory holding `.agents/memory/hex.md`) and that file.
fn project(root: &Path) -> (std::path::PathBuf, Option<std::path::PathBuf>) {
    match find_memory(root) {
        Some(mem) => (
            mem.ancestors()
                .nth(3)
                .map_or_else(|| root.to_path_buf(), Path::to_path_buf),
            Some(mem),
        ),
        None => (root.to_path_buf(), None),
    }
}

pub(super) fn ignore_local(root: &Path) -> Check {
    let (root, mem) = project(root);
    let hs = homes(mem.as_deref());
    let mut probes = vec![("worktree home", format!("{}/{PROBE}", hs.worktrees.path))];
    if root.join(&hs.retro.path).is_dir() {
        probes.push((
            "retro inbox",
            format!("{}/inbox/{PROBE}.json", hs.retro.path),
        ));
    }
    let res: Vec<_> = probes
        .iter()
        .map(|(n, rel)| (*n, ignored(&root, rel)))
        .collect();
    let bad: Vec<String> = probes
        .iter()
        .zip(&res)
        .filter(|(_, (_, v))| *v == Some(false))
        .map(|((n, rel), _)| {
            format!(
                "{n} ({}/)",
                rel.rsplit_once('/').map_or(rel.as_str(), |h| h.0)
            )
        })
        .collect();
    let unk: Vec<&str> = res
        .iter()
        .filter(|(_, v)| v.is_none())
        .map(|(n, _)| *n)
        .collect();
    if !bad.is_empty() {
        return Check::new(
            "ignore-local",
            "warn",
            format!(
                "not ignored: {}. Add the ignore line (memory.md > Version control)",
                bad.join(", ")
            ),
        );
    }
    if !unk.is_empty() {
        return Check::new(
            "ignore-local",
            "unknown",
            format!("git could not decide for: {}", unk.join(", ")),
        );
    }
    let names: Vec<&str> = res.iter().map(|(n, _)| *n).collect();
    Check::new(
        "ignore-local",
        "ok",
        format!("ignored: {}", names.join(", ")),
    )
}

fn versioned_probes(hs: &Homes) -> Vec<(String, String)> {
    let mut probes: Vec<(String, String)> = Vec::new();
    let mut add = |path: String, name: String| {
        if !probes.iter().any(|(p, _)| *p == path) {
            probes.push((path, name));
        }
    };
    add(
        format!(".agents/memory/{PROBE}.md"),
        "hex.md directory".to_owned(),
    );
    for (name, home) in [
        ("plans", &hs.plans),
        ("adrs", &hs.adrs),
        ("research", &hs.research),
        ("discussions", &hs.discussions),
        ("goals", &hs.goals),
        ("specs", &hs.specs),
    ] {
        add(format!("{}/{PROBE}.md", home.path), format!("{name} home"));
    }
    add(
        format!("{}/ledger/{PROBE}.json", hs.retro.path),
        "retro ledger".to_owned(),
    );
    for dir in FIXED_VERSIONED {
        add(format!("{dir}/{PROBE}.md"), format!("{dir}/"));
    }
    probes
}

pub(super) fn ignore_versioned(root: &Path) -> Check {
    let (root, mem) = project(root);
    let probes = versioned_probes(&homes(mem.as_deref()));
    let (mut hits, mut unk) = (Vec::new(), Vec::new());
    for (rel, name) in &probes {
        match ignored(&root, rel) {
            Some(true) => hits.push(format!("{name} ({})", ignore_source(&root, rel))),
            None => unk.push(name.as_str()),
            Some(false) => {}
        }
    }
    if !hits.is_empty() {
        return Check::new(
            "ignore-versioned",
            "warn",
            format!(
                "versioned home ignored: {}. Delete or narrow the line, never add an un-ignore",
                hits.join("; ")
            ),
        );
    }
    if !unk.is_empty() {
        return Check::new(
            "ignore-versioned",
            "unknown",
            format!("git could not decide for: {}", unk.join(", ")),
        );
    }
    Check::new(
        "ignore-versioned",
        "ok",
        format!("no versioned home is ignored ({} probes)", probes.len()),
    )
}

fn pointer_paths(value: &str) -> Vec<String> {
    TICK_RE
        .captures_iter(value)
        .map(|c| c[1].split('#').next().unwrap_or("").to_owned())
        .filter(|tok| {
            !tok.is_empty()
                && (tok.contains('/') || tok.as_bytes().ends_with(b".md"))
                && !SLASH_COMMAND_RE.is_match(tok)
                && !NOT_A_PATH_RE.is_match(tok)
        })
        .collect()
}

pub(super) fn pointers_check(root: &Path) -> Check {
    let (root, mem) = project(root);
    let Some(mem) = mem else {
        return Check::new("pointers", "ok", "no hex.md: nothing to check");
    };
    let mut missing = Vec::new();
    // Transient: the worktrees row exists only while an execution runs.
    for p in pointers(Some(&mem)).iter().filter(|p| p.key != "worktrees") {
        for tok in pointer_paths(&p.value) {
            if !root.join(&tok).exists() {
                missing.push(format!("{} (hex.md line {}): {tok}", p.label, p.line));
            }
        }
    }
    if missing.is_empty() {
        Check::new("pointers", "ok", "every pointer path resolves")
    } else {
        Check::new(
            "pointers",
            "warn",
            format!("pointer target missing: {}", missing.join("; ")),
        )
    }
}

/// The `(found, text)` of a skill name: where its directory sits, else the not-found note.
fn skill_state(root: &Path, name: &str) -> (bool, String) {
    if SKILL_NAME_RE.is_match(name) && name != "." && name != ".." {
        for (base, label) in [
            (root.to_path_buf(), ".claude/skills/"),
            (home_dir(), "~/.claude/skills/"),
        ] {
            if base.join(".claude").join("skills").join(name).is_dir() {
                return (true, format!("{name} (found under {label})"));
            }
        }
    }
    (
        false,
        format!("{name} (not found on disk (it may be a client built-in))"),
    )
}

fn text_or_empty(value: Option<&Value>) -> String {
    match value.and_then(Value::as_str) {
        Some(text) if !text.is_empty() => text.to_owned(),
        _ => "(empty)".to_owned(),
    }
}

/// The resolved value of a `config resolve` key, from its JSON form.
fn resolved_value(resolved: &Map<String, Value>, key: &str) -> Value {
    resolved
        .get("values")
        .and_then(|v| v.get(key))
        .and_then(|e| e.get("value"))
        .cloned()
        .unwrap_or(Value::Null)
}

pub(super) fn finder(root: &Path, resolved: &Map<String, Value>) -> Check {
    let value = resolved_value(resolved, "finder");
    let Some(map) = value.as_object().filter(|m| !m.is_empty()) else {
        return Check::new("finder", "ok", "none: no finder configured, the panel runs");
    };
    let skill = map.get("skill").and_then(Value::as_str).unwrap_or("");
    let (found, text) = skill_state(root, skill);
    Check::new(
        "finder",
        if found { "ok" } else { "warn" },
        format!(
            "{text}; high: {}; xhigh: {}",
            text_or_empty(map.get("high")),
            text_or_empty(map.get("xhigh"))
        ),
    )
}

pub(super) fn adversary(root: &Path, resolved: &Map<String, Value>) -> Check {
    let names: Vec<String> = match resolved_value(resolved, "adversary") {
        Value::String(s) if s == "none" => return Check::new("adversary", "ok", "none"),
        Value::String(s) => vec![s],
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => {
            return Check::new(
                "adversary",
                "ok",
                "unset: the adversary contract's per-tier default applies",
            );
        }
    };
    let states: Vec<_> = names.iter().map(|n| skill_state(root, n)).collect();
    let listing: Vec<String> = states
        .iter()
        .enumerate()
        .map(|(i, (_, t))| format!("{}. {t}", i + 1))
        .collect();
    Check::new(
        "adversary",
        if states.iter().all(|(f, _)| *f) {
            "ok"
        } else {
            "warn"
        },
        format!("in fallback order below tier max: {}", listing.join("; ")),
    )
}

pub(super) fn driver(root: &Path) -> Check {
    use super::fix::{DRIVER_REL, driver_source, sha_differs};
    let Some(src) = driver_source() else {
        return Check::new("driver", "unknown", "no driver ships in this hex-core");
    };
    let dest = root.join(DRIVER_REL);
    if !dest.is_file() {
        return Check::new(
            "driver",
            "warn",
            format!(
                "{DRIVER_REL} is missing: run `{} doctor --fix`",
                invocation::prefix()
            ),
        );
    }
    if sha_differs(src, &dest) {
        return Check::new(
            "driver",
            "warn",
            format!(
                "{DRIVER_REL} is stale (differs from the shipped driver): run `{} doctor --fix`",
                invocation::prefix()
            ),
        );
    }
    Check::new(
        "driver",
        "ok",
        format!("{DRIVER_REL} matches the shipped driver"),
    )
}

fn matches_bash(matcher: Option<&Value>) -> bool {
    let Some(Value::String(m)) = matcher else {
        return true;
    };
    if m.is_empty() || m == "*" || m.split('|').any(|alt| alt == "Bash") {
        return true;
    }
    Regex::new(&format!(r"\A(?:{m})\z")).is_ok_and(|r| r.is_match("Bash"))
}

/// Python's `str(value)` for the JSON scalars a hook command can be.
fn py_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "None".to_owned(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
        other => other.to_string(),
    }
}

pub(super) fn rewrite_hook(files: &[SettingsFile]) -> Check {
    let mut found = Vec::new();
    for f in files {
        let groups = f
            .object("hooks")
            .and_then(|h| h.get("PreToolUse"))
            .and_then(Value::as_array);
        for group in groups.into_iter().flatten().filter_map(Value::as_object) {
            if !matches_bash(group.get("matcher")) || group.contains_key(MANAGED) {
                continue;
            }
            let inner = group.get("hooks").and_then(Value::as_array);
            for hook in inner.into_iter().flatten().filter_map(Value::as_object) {
                if hook.contains_key(MANAGED) {
                    continue;
                }
                let cmd = py_text(
                    hook.get("command")
                        .or_else(|| hook.get("type"))
                        .unwrap_or(&json!("")),
                );
                let shown = if cmd.chars().count() <= 80 {
                    cmd
                } else {
                    format!("{}...", cmd.chars().take(77).collect::<String>())
                };
                found.push(format!("{}: {shown}", f.path.display()));
            }
        }
    }
    if found.is_empty() {
        return Check::new(
            "rewrite-hook",
            "ok",
            "no unmanaged PreToolUse hook covers Bash",
        );
    }
    Check::new(
        "rewrite-hook",
        "warn",
        format!(
            "a PreToolUse hook not managed by grim covers Bash ({}): if it rewrites commands, permission rules must name the rewritten form",
            found.join("; ")
        ),
    )
}

pub(super) fn guard(guard: &Guard) -> Check {
    Check::new(
        "guard",
        if guard.armed { "ok" } else { "unknown" },
        guard.detail.clone(),
    )
}

/// Seconds a console server may run before silent hooks are a finding.
const HOOK_GRACE: i64 = 120;

/// How long a connect to a console port may take before the server counts as unreachable.
const CONNECT: Duration = Duration::from_millis(500);

/// True when `server` started `HOOK_GRACE` seconds or more before `now` (Unix seconds).
fn past_grace(server: &Registration, now: i64) -> bool {
    server
        .started
        .parse::<jiff::Timestamp>()
        .is_ok_and(|started| now - started.as_second() >= HOOK_GRACE)
}

/// True when something accepts a connection on the console port. No request is sent.
fn reachable(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, CONNECT).is_ok()
}

/// True when the hooks of an old `server` are not reaching it. `/healthz` and
/// its `last_hook_seen` need the page's cookie, which `doctor` never holds; the
/// registration gains its session id from the first hook call that takes the
/// session lock, so a null id is the file-level signal (a server running unbound
/// reads as silent), and a server nobody can connect to hears no hook either.
fn hooks_silent(server: &Registration, now: i64, up: impl FnOnce(u16) -> bool) -> bool {
    past_grace(server, now) && (server.session_id.is_none() || !up(server.port))
}

/// One `console` row per live console server of the project whose hooks never fired.
pub(super) fn console_hooks(root: &Path) -> Vec<Check> {
    let Ok(common_dir) = paths::common_dir(root) else {
        return Vec::new();
    };
    let now = jiff::Timestamp::now().as_second();
    live_registrations(&common_dir)
        .iter()
        .filter(|server| hooks_silent(server, now, reachable))
        .map(|server| {
            Check::new(
                "console",
                "warn",
                format!(
                    "console hooks not firing: server {} (port {}) saw no hook call {HOOK_GRACE} s after start; check that the client loaded the hex-console hooks",
                    server.server_id, server.port
                ),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(session_id: Option<&str>, started: &str) -> Registration {
        serde_json::from_value(json!({
            "schema_version": 1, "server_id": "srv", "epoch": "01JXXXXXXXXXXXXXXXXXXXXXXX",
            "pid": 1, "ancestry": [], "port": 4242, "hook_secret": "s",
            "worktree": "/w", "common_dir": "/c", "session_id": session_id,
            "started": started, "api": {"ws": 1, "hook": 1, "gate": 1}
        }))
        .expect("registration")
    }

    fn candidates(path: &[&str], pathext: Option<&str>, name: &str, windows: bool) -> Vec<String> {
        let joined = std::env::join_paths(path).expect("join");
        let exts = if windows {
            pathext_list(pathext)
        } else {
            Vec::new()
        };
        path_candidates(&joined, &exts, name)
            .iter()
            .map(|p| p.file_name().expect("name").to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_windows_lookup_tries_the_pathext_extensions_never_the_bare_name() {
        let got = candidates(&["a", "b"], Some(".EXE;.CMD"), "ocx", true);
        assert_eq!(got, ["ocx.EXE", "ocx.CMD", "ocx.EXE", "ocx.CMD"]);
        let default = candidates(&["a"], None, "ocx", true);
        assert_eq!(default, ["ocx.COM", "ocx.EXE", "ocx.BAT", "ocx.CMD"]);
        assert_eq!(
            candidates(&["a"], Some(";nonsense;"), "ocx", true),
            default,
            "a PATHEXT with no extension falls back to the default"
        );
        assert_eq!(candidates(&["a"], None, "ocx.exe", true)[0], "ocx.exe");
    }

    #[test]
    fn a_unix_lookup_tries_the_literal_name_only() {
        assert_eq!(
            candidates(&["a", "b"], Some(".EXE"), "ocx", false),
            ["ocx", "ocx"]
        );
    }

    #[test]
    fn hooks_are_silent_only_for_an_old_server_without_a_session() {
        let started = "2026-12-05T10:00:00Z";
        let at = started
            .parse::<jiff::Timestamp>()
            .expect("time")
            .as_second();
        let silent = |session: Option<&str>, started: &str, now: i64, up: bool| {
            hooks_silent(&server(session, started), now, |_| up)
        };
        assert!(
            !silent(None, started, at + 119, true),
            "119 s is inside the grace"
        );
        assert!(silent(None, started, at + 120, true), "120 s is the limit");
        assert!(
            !silent(Some("sess"), started, at + 600, true),
            "a hook named the session"
        );
        assert!(
            silent(Some("sess"), started, at + 600, false),
            "nothing listens"
        );
        assert!(
            !silent(Some("sess"), started, at + 119, false),
            "young and down is no finding"
        );
        assert!(
            !silent(None, "not a time", at + 600, false),
            "an unreadable start is no finding"
        );
    }

    #[test]
    fn a_listening_port_is_reachable_and_a_closed_one_is_not() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let open = listener.local_addr().expect("addr").port();
        assert!(reachable(open));
        drop(listener);
        assert!(!reachable(open));
    }

    #[test]
    fn the_git_version_table_matches_the_spine() {
        for (text, status) in [
            ("git version 2.56.1", "ok"),
            ("git version 2.57.0", "ok"),
            ("git version 3.0.0", "ok"),
            ("git version 2.56.1\n", "ok"),
            ("git version 2.56.0", "fail"),
            ("git version 2.55.4", "unknown"),
            ("git version 2.39.5 (Apple Git-154)", "unknown"),
            ("git version 2.57.0.windows.1", "ok"),
            ("git version 2.56.0.windows.1", "fail"),
            ("git version 2.56", "unknown"),
            ("", "unknown"),
        ] {
            assert_eq!(git_version_status(text).status, status, "{text:?}");
        }
        assert_eq!(git_version_status("junk").detail, "cannot parse 'junk'");
    }

    #[test]
    fn a_pointer_value_yields_only_path_tokens() {
        let value =
            "`docs/plans/` and `/hex-discuss` and `a b/c` and `x.md#top` and `*.md` and `word`";
        assert_eq!(pointer_paths(value), ["docs/plans/", "x.md"]);
    }
}
