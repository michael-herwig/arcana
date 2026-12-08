//! `hex queue classify`: one case per default rule, rename and delete in a
//! range, `uncertain` on every failure, the session snapshot over live
//! Preferences, pre-authorised rules, case folding and real paths. The verb
//! never exits 1.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

#[cfg(unix)]
use std::os::unix::fs::symlink;

use common::loopfix::LoopFix;
use hex::queue::class::{Scope, classify, default_doors, doors_sha};
use serde_json::{Value, json};

/// Runs `hex queue classify <args> --json`; it must exit 0 with an ok envelope.
fn run(fix: &LoopFix, args: &[&str]) -> Value {
    let line: Vec<&str> = ["queue", "classify"].iter().chain(args).copied().collect();
    let out = fix.run_json(&line);
    assert_eq!(out.code, Some(0), "{args:?}: {}", out.stderr);
    let json = out
        .json
        .unwrap_or_else(|| panic!("{args:?}: stdout is JSON: {:?}", out.stdout));
    assert_eq!(field(&json, "ok"), &json!(true), "{args:?}");
    assert_eq!(field(&json, "command"), &json!("queue classify"));
    json
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

fn paths(fix: &LoopFix, given: &[&str]) -> Value {
    let argv: Vec<&str> = ["--paths"].iter().chain(given).copied().collect();
    run(fix, &argv)
}

fn command(fix: &LoopFix, text: &str) -> Value {
    // Past the Windows command-line limit (32767 chars) the verb cannot be started with the text
    // as an argument and takes no stdin; the library call is what the verb runs.
    if text.len() > 30_000 {
        let found = classify(fix.root(), &fix.common_dir(), Scope::Command(text));
        return serde_json::to_value(found)
            .unwrap_or_else(|error| panic!("a classification serialises: {error}"));
    }
    run(fix, &["--command", text])
}

/// The `(rule, match)` pairs of a result.
fn reasons(result: &Value) -> Vec<(String, String)> {
    field(result, "reasons")
        .as_array()
        .unwrap_or_else(|| panic!("reasons is a list: {result}"))
        .iter()
        .map(|r| {
            (
                field(r, "rule").as_str().unwrap_or_default().to_owned(),
                field(r, "match").as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn has(result: &Value, rule: &str, matched: &str) -> bool {
    reasons(result).contains(&(rule.to_owned(), matched.to_owned()))
}

fn rule_names(result: &Value) -> Vec<String> {
    reasons(result).into_iter().map(|(rule, _)| rule).collect()
}

fn assert_uncertain(result: &Value, what: &str) {
    assert_eq!(
        field(result, "class"),
        &json!("one_way"),
        "{what}: {result}"
    );
    assert!(
        rule_names(result).contains(&"uncertain".to_owned()),
        "{what}: {result}"
    );
}

fn assert_two_way(result: &Value, what: &str) {
    assert_eq!(
        field(result, "class"),
        &json!("two_way"),
        "{what}: {result}"
    );
    assert_eq!(field(result, "reasons"), &json!([]), "{what}");
}

/// Writes the Preferences block of the fixture's `hex.md`.
fn preferences(fix: &LoopFix, yaml: &str) {
    let text = format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
    std::fs::write(fix.root().join(".agents/memory/hex.md"), text)
        .unwrap_or_else(|error| panic!("hex.md is written: {error}"));
}

/// A running queue session with the keys of `keys` on top.
fn session(fix: &LoopFix, keys: &[(&str, Value)]) {
    let mut all = vec![("queue", json!(1))];
    all.extend(keys.iter().map(|(k, v)| (*k, v.clone())));
    fix.session(&all);
}

fn write_file(fix: &LoopFix, path: &str, text: &str) {
    let target = fix.root().join(path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).unwrap_or_else(|error| panic!("mkdir: {error}"));
    }
    std::fs::write(target, text).unwrap_or_else(|error| panic!("{path}: {error}"));
}

/// Each default path rule with files it must match.
const RULE_FILES: &[(&str, &[&str])] = &[
    (
        "dep.manifest",
        &[
            "Cargo.toml",
            "crates/hex/Cargo.toml",
            "package.json",
            "pyproject.toml",
            "setup.py",
            "go.mod",
            "Gemfile",
            "ocx.toml",
            "grimoire.toml",
            "requirements.txt",
            "app/requirements-dev.txt",
        ],
    ),
    (
        "dep.lock",
        &[
            "Cargo.lock",
            "uv.lock",
            "package-lock.json",
            "pnpm-lock.yaml",
            "go.sum",
            "web/pnpm-lock.yaml",
        ],
    ),
    (
        "build.config",
        &[
            "build.rs",
            "crates/x/build.rs",
            ".cargo/config.toml",
            ".npmrc",
        ],
    ),
    (
        "ci.config",
        &[
            ".github/workflows/ci.yml",
            ".gitlab-ci.yml",
            ".gitlab/ci/a.yml",
            ".circleci/config.yml",
            ".travis.yml",
            "azure-pipelines.yml",
            "Jenkinsfile",
            ".buildkite/pipeline.yml",
            "bitbucket-pipelines.yml",
            ".drone.yml",
            ".woodpecker.yml",
            ".forgejo/workflows/a.yml",
            ".gitea/workflows/a.yml",
            "appveyor.yml",
            ".cirrus.yml",
        ],
    ),
    (
        "gate.files",
        &[
            "Taskfile.yml",
            "taskfiles/rust.yml",
            ".pre-commit-config.yaml",
            ".githooks/pre-commit",
        ],
    ),
    (
        "agent.config",
        &[
            ".claude/rules/a.md",
            ".mcp.json",
            "CLAUDE.md",
            "sub/AGENTS.md",
            ".agents/memory/hex.md",
        ],
    ),
    (
        "iface.schema",
        &[
            "api/a.proto",
            "schemas/x.schema.json",
            "openapi.yaml",
            "db/migrations/001.sql",
        ],
    ),
    (
        "licence",
        &[
            "LICENSE",
            "LICENSE-MIT",
            "COPYING",
            "NOTICE",
            "sub/NOTICE.md",
        ],
    ),
];

#[test]
fn every_default_path_rule_matches_its_files_at_any_depth() {
    let fix = LoopFix::new();
    for (rule, files) in RULE_FILES {
        for file in *files {
            let result = paths(&fix, &[file]);
            assert_eq!(result["class"], json!("one_way"), "{file}: {result}");
            assert!(has(&result, rule, file), "{rule} matches {file}: {result}");
        }
    }
}

#[test]
fn a_file_no_rule_names_is_two_way_with_the_hash_of_the_default_rules() {
    let fix = LoopFix::new();
    for file in [
        "src/lib.rs",
        "README.md",
        "docs/cargo.md",
        "Cargo.toml.bak",
        "notes/Gemfile.txt",
        "a/.claudeX/b",
    ] {
        let result = paths(&fix, &[file]);
        assert_two_way(&result, file);
        assert_eq!(result["preauthorised"], json!([]));
        assert_eq!(
            result["doors_sha"],
            json!(doors_sha(&default_doors(&[]))),
            "{file}"
        );
    }
}

#[test]
fn the_class_is_the_larger_over_every_path_and_every_matching_path_is_reported() {
    let fix = LoopFix::new();
    let result = paths(&fix, &["src/lib.rs", "Cargo.lock", "LICENSE", "Cargo.lock"]);
    assert_eq!(result["class"], json!("one_way"));
    assert_eq!(
        reasons(&result),
        [
            ("dep.lock".to_owned(), "Cargo.lock".to_owned()),
            ("licence".to_owned(), "LICENSE".to_owned()),
        ]
    );
}

#[test]
fn every_command_rule_matches_what_the_adr_lists() {
    let fix = LoopFix::new();
    let cases: &[(&str, &str, &str)] = &[
        ("act.push", "git push", "git push"),
        (
            "act.push",
            "git push origin main --force-with-lease",
            "git push",
        ),
        ("act.push", "git -C /tmp/x push", "git push"),
        ("act.push", "git -c user.name=x push origin", "git push"),
        ("act.push", "gh pr merge 5 --squash", "gh pr merge"),
        ("act.push", "glab mr merge 3", "glab mr merge"),
        ("act.push", "gh workflow run ci.yml", "gh workflow run"),
        ("act.push", "cargo build && git push", "git push"),
        ("act.push", "FOO=1 git push", "git push"),
        ("act.push", "/usr/bin/git push", "git push"),
        ("act.release", "git tag v1", "git tag"),
        ("act.release", "gh release create v1", "gh release"),
        ("act.release", "cargo publish", "cargo publish"),
        ("act.release", "cargo +nightly publish", "cargo publish"),
        ("act.release", "npm publish", "npm publish"),
        ("act.release", "grim publish", "grim publish"),
        ("act.release", "grim release x", "grim release"),
        ("act.release", "ocx push a", "ocx push"),
        ("act.release", "ocx index update", "ocx index"),
        ("act.release", "twine upload dist/*", "twine upload"),
        ("act.release", "sudo cargo publish", "cargo publish"),
        ("act.release", "bash -c 'npm publish'", "npm publish"),
        (
            "act.release",
            "true; echo a | cargo publish",
            "cargo publish",
        ),
    ];
    for (rule, text, matched) in cases {
        let result = command(&fix, text);
        assert_eq!(result["class"], json!("one_way"), "{text}: {result}");
        assert!(has(&result, rule, matched), "{text}: {result}");
    }
}

#[test]
fn a_command_that_runs_no_listed_act_is_two_way() {
    let fix = LoopFix::new();
    for text in [
        "cargo build",
        "git status",
        "git commit -m 'git push'",
        "echo git push",
        "ls | grep tag",
        "gh pr view 3",
        "cargo test && git diff",
    ] {
        assert_two_way(&command(&fix, text), text);
    }
}

#[test]
fn a_wrapper_option_value_is_not_the_program() {
    let fix = LoopFix::new();
    for text in [
        "sudo -u alice git push",
        "sudo --user alice git push",
        "sudo --user=alice git push",
        "sudo -Eu alice git push",
        "sudo -- git push",
        "doas -u alice git push",
        "env -u FOO git push",
        "env --unset=FOO git push",
        "env -C /tmp git push",
        "env -i FOO=1 git push",
        "timeout 30 git push",
        "timeout -s KILL 30 git push",
        "nice -n 5 git push",
        "nice -5 git push",
        "xargs git push",
        "xargs -n 1 git push",
        "xargs -I{} git push {}",
        "nohup git push",
        "time git push",
        "sudo -u alice env -u X nice -n 1 timeout 5 git push",
    ] {
        let result = command(&fix, text);
        assert_eq!(result["class"], json!("one_way"), "{text}: {result}");
        assert!(has(&result, "act.push", "git push"), "{text}: {result}");
    }
    let result = command(&fix, "timeout --kill-after=5 30 cargo publish");
    assert!(has(&result, "act.release", "cargo publish"), "{result}");
}

#[test]
fn a_wrapper_whose_options_cannot_be_parsed_is_uncertain() {
    let fix = LoopFix::new();
    for text in [
        "sudo --frobnicate git push",
        "sudo -u",
        "env -S 'git push'",
        "timeout -x 3 git push",
        "xargs --frobnicate git push",
    ] {
        assert_uncertain(&command(&fix, text), text);
    }
}

#[test]
fn a_command_line_handed_to_a_wrapper_or_an_execing_command_is_classified_as_the_bare_command() {
    let fix = LoopFix::new();
    for text in [
        "sudo -s 'git push'",
        "sudo -i 'git push'",
        "sudo -u alice -s 'git push origin main'",
        "sudo --shell 'git push'",
        "doas -s 'git push'",
        "eval 'git push origin main'",
        "eval git push",
        "su -c 'git push' user",
        "su user -c 'git push'",
        "su -lc 'git push' user",
        "su --command='git push' user",
        "setsid git push",
        "setsid -f git push",
        "stdbuf -oL git push",
        "stdbuf --output=L git push",
        "ionice -c 3 git push",
        "ionice -n 5 git push",
        "flock /tmp/lock git push",
        "flock -n /tmp/lock git push",
        "flock /tmp/lock -c 'git push'",
        r"find . -name x -exec git push {} \;",
        r"find . -execdir git push {} +",
        r"find . -exec sh -c 'git push' \;",
    ] {
        let result = command(&fix, text);
        assert_eq!(result["class"], json!("one_way"), "{text}: {result}");
        assert!(has(&result, "act.push", "git push"), "{text}: {result}");
    }
    let result = command(&fix, "su -c 'cargo publish' user");
    assert!(has(&result, "act.release", "cargo publish"), "{result}");
}

#[test]
fn a_command_line_nested_past_the_depth_bound_is_uncertain_not_an_abort() {
    let fix = LoopFix::new();
    let nested = |depth: usize| format!("{}git push origin main", "eval ".repeat(depth));
    let bare = command(&fix, "git push origin main");
    let shallow = command(&fix, &nested(15));
    assert_eq!(shallow["class"], bare["class"], "{shallow}");
    assert!(has(&shallow, "act.push", "git push"), "{shallow}");
    assert!(has(&command(&fix, &nested(16)), "act.push", "git push"));
    assert_uncertain(&command(&fix, &nested(17)), "17 nested evals");
    assert_uncertain(&command(&fix, &nested(20_000)), "20000 nested evals");
}

#[test]
fn each_find_exec_command_is_scanned_once_up_to_its_terminator() {
    let fix = LoopFix::new();
    // `-exec` words before the `;` are arguments of the first command, not primaries.
    let text = format!(
        "find . -exec true{} \\; -exec git push origin main \\;",
        " -exec x".repeat(12_000)
    );
    let started = std::time::Instant::now();
    let result = command(&fix, &text);
    let took = started.elapsed();
    assert!(has(&result, "act.push", "git push"), "{result}");
    assert!(took.as_secs() < 5, "12000 -exec arguments took {took:?}");
    let flat = format!(
        "find .{} -exec git push origin main \\;",
        " -exec true \\;".repeat(100)
    );
    assert!(has(&command(&fix, &flat), "act.push", "git push"));
}

#[test]
fn a_command_line_handed_to_a_wrapper_that_runs_no_act_is_two_way() {
    let fix = LoopFix::new();
    for text in [
        "sudo -s 'echo git push'",
        "sudo -i",
        "eval 'echo git push'",
        "su -c ls user",
        "setsid sleep 1",
        "ionice -c 3 ls",
        "flock /tmp/lock ls",
        "flock /tmp/lock -c 'ls'",
        "find . -name x",
        r"find . -name x -exec ls {} \;",
    ] {
        assert_two_way(&command(&fix, text), text);
    }
}

#[test]
fn an_execing_wrapper_form_that_cannot_be_parsed_is_uncertain() {
    let fix = LoopFix::new();
    for text in [
        "setsid --frobnicate git push",
        "stdbuf -x L git push",
        "ionice -x git push",
        "flock -c 'git push' /tmp/lock",
        "find . -exec git push",
        "eval 'git push",
        "su -c 'git push user",
    ] {
        assert_uncertain(&command(&fix, text), text);
    }
}

#[test]
fn a_gh_api_write_is_an_act_and_a_read_is_not() {
    let fix = LoopFix::new();
    for text in [
        "gh api -X PUT repos/o/r/pulls/1/merge",
        "gh api -XPUT repos/o/r/pulls/1/merge",
        "gh api --method POST repos/o/r/issues",
        "gh api --method=PATCH repos/o/r/issues/1",
        "gh api repos/o/r/issues -f title=x",
        "gh api repos/o/r/issues -F body=@file",
        "gh api graphql --raw-field query=x",
        "gh api repos/o/r/issues --input body.json",
        "gh api -X delete repos/o/r/git/refs/heads/x",
        "sudo gh api -X PUT repos/o/r/pulls/1/merge",
    ] {
        let result = command(&fix, text);
        assert_eq!(result["class"], json!("one_way"), "{text}: {result}");
        assert!(has(&result, "act.push", "gh api"), "{text}: {result}");
    }
    for text in [
        "gh api repos/o/r",
        "gh api -X GET repos/o/r -f q=1",
        "gh api --method get repos/o/r",
        "gh api repos/o/r --jq .name",
    ] {
        assert_two_way(&command(&fix, text), text);
    }
}

#[test]
fn a_shell_reserved_word_does_not_hide_the_command_after_it() {
    let fix = LoopFix::new();
    for (text, matched) in [
        ("if ok; then git push; fi", "git push"),
        ("if git push; then echo a; fi", "git push"),
        ("while x; do gh pr merge 3; done", "gh pr merge"),
        ("if a; then b; else git push; fi", "git push"),
        ("if a; then b; elif c; then git push; fi", "git push"),
        ("until x; do cargo publish; done", "cargo publish"),
        ("{ cargo publish; }", "cargo publish"),
        ("! git push", "git push"),
        ("while ! git push; do sleep 1; done", "git push"),
    ] {
        let result = command(&fix, text);
        assert_eq!(result["class"], json!("one_way"), "{text}: {result}");
        assert!(
            has(&result, "act.push", matched) || has(&result, "act.release", matched),
            "{text}: {result}"
        );
    }
    assert_two_way(&command(&fix, "if ok; then echo a; fi"), "no act");
}

#[cfg(unix)]
#[test]
fn a_session_file_that_is_too_large_or_a_symlink_is_refused() {
    let fix = LoopFix::new();
    session(&fix, &[]);
    let file = fix.common_dir().join("hex/goal-session.json");
    let big = json!({"queue": 1, "pad": "x".repeat(70 * 1024)}).to_string();
    std::fs::write(&file, big).expect("write");
    assert_uncertain(&command(&fix, "cargo build"), "over 64 KiB");

    let real = fix.common_dir().join("hex/real.json");
    std::fs::write(&real, json!({"queue": 1}).to_string()).expect("write");
    std::fs::remove_file(&file).expect("unlink");
    symlink(&real, &file).expect("symlink");
    assert_uncertain(&command(&fix, "cargo build"), "symlinked session");
}

#[test]
fn an_empty_or_unparseable_command_is_uncertain() {
    let fix = LoopFix::new();
    for text in ["", "   ", "echo 'unterminated"] {
        assert_uncertain(&command(&fix, text), text);
    }
}

#[test]
fn a_range_matches_both_sides_of_a_rename_and_the_deleted_path() {
    let fix = LoopFix::new();
    write_file(&fix, "Cargo.toml", "[package]\nname = \"a\"\n");
    write_file(&fix, "go.sum", "sum\n");
    write_file(&fix, "docs/keep.txt", "k\n");
    write_file(
        &fix,
        "notes.txt",
        "notes notes notes notes\nmore notes here\n",
    );
    fix.git(&["add", "-A"]);
    fix.git(&["commit", "-q", "-m", "files"]);
    let base = fix.git(&["rev-parse", "HEAD"]);
    fix.git(&["mv", "Cargo.toml", "docs/manifest.txt"]);
    fix.git(&["rm", "-q", "go.sum"]);
    fix.git(&["mv", "notes.txt", "LICENSE"]);
    fix.git(&["commit", "-q", "-m", "rename and delete"]);
    let head = fix.git(&["rev-parse", "HEAD"]);
    let result = run(&fix, &["--range", &format!("{base}..{head}")]);
    assert_eq!(result["class"], json!("one_way"), "{result}");
    assert!(
        has(&result, "dep.manifest", "Cargo.toml"),
        "old side: {result}"
    );
    assert!(has(&result, "dep.lock", "go.sum"), "deleted: {result}");
    assert!(has(&result, "licence", "LICENSE"), "new side: {result}");
    assert!(!rule_names(&result).contains(&"uncertain".to_owned()));
}

#[test]
fn a_range_that_touches_no_rule_is_two_way_and_one_that_does_is_one_way() {
    let fix = LoopFix::new();
    let calm = fix.branch("calm", &[("src/a.rs", "a")]);
    assert_two_way(
        &run(&fix, &["--range", &format!("main..{calm}")]),
        "src only",
    );
    let lock = fix.branch("lock", &[("Cargo.lock", "x")]);
    let result = run(&fix, &["--range", &format!("main..{lock}")]);
    assert_eq!(result["class"], json!("one_way"));
    assert!(has(&result, "dep.lock", "Cargo.lock"), "{result}");
}

#[test]
fn a_failing_diff_is_uncertain() {
    let fix = LoopFix::new();
    for range in ["--range=nope..nada", "--range=--output=x..y"] {
        assert_uncertain(&run(&fix, &[range]), range);
    }
}

#[cfg(unix)]
#[test]
fn a_path_outside_the_repository_is_uncertain() {
    let fix = LoopFix::new();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let linked = fix.root().join("out");
    symlink(elsewhere.path(), &linked).expect("symlink");
    for path in ["../outside.txt", "/etc/hostname", "out/a.txt", "a/../../b"] {
        assert_uncertain(&paths(&fix, &[path]), path);
    }
}

#[test]
fn an_empty_scope_is_uncertain() {
    let fix = LoopFix::new();
    let common = fix.common_dir();
    let none: [String; 0] = [];
    let result = classify(fix.root(), &common, Scope::Paths(&none));
    assert_eq!(result.class, hex::queue::types::Class::OneWay);
    assert_eq!(
        result.reasons.first().map(|r| r.rule.as_str()),
        Some("uncertain")
    );
}

#[cfg(unix)]
#[test]
fn a_path_is_normalised_and_made_real_before_it_is_matched() {
    let fix = LoopFix::new();
    write_file(&fix, ".claude/a.md", "x");
    symlink(".claude", fix.root().join("notes")).expect("symlink");
    let absolute = fix.root().join("Cargo.toml");
    let absolute = absolute.to_str().expect("utf-8");
    let result = paths(&fix, &["./src/../Cargo.toml", "notes/a.md", absolute]);
    assert!(has(&result, "dep.manifest", "Cargo.toml"), "{result}");
    assert!(has(&result, "agent.config", ".claude/a.md"), "{result}");
    assert!(
        !rule_names(&result).contains(&"uncertain".to_owned()),
        "{result}"
    );
}

#[test]
fn case_folds_only_where_the_file_system_does() {
    let fix = LoopFix::new();
    // `git init` sets it on a case-insensitive file system (Windows, macOS).
    fix.git(&["config", "core.ignorecase", "false"]);
    assert_two_way(&paths(&fix, &["CARGO.TOML"]), "case-sensitive");
    fix.git(&["config", "core.ignorecase", "true"]);
    let result = paths(&fix, &["CARGO.TOML", ".CLAUDE/a.md"]);
    assert!(has(&result, "dep.manifest", "CARGO.TOML"), "{result}");
    assert!(has(&result, "agent.config", ".CLAUDE/a.md"), "{result}");
}

#[test]
fn the_project_globs_of_preferences_add_a_rule() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**\n  - 'schemas/*.json'");
    let result = paths(
        &fix,
        &["api/v1/user.json", "schemas/a.json", "schemas/x/a.json"],
    );
    assert!(has(&result, "project", "api/v1/user.json"), "{result}");
    assert!(has(&result, "project", "schemas/a.json"), "{result}");
    assert!(!has(&result, "project", "schemas/x/a.json"), "{result}");
    let live = doors_sha(&default_doors(&[
        "api/**".to_owned(),
        "schemas/*.json".to_owned(),
    ]));
    assert_eq!(result["doors_sha"], json!(live));
    assert_ne!(live, doors_sha(&default_doors(&[])));
}

#[test]
fn a_malformed_project_glob_is_uncertain() {
    let fix = LoopFix::new();
    for yaml in ["one-way-doors:\n  - ../x", "one-way-doors: api/**"] {
        preferences(&fix, yaml);
        let result = paths(&fix, &["src/lib.rs"]);
        assert_uncertain(&result, yaml);
        assert_eq!(result["doors_sha"], Value::Null, "{yaml}");
    }
}

#[test]
fn the_goal_protected_set_is_a_rule() {
    let fix = LoopFix::new();
    session(&fix, &[("protected", json!(["docs/secret/", "x.txt"]))]);
    let result = paths(&fix, &["docs/secret/a/b.md", "x.txt", "docs/other.md"]);
    assert!(
        has(&result, "goal.protected", "docs/secret/a/b.md"),
        "{result}"
    );
    assert!(has(&result, "goal.protected", "x.txt"), "{result}");
    assert!(!has(&result, "goal.protected", "docs/other.md"), "{result}");
}

#[test]
fn the_session_snapshot_wins_over_live_preferences() {
    let fix = LoopFix::new();
    let doors = json!([
        {"rule": "dep.lock", "globs": ["**/*.lock"]},
        {"rule": "project", "globs": ["snap/**"]},
    ]);
    let sha = doors_sha(&doors);
    session(&fix, &[("doors", doors), ("doors_sha", json!(sha))]);
    preferences(&fix, "one-way-doors:\n  - live/**");
    let result = paths(
        &fix,
        &["Cargo.lock", "snap/a", "live/a", "Cargo.toml", "LICENSE"],
    );
    assert_eq!(result["doors_sha"], json!(sha));
    assert_eq!(
        reasons(&result),
        [
            ("dep.lock".to_owned(), "Cargo.lock".to_owned()),
            ("project".to_owned(), "snap/a".to_owned()),
        ],
        "only the snapshot's rules apply: {result}"
    );
    preferences(&fix, "one-way-doors:\n  - ../bad");
    let still = paths(&fix, &["snap/a"]);
    assert!(
        has(&still, "project", "snap/a"),
        "live Preferences are not read: {still}"
    );
}

#[test]
fn a_snapshot_that_cannot_be_trusted_is_uncertain() {
    let fix = LoopFix::new();
    let doors = json!([{"rule": "dep.lock", "globs": ["*.lock"]}]);
    for (what, keys) in [
        (
            "sha mismatch",
            vec![
                ("doors", doors.clone()),
                ("doors_sha", json!("0".repeat(64))),
            ],
        ),
        ("not a list", vec![("doors", json!({"dep.lock": "*.lock"}))]),
        (
            "bad glob",
            vec![("doors", json!([{"rule": "x", "globs": ["a//b"]}]))],
        ),
        ("bad entry", vec![("doors", json!([{"rule": "x"}]))]),
        ("bad key type", vec![("preauthorised", json!("dep.lock"))]),
        ("bad protected", vec![("protected", json!([1]))]),
    ] {
        session(&fix, &keys);
        let result = paths(&fix, &["src/lib.rs"]);
        assert_uncertain(&result, what);
        assert_eq!(result["doors_sha"], Value::Null, "{what}");
    }
    let dir = fix.common_dir().join("hex");
    std::fs::write(dir.join("goal-session.json"), "{").expect("write");
    assert_uncertain(&paths(&fix, &["src/lib.rs"]), "broken file");
    assert_uncertain(&command(&fix, "cargo build"), "broken file, a command");
}

#[test]
fn preauthorised_rules_are_reported_when_they_matched_and_do_not_lower_the_class() {
    let fix = LoopFix::new();
    session(
        &fix,
        &[("preauthorised", json!(["dep.lock", "licence", "act.push"]))],
    );
    let result = paths(&fix, &["Cargo.lock", "Cargo.toml", "go.sum"]);
    assert_eq!(result["class"], json!("one_way"));
    assert_eq!(result["preauthorised"], json!(["dep.lock"]));
    assert!(has(&result, "dep.manifest", "Cargo.toml"), "{result}");
    let pushed = command(&fix, "git push");
    assert_eq!(pushed["preauthorised"], json!(["act.push"]));
    assert_eq!(command(&fix, "cargo publish")["preauthorised"], json!([]));
    assert_eq!(paths(&fix, &["src/lib.rs"])["preauthorised"], json!([]));
}

#[test]
fn the_text_form_leads_with_the_class_and_lists_each_reason() {
    let fix = LoopFix::new();
    let out = fix.run(&["queue", "classify", "--paths", "Cargo.toml", "src/lib.rs"]);
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(lines.first(), Some(&"class: one_way"), "{}", out.stdout);
    assert!(
        lines.iter().any(|l| l.trim() == "dep.manifest: Cargo.toml"),
        "{}",
        out.stdout
    );
    let calm = fix.run(&["queue", "classify", "--paths", "src/lib.rs"]);
    assert_eq!(calm.stdout.lines().next(), Some("class: two_way"));
}

#[test]
fn the_doors_hash_is_stable_and_covers_the_whole_rule_set() {
    let defaults = default_doors(&[]);
    assert_eq!(doors_sha(&defaults), doors_sha(&defaults.clone()));
    assert_eq!(doors_sha(&defaults).len(), 64);
    let with = default_doors(&["api/**".to_owned()]);
    assert_ne!(doors_sha(&with), doors_sha(&defaults));
    let rules: Vec<&str> = with
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|r| r["rule"].as_str())
        .collect();
    for rule in [
        "dep.manifest",
        "dep.lock",
        "build.config",
        "ci.config",
        "gate.files",
        "agent.config",
        "iface.schema",
        "licence",
        "project",
    ] {
        assert!(rules.contains(&rule), "{rule} is in the snapshot");
    }
}
