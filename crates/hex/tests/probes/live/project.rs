//! The throwaway probe project: a git directory under the probe scratch, a
//! local `registry:2` container the kit is released to, and the grim
//! install of the kit into project scope. Dropping a [`Project`]
//! stops the container and deletes every directory, also on a panic.

#![expect(
    dead_code,
    reason = "the probe pipelines that start a session call the rest"
)]

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

/// The tools a live probe may need; a probe checks the ones it uses.
pub(crate) const TOOLS: [&str; 5] = ["claude", "tmux", "grim", "docker", "ocx"];

/// Every kit artifact is released under this repository and tag.
const REPOSITORY: &str = "hexprobe";
const VERSION: &str = "0.0.1";

/// A tool the probe needs is not on `PATH`; the message is the `Error:` and `Fix:` lines.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Error: {0} not found\nFix: install {0} and put it on PATH")]
pub(crate) struct MissingTool(pub(crate) String);

/// The file `name` resolves to on `path`, if any (an executable file on Unix).
pub(crate) fn find_tool(name: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).find_map(|dir| {
        let candidates = [dir.join(name), dir.join(format!("{name}.exe"))];
        candidates.into_iter().find(|file| is_executable(file))
    })
}

#[cfg(unix)]
fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(file: &Path) -> bool {
    file.is_file()
}

/// The first of `names` missing from `path`.
pub(crate) fn first_missing(names: &[&str], path: &OsStr) -> Option<MissingTool> {
    names
        .iter()
        .find(|name| find_tool(name, path).is_none())
        .map(|name| MissingTool((*name).to_owned()))
}

/// Fails before any session starts when a tool is missing.
///
/// # Errors
///
/// The first missing tool; its `Display` is the `Error:` and `Fix:` lines.
pub(crate) fn require_tools(names: &[&str]) -> Result<(), MissingTool> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    first_missing(names, &path).map_or(Ok(()), Err)
}

/// Why a project could not be built.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ProjectError {
    #[error("{0}")]
    Tool(#[from] MissingTool),
    #[error("{what}: {source}")]
    Io { what: String, source: io::Error },
    #[error("registry: {0}")]
    Registry(String),
    #[error("{0}")]
    Config(String),
}

fn io_error(what: impl Into<String>) -> impl FnOnce(io::Error) -> ProjectError {
    let what = what.into();
    move |source| ProjectError::Io { what, source }
}

/// The hook artifact the project installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookKit {
    /// `kit/hex-probe-hooks`: `mcp_tool` handlers plus the command entries.
    Mcp,
    /// `kit/hex-probe-hooks-command`: the command-hook fallback.
    Command,
}

impl HookKit {
    fn dir_name(self) -> &'static str {
        match self {
            Self::Mcp => "hex-probe-hooks",
            Self::Command => "hex-probe-hooks-command",
        }
    }
}

/// What to put in the project.
#[derive(Debug, Clone)]
pub(crate) struct Spec {
    /// `HEX_PROBE_SCRATCH`: the run directory is created inside it.
    pub(crate) scratch: PathBuf,
    /// The built `probe-server` example; see [`example_path`].
    pub(crate) probe_bin: PathBuf,
    pub(crate) hooks: HookKit,
    /// Install `hex-probe-mcp-wait` (P-2's long timeout) instead of `hex-probe-mcp`.
    pub(crate) wait_descriptor: bool,
    /// Fallback: substitute the absolute paths into the hook command strings
    /// before `grim build`, for a grim hook launcher that does not hand its
    /// parent environment to the `sh -c` handler. Off by default.
    pub(crate) bake_paths: bool,
    /// `HEX_PROBE_IDLE_S`: the idle waiter's timeout.
    pub(crate) idle_s: u32,
}

impl Spec {
    pub(crate) fn new(scratch: PathBuf, probe_bin: PathBuf) -> Self {
        Self {
            scratch,
            probe_bin,
            hooks: HookKit::Mcp,
            wait_descriptor: false,
            bake_paths: false,
            idle_s: 60,
        }
    }

    fn mcp_stem(&self) -> &'static str {
        if self.wait_descriptor {
            "hex-probe-mcp-wait"
        } else {
            "hex-probe-mcp"
        }
    }
}

/// The kit directory of this checkout.
pub(crate) fn kit_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/kit")
}

/// The `probe-server` example under the nearest ancestor of `test_exe` that
/// holds one. Cargo's build directory can sit apart from `<target>/<profile>`,
/// so the profile directory is searched for, not assumed.
pub(crate) fn find_example(test_exe: &Path) -> Option<PathBuf> {
    let name = format!("probe-server{}", std::env::consts::EXE_SUFFIX);
    test_exe
        .ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|candidate| candidate.is_file())
}

/// The built `probe-server` example (`cargo test` builds examples first).
///
/// # Errors
///
/// A message with the `Error:` and `Fix:` lines when it is not built.
pub(crate) fn probe_server_bin() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| format!("no test executable: {error}"))?;
    find_example(&exe).ok_or_else(|| {
        "Error: the probe-server example is not built\nFix: run `cargo build -p hex --example probe-server`".to_owned()
    })
}

/// `parent` without the keys `drop` selects, then `extra` (which wins).
pub(crate) fn scrub_env(
    parent: impl IntoIterator<Item = (OsString, OsString)>,
    drop: impl Fn(&str) -> bool,
    extra: &[(String, String)],
) -> Vec<(OsString, OsString)> {
    let overridden = |key: &OsStr| extra.iter().any(|(name, _)| OsStr::new(name) == key);
    parent
        .into_iter()
        .filter(|(key, _)| !key.to_str().is_some_and(&drop) && !overridden(key))
        .chain(extra.iter().map(|(k, v)| (k.into(), v.into())))
        .collect()
}

/// The nesting markers a child `claude` must not inherit.
pub(crate) fn is_nesting_marker(key: &str) -> bool {
    key == "CLAUDECODE" || key.starts_with("CLAUDE_CODE_")
}

/// `text` with each `${NAME}` and `$NAME` of `vars` replaced by its value.
/// Longer names go first, so no name is cut short by a shorter prefix of it.
pub(crate) fn bake(text: &str, vars: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = vars.iter().collect();
    sorted.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    sorted.iter().fold(text.to_owned(), |text, (name, value)| {
        text.replace(&format!("${{{name}}}"), value)
            .replace(&format!("${name}"), value)
    })
}

/// The server keys of `mcpServers` in a rendered `.mcp.json`.
///
/// # Errors
///
/// A message when the text is not JSON or has no `mcpServers` object.
pub(crate) fn server_keys(mcp_json: &str) -> Result<Vec<String>, String> {
    let value: Value = serde_json::from_str(mcp_json)
        .map_err(|error| format!(".mcp.json is not JSON: {error}"))?;
    let servers = value
        .get("mcpServers")
        .and_then(Value::as_object)
        .ok_or(".mcp.json has no `mcpServers` object")?;
    Ok(servers.keys().cloned().collect())
}

/// Which stage of the pipeline a [`Step`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Build,
    Release,
    Install,
}

/// One grim (or git) call of the build, kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) phase: Phase,
    /// The command as it was run, for the notes of a result.
    pub(crate) command: String,
    /// `None` when the process did not start or was killed by a signal.
    pub(crate) code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Step {
    pub(crate) fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// Standard output then standard error; grim's own words for a refusal.
    pub(crate) fn output(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

/// What the build pipeline did. It stops at the first failed step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BuildReport {
    pub(crate) steps: Vec<Step>,
}

impl BuildReport {
    fn phase_ok(&self, phase: Phase) -> bool {
        let mut steps = self
            .steps
            .iter()
            .filter(|step| step.phase == phase)
            .peekable();
        steps.peek().is_some() && steps.all(Step::ok)
    }

    /// `grim build` passed for the hook and the descriptor.
    pub(crate) fn build_ok(&self) -> bool {
        self.phase_ok(Phase::Build)
    }

    /// `grim release` pushed both artifacts to the local registry.
    pub(crate) fn release_ok(&self) -> bool {
        self.phase_ok(Phase::Release)
    }

    /// `grim init`, `add` and `install` all passed.
    pub(crate) fn install_ok(&self) -> bool {
        self.phase_ok(Phase::Install)
    }

    /// The first failed step, if any.
    pub(crate) fn failure(&self) -> Option<&Step> {
        self.steps.iter().find(|step| !step.ok())
    }
}

/// The `registry:2` container; dropping it stops the container.
struct Registry {
    script: PathBuf,
    name: String,
    port: u16,
}

impl Registry {
    fn start(script: PathBuf, name: String) -> Result<Self, ProjectError> {
        let out = Command::new("bash")
            .arg(&script)
            .args(["start", &name])
            .output()
            .map_err(io_error("cannot run registry.sh"))?;
        // The guard exists before the port is parsed, so a bad answer still stops it.
        let mut registry = Self {
            script,
            name,
            port: 0,
        };
        if !out.status.success() {
            return Err(ProjectError::Registry(
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        registry.port = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .map_err(|_| ProjectError::Registry("registry.sh printed no port".to_owned()))?;
        Ok(registry)
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        let _ = Command::new("bash")
            .arg(&self.script)
            .args(["stop", &self.name])
            .output();
    }
}

fn run_step(
    phase: Phase,
    program: &str,
    args: &[String],
    cwd: &Path,
    env: &[(OsString, OsString)],
) -> Step {
    let command = std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    let output = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .output();
    match output {
        Ok(out) => Step {
            phase,
            command,
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        Err(error) => Step {
            phase,
            command,
            code: None,
            stdout: String::new(),
            stderr: format!("cannot start {program}: {error}"),
        },
    }
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// A built throwaway project. Everything it owns goes when it is dropped.
pub(crate) struct Project {
    report: BuildReport,
    probe_env: Vec<(String, String)>,
    grim_env: Vec<(String, String)>,
    mcp_stem: &'static str,
    registry: Registry,
    // Dropped last: the container stops before its files go.
    run: TempDir,
}

impl Project {
    /// Creates the run directory, starts the registry, releases the kit to
    /// it and installs it into the project with grim. A failed grim step does
    /// not fail the call: it stays in [`Project::report`], since P-7's answer
    /// is partly "grim refused this".
    ///
    /// # Errors
    ///
    /// A missing tool, or a file or container that could not be set up.
    pub(crate) fn build(spec: &Spec) -> Result<Self, ProjectError> {
        require_tools(&["grim", "docker", "git", "bash"])?;
        fs::create_dir_all(&spec.scratch)
            .map_err(io_error("cannot create the scratch directory"))?;
        let run = tempfile::Builder::new()
            .prefix("hex-probe-")
            .tempdir_in(&spec.scratch)
            .map_err(io_error("cannot create the run directory"))?;
        let root = run.path();
        for dir in ["project/.claude", "grim-home", "spool"] {
            fs::create_dir_all(root.join(dir)).map_err(io_error(format!("cannot create {dir}")))?;
        }
        let suffix = root
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| ProjectError::Config("the run directory has no name".to_owned()))?;
        let registry = Registry::start(
            kit_dir().join("registry.sh"),
            format!("hex-probe-reg-{}", suffix.trim_start_matches("hex-probe-")),
        )?;

        let path_text = |name: &str| root.join(name).to_string_lossy().into_owned();
        let probe_env = vec![
            (
                "HEX_PROBE_BIN".to_owned(),
                spec.probe_bin.to_string_lossy().into_owned(),
            ),
            ("HEX_PROBE_LOG".to_owned(), path_text("server.jsonl")),
            ("HEX_PROBE_RECORD_LOG".to_owned(), path_text("record.jsonl")),
            ("HEX_PROBE_SPOOL".to_owned(), path_text("spool")),
            ("HEX_PROBE_IDLE_S".to_owned(), spec.idle_s.to_string()),
            ("HEX_PROBE_PORT_FILE".to_owned(), path_text("port.txt")),
        ];
        let grim_env = vec![
            ("GRIM_HOME".to_owned(), path_text("grim-home")),
            (
                "GRIM_INSECURE_REGISTRIES".to_owned(),
                format!("127.0.0.1:{}", registry.port),
            ),
        ];
        let mut project = Self {
            report: BuildReport::default(),
            probe_env,
            grim_env,
            mcp_stem: spec.mcp_stem(),
            registry,
            run,
        };
        project.report = project.run_pipeline(spec)?;
        Ok(project)
    }

    fn run_pipeline(&self, spec: &Spec) -> Result<BuildReport, ProjectError> {
        let root = self.run.path();
        let dir = self.dir();
        let hook_name = spec.hooks.dir_name();
        let mut hook_src = kit_dir().join(hook_name);
        if spec.bake_paths {
            hook_src = bake_hook(
                &hook_src,
                &root.join("baked").join(hook_name),
                &self.probe_env,
            )?;
        }
        let mcp_src = kit_dir().join(format!("{}.toml", spec.mcp_stem()));
        let registry_ref = |name: &str| {
            format!(
                "127.0.0.1:{}/{REPOSITORY}/{name}:{VERSION}",
                self.registry.port
            )
        };
        let (hook_ref, mcp_ref) = (registry_ref(hook_name), registry_ref(spec.mcp_stem()));

        let mut grim_env = scrub_env(
            std::env::vars_os(),
            |key| key.starts_with("GRIM_"),
            &self.grim_env,
        );
        grim_env.push(("NO_COLOR".into(), "1".into()));
        let hook_path = hook_src.to_string_lossy().into_owned();
        let mcp_path = mcp_src.to_string_lossy().into_owned();
        let pipeline: Vec<(Phase, &str, Vec<String>)> = vec![
            (
                Phase::Build,
                "grim",
                strings(&["build", &hook_path, "--kind", "hook"]),
            ),
            (
                Phase::Build,
                "grim",
                strings(&["build", &mcp_path, "--kind", "mcp"]),
            ),
            (
                Phase::Release,
                "grim",
                strings(&["release", &hook_path, &hook_ref, "--kind", "hook"]),
            ),
            (
                Phase::Release,
                "grim",
                strings(&["release", &mcp_path, &mcp_ref, "--kind", "mcp"]),
            ),
            (Phase::Install, "git", strings(&["init", "--quiet", "."])),
            (Phase::Install, "grim", strings(&["init"])),
            (
                Phase::Install,
                "grim",
                strings(&["config", "set", "options.experimental.hooks", "true"]),
            ),
            (
                Phase::Install,
                "grim",
                strings(&["add", &mcp_ref, "--kind", "mcp", "--trust-workspace"]),
            ),
            (
                Phase::Install,
                "grim",
                strings(&["add", &hook_ref, "--kind", "hook", "--trust-workspace"]),
            ),
            (
                Phase::Install,
                "grim",
                strings(&["install", "--client", "claude", "--trust-workspace"]),
            ),
        ];
        let mut report = BuildReport::default();
        for (phase, program, args) in pipeline {
            let cwd = if phase == Phase::Install {
                dir.as_path()
            } else {
                root
            };
            let step = run_step(phase, program, &args, cwd, &grim_env);
            let failed = !step.ok();
            report.steps.push(step);
            if failed {
                break;
            }
        }
        Ok(report)
    }

    /// The build pipeline's steps and verdicts.
    pub(crate) fn report(&self) -> &BuildReport {
        &self.report
    }

    /// The run directory: logs live here, outside the project's git tree.
    pub(crate) fn run_dir(&self) -> &Path {
        self.run.path()
    }

    /// The project directory, the working directory of `claude`.
    pub(crate) fn dir(&self) -> PathBuf {
        self.run.path().join("project")
    }

    /// Where grim renders the installed hooks (`settings.local.json`, not `settings.json`).
    pub(crate) fn hook_settings(&self) -> PathBuf {
        self.dir().join(".claude/settings.local.json")
    }

    /// Where grim renders the installed MCP descriptor.
    pub(crate) fn mcp_json(&self) -> PathBuf {
        self.dir().join(".mcp.json")
    }

    /// The probe server's call log (`HEX_PROBE_LOG`).
    pub(crate) fn server_log(&self) -> PathBuf {
        self.run.path().join("server.jsonl")
    }

    /// The `record` hook's log (`HEX_PROBE_RECORD_LOG`).
    pub(crate) fn record_log(&self) -> PathBuf {
        self.run.path().join("record.jsonl")
    }

    /// The spool directory (`HEX_PROBE_SPOOL`).
    pub(crate) fn spool_dir(&self) -> PathBuf {
        self.run.path().join("spool")
    }

    /// The loopback port file of the command-hook variant (`HEX_PROBE_PORT_FILE`).
    pub(crate) fn port_file(&self) -> PathBuf {
        self.run.path().join("port.txt")
    }

    /// The client's debug log of a headless run.
    pub(crate) fn debug_log(&self) -> PathBuf {
        self.run.path().join("debug.log")
    }

    /// The server key `grim` wrote into `.mcp.json`: read, never assumed.
    ///
    /// # Errors
    ///
    /// The file is missing or holds no server.
    pub(crate) fn mcp_server_keys(&self) -> Result<Vec<String>, ProjectError> {
        let text =
            fs::read_to_string(self.mcp_json()).map_err(io_error("cannot read .mcp.json"))?;
        server_keys(&text).map_err(ProjectError::Config)
    }

    /// The artifact name grim bound the descriptor to (the repository's last segment).
    pub(crate) fn mcp_artifact(&self) -> &'static str {
        self.mcp_stem
    }

    /// The environment of a child `claude` or tmux session: the parent's,
    /// without the nesting markers, plus the probe variables and grim's data
    /// root. The credential stays where the client finds it.
    pub(crate) fn claude_env(&self) -> Vec<(OsString, OsString)> {
        let extra: Vec<(String, String)> = self
            .probe_env
            .iter()
            .chain(&self.grim_env)
            .cloned()
            .collect();
        scrub_env(std::env::vars_os(), is_nesting_marker, &extra)
    }
}

/// Copies a hook directory with the probe variables replaced in `hook.toml`.
fn bake_hook(src: &Path, dst: &Path, vars: &[(String, String)]) -> Result<PathBuf, ProjectError> {
    fs::create_dir_all(dst).map_err(io_error("cannot create the baked hook directory"))?;
    for entry in fs::read_dir(src).map_err(io_error("cannot read the hook directory"))? {
        let file = entry
            .map_err(io_error("cannot read the hook directory"))?
            .path();
        let Some(name) = file.file_name() else {
            continue;
        };
        let text = fs::read_to_string(&file).map_err(io_error("cannot read a hook file"))?;
        let text = if name == "hook.toml" {
            bake(&text, vars)
        } else {
            text
        };
        fs::write(dst.join(name), text).map_err(io_error("cannot write a baked hook file"))?;
    }
    Ok(dst.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vec<(String, String)> {
        vec![
            ("HEX_PROBE_BIN".to_owned(), "/s/probe-server".to_owned()),
            (
                "HEX_PROBE_RECORD_LOG".to_owned(),
                "/s/record.jsonl".to_owned(),
            ),
            ("HEX_PROBE_LOG".to_owned(), "/s/server.jsonl".to_owned()),
        ]
    }

    #[test]
    fn bake_replaces_both_forms_and_leaves_hook_templates() {
        let text = r#"command = '"$HEX_PROBE_BIN" record --log "$HEX_PROBE_RECORD_LOG"'
args = ["--log", "${HEX_PROBE_LOG}"]
input = { session_id = "${session_id}" }"#;
        let baked = bake(text, &vars());
        assert!(
            baked.contains(r#""/s/probe-server" record --log "/s/record.jsonl""#),
            "{baked}"
        );
        assert!(baked.contains(r#""/s/server.jsonl""#), "{baked}");
        assert!(baked.contains("${session_id}"), "{baked}");
        assert!(!baked.contains("HEX_PROBE"), "{baked}");
    }

    #[test]
    fn the_kit_hooks_bake_to_no_unresolved_probe_variable() {
        let mut all = vars();
        all.extend([
            ("HEX_PROBE_SPOOL".to_owned(), "/s/spool".to_owned()),
            ("HEX_PROBE_IDLE_S".to_owned(), "60".to_owned()),
            ("HEX_PROBE_PORT_FILE".to_owned(), "/s/port.txt".to_owned()),
        ]);
        for kit in [HookKit::Mcp, HookKit::Command] {
            let text =
                fs::read_to_string(kit_dir().join(kit.dir_name()).join("hook.toml")).unwrap();
            let baked = bake(&text, &all);
            assert!(
                !baked.contains("$HEX_PROBE") && !baked.contains("${HEX_PROBE"),
                "{}: {baked}",
                kit.dir_name()
            );
        }
    }

    #[test]
    fn bake_hook_writes_a_copy_and_leaves_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let src = kit_dir().join("hex-probe-hooks-command");
        let dst = bake_hook(&src, &dir.path().join("baked"), &vars()).unwrap();
        let copy = fs::read_to_string(dst.join("hook.toml")).unwrap();
        assert!(copy.contains("\"/s/probe-server\" record"), "{copy}");
        let original = fs::read_to_string(src.join("hook.toml")).unwrap();
        assert!(original.contains("$HEX_PROBE_BIN"));
    }

    #[test]
    fn child_env_drops_nesting_markers_and_overrides_probe_variables() {
        let parent = [
            ("CLAUDECODE", "1"),
            ("CLAUDE_CODE_SESSION_ID", "x"),
            ("CLAUDE_CODE_ENTRYPOINT", "cli"),
            ("CLAUDELIKE", "kept"),
            ("PATH", "/bin"),
            ("HEX_PROBE_BIN", "stale"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let env = scrub_env(
            parent,
            is_nesting_marker,
            &[("HEX_PROBE_BIN".to_owned(), "/new".to_owned())],
        );
        let keys: Vec<&str> = env.iter().filter_map(|(k, _)| k.to_str()).collect();
        assert_eq!(keys, ["CLAUDELIKE", "PATH", "HEX_PROBE_BIN"]);
        assert_eq!(env.last().map(|(_, v)| v.to_str()), Some(Some("/new")));
    }

    #[test]
    fn server_keys_are_read_from_the_rendered_file() {
        let json = r#"{"mcpServers":{"hex-probe-mcp":{"command":"x"},"other":{}}}"#;
        assert_eq!(server_keys(json).unwrap(), ["hex-probe-mcp", "other"]);
        assert!(server_keys("{}").is_err());
        assert!(server_keys("nope").is_err());
    }

    #[test]
    fn a_missing_tool_names_itself_and_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        let missing = first_missing(&["sh-not-here"], &path).unwrap();
        let message = missing.to_string();
        assert!(
            message.starts_with("Error: sh-not-here not found\n"),
            "{message}"
        );
        assert!(message.contains("\nFix: "), "{message}");
    }

    #[cfg(unix)]
    #[test]
    fn find_tool_wants_an_executable_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        let file = dir.path().join("tool");
        fs::write(&file, "#!/bin/sh\n").unwrap();
        assert_eq!(find_tool("tool", &path), None, "not executable yet");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_tool("tool", &path), Some(file));
        assert_eq!(first_missing(&["tool"], &path), None);
    }

    #[test]
    fn the_example_binary_is_found_above_a_detached_build_directory() {
        let dir = tempfile::tempdir().unwrap();
        let examples = dir.path().join("target/debug/examples");
        fs::create_dir_all(&examples).unwrap();
        let name = format!("probe-server{}", std::env::consts::EXE_SUFFIX);
        let exe = dir.path().join("target/debug/build/hex/abc/out/probes-abc");
        assert_eq!(find_example(&exe), None, "not built yet");
        fs::write(examples.join(&name), "").unwrap();
        assert_eq!(find_example(&exe), Some(examples.join(name)));
    }

    #[test]
    fn report_phases_need_steps_and_all_of_them_ok() {
        let step = |phase, code| Step {
            phase,
            command: "grim x".to_owned(),
            code,
            stdout: String::new(),
            stderr: "refused".to_owned(),
        };
        let mut report = BuildReport::default();
        assert!(
            !report.build_ok() && !report.install_ok(),
            "no steps, no pass"
        );
        report.steps = vec![step(Phase::Build, Some(0)), step(Phase::Build, Some(0))];
        assert!(report.build_ok() && !report.release_ok());
        report.steps.push(step(Phase::Release, Some(65)));
        assert!(!report.release_ok());
        assert_eq!(
            report.failure().map(Step::output),
            Some("refused".to_owned())
        );
        assert!(!step(Phase::Build, None).ok(), "a signal is not a pass");
    }

    #[cfg(unix)]
    #[test]
    fn the_registry_guard_stops_the_container_when_a_panic_unwinds() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("registry.sh");
        let marker = dir.path().join("stopped");
        fs::write(
            &script,
            format!(
                "[ \"$1\" = stop ] && printf '%s' \"$2\" > {}\n",
                marker.display()
            ),
        )
        .unwrap();
        let outcome = std::panic::catch_unwind(|| {
            let _registry = Registry {
                script,
                name: "hex-probe-reg-test".to_owned(),
                port: 1,
            };
            panic!("the probe failed");
        });
        assert!(outcome.is_err());
        assert_eq!(fs::read_to_string(marker).unwrap(), "hex-probe-reg-test");
    }

    fn any_file_contains(dir: &Path, needle: &str) -> bool {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    any_file_contains(&path, needle)
                } else {
                    fs::read_to_string(&path).is_ok_and(|text| text.contains(needle))
                }
            })
    }

    /// Registry and grim end to end, no `claude`: release the kit to a
    /// throwaway registry, install it into a throwaway project, check what
    /// rendered, and check that dropping removes the directory. Starts docker.
    #[test]
    #[ignore = "starts a docker container: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
    fn smoke_registry_release_add_install() {
        let scratch = super::super::require_opt_in();
        let bin = std::env::current_exe().unwrap();
        for baked in [false, true] {
            let mut spec = Spec::new(scratch.clone(), bin.clone());
            spec.bake_paths = baked;
            let project = Project::build(&spec).unwrap();
            let report = project.report();
            let failure = report.failure().map(|s| (s.command.clone(), s.output()));
            assert!(
                report.build_ok() && report.release_ok() && report.install_ok(),
                "{failure:?}"
            );
            assert_eq!(project.mcp_server_keys().unwrap(), [project.mcp_artifact()]);
            let settings = fs::read_to_string(project.hook_settings()).unwrap();
            assert!(settings.contains("mcp_tool"), "no mcp_tool entry rendered");
            let payload = project.run_dir().join("grim-home/hooks");
            assert_eq!(
                any_file_contains(&payload, "$HEX_PROBE_BIN"),
                !baked,
                "baked={baked}"
            );
            let run_dir = project.run_dir().to_path_buf();
            drop(project);
            assert!(!run_dir.exists(), "the run directory outlived the project");
        }
    }
}
