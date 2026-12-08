//! Contract tests for `hex queue add --source`: the keys and values a choice
//! in a record gives the question, the revision the source is pinned to, and
//! every way the source or the decision file is refused.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;

use common::loopfix::{LoopFix, Run, sample_event, sample_question};
use hex::queue::types::EventKind;
use hex::ulid;
use serde_json::{Value, json};
use tempfile::TempDir;

const ADR: &str = ".agents/adrs/adr_9000_pick.md";
const CHOICE: &str = "layout";

/// A repository whose goal keeps a queue, with the decision file in a scratch
/// directory outside it.
struct Env {
    fix: LoopFix,
    scratch: TempDir,
}

impl Env {
    fn new() -> Self {
        let fix = LoopFix::new();
        fix.session(&[("queue", json!(1))]);
        let other = sample_question(&ulid::record_id());
        fix.write_question(&other);
        let base = fix.git(&["rev-parse", "HEAD"]);
        fix.append_event(&sample_event(
            &other.id,
            EventKind::Proceeded,
            json!({"option": "a", "base_sha": base}),
        ));
        let scratch = tempfile::tempdir().unwrap_or_else(|error| panic!("scratch: {error}"));
        Self { fix, scratch }
    }

    /// Writes `text` to `path` in the repository.
    fn write(&self, path: &str, text: &str) {
        let target = self.fix.root().join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{path}: {error}"));
        }
        fs::write(&target, text).unwrap_or_else(|error| panic!("{path}: {error}"));
    }

    fn commit(&self, path: &str) {
        self.fix.git(&["add", "--", path]);
        self.fix
            .git(&["commit", "-q", "-m", &format!("docs: {path}")]);
    }

    /// Commits a record at [`ADR`] whose choice [`CHOICE`] holds `values`.
    fn record(&self, values: &[&str]) {
        self.write(ADR, &record_text(values));
        self.commit(ADR);
    }

    /// Runs `queue add --file <input> --source <source>`.
    fn add(&self, input: &Value, source: &str) -> Run {
        let file = self.scratch.path().join("q.json");
        fs::write(&file, input.to_string()).unwrap_or_else(|error| panic!("input: {error}"));
        let path = file.to_string_lossy().into_owned();
        self.fix
            .run_json(&["queue", "add", "--file", &path, "--source", source])
    }

    fn show(&self, id: &str) -> Value {
        let run = self.fix.run_json(&["queue", "show", id]);
        assert_eq!(run.code, Some(0), "{}", run.stdout);
        body(&run)["record"].clone()
    }
}

/// A record with one choice whose options carry `values`, in order.
fn record_text(values: &[&str]) -> String {
    let options: Vec<String> = values
        .iter()
        .map(|value| format!("```hex-option {{value={value} label=\"Option {value}\"}}\n```\n"))
        .collect();
    format!(
        "# A decision\n\n:::choice{{#{CHOICE}}}\n{}:::\n",
        options.concat()
    )
}

/// A decision file with `keys` as its options, `value` set where given.
fn input(keys: &[&str], values: &[Option<&str>]) -> Value {
    let options: Vec<Value> = keys
        .iter()
        .zip(values.iter().chain(std::iter::repeat(&None)))
        .map(|(key, value)| {
            let mut option = json!({
                "key": key,
                "label": format!("Option {key}"),
                "consequence": format!("{key} wins"),
            });
            if let (Some(value), Some(map)) = (value, option.as_object_mut()) {
                map.insert("value".to_owned(), json!(value));
            }
            option
        })
        .collect();
    json!({
        "raised_by": "meta",
        "question": "Which layout?",
        "options": options,
        "recommended": "a",
        "rationale": "The first is cheapest.",
        "blocks": {"paths": ["src/view.rs"]},
        "acts": [],
    })
}

fn source() -> String {
    format!("{ADR}#x-{CHOICE}")
}

static NULL: Value = Value::Null;

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

fn assert_refused(run: &Run, what: &str) {
    let body = body(run);
    assert_eq!(run.code, Some(1), "{what}: {}", run.stdout);
    assert_eq!(body["ok"], json!(false), "{what}: {}", run.stdout);
    assert_eq!(body["command"], json!("queue add"), "{what}");
    assert!(
        body["error"].as_str().is_some_and(|e| !e.is_empty())
            && body["fix"].as_str().is_some_and(|f| !f.is_empty()),
        "{what}: {}",
        run.stdout
    );
}

fn added_id(run: &Run) -> String {
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    body(run)["id"].as_str().unwrap_or_default().to_owned()
}

#[test]
fn a_three_option_choice_fills_the_keys_values_and_revision() {
    let env = Env::new();
    env.record(&["alpha", "beta", "gamma"]);
    let run = env.add(&input(&["a", "b", "c"], &[]), &source());
    let id = added_id(&run);
    let rev = env.fix.git(&["log", "-1", "--format=%H", "--", ADR]);
    assert_eq!(rev.len(), 40, "{rev}");
    // `queue show` is the read side: source, revision and each value.
    let record = env.show(&id);
    assert_eq!(record["source"], json!(source()));
    assert_eq!(record["source_rev"], json!(rev));
    let pairs: Vec<(&str, &str)> = record["options"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|o| {
            (
                o["key"].as_str().unwrap_or_default(),
                o["value"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(pairs, [("a", "alpha"), ("b", "beta"), ("c", "gamma")]);
}

#[test]
fn the_text_form_of_show_prints_the_source_its_revision_and_each_value() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    let id = added_id(&env.add(&input(&["a", "b"], &[]), &source()));
    let rev = env.fix.git(&["log", "-1", "--format=%H", "--", ADR]);
    let run = env.fix.run(&["queue", "show", &id]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let lines: Vec<&str> = run.stdout.lines().collect();
    assert!(
        lines.contains(&format!("source: {} at {rev}", source()).as_str()),
        "{}",
        run.stdout
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("  b") && l.ends_with(" = beta")),
        "{}",
        run.stdout
    );
}

#[test]
fn a_given_value_that_agrees_is_kept() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    let file = input(&["a", "b"], &[Some("alpha"), Some("beta")]);
    let id = added_id(&env.add(&file, &source()));
    assert_eq!(env.show(&id)["options"][1]["value"], json!("beta"));
}

#[test]
fn the_revision_is_the_last_commit_that_changed_the_source() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    let rev = env.fix.git(&["log", "-1", "--format=%H", "--", ADR]);
    env.write("README.md", "unrelated\n");
    env.commit("README.md");
    let id = added_id(&env.add(&input(&["a", "b"], &[]), &source()));
    assert_eq!(env.show(&id)["source_rev"], json!(rev));
}

#[test]
fn uncommitted_edits_or_an_untracked_file_give_a_null_revision() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    env.write(
        ADR,
        &format!("{}\nMore.\n", record_text(&["alpha", "beta"])),
    );
    let edited = env.show(&added_id(&env.add(&input(&["a", "b"], &[]), &source())));
    assert_eq!(edited["source"], json!(source()));
    assert_eq!(edited["source_rev"], Value::Null);

    let fresh = ".agents/adrs/adr_9001_new.md";
    env.write(fresh, &record_text(&["alpha", "beta"]));
    let run = env.add(&input(&["a", "b"], &[]), &format!("{fresh}#x-{CHOICE}"));
    assert_eq!(env.show(&added_id(&run))["source_rev"], Value::Null);
}

#[test]
fn a_path_that_is_not_a_regular_file_under_a_home_is_refused() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    env.write("docs/outside.md", &record_text(&["alpha", "beta"]));
    env.commit("docs/outside.md");
    let absolute = env.fix.root().join(ADR).to_string_lossy().into_owned();
    let cases = [
        ("outside the homes", "docs/outside.md".to_owned()),
        (
            "a parent component",
            ".agents/adrs/../adrs/adr_9000_pick.md".to_owned(),
        ),
        ("an absolute path", absolute),
        ("a missing file", ".agents/adrs/none.md".to_owned()),
        ("a directory", ".agents/adrs".to_owned()),
    ];
    for (what, path) in cases {
        let run = env.add(&input(&["a", "b"], &[]), &format!("{path}#x-{CHOICE}"));
        assert_refused(&run, what);
    }
}

#[cfg(unix)]
#[test]
fn a_symlinked_source_is_refused() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    let link = ".agents/adrs/adr_9002_link.md";
    let target = env.fix.root().join(ADR);
    std::os::unix::fs::symlink(&target, env.fix.root().join(link))
        .unwrap_or_else(|error| panic!("symlink: {error}"));
    let run = env.add(&input(&["a", "b"], &[]), &format!("{link}#x-{CHOICE}"));
    assert_refused(&run, "symlink");
}

/// A FIFO at the source path is refused, not waited on for a writer.
#[cfg(unix)]
#[test]
fn a_fifo_source_is_refused_without_blocking() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    let fifo = ".agents/adrs/adr_9003_fifo.md";
    let made = std::process::Command::new("mkfifo")
        .arg(env.fix.root().join(fifo))
        .status()
        .unwrap_or_else(|error| panic!("mkfifo: {error}"));
    assert!(made.success(), "mkfifo exits 0");
    let run = env.add(&input(&["a", "b"], &[]), &format!("{fifo}#x-{CHOICE}"));
    assert_refused(&run, "fifo");
}

#[test]
fn a_fragment_without_a_choice_is_refused() {
    let env = Env::new();
    env.record(&["alpha", "beta"]);
    for fragment in ["x-nope", "layout", "x-"] {
        let run = env.add(&input(&["a", "b"], &[]), &format!("{ADR}#{fragment}"));
        assert_refused(&run, fragment);
    }
    let no_fragment = env.add(&input(&["a", "b"], &[]), ADR);
    assert_refused(&no_fragment, "no fragment");
}

#[test]
fn a_choice_with_seven_options_is_refused() {
    let env = Env::new();
    env.record(&["a1", "b1", "c1", "d1", "e1", "f1", "g1"]);
    let keys = ["a", "b", "c", "d", "e", "f"];
    assert_refused(&env.add(&input(&keys, &[]), &source()), "seven options");
}

#[test]
fn six_options_fit() {
    let env = Env::new();
    env.record(&["a1", "b1", "c1", "d1", "e1", "f1"]);
    let keys = ["a", "b", "c", "d", "e", "f"];
    let id = added_id(&env.add(&input(&keys, &[]), &source()));
    assert_eq!(env.show(&id)["options"][5]["value"], json!("f1"));
}

#[test]
fn options_that_disagree_with_the_choice_are_refused() {
    let env = Env::new();
    env.record(&["alpha", "beta", "gamma"]);
    let cases = [
        ("fewer options", input(&["a", "b"], &[])),
        ("more options", input(&["a", "b", "c", "d"], &[])),
        (
            "another value",
            input(&["a", "b", "c"], &[None, Some("zeta"), None]),
        ),
        ("keys out of order", input(&["a", "c", "b"], &[])),
    ];
    for (what, file) in cases {
        assert_refused(&env.add(&file, &source()), what);
    }
}

#[test]
fn an_option_without_a_value_in_the_choice_is_refused() {
    let env = Env::new();
    env.write(
        ADR,
        &format!(
            ":::choice{{#{CHOICE}}}\n```hex-option {{label=\"No value\"}}\n```\n\
```hex-option {{value=b}}\n```\n:::\n"
        ),
    );
    env.commit(ADR);
    assert_refused(&env.add(&input(&["a", "b"], &[]), &source()), "no value");
}

#[test]
fn a_decision_without_a_source_keeps_its_fields_absent() {
    let env = Env::new();
    let file = env.scratch.path().join("q.json");
    let text = input(&["a", "b"], &[]).to_string();
    fs::write(&file, text).unwrap_or_else(|error| panic!("input: {error}"));
    let path = file.to_string_lossy().into_owned();
    let run = env.fix.run_json(&["queue", "add", "--file", &path]);
    let record = env.show(&added_id(&run));
    assert_eq!(record.get("source"), None);
    assert_eq!(record.get("source_rev"), None);
    assert_eq!(record["options"][0].get("value"), None);
}
