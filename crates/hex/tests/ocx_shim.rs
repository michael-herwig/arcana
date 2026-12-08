//! S-003 of the T8 flip-release plan: the `ocx` test shim stands in for the
//! real `ocx` binary and either passes `hex <args>` through to the built
//! binary, byte for byte, or refuses with a fixed exit code.
//! The shim is a `#!/bin/sh` script, so the file is unix-only.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SHIM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shim/ocx");
const PACKAGE: &str = "ocx.sh/arcana/hex:0.7.0";

fn cwd() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("a temporary directory: {error}"));
    let path = dir
        .path()
        .canonicalize()
        .unwrap_or_else(|error| panic!("the directory resolves: {error}"));
    (dir, path)
}

fn scrubbed(program: &str, cwd: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(cwd)
        .env("GIT_CEILING_DIRECTORIES", cwd.parent().unwrap_or(cwd))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("HEX_INVOCATION")
        .env_remove("HEX_TEST_PANIC")
        .env_remove("HEX_SHIM_VERSION")
        .env_remove("HEX_SPINE_BIN");
    command
}

fn shim(cwd: &Path, spine: Option<&str>, version: Option<&str>, args: &[&str]) -> Output {
    let mut command = scrubbed(SHIM, cwd);
    command.args(args);
    if let Some(spine) = spine {
        command.env("HEX_SPINE_BIN", spine);
    }
    if let Some(version) = version {
        command.env("HEX_SHIM_VERSION", version);
    }
    command
        .output()
        .unwrap_or_else(|error| panic!("the shim starts: {error}"))
}

const HEX: &str = env!("CARGO_BIN_EXE_hex");

#[test]
fn s003_pass_through_matches_a_direct_run_byte_for_byte() {
    let (_guard, dir) = cwd();
    let direct = scrubbed(HEX, &dir)
        .args(["status", "--json"])
        .output()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
    let argv = ["package", "exec", PACKAGE, "--", "hex", "status", "--json"];
    let shimmed = shim(&dir, Some(HEX), None, &argv);
    assert!(!direct.stdout.is_empty(), "the direct run prints a report");
    assert_eq!(shimmed.stdout, direct.stdout);
    assert_eq!(shimmed.status.code(), direct.status.code());

    let offline = [
        "--offline",
        "package",
        "exec",
        PACKAGE,
        "--",
        "hex",
        "status",
        "--json",
    ];
    let shimmed = shim(&dir, Some(HEX), Some("0.7.0"), &offline);
    assert_eq!(shimmed.stdout, direct.stdout);
    assert_eq!(shimmed.status.code(), direct.status.code());
}

#[test]
fn s003_version_mismatch_exits_79_with_empty_stdout() {
    let (_guard, dir) = cwd();
    let argv = ["package", "exec", PACKAGE, "--", "hex", "status", "--json"];
    let out = shim(&dir, Some(HEX), Some("0.7.1"), &argv);
    assert_eq!(out.status.code(), Some(79));
    assert_eq!(out.stdout, b"");
}

/// Every argv shape the shim must refuse: the accepted shape is exactly
/// `[--offline] package exec ocx.sh/arcana/hex:<V> -- hex <args>`.
#[test]
fn s003_unexpected_arguments_exit_64() {
    let (_guard, dir) = cwd();
    let refused: &[(&str, &[&str])] = &[
        ("no arguments", &[]),
        ("another subcommand", &["package", "install", "x"]),
        ("no package id", &["package", "exec"]),
        (
            "another package id",
            &[
                "package",
                "exec",
                "ocx.sh/hex/other:0.7.0",
                "--",
                "hex",
                "status",
            ],
        ),
        (
            "empty version",
            &[
                "package",
                "exec",
                "ocx.sh/arcana/hex:",
                "--",
                "hex",
                "status",
            ],
        ),
        (
            "wrong separator",
            &["package", "exec", PACKAGE, "---", "hex", "status"],
        ),
        (
            "missing separator",
            &["package", "exec", PACKAGE, "hex", "status"],
        ),
        (
            "another program",
            &["package", "exec", PACKAGE, "--", "ocx", "status"],
        ),
        (
            "doubled offline",
            &[
                "--offline",
                "--offline",
                "package",
                "exec",
                PACKAGE,
                "--",
                "hex",
                "status",
            ],
        ),
    ];
    for (name, argv) in refused {
        let out = shim(&dir, Some(HEX), None, argv);
        assert_eq!(out.status.code(), Some(64), "{name}");
        assert_eq!(out.stdout, b"", "{name}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr).trim_end(),
            "Error: ocx shim: unexpected arguments",
            "{name}"
        );
    }
}

/// A spine stand-in that echoes its argv and stdin, writes to stderr and exits 7.
fn stub(dir: &Path) -> PathBuf {
    let path = dir.join("spine-stub");
    fs::write(
        &path,
        "#!/bin/sh\nfor a in \"$@\"; do printf 'arg:%s\\n' \"$a\"; done\ncat\nprintf 'boom\\n' >&2\nexit 7\n",
    )
    .unwrap_or_else(|error| panic!("the stub is written: {error}"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("the stub is executable: {error}"));
    path
}

#[test]
fn s003_pass_through_keeps_argv_stdin_stderr_and_a_non_zero_exit() {
    let (_guard, dir) = cwd();
    let stub = stub(&dir);
    let mut child = scrubbed(SHIM, &dir)
        .args(["package", "exec", PACKAGE, "--", "hex"])
        .args(["two words", "", "$HOME", "*"])
        .env("HEX_SPINE_BIN", &stub)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("the shim starts: {error}"));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("a stdin pipe"))
        .write_all(b"from stdin\n")
        .unwrap_or_else(|error| panic!("stdin is written: {error}"));
    let out = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("the shim finishes: {error}"));
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "arg:two words\narg:\narg:$HOME\narg:*\nfrom stdin\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr), "boom\n");
}

#[test]
fn s003_missing_spine_binary_exits_69_with_one_error_line() {
    let (_guard, dir) = cwd();
    let argv = ["package", "exec", PACKAGE, "--", "hex", "status", "--json"];
    let out = shim(&dir, None, None, &argv);
    assert_eq!(out.status.code(), Some(69));
    assert_eq!(out.stdout, b"");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.lines().count(), 1, "one line: {stderr}");
    assert!(stderr.starts_with("Error:"), "{stderr}");
}
