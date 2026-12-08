//! The `doctor` scenario catalogue: one scenario per branch of each of the 13
//! checks, and `--fix` with its refusals and its two writes.
//!
//! Machine facts are masked: the `git-version` check (the git on the machine)
//! and the `bwrap` fragment of the `sandbox` detail. A scenario that tests
//! `git-version` itself puts a `git` stub first on `PATH`; one that needs
//! `bwrap` puts a stub there too. The fixture's home is `{root}/../home`, so
//! files for the home settings and skills are written to `../home/...`.
//!
//! The golden's allow rule names `python3 <path>/hex.py` (recorded from the retired
//! Python spine) and the binary's names its invocation, so a settings file that must
//! read as "present" to both holds both rules. After a successful `--fix` the binary has written
//! its compiled invocation, which a debug `HEX_INVOCATION` build does not read
//! back as the rule it checks for; those runs declare that divergence. The
//! scenarios that start from an earlier fix's rule exist only for the binary:
//! the recorded golden keeps such a rule, so their expected answer is declared.

use serde_json::{Value, json};

use super::calls;
use super::common::{Answer, forge_stub};
use crate::fixture::{FixtureSpec, Step};
use crate::oracle::BINARY_INVOCATION;
use crate::scenarios::{
    Divergence, MEMORY, Mask, Probe, Scenario, commit, git, memory, plain, symlink, write,
};

const LOCAL: &str = ".claude/settings.local.json";
const SHARED: &str = ".claude/settings.json";
const HOME_SETTINGS: &str = "../home/.claude/settings.json";
const DRIVER: &str = ".claude/workflows/hex-drive.js";
const DRIVE_JS: &str = include_str!("../../../../../hex/hex-core/workflows/drive.js");
const DOCTOR: &[&str] = &["--root", "{root}", "doctor"];

/// The script path the allow rule in the recorded goldens names; the script is gone.
fn spine() -> String {
    "/legacy/hex-core/scripts/hex.py".to_owned()
}

fn py_rule() -> String {
    format!("Bash(python3 {} *)", spine())
}

fn bin_rule() -> String {
    format!("Bash({BINARY_INVOCATION} *)")
}

/// Both rules, so the check reads "present" on either side.
fn both_rules() -> Vec<String> {
    vec![py_rule(), bin_rule()]
}

/// The `excludedCommands` entries of both sides.
fn both_exclusions() -> Vec<String> {
    vec![
        format!("python3 {} *", spine()),
        format!("{BINARY_INVOCATION} *"),
    ]
}

fn json_file(path: &str, value: &Value) -> Step {
    write(path, &value.to_string())
}

fn local(value: &Value) -> Step {
    json_file(LOCAL, value)
}

fn shared(value: &Value) -> Step {
    json_file(SHARED, value)
}

fn home(value: &Value) -> Step {
    json_file(HOME_SETTINGS, value)
}

fn stub(name: &str, script: &str) -> Step {
    Step::Stub {
        name: name.to_owned(),
        script: script.to_owned(),
    }
}

/// A `bwrap` that exists, so the sandbox check does not depend on the machine.
fn bwrap() -> Step {
    stub("bwrap", "#!/bin/sh\nexit 0\n")
}

/// A `git` that answers `--version` with `answer` (a shell snippet) and runs the real one otherwise.
fn git_version(answer: &str) -> Step {
    stub(
        "git",
        &format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then {answer}; fi\nd=$(dirname \"$0\")\nPATH=${{PATH#\"$d:\"}}\nexec git \"$@\"\n"
        ),
    )
}

fn version(text: &str) -> Step {
    git_version(&format!("echo '{text}'; exit 0"))
}

/// A repository with one commit and then `extra`.
fn repo(extra: Vec<Step>) -> FixtureSpec {
    let mut steps = vec![commit(&[("a.txt", "1\n")])];
    steps.extend(extra);
    git(steps)
}

/// A repository whose `hex.md` is `text`, then `extra`.
fn with_memory(text: &str, extra: Vec<Step>) -> FixtureSpec {
    let mut steps = vec![commit(&[(MEMORY, text)])];
    steps.extend(extra);
    git(steps)
}

const GIT_VERSION: &str = r"doctor: \w+ git-version: [^\n]*";
/// The same check in `doctor --json` compared as text (`doctor-explicit-json-flag`).
const GIT_VERSION_JSON: &str =
    r#""id": "git-version",\n      "status": "[^"]*",\n      "detail": "[^\n]*"#;
const BWRAP: &str = r"; bwrap: (?:not on PATH|on PATH|n/a)(?:; Claude Code cannot start the sandbox here and runs unsandboxed unless failIfUnavailable is set)?";
/// A parser's own message after a path or a verdict: the wording is the JSON library's.
const PARSER_MESSAGE: &str = r"(?:settings\.local\.json: |is not valid JSON: )[^\n]*";

/// The rows only the binary prints, after the Python rows (`adr_0029` C-2920): the resolved `ocx`,
/// verification in force, `OCX_*`/`HEX_*` project keys, guard readiness, the versioned allow rule
/// and the embedded version. Their values are machine facts (the `ocx` on `PATH`, its home), so
/// the declaration is the set of ids: JSON drops those elements from the binary's `checks`, and
/// text swallows them with the oracle's last row, which both sides print.
const OCX_ROWS: [&str; 6] = [
    "ocx-path",
    "ocx-verification",
    "ocx-env",
    "guard-ready",
    "allow-rule-version",
    "embedded-version",
];

fn ocx_row_masks() -> Vec<Mask> {
    vec![
        Mask::BinaryOnlyItems {
            pointer: "/checks".to_owned(),
            id_prefixes: OCX_ROWS.map(str::to_owned).to_vec(),
        },
        Mask::Regex(format!(
            r"(?m)^doctor: \w+ adversary: [^\n]*\n(?:doctor: \w+ (?:{}): [^\n]*\n)*",
            OCX_ROWS.join("|")
        )),
        // The same swallow for `doctor --json` compared as text (`doctor-explicit-json-flag`).
        Mask::Regex(format!(
            r#""id": "adversary",\n      "status": "[^"]*",\n      "detail": "[^\n]*\n    \}}(?:,\n    \{{\n      "id": "(?:{})",\n      "status": "[^"]*",\n      "detail": "[^\n]*\n    \}})*"#,
            OCX_ROWS.join("|")
        )),
    ]
}

fn machine_masks(git_version: bool) -> Vec<Mask> {
    let mut masks = vec![Mask::Regex(BWRAP.to_owned())];
    masks.extend(ocx_row_masks());
    if git_version {
        masks.push(Mask::Pointer("/checks/1".to_owned()));
        masks.push(Mask::Regex(GIT_VERSION.to_owned()));
        masks.push(Mask::Regex(GIT_VERSION_JSON.to_owned()));
    }
    masks
}

/// A read-only `doctor` run in JSON and text.
fn read(name: &str, spec: FixtureSpec) -> Scenario {
    calls(name, spec, &[("doctor", DOCTOR)]).with_masks(machine_masks(true))
}

/// A read-only run that compares the `git-version` check.
fn read_version(name: &str, spec: FixtureSpec) -> Scenario {
    calls(name, spec, &[("doctor", DOCTOR)]).with_masks(machine_masks(false))
}

fn reads(table: Vec<(&str, FixtureSpec)>) -> Vec<Scenario> {
    table
        .into_iter()
        .map(|(name, spec)| read(name, spec))
        .collect()
}

// --- the base, the sandbox and the git version -------------------------------------

fn base() -> Vec<Scenario> {
    let sub = FixtureSpec {
        root_subdir: Some("sub".to_owned()),
        ..with_memory(
            "# hex\n\n## Pointers\n\n- Plans: `docs/plans/`\n- Constitution: `missing.md`\n",
            vec![write("sub/b.txt", "2\n")],
        )
    };
    reads(vec![
        ("doctor-plain-repo", repo(vec![])),
        (
            "doctor-not-a-repository",
            plain(vec![write("a.txt", "1\n")]),
        ),
        ("doctor-root-in-subdirectory", sub),
    ])
}

fn sandbox() -> Vec<Scenario> {
    let on = json!({"sandbox": {"enabled": true}});
    let excluded = json!({"sandbox": {"enabled": true, "excludedCommands": both_exclusions()}});
    let unreadable = |name: &str, content: &str| {
        read(name, repo(vec![write(LOCAL, content)])).with_masks(
            [
                machine_masks(true),
                vec![Mask::Regex(PARSER_MESSAGE.to_owned())],
            ]
            .concat(),
        )
    };
    let mut out = reads(vec![
        (
            "doctor-sandbox-disabled",
            repo(vec![local(&json!({"sandbox": {"enabled": false}}))]),
        ),
        (
            "doctor-sandbox-enabled-not-excluded",
            repo(vec![local(&on), bwrap()]),
        ),
        (
            "doctor-sandbox-enabled-excluded",
            repo(vec![local(&excluded), bwrap()]),
        ),
        (
            "doctor-sandbox-exclusion-in-another-file",
            repo(vec![
                local(&on),
                home(&json!({"sandbox": {"excludedCommands": both_exclusions()}})),
                bwrap(),
            ]),
        ),
        (
            "doctor-sandbox-exclusion-not-a-list",
            repo(vec![
                local(&json!({"sandbox": {"enabled": true, "excludedCommands": "x"}})),
                bwrap(),
            ]),
        ),
        (
            "doctor-sandbox-first-file-wins",
            repo(vec![
                local(&json!({"sandbox": {"enabled": false}})),
                shared(&on),
                bwrap(),
            ]),
        ),
        (
            "doctor-sandbox-skips-a-non-boolean",
            repo(vec![
                local(&json!({"sandbox": {"enabled": "yes"}})),
                shared(&json!({"sandbox": 3})),
                home(&json!({"sandbox": {"enabled": false}})),
            ]),
        ),
        (
            "doctor-sandbox-in-the-home-file",
            repo(vec![home(&on), bwrap()]),
        ),
        (
            "doctor-sandbox-not-an-object",
            repo(vec![local(&json!([1, 2]))]),
        ),
        (
            "doctor-sandbox-unreadable-file-first",
            repo(vec![
                write(SHARED, "[]"),
                home(&json!({"sandbox": {"enabled": false}})),
            ]),
        ),
    ]);
    out.push(unreadable("doctor-sandbox-invalid-json", "{"));
    out.push(unreadable("doctor-sandbox-empty-file", ""));
    out
}

fn git_versions() -> Vec<Scenario> {
    let table: [(&str, Step); 8] = [
        ("doctor-git-fixed", version("git version 2.56.1")),
        ("doctor-git-newer", version("git version 3.1.0")),
        ("doctor-git-vulnerable", version("git version 2.56.0")),
        ("doctor-git-older-line", version("git version 2.43.0")),
        (
            "doctor-git-vendor-build",
            version("git version 2.39.5 (Apple Git-154)"),
        ),
        (
            "doctor-git-windows-build",
            version("git version 2.56.1.windows.1"),
        ),
        ("doctor-git-unparsable", version("not a version line")),
        (
            "doctor-git-version-fails",
            git_version("echo oops >&2; exit 3"),
        ),
    ];
    table
        .into_iter()
        .map(|(name, step)| read_version(name, repo(vec![step])))
        .collect()
}

// --- the forge, the allow rule and the unattended permission -------------------------

fn forge() -> Vec<Scenario> {
    let github = |answers: Vec<Answer>| {
        with_memory(
            &memory("- Forge: github", ""),
            vec![forge_stub("gh", &answers)],
        )
    };
    let gitlab = |answers: Vec<Answer>| {
        with_memory(
            &memory("- Forge: gitlab", ""),
            vec![forge_stub("glab", &answers)],
        )
    };
    let gh_api = |json: &str| github(vec![Answer::gh_api(json)]);
    let glab_api = |json: &str| gitlab(vec![Answer::new("api projects/", json, 0)]);
    reads(vec![
        (
            "doctor-forge-none-detected",
            with_memory(&memory("- Forge: none", ""), vec![]),
        ),
        ("doctor-forge-github-push", gh_api(r#"{"push": true}"#)),
        ("doctor-forge-github-admin", gh_api(r#"{"admin": true}"#)),
        (
            "doctor-forge-github-no-push",
            gh_api(r#"{"push": false, "maintain": false, "admin": false}"#),
        ),
        (
            "doctor-forge-github-nested-permissions",
            gh_api(r#"{"permissions": {"maintain": true}}"#),
        ),
        ("doctor-forge-github-no-keys", gh_api(r#"{"other": 1}"#)),
        ("doctor-forge-github-not-json", gh_api("not json")),
        (
            "doctor-forge-github-call-fails",
            github(vec![Answer::new("api repos/", "", 1)]),
        ),
        (
            "doctor-forge-gitlab-maintainer",
            glab_api(r#"{"permissions": {"project_access": {"access_level": 40}}}"#),
        ),
        (
            "doctor-forge-gitlab-developer",
            glab_api(r#"{"permissions": {"group_access": {"access_level": 30}}}"#),
        ),
        (
            "doctor-forge-gitlab-reporter",
            glab_api(
                r#"{"permissions": {"project_access": {"access_level": 20}, "group_access": null}}"#,
            ),
        ),
        (
            "doctor-forge-gitlab-no-levels",
            glab_api(r#"{"permissions": {}}"#),
        ),
        ("doctor-forge-gitlab-not-json", glab_api("{")),
    ])
}

fn permissions(allow: &Value) -> Value {
    json!({"permissions": {"allow": allow}})
}

fn allow_rules() -> Vec<Scenario> {
    let mut all_there = both_rules();
    all_there.push("Workflow(hex-drive)".to_owned());
    let legacy = [
        format!("Bash(python3 {}:*)", spine()),
        format!("Bash({BINARY_INVOCATION}:*)"),
        "Workflow(hex-drive)".to_owned(),
    ];
    reads(vec![
        (
            "doctor-allow-missing",
            repo(vec![local(&permissions(&json!(["Bash(ls *)"])))]),
        ),
        (
            "doctor-allow-all-present",
            repo(vec![local(&permissions(&json!(all_there)))]),
        ),
        (
            "doctor-allow-legacy-prefix-form",
            repo(vec![local(&permissions(&json!(legacy)))]),
        ),
        (
            "doctor-allow-spread-over-three-files",
            repo(vec![
                local(&permissions(&json!([py_rule(), bin_rule()]))),
                shared(&permissions(&json!(["Workflow(hex-drive)"]))),
                home(&permissions(&json!([]))),
            ]),
        ),
        (
            "doctor-allow-in-the-home-file-only",
            repo(vec![home(&permissions(&json!(all_there)))]),
        ),
        (
            "doctor-allow-only-the-spine-rule",
            repo(vec![local(&permissions(&json!([py_rule(), bin_rule()])))]),
        ),
        (
            "doctor-allow-not-a-list",
            repo(vec![local(&permissions(&json!("Workflow(hex-drive)")))]),
        ),
        (
            "doctor-allow-permissions-not-an-object",
            repo(vec![local(&json!({"permissions": ["x"]}))]),
        ),
        (
            "doctor-allow-ignores-non-strings",
            repo(vec![local(&permissions(&json!([
                3,
                null,
                {"Workflow(hex-drive)": true}
            ])))]),
        ),
        (
            "doctor-allow-a-wildcard-before-the-name",
            repo(vec![local(&permissions(&json!([
                "Bash(python3 */hex.py *)",
                "Workflow(*)"
            ])))]),
        ),
    ])
}

// --- ignore rules --------------------------------------------------------------------

fn ignores() -> Vec<Scenario> {
    let commit_ignore = |text: &str| commit(&[("a.txt", "1\n"), (".gitignore", text)]);
    let retro_home = write(".agents/retro/keep.md", "x\n");
    let spec = |steps: Vec<Step>| git(steps);
    reads(vec![
        (
            "doctor-ignore-local-both-ignored",
            spec(vec![
                commit_ignore(".agents/worktrees/\n.agents/retro/inbox/\n"),
                retro_home.clone(),
            ]),
        ),
        (
            "doctor-ignore-local-worktrees-only",
            spec(vec![commit_ignore(".agents/worktrees/\n")]),
        ),
        (
            "doctor-ignore-local-inbox-not-ignored",
            spec(vec![
                commit_ignore(".agents/worktrees/\n"),
                retro_home.clone(),
            ]),
        ),
        (
            "doctor-ignore-local-neither",
            spec(vec![commit_ignore("target/\n"), retro_home.clone()]),
        ),
        (
            "doctor-ignore-local-moved-worktree-home",
            with_memory(
                &memory("- Worktrees: `wt/`", ""),
                vec![write(".gitignore", "wt/\n")],
            ),
        ),
        (
            "doctor-ignore-local-by-info-exclude",
            spec(vec![
                commit(&[("a.txt", "1\n")]),
                write(".git/info/exclude", ".agents/worktrees/\n"),
            ]),
        ),
        (
            "doctor-ignore-versioned-whole-agents-directory",
            spec(vec![commit_ignore(".agents/\n")]),
        ),
        (
            "doctor-ignore-versioned-some-homes",
            spec(vec![commit_ignore(
                "docs/\n.agents/plans/\n*.json\n.agents/workflows/\n",
            )]),
        ),
        (
            "doctor-ignore-versioned-moved-homes",
            with_memory(
                &memory(
                    "- Plans: `docs/plans/`\n- Goals: `docs/goals/`\n- Retro: `docs/retro/`",
                    "",
                ),
                vec![write(".gitignore", "docs/plans/\ndocs/retro/ledger/\n")],
            ),
        ),
        (
            "doctor-ignore-versioned-memory-directory",
            spec(vec![commit_ignore(".agents/memory/\n")]),
        ),
        (
            "doctor-ignore-versioned-negated",
            spec(vec![commit_ignore(".agents/*\n!.agents/plans/\n")]),
        ),
        (
            "doctor-ignore-in-a-plain-directory",
            plain(vec![write(".gitignore", ".agents/\n")]),
        ),
    ])
}

// --- pointers, driver, hooks, guard ----------------------------------------------------

fn pointers() -> Vec<Scenario> {
    let rows = "- Plans: `.agents/plans/`\n\
- Constitution: `docs/constitution.md`\n\
- Research: `.agents/research/` and `docs/gone.md`\n\
- Goals: `/hex-discuss` or `hex-discuss`\n\
- Forge: `github`\n\
- Full suite: `ci.yml` job `test`\n\
- Notes: `docs/a*.md`, `docs/x:y.md`, `<name>/x.md`, `{a}/x.md`, `$HOME/x.md`, `docs/with space.md`\n\
- Specs: `docs/present.md#section` and `docs/absent.md#section`\n\
- Worktrees: `wt/missing/`\n\
- Retro: nothing here";
    let all_there =
        "- Plans: `.agents/plans/`\n- Specs: `docs/present.md#top`\n- Notes: `./docs/present.md`";
    let present = || commit(&[("docs/present.md", "x\n"), (".agents/plans/p.md", "x\n")]);
    reads(vec![
        (
            "doctor-pointers-some-missing",
            with_memory(&memory(rows, ""), vec![write("docs/present.md", "x\n")]),
        ),
        (
            "doctor-pointers-all-resolve",
            git(vec![present(), commit(&[(MEMORY, &memory(all_there, ""))])]),
        ),
        (
            "doctor-pointers-no-section",
            with_memory("# hex\n\n## Preferences\n\n- Plans: `gone/`\n", vec![]),
        ),
        (
            "doctor-pointers-a-directory-by-a-file-name",
            with_memory(
                &memory("- Notes: `dir.md`", ""),
                vec![write("dir.md/keep", "x\n")],
            ),
        ),
        (
            "doctor-pointers-escaping-path",
            with_memory(&memory("- Notes: `../outside/x.md`", ""), vec![]),
        ),
    ])
}

fn driver() -> Vec<Scenario> {
    reads(vec![
        ("doctor-driver-missing", repo(vec![])),
        ("doctor-driver-current", repo(vec![write(DRIVER, DRIVE_JS)])),
        (
            "doctor-driver-stale",
            repo(vec![write(DRIVER, &format!("{DRIVE_JS}// local edit\n"))]),
        ),
        ("doctor-driver-empty", repo(vec![write(DRIVER, "")])),
        (
            "doctor-driver-is-a-directory",
            repo(vec![write(&format!("{DRIVER}/keep"), "x\n")]),
        ),
    ])
}

fn hook_group(matcher: Option<&str>, command: &str) -> Value {
    let hooks = json!([{"type": "command", "command": command}]);
    match matcher {
        Some(m) => json!({"matcher": m, "hooks": hooks}),
        None => json!({"hooks": hooks}),
    }
}

fn pre_tool(groups: &[Value]) -> Value {
    json!({"hooks": {"PreToolUse": groups}})
}

fn rewrite_hooks() -> Vec<Scenario> {
    [rewrite_hook_matchers(), rewrite_hook_shapes()].concat()
}

fn rewrite_hook_matchers() -> Vec<Scenario> {
    let long = "rewrite-everything --with-a-very-long-command-line --so-that-it-is-cut-at-eighty-characters --end";
    reads(vec![
        (
            "doctor-hook-bash-matcher",
            repo(vec![local(&pre_tool(&[hook_group(
                Some("Bash"),
                "rtk hook",
            )]))]),
        ),
        (
            "doctor-hook-other-matcher",
            repo(vec![local(&pre_tool(&[hook_group(Some("Write"), "x")]))]),
        ),
        (
            "doctor-hook-no-matcher",
            repo(vec![local(&pre_tool(&[hook_group(None, "x")]))]),
        ),
        (
            "doctor-hook-star-and-empty-matcher",
            repo(vec![local(&pre_tool(&[
                hook_group(Some("*"), "star"),
                hook_group(Some(""), "empty"),
            ]))]),
        ),
        (
            "doctor-hook-alternation",
            repo(vec![local(&pre_tool(&[
                hook_group(Some("Edit|Bash"), "alt"),
                hook_group(Some("Edit|Write"), "no"),
            ]))]),
        ),
        (
            "doctor-hook-regex-matcher",
            repo(vec![local(&pre_tool(&[
                hook_group(Some("Ba.*"), "regex"),
                hook_group(Some("Bash.+"), "no"),
                hook_group(Some("("), "broken"),
            ]))]),
        ),
        (
            "doctor-hook-long-command-is-cut",
            repo(vec![local(&pre_tool(&[hook_group(Some("Bash"), long)]))]),
        ),
    ])
}

fn rewrite_hook_shapes() -> Vec<Scenario> {
    let managed_group = json!({
        "matcher": "Bash",
        "com.grimoire.managed": "hook-dispatcher",
        "hooks": [{"type": "command", "command": "x"}]
    });
    let managed_hook = json!({
        "matcher": "Bash",
        "hooks": [{"type": "command", "command": "x", "com.grimoire.managed": "hook-dispatcher"}]
    });
    reads(vec![
        (
            "doctor-hook-managed-entries-are-skipped",
            repo(vec![local(&pre_tool(&[managed_group, managed_hook]))]),
        ),
        (
            "doctor-hook-in-two-files",
            repo(vec![
                local(&pre_tool(&[hook_group(Some("Bash"), "one")])),
                home(&pre_tool(&[hook_group(None, "two")])),
            ]),
        ),
        (
            "doctor-hook-without-a-command",
            repo(vec![local(&pre_tool(&[json!({
                "matcher": "Bash",
                "hooks": [{"type": "prompt"}, "text", {"command": 5}]
            })]))]),
        ),
        (
            "doctor-hook-other-event",
            repo(vec![local(
                &json!({"hooks": {"PostToolUse": [hook_group(Some("Bash"), "x")]}}),
            )]),
        ),
        (
            "doctor-hook-malformed-shapes",
            repo(vec![
                local(&json!({"hooks": {"PreToolUse": "x"}})),
                shared(&json!({"hooks": {"PreToolUse": [3, {"matcher": "Bash", "hooks": 4}]}})),
                home(&json!({"hooks": []})),
            ]),
        ),
        (
            "doctor-hook-unreadable-file-is-skipped",
            repo(vec![
                write(LOCAL, "["),
                shared(&pre_tool(&[hook_group(Some("Bash"), "x")])),
            ]),
        ),
    ])
    .into_iter()
    .map(|sc| {
        if sc.name == "doctor-hook-unreadable-file-is-skipped" {
            sc.with_masks(
                [
                    machine_masks(true),
                    vec![Mask::Regex(PARSER_MESSAGE.to_owned())],
                ]
                .concat(),
            )
        } else {
            sc
        }
    })
    .collect()
}

/// A grim dispatcher hook whose command is `command`.
fn dispatcher(command: &str) -> Value {
    json!({"hooks": {"PreToolUse": [{
        "matcher": "Bash",
        "hooks": [{"type": "command", "command": command, "com.grimoire.managed": "hook-dispatcher"}]
    }]}})
}

fn dispatch(token: &str, artifact: &str) -> String {
    json!({"roots": {token: {"hooks": [{"artifact": artifact}]}}}).to_string()
}

const GRIM_HOOK: &str = "./grim-hook claude PreToolUse tok";

fn armed() -> Step {
    write("dispatch.json", &dispatch("tok", "hex-guard"))
}

fn guard() -> Vec<Scenario> {
    [guard_hook_lookup(), guard_dispatch_file()].concat()
}

fn guard_hook_lookup() -> Vec<Scenario> {
    let other = || write("dispatch.json", &dispatch("tok", "something-else"));
    reads(vec![
        (
            "doctor-guard-armed-in-the-project",
            repo(vec![local(&dispatcher(GRIM_HOOK)), armed()]),
        ),
        (
            "doctor-guard-armed-in-the-home",
            repo(vec![home(&dispatcher(GRIM_HOOK)), armed()]),
        ),
        (
            "doctor-guard-project-wins-over-home",
            repo(vec![
                local(&dispatcher(GRIM_HOOK)),
                home(&dispatcher(GRIM_HOOK)),
                armed(),
            ]),
        ),
        (
            "doctor-guard-managed-key-on-the-group",
            repo(vec![
                local(&json!({"hooks": {"PreToolUse": [{
                    "com.grimoire.managed": "hook-dispatcher",
                    "hooks": [{"type": "command", "command": GRIM_HOOK}]
                }]}})),
                armed(),
            ]),
        ),
        (
            "doctor-guard-shared-settings-are-not-read",
            repo(vec![shared(&dispatcher(GRIM_HOOK)), armed()]),
        ),
        (
            "doctor-guard-another-artifact",
            repo(vec![local(&dispatcher(GRIM_HOOK)), other()]),
        ),
        (
            "doctor-guard-no-dispatch-file",
            repo(vec![local(&dispatcher(GRIM_HOOK))]),
        ),
        (
            "doctor-guard-token-not-in-dispatch",
            repo(vec![
                local(&dispatcher("./grim-hook claude PreToolUse missing")),
                armed(),
            ]),
        ),
        (
            "doctor-guard-command-not-a-grim-hook",
            repo(vec![
                local(&dispatcher("./other-hook claude PreToolUse tok")),
                armed(),
            ]),
        ),
        (
            "doctor-guard-too-few-words",
            repo(vec![local(&dispatcher("./grim-hook claude tok")), armed()]),
        ),
        (
            "doctor-guard-versioned-hook-name",
            repo(vec![
                local(&dispatcher("./grim-hook-1.2 claude PreToolUse tok")),
                armed(),
            ]),
        ),
        (
            "doctor-guard-quoted-command",
            repo(vec![
                local(&dispatcher("'./grim-hook' claude PreToolUse \"tok\"")),
                armed(),
            ]),
        ),
        (
            "doctor-guard-unbalanced-quote",
            repo(vec![
                local(&dispatcher("./grim-hook 'claude PreToolUse tok")),
                armed(),
            ]),
        ),
    ])
}

fn guard_dispatch_file() -> Vec<Scenario> {
    let oversize = format!(
        "{{\"roots\": {{\"tok\": {{\"hooks\": [{{\"artifact\": \"hex-guard\"}}], \"pad\": \"{}\"}}}}}}",
        "x".repeat(1 << 20)
    );
    reads(vec![
        (
            "doctor-guard-dispatch-over-one-mebibyte",
            repo(vec![
                local(&dispatcher(GRIM_HOOK)),
                write("dispatch.json", &oversize),
            ]),
        ),
        (
            "doctor-guard-dispatch-not-json",
            repo(vec![
                local(&dispatcher(GRIM_HOOK)),
                write("dispatch.json", "{"),
            ]),
        ),
        (
            "doctor-guard-dispatch-hooks-not-a-list",
            repo(vec![
                local(&dispatcher(GRIM_HOOK)),
                write("dispatch.json", r#"{"roots": {"tok": {"hooks": 3}}}"#),
            ]),
        ),
        (
            "doctor-guard-dispatch-roots-missing",
            repo(vec![
                local(&dispatcher(GRIM_HOOK)),
                write("dispatch.json", "{}"),
            ]),
        ),
        (
            "doctor-guard-second-hook-is-the-right-one",
            repo(vec![
                local(&json!({"hooks": {"PreToolUse": [
                    {"hooks": [{"command": "./grim-hook claude PreToolUse gone", "com.grimoire.managed": "hook-dispatcher"}]},
                    {"hooks": [{"command": GRIM_HOOK, "com.grimoire.managed": "hook-dispatcher"}]}
                ]}})),
                write(
                    "dispatch.json",
                    r#"{"roots": {"tok": {"hooks": [3, {"artifact": "hex-guard"}]}}}"#,
                ),
            ]),
        ),
    ])
}

// --- finder and adversary ------------------------------------------------------------

fn preferences(yaml: &str) -> String {
    format!(
        "# hex\n\n## Pointers\n\n- Plans: `.agents/plans/`\n\n## Preferences\n\n```yaml\n{yaml}\n```\n"
    )
}

fn skill(path: &str) -> Step {
    write(&format!("{path}/SKILL.md"), "---\nname: x\n---\n")
}

fn finder_and_adversary() -> Vec<Scenario> {
    let finder = |name: &str| {
        preferences(&format!(
            "finder:\n  skill: {name}\n  high: --depth 2\n  xhigh: --depth 3"
        ))
    };
    let adversary = |value: &str| preferences(&format!("adversary: {value}"));
    reads(vec![
        (
            "doctor-finder-skill-in-the-project",
            with_memory(&finder("sweep"), vec![skill(".claude/skills/sweep")]),
        ),
        (
            "doctor-finder-skill-in-the-home",
            with_memory(
                &finder("sweep"),
                vec![skill("../home/.claude/skills/sweep")],
            ),
        ),
        (
            "doctor-finder-skill-not-found",
            with_memory(&finder("sweep"), vec![]),
        ),
        (
            "doctor-finder-skill-is-a-file",
            with_memory(
                &finder("sweep"),
                vec![write(".claude/skills/sweep", "not a directory\n")],
            ),
        ),
        (
            "doctor-finder-name-with-a-dot",
            with_memory(&finder("a.b:c"), vec![skill(".claude/skills/a.b:c")]),
        ),
        (
            "doctor-finder-invalid-config",
            with_memory(&preferences("finder:\n  skill: sweep"), vec![]),
        ),
        (
            "doctor-adversary-unset",
            with_memory(&preferences("limits:\n  loop-rounds: 1"), vec![]),
        ),
        (
            "doctor-adversary-none",
            with_memory(&adversary("none"), vec![]),
        ),
        (
            "doctor-adversary-found",
            with_memory(&adversary("codex"), vec![skill(".claude/skills/codex")]),
        ),
        (
            "doctor-adversary-not-found",
            with_memory(&adversary("codex"), vec![]),
        ),
        (
            "doctor-adversary-list-all-found",
            with_memory(
                &adversary("[codex, gemini]"),
                vec![
                    skill(".claude/skills/codex"),
                    skill("../home/.claude/skills/gemini"),
                ],
            ),
        ),
        (
            "doctor-adversary-list-one-missing",
            with_memory(
                &adversary("[codex, gemini, third]"),
                vec![skill(".claude/skills/gemini")],
            ),
        ),
        (
            "doctor-adversary-invalid-config",
            with_memory(&adversary("5"), vec![]),
        ),
        (
            "doctor-finder-and-adversary-found",
            with_memory(
                &preferences("adversary: codex\nfinder:\n  skill: sweep\n  high: a\n  xhigh: b"),
                vec![skill(".claude/skills/codex"), skill(".claude/skills/sweep")],
            ),
        ),
    ])
}

fn flags() -> Vec<Scenario> {
    vec![
        calls(
            "doctor-unknown-flag",
            repo(vec![]),
            &[("bogus", &["--root", "{root}", "doctor", "--bogus"])],
        ),
        calls(
            "doctor-explicit-json-flag",
            repo(vec![]),
            &[("explicit", &["--root", "{root}", "doctor", "--json"])],
        )
        .with_masks(machine_masks(true)),
    ]
}

// --- --fix ---------------------------------------------------------------------------

const SETTINGS_PATH: &str = "<FIXTURE>/repo/.claude/settings.local.json";
const DRIVER_PATH: &str = "<FIXTURE>/repo/.claude/workflows/hex-drive.js";
const UNATTENDED_NOTE: &str = "an unattended run also needs allow rules for the project's own test and build commands, which doctor cannot know";
const GUARD_DETAIL: &str = "no grim dispatcher entry with hex-guard in the project or global Claude settings; grim's other clients and scopes cannot be read from here";

/// The reason on every run whose answer the binary gives differently from the oracle after a write.
const AFTER_FIX: &str = "adr_0029 C-2904: --fix writes the compiled invocation, which a debug HEX_INVOCATION build does not read back as its allow rule";
/// The reason on a run that starts from an earlier fix's rule.
const REPLACES: &str = "adr_0029 C-2905: --fix replaces a rule an earlier fix wrote, which the Python spine keeps, so only the binary's answer is declared";

/// What a `doctor --fix` run on the plain repository prints after its writes.
#[derive(Clone, Copy)]
struct After {
    /// `Workflow(hex-drive)` is in the allow list.
    workflow_allowed: bool,
    /// The paths written, in order.
    written: &'static [&'static str],
    /// The paths left unchanged, in order.
    unchanged: &'static [&'static str],
}

const SETTINGS_AND_DRIVER: After = After {
    workflow_allowed: false,
    written: &[SETTINGS_PATH, DRIVER_PATH],
    unchanged: &[],
};
const NOTHING_LEFT: After = After {
    workflow_allowed: false,
    written: &[],
    unchanged: &[SETTINGS_PATH, DRIVER_PATH],
};

impl After {
    fn with_workflow(self) -> Self {
        Self {
            workflow_allowed: true,
            ..self
        }
    }

    fn checks(self) -> Vec<(&'static str, &'static str, String)> {
        let unattended = if self.workflow_allowed {
            ("ok", format!("all present; {UNATTENDED_NOTE}"))
        } else {
            (
                "warn",
                format!("missing from permissions.allow: Workflow(hex-drive); {UNATTENDED_NOTE}"),
            )
        };
        vec![
            ("sandbox", "unknown", "not discoverable: no settings file sets sandbox.enabled".to_owned()),
            ("git-version", "ok", "masked".to_owned()),
            ("forge-merge", "unknown", "no forge detected: the merge control cannot be checked".to_owned()),
            ("allow-rule", "warn", "missing from permissions.allow: Bash(<HEX> *)".to_owned()),
            ("unattended", unattended.0, unattended.1),
            ("ignore-local", "warn", "not ignored: worktree home (.agents/worktrees/). Add the ignore line (memory.md > Version control)".to_owned()),
            ("ignore-versioned", "ok", "no versioned home is ignored (10 probes)".to_owned()),
            ("pointers", "ok", "no hex.md: nothing to check".to_owned()),
            ("driver", "ok", ".claude/workflows/hex-drive.js matches the shipped driver".to_owned()),
            ("rewrite-hook", "ok", "no unmanaged PreToolUse hook covers Bash".to_owned()),
            ("guard", "unknown", GUARD_DETAIL.to_owned()),
            ("finder", "ok", "none: no finder configured, the panel runs".to_owned()),
            ("adversary", "ok", "unset: the adversary contract's per-tier default applies".to_owned()),
        ]
    }

    /// The JSON the binary prints.
    fn json(self) -> Value {
        let checks: Vec<Value> = self
            .checks()
            .into_iter()
            .map(|(id, status, detail)| json!({"id": id, "status": status, "detail": detail}))
            .collect();
        json!({
            "ok": true,
            "command": "doctor",
            "checks": checks,
            "would_write": {"allow_rule": "Bash(<HEX> *)", "files": [SETTINGS_PATH]},
            "missing_permissions": if self.workflow_allowed { json!([]) } else { json!(["Workflow(hex-drive)"]) },
            "fix": {"written": self.written, "unchanged": self.unchanged, "refused": null},
            "guard": {"state": "unknown", "scope": null, "detail": GUARD_DETAIL},
        })
    }

    /// The text the binary prints.
    fn text(self) -> String {
        let mut lines: Vec<String> = self
            .checks()
            .into_iter()
            .map(|(id, status, detail)| format!("doctor: {status} {id}: {detail}"))
            .collect();
        lines.extend(
            self.written
                .iter()
                .map(|p| format!("doctor --fix: wrote {p}")),
        );
        lines.extend(
            self.unchanged
                .iter()
                .map(|p| format!("doctor --fix: unchanged {p}")),
        );
        if self.written.is_empty() {
            lines.push("doctor --fix: nothing to write".to_owned());
        }
        lines.join("\n") + "\n"
    }
}

fn fix_probes() -> Vec<Probe> {
    vec![
        Probe::file("settings", LOCAL),
        Probe::dir("claude-dir", ".claude"),
        Probe::dir("workflows-dir", ".claude/workflows"),
    ]
}

/// Declares the binary's expected stdout (exit 0) for the scenario's first two invocations.
fn declare(sc: &mut Scenario, stdouts: [String; 2], reason: &str) {
    for (inv, stdout) in sc.invocations.iter_mut().zip(stdouts) {
        inv.divergence = Some(Divergence::exit(0, &stdout, reason));
    }
}

/// `doctor --fix` in JSON, then `doctor --fi` in text, on one fixture per side.
fn fixing(name: &str, spec: FixtureSpec, first: After, second: After) -> Scenario {
    let mut sc = calls(
        name,
        spec,
        &[("fix", &["--root", "{root}", "doctor", "--fix"])],
    );
    let text = sc.invocations.remove(1);
    let mut abbreviated = text;
    abbreviated.argv = ["--root", "{root}", "doctor", "--fi"]
        .map(String::from)
        .to_vec();
    "fix-abbreviated-text".clone_into(&mut abbreviated.name);
    sc.invocations.push(abbreviated);
    declare(
        &mut sc,
        [first.json().to_string(), second.text()],
        AFTER_FIX,
    );
    sc.per_side()
        .with_probes(fix_probes())
        .with_masks(machine_masks(true))
}

fn refused(name: &str, spec: FixtureSpec) -> Scenario {
    calls(
        name,
        spec,
        &[("fix", &["--root", "{root}", "doctor", "--fix"])],
    )
    .per_side()
    .with_probes(fix_probes())
    .with_masks(
        [
            machine_masks(true),
            vec![Mask::Regex(PARSER_MESSAGE.to_owned())],
        ]
        .concat(),
    )
}

fn fix_parity() -> Vec<Scenario> {
    let existing = json!({
        "env": {"A": "é", "ratio": 1.5, "n": 12},
        "permissions": {"deny": ["Bash(rm *)"], "allow": ["Bash(ls *)", "Workflow(hex-drive)"], "ask": []},
        "extra": {},
        "list": [1, [2, {"k": null}], true]
    });
    let duplicate =
        r#"{"permissions": {"allow": ["Bash(ls *)"], "allow": ["Bash(cat *)"]}, "a": 1, "a": 2}"#;
    vec![
        fixing(
            "doctor-fix-fresh",
            repo(vec![]),
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        fixing(
            "doctor-fix-keeps-existing-settings",
            repo(vec![local(&existing)]),
            SETTINGS_AND_DRIVER.with_workflow(),
            NOTHING_LEFT.with_workflow(),
        ),
        fixing(
            "doctor-fix-duplicate-keys-in-settings",
            repo(vec![write(LOCAL, duplicate)]),
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        fixing(
            "doctor-fix-empty-object-settings",
            repo(vec![write(LOCAL, "{}")]),
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        fixing(
            "doctor-fix-stale-driver",
            repo(vec![write(DRIVER, "// old\n")]),
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        fixing(
            "doctor-fix-current-driver",
            repo(vec![write(DRIVER, DRIVE_JS)]),
            After {
                written: &[SETTINGS_PATH],
                unchanged: &[DRIVER_PATH],
                ..SETTINGS_AND_DRIVER
            },
            NOTHING_LEFT,
        ),
        fixing(
            "doctor-fix-settings-link-inside-the-project",
            repo(vec![
                write("elsewhere.json", r#"{"keep": true}"#),
                symlink(LOCAL, "../elsewhere.json"),
            ]),
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        fixing(
            "doctor-fix-dangling-settings-link",
            repo(vec![symlink(LOCAL, "nowhere.json")]),
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
    ]
}

fn fix_refusals() -> Vec<Scenario> {
    vec![
        refused(
            "doctor-fix-refuses-invalid-json",
            repo(vec![write(LOCAL, "{ nope")]),
        ),
        refused(
            "doctor-fix-refuses-an-array",
            repo(vec![write(LOCAL, "[1]")]),
        ),
        refused(
            "doctor-fix-refuses-an-empty-file",
            repo(vec![write(LOCAL, "")]),
        ),
        refused(
            "doctor-fix-refuses-permissions-that-is-not-an-object",
            repo(vec![local(&json!({"permissions": []}))]),
        ),
        refused(
            "doctor-fix-refuses-allow-that-is-not-a-list",
            repo(vec![local(&permissions(&json!({"a": 1})))]),
        ),
        refused(
            "doctor-fix-refuses-a-settings-link-out-of-the-project",
            repo(vec![symlink(LOCAL, "../../outside.json")]),
        ),
        refused(
            "doctor-fix-refuses-a-claude-link-out-of-the-project",
            repo(vec![symlink(".claude", "../outside-claude")]),
        ),
        refused(
            "doctor-fix-refuses-a-driver-link-out-of-the-project",
            repo(vec![symlink(DRIVER, "../../../outside.js")]),
        ),
        refused(
            "doctor-fix-refuses-a-workflows-link-out-of-the-project",
            repo(vec![symlink(
                ".claude/workflows",
                "../../outside-workflows",
            )]),
        ),
    ]
}

/// The binary's answers to `doctor --fix` when the file already holds `rules`: the
/// recorded golden keeps those rules and adds its own, so the answer is declared whole.
fn binary_only(name: &str, rules: &[String], first: After, second: After) -> Scenario {
    let seed = local(&json!({
        "permissions": {"allow": rules, "deny": ["Bash(rm *)"]},
        "model": "opus"
    }));
    let mut sc = calls(
        name,
        repo(vec![seed]),
        &[("fix", &["--root", "{root}", "doctor", "--fix"])],
    );
    declare(&mut sc, [first.json().to_string(), second.text()], REPLACES);
    sc.per_side().with_masks(machine_masks(true))
}

fn binary_only_scenarios() -> Vec<Scenario> {
    let old_spine = vec![
        "Bash(ls *)".to_owned(),
        "Bash(python3 /old/place/hex-core/scripts/hex.py *)".to_owned(),
        "Bash(python3 /other/hex.py:*)".to_owned(),
    ];
    let older = vec![
        "Bash(ocx package exec ocx.sh/arcana/hex:0.0.1 -- hex *)".to_owned(),
        "Bash(ocx package exec ocx.sh/arcana/hex:9.9.9 -- hex *)".to_owned(),
        "Bash(ocx package exec ocx.sh/arcana/hex:0.0.1 -- hexagon *)".to_owned(),
    ];
    let current = vec![format!(
        "Bash(ocx package exec ocx.sh/arcana/hex:{} -- hex *)",
        env!("CARGO_PKG_VERSION")
    )];
    vec![
        binary_only(
            "doctor-fix-replaces-a-spine-rule",
            &old_spine,
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        binary_only(
            "doctor-fix-replaces-another-version-rule",
            &older,
            SETTINGS_AND_DRIVER,
            NOTHING_LEFT,
        ),
        binary_only(
            "doctor-fix-keeps-the-current-rule",
            &current,
            After {
                written: &[DRIVER_PATH],
                unchanged: &[SETTINGS_PATH],
                ..SETTINGS_AND_DRIVER
            },
            NOTHING_LEFT,
        ),
    ]
}

/// Every `doctor` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        base(),
        sandbox(),
        git_versions(),
        forge(),
        allow_rules(),
        ignores(),
        pointers(),
        driver(),
        rewrite_hooks(),
        guard(),
        finder_and_adversary(),
        flags(),
        fix_parity(),
        fix_refusals(),
        binary_only_scenarios(),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::compare::{Side, normalise_side};
    use crate::scenarios::{Mode, Program};
    use crate::{Fixture, Oracle};

    fn names_are_slugs(sc: &Scenario) {
        let slug = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        assert!(slug(&sc.name), "{}", sc.name);
        assert!(sc.invocations.iter().all(|i| slug(&i.name)), "{}", sc.name);
    }

    #[test]
    fn names_are_unique_slugs() {
        let mut seen = BTreeSet::new();
        for sc in all() {
            assert!(seen.insert(sc.name.clone()), "duplicate {}", sc.name);
            names_are_slugs(&sc);
        }
    }

    #[test]
    fn every_divergence_is_declared_with_a_valid_reason() {
        for sc in all() {
            for inv in &sc.invocations {
                if let Some(d) = &inv.divergence {
                    assert!(d.reason_is_valid(), "{}/{}", sc.name, inv.name);
                }
            }
        }
        let declared = all()
            .iter()
            .flat_map(|s| s.invocations.iter())
            .filter(|i| i.divergence.is_some())
            .count();
        assert!(declared >= 20, "the --fix divergences are declared");
    }

    #[test]
    fn the_replacement_scenarios_are_declared_for_the_binary_alone() {
        let names: Vec<_> = binary_only_scenarios()
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names.len(), 3);
        for sc in binary_only_scenarios() {
            assert!(
                sc.invocations
                    .iter()
                    .all(|i| matches!(i.divergence, Some(Divergence::Exit { code: 0, .. }))),
                "{}",
                sc.name
            );
        }
    }

    /// What the oracle answered, with the lines that differ by design removed.
    fn essence(text: &str, mode: Mode) -> String {
        match mode {
            Mode::Text => text
                .lines()
                .filter(|l| {
                    !(l.contains(" allow-rule: ")
                        || l.contains(" git-version: ")
                        || l.starts_with("doctor --fix:"))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Mode::Json => {
                let mut v: Value = serde_json::from_str(text).expect("json");
                v["checks"] = Value::Array(
                    v["checks"]
                        .as_array()
                        .expect("checks")
                        .iter()
                        .filter(|c| !matches!(c["id"].as_str(), Some("allow-rule" | "git-version")))
                        .cloned()
                        .collect(),
                );
                v.as_object_mut().expect("object").remove("fix");
                v.to_string()
            }
        }
    }

    /// False where the fixture cannot exist on Windows: a skill directory `a.b:c` (a
    /// Windows file name cannot hold `:`) or a symlink step (the fixture makes symlinks on Unix only).
    fn buildable_here(sc: &Scenario) -> bool {
        let symlinks = sc
            .spec
            .steps
            .iter()
            .any(|step| matches!(step, Step::Symlink { .. }));
        !(cfg!(windows) && (sc.name == "doctor-finder-name-with-a-dot" || symlinks))
    }

    /// Every invocation has a golden answer, the check ids all show up with the
    /// statuses the catalogue means to reach, and each declared answer has the oracle's shape
    /// everywhere except the allow-rule check, the git version and the `--fix` result.
    #[test]
    fn the_oracle_answers_every_invocation_and_the_declared_answers_match_its_shape() {
        let oracle = Oracle::from_env();
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut problems = Vec::new();
        for sc in all().into_iter().filter(buildable_here) {
            let fixture = Fixture::build(&sc.spec).unwrap_or_else(|e| panic!("{}: {e}", sc.name));
            let fixture_b = Fixture::build(&sc.spec).unwrap_or_else(|e| panic!("{}: {e}", sc.name));
            for inv in &sc.invocations {
                assert_eq!(inv.program, Program::Spine);
                let out = oracle
                    .answer(&sc, inv, &fixture)
                    .unwrap_or_else(|e| panic!("{}/{}: {e}", sc.name, inv.name));
                let what = format!("{}/{} -> {} {}", sc.name, inv.name, out.code, out.stderr);
                if sc.name == "doctor-unknown-flag" {
                    if (out.code, out.stdout.as_str()) != (2, "") {
                        problems.push(what);
                    }
                    continue;
                }
                if !matches!(out.code, 0 | 1) {
                    problems.push(what);
                    continue;
                }
                match inv.mode {
                    Mode::Json => {
                        let v: Value = serde_json::from_str(&out.stdout)
                            .unwrap_or_else(|e| panic!("{what}: {e}"));
                        assert_eq!(v["command"], "doctor", "{what}");
                        for c in v["checks"].as_array().expect("checks") {
                            seen.insert((
                                c["id"].as_str().unwrap_or("").to_owned(),
                                c["status"].as_str().unwrap_or("").to_owned(),
                            ));
                        }
                    }
                    Mode::Text => assert!(
                        out.stdout.starts_with("doctor: ")
                            || sc.name == "doctor-explicit-json-flag",
                        "{what}"
                    ),
                }
                let Some(Divergence::Exit { stdout, .. }) = &inv.divergence else {
                    continue;
                };
                if sc.name.starts_with("doctor-fix-replaces")
                    || sc.name == "doctor-fix-keeps-the-current-rule"
                {
                    // The oracle's checks before its own write read the seeded rules; only the
                    // declared answer's shape is compared, below.
                }
                let (got, want) = (
                    normalise_side(&out.stdout, &fixture, Side::Oracle),
                    normalise_side(stdout, &fixture_b, Side::Oracle),
                );
                // `ignore-versioned` and the like are equal on both; the allow rule, the git
                // version and the --fix result differ by design.
                let (got, want) = (essence(&got, inv.mode), essence(&want, inv.mode));
                let unattended_differs = sc.name == "doctor-fix-keeps-existing-settings";
                if got != want && !unattended_differs {
                    problems.push(format!(
                        "{}/{}: shape\n{got}\n---\n{want}",
                        sc.name, inv.name
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        let reached = |id: &str, status: &str| seen.contains(&(id.to_owned(), status.to_owned()));
        let wanted = [
            ("sandbox", "ok"),
            ("sandbox", "warn"),
            ("sandbox", "unknown"),
            ("git-version", "ok"),
            ("git-version", "fail"),
            ("git-version", "unknown"),
            ("forge-merge", "ok"),
            ("forge-merge", "warn"),
            ("forge-merge", "unknown"),
            ("allow-rule", "ok"),
            ("allow-rule", "warn"),
            ("unattended", "ok"),
            ("unattended", "warn"),
            ("ignore-local", "ok"),
            ("ignore-local", "warn"),
            ("ignore-local", "unknown"),
            ("ignore-versioned", "ok"),
            ("ignore-versioned", "warn"),
            ("ignore-versioned", "unknown"),
            ("pointers", "ok"),
            ("pointers", "warn"),
            ("driver", "ok"),
            ("driver", "warn"),
            ("rewrite-hook", "ok"),
            ("rewrite-hook", "warn"),
            ("guard", "ok"),
            ("guard", "unknown"),
            ("finder", "ok"),
            ("finder", "warn"),
            ("adversary", "ok"),
            ("adversary", "warn"),
        ];
        let missing: Vec<_> = wanted.iter().filter(|(i, s)| !reached(i, s)).collect();
        assert!(missing.is_empty(), "no scenario reaches {missing:?}");
    }
}
