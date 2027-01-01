//! Fixtures for the goal-loop verbs (`queue`, `track`, `statusline`).
//!
//! [`LoopFix`] builds a git repository with a bare `origin`, a hex project
//! marker, a goal file and a plan with a pipeline table, on top of the test
//! kit's fixture builder. It writes raw run files (goal session, queue
//! records, track reports) through `hex::rundir` and `hex::queue::types`
//! without starting the binary, and runs the built `hex` binary with the
//! fixture's pinned environment.
//!
//! The record builders take whole records, so a test file shapes its own
//! input instead of extending this module. A test file that uses only part of
//! the helpers declares that with `#[expect(dead_code, ...)]` on its
//! `mod common;`, as the console tests do.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex::queue::types::{
    Answer, Blocks, Class, Credential, Event, EventKind, Kind, MAX_RECORD_BYTES, Origin, Question,
    QuestionOption, SCHEMA_VERSION, Surface,
};
use hex::rundir::{self, RunDir};
use hex::ulid;
use hex_testkit::scenarios::verbs::common::{PipelineRow, goal_text, plan_file, plan_text};
use hex_testkit::{Fixture, FixtureSpec, RepoKind, Step};
use serde_json::{Map, Value, json};

/// The goal file of the fixture, relative to the repository.
pub(crate) const GOAL: &str = ".agents/goals/g.md";

/// The goal slug a track report is filed under.
pub(crate) const GOAL_SLUG: &str = "g";

/// The plan of the fixture, relative to the repository.
pub(crate) const PLAN: &str = ".agents/plans/p.md";

/// A timestamp every sample record carries.
pub(crate) const STAMP: &str = "2026-12-01T00:00:00Z";

/// What a `hex` run printed.
#[derive(Debug)]
pub(crate) struct Run {
    /// The exit code; `None` when a signal ended the process.
    pub(crate) code: Option<i32>,
    /// Standard output.
    pub(crate) stdout: String,
    /// Standard error.
    pub(crate) stderr: String,
    /// Standard output parsed as JSON, when it is JSON.
    pub(crate) json: Option<Value>,
}

/// A fixture repository for the goal-loop verbs.
#[derive(Debug)]
pub(crate) struct LoopFix {
    fixture: Fixture,
}

impl LoopFix {
    /// A repository whose plan has P1 merged, P2 and P3 pending after P1, and
    /// P4 after both.
    pub(crate) fn new() -> Self {
        Self::with_rows(&[
            PipelineRow::new("P1", "a/").with_status("merged"),
            PipelineRow::new("P2", "b/").after(2, "P1"),
            PipelineRow::new("P3", "c/").after(2, "P1"),
            PipelineRow::new("P4", "d/").after(3, "P2, P3"),
        ])
    }

    /// A repository whose plan holds `rows` as its pipeline table. The branch
    /// `main` is pushed to the bare `origin` next to the repository.
    pub(crate) fn with_rows(rows: &[PipelineRow]) -> Self {
        let (plan_path, plan_body) = plan_file("p", &plan_text("executing", rows, &[]));
        let goal = goal_text(PLAN, &[(false, "first"), (false, "second")]);
        let files = [
            (
                ".agents/memory/hex.md".to_owned(),
                "# hex\n\n## Pointers\n\n\n## Memory\n\n\n".to_owned(),
            ),
            (GOAL.to_owned(), goal),
            (plan_path, plan_body),
        ];
        let spec = FixtureSpec {
            kind: RepoKind::Git,
            root_subdir: None,
            steps: vec![
                Step::Commit {
                    message: "chore: fixture".to_owned(),
                    files: files.to_vec(),
                },
                Step::Origin {
                    branches: vec!["main".to_owned()],
                },
            ],
        };
        let fixture =
            Fixture::build(&spec).unwrap_or_else(|error| panic!("the fixture builds: {error}"));
        Self { fixture }
    }

    /// The repository root.
    pub(crate) fn root(&self) -> &Path {
        self.fixture.root()
    }

    /// The isolated `HOME` every run of this fixture sees.
    pub(crate) fn home(&self) -> &Path {
        self.fixture.home()
    }

    /// The git common directory, which holds the run files.
    pub(crate) fn common_dir(&self) -> PathBuf {
        rundir::common_dir(self.root())
            .unwrap_or_else(|error| panic!("the common directory resolves: {error}"))
    }

    /// Sets the Preferences key `one-way-doors`, the only way a path is `one_way`.
    pub(crate) fn one_way_doors(&self, globs: &[&str]) {
        let list = globs.join("'\n  - '");
        let text = format!(
            "# hex\n\n## Preferences\n\n```yaml\none-way-doors:\n  - '{list}'\n```\n\n## Pointers\n\n\n## Memory\n\n\n"
        );
        fs::write(self.root().join(".agents/memory/hex.md"), text)
            .unwrap_or_else(|error| panic!("hex.md is written: {error}"));
    }

    /// Runs `git <args>` in the repository with the fixture environment.
    pub(crate) fn git(&self, args: &[&str]) -> String {
        self.fixture
            .git(args)
            .unwrap_or_else(|error| panic!("git {args:?}: {error}"))
    }

    /// Writes the goal session of [`GOAL`]: a running session with the keys of
    /// the goal family, then `keys` on top (a key in `keys` replaces the
    /// default). `queue: 1` is `("queue", json!(1))`.
    pub(crate) fn session(&self, keys: &[(&str, Value)]) {
        let base = self.git(&["rev-parse", "HEAD"]);
        let mut session = Map::new();
        for (key, value) in [
            ("v", json!(1)),
            ("session_id", json!("s-1")),
            ("goal_file", json!(GOAL)),
            ("state", json!("running")),
            ("protected", json!([])),
            ("base", json!(base)),
            ("dod_sha", json!("0".repeat(64))),
        ] {
            session.insert(key.to_owned(), value);
        }
        for (key, value) in keys {
            session.insert((*key).to_owned(), value.clone());
        }
        let bytes = serde_json::to_vec_pretty(&Value::Object(session))
            .unwrap_or_else(|error| panic!("the session serialises: {error}"));
        self.run_dir()
            .replace(&[], "goal-session.json", &bytes)
            .unwrap_or_else(|error| panic!("the session is written: {error}"));
    }

    /// Writes `question.json` of `question` under `hex/queue/<id>/`, mode 0600,
    /// without starting the binary.
    pub(crate) fn write_question(&self, question: &Question) {
        let bytes = question
            .encode()
            .unwrap_or_else(|error| panic!("the question is valid: {error}"));
        self.publish(&["queue", &question.id], "question.json", &bytes);
    }

    /// Writes `answer.json` of `answer` under `hex/queue/<decision>/`.
    pub(crate) fn write_answer(&self, answer: &Answer) {
        let bytes = answer
            .encode()
            .unwrap_or_else(|error| panic!("the answer is valid: {error}"));
        self.publish(&["queue", &answer.decision], "answer.json", &bytes);
    }

    /// Appends `event` to `hex/queue/<decision>/events/` under a fresh ULID
    /// name and returns that name without its extension.
    pub(crate) fn append_event(&self, event: &Event) -> String {
        let bytes = event
            .encode()
            .unwrap_or_else(|error| panic!("the event is valid: {error}"));
        let name = ulid::next();
        self.publish(
            &["queue", &event.decision, "events"],
            &format!("{name}.json"),
            &bytes,
        );
        name
    }

    /// Writes the track report `hex/tracks/<goal>/<track>.md`, mode 0600.
    pub(crate) fn write_report(&self, goal: &str, track: &str, text: &str) {
        self.run_dir()
            .replace(&["tracks", goal], &format!("{track}.md"), text.as_bytes())
            .unwrap_or_else(|error| panic!("the report is written: {error}"));
    }

    /// Creates branch `name` at `main` with one commit of `files` (path,
    /// content), returns to `main` and returns the commit.
    pub(crate) fn branch(&self, name: &str, files: &[(&str, &str)]) -> String {
        self.git(&["checkout", "-q", "-b", name, "main"]);
        for (path, text) in files {
            let target = self.root().join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .unwrap_or_else(|error| panic!("{}: {error}", parent.display()));
            }
            fs::write(&target, text)
                .unwrap_or_else(|error| panic!("{}: {error}", target.display()));
        }
        self.git(&["add", "-A"]);
        self.git(&[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            &format!("work on {name}"),
        ]);
        let sha = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "main"]);
        sha
    }

    /// Pushes `branch` to `origin`.
    pub(crate) fn push(&self, branch: &str) {
        self.git(&["push", "-q", "origin", branch]);
    }

    /// Runs `hex <args>` in the repository.
    pub(crate) fn run(&self, args: &[&str]) -> Run {
        self.run_in(self.root(), args)
    }

    /// Runs `hex <args>` in `dir`.
    pub(crate) fn run_in(&self, dir: &Path, args: &[&str]) -> Run {
        let output = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(self.fixture.env())
            .output()
            .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        Run {
            code: output.status.code(),
            json: serde_json::from_str(&stdout).ok(),
            stdout,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    /// Runs `hex <args> --json` in the repository.
    pub(crate) fn run_json(&self, args: &[&str]) -> Run {
        let with_flag: Vec<&str> = args.iter().copied().chain(["--json"]).collect();
        self.run(&with_flag)
    }

    fn run_dir(&self) -> RunDir {
        RunDir::open(&self.common_dir(), true)
            .unwrap_or_else(|error| panic!("the run directory opens: {error}"))
    }

    fn publish(&self, dir: &[&str], name: &str, bytes: &[u8]) {
        assert!(bytes.len() <= MAX_RECORD_BYTES, "{name} fits one record");
        self.run_dir()
            .publish(dir, name, bytes)
            .unwrap_or_else(|error| panic!("{name} is published: {error}"));
    }
}

/// A valid two-option decision of [`GOAL`]: `a` recommended, `two_way`, no
/// blocks, raised by the meta on `main`.
pub(crate) fn sample_question(id: &str) -> Question {
    let option = |key: &str, label: &str| QuestionOption {
        key: key.to_owned(),
        label: label.to_owned(),
        consequence: format!("{label} wins"),
        value: None,
    };
    Question {
        schema_version: SCHEMA_VERSION,
        id: id.to_owned(),
        kind: Kind::Decision,
        artifact: None,
        goal: GOAL.to_owned(),
        raised_by: "meta".to_owned(),
        branch: "main".to_owned(),
        worktree: ".".to_owned(),
        created: STAMP.to_owned(),
        expires_at: "2026-12-08T00:00:00Z".to_owned(),
        question: "Which way?".to_owned(),
        options: vec![option("a", "Left"), option("b", "Right")],
        recommended: "a".to_owned(),
        rationale: "Left is cheaper.".to_owned(),
        blocks: Blocks::default(),
        acts: Vec::new(),
        supersedes: None,
        caused_by: None,
        class: Class::TwoWay,
        class_reasons: Vec::new(),
        doors_sha: None,
        source: None,
        source_rev: None,
    }
}

/// An event of `kind` on record `decision` by the meta, carrying `data`.
pub(crate) fn sample_event(decision: &str, kind: EventKind, data: Value) -> Event {
    Event {
        schema_version: SCHEMA_VERSION,
        decision: decision.to_owned(),
        kind,
        at: STAMP.to_owned(),
        by: "meta".to_owned(),
        data,
    }
}

/// A typed CLI answer choosing `option` on record `decision`, witnessed as
/// the verb records a `one_way` one.
pub(crate) fn sample_answer(decision: &str, option: &str) -> Answer {
    Answer {
        schema_version: SCHEMA_VERSION,
        decision: decision.to_owned(),
        option: option.to_owned(),
        note: None,
        credential: Credential::Typed,
        quote: Some(format!("take {option}")),
        corroborated: None,
        witnessed: Some(true),
        signature: None,
        origin: Origin {
            surface: Surface::Cli,
            server_id: None,
            epoch: None,
        },
        answered_at: STAMP.to_owned(),
    }
}
