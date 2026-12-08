//! `hex doctor`'s ocx rows: resolved `ocx` and its version floor, verification in
//! force, `OCX_*` and `HEX_*` keys in project files, guard readiness, the allow rule
//! and the embedded version. Each test runs the built `hex doctor --json` against a
//! fixture project, a fake `ocx` script on a temp `PATH` and a temp `HOME`; no real
//! `ocx` and no network.
#![cfg(unix)]

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use tempfile::TempDir;

const V: &str = env!("CARGO_PKG_VERSION");
const SECRET: &str = "s3cr3t-value-never-printed";

struct Fix {
    dir: TempDir,
}

impl Fix {
    fn new() -> Self {
        let dir = TempDir::new().unwrap_or_else(|error| panic!("temp dir: {error}"));
        let fix = Self { dir };
        put(&fix.proj().join(".agents/memory/hex.md"), "# hex\n");
        fs::create_dir_all(fix.bin()).unwrap_or_else(|error| panic!("bin dir: {error}"));
        fs::create_dir_all(fix.home()).unwrap_or_else(|error| panic!("home dir: {error}"));
        fix
    }

    fn proj(&self) -> PathBuf {
        self.dir.path().join("proj")
    }

    fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    /// The args file the fake `ocx` appends one line to per call.
    fn calls(&self) -> PathBuf {
        self.dir.path().join("calls.txt")
    }

    /// The file the fake `ocx` appends a line to per `--version` call.
    fn versions(&self) -> PathBuf {
        self.dir.path().join("versions.txt")
    }

    /// Installs a fake `ocx` in `dir`: `--version` prints `version`, every other call is
    /// recorded and exits `exec_code`.
    fn ocx(&self, dir: &Path, version: &str, exec_code: i32) {
        self.ocx_script(
            dir,
            &format!("echo \"ocx {version}\""),
            &format!("exit {exec_code}"),
        );
    }

    /// Installs a fake `ocx` whose `--version` runs `version_cmd` and whose other calls run `exec_cmd`.
    fn ocx_script(&self, dir: &Path, version_cmd: &str, exec_cmd: &str) {
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo v >> \"{}\"; {version_cmd}; exit 0; fi\n\
             echo \"$*\" >> \"{}\"\n{exec_cmd}\n",
            self.versions().display(),
            self.calls().display()
        );
        let file = dir.join("ocx");
        put(&file, &script);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|error| panic!("chmod: {error}"));
    }

    fn doctor(&self, ocx_home: Option<&Path>) -> Vec<Value> {
        self.doctor_env(ocx_home, &[])
    }

    fn doctor_env(&self, ocx_home: Option<&Path>, env: &[(&str, &str)]) -> Vec<Value> {
        self.run_in(self.bin().as_os_str(), ocx_home, env).checks
    }

    /// One `hex doctor --json` run with `path` as `PATH`.
    fn run_in(&self, path: &OsStr, ocx_home: Option<&Path>, env: &[(&str, &str)]) -> Run {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.home())
            .envs(env.iter().copied());
        if let Some(home) = ocx_home {
            command.env("OCX_HOME", home);
        }
        let output = command
            .arg("--root")
            .arg(self.proj())
            .args(["doctor", "--json"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap_or_else(|error| panic!("the hex binary runs: {error}"));
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let value: Value = serde_json::from_str(text.trim())
            .unwrap_or_else(|error| panic!("doctor --json: {error}: {text:?}"));
        Run {
            checks: value
                .get("checks")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            ok: value.get("ok").and_then(Value::as_bool),
            code: output.status.code(),
        }
    }
}

/// The parsed result of one `hex doctor --json` run.
struct Run {
    checks: Vec<Value>,
    ok: Option<bool>,
    code: Option<i32>,
}

fn put(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| panic!("mkdir: {error}"));
    }
    fs::write(path, text).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

/// The `(status, detail)` of the one row with `id`.
fn row(checks: &[Value], id: &str) -> (String, String) {
    let found: Vec<&Value> = checks
        .iter()
        .filter(|check| check.get("id").and_then(Value::as_str) == Some(id))
        .collect();
    let [only] = found.as_slice() else {
        panic!("exactly one {id} row in {checks:?}");
    };
    let field = |key: &str| {
        only.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    (field("status"), field("detail"))
}

#[test]
fn no_ocx_on_path_reports_missing_and_a_local_no_verify_key_warns() {
    let fix = Fix::new();
    put(
        &fix.proj().join(".claude/settings.local.json"),
        &format!(r#"{{"env": {{"OCX_NO_VERIFY": "{SECRET}"}}}}"#),
    );
    let checks = fix.doctor(None);
    for id in ["ocx-path", "ocx-verification", "guard-ready"] {
        assert_eq!(row(&checks, id).0, "missing", "{id}");
    }
    let (status, detail) = row(&checks, "ocx-env");
    assert_eq!(status, "warn");
    assert!(detail.contains("OCX_NO_VERIFY"), "{detail}");
    assert!(
        !detail.contains(SECRET),
        "a value is never printed: {detail}"
    );
    let embedded = row(&checks, "embedded-version");
    assert_eq!(embedded.0, "ok");
    assert!(embedded.1.contains(V), "{}", embedded.1);
    let failing = checks.iter().any(|check| {
        check.get("status").and_then(Value::as_str) == Some("fail")
            && check
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| id.starts_with("ocx") || id == "guard-ready")
    });
    assert!(!failing, "an ocx row never fails: {checks:?}");
}

#[test]
fn a_cold_guard_warns_with_the_guard_cold_line_and_runs_the_hook_argv() {
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fs::create_dir_all(ocx_home.join("bin")).unwrap_or_else(|error| panic!("mkdir: {error}"));
    fix.ocx(&fix.bin(), "0.6.9", 81);
    let checks = fix.doctor(Some(&ocx_home));
    let (status, detail) = row(&checks, "guard-ready");
    assert_eq!(status, "warn");
    assert!(detail.contains("guard cold"), "{detail}");
    let calls = fs::read_to_string(fix.calls()).unwrap_or_default();
    assert_eq!(
        calls.trim(),
        format!("--offline package exec ocx.sh/arcana/hex:{V} -- hex version --json")
    );
}

#[test]
fn a_warm_guard_is_ok() {
    let fix = Fix::new();
    fix.ocx(&fix.bin(), "0.6.9", 0);
    let (status, detail) = row(&fix.doctor(None), "guard-ready");
    assert_eq!(status, "ok", "{detail}");
}

#[test]
fn an_ocx_inside_the_ocx_home_at_the_floor_is_ok() {
    let fix = Fix::new();
    let ocx_home = fix.bin();
    fix.ocx(&fix.bin(), "0.6.8", 0);
    let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-path");
    assert_eq!(status, "ok", "{detail}");
}

#[test]
fn an_ocx_outside_the_ocx_home_warns() {
    let fix = Fix::new();
    fix.ocx(&fix.bin(), "0.6.9", 0);
    let ocx_home = fix.dir.path().join("elsewhere");
    let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-path");
    assert_eq!(status, "warn");
    assert!(detail.contains("outside"), "{detail}");
}

#[test]
fn an_ocx_inside_the_project_warns_and_is_never_run() {
    let fix = Fix::new();
    let inside = fix.proj().join("tools");
    fs::create_dir_all(&inside).unwrap_or_else(|error| panic!("mkdir: {error}"));
    fix.ocx(&inside, "0.6.9", 0);
    let elsewhere = fix.dir.path().join("elsewhere");
    let path = std::env::join_paths([&inside]).unwrap_or_else(|error| panic!("join: {error}"));
    let checks = fix.run_in(&path, Some(&elsewhere), &[]).checks;
    let (status, detail) = row(&checks, "ocx-path");
    assert_eq!(status, "warn");
    assert!(detail.contains("inside the project"), "{detail}");
    assert!(detail.contains("not run"), "{detail}");
    let (status, detail) = row(&checks, "guard-ready");
    assert_eq!(status, "warn");
    assert!(detail.contains("inside the project"), "{detail}");
    assert!(
        !fix.versions().exists() && !fix.calls().exists(),
        "a binary the repository can plant is never run"
    );
}

#[test]
fn an_ocx_in_the_ocx_home_is_ok_even_when_the_project_contains_the_home() {
    let fix = Fix::new();
    let ocx_home = fix.proj().join("ocxhome");
    let bin = ocx_home.join("bin");
    fs::create_dir_all(&bin).unwrap_or_else(|error| panic!("mkdir: {error}"));
    fix.ocx(&bin, "0.6.9", 0);
    let checks = fix.run_in(bin.as_os_str(), Some(&ocx_home), &[]).checks;
    let (status, detail) = row(&checks, "ocx-path");
    assert_eq!(status, "ok", "{detail}");
    assert_eq!(row(&checks, "guard-ready").0, "ok");
}

#[test]
fn an_ocx_below_the_floor_warns() {
    let fix = Fix::new();
    fix.ocx(&fix.bin(), "0.6.7", 0);
    let ocx_home = fix.bin();
    let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-path");
    assert_eq!(status, "warn");
    assert!(detail.contains("0.6.8"), "{detail}");
}

#[test]
fn ocx_and_hex_keys_in_project_files_warn_by_name() {
    let fix = Fix::new();
    put(
        &fix.proj().join(".claude/settings.json"),
        &format!(r#"{{"env": {{"HEX_INVOCATION": "{SECRET}", "PATH_X": "1"}}}}"#),
    );
    put(
        &fix.proj().join(".envrc"),
        &format!("export OCX_INDEX={SECRET}\nOCX_HOME=\"{SECRET}\"\nFOO=1\n"),
    );
    let (status, detail) = row(&fix.doctor(None), "ocx-env");
    assert_eq!(status, "warn");
    for key in ["HEX_INVOCATION", "OCX_INDEX", "OCX_HOME"] {
        assert!(detail.contains(key), "{key} in {detail}");
    }
    assert!(
        !detail.contains("PATH_X") && !detail.contains("FOO"),
        "{detail}"
    );
    assert!(
        !detail.contains(SECRET),
        "a value is never printed: {detail}"
    );
}

#[test]
fn clean_project_files_are_ok() {
    let fix = Fix::new();
    put(
        &fix.proj().join(".claude/settings.json"),
        r#"{"env": {"A": "1"}}"#,
    );
    assert_eq!(row(&fix.doctor(None), "ocx-env").0, "ok");
}

#[test]
fn the_allow_rule_for_this_version_is_found_or_named() {
    let fix = Fix::new();
    let rule = format!("Bash(ocx package exec ocx.sh/arcana/hex:{V} -- hex *)");
    let (status, detail) = row(&fix.doctor(None), "allow-rule-version");
    assert_eq!(status, "warn");
    assert!(detail.contains(&rule), "{detail}");
    put(
        &fix.proj().join(".claude/settings.local.json"),
        &format!(r#"{{"permissions": {{"allow": ["{rule}"]}}}}"#),
    );
    assert_eq!(row(&fix.doctor(None), "allow-rule-version").0, "ok");
}

#[test]
fn verification_is_unknown_on_a_cold_index_and_ok_with_an_entry_listing_publishers() {
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fs::create_dir_all(&ocx_home).unwrap_or_else(|error| panic!("mkdir: {error}"));
    fix.ocx(&fix.bin(), "0.6.9", 0);
    let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-verification");
    assert_eq!(status, "unknown", "{detail}");
    put(&ocx_home.join(INDEX_ROOT), &index_root(PUBLISHERS));
    let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-verification");
    assert_eq!(status, "ok", "{detail}");
}

const INDEX_ROOT: &str = "index/ocx.sh/p/arcana/hex.json";
const PUBLISHERS: &str = r#","publishers":[{"kind":"keyless","identity":"a","oidc_issuer":"i"}]"#;

fn index_root(extra: &str) -> String {
    format!(r#"{{"repository":"oci://ocx.sh/arcana/hex","tags":{{}}{extra}}}"#)
}

fn policy(scope: &str) -> String {
    format!(
        "[[trust.policy]]\nscope = \"{scope}\"\nsigners = [{{ kind = \"keyless\", identity_regexp = \"^https://github[.]com/\", oidc_issuer = \"https://token.actions.githubusercontent.com\" }}]\n"
    )
}

const SIGNERS: &str = "signers = [{ kind = \"keyless\", identity_regexp = \"^https://github[.]com/\", oidc_issuer = \"https://token.actions.githubusercontent.com\" }]\n";

/// The verification row for a config holding one policy whose `scope` line is `scope_line`
/// (empty for none), on a cold index.
fn status_for(scope_line: &str) -> (String, String) {
    status_for_policy(&format!("{scope_line}\n{SIGNERS}"))
}

/// The verification row for one `[[trust.policy]]` with `body` as its keys, on a cold index.
fn status_for_policy(body: &str) -> (String, String) {
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fix.ocx(&fix.bin(), "0.6.9", 0);
    put(
        &ocx_home.join("config.toml"),
        &format!("[[trust.policy]]\n{body}\n"),
    );
    row(&fix.doctor(Some(&ocx_home)), "ocx-verification")
}

/// ocx refuses a policy with no usable signer and fails closed (`TrustPolicy::compile`:
/// absent or empty `signers`, or only unknown `kind`s), so such a policy covers nothing.
#[test]
fn a_trust_policy_ocx_refuses_for_want_of_a_signer_does_not_cover() {
    let refused = [
        r#"scope = "ocx.sh/arcana/hex""#,
        "scope = \"ocx.sh/arcana/hex\"\nsigners = []",
        "scope = \"ocx.sh/arcana/hex\"\nsigners = [{ kind = \"future\" }]",
        "scope = \"ocx.sh/arcana/hex\"\nsigners = \"x\"",
    ];
    for body in refused {
        let (status, detail) = status_for_policy(body);
        assert_eq!(status, "unknown", "{body}: {detail}");
    }
    let (status, detail) = status_for_policy(
        "scope = \"ocx.sh/arcana/hex\"\nsigners = [{ kind = \"future\" }, { kind = \"key\", key = \"etc/a.pub\" }]",
    );
    assert_eq!(
        status, "ok",
        "an unknown kind beside a known one is dropped: {detail}"
    );
}

/// ocx's `pattern_matches` (`ocx_trust::pattern_matches`): no `*` is a path-segment-bounded
/// prefix, a `*` globs on the literal prefix before it, empty or absent is a catch-all, and a
/// table is `include` (empty is all) minus `exclude`.
#[test]
fn a_trust_policy_scope_is_read_the_way_ocx_reads_it() {
    let covers = [
        r#"scope = "ocx.sh/arcana/hex""#,
        r#"scope = "ocx.sh/arcana""#,
        r#"scope = "ocx.sh""#,
        r#"scope = "ocx.sh/**""#,
        r#"scope = "**""#,
        r#"scope = "ocx.sh/*""#,
        r#"scope = "ocx.sh/arcana/*""#,
        r#"scope = "ocx.sh/arc*""#,
        r#"scope = """#,
        "",
        r#"scope = { include = ["ocx.sh/arcana"] }"#,
        r#"scope = { include = ["nope.io", "ocx.sh/arcana/*"], exclude = ["ocx.sh/arcana/other"] }"#,
        r#"scope = { exclude = ["ocx.sh/other"] }"#,
    ];
    for line in covers {
        let (status, detail) = status_for(line);
        assert_eq!(status, "ok", "{line}: {detail}");
        assert!(detail.contains("trust policy"), "{line}: {detail}");
    }
    let leaves_cold = [
        r#"scope = "ocx.sh/arcana/he""#,
        r#"scope = "ocx.sh/arcana/hex/sub""#,
        r#"scope = "ocx.sh/arcana/hexx""#,
        r#"scope = "ocx.sh/arcana/hex/*""#,
        r#"scope = { include = ["ocx.sh/arcana"], exclude = ["ocx.sh/arcana/hex"] }"#,
        r#"scope = { include = ["ocx.sh/arcana"], exclude = ["ocx.sh/arcana"] }"#,
        r#"scope = { include = ["nope.io"] }"#,
    ];
    for line in leaves_cold {
        let (status, detail) = status_for(line);
        assert_eq!(status, "unknown", "{line}: {detail}");
    }
}

/// ocx reads `OCX_NO_VERIFY` as a boolean (`ocx_env`): empty is unset, `0`/`false`/`off` are off.
#[test]
fn ocx_no_verify_warns_only_when_ocx_reads_it_as_on() {
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fix.ocx(&fix.bin(), "0.6.9", 0);
    put(
        &ocx_home.join("config.toml"),
        &format!("[[trust.policy]]\n{SIGNERS}"),
    );
    for (value, want) in [
        ("1", "warn"),
        ("TRUE", "warn"),
        ("", "ok"),
        ("0", "ok"),
        ("False", "ok"),
    ] {
        let checks = fix.doctor_env(Some(&ocx_home), &[("OCX_NO_VERIFY", value)]);
        assert_eq!(row(&checks, "ocx-verification").0, want, "{value:?}");
    }
}

#[test]
fn a_trust_policy_that_does_not_cover_hex_core_leaves_a_cold_index_unknown() {
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fix.ocx(&fix.bin(), "0.6.9", 0);
    let others = format!(
        "{}{}",
        policy("localhost:5000/**"),
        policy("ocx.sh/other/**")
    );
    put(&ocx_home.join("config.toml"), &others);
    assert_eq!(
        row(&fix.doctor(Some(&ocx_home)), "ocx-verification").0,
        "unknown"
    );
    put(&ocx_home.join("config.toml"), "not [valid toml");
    assert_eq!(
        row(&fix.doctor(Some(&ocx_home)), "ocx-verification").0,
        "unknown"
    );
}

#[test]
fn a_guard_exit_other_than_cold_warns_with_the_code() {
    let fix = Fix::new();
    fix.ocx(&fix.bin(), "0.6.9", 7);
    let (status, detail) = row(&fix.doctor(None), "guard-ready");
    assert_eq!(status, "warn");
    assert!(detail.contains("exited 7"), "{detail}");
}

/// The hook argv gets 10 seconds; a hung `ocx exec` must warn, not stall `doctor`.
#[test]
fn a_guard_that_hangs_warns_after_the_deadline() {
    let fix = Fix::new();
    fix.ocx_script(&fix.bin(), "echo \"ocx 0.6.9\"", "/bin/sleep 60");
    let (status, detail) = row(&fix.doctor(None), "guard-ready");
    assert_eq!(status, "warn");
    assert!(detail.contains("timed out"), "{detail}");
}

#[test]
fn an_unreadable_version_warns_and_names_the_floor() {
    for (name, version_cmd) in [
        ("garbage", "echo no-version-here"),
        ("failing", "echo \"ocx 0.6.9\"; exit 3"),
        ("empty", "true"),
    ] {
        let fix = Fix::new();
        fix.ocx_script(&fix.bin(), version_cmd, "exit 0");
        let ocx_home = fix.bin();
        let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-path");
        assert_eq!(status, "warn", "{name}: {detail}");
        assert!(
            detail.contains("unknown version") && detail.contains("0.6.8"),
            "{name}: {detail}"
        );
    }
}

fn fifo(path: &Path) {
    let made = Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap_or_else(|error| panic!("mkfifo: {error}"));
    assert!(made.success(), "mkfifo {}", path.display());
}

#[test]
fn an_envrc_that_is_not_a_regular_file_is_reported_and_never_read() {
    let fix = Fix::new();
    fifo(&fix.proj().join(".envrc"));
    let (status, detail) = row(&fix.doctor(None), "ocx-env");
    assert_eq!(status, "warn");
    assert!(detail.contains(".envrc is not a regular file"), "{detail}");

    let other = Fix::new();
    std::os::unix::fs::symlink("/dev/zero", other.proj().join(".envrc"))
        .unwrap_or_else(|error| panic!("symlink: {error}"));
    let (status, detail) = row(&other.doctor(None), "ocx-env");
    assert_eq!(status, "warn");
    assert!(detail.contains("not a regular file"), "{detail}");
}

#[test]
fn an_envrc_over_one_mib_warns_and_its_first_mib_is_still_read() {
    let fix = Fix::new();
    let padding = "#".repeat(1 << 20);
    put(
        &fix.proj().join(".envrc"),
        &format!("export OCX_INDEX=x\n{padding}\nOCX_NO_VERIFY=1\n"),
    );
    let (status, detail) = row(&fix.doctor(None), "ocx-env");
    assert_eq!(status, "warn");
    assert!(detail.contains("over 1 MiB"), "{detail}");
    assert!(detail.contains("OCX_INDEX in .envrc"), "{detail}");
}

#[test]
fn an_envrc_symlinked_to_a_regular_file_is_read() {
    let fix = Fix::new();
    put(&fix.dir.path().join("real-envrc"), "OCX_INDEX=x\n");
    std::os::unix::fs::symlink(fix.dir.path().join("real-envrc"), fix.proj().join(".envrc"))
        .unwrap_or_else(|error| panic!("symlink: {error}"));
    let (status, detail) = row(&fix.doctor(None), "ocx-env");
    assert_eq!(status, "warn");
    assert!(detail.contains("OCX_INDEX in .envrc"), "{detail}");
}

#[test]
fn a_global_settings_env_key_is_not_a_project_key() {
    let fix = Fix::new();
    put(
        &fix.home().join(".claude/settings.json"),
        r#"{"env": {"OCX_INDEX": "x"}}"#,
    );
    assert_eq!(row(&fix.doctor(None), "ocx-env").0, "ok");
    put(
        &fix.proj().join(".claude/settings.json"),
        r#"{"env": {"OCX_INDEX": "x"}}"#,
    );
    assert_eq!(row(&fix.doctor(None), "ocx-env").0, "warn");
}

/// ocx verifies only when the index lists `publishers` for the package or a policy covers it
/// (ADR C-2923), so an entry without a usable signer is not "verification in force".
#[test]
fn an_index_entry_without_usable_publishers_warns_and_an_unreadable_one_is_unknown() {
    let no_signer = [
        "",
        r#","publishers":[]"#,
        r#","publishers":null"#,
        r#","publishers":"x""#,
        r#","publishers":[{"kind":"future"}]"#,
    ];
    for extra in no_signer {
        let fix = Fix::new();
        let ocx_home = fix.dir.path().join("ocxhome");
        fix.ocx(&fix.bin(), "0.6.9", 0);
        put(&ocx_home.join(INDEX_ROOT), &index_root(extra));
        let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-verification");
        assert_eq!(status, "warn", "{extra:?}: {detail}");
        assert!(detail.contains("no usable publishers"), "{detail}");
    }
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fix.ocx(&fix.bin(), "0.6.9", 0);
    put(&ocx_home.join(INDEX_ROOT), "not json");
    assert_eq!(
        row(&fix.doctor(Some(&ocx_home)), "ocx-verification").0,
        "warn"
    );
    fs::remove_file(ocx_home.join(INDEX_ROOT)).unwrap_or_else(|error| panic!("rm: {error}"));
    fs::create_dir_all(ocx_home.join(INDEX_ROOT)).unwrap_or_else(|error| panic!("mkdir: {error}"));
    let (status, detail) = row(&fix.doctor(Some(&ocx_home)), "ocx-verification");
    assert_eq!(status, "unknown", "{detail}");
    assert!(detail.contains("not a regular file"), "{detail}");
}

#[test]
fn a_config_that_is_a_directory_or_over_one_mib_covers_nothing() {
    let fix = Fix::new();
    let ocx_home = fix.dir.path().join("ocxhome");
    fix.ocx(&fix.bin(), "0.6.9", 0);
    fs::create_dir_all(ocx_home.join("config.toml"))
        .unwrap_or_else(|error| panic!("mkdir: {error}"));
    assert_eq!(
        row(&fix.doctor(Some(&ocx_home)), "ocx-verification").0,
        "unknown"
    );
    fs::remove_dir(ocx_home.join("config.toml")).unwrap_or_else(|error| panic!("rmdir: {error}"));
    let padding = "#".repeat(1 << 20);
    put(
        &ocx_home.join("config.toml"),
        &format!("[[trust.policy]]\n{SIGNERS}\n{padding}\n"),
    );
    assert_eq!(
        row(&fix.doctor(Some(&ocx_home)), "ocx-verification").0,
        "unknown"
    );
}

/// C-015: the ocx rows are never `fail`, so each scenario leaves the top-level `ok` and the
/// exit status where a run without `ocx` on `PATH` has them.
#[test]
fn no_ocx_row_changes_ok_or_the_exit() {
    type Setup = fn(&Fix, &Path);
    type Scenario<'a> = (&'a str, Setup, &'a [(&'a str, &'a str)]);
    let scenarios: [Scenario; 9] = [
        ("cold guard", |f, _| f.ocx(&f.bin(), "0.6.9", 81), &[]),
        ("guard exit 7", |f, _| f.ocx(&f.bin(), "0.6.9", 7), &[]),
        ("below the floor", |f, _| f.ocx(&f.bin(), "0.6.7", 0), &[]),
        (
            "garbage version",
            |f, _| f.ocx_script(&f.bin(), "echo garbage", "exit 0"),
            &[],
        ),
        (
            "verification off",
            |f, _| f.ocx(&f.bin(), "0.6.9", 0),
            &[("OCX_NO_VERIFY", "1")],
        ),
        (
            "fifo envrc",
            |f, _| {
                f.ocx(&f.bin(), "0.6.9", 0);
                fifo(&f.proj().join(".envrc"));
            },
            &[],
        ),
        (
            "oversized envrc",
            |f, _| {
                f.ocx(&f.bin(), "0.6.9", 0);
                put(&f.proj().join(".envrc"), &"#".repeat((1 << 20) + 1));
            },
            &[],
        ),
        (
            "config is a directory",
            |f, home| {
                f.ocx(&f.bin(), "0.6.9", 0);
                fs::create_dir_all(home.join("config.toml")).unwrap_or_else(|e| panic!("{e}"));
            },
            &[],
        ),
        (
            "index without publishers",
            |f, home| {
                f.ocx(&f.bin(), "0.6.9", 0);
                put(&home.join(INDEX_ROOT), &index_root(""));
            },
            &[],
        ),
    ];
    for (name, setup, env) in scenarios {
        let fix = Fix::new();
        let ocx_home = fix.dir.path().join("ocxhome");
        setup(&fix, &ocx_home);
        let empty = fix.dir.path().join("empty");
        fs::create_dir_all(&empty).unwrap_or_else(|error| panic!("mkdir: {error}"));
        let with = fix.run_in(fix.bin().as_os_str(), Some(&ocx_home), env);
        let without = fix.run_in(empty.as_os_str(), Some(&ocx_home), env);
        assert_eq!(with.ok, without.ok, "{name}: top-level ok");
        assert_eq!(with.code, without.code, "{name}: exit status");
        for id in [
            "ocx-path",
            "ocx-verification",
            "ocx-env",
            "guard-ready",
            "allow-rule-version",
            "embedded-version",
        ] {
            assert_ne!(row(&with.checks, id).0, "fail", "{name}: {id}");
        }
        let failing = with
            .checks
            .iter()
            .any(|c| c.get("status").and_then(Value::as_str) == Some("fail"));
        assert_eq!(with.ok, Some(!failing), "{name}: ok follows the fail rows");
        assert_eq!(
            with.code,
            Some(i32::from(failing)),
            "{name}: exit follows ok"
        );
    }
}
