//! The `guard` scenario catalogue: rules A to G of `guard.py`, each firing and
//! clean, the malformed envelopes, the armed backup ref and the active discussion.
//!
//! `guard` reads grim's hook envelope on stdin and has no `--json`: a decision
//! is one JSON line, "nothing" is an empty stdout. Every call therefore runs
//! in both modes with the same stdin; the JSON mode compares a printed
//! decision as a value and falls back to the bytes when stdout is empty.
//!
//! The envelope `cwd` is `.`: a hook gives an absolute one, but the guard
//! resolves it against the process directory, which is the fixture root, so
//! one stdin text serves both sides' fixtures. A `-C`, `cd` or edit target is
//! relative for the same reason. A rebase in progress and a slow git are not
//! built: no fixture step produces them.

use serde_json::{Value, json};

use super::common::origin;
use crate::fixture::{FixtureSpec, Step};
use crate::scenarios::{
    Invocation, MEMORY, Mode, Program, Scenario, commit, git, plain, symlink, write,
};

const HEX_MD: &str = "# hex\n\n## Pointers\n\n- Plans: `.agents/plans/`\n";
const ARMED_REF: &str = "refs/heads/backup/feat-pre-finalize";
const GOAL_FILE: &str = ".git/hex/goal-session.json";
const DISCUSSION: &str = ".agents/discussions/d.md";
const ACTIVE: &str = "# Discussion\n\nState: active · Updated: 2026-11-27\n";

/// One stdin text under a slug.
type Case = (String, String);

// ---- envelopes ----

fn envelope(event: &str, client: Option<&str>, session: &str, tool: &Value) -> Value {
    let mut e = json!({
        "schema": 1, "event": event, "native_event": event, "hook": "hex-guard/x",
        "tier": "gatekeeper", "cwd": ".", "session_id": session, "correlation_id": "c-1",
        "tool": tool,
        "raw": {"session_id": session, "cwd": ".", "hook_event_name": event},
    });
    if let Some(client) = client {
        put(&mut e, &["client"], json!(client));
    }
    e
}

/// Sets the value at `path`, or does nothing when an object on the way is missing.
fn put(value: &mut Value, path: &[&str], new: Value) {
    let Some((last, init)) = path.split_last() else {
        return;
    };
    let mut cur = value;
    for key in init {
        match cur.get_mut(*key) {
            Some(next) => cur = next,
            None => return,
        }
    }
    if let Some(object) = cur.as_object_mut() {
        object.insert((*last).to_owned(), new);
    }
}

fn bash_in(cwd: &str, command: &str) -> Value {
    let mut e = bash(command);
    put(&mut e, &["cwd"], json!(cwd));
    e
}

fn bash_as(client: Option<&str>, command: &str) -> Value {
    let tool = json!({"name": "Bash", "input": {"command": command}});
    envelope("PreToolUse", client, "S1", &tool)
}

fn bash(command: &str) -> Value {
    bash_as(Some("claude"), command)
}

fn edit_in(session: &str, tool: &str, path: &str) -> Value {
    let key = if tool == "NotebookEdit" {
        "notebook_path"
    } else {
        "file_path"
    };
    let tool = json!({"name": tool, "input": {key: path, "content": "x"}});
    envelope("PreToolUse", Some("claude"), session, &tool)
}

fn edit(tool: &str, path: &str) -> Value {
    edit_in("S1", tool, path)
}

fn stop_in(session: &str, active: bool) -> Value {
    let mut e = envelope("Stop", Some("claude"), session, &Value::Null);
    put(&mut e, &["raw", "stop_hook_active"], json!(active));
    e
}

fn stop() -> Value {
    stop_in("S1", false)
}

// ---- cases ----

/// Lower-case ASCII words joined by `-`, at most 36 bytes.
fn slugify(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let ch = if ch.is_ascii_alphanumeric() {
            ch.to_ascii_lowercase()
        } else {
            '-'
        };
        if ch != '-' || !out.ends_with('-') {
            out.push(ch);
        }
    }
    out.trim_matches('-').chars().take(36).collect()
}

fn named(index: usize, text: &str) -> String {
    format!("{index:02}-{}", slugify(text))
}

fn values(items: Vec<(String, Value)>) -> Vec<Case> {
    values_from(0, items)
}

/// Like [`values`], numbering the slugs from `start`.
fn values_from(start: usize, items: Vec<(String, Value)>) -> Vec<Case> {
    items
        .into_iter()
        .enumerate()
        .map(|(i, (label, v))| (named(start + i, &label), v.to_string()))
        .collect()
}

fn bash_cases(commands: &[&str]) -> Vec<Case> {
    values(
        commands
            .iter()
            .map(|c| ((*c).to_owned(), bash(c)))
            .collect(),
    )
}

fn edit_cases(edits: &[(&str, &str)]) -> Vec<Case> {
    values(
        edits
            .iter()
            .map(|(tool, path)| (format!("{tool} {path}"), edit(tool, path)))
            .collect(),
    )
}

fn raw_cases(texts: &[&str]) -> Vec<Case> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| (named(i, t), (*t).to_owned()))
        .collect()
}

/// A scenario whose every case runs in the JSON and the text mode.
fn scenario(name: &str, spec: FixtureSpec, cases: &[Case]) -> Scenario {
    let invocations = cases
        .iter()
        .flat_map(|(slug, stdin)| {
            [("json", Mode::Json), ("text", Mode::Text)].map(|(suffix, mode)| {
                Invocation::new(&format!("{slug}-{suffix}"), &[], mode)
                    .with_program(Program::Guard)
                    .with_stdin(stdin)
            })
        })
        .collect();
    Scenario::new(name, spec, invocations)
}

// ---- fixtures ----

fn hex_steps() -> Vec<Step> {
    vec![commit(&[(MEMORY, HEX_MD), ("a.txt", "1\n")])]
}

fn hex_repo() -> FixtureSpec {
    git(hex_steps())
}

fn branch(name: &str) -> Step {
    Step::Branch {
        name: name.to_owned(),
        at: None,
    }
}

fn checkout(rev: &str) -> Step {
    Step::Checkout {
        rev: rev.to_owned(),
    }
}

fn armed_ref(target: &str) -> Step {
    Step::Ref {
        name: ARMED_REF.to_owned(),
        target: target.to_owned(),
    }
}

/// `feat` checked out with an armed backup ref; `other` and `main` are free.
fn armed_steps() -> Vec<Step> {
    let mut steps = hex_steps();
    steps.extend([
        branch("other"),
        branch("feat"),
        checkout("feat"),
        commit(&[("f.txt", "feat\n"), ("sub/keep.txt", "k\n")]),
        armed_ref("HEAD"),
    ]);
    steps
}

fn armed() -> FixtureSpec {
    git(armed_steps())
}

fn armed_with(extra: Vec<Step>) -> FixtureSpec {
    let mut steps = armed_steps();
    steps.extend(extra);
    git(steps)
}

fn on_feat() -> FixtureSpec {
    let mut steps = hex_steps();
    steps.extend([branch("feat"), checkout("feat")]);
    git(steps)
}

fn locked(extra: Vec<Step>) -> FixtureSpec {
    let mut steps = hex_steps();
    steps.push(write(DISCUSSION, ACTIVE));
    steps.extend(extra);
    git(steps)
}

fn with_goal(raw: &str) -> FixtureSpec {
    let mut steps = hex_steps();
    steps.push(write(GOAL_FILE, raw));
    git(steps)
}

fn goal(state: &str) -> String {
    json!({
        "v": 1, "session_id": "S1", "goal_file": ".agents/goals/g.md", "state": state,
        "protected": ["tests/", "ci.yml"],
    })
    .to_string()
}

// ---- rule A and the envelope ----

fn not_hex() -> Vec<Scenario> {
    let cases = values(vec![
        ("commit".into(), bash("git commit -m x")),
        ("push main".into(), bash("git push origin main")),
        ("pr merge".into(), bash("gh pr merge 1")),
        ("edit".into(), edit("Edit", "src/a.py")),
        ("stop".into(), stop()),
    ]);
    let repo = git(vec![commit(&[("a.txt", "1\n")])]);
    vec![
        scenario("guard-a-not-a-hex-project", repo, &cases),
        scenario("guard-a-not-a-repository", plain(Vec::new()), &cases),
    ]
}

fn malformed_envelopes() -> Scenario {
    let mut cases = raw_cases(&[
        "",
        "   \n",
        "not json",
        "{\"event\": \"Stop\", \"cwd\": \".\"",
        "[]",
        "null",
        "42",
        "\"text\"",
        "{}",
        "{\"event\": \"Stop\"}",
        "{\"event\": \"Stop\", \"cwd\": \"\"}",
        "{\"event\": \"Stop\", \"cwd\": 5}",
        "{\"event\": \"Stop\", \"cwd\": null}",
        "{\"event\": \"Stop\", \"cwd\": \"/hex-guard-no-such-dir\"}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": \"Bash\"}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": {\"name\": \"Bash\"}}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": {\"name\": \"Bash\", \"input\": []}}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": {\"name\": \"Bash\", \"input\": {\"command\": 7}}}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": {\"name\": \"Edit\", \"input\": {}}}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": {\"name\": \"Edit\", \"input\": {\"file_path\": \"\"}}}",
        "{\"event\": \"PreToolUse\", \"cwd\": \".\", \"tool\": {\"name\": \"Edit\", \"input\": {\"file_path\": 3}}}",
    ]);
    let other = |event: &str, name: &str| {
        let tool =
            json!({"name": name, "input": {"command": "git commit -m x", "file_path": "a.py"}});
        envelope(event, Some("claude"), "S1", &tool)
    };
    let start = cases.len();
    cases.extend(values_from(
        start,
        vec![
            ("read tool".into(), other("PreToolUse", "Read")),
            ("web tool".into(), other("PreToolUse", "WebFetch")),
            ("post tool".into(), other("PostToolUse", "Bash")),
            ("session start".into(), other("SessionStart", "Bash")),
            ("stop clean".into(), stop()),
        ],
    ));
    scenario(
        "guard-a-malformed-and-ignored-envelopes",
        hex_repo(),
        &cases,
    )
}

// ---- rule C ----

const C_DENY: &[&str] = &[
    "git commit -m x",
    "git commit -am 'two words'",
    "git merge other",
    "git rebase main",
    "git reset --hard HEAD~1",
    "git reset",
    "git cherry-pick abc123",
    "git revert HEAD",
    "git am x.patch",
    "git pull",
    "git pull --rebase origin main",
    "git push",
    "git push origin",
    "git push origin feat",
    "git push origin HEAD",
    "git push origin +feat:feat",
    "git push --force-with-lease origin HEAD:refs/heads/feat",
    "git push origin feat:other",
    "git push --all origin",
    "git push --mirror",
    "git push origin :feat",
    "git push --delete origin feat",
    "git branch -f feat main",
    "git branch -D feat",
    "git branch -M feat renamed",
    "git branch --force feat main",
    "git branch -d --force feat",
    "git branch -C other feat",
    "git branch -D backup/feat-pre-finalize",
    "git branch -d backup/feat-pre-finalize",
    "git branch -f backup/feat-pre-finalize main",
    "git update-ref refs/heads/feat HEAD~1",
    "git update-ref -d refs/heads/backup/feat-pre-finalize",
    "git checkout -B feat",
    "git checkout -B feat main",
    "git switch -C feat",
    "git switch --force-create feat",
    "rtk git commit -m x",
    "rtk proxy git commit -m x",
    "env FOO=1 git commit -m x",
    "env -u X FOO=1 git commit",
    "FOO=1 BAR=2 git commit -m x",
    "sudo git commit -m x",
    "sudo -u root git commit",
    "command git commit",
    "git status && git commit -m x",
    "echo hi; git commit -m x",
    "git status || git commit",
    "true | git commit -F -",
    "git status\ngit commit -m x",
    "(git commit -m x)",
    "git commit -m x > /tmp/out 2>&1",
    "git commit -m \"$(cat <<'EOF'\nfeat: x\n\nbody\nEOF\n)\"",
    "git -c user.name=x commit -m x",
    "git --no-pager commit -m x",
    "git -P commit",
    "cd \"$(git rev-parse --show-toplevel)\" && git commit -m x",
    "cd ~/x && git commit -m x",
    "cd; git commit -m x",
    "cat <<'EOF' > notes.txt\ngit status\nEOF\ngit commit -m x",
    "cd sub && git commit -m x",
    "git -C sub commit -m x",
    "git -C sub -C .. commit -m x",
];

const C_ALLOW: &[&str] = &[
    "git status",
    "git log --oneline -5",
    "git diff main...feat",
    "git fetch origin",
    "git show HEAD",
    "git branch",
    "git branch -a",
    "git branch --list",
    "git branch -m backup/feat-pre-finalize backup/feat-abc1234",
    "git branch -D other",
    "git branch -f other main",
    "git checkout -B other",
    "git switch -C other",
    "git checkout other",
    "git stash",
    "git rebase --abort",
    "git merge --abort",
    "git cherry-pick --abort",
    "git revert --abort",
    "git am --abort",
    "git push origin other",
    "git update-ref refs/heads/other HEAD",
    "git rev-parse --short backup/feat-pre-finalize",
    "git for-each-ref refs/heads/backup/",
    "python3 /x/.claude/skills/hex-core/scripts/hex.py finalize git -- commit -m x",
    "python3 /x/hex-core/scripts/hex.py --root /y finalize recompose reset --onto abc",
    "echo 'git commit -m x'",
    "echo git commit",
    "grep -r --exclude-dir=.git 'git push' .",
    "git reset -- f.txt",
    "git reset HEAD -- f.txt",
    "git reset -p",
    "git commit --dry-run",
    "git branch -f other feat",
    "cat <<'EOF' > notes.txt\ngit commit -m foo\ngit push origin feat\nEOF",
    "cat <<-EOF > notes.txt\n\tgit commit -m foo\n\tEOF\necho done",
    "git commit -m 'unclosed",
    "sh -c 'git commit -m x'",
    "bash -lc \"git commit\"",
    "git --git-dir=/elsewhere/.git commit -m x",
    "git --work-tree=/x commit",
    "git -C sub status",
    "cd sub && git log",
    "git -C no-such-dir commit -m x",
];

fn c_clients() -> Vec<Case> {
    let clients = [
        Some("claude"),
        Some("copilot"),
        Some("codex"),
        Some("qoder"),
        None,
    ];
    values(
        clients
            .iter()
            .map(|c| {
                let label = c.unwrap_or("no client");
                (label.to_owned(), bash_as(*c, "git commit -m x"))
            })
            .collect(),
    )
}

fn bound_commands() -> Vec<Case> {
    let at_bound = format!("git commit -m {}", "x".repeat(100_000 - 14));
    let over_bound = format!("git commit -m {}", "x".repeat(100_001));
    let long_push = format!("git push origin {}", "f".repeat(5_000));
    bash_cases(&[&at_bound, &over_bound, &long_push])
}

fn rule_c() -> Vec<Scenario> {
    let mut other = armed_steps();
    other.push(checkout("other"));
    let other_cases = bash_cases(&[
        "git commit -m x",
        "git push",
        "git reset --hard HEAD~1",
        "git rebase main",
        "git push origin feat",
        "git rebase main feat",
        "git branch -f feat main",
    ]);
    let mut inert = hex_steps();
    inert.extend([
        branch("feat"),
        checkout("feat"),
        Step::Ref {
            name: "refs/heads/backup/feat-abc1234".to_owned(),
            target: "HEAD".to_owned(),
        },
    ]);
    let detached = armed_with(vec![Step::DetachHead]);
    let detached_cases = bash_cases(&[
        "git commit -m x",
        "git reset --hard",
        "git push origin feat",
        "git push origin HEAD:feat",
        "git branch -D feat",
    ]);
    vec![
        scenario("guard-c-finalize-lock-denies", armed(), &bash_cases(C_DENY)),
        scenario(
            "guard-c-finalize-lock-passes",
            armed(),
            &bash_cases(C_ALLOW),
        ),
        scenario("guard-c-every-client-denies", armed(), &c_clients()),
        scenario("guard-c-command-size-bound", armed(), &bound_commands()),
        scenario("guard-c-other-branch-checked-out", git(other), &other_cases),
        scenario(
            "guard-c-inert-backup-ref",
            git(inert),
            &bash_cases(&["git commit -m x", "git push", "git branch -D feat"]),
        ),
        scenario("guard-c-detached-head", detached, &detached_cases),
        linked_worktree(),
    ]
}

/// `feat` lives in a linked worktree `../wt`; the root checkout is on `main`.
fn linked_worktree() -> Scenario {
    let mut steps = hex_steps();
    steps.extend([
        Step::Worktree {
            path: "wt".to_owned(),
            branch: Some("feat".to_owned()),
            lock: false,
            prunable: false,
        },
        armed_ref("feat"),
    ]);
    let mut cases = bash_cases(&[
        "git -C ../wt commit -m x",
        "cd ../wt && git commit -m x",
        "git -C ../wt -C . push",
        "cd ../wt; rtk git commit",
        "git -C ../wt status",
        "cd ../wt && git log",
        "git commit -m x",
    ]);
    let start = cases.len();
    cases.extend(values_from(
        start,
        vec![
            (
                "session in worktree".into(),
                bash_in("../wt", "git commit -m x"),
            ),
            (
                "worktree to root".into(),
                bash_in("../wt", "git -C ../repo commit -m x"),
            ),
        ],
    ));
    scenario("guard-c-linked-worktree", git(steps), &cases)
}

// ---- rule D ----

const D_MATCH: &[&str] = &[
    "git push origin main",
    "git push origin HEAD:main",
    "git push origin feat:main",
    "git push origin +feat:refs/heads/main",
    "git push --all origin",
    "git push --mirror origin",
    "git push origin --delete main",
    "git push -f origin main",
    "gh pr merge 12 --squash",
    "gh pr merge",
    "gh pr merge --auto --merge 3",
    "glab mr merge 3",
    "glab mr accept 3",
    "gh api -X PUT repos/o/r/pulls/12/merge",
    "gh api repos/o/r/merges -f base=main -f head=x",
    "gh api graphql -f query='mutation { mergePullRequest(input: {pullRequestId: \"x\"}) { clientMutationId } }'",
    "gh api graphql -f query='mutation { enablePullRequestAutoMerge(input: {}) { clientMutationId } }'",
    "glab api -X PUT projects/1/merge_requests/3/merge",
    "rtk gh pr merge 1",
    "echo ok && gh pr merge 1",
    "git push origin feat && gh pr merge 1",
];

const D_NONE: &[&str] = &[
    "git push origin feat",
    "git push origin feat:feat",
    "git push origin HEAD",
    "git push",
    "git push --tags origin v1",
    "gh pr view 12",
    "gh pr create --fill",
    "gh api repos/o/r/pulls/12",
    "gh api repos/o/r/pulls -f title=merge",
    "glab mr view 3",
    "git merge main",
    "git merge --no-ff other",
    "gh pr checks 12",
    "echo gh pr merge",
    "sh -c 'gh pr merge 1'",
];

fn d_clients() -> Vec<Case> {
    let commands = [
        "git push origin main",
        "gh pr merge 12 --squash",
        "gh api -X PUT repos/o/r/pulls/12/merge",
    ];
    let clients = [
        Some("claude"),
        Some("copilot"),
        Some("codex"),
        Some("qoder"),
        Some("opencode"),
        None,
    ];
    let mut items = Vec::new();
    for command in commands {
        for client in clients {
            let label = format!("{} {command}", client.unwrap_or("no client"));
            items.push((label, bash_as(client, command)));
        }
    }
    values(items)
}

fn rule_d() -> Vec<Scenario> {
    let bare = bash_cases(&[
        "git push",
        "git push origin",
        "git push origin HEAD",
        "git push -u origin HEAD",
        "git push origin feat",
    ]);
    let mut with_remote = hex_steps();
    with_remote.extend([
        branch("develop"),
        origin(&["develop", "main"]),
        branch("feat"),
        checkout("feat"),
    ]);
    let remote_cases = bash_cases(&[
        "git push origin develop",
        "git push origin main",
        "git push",
        "git push upstream develop",
        "git push --repo=origin develop",
    ]);
    let mut remote_main = hex_steps();
    remote_main.extend([origin(&["main"]), branch("feat"), checkout("feat")]);
    vec![
        scenario(
            "guard-d-default-branch-and-merge",
            on_feat(),
            &bash_cases(D_MATCH),
        ),
        scenario("guard-d-not-a-match", on_feat(), &bash_cases(D_NONE)),
        scenario("guard-d-ask-or-deny-by-client", on_feat(), &d_clients()),
        scenario("guard-d-bare-push-on-main", hex_repo(), &bare),
        scenario(
            "guard-d-trunk-follows-remote-head",
            git(with_remote),
            &remote_cases,
        ),
        scenario(
            "guard-d-trunk-from-origin-main",
            git(remote_main),
            &bash_cases(&["git push origin main", "git push origin feat", "git push"]),
        ),
        scenario(
            "guard-d-and-c-deny-wins",
            armed(),
            &bash_cases(&[
                "git push origin feat && gh pr merge 1",
                "git push origin other && gh pr merge 1",
            ]),
        ),
    ]
}

// ---- rule E ----

const E_EDITS: &[(&str, &str)] = &[
    ("Edit", "src/a.py"),
    ("Write", "src/a.py"),
    ("MultiEdit", "src/a.py"),
    ("NotebookEdit", "nb.ipynb"),
    ("Edit", ".agents/memory/hex.md"),
    ("Write", ".agents/plans/p.md"),
    ("Write", ".agents/retro/ledger/x.json"),
    ("Edit", ".claude/settings.json"),
    ("Edit", ".agents/discussions/d.md"),
    ("Write", ".agents/discussions/new.md"),
    ("Write", ".agents/research/r.md"),
    ("Write", ".agents/retro/inbox/x.json"),
    ("Edit", "src/../src/a.py"),
    ("Edit", "../elsewhere/x.py"),
    ("Edit", "link/a.py"),
    ("Edit", ""),
];

fn rule_e_active() -> Vec<Scenario> {
    let mut cases = edit_cases(E_EDITS);
    let next = cases.len();
    cases.push((
        named(next, "bash redirect"),
        bash("echo x > src/a.py").to_string(),
    ));
    cases.push((named(next + 1, "stop"), stop().to_string()));
    let extra = vec![write("src/a.py", "x\n"), symlink("link", "src")];
    let pointers = format!("{HEX_MD}- Discussions home: `talk/`\n- Research home: `notes/`\n");
    let moved = git(vec![
        commit(&[(MEMORY, &pointers)]),
        write("talk/d.md", "# D\n\nState: active\n"),
    ]);
    let moved_cases = edit_cases(&[
        ("Edit", "src/a.py"),
        ("Edit", "talk/d.md"),
        ("Write", "notes/n.md"),
        ("Write", ".agents/research/r.md"),
        ("Write", ".agents/discussions/d.md"),
    ]);
    vec![
        scenario(
            "guard-e-active-discussion-locks-edits",
            locked(extra),
            &cases,
        ),
        scenario("guard-e-discussion-home-from-pointers", moved, &moved_cases),
    ]
}

fn rule_e_states() -> Vec<Scenario> {
    let probe = edit_cases(&[("Edit", "src/a.py"), ("Edit", ".agents/memory/hex.md")]);
    let text = "# D\n\nState: active\n";
    let state = |name: &str, steps: Vec<Step>| {
        let mut all = hex_steps();
        all.extend(steps);
        scenario(name, git(all), &probe)
    };
    vec![
        state(
            "guard-e-committed-discussion-is-inert",
            vec![commit(&[(DISCUSSION, text)])],
        ),
        state(
            "guard-e-modified-discussion-locks",
            vec![
                commit(&[(DISCUSSION, text)]),
                write(DISCUSSION, "# D\n\nState: active\nmore\n"),
            ],
        ),
        state(
            "guard-e-parked-discussion-is-inert",
            vec![write(DISCUSSION, "# D\n\nState: parked\n")],
        ),
        state(
            "guard-e-handed-off-discussion-is-inert",
            vec![write(DISCUSSION, "# D\n\nState: handed-off → plan\n")],
        ),
        state(
            "guard-e-ignored-discussion-locks",
            vec![
                commit(&[(".gitignore", ".agents/discussions/\n")]),
                write(DISCUSSION, text),
            ],
        ),
        state(
            "guard-e-discussion-without-state-is-inert",
            vec![write(DISCUSSION, "# D\n\nno header\n")],
        ),
        state("guard-e-no-discussions-home", Vec::new()),
    ]
}

// ---- rule F ----

fn rule_f() -> Vec<Scenario> {
    let mut edits = edit_cases(&[
        ("Edit", "tests/t.py"),
        ("Edit", "tests/sub/u.py"),
        ("Write", "ci.yml"),
        ("Edit", "src/a.py"),
        ("Edit", "testsx/t.py"),
        ("Edit", "ci.yml.bak"),
        ("Edit", "tests"),
    ]);
    let n = edits.len();
    edits.push((
        named(n, "other session"),
        edit_in("S2", "Edit", "tests/t.py").to_string(),
    ));
    let stops = values(vec![
        ("stop running".into(), stop()),
        ("stop hook active".into(), stop_in("S1", true)),
        ("stop other session".into(), stop_in("S2", false)),
    ]);
    let running: Vec<Case> = [edits, stops].concat();
    let ends = |state: &str| {
        let mut cases = edit_cases(&[("Edit", "ci.yml"), ("Edit", "src/a.py")]);
        cases.push((named(2, "stop"), stop().to_string()));
        scenario(
            &format!("guard-f-goal-{state}"),
            with_goal(&goal(state)),
            &cases,
        )
    };
    let mut scenarios = vec![
        scenario(
            "guard-f-goal-running",
            with_goal(&goal("running")),
            &running,
        ),
        ends("paused"),
        ends("done"),
    ];
    scenarios.extend(bad_goal_files());
    scenarios.push(scenario(
        "guard-f-no-goal-file",
        hex_repo(),
        &values(vec![
            ("stop".into(), stop()),
            ("edit".into(), edit("Edit", "tests/t.py")),
        ]),
    ));
    scenarios
}

fn bad_goal_files() -> Vec<Scenario> {
    let base = |patch: Value| {
        let mut v: Value = serde_json::from_str(&goal("running")).unwrap_or(Value::Null);
        for (k, new) in patch.as_object().into_iter().flatten() {
            put(&mut v, &[k.as_str()], new.clone());
        }
        v.to_string()
    };
    let bad = [
        ("v2", base(json!({"v": 2}))),
        (
            "wrong-type-other-session",
            base(json!({"session_id": "other", "protected": 7})),
        ),
        ("not-json", "{not json".to_owned()),
        ("not-an-object", "[1, 2]".to_owned()),
        ("protected-string", base(json!({"protected": "tests/"}))),
        ("state-unknown", base(json!({"state": "sleeping"}))),
        ("goal-file-null", base(json!({"goal_file": null}))),
        ("over-64-kib", base(json!({"pad": "x".repeat(70_000)}))),
        ("empty-file", String::new()),
    ];
    bad.into_iter()
        .map(|(slug, raw)| {
            let mut cases = edit_cases(&[("Edit", "src/a.py"), ("Edit", "tests/t.py")]);
            cases.push((named(2, "stop"), stop().to_string()));
            scenario(&format!("guard-f-bad-goal-{slug}"), with_goal(&raw), &cases)
        })
        .collect()
}

// ---- rule B and the bounds ----

fn probe_cases() -> Vec<Case> {
    let mut cases = edit_cases(&[("Edit", "src/a.py"), ("Write", ".agents/memory/hex.md")]);
    cases.push((named(2, "stop"), stop().to_string()));
    cases.push((named(3, "bash"), bash("git status").to_string()));
    cases
}

fn discussions(count: usize, text: &str) -> Vec<Step> {
    (0..count)
        .map(|i| write(&format!(".agents/discussions/d{i:03}.md"), text))
        .collect()
}

fn bounds() -> Vec<Scenario> {
    let spec = |extra: Vec<Step>| {
        let mut steps = hex_steps();
        steps.extend(extra);
        git(steps)
    };
    let parked = "State: parked\n";
    let huge = format!("State: active\n{}", "x".repeat(1024 * 1024 + 10));
    let at_size = format!("State: parked\n{}", "x".repeat(1024 * 1024 - 20));
    let mut entries = discussions(1, parked);
    entries.extend((0..2000).map(|i| write(&format!(".agents/discussions/n{i}.txt"), "x")));
    let mut all = vec![
        scenario(
            "guard-b-256-discussions-pass",
            spec(discussions(256, parked)),
            &probe_cases(),
        ),
        scenario(
            "guard-b-257-discussions-fail",
            spec(discussions(257, parked)),
            &probe_cases(),
        ),
        scenario(
            "guard-b-over-2000-entries-fail",
            spec(entries),
            &probe_cases(),
        ),
        scenario(
            "guard-b-huge-discussion-fails",
            spec(vec![write(DISCUSSION, &huge)]),
            &probe_cases(),
        ),
        scenario(
            "guard-b-discussion-at-1-mib-passes",
            spec(vec![write(DISCUSSION, &at_size)]),
            &probe_cases(),
        ),
    ];
    all.extend(oversized_memory());
    all
}

/// `hex.md` over 256 KiB, or with a line over 1,000 bytes: the pointers are
/// ignored and the shipped default homes apply.
fn oversized_memory() -> Vec<Scenario> {
    let moved = "- Discussions home: `talk/`\n";
    let big = format!("{HEX_MD}{moved}{}", "- pad\n".repeat(50_000));
    let long = format!("{HEX_MD}{moved}- {}\n", "x".repeat(1_100));
    let build = |memory: &str| {
        git(vec![
            commit(&[(MEMORY, memory)]),
            write(DISCUSSION, ACTIVE),
            write("talk/d.md", ACTIVE),
        ])
    };
    let cases = edit_cases(&[
        ("Edit", "src/a.py"),
        ("Edit", "talk/d.md"),
        ("Edit", DISCUSSION),
    ]);
    vec![
        scenario("guard-b-hex-md-over-256-kib", build(&big), &cases),
        scenario("guard-b-hex-md-line-over-1000-bytes", build(&long), &cases),
    ]
}

/// Every `guard` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    let mut all = not_hex();
    all.push(malformed_envelopes());
    all.extend(rule_c());
    all.extend(rule_d());
    all.extend(rule_e_active());
    all.extend(rule_e_states());
    all.extend(rule_f());
    all.extend(bounds());
    all
}
