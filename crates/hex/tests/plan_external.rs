//! `Depends on` names a pipeline of another plan, `<plan-slug>/<pipeline id>`, and only git
//! evidence in this plan's feature branch meets it.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::format_collect,
    reason = "test helpers read JSON and fixtures they just wrote"
)]

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::loopfix::{LoopFix, Run};
use hex::console::Config;
use hex::console::hub::Hub;
use hex::console::model::{ActiveAgents, WorkState};
use hex::console::records::Records;
use serde_json::{Value, json};

const ALPHA: &str = ".agents/plans/plan_alpha.md";
// The slug holds `and`, which splits a Depends on cell everywhere else.
const BETA: &str = ".agents/plans/plan_up_and_down.md";
const TOKEN: &str = "plan_up-and-down/P2";

static NULL: Value = Value::Null;

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

/// A plan of rows `(id, dir, depends on, status)`, each with one step.
fn plan(rows: &[(&str, &str, &str, &str)]) -> String {
    let table: String = rows
        .iter()
        .map(|(id, dir, deps, status)| format!("| {id} | scope | `{dir}/` | {deps} | {status} |\n"))
        .collect();
    let steps: String = rows
        .iter()
        .map(|(id, dir, ..)| format!("- [ ] **Step {id}.1:** work\n  - Files: `{dir}/x`\n"))
        .collect();
    format!(
        "# Plan\n\n## Status\n\n- State: executing\n\n## Pipelines\n\n\
| Pipeline | Scope | Expected Files | Depends on | Status |\n|---|---|---|---|---|\n{table}\n\
**Critical path:** P1\n\n### Pipeline steps\n\n{steps}"
    )
}

/// `P2` waits on `P1`, which waits on the other plan; `P3` waits on nothing. `P2` stands first, so
/// its wait has to reach it against the table order.
fn alpha(free: &str) -> String {
    plan(&[
        ("P2", "c", "P1", "pending"),
        ("P1", "a", TOKEN, "pending"),
        ("P3", "d", "—", free),
    ])
}

fn beta(status: &str) -> String {
    plan(&[("P2", "b", "—", status)])
}

struct Env(LoopFix);

impl Env {
    /// A repository on the feature branch `feat` with both plans.
    fn new() -> Self {
        let env = Self(LoopFix::new());
        env.0.git(&["checkout", "-q", "-b", "feat"]);
        env.write(ALPHA, &alpha("pending"));
        env.write(BETA, &beta("pending"));
        env.0.git(&["add", "-A"]);
        env.0.git(&["commit", "-q", "-m", "chore: plans"]);
        env
    }

    fn write(&self, path: &str, text: &str) {
        let target = self.0.root().join(path);
        let parent = target.parent().expect("a parent");
        fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{path}: {e}"));
        fs::write(&target, text).unwrap_or_else(|e| panic!("{path}: {e}"));
    }

    fn ok(&self, args: &[&str]) -> Value {
        let run = self.0.run_json(args);
        assert_eq!(run.code, Some(0), "{args:?}: {}{}", run.stdout, run.stderr);
        body(&run).clone()
    }

    fn refused(&self, args: &[&str]) -> String {
        let run = self.0.run_json(args);
        assert_eq!(run.code, Some(1), "{args:?}: {}{}", run.stdout, run.stderr);
        let res = body(&run);
        let why = res.get("error").or(res.get("reason"));
        why.and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    fn add(&self, plan: &str, pipeline: &str) -> (PathBuf, Value) {
        let res = self.ok(&["worktree", "add", plan, pipeline]);
        let path = PathBuf::from(res["path"].as_str().expect("a path"));
        (path, res)
    }

    /// Commits step `P2.1` of the other plan in its pipeline worktree.
    fn commit_beta(&self, wt: &Path) {
        fs::create_dir_all(wt.join("b")).expect("mkdir");
        fs::write(wt.join("b/x"), "x\n").expect("write");
        let wt = wt.to_string_lossy();
        // Not `ok`: its `--json` would land after `--`.
        let run = self.0.run(&[
            "worktree",
            "commit",
            "--worktree",
            &wt,
            "--step",
            "P2.1",
            "-m",
            "feat: b",
            "--",
            "b/x",
        ]);
        assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    }

    /// The ids of `batch`, `waiting` and `stranded` of `hex next`, and its state.
    fn next(&self) -> (Vec<String>, Vec<String>, Vec<String>, String) {
        let res = self.ok(&["next", ALPHA]);
        let ids = |key: &str| -> Vec<String> {
            let mut out: Vec<String> = res[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x["id"].as_str())
                .map(str::to_owned)
                .collect();
            out.sort();
            out
        };
        let state = res["state"].as_str().unwrap_or_default().to_owned();
        (ids("batch"), ids("waiting"), ids("stranded"), state)
    }

    /// `P1` and `P2` wait, `P3` is ready, and nothing hands `P1` out.
    fn assert_held(&self, why: &str) {
        let (batch, waiting, stranded, state) = self.next();
        assert_eq!(batch, ["P3.1"]);
        assert_eq!(waiting, ["P1", "P2"]);
        assert_eq!((stranded.len(), state.as_str()), (0, "ready"));
        let res = self.ok(&["next", ALPHA]);
        for item in res["waiting"].as_array().expect("waiting") {
            assert_eq!(item["on"], json!([TOKEN]), "{res}");
            let reason = item["why"][0].as_str().unwrap_or_default();
            assert!(reason.contains(why), "{reason:?} lacks {why:?}");
        }
        let driver = self.ok(&["next", ALPHA, "--driver"]);
        let chains: Vec<&str> = driver["chains"]
            .as_array()
            .expect("chains")
            .iter()
            .filter_map(|c| c["id"].as_str())
            .collect();
        assert_eq!(chains, ["P3"], "{driver}");
        let args = self.ok(&["plan", "args", ALPHA]);
        assert_eq!(args["ready"], json!(["P3"]), "{args}");
        for refusal in [
            self.refused(&["worktree", "add", ALPHA, "P1"]),
            self.refused(&["brief", ALPHA, "P1.1"]),
        ] {
            assert!(refusal.contains(TOKEN), "{refusal}");
        }
    }

    /// Merges the other plan's pipeline, then commits `P1.1` in the worktree of `P1`.
    fn committed_on_a_met_dependency(&self) -> (PathBuf, PathBuf) {
        let (other, _) = self.add(BETA, "P2");
        self.commit_beta(&other);
        self.0.git(&[
            "merge",
            "-q",
            "--no-ff",
            "--no-verify",
            "hex/plan-up-and-down--p2",
        ]);
        let (own, _) = self.add(ALPHA, "P1");
        fs::create_dir_all(own.join("a")).expect("mkdir");
        fs::write(own.join("a/x"), "x\n").expect("write");
        let wt = own.to_string_lossy();
        let run = self.0.run(&[
            "worktree",
            "commit",
            "--worktree",
            &wt,
            "--step",
            "P1.1",
            "-m",
            "feat: a",
            "--",
            "a/x",
        ]);
        assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
        (other, own)
    }

    /// `ready` of the committed chain `id` in `worktree merge-order`.
    fn merge_ready(&self, id: &str) -> bool {
        let res = self.ok(&["worktree", "merge-order", ALPHA]);
        let chains = res["chains"].as_array().expect("chains");
        let chain = chains.iter().find(|c| c["id"] == id).expect(id);
        assert_eq!(chain["complete"], json!(true), "{res}");
        chain["ready"] == json!(true)
    }

    fn lint_errors(&self) -> Vec<String> {
        let run = self.0.run_json(&["plan", "lint", ALPHA]);
        body(&run)["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["check"] == "plan-deps")
            .filter_map(|f| f["message"].as_str())
            .map(str::to_owned)
            .collect()
    }
}

#[test]
fn an_external_dependency_holds_a_pipeline() {
    let env = Env::new();
    assert_eq!(env.lint_errors(), Vec::<String>::new());
    let args = env.ok(&["plan", "args", ALPHA]);
    assert_eq!(args["pipelines"][1]["external"], json!([TOKEN]), "{args}");
    assert_eq!(args["pipelines"][1]["depends_on"], json!([]), "{args}");
    assert_eq!(args["pipelines"][2].get("external"), None, "{args}");
    env.assert_held("P2.1");

    // A Status cell speaks of the other plan's own feature branch.
    env.write(BETA, &beta("merged"));
    env.assert_held("P2.1");
    env.write(BETA, &beta("pending"));

    // Committed on its branch, which this feature branch does not hold yet.
    let (wt, _) = env.add(BETA, "P2");
    env.commit_beta(&wt);
    env.assert_held("is not in feat");

    // With nothing else open the state is `waiting`, never `stranded`.
    env.write(ALPHA, &alpha("merged"));
    let (batch, waiting, _, state) = env.next();
    assert_eq!((batch.len(), state.as_str()), (0, "waiting"));
    assert_eq!(waiting, ["P1", "P2"]);
    env.write(ALPHA, &alpha("pending"));

    // Merged: ready, and the worktree starts at the feature tip.
    env.0.git(&[
        "merge",
        "-q",
        "--no-ff",
        "--no-verify",
        "hex/plan-up-and-down--p2",
    ]);
    let (batch, waiting, _, _) = env.next();
    assert_eq!(batch, ["P1.1", "P3.1"]);
    assert_eq!(waiting.len(), 0);
    let res = env.ok(&["next", ALPHA]);
    assert_eq!(res.get("waiting"), None, "{res}");
    let tip = env.0.git(&["rev-parse", "feat"]);
    let (_, added) = env.add(ALPHA, "P1");
    assert_eq!(added["base"], json!(tip.trim()), "{added}");
    env.ok(&["brief", ALPHA, "P1.1"]);

    // The branch gone, the step commits in the feature branch are the evidence.
    env.0
        .git(&["worktree", "remove", "--force", &wt.to_string_lossy()]);
    env.0.git(&["branch", "-D", "hex/plan-up-and-down--p2"]);
    assert_eq!(env.next().0, ["P1.1", "P3.1"]);
}

#[test]
fn a_failed_missing_or_unreadable_external_pipeline_holds_too() {
    let env = Env::new();

    // A failed row strands the dependents like a local one.
    env.write(BETA, &beta("failed"));
    let (batch, waiting, stranded, _) = env.next();
    assert_eq!(batch, ["P3.1"]);
    assert_eq!(waiting.len(), 0);
    assert_eq!(stranded, ["P1", "P2"]);

    env.write(BETA, "not a plan\n");
    env.assert_held("does not read");
    assert_eq!(env.lint_errors().len(), 1);

    fs::remove_file(env.0.root().join(BETA)).expect("remove");
    env.assert_held("no plan");
    let errors = env.lint_errors();
    assert!(errors.len() == 1 && errors[0].contains(TOKEN), "{errors:?}");

    env.write(BETA, &plan(&[("P9", "b", "—", "pending")]));
    env.assert_held("no pipeline P2");
    assert_eq!(env.lint_errors().len(), 1);

    env.write(ALPHA, &plan(&[("P1", "a", "plan-alpha/P1", "pending")]));
    let errors = env.lint_errors();
    assert!(
        errors.len() == 1 && errors[0].contains("this plan"),
        "{errors:?}"
    );
}

#[test]
fn an_empty_branch_or_a_step_of_this_plan_is_no_evidence() {
    let env = Env::new();
    env.add(BETA, "P2");
    env.assert_held("P2.1");

    env.0.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "feat: own",
        "-m",
        "Hex-Plan: plan-alpha\nHex-Step: P2.1",
    ]);
    // It marks this plan's own `P2`, and `P1` still waits.
    let (batch, waiting, _, _) = env.next();
    assert_eq!(
        (batch, waiting),
        (vec!["P3.1".to_owned()], vec!["P1".to_owned()])
    );
    assert!(env.refused(&["brief", ALPHA, "P1.1"]).contains(TOKEN));
}

#[test]
fn two_plans_that_name_each_other_both_wait() {
    let env = Env::new();
    env.write(BETA, &plan(&[("P2", "b", "plan-alpha/P1", "pending")]));
    for path in [ALPHA, BETA] {
        let res = env.ok(&["next", path]);
        assert!(
            !res["waiting"].as_array().expect("waiting").is_empty(),
            "{res}"
        );
    }
    assert_eq!(env.lint_errors(), Vec::<String>::new());
}

#[test]
fn committed_work_on_an_unmet_dependency_is_not_ready_to_merge() {
    let env = Env::new();
    env.committed_on_a_met_dependency();
    let (dependent, _) = env.add(ALPHA, "P2");
    fs::create_dir_all(dependent.join("c")).expect("mkdir");
    fs::write(dependent.join("c/x"), "x\n").expect("write");
    let dependent = dependent.to_string_lossy();
    let run = env.0.run(&[
        "worktree",
        "commit",
        "--worktree",
        &dependent,
        "--step",
        "P2.1",
        "-m",
        "feat: c",
        "--",
        "c/x",
    ]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(env.merge_ready("P1"));

    // The other pipeline grows a step the feature branch does not hold.
    env.write(
        BETA,
        &format!("{}- [ ] **Step P2.2:** more\n", beta("pending")),
    );
    assert!(!env.merge_ready("P1"));
    assert!(!env.merge_ready("P2"));
    let (batch, waiting, _, state) = env.next();
    assert_eq!(waiting, ["P1", "P2"]);
    assert_eq!((batch, state.as_str()), (vec!["P3.1".to_owned()], "ready"));
    let res = env.ok(&["next", ALPHA]);
    assert_eq!(res["complete"], json!([]), "{res}");
    env.write(ALPHA, &alpha("merged"));
    let (_, _, _, state) = env.next();
    assert_eq!(state, "waiting");

    env.write(BETA, &beta("failed"));
    assert!(!env.merge_ready("P1"));
    assert!(!env.merge_ready("P2"));
    let (_, waiting, stranded, state) = env.next();
    assert_eq!(
        (waiting.len(), stranded),
        (0, vec!["P1".to_owned(), "P2".to_owned()])
    );
    assert_ne!(state, "merge");
}

#[test]
fn a_stale_pipeline_branch_is_refused_until_it_holds_the_work() {
    let env = Env::new();
    let (other, own) = env.committed_on_a_met_dependency();
    env.write(
        ALPHA,
        &format!("{}- [ ] **Step P1.2:** more\n", alpha("pending")),
    );
    env.write(
        BETA,
        &format!("{}- [ ] **Step P2.2:** more\n", beta("pending")),
    );
    // The other pipeline's new step lands in the feature branch after `P1` started.
    fs::write(other.join("b/x"), "y\n").expect("write");
    let other = other.to_string_lossy();
    let run = env.0.run(&[
        "worktree",
        "commit",
        "--worktree",
        &other,
        "--step",
        "P2.2",
        "-m",
        "feat: b again",
        "--",
        "b/x",
    ]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    env.0.git(&[
        "merge",
        "-q",
        "--no-ff",
        "--no-verify",
        "hex/plan-up-and-down--p2",
    ]);

    let refusal = env.refused(&["brief", ALPHA, "P1.2"]);
    assert!(
        refusal.contains(TOKEN) && refusal.contains("merge --no-verify feat"),
        "{refusal}"
    );
    let own = own.to_string_lossy();
    env.0
        .git(&["-C", &own, "merge", "-q", "--no-verify", "feat"]);
    env.ok(&["brief", ALPHA, "P1.2"]);
}

#[test]
fn an_approval_keeps_review_while_a_pipeline_waits() {
    let env = Env::new();
    let res = env.ok(&[
        "review", "verdict", "--call", "1", "--round", "1", "--plan", ALPHA,
    ]);
    assert_eq!(res["verdict"], json!("Approve"), "{res}");
    assert_eq!(res["plan"]["to"], json!("review"), "{res}");
    let note = res["plan"]["note"].as_str().unwrap_or_default();
    assert!(note.contains("P1 waiting on plan_up-and-down/P2"), "{res}");
}

#[test]
fn the_console_shows_a_pipeline_with_an_unmet_token_as_blocked() {
    let env = Env::new();
    let config = Config::new(env.0.root(), env.0.root().join(".git"));
    let data = Records::new(&config, Arc::new(Hub::new()))
        .plan_state(ALPHA, &ActiveAgents::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(data.pipelines["P1"], WorkState::Blocked);
    assert_eq!(data.pipelines["P3"], WorkState::Pending);
}
