//! Contract tests for `hex worktree commit` on a goal loop: the `Hex-Assumes:`
//! and `Hex-Decided:` trailers a stamped step carries, the refusal of a
//! hand-written trailer, the hold on a withheld step, and the commit-time
//! classification of a loop branch that reclassifies a record.
//!
//! Pipeline worktrees are real `git worktree add` checkouts of `hex/p--<id>`
//! branches in a scratch directory next to the fixture repository. Records
//! and answers are written as raw run files; the verbs under test run through
//! the built binary.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};

use common::loopfix::{LoopFix, PLAN, Run, sample_answer, sample_event, sample_question};
use common::witnessed::write_witnessed_answer;
use hex::queue::fold;
use hex::queue::store::{self, Stored};
use hex::queue::types::{Blocks, Class, EventKind, State};
use hex::ulid;
use serde_json::{Value, json};
use tempfile::TempDir;

static NULL: Value = Value::Null;

/// No trailer of a kind on a commit.
const NONE: [&str; 0] = [];

/// The fixture plan: four pipelines (P4 after P2 and P3, both after P1), the
/// second one owning `b/` and the lockfile, and a contract wave.
fn plan_text() -> String {
    let pipelines = [
        ("P1", 1, "—", "a/"),
        ("P2", 2, "P1", "b/`, `Cargo.lock"),
        ("P3", 2, "P1", "c/"),
        ("P4", 3, "P2, P3", "d/"),
    ];
    let rows = pipelines
        .iter()
        .map(|(id, wave, depends, files)| {
            format!("| {id} | [Covers C-001] | `{files}` | {wave} | {depends} | | pending |\n")
        })
        .collect::<Vec<String>>()
        .concat();
    let steps = pipelines
        .iter()
        .map(|(id, _, _, files)| format!("- [ ] **Step {id}.1:** work\n  - Files: `{files}`\n"))
        .collect::<Vec<String>>()
        .concat();
    format!(
        "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: /hex-execute plan.md\n- Updated: 2026-12-01\n\n## Pipelines\n\n| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|----------|-------|----------------|------|------------|-------|--------|\n{rows}\n### Contract wave\n\n- [ ] **Step W1:** stub\n  - Files: `wave.rs`\n\nCheck: `true`\n\n### Pipeline steps\n\n{steps}"
    )
}

fn must<T, E: Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

/// The sorted strings of a JSON array; empty for anything else.
fn strings(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = value.as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    });
    out.sort();
    out
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A repository with the fixture plan, a decision queue and pipeline worktrees.
struct Env {
    fix: LoopFix,
    scratch: TempDir,
}

impl Env {
    /// The plan is committed and pushed; the goal session keeps a queue when
    /// `queue` is set.
    fn new(queue: bool) -> Self {
        let fix = LoopFix::new();
        must(
            fs::write(fix.root().join(PLAN), plan_text()),
            "the plan is written",
        );
        fix.one_way_doors(&["**/Cargo.lock"]);
        fix.git(&["add", "-A"]);
        fix.git(&["commit", "-q", "--allow-empty", "-m", "chore: plan"]);
        fix.push("main");
        if queue {
            fix.session(&[("queue", json!(1))]);
        }
        Self {
            fix,
            scratch: must(tempfile::tempdir(), "the scratch directory is created"),
        }
    }

    fn head(&self) -> String {
        self.fix.git(&["rev-parse", "HEAD"])
    }

    /// The worktree of pipeline `id` (`P2`) on its branch `hex/p--p2`.
    fn worktree(&self, id: &str) -> PathBuf {
        let slug = id.to_lowercase();
        let path = self.scratch.path().join(&slug);
        self.fix.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            &format!("hex/p--{slug}"),
            &text(&path),
            "main",
        ]);
        path
    }

    fn git_in(&self, worktree: &Path, args: &[&str]) -> String {
        let dir = text(worktree);
        let mut full = vec!["-C", dir.as_str()];
        full.extend_from_slice(args);
        self.fix.git(&full)
    }

    fn tip(&self, worktree: &Path) -> String {
        self.git_in(worktree, &["rev-parse", "HEAD"])
    }

    /// The values of trailer `key` on the tip of `worktree`.
    fn trailer(&self, worktree: &Path, key: &str) -> Vec<String> {
        let format = format!("--format=%(trailers:key={key},valueonly)");
        self.git_in(worktree, &["log", "-1", &format])
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Writes `content` to `file` in `worktree` and runs `worktree commit` on it.
    fn commit(
        &self,
        worktree: &Path,
        step: Option<&str>,
        message: &str,
        file: &str,
        content: &str,
    ) -> Run {
        let target = worktree.join(file);
        if let Some(parent) = target.parent() {
            must(fs::create_dir_all(parent), "the directory is created");
        }
        must(fs::write(&target, content), "the file is written");
        let dir = text(worktree);
        let mut args = vec!["worktree", "commit", "--worktree", dir.as_str()];
        if let Some(step) = step {
            args.extend(["--step", step]);
        }
        args.extend(["-m", message, "--json", "--", file]);
        self.fix.run(&args)
    }

    /// A commit of step `step` that must succeed; returns its sha.
    fn commit_ok(&self, worktree: &Path, step: &str, file: &str) -> String {
        let run = self.commit(worktree, Some(step), "work", file, "work\n");
        assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
        assert_eq!(body(&run)["ok"], json!(true), "{}", run.stdout);
        let sha = body(&run)["sha"].as_str().unwrap_or_default().to_owned();
        assert_eq!(sha, self.tip(worktree), "{}", run.stdout);
        sha
    }

    /// Writes a record of `class` blocking `steps`.
    fn raise(&self, class: Class, steps: &[&str]) -> String {
        let mut question = sample_question(&ulid::record_id());
        question.class = class;
        question.blocks = Blocks {
            steps: steps.iter().map(|step| (*step).to_owned()).collect(),
            ..Blocks::default()
        };
        self.fix.write_question(&question);
        question.id
    }

    fn event(&self, id: &str, kind: EventKind, data: Value) {
        self.fix.append_event(&sample_event(id, kind, data));
    }

    /// A `two_way` record blocking `steps` that the run proceeded on.
    fn assume(&self, steps: &[&str]) -> String {
        let id = self.raise(Class::TwoWay, steps);
        self.event(
            &id,
            EventKind::Proceeded,
            json!({"option": "a", "base_sha": self.head()}),
        );
        id
    }

    /// A record blocking `p/P2.1` in `state`.
    fn in_state(&self, state: State) -> String {
        let id = self.assume(&["p/P2.1"]);
        match state {
            State::Parked => self.event(&id, EventKind::Parked, json!({"base_sha": self.head()})),
            State::Answered => self.fix.write_answer(&sample_answer(&id, "b")),
            State::Frozen => {
                self.fix.write_answer(&sample_answer(&id, "b"));
                self.event(&id, EventKind::Frozen, json!({"steps": [], "commits": []}));
            }
            State::Applied => self.event(&id, EventKind::Applied, json!({"outcome": "confirmed"})),
            _ => {}
        }
        assert_eq!(self.state_of(&id), state, "the fixture reaches the state");
        id
    }

    fn records(&self) -> Vec<Stored> {
        must(store::read_all(&self.fix.common_dir()), "the queue reads")
    }

    fn state_of(&self, id: &str) -> State {
        let views = must(
            fold::fold_all(&self.records(), &fold::now()),
            "the queue folds",
        );
        views
            .into_iter()
            .find(|view| view.question.id == id)
            .map_or_else(|| panic!("record {id} is in the queue"), |view| view.state)
    }

    fn kinds(&self, id: &str) -> Vec<EventKind> {
        self.records()
            .into_iter()
            .find(|record| record.question.id == id)
            .map_or_default(|record| record.events.iter().map(|event| event.kind).collect())
    }

    fn event_data(&self, id: &str, kind: EventKind) -> Option<Value> {
        self.records()
            .into_iter()
            .find(|record| record.question.id == id)?
            .events
            .into_iter()
            .find(|event| event.kind == kind)
            .map(|event| event.data)
    }

    /// `hex queue <verb> <id> <extra...> --json`.
    fn verb(&self, verb: &str, id: &str, extra: &[&str]) -> Run {
        let mut args = vec!["queue", verb, id];
        args.extend_from_slice(extra);
        self.fix.run_json(&args)
    }

    fn check(&self, range: &str) -> Run {
        self.fix.run_json(&["queue", "check", "--range", range])
    }

    fn commit_count(&self) -> String {
        self.fix.git(&["rev-list", "--all", "--count"])
    }
}

/// The `one_way` rule ids a commit answer lists, sorted.
fn one_way_rules(run: &Run) -> Vec<String> {
    let mut rules: Vec<String> = body(run)["one_way"].as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(|entry| entry["rule"].as_str().map(str::to_owned))
            .collect()
    });
    rules.sort();
    rules
}

fn assert_refused(run: &Run, what: &str) {
    assert_eq!(run.code, Some(1), "{what}: {}{}", run.stdout, run.stderr);
    assert_eq!(body(run)["ok"], json!(false), "{what}: {}", run.stdout);
}

fn error_of(run: &Run) -> String {
    body(run)["error"].as_str().unwrap_or_default().to_owned()
}

// Stamping.

#[test]
fn a_step_of_an_assumed_record_carries_hex_assumes_beside_hex_step() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    env.commit_ok(&wt, "P2.1", "b/one.txt");
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), vec![id]);
    assert_eq!(env.trailer(&wt, "Hex-Step"), ["P2.1"]);
}

#[test]
fn a_step_after_the_blocked_one_carries_the_trailer_and_a_sibling_does_not() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let after = env.worktree("P4");
    env.commit_ok(&after, "P4.1", "d/one.txt");
    assert_eq!(env.trailer(&after, "Hex-Assumes"), vec![id], "a descendant");
    let sibling = env.worktree("P3");
    env.commit_ok(&sibling, "P3.1", "c/one.txt");
    assert_eq!(env.trailer(&sibling, "Hex-Assumes"), NONE, "a sibling");
    assert_eq!(env.trailer(&sibling, "Hex-Step"), ["P3.1"]);
}

#[test]
fn a_step_of_an_applied_record_carries_hex_decided() {
    let env = Env::new(true);
    let id = env.in_state(State::Applied);
    let wt = env.worktree("P2");
    env.commit_ok(&wt, "P2.1", "b/one.txt");
    assert_eq!(env.trailer(&wt, "Hex-Decided"), vec![id]);
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), NONE);
}

#[test]
fn a_step_without_a_record_carries_hex_step_only() {
    let env = Env::new(true);
    let wt = env.worktree("P2");
    env.commit_ok(&wt, "P2.1", "b/one.txt");
    assert_eq!(env.trailer(&wt, "Hex-Step"), ["P2.1"]);
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), NONE);
    assert_eq!(env.trailer(&wt, "Hex-Decided"), NONE);
}

#[test]
fn a_commit_without_a_step_is_not_stamped() {
    let env = Env::new(true);
    env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let run = env.commit(&wt, None, "work", "b/one.txt", "work\n");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), NONE);
}

// Hand-written trailers.

#[test]
fn a_hand_written_ledger_trailer_is_refused_whatever_the_session() {
    for queue in [true, false] {
        for step in [Some("P2.1"), None] {
            for line in [
                "Hex-Assumes: 01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "Hex-Decided: 01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "hex-assumes : 01ARZ3NDEKTSV4RRFFQ69G5FAV",
            ] {
                let what = format!("queue {queue}, step {step:?}, {line}");
                let env = Env::new(queue);
                let wt = env.worktree("P2");
                let before = env.tip(&wt);
                let message = format!("work\n\n{line}");
                let run = env.commit(&wt, step, &message, "b/one.txt", "work\n");
                assert_refused(&run, &what);
                let key = line.split([':', ' ']).next().unwrap_or_default();
                assert!(
                    error_of(&run).to_lowercase().contains(&key.to_lowercase()),
                    "{what}: {}",
                    run.stdout
                );
                assert_eq!(env.tip(&wt), before, "{what}: nothing is committed");
            }
        }
    }
}

#[test]
fn a_hand_written_hex_step_is_still_refused() {
    let env = Env::new(true);
    let wt = env.worktree("P2");
    let run = env.commit(
        &wt,
        Some("P2.1"),
        "work\n\nHex-Step: P2.1",
        "b/one.txt",
        "x\n",
    );
    assert_refused(&run, "Hex-Step");
}

// Withheld steps.

#[test]
fn a_withheld_step_exits_one_naming_the_record() {
    for state in [State::Parked, State::Answered, State::Frozen] {
        let env = Env::new(true);
        let id = env.in_state(state);
        for (pipeline, step, file) in [("P2", "P2.1", "b/one.txt"), ("P4", "P4.1", "d/one.txt")] {
            let wt = env.worktree(pipeline);
            let before = env.tip(&wt);
            let run = env.commit(&wt, Some(step), "work", file, "work\n");
            assert_refused(&run, &format!("{state:?} {step}"));
            assert!(
                error_of(&run).contains(&id),
                "{state:?} {step}: the error names the record: {}",
                run.stdout
            );
            assert_eq!(env.tip(&wt), before, "{state:?} {step}: nothing committed");
        }
    }
}

#[test]
fn a_step_the_record_does_not_hold_commits_while_another_is_withheld() {
    let env = Env::new(true);
    env.in_state(State::Parked);
    let wt = env.worktree("P3");
    env.commit_ok(&wt, "P3.1", "c/one.txt");
}

// An assumed record confirmed by a late yes.

#[test]
fn a_late_yes_confirms_the_stamped_commit_and_adds_none() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let sha = env.commit_ok(&wt, "P2.1", "b/one.txt");
    assert_eq!(env.state_of(&id), State::Assumed);
    let commits = env.commit_count();
    env.fix.write_answer(&sample_answer(&id, "a"));
    let run = env.verb("apply", &id, &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["state"], json!("applied"));
    assert_eq!(body(&run)["outcome"], json!("confirmed"));
    assert_eq!(env.state_of(&id), State::Applied);
    assert_eq!(env.tip(&wt), sha, "the commit stays the tip");
    assert_eq!(env.commit_count(), commits, "no commit is added");
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), vec![id], "trailers stay");
}

// An assumed record reversed by a late no.

#[test]
fn a_late_no_freezes_blocks_the_range_and_reverses_both_commits() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let first = env.commit_ok(&wt, "P2.1", "b/one.txt");
    let second = env.commit_ok(&wt, "P2.1", "b/two.txt");
    let mut both = vec![first.clone(), second.clone()];
    both.sort();
    env.fix.write_answer(&sample_answer(&id, "b"));
    let late = env.verb("apply", &id, &[]);
    assert_eq!(late.code, Some(0), "{}", late.stdout);
    assert_eq!(body(&late)["state"], json!("frozen"));
    assert_eq!(strings(&body(&late)["revert"]), both);
    assert!(body(&late)["escalate"].as_array().is_none_or(Vec::is_empty));
    assert_eq!(env.state_of(&id), State::Frozen);

    let range = "main..hex/p--p2";
    let blocked = env.check(range);
    assert_eq!(blocked.code, Some(1), "{}", blocked.stdout);
    assert_eq!(body(&blocked)["blocked"], json!(true), "{}", blocked.stdout);
    let entry = &body(&blocked)["blocking"][0];
    assert_eq!(entry["id"], json!(id), "{}", blocked.stdout);
    assert_eq!(strings(&entry["shas"]), both, "{}", blocked.stdout);

    env.git_in(&wt, &["revert", "--no-edit", &second]);
    env.git_in(&wt, &["revert", "--no-edit", &first]);
    let done = env.verb("apply", &id, &["--done"]);
    assert_eq!(done.code, Some(0), "{}", done.stdout);
    assert_eq!(body(&done)["state"], json!("applied"));
    assert_eq!(body(&done)["outcome"], json!("reversed"));
    assert_eq!(env.state_of(&id), State::Applied);
    let after = env.check(range);
    assert_eq!(after.code, Some(0), "{}", after.stdout);
    assert_eq!(body(&after)["blocked"], json!(false), "{}", after.stdout);
}

// Commit-time classification of a loop branch.

#[test]
fn a_lockfile_commit_on_a_loop_branch_reclassifies_and_parks_the_record() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let run = env.commit(&wt, Some("P2.1"), "work", "Cargo.lock", "# lock\n");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(body(&run)["ok"], json!(true), "{}", run.stdout);
    assert_eq!(one_way_rules(&run), ["project"], "{}", run.stdout);
    let sha = env.tip(&wt);
    assert_eq!(body(&run)["sha"], json!(sha));
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), vec![id.clone()]);

    assert_eq!(env.state_of(&id), State::Parked);
    assert!(env.kinds(&id).contains(&EventKind::Reclassified));
    let data = env
        .event_data(&id, EventKind::Reclassified)
        .expect("a reclassified event");
    assert_eq!(data["from"], json!("two_way"), "{data}");
    assert_eq!(data["to"], json!("one_way"), "{data}");
    assert!(data["reasons"].to_string().contains("project"), "{data}");

    let blocked = env.check("main..hex/p--p2");
    assert_eq!(blocked.code, Some(1), "{}", blocked.stdout);
    assert_eq!(body(&blocked)["blocked"], json!(true), "{}", blocked.stdout);
    assert_eq!(body(&blocked)["blocking"][0]["id"], json!(id));
    assert_eq!(
        strings(&body(&blocked)["blocking"][0]["shas"]),
        vec![sha],
        "{}",
        blocked.stdout
    );
}

#[test]
fn a_directory_path_does_not_hide_a_lockfile_from_the_commit_classification() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    must(
        fs::create_dir_all(wt.join("b/sub")),
        "the directory is created",
    );
    must(
        fs::write(wt.join("b/sub/Cargo.lock"), "# lock\n"),
        "the lockfile is written",
    );
    let dir = text(&wt);
    let run = env.fix.run(&[
        "worktree",
        "commit",
        "--worktree",
        &dir,
        "--step",
        "P2.1",
        "-m",
        "work",
        "--json",
        "--",
        "b",
    ]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(one_way_rules(&run), ["project"], "{}", run.stdout);
    assert_eq!(env.state_of(&id), State::Parked);
    assert!(env.kinds(&id).contains(&EventKind::Reclassified));
}

// Windows forbids a tab in a file name, so the quoted path cannot exist there.
#[cfg(unix)]
#[test]
fn a_path_git_would_quote_does_not_hide_a_lockfile_from_the_commit_classification() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let run = env.commit(
        &wt,
        Some("P2.1"),
        "work",
        "b/tab\tdir/Cargo.lock",
        "# lock\n",
    );
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(one_way_rules(&run), ["project"], "{}", run.stdout);
    assert_eq!(strings(&body(&run)["files"]), ["b/tab\tdir/Cargo.lock"]);
    assert_eq!(env.state_of(&id), State::Parked);
}

#[cfg(unix)]
#[test]
fn a_failed_event_write_keeps_the_commit_ok_and_names_it() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let events = env
        .fix
        .common_dir()
        .join("hex/queue")
        .join(&id)
        .join("events");
    let mode = must(fs::metadata(&events), "the events directory exists").permissions();
    must(
        fs::set_permissions(&events, fs::Permissions::from_mode(0o500)),
        "the events directory is locked",
    );
    // Permission bits do not bind root, so no failure can be provoked there.
    let bound = fs::write(events.join(".probe"), b"").is_err();
    let run = env.commit(&wt, Some("P2.1"), "work", "Cargo.lock", "# lock\n");
    must(
        fs::set_permissions(&events, mode),
        "the events directory is restored",
    );
    if !bound {
        return;
    }
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(body(&run)["ok"], json!(true), "{}", run.stdout);
    let sha = env.tip(&wt);
    let note = body(&run)["one_way_error"].as_str().unwrap_or_default();
    assert!(note.contains(&sha), "{note}");
    assert_eq!(one_way_rules(&run), ["project"], "{}", run.stdout);
}

#[test]
fn a_late_yes_on_a_reclassified_record_confirms_it() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let commit = env.commit(&wt, Some("P2.1"), "work", "Cargo.lock", "# lock\n");
    assert_eq!(commit.code, Some(0), "{}", commit.stdout);
    assert_eq!(env.state_of(&id), State::Parked);
    write_witnessed_answer(&env.fix, &id, "a");
    let run = env.verb("apply", &id, &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["outcome"], json!("confirmed"), "{}", run.stdout);
    assert_eq!(env.state_of(&id), State::Applied);
}

#[test]
fn a_lockfile_commit_without_the_trailer_lists_the_rule_and_reclassifies_nothing() {
    let env = Env::new(true);
    let id = env.assume(&["p/P3.1"]);
    let wt = env.worktree("P2");
    let run = env.commit(&wt, Some("P2.1"), "work", "Cargo.lock", "# lock\n");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(one_way_rules(&run), ["project"], "{}", run.stdout);
    assert_eq!(env.trailer(&wt, "Hex-Assumes"), NONE);
    assert_eq!(env.state_of(&id), State::Assumed);
    assert!(!env.kinds(&id).contains(&EventKind::Reclassified));
}

#[test]
fn a_plain_commit_on_a_loop_branch_lists_no_rule_and_keeps_the_record_assumed() {
    let env = Env::new(true);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let run = env.commit(&wt, Some("P2.1"), "work", "b/one.txt", "work\n");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(one_way_rules(&run).is_empty(), "{}", run.stdout);
    assert_eq!(env.state_of(&id), State::Assumed);
    assert!(!env.kinds(&id).contains(&EventKind::Reclassified));
}

#[test]
fn a_branch_without_a_queue_session_is_not_classified() {
    let env = Env::new(false);
    let id = env.assume(&["p/P2.1"]);
    let wt = env.worktree("P2");
    let run = env.commit(&wt, Some("P2.1"), "work", "Cargo.lock", "# lock\n");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(one_way_rules(&run).is_empty(), "{}", run.stdout);
    assert_eq!(env.state_of(&id), State::Assumed);
    assert!(!env.kinds(&id).contains(&EventKind::Reclassified));
}
