//! One goal session per worktree: the slots, the resolver and the lock (`adr_0036`).

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_in_result,
    reason = "test code asserts with panics"
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::loopfix::{LoopFix, PLAN, Run, sample_answer, sample_question};
use hex::console::paths;
use hex::queue::class::doors_sha;
use hex::queue::fold;
use hex::queue::session::{self, Session};
use hex::queue::types::{Blocks, Class, Kind, Question, QuestionOption, SCHEMA_VERSION};
use hex::rundir::{RunDir, RunDirError};
use hex::ulid;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A repository with one commit and its temporary parent.
struct Repo {
    tmp: tempfile::TempDir,
    main: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = dunce::canonicalize(tmp.path()).expect("real").join("main");
        std::fs::create_dir(&main).expect("mkdir");
        git(&main, &["init", "-q", "-b", "main"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "init"]);
        Self { tmp, main }
    }

    fn worktree(&self, name: &str, branch: &str) -> PathBuf {
        let path = self.main.with_file_name(name);
        let text = path.to_str().expect("utf-8");
        git(&self.main, &["worktree", "add", "-q", "-b", branch, text]);
        path
    }

    fn common(&self) -> PathBuf {
        self.main.join(".git")
    }

    /// The git directory of the worktree `name`.
    fn git_dir(&self, name: &str) -> PathBuf {
        if name == "main" {
            self.common()
        } else {
            self.common().join("worktrees").join(name)
        }
    }

    fn write(&self, name: &str, text: &str) {
        let hex = self.git_dir(name).join("hex");
        std::fs::create_dir_all(&hex).expect("mkdir");
        std::fs::write(hex.join("goal-session.json"), text).expect("write");
    }

    /// Writes the session of the goal `.agents/goals/<slug>.md` in worktree `name`.
    fn session(&self, name: &str, slug: &str, state: &str, id: &str) {
        self.write(
            name,
            &format!(
                r#"{{"v":1,"state":"{state}","session_id":"{id}","goal_file":".agents/goals/{slug}.md"}}"#
            ),
        );
    }
}

/// The goal slug `current` finds from `dir`.
fn current(dir: &Path, client: Option<&str>) -> Option<String> {
    session::current(dir, client)
        .expect("current")
        .map(|s| slug(&s))
}

fn slug(s: &Session) -> String {
    let file = s.goal_file.as_deref().expect("goal file");
    Path::new(file)
        .file_stem()
        .expect("stem")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn place_resolves_track_and_pipeline() {
    let repo = Repo::new();
    let home = repo.worktree("home", "hex/a");
    let track = repo.worktree("track", "hex/a--t1");
    let pipe = repo.worktree("pipe", "hex/some-plan--p1");
    repo.session("home", "a", "running", "s");
    std::fs::write(
        repo.git_dir("pipe").join("hex-plan"),
        track.join("plan_some.md").to_str().expect("utf-8"),
    )
    .expect("note");
    for dir in [&home, &track, &pipe] {
        assert_eq!(
            current(dir, None).as_deref(),
            Some("a"),
            "{}",
            dir.display()
        );
    }
}

#[test]
fn an_unrelated_worktree_has_no_session() {
    let repo = Repo::new();
    let other = repo.worktree("other", "topic");
    repo.session("main", "a", "paused", "s");
    assert_eq!(current(&other, None), None);
    assert_eq!(current(&repo.main, None).as_deref(), Some("a"));
}

#[test]
fn placement_and_client_id_differ_in_the_main_checkout() {
    let repo = Repo::new();
    repo.worktree("home", "hex/a");
    repo.session("home", "a", "running", "s");
    assert_eq!(current(&repo.main, None), None);
    assert_eq!(current(&repo.main, Some("t")), None);
    assert_eq!(current(&repo.main, Some("s")).as_deref(), Some("a"));
}

#[test]
fn the_longest_goal_slug_wins() {
    let repo = Repo::new();
    repo.worktree("one", "hex/a");
    repo.worktree("two", "hex/a--b");
    repo.session("one", "a", "running", "s1");
    repo.session("two", "a--b", "running", "s2");
    let long = repo.worktree("long", "hex/a--b--t1");
    let short = repo.worktree("short", "hex/a--t1");
    assert_eq!(current(&long, None).as_deref(), Some("a--b"));
    assert_eq!(current(&short, None).as_deref(), Some("a"));
}

#[test]
fn a_done_session_is_never_current() {
    let repo = Repo::new();
    repo.session("main", "a", "done", "s");
    assert_eq!(current(&repo.main, Some("s")), None);
    assert_eq!(current(&repo.main, None), None);
}

#[test]
fn an_unreadable_slot_is_an_error_only_without_a_match() {
    let repo = Repo::new();
    let home = repo.worktree("home", "hex/a");
    let other = repo.worktree("other", "topic");
    repo.session("home", "a", "running", "s");
    repo.write("other", "{");
    assert_eq!(current(&home, None).as_deref(), Some("a"));
    assert_eq!(current(&other, Some("s")).as_deref(), Some("a"), "by id");
    let own = session::current(&other, None).expect_err("own slot");
    assert!(own.0.contains("other"), "{own}");
    assert!(session::current(&repo.main, None).is_err(), "no answer");
}

#[test]
fn place_looks_at_four_worktrees_and_no_more() {
    let repo = Repo::new();
    let chain: Vec<PathBuf> = (1..=5)
        .map(|n| repo.worktree(&format!("w{n}"), &format!("topic-{n}")))
        .collect();
    for (n, next) in (1..).zip(chain.iter().skip(1)) {
        std::fs::write(
            repo.git_dir(&format!("w{n}")).join("hex-plan"),
            next.join("plan.md").to_str().expect("utf-8"),
        )
        .expect("note");
    }
    repo.session("w4", "a", "running", "s");
    assert_eq!(current(&chain[0], None).as_deref(), Some("a"), "the 4th");
    repo.session("w4", "a", "done", "s");
    repo.session("w5", "a", "running", "s");
    assert_eq!(current(&chain[0], None), None, "the 5th");
    assert_eq!(current(&chain[1], None).as_deref(), Some("a"));
}

#[cfg(unix)]
#[test]
fn a_fifo_note_does_not_hang_a_reader() {
    let repo = Repo::new();
    repo.worktree("w", "w");
    repo.session("w", "a", "running", "s");
    let gitdir = repo.git_dir("w").join("gitdir");
    std::fs::remove_file(&gitdir).expect("rm");
    for note in [gitdir, repo.common().join("hex-plan")] {
        let made = Command::new("mkfifo").arg(&note).status().expect("mkfifo");
        assert!(made.success());
    }
    let (main, common) = (repo.main.clone(), repo.common());
    let (send, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send((current(&main, None), session::slots(&common).len())));
    let found = read
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("a FIFO note hangs the reader");
    assert_eq!(found, (None, 1));
}

#[test]
fn slots_lists_the_main_checkout_first_and_flags_gone_worktrees() {
    let repo = Repo::new();
    let b = repo.worktree("b", "b");
    let a = repo.worktree("a", "a");
    let gone = repo.worktree("gone", "gone");
    for name in ["main", "a", "b", "gone"] {
        repo.session(name, name, "running", "s");
    }
    std::fs::remove_dir_all(gone).expect("rm");
    let slots = session::slots(&repo.common());
    let worktrees: Vec<(&Path, bool)> = slots
        .iter()
        .map(|s| (s.worktree.as_path(), s.orphaned))
        .collect();
    let gone = repo.main.with_file_name("gone");
    assert_eq!(
        worktrees,
        [
            (repo.main.as_path(), false),
            (&a, false),
            (&b, false),
            (&gone, true)
        ]
    );
    assert_eq!(
        slots[1].path,
        repo.git_dir("a").join("hex").join("goal-session.json")
    );
    drop(repo.tmp);
}

#[test]
fn of_goal_takes_the_live_one_then_the_done_one_and_never_two() {
    let repo = Repo::new();
    repo.worktree("w", "w");
    let found = |goal: &str| {
        session::of_goal(&repo.common(), &format!(".agents/goals/{goal}.md"))
            .and_then(|s| s.session_id)
    };
    repo.session("main", "a", "done", "old");
    assert_eq!(found("a").as_deref(), Some("old"));
    assert_eq!(found("b"), None, "no fallback to another goal");
    repo.session("w", "a", "running", "new");
    assert_eq!(found("a").as_deref(), Some("new"));
    repo.session("main", "a", "paused", "old");
    assert_eq!(found("a"), None, "two live");
    repo.session("main", "a", "done", "old");
    repo.session("w", "a", "done", "new");
    assert_eq!(found("a"), None, "two done");
}

#[test]
fn a_gate_leaves_out_only_other_live_goals() {
    let repo = Repo::new();
    repo.worktree("w", "w");
    repo.worktree("x", "x");
    repo.session("main", "a", "running", "s1");
    repo.session("w", "b", "paused", "s2");
    repo.session("x", "c", "done", "s3");
    let mine = session::current(&repo.main, None).expect("current");
    let others = session::other_goals(&repo.common(), mine.as_ref());
    assert_eq!(
        others.into_iter().collect::<Vec<_>>(),
        [".agents/goals/b.md"]
    );
    assert!(session::other_goals(&repo.common(), None).is_empty());
}

#[test]
fn a_second_lock_is_refused_until_the_first_is_dropped() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let run = RunDir::open(tmp.path(), true).expect("open");
    let held = run.lock("goal-session.lock").expect("first");
    let second = run.lock("goal-session.lock");
    assert!(matches!(second, Err(RunDirError::Io { .. })), "{second:?}");
    drop(held);
    run.lock("goal-session.lock").expect("free again");
    assert!(
        run.path().join("goal-session.lock").exists(),
        "never deleted"
    );
}

// --- the goal verbs (`adr_0036` C-3609 to C-3615) ------------------------------------

/// What a `hex goal` run printed.
struct Out {
    ok: bool,
    json: Value,
}

impl Out {
    fn error(&self) -> &str {
        self.json["error"].as_str().unwrap_or_default()
    }
}

/// `hex goal <args> --json` in `dir`.
fn hex_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command
        .arg("goal")
        .args(args)
        .arg("--json")
        .current_dir(dir)
        .env("HOME", dir.with_file_name("home"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE");
    command
}

fn output(mut command: Command) -> Out {
    let out = command.output().expect("hex");
    let json = serde_json::from_slice(&out.stdout).unwrap_or_else(|error| {
        panic!(
            "{error}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    Out {
        ok: out.status.success(),
        json,
    }
}

fn goal(dir: &Path, args: &[&str]) -> Out {
    output(hex_command(dir, args))
}

fn file_of(slug: &str) -> String {
    format!(".agents/goals/{slug}.md")
}

fn start(dir: &Path, slug: &str, id: &str, extra: &[&str]) -> Out {
    let file = file_of(slug);
    let mut args = vec!["start", &file, "--session", id];
    args.extend_from_slice(extra);
    goal(dir, &args)
}

fn started(dir: &Path, slug: &str, id: &str, extra: &[&str]) -> Out {
    let out = start(dir, slug, id, extra);
    assert!(out.ok, "{}", out.json);
    out
}

impl Repo {
    /// A repository whose commit holds the goal files of `slugs`, with extra header lines.
    fn with_goals(slugs: &[&str], header: &str) -> Self {
        let repo = Self::new();
        std::fs::create_dir_all(repo.main.join(".agents/goals")).expect("mkdir");
        for slug in slugs {
            let text = format!("# Goal\n{header}\n## Definition of done\n\n- [x] done\n");
            std::fs::write(repo.main.join(file_of(slug)), text).expect("goal");
        }
        git(&repo.main, &["add", "."]);
        git(&repo.main, &["commit", "-q", "-m", "goals"]);
        repo
    }

    /// The parsed session file of worktree `name`, `None` when it has none.
    fn read(&self, name: &str) -> Option<Value> {
        let path = self.git_dir(name).join("hex").join("goal-session.json");
        let text = std::fs::read_to_string(path).ok()?;
        Some(serde_json::from_str(&text).expect("session"))
    }

    /// Drops the `worktree` key, as an older binary writes the file.
    fn forget_worktree(&self, name: &str) {
        let mut session = self.read(name).expect("session");
        session
            .as_object_mut()
            .expect("object")
            .shift_remove("worktree");
        self.write(name, &session.to_string());
    }
}

#[test]
fn two_worktrees_each_run_a_loop() {
    let repo = Repo::with_goals(&["a", "b"], "");
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s1", &[]);
    let before = repo.read("main").expect("a");
    let out = started(&w, "b", "s2", &[]);
    assert_eq!(repo.read("main").expect("a"), before);
    assert_eq!(
        repo.read("w").expect("b")["worktree"],
        w.to_str().expect("utf-8")
    );
    let file = out.json["session_file"].as_str().expect("path");
    assert!(
        file.ends_with("worktrees/w/hex/goal-session.json"),
        "{file}"
    );
}

#[test]
fn a_second_goal_in_one_worktree_is_refused() {
    let repo = Repo::with_goals(&["a", "b"], "");
    let w = repo.worktree("w", "w");
    started(&w, "a", "s1", &[]);
    let out = start(&w, "b", "s2", &["--rebind"]);
    assert_eq!(
        out.error(),
        "a live goal loop already runs .agents/goals/a.md"
    );
}

#[test]
fn rebind_moves_a_loop_between_worktrees() {
    let repo = Repo::with_goals(&["a"], "");
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s1", &[]);
    let old = repo.read("main").expect("a");
    let refused = start(&w, "a", "s2", &[]);
    assert!(
        refused.error().contains(repo.main.to_str().expect("utf-8")),
        "{}",
        refused.json
    );
    assert!(repo.read("w").is_none());
    started(&w, "a", "s2", &["--rebind"]);
    assert!(repo.read("main").is_none(), "one file left");
    let new = repo.read("w").expect("moved");
    assert_eq!(new["session_id"], "s2");
    for key in ["base", "dod_sha", "started", "protected", "permissions"] {
        assert_eq!(new[key], old[key], "{key}");
    }
}

#[test]
fn one_client_session_runs_one_loop() {
    let repo = Repo::with_goals(&["a", "b"], "");
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s", &[]);
    let out = start(&w, "b", "s", &[]);
    assert!(
        !out.ok && out.error().contains("this client session"),
        "{}",
        out.json
    );
    assert!(repo.read("w").is_none());
}

#[test]
fn an_unreadable_slot_elsewhere_refuses_a_start() {
    let repo = Repo::with_goals(&["a"], "");
    let w = repo.worktree("w", "w");
    repo.write("w", "{");
    let out = start(&repo.main, "a", "s", &[]);
    assert!(out.error().contains("worktrees/w/hex"), "{}", out.json);
    drop(w);
}

#[test]
fn an_old_session_file_goes_on() {
    let repo = Repo::with_goals(&["a"], "");
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s", &[]);
    repo.forget_worktree("main");
    let file = file_of("a");
    // Every verb reads and writes it in place, from the loop's linked worktree too.
    for (dir, args) in [
        (&repo.main, vec!["status", &file]),
        (&w, vec!["pause", &file, "--wake", "ci"]),
        (&w, vec!["resume", &file]),
        (&w, vec!["check", &file]),
    ] {
        let out = goal(dir, &args);
        assert!(out.json.get("error").is_none(), "{args:?}: {}", out.json);
        assert!(repo.read("w").is_none(), "{args:?}");
    }
    let session = repo.read("main").expect("in place");
    assert!(session.get("worktree").is_none());
    assert!(session.get("last_check").is_some());
    // The check was DONE; a live loop again, with its DONE line committed.
    let mut live = session.clone();
    live["state"] = "running".into();
    repo.write("main", &live.to_string());
    git(&w, &["commit", "-q", "-am", "done line"]);
    started(&w, "a", "s", &["--rebind"]);
    assert!(repo.read("main").is_none());
    assert!(repo.read("w").expect("moved")["worktree"].is_string());
}

#[test]
fn a_removed_worktree_ends_its_loop() {
    let repo = Repo::with_goals(&["a", "b", "c"], "");
    let [x, y, z] = ["x", "y", "z"].map(|n| repo.worktree(n, n));
    started(&x, "a", "s1", &[]);
    started(&y, "b", "s2", &[]);
    started(&z, "c", "s3", &[]);
    git(
        &repo.main,
        &["worktree", "remove", "--force", x.to_str().expect("utf-8")],
    );
    std::fs::remove_dir_all(&y).expect("rm");
    let moved = z.with_file_name("moved");
    git(
        &repo.main,
        &[
            "worktree",
            "move",
            z.to_str().expect("utf-8"),
            moved.to_str().expect("utf-8"),
        ],
    );
    let out = goal(&repo.main, &["status"]);
    let others = out.json["other_loops"].as_array().expect("others");
    assert_eq!(others.len(), 1, "{}", out.json);
    assert_eq!(others[0]["goal_file"], file_of("c"));
    assert_eq!(others[0]["worktree"], moved.to_str().expect("utf-8"));
    assert!(goal(&moved, &["pause", &file_of("c"), "--wake", "w"]).ok);
    // The goals of the gone worktrees are free again.
    started(&repo.main, "a", "s1", &[]);
}

#[test]
fn status_names_the_other_loops() {
    let repo = Repo::with_goals(&["a", "b"], "");
    let w = repo.worktree("w", "w");
    let unrelated = repo.worktree("u", "topic");
    started(&repo.main, "a", "s1", &[]);
    let alone = goal(&repo.main, &["status"]);
    assert!(alone.json.get("other_loops").is_none(), "{}", alone.json);
    started(&w, "b", "s2", &[]);
    let own = goal(&repo.main, &["status"]);
    assert_eq!(own.json["session"]["goal_file"], file_of("a"));
    assert_eq!(
        own.json["other_loops"],
        serde_json::json!([{"goal_file": file_of("b"), "worktree": w, "state": "running"}])
    );
    let named = goal(&repo.main, &["status", &file_of("b")]);
    assert_eq!(named.json["session"]["goal_file"], file_of("b"));
    let out = goal(&unrelated, &["status"]);
    assert!(out.json["session"].is_null(), "{}", out.json);
    assert_eq!(out.json["other_loops"].as_array().expect("both").len(), 2);
}

/// Runs every command at once; returns how many succeeded.
fn at_once(commands: Vec<Command>) -> usize {
    let threads: Vec<_> = commands
        .into_iter()
        .map(|command| std::thread::spawn(move || output(command).ok))
        .collect();
    threads
        .into_iter()
        .filter_map(|t| t.join().expect("thread").then_some(()))
        .count()
}

#[test]
fn concurrent_starts_let_one_win() {
    // (worktree, goal, id) of the two starts.
    for pair in [
        [("main", "a", "s1"), ("w", "a", "s2")],
        [("w", "a", "s1"), ("w", "b", "s2")],
        [("main", "a", "s"), ("w", "b", "s")],
    ] {
        let repo = Repo::with_goals(&["a", "b"], "");
        let w = repo.worktree("w", "w");
        let commands = pair
            .iter()
            .map(|(name, slug, id)| {
                let dir = if *name == "w" { &w } else { &repo.main };
                hex_command(dir, &["start", &file_of(slug), "--session", id])
            })
            .collect();
        assert_eq!(at_once(commands), 1, "{pair:?}");
    }
}

#[cfg(unix)]
#[test]
fn check_does_not_overwrite_a_newer_session() {
    use std::os::unix::fs::PermissionsExt;

    for (case, meanwhile) in [
        (
            "rebound",
            "goal start .agents/goals/a.md --rebind --session s2",
        ),
        ("paused", "goal pause .agents/goals/a.md --wake ci"),
    ] {
        let repo = Repo::with_goals(&["a"], "PR: 7\n");
        std::fs::create_dir_all(repo.main.join(".agents/memory")).expect("mkdir");
        std::fs::write(
            repo.main.join(".agents/memory/hex.md"),
            "# hex\n\n## Pointers\n\n- Forge: github\n",
        )
        .expect("memory");
        git(&repo.main, &["add", "."]);
        git(&repo.main, &["commit", "-q", "-m", "memory"]);
        let w = repo.worktree("w", "w");
        started(&repo.main, "a", "s1", &[]);
        // A `gh` that changes the loop while `goal check` waits for it.
        let bin = repo.main.with_file_name("bin");
        std::fs::create_dir(&bin).expect("mkdir");
        let (dir, hex) = (
            if case == "rebound" { &w } else { &repo.main },
            env!("CARGO_BIN_EXE_hex"),
        );
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in\n'pr view'*) (cd '{}' && '{hex}' {meanwhile}) >/dev/null 2>&1\n\
             printf '{{\"headRefOid\":\"%s\",\"statusCheckRollup\":[{{\"__typename\":\"StatusContext\",\"state\":\"SUCCESS\"}}]}}' \"$(git rev-parse HEAD)\"; exit 0 ;;\nesac\nexit 1\n",
            dir.display()
        );
        std::fs::write(bin.join("gh"), script).expect("stub");
        std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o755))
            .expect("chmod");
        let mut check = hex_command(&repo.main, &["check", &file_of("a")]);
        let path = std::env::var("PATH").expect("PATH");
        check.env("PATH", format!("{}:{path}", bin.display()));
        let out = output(check);
        let goal_text = std::fs::read_to_string(repo.main.join(file_of("a"))).expect("goal");
        assert!(!goal_text.contains("Checked:"), "{case}: {}", out.json);
        assert!(!out.ok, "{case}: {}", out.json);
        assert!(out.json.get("result").is_none(), "{case}: {}", out.json);
        let (error, slot) = if case == "rebound" {
            assert!(repo.read("main").is_none());
            ("changed while", "w")
        } else {
            ("the loop was paused during the check", "main")
        };
        assert!(out.error().contains(error), "{case}: {}", out.json);
        let session = repo.read(slot).expect("session");
        assert!(session.get("last_check").is_none(), "{session}");
        if case == "paused" {
            assert_eq!(out.json["fix"], "resume it and check again");
            assert_eq!(session["state"], "paused");
        }
    }
}

#[test]
fn check_runs_only_in_the_loops_own_worktree() {
    let repo = Repo::with_goals(&["a"], "");
    let w = repo.worktree("w", "w");
    started(&w, "a", "s1", &[]);
    let before = repo.read("w");
    let out = goal(&repo.main, &["check", &file_of("a")]);
    assert!(!out.ok, "{}", out.json);
    assert_eq!(
        out.json["fix"],
        format!("run it in {}", w.display()),
        "{}",
        out.json
    );
    assert_eq!(repo.read("w"), before);
    let goal_text = std::fs::read_to_string(repo.main.join(file_of("a"))).expect("goal");
    assert!(!goal_text.contains("Checked:"), "{goal_text}");
    assert!(goal(&w, &["check", &file_of("a")]).ok);
}

#[test]
fn a_second_goal_file_of_one_slug_is_refused() {
    let repo = Repo::with_goals(&["a"], "");
    std::fs::create_dir_all(repo.main.join("other")).expect("mkdir");
    std::fs::copy(repo.main.join(file_of("a")), repo.main.join("other/a.md")).expect("copy");
    git(&repo.main, &["add", "."]);
    git(&repo.main, &["commit", "-q", "-m", "twin"]);
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s1", &[]);
    let out = goal(&w, &["start", "other/a.md", "--session", "s2"]);
    assert!(
        !out.ok && out.error().contains("has the same goal slug"),
        "{}",
        out.json
    );
    assert!(repo.read("w").is_none());
}

#[test]
fn a_control_character_in_another_loops_path_is_escaped() {
    let repo = Repo::with_goals(&["a"], "");
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s", &[]);
    let mut session = repo.read("main").expect("a");
    session["goal_file"] = "x\u{1b}[31m.md".into();
    repo.write("main", &session.to_string());
    let refused = start(&w, "a", "s", &[]);
    assert!(
        refused.error().contains("x\\x1b[31m.md"),
        "{}",
        refused.json
    );
    let status = goal(&w, &["status"]);
    assert_eq!(status.json["other_loops"][0]["goal_file"], "x\u{1b}[31m.md");
    let mut text = hex_command(&w, &["status"]);
    let args: Vec<_> = text
        .get_args()
        .filter(|a| *a != "--json")
        .map(ToOwned::to_owned)
        .collect();
    text = Command::new(env!("CARGO_BIN_EXE_hex"));
    let out = text.args(args).current_dir(&w).output().expect("hex");
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(printed.contains("other loop: 'x\\x1b[31m.md'"), "{printed}");
}

#[test]
fn an_interrupted_rebind_is_finished_by_a_second_run() {
    let repo = Repo::with_goals(&["a"], "");
    let w = repo.worktree("w", "w");
    started(&repo.main, "a", "s1", &[]);
    let source = repo.read("main").expect("source").to_string();
    // Stopped after the rename: the new slot holds the old session.
    let hex = repo.git_dir("w").join("hex");
    std::fs::create_dir_all(&hex).expect("mkdir");
    std::fs::rename(
        repo.common().join("hex/goal-session.json"),
        hex.join("goal-session.json"),
    )
    .expect("rename");
    started(&w, "a", "s2", &["--rebind"]);
    assert!(repo.read("main").is_none());
    assert_eq!(repo.read("w").expect("done")["session_id"], "s2");
    // Two live files of one goal, as an older binary leaves them: the own one stays.
    repo.write("main", &source);
    started(&w, "a", "s2", &["--rebind"]);
    assert!(repo.read("main").is_none());
    assert_eq!(repo.read("w").expect("own")["session_id"], "s2");
}

#[test]
fn a_keyless_session_refuses_every_other_goal() {
    let repo = Repo::with_goals(&["a", "b"], "");
    let [home, third] = ["home", "third"].map(|n| repo.worktree(n, n));
    started(&repo.main, "a", "s1", &[]);
    repo.forget_worktree("main");
    for dir in [&home, &third, &repo.main] {
        let out = start(dir, "b", "s2", &[]);
        assert!(!out.ok, "{}: {}", dir.display(), out.json);
        assert!(out.error().contains(".agents/goals/a.md"), "{}", out.json);
    }
    let mut session = repo.read("main").expect("a");
    session["state"] = "done".into();
    repo.write("main", &session.to_string());
    started(&home, "b", "s2", &[]);
}

// --- the guard and the answers (`adr_0036` C-3604, C-3605, C-3616) --------------------

const RECORD: &str = "d01ARZ3NDEKTSV4RRFFQ6AAAAAA";
const SECOND: &str = "d01ARZ3NDEKTSV4RRFFQ6BBBBBB";

impl Repo {
    /// A repository whose commit holds the hex project marker, so `hex guard` judges
    /// calls from every worktree.
    fn project() -> Self {
        let repo = Self::new();
        std::fs::create_dir_all(repo.main.join(".agents/memory")).expect("mkdir");
        std::fs::write(repo.main.join(".agents/memory/hex.md"), "# hex\n").expect("memory");
        git(&repo.main, &["add", "."]);
        git(&repo.main, &["commit", "-q", "-m", "project"]);
        repo
    }

    /// A session of `slug` that keeps a queue and protects `protected`.
    fn looping(&self, name: &str, slug: &str, state: &str, id: &str, protected: &str) {
        self.write(
            name,
            &serde_json::json!({
                "v": 1, "queue": 1, "state": state, "session_id": id,
                "goal_file": file_of(slug), "protected": [protected],
            })
            .to_string(),
        );
    }

    /// A `one_way` record of goal `slug` that blocks `blocks`.
    fn parked(&self, id: &str, slug: &str, blocks: &[&str]) {
        let option = |key: &str| QuestionOption {
            key: key.to_owned(),
            label: key.to_owned(),
            consequence: "wins".to_owned(),
            value: None,
        };
        let question = Question {
            schema_version: SCHEMA_VERSION,
            id: id.to_owned(),
            kind: Kind::Decision,
            artifact: None,
            goal: file_of(slug),
            raised_by: "meta".to_owned(),
            branch: "main".to_owned(),
            worktree: ".".to_owned(),
            created: "2026-12-01T00:00:00Z".to_owned(),
            expires_at: "2026-12-08T00:00:00Z".to_owned(),
            question: "Which way?".to_owned(),
            options: vec![option("a"), option("b")],
            recommended: "a".to_owned(),
            rationale: "Cheaper.".to_owned(),
            blocks: Blocks {
                paths: blocks.iter().map(|&p| p.to_owned()).collect(),
                ..Blocks::default()
            },
            acts: Vec::new(),
            supersedes: None,
            caused_by: None,
            class: Class::OneWay,
            class_reasons: Vec::new(),
            doors_sha: None,
            source: None,
            source_rev: None,
        };
        RunDir::open(&self.common(), true)
            .expect("run dir")
            .publish(
                &["queue", id],
                "question.json",
                &question.encode().expect("question"),
            )
            .expect("record");
    }

    /// Records the human's words for record `id` as a turn of the session `session_id`.
    fn said(&self, session_id: &str, id: &str) -> String {
        let quote = format!("go with a for {}", id.get(id.len() - 6..).expect("id"));
        let dir = paths::witness_dir(&self.common());
        std::fs::create_dir_all(&dir).expect("mkdir");
        let turn = serde_json::json!({
            "schema_version": 1, "session_id": session_id, "kind": "prompt",
            "id": "p1", "at": fold::now(), "text": quote,
        });
        std::fs::write(dir.join(format!("{}.json", ulid::next())), turn.to_string())
            .expect("witness");
        quote
    }
}

/// `hex queue <args> --json` in `dir`.
fn queue(dir: &Path, args: &[&str]) -> Out {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command
        .arg("queue")
        .args(args)
        .arg("--json")
        .current_dir(dir)
        .env("HOME", dir.with_file_name("home"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE");
    output(command)
}

fn answer(dir: &Path, id: &str, quote: &str) -> Out {
    queue(dir, &["answer", id, "--option", "a", "--quote", quote])
}

/// What `hex guard` answers to `envelope`: `None` for no opinion, else the deny reason.
fn guard(envelope: &Value) -> Option<String> {
    guard_with(envelope, None)
}

/// [`guard`] with `PATH` replaced.
fn guard_with(envelope: &Value, path: Option<&str>) -> Option<String> {
    let cwd = PathBuf::from(envelope["cwd"].as_str().expect("cwd"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut child = command
        .arg("guard")
        .current_dir(&cwd)
        .env("HOME", cwd.with_file_name("home"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("hex");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(envelope.to_string().as_bytes())
        .expect("write");
    let out = child.wait_with_output().expect("guard");
    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim().is_empty() {
        return None;
    }
    let answer: Value = serde_json::from_str(text.trim()).expect("one line");
    assert_eq!(answer["decision"], "deny", "{answer}");
    Some(answer["reason"].as_str().expect("reason").to_owned())
}

/// An edit of `file` in the worktree `dir` by the client session `id`.
fn edit(dir: &Path, id: &str, file: &str) -> Option<String> {
    guard(&serde_json::json!({
        "event": "PreToolUse", "cwd": dir, "session_id": id,
        "tool": {"name": "Edit", "input": {"file_path": dir.join(file)}},
    }))
}

fn stop(dir: &Path, id: &str) -> Option<String> {
    guard(&serde_json::json!({"event": "Stop", "cwd": dir, "session_id": id}))
}

#[track_caller]
fn denied(answer: Option<String>, part: &str) {
    let reason = answer.unwrap_or_else(|| panic!("a deny naming {part} was expected"));
    assert!(reason.contains(part), "{reason}");
}

#[test]
fn the_guard_finds_its_loop_from_every_worktree() {
    let repo = Repo::project();
    let home = repo.worktree("home", "hex/a");
    let track = repo.worktree("track", "hex/a--t1");
    let pipe = repo.worktree("pipe", "hex/plan--p1");
    repo.looping("home", "a", "running", "s", "gate.txt");
    for dir in [&home, &track, &pipe, &repo.main] {
        denied(edit(dir, "s", "gate.txt"), "protected by the goal loop");
        denied(stop(dir, "s"), "still running");
        assert_eq!(edit(dir, "s", "other.txt"), None);
        assert_eq!(edit(dir, "t", "gate.txt"), None, "another client");
    }
}

#[test]
fn a_worktree_moved_with_plain_mv_keeps_its_loop() {
    let repo = Repo::project();
    // Inside the main checkout, where a worktree path can still fall after the move.
    let w = repo.worktree("main/w", "w");
    repo.looping("w", "a", "running", "s", "gate.txt");
    repo.parked(RECORD, "a", &["held/**"]);
    let moved = w.with_file_name("moved");
    std::fs::rename(&w, &moved).expect("mv");
    denied(edit(&moved, "s", "gate.txt"), "protected by the goal loop");
    denied(
        edit(&moved, "s", "held/x"),
        "blocked by the parked decision",
    );
    denied(stop(&moved, "s"), "still running");
    assert_eq!(current(&moved, None).as_deref(), Some("a"));
    assert_eq!(current(&moved, Some("s")).as_deref(), Some("a"));
    // From elsewhere the loop reads as ended, and rule F still holds its client.
    assert_eq!(current(&repo.main, Some("s")), None);
    denied(stop(&repo.main, "s"), "still running");
}

#[test]
fn a_deleted_worktree_holds_only_its_own_client() {
    let repo = Repo::project();
    let w = repo.worktree("w", "w");
    repo.looping("w", "a", "running", "s", "gate.txt");
    std::fs::remove_dir_all(w).expect("rm");
    denied(
        edit(&repo.main, "s", "gate.txt"),
        "protected by the goal loop",
    );
    denied(stop(&repo.main, "s"), "still running");
    assert_eq!(edit(&repo.main, "t", "gate.txt"), None);
    assert_eq!(current(&repo.main, Some("s")), None);
    assert!(session::of_goal(&repo.common(), &file_of("a")).is_none());
}

#[cfg(unix)]
#[test]
fn a_timed_out_git_call_in_rule_h_fails_closed() {
    use std::os::unix::fs::PermissionsExt;

    let repo = Repo::project();
    repo.worktree("home", "hex/a");
    let track = repo.worktree("track", "hex/a--t1");
    repo.looping("home", "a", "running", "s", "gate.txt");
    repo.parked(RECORD, "a", &["held/**"]);
    denied(
        edit(&track, "t", "held/x"),
        "blocked by the parked decision",
    );
    // A git that hangs on the one call only the place lookup makes.
    let bin = repo.main.with_file_name("bin");
    std::fs::create_dir(&bin).expect("mkdir");
    let real = std::env::var("PATH").expect("PATH");
    std::fs::write(
        bin.join("git"),
        format!(
            "#!/bin/sh\ncase \"$*\" in\n*'symbolic-ref --quiet HEAD'*) exec sleep 30 ;;\nesac\nPATH='{real}' exec git \"$@\"\n"
        ),
    )
    .expect("stub");
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755))
        .expect("chmod");
    let envelope = serde_json::json!({
        "event": "PreToolUse", "cwd": track, "session_id": "t",
        "tool": {"name": "Edit", "input": {"file_path": track.join("held/x")}},
    });
    let path = format!("{}:{real}", bin.display());
    denied(guard_with(&envelope, Some(&path)), "timed out");
}

#[test]
fn a_loop_is_not_bound_by_another() {
    let repo = Repo::project();
    let w = repo.worktree("w", "hex/b");
    repo.looping("main", "a", "running", "s1", "a.txt");
    repo.looping("w", "b", "running", "s2", "b.txt");
    repo.parked(RECORD, "a", &["held-a/**"]);
    repo.parked(SECOND, "b", &["held-b/**"]);
    for (dir, id, own, own_held, other, other_held) in [
        (&repo.main, "s1", "a.txt", "held-a/x", "b.txt", "held-b/x"),
        (&w, "s2", "b.txt", "held-b/x", "a.txt", "held-a/x"),
    ] {
        denied(edit(dir, id, own), "protected by the goal loop");
        denied(edit(dir, id, own_held), "blocked by the parked decision");
        assert_eq!(edit(dir, id, other), None, "rule F of the other loop");
        assert_eq!(edit(dir, id, other_held), None, "rule H of the other loop");
    }
}

#[test]
fn a_corrupt_slot_fails_closed_without_a_match() {
    let repo = Repo::project();
    let home = repo.worktree("home", "hex/a");
    let other = repo.worktree("other", "topic");
    repo.looping("home", "a", "running", "s", "gate.txt");
    repo.write("other", "{");
    // With a match the broken file elsewhere changes nothing.
    denied(edit(&home, "s", "gate.txt"), "protected by the goal loop");
    assert_eq!(edit(&other, "s", "free.txt"), None);
    denied(stop(&home, "s"), "still running");
    // Without one every tool call is refused, and Stop never.
    for dir in [&repo.main, &other] {
        denied(edit(dir, "t", "free.txt"), "hex-guard failed");
        assert_eq!(stop(dir, "t"), None);
    }
}

#[test]
fn two_sessions_of_one_client_are_both_applied_and_a_done_one_yields() {
    let repo = Repo::project();
    let w = repo.worktree("w", "w");
    repo.looping("main", "a", "running", "s", "a.txt");
    repo.looping("w", "b", "paused", "s", "b.txt");
    denied(edit(&w, "s", "a.txt"), ".agents/goals/a.md");
    denied(edit(&w, "s", "b.txt"), ".agents/goals/b.md");
    denied(stop(&w, "s"), ".agents/goals/a.md");
    // A done session of the same client yields to the live one.
    repo.looping("main", "a", "done", "s", "a.txt");
    assert_eq!(edit(&w, "s", "a.txt"), None);
    denied(edit(&w, "s", "b.txt"), ".agents/goals/b.md");
    // Alone, the done one still protects.
    repo.looping("w", "b", "done", "t", "b.txt");
    denied(edit(&w, "s", "a.txt"), ".agents/goals/a.md");
}

#[test]
fn an_answer_binds_to_its_records_goal() {
    let repo = Repo::project();
    let w = repo.worktree("w", "hex/a");
    repo.looping("w", "a", "running", "s-a", "gate.txt");
    repo.looping("main", "b", "running", "s-b", "gate.txt");
    repo.parked(RECORD, "a", &[]);
    // The record's own session heard the human say something else.
    repo.said("s-a", SECOND);
    let quote = repo.said("s-b", RECORD);
    let out = answer(&repo.main, RECORD, &quote);
    assert!(
        !out.ok && out.error().contains("not_witnessed"),
        "{}",
        out.json
    );
    let quote = repo.said("s-a", RECORD);
    let out = answer(&repo.main, RECORD, &quote);
    assert!(out.ok, "{}", out.json);
    assert_eq!(out.json["state"], "answered");
    // The reader proves it again under the same session, wherever it is read.
    let shown = queue(&w, &["show", RECORD]);
    assert_eq!(shown.json["record"]["state"], "answered", "{}", shown.json);
}

#[test]
fn an_orphaned_record_is_not_answered_by_another_loop() {
    let repo = Repo::project();
    let w = repo.worktree("w", "hex/a");
    repo.looping("w", "a", "running", "s-a", "gate.txt");
    repo.looping("main", "b", "running", "s-b", "gate.txt");
    repo.parked(RECORD, "a", &[]);
    repo.parked(SECOND, "a", &[]);
    git(
        &repo.main,
        &["worktree", "remove", "--force", w.to_str().expect("utf-8")],
    );
    let quote = repo.said("s-b", RECORD);
    let out = answer(&repo.main, RECORD, &quote);
    assert!(!out.ok, "{}", out.json);
    assert!(out.error().contains(".agents/goals/a.md"), "{}", out.json);
    assert_eq!(
        out.json["fix"],
        format!(
            "start .agents/goals/a.md again and answer there, or run `hex queue withdraw {RECORD}`"
        )
    );
    let out = queue(&repo.main, &["withdraw", RECORD]);
    assert!(out.ok, "{}", out.json);
    let again = repo.worktree("again", "hex/a-again");
    repo.looping("again", "a", "running", "s-new", "gate.txt");
    let quote = repo.said("s-new", SECOND);
    let out = answer(&again, SECOND, &quote);
    assert!(out.ok, "{}", out.json);
}

/// What `hex guard` answers to the shell command `command` of the client session `id`.
fn shell(dir: &Path, id: &str, command: &str) -> Option<String> {
    guard(&serde_json::json!({
        "event": "PreToolUse", "cwd": dir, "session_id": id, "client": "claude",
        "tool": {"name": "Bash", "input": {"command": command}},
    }))
}

#[test]
fn a_loop_whose_worktree_is_gone_names_the_way_out() {
    let repo = Repo::project();
    let w = repo.worktree("w", "w");
    repo.looping("w", "a", "running", "s", "gate.txt");
    std::fs::remove_dir_all(&w).expect("rm");
    for reason in [stop(&repo.main, "s"), edit(&repo.main, "s", "gate.txt")] {
        let reason = reason.expect("a deny");
        for part in [
            w.to_str().expect("utf-8"),
            "`git worktree prune`",
            "`git worktree repair <its new path>`",
        ] {
            assert!(reason.contains(part), "{reason}");
        }
        assert!(!reason.contains("goal pause"), "{reason}");
    }
    for command in ["git worktree prune", "git worktree repair ../moved"] {
        assert_eq!(shell(&repo.main, "s", command), None, "{command}");
    }
}

#[test]
fn an_unreadable_linked_slot_is_named() {
    let repo = Repo::project();
    let w = repo.worktree("w", "w");
    repo.write("w", "{");
    let slot = repo.git_dir("w").join("hex/goal-session.json");
    let slot = slot.to_str().expect("utf-8");
    let reason = edit(&repo.main, "s", "free.txt").expect("a deny");
    assert!(reason.contains(slot), "{reason}");
    assert!(!reason.contains("git worktree prune"), "{reason}");
    std::fs::remove_dir_all(w).expect("rm");
    let reason = edit(&repo.main, "s", "free.txt").expect("a deny");
    assert!(reason.contains(slot), "{reason}");
    assert!(reason.contains("`git worktree prune`"), "{reason}");
    assert_eq!(shell(&repo.main, "s", "git worktree prune"), None);
}

#[test]
fn an_answer_from_a_moved_worktree_names_the_repair() {
    let repo = Repo::project();
    let w = repo.worktree("w", "hex/a");
    repo.looping("w", "a", "running", "s-a", "gate.txt");
    repo.parked(RECORD, "a", &[]);
    let moved = w.with_file_name("moved");
    std::fs::rename(&w, &moved).expect("mv");
    let quote = repo.said("s-a", RECORD);
    let out = answer(&moved, RECORD, &quote);
    assert!(!out.ok, "{}", out.json);
    let fix = out.json["fix"].as_str().unwrap_or_default();
    assert!(
        fix.contains("`git worktree repair <its new path>`"),
        "{fix}"
    );
    assert!(
        fix.contains("if it was deleted, start .agents/goals/a.md again"),
        "{fix}"
    );
    git(&moved, &["worktree", "repair"]);
    let out = answer(&moved, RECORD, &quote);
    assert!(out.ok, "{}", out.json);
}

#[test]
fn a_later_loop_does_not_answer_an_ended_loops_record() {
    let repo = Repo::project();
    repo.looping("main", "h", "running", "s-h", "gate.txt");
    repo.parked(RECORD, "g", &[]);
    let quote = repo.said("s-h", RECORD);
    let out = answer(&repo.main, RECORD, &quote);
    assert!(!out.ok, "{}", out.json);
    assert!(
        out.json["fix"]
            .as_str()
            .is_some_and(|fix| fix.starts_with("start .agents/goals/g.md again")),
        "{}",
        out.json
    );
}

// --- the queue scope and the policy reads (`adr_0036` C-3606 to C-3608) ---------------

/// A loop of goal `slug` in a new linked worktree of `fix`, on branch `topic-<slug>`.
fn linked_loop(fix: &LoopFix, at: &Path, slug: &str, state: &str, extra: &Value) -> PathBuf {
    let path = dunce::canonicalize(at).expect("real").join(slug);
    let text = path.to_str().expect("utf-8");
    let branch = format!("topic-{slug}");
    fix.git(&["worktree", "add", "-q", "-b", &branch, text, "main"]);
    let mut session = json!({
        "v": 1, "queue": 1, "state": state, "session_id": format!("s-{slug}"),
        "goal_file": file_of(slug), "protected": [], "dod_sha": "0".repeat(64),
        "base": fix.git(&["rev-parse", "HEAD"]),
    });
    for (key, value) in extra.as_object().expect("keys") {
        session[key] = value.clone();
    }
    let hex = fix.common_dir().join("worktrees").join(slug).join("hex");
    std::fs::create_dir_all(&hex).expect("mkdir");
    std::fs::write(hex.join("goal-session.json"), session.to_string()).expect("write");
    path
}

/// A record of goal `slug`, of `class`, that blocks `blocks`; without an event it is parked.
fn record(fix: &LoopFix, slug: &str, class: Class, blocks: Blocks) -> String {
    let mut question = sample_question(&hex::ulid::record_id());
    question.goal = file_of(slug);
    question.class = class;
    question.blocks = blocks;
    fix.write_question(&question);
    question.id
}

/// A hold of `src/**` and of step `P2.1`.
fn hold() -> Blocks {
    Blocks {
        steps: vec!["p/P2.1".to_owned()],
        paths: vec!["src/**".to_owned()],
        ..Blocks::default()
    }
}

/// The pipeline worktree of `P2`, noted as made from the plan in `home`.
fn pipeline(fix: &LoopFix, at: &Path, home: &Path) -> PathBuf {
    let path = at.join("p2");
    let text = path.to_str().expect("utf-8");
    fix.git(&["worktree", "add", "-q", "-b", "hex/p--p2", text, "main"]);
    std::fs::write(
        fix.common_dir().join("worktrees/p2/hex-plan"),
        home.join(PLAN).to_str().expect("utf-8"),
    )
    .expect("note");
    path
}

/// `hex worktree commit` of `b/x.rs` as step `P2.1`, run from the main checkout.
fn commit_step(fix: &LoopFix, worktree: &Path) -> Run {
    std::fs::create_dir_all(worktree.join("b")).expect("mkdir");
    std::fs::write(worktree.join("b/x.rs"), "work\n").expect("write");
    let dir = worktree.to_str().expect("utf-8");
    fix.run(&[
        "worktree",
        "commit",
        "--worktree",
        dir,
        "--step",
        "P2.1",
        "-m",
        "work",
        "--json",
        "--",
        "b/x.rs",
    ])
}

fn printed(run: &Run) -> &Value {
    run.json
        .as_ref()
        .unwrap_or_else(|| panic!("{}{}", run.stdout, run.stderr))
}

fn check(fix: &LoopFix, dir: &Path) -> Value {
    printed(&fix.run_in(dir, &["queue", "check", "--range", "main..hex/x", "--json"])).clone()
}

#[test]
fn another_live_loops_decision_does_not_hold() {
    let fix = LoopFix::new();
    let tmp = tempfile::tempdir().expect("tempdir");
    // A runs in the main checkout and holds; B runs in a linked worktree, with its own door.
    fix.session(&[("queue", json!(1)), ("goal_file", json!(file_of("a")))]);
    let doors = json!([{"rule": "b.only", "globs": ["b/**"]}]);
    let extra = json!({"doors_sha": doors_sha(&doors), "doors": doors});
    let b = linked_loop(&fix, tmp.path(), "b", "running", &extra);
    record(&fix, "a", Class::OneWay, hold());
    fix.branch("hex/x", &[("src/view.rs", "x\n")]);

    assert_eq!(
        check(&fix, fix.root())["blocked"],
        json!(true),
        "A's own gate"
    );
    let checked = check(&fix, &b);
    assert_eq!(checked["blocked"], json!(false), "{checked}");

    let next = fix.run_in(&b, &["next", PLAN, "--json"]);
    assert_eq!(printed(&next)["batch"][0]["id"], "P2.1", "{}", next.stdout);
    assert!(printed(&next).get("parked").is_none(), "{}", next.stdout);

    let status = fix.run_in(&b, &["goal", "status", "--json"]);
    assert_eq!(
        printed(&status)["queue"]["open"],
        json!(0),
        "{}",
        status.stdout
    );
    assert_eq!(
        printed(&status)["parked_steps"],
        json!([]),
        "{}",
        status.stdout
    );

    // Committed from the main checkout: the loop is the pipeline worktree's, not the root's.
    let worktree = pipeline(&fix, tmp.path(), &b);
    let commit = commit_step(&fix, &worktree);
    let result = printed(&commit);
    assert_eq!(result["ok"], json!(true), "{result}");
    assert_eq!(result["one_way"][0]["rule"], json!("b.only"), "{result}");
}

#[test]
fn a_commit_in_an_untied_worktree_is_classified_by_the_roots_loop() {
    let fix = LoopFix::new();
    let tmp = tempfile::tempdir().expect("tempdir");
    let doors = json!([{"rule": "root.only", "globs": ["b/**"]}]);
    fix.session(&[
        ("queue", json!(1)),
        ("doors_sha", json!(doors_sha(&doors))),
        ("doors", doors),
    ]);
    // No loop of its own, not a track of the goal and no `hex-plan` note.
    let path = tmp.path().join("loose");
    let text = path.to_str().expect("utf-8");
    fix.git(&["worktree", "add", "-q", "-b", "hex/p--p2", text, "main"]);
    let commit = commit_step(&fix, &path);
    let result = printed(&commit);
    assert_eq!(result["one_way"][0]["rule"], json!("root.only"), "{result}");
}

#[test]
fn a_finished_loops_decision_still_holds() {
    let fix = LoopFix::new();
    let tmp = tempfile::tempdir().expect("tempdir");
    fix.session(&[("queue", json!(1))]);
    linked_loop(&fix, tmp.path(), "a", "done", &json!({}));
    let id = record(&fix, "a", Class::OneWay, hold());
    fix.branch("hex/x", &[("src/view.rs", "x\n")]);
    let checked = check(&fix, fix.root());
    assert_eq!(checked["blocked"], json!(true), "{checked}");
    assert_eq!(checked["blocking"][0]["id"], json!(id), "{checked}");
}

#[test]
fn queue_list_scopes_to_its_loop() {
    let fix = LoopFix::new();
    let tmp = tempfile::tempdir().expect("tempdir");
    fix.session(&[("queue", json!(1)), ("goal_file", json!(file_of("a")))]);
    let b = linked_loop(&fix, tmp.path(), "b", "running", &json!({}));
    let [of_a, of_b] = ["a", "b"].map(|slug| {
        let id = record(&fix, slug, Class::TwoWay, Blocks::default());
        fix.write_answer(&sample_answer(&id, "b"));
        id
    });
    let list = |args: &[&str]| {
        let mut all = vec!["queue", "list", "--due", "--json"];
        all.extend_from_slice(args);
        printed(&fix.run_in(&b, &all)).clone()
    };
    let own = list(&[]);
    assert_eq!(own["records"].as_array().map(Vec::len), Some(1), "{own}");
    assert_eq!(own["records"][0]["id"], json!(of_b), "{own}");
    assert_eq!(own["other_goals"], json!(1), "{own}");
    let text = fix.run_in(&b, &["queue", "list", "--due"]).stdout;
    assert!(
        text.contains("note: 1 decision of other live goal loops is not shown"),
        "{text}"
    );
    let named = list(&["--goal", &file_of("a")]);
    assert_eq!(named["records"][0]["id"], json!(of_a), "{named}");
    assert!(named.get("other_goals").is_none(), "{named}");
}

#[test]
fn a_done_session_sets_no_policy() {
    let fix = LoopFix::new();
    let tmp = tempfile::tempdir().expect("tempdir");
    let doors = json!([{"rule": "done.only", "globs": ["b/**"]}]);
    fix.session(&[
        ("queue", json!(1)),
        ("state", json!("done")),
        ("doors_sha", json!(doors_sha(&doors))),
        ("doors", doors),
        ("preauthorised", json!(["project"])),
    ]);
    fix.one_way_doors(&["Cargo.lock"]);
    let file = tmp.path().join("q.json");
    let option = |key: &str| json!({"key": key, "label": key, "consequence": "wins"});
    std::fs::write(
        &file,
        json!({
            "raised_by": "meta", "question": "Which way?", "options": [option("a"), option("b")],
            "recommended": "a", "rationale": "Cheaper.",
        })
        .to_string(),
    )
    .expect("decision");
    let added = fix.run(&[
        "queue",
        "add",
        "--json",
        "--file",
        file.to_str().expect("utf-8"),
    ]);
    let refusal = printed(&added)["error"].as_str().unwrap_or_default();
    assert!(refusal.contains("no goal session is running"), "{refusal}");

    let live = fix.run(&[
        "queue",
        "classify",
        "--json",
        "--paths",
        "b/x.rs",
        "Cargo.lock",
    ]);
    assert_eq!(
        printed(&live)["preauthorised"],
        json!([]),
        "{}",
        live.stdout
    );
    let rules: Vec<&Value> = printed(&live)["reasons"]
        .as_array()
        .expect("reasons")
        .iter()
        .map(|reason| &reason["rule"])
        .collect();
    assert_eq!(rules, [&json!("project")], "{}", live.stdout);

    let worktree = pipeline(&fix, tmp.path(), fix.root());
    let commit = commit_step(&fix, &worktree);
    assert_eq!(printed(&commit)["ok"], json!(true), "{}", commit.stdout);
    assert!(
        printed(&commit).get("one_way").is_none(),
        "{}",
        commit.stdout
    );

    let status = fix.run(&["goal", "status", "--json"]);
    assert_eq!(
        printed(&status)["session"]["state"],
        json!("done"),
        "{}",
        status.stdout
    );
}

#[test]
fn a_done_session_does_not_hide_an_unreadable_slot() {
    let repo = Repo::project();
    let home = repo.worktree("home", "hex/a");
    repo.worktree("other", "topic");
    repo.looping("home", "a", "done", "s", "gate.txt");
    // Readable, the done loop still protects.
    denied(edit(&home, "s", "gate.txt"), "protected by the goal loop");
    repo.write("other", "{");
    // The broken file may be this client's live loop, so no tool call passes.
    for file in ["gate.txt", "free.txt"] {
        denied(edit(&home, "s", file), "hex-guard failed");
    }
    assert_eq!(stop(&home, "s"), None);
}
