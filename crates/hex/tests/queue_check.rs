//! Contract tests for `hex queue check` and `hex queue add`: the hold sets that
//! block a merge range, the one-way change nobody declared and the three ways
//! a change is covered, the validation, class and first event of a raised
//! decision, the queue caps, `supersedes`, and the refusal of a goal that keeps
//! a queue whose directory is missing.
//!
//! The fixture builds history with plain `git commit --trailer` calls, the way
//! `worktree commit` stamps a commit, and writes raw run files beside it. The
//! decision file `queue add` reads lives in a scratch directory outside the
//! repository.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fmt::Display;
use std::fs;

use common::loopfix::{GOAL, LoopFix, Run, sample_answer, sample_event, sample_question};
use hex::queue::class::{default_doors, doors_sha};
use hex::queue::fold;
use hex::queue::store::{self, Stored};
use hex::queue::types::{Blocks, Class, EventKind, Range, State};
use hex::ulid;
use serde_json::{Value, json};
use tempfile::TempDir;

static NULL: Value = Value::Null;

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

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

/// The ids the check lists as blocking, sorted.
fn blocking_ids(run: &Run) -> Vec<String> {
    let mut ids: Vec<String> = body(run)["blocking"].as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(|entry| entry["id"].as_str().map(str::to_owned))
            .collect()
    });
    ids.sort();
    ids
}

/// The shas the check lists under record `id`; `None` when it lists none.
fn blocking_shas(run: &Run, id: &str) -> Option<Vec<String>> {
    let entry = body(run)["blocking"]
        .as_array()?
        .iter()
        .find(|entry| entry["id"].as_str() == Some(id))?;
    Some(strings(&entry["shas"]))
}

fn blocks_paths(paths: &[&str]) -> Blocks {
    Blocks {
        paths: texts(paths),
        ..Blocks::default()
    }
}

/// The project's one-way doors in this file.
const DOORS: &[&str] = &[
    "**/package.json",
    "**/Cargo.toml",
    "**/Cargo.lock",
    "**/go.sum",
];

/// [`DOORS`] as owned globs.
fn doors() -> Vec<String> {
    texts(DOORS)
}

/// An older session's snapshot, with two rules to tell apart.
fn two_rules() -> (&'static str, Value) {
    (
        "doors",
        json!([
            {"rule": "dep.lock", "globs": ["**/*.lock"]},
            {"rule": "dep.manifest", "globs": ["**/package.json"]},
        ]),
    )
}

/// A repository whose goal session keeps a decision queue.
struct Env {
    fix: LoopFix,
    scratch: TempDir,
}

impl Env {
    /// The session carries `queue: 1` and `extra`; `hex/queue/` does not exist yet.
    fn bare(extra: &[(&str, Value)]) -> Self {
        let fix = LoopFix::new();
        let mut keys = vec![("queue", json!(1))];
        keys.extend(extra.iter().cloned());
        fix.session(&keys);
        fix.one_way_doors(DOORS);
        fix.git(&[
            "commit",
            "-q",
            "-m",
            "chore: doors",
            ".agents/memory/hex.md",
        ]);
        Self {
            fix,
            scratch: must(tempfile::tempdir(), "the scratch directory is created"),
        }
    }

    /// As [`Env::bare`], plus one unrelated assumed record so the queue exists.
    fn with(extra: &[(&str, Value)]) -> Self {
        let env = Self::bare(extra);
        let other = env.raise("meta", Class::TwoWay, Blocks::default());
        env.proceed(&other, &env.head());
        env
    }

    fn new() -> Self {
        Self::with(&[])
    }

    fn head(&self) -> String {
        self.fix.git(&["rev-parse", "HEAD"])
    }

    fn sha(&self, rev: &str) -> String {
        self.fix.git(&["rev-parse", rev])
    }

    /// Writes a question raised by `raised_by` and returns its id.
    fn raise(&self, raised_by: &str, class: Class, blocks: Blocks) -> String {
        let mut question = sample_question(&ulid::record_id());
        raised_by.clone_into(&mut question.raised_by);
        question.class = class;
        question.blocks = blocks;
        self.fix.write_question(&question);
        question.id
    }

    fn event(&self, id: &str, kind: EventKind, data: Value) {
        self.fix.append_event(&sample_event(id, kind, data));
    }

    fn proceed(&self, id: &str, base: &str) {
        self.event(
            id,
            EventKind::Proceeded,
            json!({"option": "a", "base_sha": base}),
        );
    }

    /// A `two_way` record that proceeded at the current head and then reached
    /// `state`.
    fn record_in(&self, state: State, blocks: Blocks) -> String {
        let base = self.head();
        let id = self.raise("meta", Class::TwoWay, blocks);
        self.proceed(&id, &base);
        match state {
            State::Assumed => {}
            State::Parked => self.event(&id, EventKind::Parked, json!({"base_sha": base})),
            State::Answered => self.fix.write_answer(&sample_answer(&id, "b")),
            State::Frozen => {
                self.fix.write_answer(&sample_answer(&id, "b"));
                self.event(&id, EventKind::Frozen, json!({"steps": [], "commits": []}));
            }
            State::Applied => self.event(&id, EventKind::Applied, json!({"outcome": "confirmed"})),
            State::Withdrawn => self.event(&id, EventKind::Withdrawn, json!({})),
            State::Superseded => panic!("a record is superseded by another record"),
        }
        assert_eq!(self.state_of(&id), state, "the fixture reaches the state");
        id
    }

    /// An applied `one_way` record that blocks `paths`.
    fn applied_one_way(&self, class: Class, paths: &[&str]) -> String {
        let id = self.raise("meta", class, blocks_paths(paths));
        self.event(&id, EventKind::Parked, json!({"base_sha": self.head()}));
        self.fix.write_answer(&sample_answer(&id, "a"));
        self.event(&id, EventKind::Applied, json!({"outcome": "chosen"}));
        assert_eq!(self.state_of(&id), State::Applied);
        id
    }

    fn records(&self) -> Vec<Stored> {
        must(store::read_all(&self.fix.common_dir()), "the queue reads")
    }

    /// The records the spine raised.
    fn spine(&self) -> Vec<Stored> {
        self.records()
            .into_iter()
            .filter(|record| record.question.raised_by == "spine")
            .collect()
    }

    fn stored(&self, id: &str) -> Stored {
        self.records()
            .into_iter()
            .find(|record| record.question.id == id)
            .unwrap_or_else(|| panic!("record {id} is in the queue"))
    }

    fn state_of(&self, id: &str) -> State {
        let records = self.records();
        let views = must(fold::fold_all(&records, &fold::now()), "the queue folds");
        views
            .into_iter()
            .find(|view| view.question.id == id)
            .map_or_else(|| panic!("record {id} is in the queue"), |view| view.state)
    }

    /// Writes `text` to `path` on `main` and commits it.
    fn main_file(&self, path: &str, text: &str) {
        let target = self.fix.root().join(path);
        if let Some(parent) = target.parent() {
            must(fs::create_dir_all(parent), "the directory is created");
        }
        must(fs::write(&target, text), "the file is written");
        self.fix.git(&["add", "-A"]);
        self.fix
            .git(&["commit", "-q", "-m", &format!("chore: {path}")]);
    }

    /// Commits `text` to `path` on loop branch `branch` (created from `main`
    /// when absent) with `trailers`, returns to `main` and returns the commit.
    fn commit_on(&self, branch: &str, path: &str, text: &str, trailers: &[String]) -> String {
        self.enter(branch);
        let target = self.fix.root().join(path);
        if let Some(parent) = target.parent() {
            must(fs::create_dir_all(parent), "the directory is created");
        }
        must(fs::write(&target, text), "the file is written");
        self.fix.git(&["add", "-A"]);
        let message = format!("work in {path}");
        let mut args = vec!["commit", "-q", "-m", message.as_str()];
        for trailer in trailers {
            args.push("--trailer");
            args.push(trailer);
        }
        self.fix.git(&args);
        self.leave()
    }

    /// Runs the git command `args` on a branch created from `main`, commits
    /// the result and returns to `main`.
    fn change_on(&self, branch: &str, args: &[&str]) -> String {
        self.enter(branch);
        self.fix.git(args);
        self.fix.git(&["commit", "-q", "-m", "change"]);
        self.leave()
    }

    fn enter(&self, branch: &str) {
        let known = self.fix.git(&["branch", "--list", branch]);
        if known.trim().is_empty() {
            self.fix.git(&["checkout", "-q", "-b", branch, "main"]);
        } else {
            self.fix.git(&["checkout", "-q", branch]);
        }
    }

    fn leave(&self) -> String {
        let sha = self.head();
        self.fix.git(&["checkout", "-q", "main"]);
        sha
    }

    fn check(&self, range: &str) -> Run {
        self.fix.run_json(&["queue", "check", "--range", range])
    }

    /// Writes `text` as the decision file and runs `queue add --file` on it.
    fn add_text(&self, text: &str) -> Run {
        let file = self.scratch.path().join("q.json");
        must(fs::write(&file, text), "the decision file is written");
        let path = file.to_string_lossy().into_owned();
        self.fix.run_json(&["queue", "add", "--file", &path])
    }

    fn add(&self, input: &Value) -> Run {
        self.add_text(&input.to_string())
    }
}

/// A valid decision file raised by `raised_by`, blocking `paths`.
fn input(raised_by: &str, paths: &[&str]) -> Value {
    json!({
        "raised_by": raised_by,
        "question": "Which way?",
        "options": [
            {"key": "a", "label": "Left", "consequence": "Left wins"},
            {"key": "b", "label": "Right", "consequence": "Right wins"},
        ],
        "recommended": "a",
        "rationale": "Left is cheaper.",
        "blocks": {"paths": paths},
        "acts": [],
    })
}

/// `base` with `key` set to `value`.
fn with(mut base: Value, key: &str, value: Value) -> Value {
    if let Some(object) = base.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
    base
}

/// `base` with `blocks.key` set to `value`.
fn with_block(mut base: Value, key: &str, value: Value) -> Value {
    if let Some(blocks) = base.get_mut("blocks").and_then(Value::as_object_mut) {
        blocks.insert(key.to_owned(), value);
    }
    base
}

fn assert_passes(run: &Run, what: &str) {
    assert_eq!(run.code, Some(0), "{what}: {}", run.stdout);
    assert_eq!(body(run)["ok"], json!(true), "{what}");
    assert_eq!(body(run)["command"], json!("queue check"), "{what}");
    assert_eq!(body(run)["blocked"], json!(false), "{what}");
    assert!(blocking_ids(run).is_empty(), "{what}: {}", run.stdout);
    assert!(
        body(run).get("raised").is_none_or(Value::is_null),
        "{what}: {}",
        run.stdout
    );
}

fn assert_blocked(run: &Run, what: &str) {
    assert_eq!(run.code, Some(1), "{what}: {}", run.stdout);
    assert_eq!(body(run)["blocked"], json!(true), "{what}: {}", run.stdout);
}

fn assert_refused(run: &Run, what: &str) {
    assert_eq!(run.code, Some(1), "{what}: {}", run.stdout);
    assert_eq!(body(run)["ok"], json!(false), "{what}: {}", run.stdout);
    assert!(
        body(run)["error"].as_str().is_some_and(|e| !e.is_empty()),
        "{what}: {}",
        run.stdout
    );
}

// Hold sets.

#[test]
fn open_records_block_the_range_that_holds_their_trailer_commits() {
    for state in [State::Parked, State::Answered, State::Frozen] {
        let env = Env::new();
        let id = env.record_in(state, Blocks::default());
        let sha = env.commit_on(
            "hex/x",
            "notes/a.txt",
            "work\n",
            &[format!("Hex-Assumes: {id}")],
        );
        let run = env.check("main..hex/x");
        assert_blocked(&run, &format!("{state:?}"));
        assert_eq!(blocking_ids(&run), vec![id.clone()], "{state:?}");
        assert_eq!(blocking_shas(&run, &id), Some(vec![sha]), "{state:?}");
        let reason = &body(&run)["blocking"][0]["reason"];
        assert!(reason.as_str().is_some_and(|r| !r.is_empty()), "{reason}");
        assert!(env.spine().is_empty(), "a hold raises no record");
    }
}

#[test]
fn a_blocked_range_names_the_record_in_text_mode() {
    let env = Env::new();
    let id = env.record_in(State::Frozen, Blocks::default());
    env.commit_on(
        "hex/x",
        "notes/a.txt",
        "work\n",
        &[format!("Hex-Assumes: {id}")],
    );
    let run = env.fix.run(&["queue", "check", "--range", "main..hex/x"]);
    assert_eq!(run.code, Some(1), "{}", run.stderr);
    assert!(run.stdout.contains(&id), "{}", run.stdout);
}

#[test]
fn assumed_and_terminal_records_block_nothing() {
    for state in [State::Assumed, State::Applied, State::Withdrawn] {
        let env = Env::new();
        let id = env.record_in(state, blocks_paths(&["src/view.rs"]));
        env.commit_on(
            "hex/x",
            "src/view.rs",
            "fn a() {}\n",
            &[format!("Hex-Assumes: {id}")],
        );
        assert_passes(&env.check("main..hex/x"), &format!("{state:?}"));
    }
}

#[test]
fn a_trailer_commit_outside_the_range_does_not_block_it() {
    let env = Env::new();
    let id = env.record_in(State::Frozen, Blocks::default());
    env.commit_on(
        "hex/x",
        "notes/a.txt",
        "work\n",
        &[format!("Hex-Assumes: {id}")],
    );
    env.commit_on("hex/y", "notes/b.txt", "other\n", &[]);
    assert_passes(&env.check("main..hex/y"), "an unrelated branch");
}

#[test]
fn an_open_record_blocks_the_range_touching_its_paths() {
    let env = Env::new();
    let id = env.record_in(State::Parked, blocks_paths(&["src/view.rs"]));
    let hit = env.commit_on("hex/x", "src/view.rs", "fn a() {}\n", &[]);
    env.commit_on("hex/y", "docs/view.md", "text\n", &[]);
    let run = env.check("main..hex/x");
    assert_blocked(&run, "the blocked path");
    assert_eq!(blocking_shas(&run, &id), Some(vec![hit]));
    assert_passes(&env.check("main..hex/y"), "another path");
}

#[test]
fn an_open_record_blocks_the_range_that_changes_its_symbol() {
    let env = Env::new();
    let blocks = Blocks {
        symbols: texts(&["render_view"]),
        ..Blocks::default()
    };
    let id = env.record_in(State::Parked, blocks);
    let hit = env.commit_on("hex/x", "lib/draw.rs", "fn render_view() {}\n", &[]);
    env.commit_on("hex/y", "lib/other.rs", "fn draw() {}\n", &[]);
    let run = env.check("main..hex/x");
    assert_blocked(&run, "the symbol");
    assert_eq!(blocking_shas(&run, &id), Some(vec![hit]));
    assert_passes(&env.check("main..hex/y"), "another symbol");
}

/// A record the read leaves out holds nothing the gate can see, so the check
/// refuses the range and names the record instead of letting it through.
#[cfg(unix)]
#[test]
fn a_skipped_open_record_keeps_the_range_refused() {
    use std::os::unix::fs::PermissionsExt;

    type Tamper = fn(&Env, &std::path::Path);
    let tampers: [(&str, Tamper); 2] = [
        ("mode 0644", |_, question| {
            must(
                fs::set_permissions(question, fs::Permissions::from_mode(0o644)),
                "the mode changes",
            );
        }),
        ("hard link", |env, question| {
            must(
                fs::hard_link(question, env.fix.root().join("alias.json")),
                "the second link is made",
            );
        }),
    ];
    for (why, tamper) in tampers {
        let env = Env::new();
        let id = env.record_in(State::Parked, Blocks::default());
        env.commit_on(
            "hex/x",
            "notes/a.txt",
            "work\n",
            &[format!("Hex-Assumes: {id}")],
        );
        assert_blocked(&env.check("main..hex/x"), "before the tamper");
        let question = env
            .fix
            .common_dir()
            .join("hex")
            .join("queue")
            .join(&id)
            .join("question.json");
        tamper(&env, &question);
        let run = env.check("main..hex/x");
        assert_refused(&run, why);
        assert!(run.stdout.contains(&id), "{why}: {}", run.stdout);
    }
}

// An undeclared one-way change.

#[test]
fn an_undeclared_one_way_change_blocks_and_raises_one_spine_record() {
    let env = Env::new();
    let base = env.sha("main");
    let sha = env.commit_on("hex/x", "package.json", "{}\n", &[]);
    let run = env.check("main..hex/x");
    assert_blocked(&run, "package.json");
    let spine = env.spine();
    assert_eq!(spine.len(), 1, "{}", run.stdout);
    let record = &spine[0].question;
    assert_eq!(body(&run)["raised"], json!(record.id), "{}", run.stdout);
    assert_eq!(record.class, Class::OneWay);
    assert!(record.class_reasons.contains(&"project".to_owned()));
    assert_eq!(record.blocks.paths, ["package.json"]);
    assert_eq!(
        record.blocks.range,
        Some(Range {
            base,
            head: sha.clone()
        })
    );
    assert!(
        record
            .question
            .starts_with("Merge one-way change package.json"),
        "{}",
        record.question
    );
    assert_eq!(record.recommended, "a");
    assert_eq!(env.state_of(&record.id), State::Parked);
    assert_eq!(blocking_shas(&run, &record.id), Some(vec![sha]));
}

#[test]
fn a_second_check_of_the_same_range_raises_nothing_new() {
    let env = Env::new();
    let base = env.sha("main");
    let sha = env.commit_on("hex/x", "package.json", "{}\n", &[]);
    let first = env.check("main..hex/x");
    assert_blocked(&first, "the first check");
    let id = env.spine()[0].question.id.clone();
    for range in ["main..hex/x".to_owned(), format!("{base}..{sha}")] {
        let again = env.check(&range);
        assert_blocked(&again, &range);
        assert_eq!(env.spine().len(), 1, "{range}: {}", again.stdout);
        assert!(blocking_ids(&again).contains(&id), "{range}");
    }
}

#[test]
fn each_range_head_gets_its_own_record() {
    let env = Env::new();
    let first = env.commit_on("hex/a", "package.json", "{}\n", &[]);
    let second = env.commit_on("hex/b", "package.json", "{ }\n", &[]);
    assert_blocked(&env.check("main..hex/a"), "the first head");
    assert_blocked(&env.check("main..hex/b"), "the second head");
    let mut heads: Vec<String> = env
        .spine()
        .into_iter()
        .filter_map(|record| record.question.blocks.range.map(|range| range.head))
        .collect();
    heads.sort();
    let mut expected = vec![first, second];
    expected.sort();
    assert_eq!(heads, expected);
}

#[test]
fn one_record_holds_every_uncovered_path_of_a_range() {
    let env = Env::new();
    env.commit_on("hex/x", "Cargo.lock", "# lock\n", &[]);
    env.commit_on("hex/x", "package.json", "{}\n", &[]);
    env.commit_on("hex/x", "notes/a.txt", "plain\n", &[]);
    assert_blocked(&env.check("main..hex/x"), "two one-way paths");
    let spine = env.spine();
    assert_eq!(spine.len(), 1);
    let mut paths = spine[0].question.blocks.paths.clone();
    paths.sort();
    assert_eq!(paths, ["Cargo.lock", "package.json"]);
}

#[test]
fn ordinary_files_pass_without_a_decision() {
    let env = Env::new();
    for path in [
        ".github/workflows/ci.yml",
        "build.rs",
        "Taskfile.yml",
        "CLAUDE.md",
        "uv.lock",
    ] {
        env.commit_on("hex/x", path, "text\n", &[]);
    }
    assert_passes(&env.check("main..hex/x"), "no path rule is built in");
    assert_eq!(env.spine().len(), 0);
}

#[test]
fn the_check_reads_a_rename_and_a_delete_as_both_sides() {
    let env = Env::new();
    env.main_file("Cargo.toml", "[package]\nname = \"x\"\n");
    env.main_file("go.sum", "sum\n");
    env.main_file("notes/x.txt", "a long enough body\nto look like a rename\n");
    env.change_on("hex/renamed", &["mv", "Cargo.toml", "docs-manifest.txt"]);
    env.change_on("hex/deleted", &["rm", "-q", "go.sum"]);
    env.change_on("hex/added", &["mv", "notes/x.txt", "package.json"]);
    for (branch, path) in [
        ("hex/renamed", "Cargo.toml"),
        ("hex/deleted", "go.sum"),
        ("hex/added", "package.json"),
    ] {
        let run = env.check(&format!("main..{branch}"));
        assert_blocked(&run, branch);
        let record = env
            .spine()
            .into_iter()
            .find(|record| {
                record
                    .question
                    .blocks
                    .range
                    .as_ref()
                    .is_some_and(|range| range.head == env.sha(branch))
            })
            .unwrap_or_else(|| panic!("{branch}: a record for the head"));
        assert_eq!(record.question.blocks.paths, [path], "{branch}");
    }
}

// Coverage.

#[test]
fn an_applied_one_way_record_covers_the_commits_that_carry_its_trailer() {
    for trailer in ["Hex-Decided", "Hex-Assumes"] {
        let env = Env::new();
        let id = env.applied_one_way(Class::OneWay, &["package.json"]);
        env.commit_on(
            "hex/x",
            "package.json",
            "{}\n",
            &[format!("{trailer}: {id}")],
        );
        assert_passes(&env.check("main..hex/x"), trailer);
        assert!(env.spine().is_empty(), "{trailer}");
    }
}

#[test]
fn a_trailer_covers_only_the_changes_its_record_names() {
    let env = Env::new();
    let id = env.applied_one_way(Class::OneWay, &["package.json"]);
    env.commit_on(
        "hex/x",
        "package.json",
        "{}\n",
        &[format!("Hex-Decided: {id}")],
    );
    env.commit_on("hex/x", "Cargo.lock", "# lock\n", &[]);
    assert_blocked(&env.check("main..hex/x"), "an uncovered lockfile");
    let spine = env.spine();
    assert_eq!(spine.len(), 1);
    let paths = &spine[0].question.blocks.paths;
    assert!(paths.contains(&"Cargo.lock".to_owned()), "{paths:?}");
    assert!(!paths.contains(&"package.json".to_owned()), "{paths:?}");
}

#[test]
fn a_trailer_of_the_wrong_record_covers_nothing() {
    let cases = [
        (Class::OneWay, "docs/**", "paths that miss the change"),
        (Class::TwoWay, "package.json", "a two_way record"),
    ];
    for (class, glob, what) in cases {
        let env = Env::new();
        let id = env.applied_one_way(class, &[glob]);
        env.commit_on(
            "hex/x",
            "package.json",
            "{}\n",
            &[format!("Hex-Decided: {id}")],
        );
        assert_blocked(&env.check("main..hex/x"), what);
        assert_eq!(env.spine().len(), 1, "{what}");
    }
}

#[test]
fn an_applied_record_of_the_same_range_covers_the_range() {
    let env = Env::new();
    env.commit_on("hex/x", "package.json", "{}\n", &[]);
    assert_blocked(&env.check("main..hex/x"), "before the answer");
    let id = env.spine()[0].question.id.clone();
    env.fix.write_answer(&sample_answer(&id, "a"));
    env.event(&id, EventKind::Applied, json!({"outcome": "chosen"}));
    assert_eq!(env.state_of(&id), State::Applied);
    assert_passes(&env.check("main..hex/x"), "after the merge was decided");
    assert_eq!(env.spine().len(), 1, "no second record");
    env.commit_on("hex/x", "notes/a.txt", "more\n", &[]);
    assert_blocked(&env.check("main..hex/x"), "a longer range");
    assert_eq!(env.spine().len(), 2, "the new head needs its own record");
}

#[test]
fn a_preauthorised_rule_covers_its_changes() {
    let env = Env::with(&[two_rules(), ("preauthorised", json!(["dep.lock"]))]);
    env.commit_on("hex/x", "Cargo.lock", "# lock\n", &[]);
    assert_passes(&env.check("main..hex/x"), "a pre-authorised lockfile");
    assert_eq!(env.spine().len(), 0);
}

#[test]
fn a_preauthorised_rule_covers_nothing_else() {
    let env = Env::with(&[two_rules(), ("preauthorised", json!(["dep.lock"]))]);
    env.commit_on("hex/x", "Cargo.lock", "# lock\n", &[]);
    env.commit_on("hex/x", "package.json", "{}\n", &[]);
    assert_blocked(&env.check("main..hex/x"), "a manifest beside a lockfile");
    let spine = env.spine();
    assert_eq!(spine.len(), 1);
    let paths = &spine[0].question.blocks.paths;
    assert!(paths.contains(&"package.json".to_owned()), "{paths:?}");
    assert!(!paths.contains(&"Cargo.lock".to_owned()), "{paths:?}");
    let other = Env::with(&[two_rules(), ("preauthorised", json!(["dep.manifest"]))]);
    other.commit_on("hex/x", "Cargo.lock", "# lock\n", &[]);
    assert_blocked(&other.check("main..hex/x"), "another rule");
}

// Check results.

#[test]
fn a_range_without_one_way_changes_passes() {
    let env = Env::new();
    env.commit_on("hex/x", "notes/a.txt", "plain\n", &[]);
    assert_passes(&env.check("main..hex/x"), "a plain change");
    assert_passes(&env.check("main..main"), "an empty range");
    assert_eq!(env.spine().len(), 0);
}

#[test]
fn a_range_the_spine_cannot_diff_is_blocked() {
    let env = Env::new();
    let run = env.check("no-such-ref..hex/none");
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_ne!(run.stdout, "");
}

// The goal keeps a queue but its directory is missing.

#[test]
fn a_missing_queue_directory_refuses_check_and_add() {
    let env = Env::bare(&[]);
    env.commit_on("hex/x", "package.json", "{}\n", &[]);
    let check = env.check("main..hex/x");
    assert_refused(&check, "check");
    assert!(
        body(&check)["error"]
            .as_str()
            .is_some_and(|e| e.contains("hex/queue")),
        "{}",
        check.stdout
    );
    let add = env.add(&input("meta", &["src/view.rs"]));
    assert_refused(&add, "add");
    assert!(
        body(&add)["error"]
            .as_str()
            .is_some_and(|e| e.contains("hex/queue")),
        "{}",
        add.stdout
    );
    let queue = must(store::read_queue(&env.fix.common_dir()), "the queue reads");
    assert!(queue.is_none(), "a refusal creates nothing");
}

// `queue add`.

#[test]
fn a_two_way_decision_proceeds_on_its_recommendation() {
    let env = Env::new();
    let run = env.add(&input("meta", &["src/view.rs"]));
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["ok"], json!(true));
    assert_eq!(body(&run)["command"], json!("queue add"));
    let id = body(&run)["id"].as_str().unwrap_or_default().to_owned();
    assert!(ulid::valid_record_id(&id), "{id}");
    assert_eq!(body(&run)["class"], json!("two_way"));
    assert_eq!(body(&run)["class_reasons"], json!([]));
    assert_eq!(body(&run)["state"], json!("assumed"));
    let stored = env.stored(&id);
    let question = &stored.question;
    assert_eq!(body(&run)["expires_at"], json!(question.expires_at));
    assert_eq!(question.class, Class::TwoWay);
    assert_eq!(question.goal, GOAL);
    assert_eq!(question.blocks.paths, ["src/view.rs"]);
    assert_eq!(
        question.doors_sha,
        Some(doors_sha(&default_doors(&doors()))),
        "the rule set used"
    );
    let created: jiff::Timestamp = must(question.created.parse(), "created parses");
    let expires: jiff::Timestamp = must(question.expires_at.parse(), "expires_at parses");
    assert_eq!(expires.as_second() - created.as_second(), 7 * 24 * 3600);
    assert_eq!(stored.events.len(), 1);
    assert_eq!(stored.events[0].kind, EventKind::Proceeded);
    assert_eq!(stored.events[0].data["option"], json!("a"));
    assert_eq!(stored.events[0].data["base_sha"], json!(env.head()));
}

#[test]
fn a_one_way_scope_is_classified_and_parked() {
    let cases: [(&[&str], &[&str], &str); 2] = [
        (&["Cargo.toml"], &[], "project"),
        (&[], &["git push origin main"], "act.push"),
    ];
    for (paths, acts, reason) in cases {
        let env = Env::new();
        let file = with(input("meta", paths), "acts", json!(acts));
        let run = env.add(&file);
        assert_eq!(run.code, Some(0), "{reason}: {}", run.stdout);
        assert_eq!(body(&run)["class"], json!("one_way"), "{reason}");
        assert_eq!(body(&run)["class_reasons"], json!([reason]), "{reason}");
        assert_eq!(body(&run)["state"], json!("parked"), "{reason}");
        let id = body(&run)["id"].as_str().unwrap_or_default().to_owned();
        let stored = env.stored(&id);
        assert_eq!(stored.question.class, Class::OneWay, "{reason}");
        assert_eq!(stored.question.class_reasons, [reason], "{reason}");
        assert_eq!(stored.events.len(), 1, "{reason}");
        assert_eq!(stored.events[0].kind, EventKind::Parked, "{reason}");
        assert_eq!(stored.events[0].data["base_sha"], json!(env.head()));
        assert_eq!(env.state_of(&id), State::Parked, "{reason}");
    }
}

#[test]
fn a_decision_with_no_paths_and_no_acts_is_a_plain_question() {
    let env = Env::new();
    let run = env.add(&input("meta", &[]));
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["class"], json!("two_way"), "{}", run.stdout);
    assert_eq!(body(&run)["class_reasons"], json!([]));
    assert_eq!(body(&run)["state"], json!("assumed"));
}

#[test]
fn a_scope_with_no_rule_stays_two_way_whatever_it_runs() {
    let env = Env::new();
    let file = with(
        input("meta", &["src/view.rs"]),
        "acts",
        json!(["cargo test"]),
    );
    let run = env.add(&file);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["class"], json!("two_way"));
}

#[test]
fn the_goal_deadline_shortens_the_expiry() {
    let env = Env::with(&[("deadline", json!("2000-01-01T00:00:00Z"))]);
    let run = env.add(&input("meta", &["src/view.rs"]));
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let expires: jiff::Timestamp = must(
        body(&run)["expires_at"]
            .as_str()
            .unwrap_or_default()
            .parse(),
        "expires_at parses",
    );
    assert_eq!(expires.as_second(), 946_684_800);
}

#[test]
fn a_goal_template_deadline_date_shortens_the_expiry_to_the_end_of_that_day() {
    let env = Env::with(&[("deadline", json!("2000-01-01"))]);
    let run = env.add(&input("meta", &["src/view.rs"]));
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let expires: jiff::Timestamp = must(
        body(&run)["expires_at"]
            .as_str()
            .unwrap_or_default()
            .parse(),
        "expires_at parses",
    );
    assert_eq!(expires.as_second(), 946_771_200);
}

#[test]
fn two_to_six_options_are_accepted() {
    for count in [2, 6] {
        let env = Env::new();
        let options: Vec<Value> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .take(count)
            .map(|key| json!({"key": key, "label": "L", "consequence": "C"}))
            .collect();
        let run = env.add(&with(
            input("meta", &["src/view.rs"]),
            "options",
            json!(options),
        ));
        assert_eq!(run.code, Some(0), "{count}: {}", run.stdout);
    }
}

#[test]
fn an_invalid_decision_is_refused_and_writes_nothing() {
    let env = Env::new();
    let base = input("meta", &["src/view.rs"]);
    let option = |key: &str| json!({"key": key, "label": "L", "consequence": "C"});
    let many =
        |count: usize| -> Vec<String> { (0..count).map(|i| format!("p{i}/x.txt")).collect() };
    let cases: Vec<(&str, Value)> = vec![
        (
            "recommended is no option",
            with(base.clone(), "recommended", json!("z")),
        ),
        (
            "one option",
            with(base.clone(), "options", json!([option("a")])),
        ),
        (
            "seven options",
            with(
                base.clone(),
                "options",
                json!(["a", "b", "c", "d", "e", "f", "g"].map(option)),
            ),
        ),
        (
            "an option key outside a to f",
            with(base.clone(), "options", json!([option("a"), option("g")])),
        ),
        (
            "a long question",
            with(base.clone(), "question", json!("q".repeat(2_001))),
        ),
        (
            "a long rationale",
            with(base.clone(), "rationale", json!("r".repeat(2_001))),
        ),
        (
            "a long label",
            with(
                base.clone(),
                "options",
                json!([{"key": "a", "label": "l".repeat(201), "consequence": "C"}, option("b")]),
            ),
        ),
        (
            "a short symbol",
            with_block(base.clone(), "symbols", json!(["ab"])),
        ),
        (
            "65 paths",
            with_block(base.clone(), "paths", json!(many(65))),
        ),
        (
            "17 tracks",
            with_block(
                base.clone(),
                "tracks",
                json!((0..17).map(|i| format!("t{i}")).collect::<Vec<String>>()),
            ),
        ),
        (
            "nine acts",
            with(base.clone(), "acts", json!(vec!["cargo test"; 9])),
        ),
        (
            "a malformed supersedes",
            with(base.clone(), "supersedes", json!("old")),
        ),
        (
            "an unknown raiser",
            with(base.clone(), "raised_by", json!("nobody")),
        ),
        (
            "a record over 16 KiB",
            with_block(
                base.clone(),
                "paths",
                json!(
                    (0..64)
                        .map(|i| format!("{i}{}", "x".repeat(300)))
                        .collect::<Vec<String>>()
                ),
            ),
        ),
    ];
    let before = env.records().len();
    for (what, file) in cases {
        let run = env.add(&file);
        assert_refused(&run, what);
        assert_eq!(env.records().len(), before, "{what} writes nothing");
    }
    let broken = env.add_text("{ not json");
    assert_refused(&broken, "malformed JSON");
    let missing = env.fix.run_json(&[
        "queue",
        "add",
        "--file",
        &env.scratch.path().join("absent.json").to_string_lossy(),
    ]);
    assert_refused(&missing, "a missing file");
    assert_eq!(env.records().len(), before);
}

// Caps.

#[test]
fn a_raiser_holds_at_most_32_open_decisions() {
    let env = Env::new();
    for _ in 0..31 {
        let id = env.raise("track:t1", Class::TwoWay, Blocks::default());
        env.proceed(&id, &env.head());
    }
    let last = env.add(&input("track:t1", &["src/view.rs"]));
    assert_eq!(last.code, Some(0), "the 32nd: {}", last.stdout);
    let before = env.records().len();
    let over = env.add(&input("track:t1", &["src/view.rs"]));
    assert_refused(&over, "the 33rd");
    assert_eq!(env.records().len(), before);
    let other = env.add(&input("track:t2", &["src/view.rs"]));
    assert_eq!(other.code, Some(0), "another raiser: {}", other.stdout);
}

#[test]
fn the_queue_holds_at_most_256_non_terminal_decisions() {
    let env = Env::new();
    for index in 0..254 {
        let id = env.raise(
            &format!("track:r{}", index % 16),
            Class::TwoWay,
            Blocks::default(),
        );
        env.proceed(&id, &env.head());
    }
    let last = env.add(&input("track:new", &["src/view.rs"]));
    assert_eq!(last.code, Some(0), "the 256th: {}", last.stdout);
    let before = env.records().len();
    let over = env.add(&input("track:new", &["src/view.rs"]));
    assert_refused(&over, "the 257th");
    assert_eq!(env.records().len(), before);
}

// Supersedes.

fn superseding(old: &str) -> Value {
    with(input("meta", &["src/view.rs"]), "supersedes", json!(old))
}

#[test]
fn a_decision_supersedes_an_assumed_record_and_inherits_its_blocks() {
    let env = Env::new();
    let old = env.record_in(State::Assumed, blocks_paths(&["lib/old.rs"]));
    let run = env.add(&superseding(&old));
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let id = body(&run)["id"].as_str().unwrap_or_default().to_owned();
    assert_eq!(env.stored(&id).question.supersedes, Some(old.clone()));
    assert_eq!(env.state_of(&old), State::Superseded);
    let views = must(
        fold::fold_all(&env.records(), &fold::now()),
        "the queue folds",
    );
    let inherited = views
        .into_iter()
        .find(|view| view.question.id == id)
        .map_or_default(|view| view.question.blocks.paths);
    assert!(
        inherited.contains(&"lib/old.rs".to_owned()),
        "{inherited:?}"
    );
}

#[test]
fn an_unknown_record_cannot_be_superseded() {
    let env = Env::new();
    let before = env.records().len();
    let run = env.add(&superseding(&ulid::record_id()));
    assert_refused(&run, "an unknown id");
    assert_eq!(env.records().len(), before);
}

#[test]
fn answered_frozen_and_applied_records_cannot_be_superseded() {
    for state in [State::Answered, State::Frozen, State::Applied] {
        let env = Env::new();
        let old = env.record_in(state, Blocks::default());
        let before = env.records().len();
        let run = env.add(&superseding(&old));
        assert_refused(&run, &format!("{state:?}"));
        assert_eq!(env.records().len(), before, "{state:?}");
        assert_eq!(env.state_of(&old), state, "{state:?}");
    }
}

#[test]
fn a_record_with_ledger_commits_cannot_be_superseded() {
    let env = Env::new();
    let old = env.record_in(State::Assumed, Blocks::default());
    env.commit_on(
        "hex/x",
        "notes/a.txt",
        "work\n",
        &[format!("Hex-Assumes: {old}")],
    );
    let before = env.records().len();
    let run = env.add(&superseding(&old));
    assert_refused(&run, "a non-empty ledger");
    assert_eq!(env.records().len(), before);
    assert_eq!(env.state_of(&old), State::Assumed);
}
