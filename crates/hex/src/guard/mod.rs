//! `hex guard`: the `PreToolUse` and Stop hook; reads the hook envelope on stdin.
//!
//! The answer is one JSON line on stdout or nothing, and the exit code is 0 on
//! every path the guard controls. A panic before the hex-project test prints
//! nothing; after it, `PreToolUse` gets a deny naming the failure and Stop gets
//! nothing.
//!
//! Rules A to G are the ported family of `guard.py`. Rule H, the decision queue,
//! sits beside them with no Python twin: see `queue.rs`. So does rule I, the
//! gate daemon: see `gate.rs`, and rule J, container commands: see `containers.rs`.

// A hook answers on stdout once, through `Outcome::Raw`; a stray print would corrupt it.
#![deny(clippy::print_stdout)]

mod bash;
mod bounded;
mod console;
mod containers;
mod forge;
mod gate;
mod gitargs;
mod lenient;
mod locks;
mod queue;
mod repo;
mod script;
mod segments;

use std::any::Any;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::py::{py_strip, resolve, splitlines};
use crate::state::memory::find_memory;
use bounded::{BUDGET, Budget, Session, Watchdog};
pub(crate) use console::live_registrations;

/// Tools whose `PreToolUse` call edits a file.
const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
/// Tools whose `PreToolUse` call reads files; only the console rules look at them.
const READ_TOOLS: [&str; 3] = ["Read", "Grep", "Glob"];

/// Arguments of `hex guard`: none, the envelope arrives on stdin.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {}

/// Why a decision could not be made: a bound exceeded, a state file unreadable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Failure(String);

impl Failure {
    pub(super) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How hard an answer blocks: `ask` leaves the call to the client's prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Deny,
    Ask,
}

/// The one answer the guard prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Decision {
    pub(super) kind: Kind,
    pub(super) reason: String,
}

impl Decision {
    pub(super) fn deny(reason: impl Into<String>) -> Self {
        Self {
            kind: Kind::Deny,
            reason: reason.into(),
        }
    }

    /// Python's `json.dumps({"decision": ..., "reason": ...})`: `, ` and `: `
    /// separators, every non-ASCII character escaped as UTF-16 units.
    fn dumps(&self) -> String {
        let kind = match self.kind {
            Kind::Deny => "deny",
            Kind::Ask => "ask",
        };
        crate::py::json_dumps(
            &serde_json::json!({"decision": kind, "reason": self.reason}),
            None,
        )
    }
}

/// What a decision is made about, once the hex-project test has passed.
pub(super) struct Context<'a> {
    /// The whole envelope.
    pub(super) envelope: &'a Map<String, Value>,
    /// The envelope `cwd`, a non-empty string.
    pub(super) cwd: &'a str,
    /// The project's `.agents/memory/hex.md`.
    pub(super) memory: PathBuf,
    /// The directory holding `.agents/`.
    pub(super) root: PathBuf,
    /// The time left for the whole decision.
    pub(super) budget: Budget,
}

/// The tool call under decision.
pub(super) enum Call<'a> {
    /// A Stop event.
    Stop,
    /// A `Bash` call with its command text and the envelope `client`.
    Bash {
        command: &'a str,
        client: Option<&'a str>,
    },
    /// An edit tool with its target resolved against `cwd`, symlinks followed.
    Edit { target: PathBuf },
    /// `Read`, `Grep` or `Glob`: the paths and glob text the call reaches, as text.
    Look { texts: Vec<String> },
    /// `WebFetch` with its URL.
    Fetch { url: &'a str },
    /// A browser-automation tool of an MCP server, with its input.
    Mcp {
        name: &'a str,
        input: Option<&'a Value>,
    },
}

/// The hex-project test (rule A): `None` for every call the guard has no opinion on.
fn gate<'a>(
    envelope: &'a Map<String, Value>,
    find: &impl Fn(&Path) -> Option<PathBuf>,
) -> Option<(bool, &'a str, PathBuf, PathBuf)> {
    let event = envelope.get("event").and_then(Value::as_str);
    let tool = envelope.get("tool").and_then(Value::as_object);
    let name = tool.and_then(|t| t.get("name")).and_then(Value::as_str);
    let stop = event == Some("Stop");
    let edits_or_runs = event == Some("PreToolUse")
        && name.is_some_and(|n| {
            n == "Bash"
                || n == "WebFetch"
                || EDIT_TOOLS.contains(&n)
                || READ_TOOLS.contains(&n)
                || gate::armed(n)
        });
    if !(stop || edits_or_runs) {
        return None;
    }
    let cwd = envelope
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())?;
    let memory = find(Path::new(cwd))?;
    let root = memory.ancestors().nth(3)?.to_path_buf();
    Some((stop, cwd, memory, root))
}

/// Picks the call out of the envelope and hands it to `rules`.
fn route<R>(ctx: &Context<'_>, stop: bool, rules: &R) -> Result<Option<Decision>, Failure>
where
    R: Fn(&Context<'_>, &Call<'_>) -> Result<Option<Decision>, Failure>,
{
    if stop {
        return rules(ctx, &Call::Stop);
    }
    let tool = ctx.envelope.get("tool").and_then(Value::as_object);
    let name = tool
        .and_then(|t| t.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let input = tool.and_then(|t| t.get("input")).and_then(Value::as_object);
    let field = |key: &str| input.and_then(|i| i.get(key)).and_then(Value::as_str);
    if name == "Bash" {
        let Some(command) = field("command") else {
            return Ok(None);
        };
        let client = ctx.envelope.get("client").and_then(Value::as_str);
        return rules(ctx, &Call::Bash { command, client });
    }
    if name == "WebFetch" {
        let Some(url) = field("url") else {
            return Ok(None);
        };
        return rules(ctx, &Call::Fetch { url });
    }
    if gate::armed(name) {
        let input = tool.and_then(|t| t.get("input"));
        return rules(ctx, &Call::Mcp { name, input });
    }
    if READ_TOOLS.contains(&name) {
        // `Grep` and `Glob` search `path`, or the cwd without one; `Glob` also takes a pattern.
        let given = field(if name == "Read" { "file_path" } else { "path" })
            .filter(|path| !path.is_empty());
        if name == "Read" && given.is_none() {
            return Ok(None);
        }
        let given = given.unwrap_or_default();
        if given.contains('\0') {
            return Err(Failure::new("embedded null byte"));
        }
        let base = resolve(&Path::new(ctx.cwd).join(given))
            .to_string_lossy()
            .into_owned();
        let mut texts = vec![base.clone()];
        // ripgrep's `--glob` overrides hidden-file filtering, so the `Grep` glob reaches `.git` too.
        let pattern = field(match name {
            "Glob" => "pattern",
            "Grep" => "glob",
            _ => "",
        })
        .filter(|pattern| !pattern.is_empty());
        if let Some(pattern) = pattern {
            texts.push(format!("{base}/{pattern}"));
            texts.push(pattern.to_owned());
        }
        return rules(ctx, &Call::Look { texts });
    }
    let key = if name == "NotebookEdit" {
        "notebook_path"
    } else {
        "file_path"
    };
    let Some(path) = field(key).filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    if path.contains('\0') {
        return Err(Failure::new("embedded null byte"));
    }
    let target = resolve(&Path::new(ctx.cwd).join(path));
    rules(ctx, &Call::Edit { target })
}

/// The text of a caught panic payload.
fn panic_text(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

/// The deny for a failed `PreToolUse` decision, nothing for Stop.
fn failed(stop: bool, message: &str) -> Option<Decision> {
    if stop {
        return None;
    }
    let first = splitlines(message).first().copied().map_or("", py_strip);
    let line: String = first.chars().take(200).collect();
    let line = if line.is_empty() { "error" } else { &line };
    Some(Decision::deny(format!("hex-guard failed: {line}")))
}

/// The watchdog of this process's one decision, set by [`run`] and told what the call is by [`decide`].
static WATCH: OnceLock<Watchdog> = OnceLock::new();

/// The answer to one envelope, or `None` for "print nothing". Never panics and never fails.
fn decide<F, R>(envelope: &Map<String, Value>, find: F, rules: R) -> Option<Decision>
where
    F: Fn(&Path) -> Option<PathBuf>,
    R: Fn(&Context<'_>, &Call<'_>) -> Result<Option<Decision>, Failure>,
{
    let budget = Budget::new(BUDGET);
    // Nothing before the project test may escape as an opinion, a panic included.
    let (stop, cwd, memory, root) =
        catch_unwind(AssertUnwindSafe(|| gate(envelope, &find))).ok()??;
    if let Some(watch) = WATCH.get() {
        watch.call(stop);
    }
    bounded::stall();
    let ctx = Context {
        envelope,
        cwd,
        memory,
        root,
        budget,
    };
    match catch_unwind(AssertUnwindSafe(|| route(&ctx, stop, &rules))) {
        Ok(Ok(answer)) => answer,
        Ok(Err(failure)) => failed(stop, &failure.to_string()),
        Err(payload) => failed(stop, &panic_text(payload.as_ref())),
    }
}

/// The stdout text for the envelope `text`: one JSON line, or nothing when the
/// text is not a JSON object (as Python's `json.loads` reads it) or the guard has no opinion.
fn answer<F, R>(text: &str, find: F, rules: R) -> String
where
    F: Fn(&Path) -> Option<PathBuf>,
    R: Fn(&Context<'_>, &Call<'_>) -> Result<Option<Decision>, Failure>,
{
    let Ok(Value::Object(envelope)) = serde_json::from_str::<Value>(&lenient::python_json(text))
    else {
        return String::new();
    };
    decide(&envelope, find, rules).map_or_else(String::new, |d| d.dumps() + "\n")
}

/// Rules C to G and the console rules for one call, every git call bounded by the decision's budget.
fn rules(ctx: &Context<'_>, call: &Call<'_>) -> Result<Option<Decision>, Failure> {
    let session = Session::new(ctx.budget);
    match call {
        Call::Stop => locks::stop(ctx, &session),
        Call::Bash { command, client } => {
            if let Some(decision) = console::bash(&session, ctx, command)? {
                return Ok(Some(decision));
            }
            match bash::bash(&session, ctx.cwd, command, *client)? {
                Some(decision) if decision.kind == Kind::Deny => Ok(Some(decision)),
                other => match queue::bash(&session, ctx, command)? {
                    Some(decision) => Ok(Some(decision)),
                    None => Ok(gate::bash(&session, ctx, command)?
                        .or_else(|| containers::bash(command))
                        .or(other)),
                },
            }
        }
        Call::Look { texts } => Ok(texts
            .iter()
            .find_map(|text| console::path(text))
            .or_else(|| gate::look(ctx, texts))),
        Call::Fetch { url } => match console::port(&session, ctx, url)? {
            Some(decision) => Ok(Some(decision)),
            None => Ok(gate::fetch(url)),
        },
        Call::Mcp { name, input } => Ok(gate::mcp(name, *input)),
        Call::Edit { target } => {
            if let Some(decision) = console::path(&target.to_string_lossy()) {
                return Ok(Some(decision));
            }
            let mut hits = locks::discussion_lock(ctx, &session, target)?;
            hits.extend(locks::goal_edit(ctx, &session, target)?);
            match bash::answer(&hits) {
                Some(decision) if decision.kind == Kind::Deny => Ok(Some(decision)),
                other => match queue::edit(&session, ctx, target)? {
                    Some(decision) => Ok(Some(decision)),
                    None => Ok(gate::edit(&session, ctx, target)?.or(other)),
                },
            }
        }
    }
}

/// Runs `hex guard`.
pub(crate) fn run(ctx: &Ctx, _args: &Args) -> Outcome {
    let watch = Watchdog::start(bounded::deadline());
    let _first = WATCH.set(watch.clone());
    // Unreadable or non-UTF-8 stdin is an envelope that is not JSON: no opinion.
    let stdout = ctx
        .read_stdin()
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map_or_else(String::new, |text| answer(&text, find_memory, rules));
    watch.finish();
    Outcome::Raw { stdout, code: 0 }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        let memory = dir.path().join(".agents/memory");
        std::fs::create_dir_all(&memory).expect("mkdir");
        std::fs::write(memory.join("hex.md"), "# hex\n").expect("write");
        dir
    }

    fn object(value: &Value) -> &Map<String, Value> {
        value.as_object().expect("object")
    }

    fn bash(cwd: &Path, command: &Value) -> Value {
        json!({"event": "PreToolUse", "cwd": cwd, "client": "claude",
               "tool": {"name": "Bash", "input": {"command": command}}})
    }

    fn edit(cwd: &Path, name: &str, input: &Value) -> Value {
        json!({"event": "PreToolUse", "cwd": cwd, "tool": {"name": name, "input": input}})
    }

    fn stop(cwd: &Path) -> Value {
        json!({"event": "Stop", "cwd": cwd})
    }

    /// The call every decision reaches the rules with, rendered for assertions.
    fn seen(envelope: &Value) -> Option<String> {
        let log = std::sync::Mutex::new(None);
        let nothing = decide(
            object(envelope),
            find_memory,
            |_: &Context<'_>, call: &Call<'_>| {
                *log.lock().expect("lock") = Some(match call {
                    Call::Stop => "stop".to_owned(),
                    Call::Bash { command, client } => format!("bash {command} {client:?}"),
                    Call::Edit { target } => format!("edit {}", target.display()),
                    Call::Look { texts } => format!("look {}", texts.join(" | ")),
                    Call::Fetch { url } => format!("fetch {url}"),
                    Call::Mcp { name, input } => format!("mcp {name} {input:?}"),
                });
                Ok(None)
            },
        );
        assert_eq!(nothing, None);
        log.into_inner().expect("lock")
    }

    fn deciding(
        envelope: &Value,
        rules: fn(&Context<'_>, &Call<'_>) -> Result<Option<Decision>, Failure>,
    ) -> Option<Decision> {
        decide(object(envelope), find_memory, rules)
    }

    #[test]
    fn a_stop_in_a_project_reaches_the_rules() {
        let dir = project();
        assert_eq!(seen(&stop(dir.path())).as_deref(), Some("stop"));
    }

    #[test]
    fn a_bash_command_reaches_the_rules_with_its_client() {
        let dir = project();
        let got = seen(&bash(dir.path(), &json!("git status")));
        assert_eq!(got.as_deref(), Some("bash git status Some(\"claude\")"));
    }

    #[test]
    fn a_missing_or_non_string_client_is_none() {
        let dir = project();
        let mut envelope = bash(dir.path(), &json!("ls"));
        envelope["client"] = json!(7);
        assert_eq!(seen(&envelope).as_deref(), Some("bash ls None"));
    }

    #[test]
    fn every_edit_tool_resolves_its_target_against_cwd() {
        let dir = project();
        let root = dir.path().canonicalize().expect("canonical");
        for name in ["Edit", "Write", "MultiEdit"] {
            let got = seen(&edit(
                dir.path(),
                name,
                &json!({"file_path": "src/../a.py"}),
            ));
            let want = format!("edit {}", root.join("a.py").display());
            assert_eq!(got, Some(want), "{name}");
        }
        let got = seen(&edit(
            dir.path(),
            "NotebookEdit",
            &json!({"notebook_path": "nb.ipynb", "file_path": "ignored.py"}),
        ));
        let want = format!("edit {}", root.join("nb.ipynb").display());
        assert_eq!(got, Some(want));
    }

    #[test]
    fn read_tools_and_web_fetch_reach_the_rules_with_what_they_name() {
        let dir = project();
        let root = dir.path().canonicalize().expect("canonical");
        let look = |name: &str, input: &Value| seen(&edit(dir.path(), name, input));
        let at = root.display();
        let src = root.join("src");
        let src = src.display();
        assert_eq!(
            look("Read", &json!({"file_path": "a/../b.md"})),
            Some(format!("look {}", root.join("b.md").display()))
        );
        assert_eq!(
            look("Grep", &json!({"pattern": "x"})),
            Some(format!("look {at}"))
        );
        assert_eq!(
            look("Grep", &json!({"pattern": "x", "path": "src"})),
            Some(format!("look {src}"))
        );
        assert_eq!(
            look("Glob", &json!({"pattern": "**/*.json", "path": "src"})),
            Some(format!("look {src} | {src}/**/*.json | **/*.json"))
        );
        assert_eq!(
            look(
                "WebFetch",
                &json!({"url": "https://example.com/", "prompt": "x"})
            ),
            Some("fetch https://example.com/".to_owned())
        );
        assert_eq!(look("Read", &json!({"file_path": ""})), None);
        assert_eq!(look("WebFetch", &json!({"prompt": "x"})), None);
    }

    #[test]
    fn an_absolute_edit_target_ignores_cwd() {
        let dir = project();
        let other = tempfile::tempdir().expect("tempdir");
        let target = other.path().join("hosts");
        let got = seen(&edit(
            dir.path(),
            "Edit",
            &json!({"file_path": target.to_string_lossy()}),
        ));
        assert_eq!(got, Some(format!("edit {}", resolve(&target).display())));
    }

    #[test]
    fn a_call_without_what_the_rules_need_gets_no_opinion() {
        let dir = project();
        for envelope in [
            bash(dir.path(), &json!(7)),
            json!({"event": "PreToolUse", "cwd": dir.path(), "tool": {"name": "Bash"}}),
            json!({"event": "PreToolUse", "cwd": dir.path(), "tool": {"name": "Bash", "input": []}}),
            edit(dir.path(), "Edit", &json!({})),
            edit(dir.path(), "Edit", &json!({"file_path": ""})),
            edit(dir.path(), "Edit", &json!({"file_path": 3})),
            edit(dir.path(), "NotebookEdit", &json!({"file_path": "a.py"})),
        ] {
            assert_eq!(seen(&envelope), None, "{envelope}");
        }
    }

    #[test]
    fn events_and_tools_the_guard_does_not_watch_get_no_opinion() {
        let dir = project();
        let tool = |event: &str, name: &str| json!({"event": event, "cwd": dir.path(), "tool": {"name": name, "input": {}}});
        for envelope in [
            tool("PreToolUse", "Read"),
            tool("PreToolUse", "WebFetch"),
            tool("PostToolUse", "Bash"),
            tool("SessionStart", "Edit"),
            json!({"event": "PreToolUse", "cwd": dir.path(), "tool": "Bash"}),
            json!({"event": "PreToolUse", "cwd": dir.path(), "tool": {"name": 7}}),
            json!({"event": 3, "cwd": dir.path()}),
            json!({}),
        ] {
            assert_eq!(seen(&envelope), None, "{envelope}");
        }
    }

    #[test]
    fn a_bad_cwd_or_no_project_gets_no_opinion_on_every_event() {
        let dir = project();
        let bare = tempfile::tempdir().expect("tempdir");
        for cwd in [
            json!(null),
            json!(5),
            json!(""),
            json!("/hex-guard-no-such-dir"),
        ] {
            let mut envelope = stop(dir.path());
            envelope["cwd"] = cwd;
            assert_eq!(seen(&envelope), None, "{envelope}");
        }
        let outside = bare.path().join("hex-guard-bare");
        std::fs::create_dir(&outside).expect("mkdir");
        let only_here = |start: &Path| {
            start
                .starts_with(dir.path())
                .then(|| dir.path().join(".agents/memory/hex.md"))
        };
        for envelope in [
            stop(&outside),
            bash(&outside, &json!("git commit")),
            edit(&outside, "Edit", &json!({"file_path": "a"})),
        ] {
            let got = decide(
                object(&envelope),
                only_here,
                |_: &Context<'_>, _: &Call<'_>| Ok(Some(Decision::deny("must not run"))),
            );
            assert_eq!(got, None, "{envelope}");
        }
    }

    #[test]
    fn the_root_is_the_directory_holding_the_agents_dir() {
        let dir = project();
        let root = std::sync::Mutex::new(PathBuf::new());
        let envelope = stop(dir.path());
        let _ = decide(
            object(&envelope),
            find_memory,
            |c: &Context<'_>, _: &Call<'_>| {
                *root.lock().expect("lock") = c.root.clone();
                assert!(c.memory.ends_with(".agents/memory/hex.md"));
                Ok(None)
            },
        );
        let want = dir.path().canonicalize().expect("canonical");
        assert_eq!(root.into_inner().expect("lock"), want);
    }

    #[test]
    fn a_decision_comes_back_whole() {
        let dir = project();
        let got = deciding(&bash(dir.path(), &json!("x")), |_, _| {
            Ok(Some(Decision {
                kind: Kind::Ask,
                reason: "why".to_owned(),
            }))
        });
        assert_eq!(
            got,
            Some(Decision {
                kind: Kind::Ask,
                reason: "why".to_owned()
            })
        );
    }

    #[test]
    fn an_error_denies_a_tool_call_and_is_silent_for_stop() {
        let dir = project();
        let fail = |_: &Context<'_>, _: &Call<'_>| Err(Failure::new("over the bound\nsecond line"));
        let got = decide(object(&bash(dir.path(), &json!("x"))), find_memory, fail);
        assert_eq!(
            got,
            Some(Decision::deny("hex-guard failed: over the bound"))
        );
        assert_eq!(decide(object(&stop(dir.path())), find_memory, fail), None);
    }

    #[test]
    fn a_panic_after_the_project_test_denies_a_tool_call_and_is_silent_for_stop() {
        let dir = project();
        let boom = |_: &Context<'_>, _: &Call<'_>| -> Result<Option<Decision>, Failure> {
            panic!("boom {}", 7)
        };
        let got = decide(object(&bash(dir.path(), &json!("x"))), find_memory, boom);
        assert_eq!(got, Some(Decision::deny("hex-guard failed: boom 7")));
        let got = decide(
            object(&edit(dir.path(), "Edit", &json!({"file_path": "a"}))),
            find_memory,
            |_: &Context<'_>, _: &Call<'_>| -> Result<Option<Decision>, Failure> {
                panic!("static message")
            },
        );
        assert_eq!(
            got,
            Some(Decision::deny("hex-guard failed: static message"))
        );
        assert_eq!(decide(object(&stop(dir.path())), find_memory, boom), None);
    }

    #[test]
    fn a_panic_before_the_project_test_prints_nothing() {
        let dir = project();
        let got = decide(
            object(&bash(dir.path(), &json!("x"))),
            |_: &Path| -> Option<PathBuf> { panic!("find failed") },
            |_: &Context<'_>, _: &Call<'_>| Ok(Some(Decision::deny("must not run"))),
        );
        assert_eq!(got, None);
    }

    #[test]
    fn the_failure_line_is_stripped_cut_to_200_and_never_empty() {
        let long = "é".repeat(300);
        let want = format!("hex-guard failed: {}", "é".repeat(200));
        assert_eq!(failed(false, &long), Some(Decision::deny(want)));
        assert_eq!(
            failed(false, "  padded  \nnext"),
            Some(Decision::deny("hex-guard failed: padded"))
        );
        assert_eq!(
            failed(false, ""),
            Some(Decision::deny("hex-guard failed: error"))
        );
        assert_eq!(failed(true, "x"), None);
    }

    #[test]
    fn an_embedded_nul_in_an_edit_path_is_a_failure() {
        let dir = project();
        let envelope = edit(dir.path(), "Edit", &json!({"file_path": "a\u{0}b"}));
        let got = deciding(&envelope, |_, _| Ok(None));
        assert_eq!(
            got,
            Some(Decision::deny("hex-guard failed: embedded null byte"))
        );
    }

    #[test]
    fn the_answer_is_python_json_dumps_plus_a_newline() {
        let d = Decision {
            kind: Kind::Ask,
            reason: "a \"q\" \\ \n \u{e9} \u{1f600} \u{7f} \u{1f}".to_owned(),
        };
        assert_eq!(
            d.dumps(),
            r#"{"decision": "ask", "reason": "a \"q\" \\ \n \u00e9 \ud83d\ude00 \u007f \u001f"}"#
        );
        assert_eq!(
            Decision::deny("plain").dumps(),
            r#"{"decision": "deny", "reason": "plain"}"#
        );
    }

    #[test]
    fn text_that_is_not_a_json_object_prints_nothing() {
        let dir = project();
        let deny = |_: &Context<'_>, _: &Call<'_>| Ok(Some(Decision::deny("no")));
        for text in [
            "",
            "  \n",
            "not json",
            "{\"event\": \"Stop\"",
            "[]",
            "null",
            "42",
            "\"s\"",
            "{}",
        ] {
            assert_eq!(answer(text, find_memory, deny), "", "{text:?}");
        }
        let line = answer(&stop(dir.path()).to_string(), find_memory, deny);
        assert_eq!(line, "{\"decision\": \"deny\", \"reason\": \"no\"}\n");
    }

    #[test]
    fn no_rules_means_no_answer() {
        let dir = project();
        assert_eq!(
            answer(
                &bash(dir.path(), &json!("git commit")).to_string(),
                find_memory,
                |_: &Context<'_>, _: &Call<'_>| Ok(None)
            ),
            ""
        );
    }

    fn git_repo() -> tempfile::TempDir {
        let dir = project();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ],
            &["branch", "backup/main-pre-finalize"],
        ] {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .status()
                .expect("git runs");
            assert!(status.success(), "{args:?}");
        }
        dir
    }

    #[test]
    fn a_lone_surrogate_in_the_command_still_denies_a_locked_commit() {
        let dir = git_repo();
        let cwd = serde_json::to_string(dir.path().to_str().expect("utf-8")).expect("json");
        let text = format!(
            r#"{{"event": "PreToolUse", "cwd": {cwd}, "client": "claude", "tool": {{"name": "Bash", "input": {{"command": "git commit -m \"\ud800\""}}}}}}"#
        );
        let line = answer(&text, find_memory, rules);
        assert!(line.starts_with("{\"decision\": \"deny\""), "{line:?}");
    }

    #[test]
    fn a_nan_envelope_field_reaches_the_rules_as_a_truthy_float() {
        let dir = git_repo();
        let hex = dir.path().join(".git/hex");
        std::fs::create_dir_all(&hex).expect("mkdir");
        std::fs::write(hex.join("goal-session.json"), "{}").expect("write");
        let cwd = serde_json::to_string(dir.path().to_str().expect("utf-8")).expect("json");
        let text = format!(
            r#"{{"event": "PreToolUse", "cwd": {cwd}, "raw": NaN, "tool": {{"name": "Write", "input": {{"file_path": "a.txt"}}}}}}"#
        );
        let line = answer(&text, find_memory, rules);
        assert_eq!(
            line,
            "{\"decision\": \"deny\", \"reason\": \"hex-guard failed: 'float' object has no attribute 'get'\"}\n"
        );
    }
}
