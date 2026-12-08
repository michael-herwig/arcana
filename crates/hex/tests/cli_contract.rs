//! Contract tests for the CLI surface, the output layer and the version and
//! invocation contract (C-001 to C-003 of the spine-port plan), written from
//! the plan and run against the built `hex` binary. Tests named `c001_`,
//! `c002_` and `c003_` cite the spine-port plan's contracts; the older `c002_`
//! and `c003_` tests of the `status` surface predate it and keep their names.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn hex(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(cwd)
        .env("GIT_CEILING_DIRECTORIES", cwd.parent().unwrap_or(cwd))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("HEX_INVOCATION")
        .env_remove("HEX_TEST_PANIC")
        .output()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"))
}

fn canonical_tempdir() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("a temporary directory: {error}"));
    let path = dir
        .path()
        .canonicalize()
        .unwrap_or_else(|error| panic!("the directory resolves: {error}"));
    (dir, path)
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap_or_else(|error| panic!("git starts: {error}"));
    assert!(status.success(), "git {args:?}");
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Every verb of C-001; `selftest` is not one.
const VERBS: [&str; 20] = [
    "status",
    "kb",
    "agents",
    "config",
    "plan",
    "width",
    "finalize",
    "doctor",
    "worktree",
    "brief",
    "next",
    "goal",
    "handoff",
    "review",
    "retro",
    "guard",
    "version",
    "queue",
    "track",
    "statusline",
];

/// Each verb's subcommands, from its argparse definition.
const SUBCOMMANDS: [(&str, &[&str]); 11] = [
    (
        "queue",
        &[
            "add", "list", "show", "classify", "proceed", "park", "answer", "apply", "withdraw",
            "check", "ledger",
        ],
    ),
    ("track", &["open", "report", "list"]),
    ("kb", &["lint", "index"]),
    ("agents", &["render"]),
    ("config", &["resolve", "check"]),
    ("plan", &["lint", "args", "transition", "commit"]),
    (
        "finalize",
        &[
            "preflight",
            "arm",
            "inert",
            "route",
            "recompose",
            "verify-series",
            "forge",
            "git",
        ],
    ),
    ("worktree", &["add", "commit", "merge-order", "reap"]),
    (
        "goal",
        &[
            "render", "start", "check", "pause", "resume", "status", "needs",
        ],
    ),
    (
        "review",
        &[
            "anchor",
            "partition",
            "gates",
            "dedup",
            "add",
            "ledger",
            "verdict",
        ],
    ),
    (
        "retro",
        &[
            "where", "read", "capture", "mine", "fold", "import", "route",
        ],
    ),
];

/// The smallest argv that parses, per verb that reads a project root.
const MINIMAL: [&[&str]; 16] = [
    &["queue", "list"],
    &["track", "list", "g"],
    &["status"],
    &["kb", "lint"],
    &["agents", "render", "--out", "x"],
    &["config", "resolve"],
    &["plan", "lint"],
    &["width"],
    &["finalize", "preflight"],
    &["doctor"],
    &["worktree", "reap"],
    &["brief", "plan.md", "S"],
    &["next", "plan.md"],
    &["goal", "status", "g.md"],
    &["handoff"],
    &["review", "anchor"],
];

fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// True once the verb's pipeline added its `tests/ported/<verb>` marker.
fn ported(verb: &str) -> bool {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/ported")
        .join(verb)
        .is_file()
}

#[test]
fn c002_version_prints_name_and_version_and_exits_zero() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), format!("hex {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn c001_help_lists_every_verb_and_no_selftest() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["--help"]);
    assert_eq!(out.status.code(), Some(0));
    let help = stdout(&out);
    let listed: Vec<&str> = help
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    for verb in VERBS {
        assert!(listed.contains(&verb), "help lists `{verb}`:\n{help}");
    }
    assert!(
        !listed.contains(&"selftest"),
        "selftest is no verb:\n{help}"
    );
}

#[test]
fn c001_every_verb_lists_its_subcommands_in_its_help() {
    let (_guard, dir) = canonical_tempdir();
    for (verb, subcommands) in SUBCOMMANDS {
        let out = hex(&dir, &[verb, "--help"]);
        assert_eq!(out.status.code(), Some(0), "{verb}: {}", stderr(&out));
        let help = stdout(&out);
        let listed: Vec<&str> = help
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .collect();
        for sub in subcommands {
            assert!(
                listed.contains(sub),
                "`{verb} --help` lists `{sub}`:\n{help}"
            );
        }
    }
}

#[test]
fn c001_an_argparse_invalid_argv_exits_two_with_empty_stdout_for_every_verb() {
    let (_guard, dir) = canonical_tempdir();
    // `guard` reads a hook envelope and takes no arguments of its own to get wrong.
    for verb in VERBS.into_iter().filter(|verb| *verb != "guard") {
        let out = hex(&dir, &[verb, "--no-such-flag"]);
        assert_eq!(out.status.code(), Some(2), "{verb}: {}", stderr(&out));
        assert_eq!(stdout(&out), "", "{verb}");
    }
}

/// Expected stderr per argv, recorded from the retired `retro.py` (argparse, exit 2, empty stdout).
#[test]
fn c001_a_retro_usage_error_is_the_one_error_line_of_retro_py() {
    let (_guard, dir) = canonical_tempdir();
    let full = [
        "--scope",
        "harness",
        "--artifact",
        "a",
        "--what",
        "w",
        "--tell",
        "t",
    ];
    let with = |head: &[&'static str]| [head, &full[..]].concat();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (
            vec![],
            "Error: the following arguments are required: command\n",
        ),
        (
            vec!["capture", "--kind", "slow"],
            "Error: the following arguments are required: --scope, --artifact, --what, --tell\n",
        ),
        (
            vec!["capture"],
            "Error: the following arguments are required: --kind, --scope, --artifact, --what, --tell\n",
        ),
        (
            [&["capture", "--kind", "bogus"][..], &full[..]].concat(),
            "Error: argument --kind: invalid choice: 'bogus' (choose from 'slow', 'inconvenient', 'pitfall', 'defect')\n",
        ),
        (
            with(&["capture", "--kind", "slow", "--severity", "x"]),
            "Error: argument --severity: invalid choice: 'x' (choose from 'low', 'medium', 'high')\n",
        ),
        (
            vec!["capture", "--kind"],
            "Error: argument --kind: expected one argument\n",
        ),
        (
            vec!["bogus"],
            "Error: argument command: invalid choice: 'bogus' (choose from 'where', 'read', 'capture', 'mine', 'fold', 'import', 'route', 'selftest')\n",
        ),
        (
            vec!["where", "extra"],
            "Error: unrecognized arguments: extra\n",
        ),
        (
            vec!["where", "--extra"],
            "Error: unrecognized arguments: --extra\n",
        ),
        (
            vec!["fold"],
            "Error: the following arguments are required: decisions\n",
        ),
        (
            vec!["fold", "d.json", "--wall-min", "abc"],
            "Error: argument --wall-min: invalid float value: 'abc'\n",
        ),
    ];
    for (argv, expected) in cases {
        let mut full_argv = vec!["retro"];
        full_argv.extend_from_slice(&argv);
        let out = hex(&dir, &full_argv);
        assert_eq!(out.status.code(), Some(2), "{argv:?}: {}", stderr(&out));
        assert_eq!(stdout(&out), "", "{argv:?}");
        assert_eq!(stderr(&out), expected, "{argv:?}");
    }
}

#[test]
fn c001_unknown_verb_exits_two_with_the_two_skew_lines_on_stderr() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["decide"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    assert_eq!(
        stderr(&out),
        format!(
            "Error: unknown command 'decide' for hex {} (contract 1)\n\
             Fix: run `ocx package exec ocx.sh/arcana/hex:{} -- hex --help` for the commands; \
             if a hex skill named this command, run `grim update` so every hex skill pins one version\n",
            version(),
            version()
        )
    );
}

#[test]
fn c001_selftest_and_help_are_unknown_verbs() {
    let (_guard, dir) = canonical_tempdir();
    for word in ["selftest", "help"] {
        let out = hex(&dir, &[word]);
        assert_eq!(out.status.code(), Some(2), "{word}");
        assert_eq!(stdout(&out), "", "{word}");
        assert!(
            stderr(&out).starts_with(&format!(
                "Error: unknown command '{word}' for hex {} (contract 1)\nFix: ",
                version()
            )),
            "{word}: {}",
            stderr(&out)
        );
    }
}

#[cfg(debug_assertions)]
#[test]
fn c003_a_debug_build_prints_the_hex_invocation_override_in_the_fix_line() {
    let (_guard, dir) = canonical_tempdir();
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("decide")
        .current_dir(&dir)
        .env("HEX_INVOCATION", "python3 /x/hex.py")
        .output()
        .expect("the hex binary starts");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("Fix: run `python3 /x/hex.py --help` for the commands;"),
        "stderr: {}",
        stderr(&out)
    );
}

#[cfg(not(debug_assertions))]
#[test]
fn c003_a_release_build_ignores_the_hex_invocation_variable() {
    let (_guard, dir) = canonical_tempdir();
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("decide")
        .current_dir(&dir)
        .env("HEX_INVOCATION", "python3 /x/hex.py")
        .output()
        .expect("the hex binary starts");
    assert!(
        stderr(&out).contains(&format!(
            "Fix: run `ocx package exec ocx.sh/arcana/hex:{} -- hex --help`",
            version()
        )),
        "stderr: {}",
        stderr(&out)
    );
}

#[test]
fn c003_version_json_is_the_envelope_with_the_contract_number() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["version", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        format!(
            "{{\n  \"ok\": true,\n  \"command\": \"version\",\n  \"version\": \"{}\",\n  \"contract\": 1\n}}\n",
            version()
        )
    );
    assert_eq!(stderr(&out), "");
}

#[test]
fn c003_version_text_is_one_line() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), format!("hex {} (contract 1)\n", version()));
}

#[test]
fn c002_bad_flag_exits_two() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["status", "--no-such-flag"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
}

#[test]
fn c001_missing_root_exits_two_with_empty_stdout_and_the_spine_text() {
    let (_guard, dir) = canonical_tempdir();
    let missing = dir.join("missing");
    let out = hex(
        &dir,
        &["--root", missing.to_str().expect("utf-8 path"), "status"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        format!("Error: --root {} is not a directory\n", missing.display())
    );
    assert_eq!(stdout(&out), "");
}

#[test]
fn c001_a_missing_root_exits_two_with_empty_stdout_for_every_verb_that_reads_a_root() {
    let (_guard, dir) = canonical_tempdir();
    let missing = dir.join("missing");
    let missing = missing.to_str().expect("utf-8 path");
    for argv in MINIMAL {
        let mut full = vec!["--root", missing];
        full.extend_from_slice(argv);
        let out = hex(&dir, &full);
        assert_eq!(out.status.code(), Some(2), "{argv:?}: {}", stderr(&out));
        assert_eq!(stdout(&out), "", "{argv:?}");
    }
}

#[test]
fn c001_retro_guard_and_version_ignore_a_missing_root() {
    let (_guard, dir) = canonical_tempdir();
    let missing = dir.join("missing");
    let missing = missing.to_str().expect("utf-8 path");
    for argv in [&["retro", "where"][..], &["guard"][..], &["version"][..]] {
        let mut full = vec!["--root", missing];
        full.extend_from_slice(argv);
        let out = hex(&dir, &full);
        assert!(
            !stderr(&out).contains("is not a directory"),
            "{argv:?}: {}",
            stderr(&out)
        );
    }
}

#[test]
fn c001_retro_locates_from_the_working_directory_or_root_and_needs_no_hex_project() {
    if !ported("retro") {
        return; // vacuous until the retro pipeline lands its marker
    }
    let (_guard, dir) = canonical_tempdir();
    git(&dir, &["init", "-q", "."]);
    // The toplevel in the platform's form: canonicalize on Windows yields `\\?\C:\...`.
    let native = |p: &Path| dunce::simplified(p).display().to_string();
    let toplevel = |out: &Output| {
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(out));
        let json: Value = serde_json::from_str(&stdout(out)).expect("json");
        json["toplevel"].as_str().expect("toplevel").to_owned()
    };
    // No hex.md anywhere: the working directory decides.
    assert_eq!(toplevel(&hex(&dir, &["retro", "where"])), native(&dir));
    // `--root` decides when given, whatever the working directory.
    let (_other_guard, other) = canonical_tempdir();
    let root = dir.to_str().expect("utf-8 path");
    assert_eq!(
        toplevel(&hex(&other, &["--root", root, "retro", "where"])),
        native(&dir)
    );
}

#[test]
fn c001_relative_missing_root_prints_its_absolute_form() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["--root", "missing", "status"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        format!(
            "Error: --root {} is not a directory\n",
            dir.join("missing").display()
        )
    );
}

#[test]
fn c001_root_naming_a_file_is_not_a_directory() {
    let (_guard, dir) = canonical_tempdir();
    let file = dir.join("file.txt");
    std::fs::write(&file, "x").expect("write");
    let out = hex(
        &dir,
        &["--root", file.to_str().expect("utf-8 path"), "status"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        format!("Error: --root {} is not a directory\n", file.display())
    );
    assert_eq!(stdout(&out), "");
}

#[test]
fn c002_without_root_a_directory_outside_git_is_its_own_root() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["status", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let json: Value = serde_json::from_str(&stdout(&out)).expect("json");
    assert_eq!(json["root"], Value::String(dir.display().to_string()));
}

#[test]
fn c003_json_stdout_is_one_object_with_ok_then_command_and_two_space_indent() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(
        &dir,
        &[
            "--root",
            dir.to_str().expect("utf-8 path"),
            "status",
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    let text = stdout(&out);
    assert!(
        text.starts_with("{\n  \"ok\": true,\n  \"command\": \"status\",\n"),
        "got:\n{text}"
    );
    assert!(text.ends_with("}\n"));
    let json: Value = serde_json::from_str(&text).expect("exactly one JSON object");
    let keys: Vec<&String> = json.as_object().expect("object").keys().take(2).collect();
    assert_eq!(keys, ["ok", "command"]);
}

#[test]
fn c003_text_mode_prints_lines_and_the_same_exit_code() {
    let (_guard, dir) = canonical_tempdir();
    let root = dir.to_str().expect("utf-8 path");
    let text = hex(&dir, &["--root", root, "status"]);
    assert_eq!(text.status.code(), Some(0));
    let out = stdout(&text);
    assert!(
        out.starts_with(&format!("root: {}\n", dir.display())),
        "got:\n{out}"
    );
    assert!(!out.trim_start().starts_with('{'));
}

#[test]
fn c002_unambiguous_long_flag_prefixes_are_accepted_like_argparse() {
    let (_guard, dir) = canonical_tempdir();
    let root = dir.to_str().expect("utf-8 path");
    let full = hex(&dir, &["--root", root, "status", "--json"]);
    let short = hex(&dir, &["--roo", root, "status", "--js"]);
    assert_eq!(short.status.code(), Some(0), "stderr: {}", stderr(&short));
    assert_eq!(stdout(&short), stdout(&full));
    let dossier = hex(&dir, &["--root", root, "status", "--dos", "x.md", "--js"]);
    assert_eq!(dossier.status.code(), Some(0));
    let json: Value = serde_json::from_str(&stdout(&dossier)).expect("json");
    assert_eq!(json["dossier"]["path"], "x.md");
}

#[test]
fn c002_tier_help_says_it_applies_only_with_dossier() {
    let (_guard, dir) = canonical_tempdir();
    let out = hex(&dir, &["status", "--help"]);
    let help = stdout(&out);
    assert!(
        help.contains("only with --dossier"),
        "--tier help lacks the constraint:\n{help}"
    );
}

#[test]
fn c001_a_closed_stdout_exits_141_without_a_panic_or_further_output() {
    let (_guard, dir) = canonical_tempdir();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["status", "--json"])
        .current_dir(&dir)
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap_or(&dir))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
    // The read end closes before the answer is written.
    drop(child.stdout.take());
    let out = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("the hex binary ends: {error}"));
    assert_eq!(out.status.code(), Some(141), "stderr: {}", stderr(&out));
    assert_eq!(stderr(&out), "", "no further output");
}

// The seam is compiled under `debug_assertions` only.
#[cfg(debug_assertions)]
#[test]
fn c001_a_panic_exits_101_with_one_stderr_line_and_no_stdout() {
    let (_guard, dir) = canonical_tempdir();
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["status", "--json"])
        .current_dir(&dir)
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap_or(&dir))
        .env("HEX_TEST_PANIC", "1")
        .output()
        .expect("the hex binary starts");
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(stdout(&out), "");
    assert_eq!(
        stderr(&out),
        format!("Error: internal error in hex {}\n", version())
    );
}
