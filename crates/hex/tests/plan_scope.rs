//! Two plans on one feature branch never read each other's steps as done, and
//! `worktree commit`, `reap` and `brief` take the work a plan declares.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::loopfix::{LoopFix, Run};
use serde_json::{Value, json};

const ALPHA: &str = ".agents/plans/plan_alpha.md";
const BETA: &str = ".agents/plans/plan_beta.md";

static NULL: Value = Value::Null;

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .map_or_default(|items| items.iter().filter_map(Value::as_str).collect())
}

fn batch(res: &Value) -> Vec<&str> {
    res["batch"]
        .as_array()
        .map_or_default(|b| b.iter().filter_map(|x| x["id"].as_str()).collect())
}

/// A plan with one pipeline `P1` over `dir` and `steps` as its step lines.
fn plan(state: &str, dir: &str, steps: &str) -> String {
    format!(
        "# Plan\n\n## Status\n\n- State: {state}\n- Tier: high\n- Next: x\n- Updated: 2026-12-01\n\n\
## Pipelines\n\n| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n\
|---|---|---|---|---|---|---|\n| P1 | the scope text | `{dir}/` | 1 | — | | pending |\n\n{steps}"
    )
}

fn one_step(dir: &str) -> String {
    plan(
        "executing",
        dir,
        &format!("### Pipeline steps\n\n- [ ] **Step P1.1:** work\n  - Files: `{dir}/`\n"),
    )
}

fn write(base: &Path, path: &str, text: &str) {
    let target = base.join(path);
    let parent = target.parent().unwrap_or(base);
    fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{path}: {e}"));
    fs::write(&target, text).unwrap_or_else(|e| panic!("{path}: {e}"));
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A repository on the feature branch `feat` with the plans `files`.
struct Env(LoopFix);

impl Env {
    fn new(files: &[(&str, String)]) -> Self {
        let env = Self(LoopFix::new());
        env.0.git(&["checkout", "-q", "-b", "feat"]);
        for (path, text) in files {
            write(env.0.root(), path, text);
        }
        env.0.git(&["add", "-A"]);
        env.0.git(&["commit", "-q", "-m", "chore: plans"]);
        env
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

    fn add(&self, plan: &str, pipeline: &str) -> PathBuf {
        let res = self.ok(&["worktree", "add", plan, pipeline]);
        let path = res.get("path").and_then(Value::as_str);
        PathBuf::from(path.unwrap_or_default())
    }

    /// `worktree commit` of `args` in `wt`, without `--json`.
    fn commit<'a>(&self, wt: &'a Path, args: &[&'a str]) -> Run {
        let dir = wt.to_string_lossy();
        let mut full = vec!["worktree", "commit", "--json", "--worktree", dir.as_ref()];
        full.extend_from_slice(args);
        self.0.run(&full)
    }

    fn commit_ok(&self, wt: &Path, args: &[&str]) -> Value {
        let run = self.commit(wt, args);
        assert_eq!(run.code, Some(0), "{args:?}: {}{}", run.stdout, run.stderr);
        body(&run).clone()
    }

    fn commit_refused(&self, wt: &Path, args: &[&str]) -> String {
        let before = self.git_in(wt, &["rev-parse", "HEAD"]);
        let run = self.commit(wt, args);
        assert_eq!(run.code, Some(1), "{args:?}: {}{}", run.stdout, run.stderr);
        assert_eq!(before, self.git_in(wt, &["rev-parse", "HEAD"]), "{args:?}");
        let why = body(&run).get("error").and_then(Value::as_str);
        why.unwrap_or_default().to_owned()
    }

    fn git_in(&self, dir: &Path, args: &[&str]) -> String {
        let dir = dir.to_string_lossy();
        let mut full = vec!["-C", dir.as_ref()];
        full.extend_from_slice(args);
        self.0.git(&full)
    }

    fn tip_message(&self, wt: &Path) -> String {
        self.git_in(wt, &["log", "-1", "--format=%B"])
    }

    /// Step `P1.1` of `plan` committed, merged into `feat` and reaped.
    fn land(&self, plan: &str, file: &str) {
        let wt = self.add(plan, "P1");
        write(&wt, file, "x\n");
        self.commit_ok(&wt, &["--step", "P1.1", "-m", "feat: work", "--", file]);
        let branch = self.git_in(&wt, &["branch", "--show-current"]);
        self.0
            .git(&["merge", "-q", "--no-ff", "--no-verify", &branch]);
        let res = self.ok(&["worktree", "reap", plan]);
        assert_eq!(res.get("marked"), Some(&json!(["P1"])), "{res}");
    }

    /// Unmarks the reaped row, so only git can say the step is done.
    fn unmark(&self, plan: &str) {
        let text = read(&self.0.root().join(plan));
        let text = text.replace("| merged |", "| pending |");
        write(self.0.root(), plan, &text);
    }

    /// A commit as 0.7.2 wrote it: `Hex-Step:` and no plan.
    fn old_commit(&self, dir: &Path, step: &str, file: &str) {
        write(dir, file, "old\n");
        self.git_in(dir, &["add", "--", file]);
        let message = format!("feat: old\n\nHex-Step: {step}");
        self.git_in(dir, &["commit", "-q", "-m", &message]);
    }
}

fn two_plans() -> Env {
    Env::new(&[(ALPHA, one_step("a")), (BETA, one_step("b"))])
}

// Two plans, one branch.

#[test]
fn a_merged_step_of_one_plan_is_open_in_the_other() {
    let env = two_plans();
    env.land(ALPHA, "a/one.txt");
    env.unmark(ALPHA);
    let alpha = env.ok(&["next", ALPHA]);
    assert_eq!(alpha["state"], "merged", "{alpha}");

    let beta = env.ok(&["next", BETA]);
    assert_eq!(
        (&beta["state"], batch(&beta)),
        (&json!("ready"), vec!["P1.1"])
    );
    let driver = env.ok(&["next", BETA, "--driver"]);
    assert_eq!(driver["chains"][0]["steps"], json!(["P1.1"]), "{driver}");
    let brief = env.ok(&["brief", BETA, "P1.1"]);
    assert_eq!(brief["prepared"]["created"], true, "{brief}");
    let order = env.ok(&["worktree", "merge-order", BETA]);
    assert_eq!(order["chains"][0]["complete"], false, "{order}");
}

#[test]
fn a_step_commit_names_its_plan() {
    let env = two_plans();
    let wt = env.add(BETA, "P1");
    write(&wt, "b/one.txt", "x\n");
    env.commit_ok(
        &wt,
        &["--step", "P1.1", "-m", "feat: work", "--", "b/one.txt"],
    );
    assert_eq!(
        env.tip_message(&wt).trim_end(),
        format!("feat: work\n\nHex-Step: P1.1\nHex-Plan: {BETA}")
    );
    let why = env.commit_refused(
        &wt,
        &["-m", "feat: x\n\nHex-Plan: other.md", "--", "b/one.txt"],
    );
    assert!(why.contains("Hex-Plan"), "{why}");
}

#[test]
fn two_plans_with_one_pipeline_id_run_side_by_side() {
    let env = two_plans();
    let (alpha, beta) = (env.add(ALPHA, "P1"), env.add(BETA, "P1"));
    assert_ne!(alpha, beta);
    assert!(alpha.ends_with("plan-alpha--p1"), "{}", alpha.display());
    write(&alpha, "a/one.txt", "x\n");
    env.commit_ok(
        &alpha,
        &["--step", "P1.1", "-m", "feat: a", "--", "a/one.txt"],
    );
    let res = env.ok(&["next", BETA]);
    assert_eq!(batch(&res), ["P1.1"], "{res}");
    assert_eq!(env.ok(&["next", ALPHA])["state"], "merge");
}

#[test]
fn a_step_id_is_not_a_prefix_match() {
    let steps =
        "- [ ] **Step P1.1:** one\n  - Files: `a/`\n- [ ] **Step P1.10:** ten\n  - Files: `a/`\n";
    let env = Env::new(&[(ALPHA, plan("executing", "a", steps))]);
    let wt = env.add(ALPHA, "P1");
    for (step, file) in [("P1.1", "a/1"), ("P1.10", "a/10")] {
        write(&wt, file, "x\n");
        env.commit_ok(&wt, &["--step", step, "-m", "feat: x", "--", file]);
    }
    let run = env.0.run_json(&["brief", ALPHA, "P1.1"]);
    let first = env.git_in(&wt, &["rev-parse", "HEAD^"]);
    assert_eq!(body(&run)["done_sha"], json!(first), "{}", run.stdout);
}

// Commits of the older form, without a plan.

#[test]
fn an_old_commit_counts_on_the_plans_own_branch_and_after_its_merge() {
    let env = two_plans();
    let wt = env.add(ALPHA, "P1");
    env.old_commit(&wt, "P1.1", "a/one.txt");
    assert_eq!(env.ok(&["next", ALPHA])["state"], "merge");
    assert_eq!(batch(&env.ok(&["next", BETA])), ["P1.1"]);

    env.0.git(&[
        "merge",
        "-q",
        "--no-ff",
        "--no-verify",
        "hex/plan-alpha--p1",
    ]);
    let res = env.ok(&["worktree", "reap", ALPHA]);
    assert_eq!(strings(&res["marked"]), ["P1"], "{res}");
    env.unmark(ALPHA);
    let alpha = env.ok(&["next", ALPHA]);
    assert_eq!(alpha["state"], "merged", "{alpha}");

    let beta = env.ok(&["next", BETA]);
    assert_eq!(batch(&beta), ["P1.1"], "{beta}");
    assert!(beta.get("unscoped").is_none(), "alpha owns it: {beta}");
    let late = env.add(BETA, "P1");
    assert_eq!(batch(&env.ok(&["next", BETA])), ["P1.1"]);
    assert!(late.is_dir());
}

#[test]
fn an_old_commit_no_branch_explains_is_reported_and_not_done() {
    let env = two_plans();
    env.old_commit(env.0.root(), "P1.1", "a/one.txt");
    let sha = env.0.git(&["rev-parse", "HEAD"]);
    let res = env.ok(&["next", ALPHA]);
    assert_eq!(batch(&res), ["P1.1"], "{res}");
    assert_eq!(res["unscoped"], json!([{"step": "P1.1", "sha": sha}]));
    let text = env.0.run(&["next", ALPHA]).stdout;
    let short = sha.get(..10).unwrap_or_default();
    assert!(
        text.contains(&format!("not counted: P1.1 ({short})")),
        "{text}"
    );

    let brief = env.ok(&["brief", ALPHA, "P1.1"]);
    let start = format!("Check first: commit {sha} names step P1.1 but no plan.");
    assert!(text_of(&brief).starts_with(&start), "{brief}");

    // The remedy the line names.
    let text = read(&env.0.root().join(ALPHA));
    let ticked = text.replace("- [ ] **Step P1.1", "- [x] **Step P1.1");
    write(env.0.root(), ALPHA, &ticked);
    let res = env.ok(&["next", ALPHA]);
    assert!(batch(&res).is_empty(), "{res}");
    assert!(res.get("unscoped").is_none(), "{res}");
}

#[test]
fn an_old_commit_on_the_trunk_is_reported_only_when_it_keeps_to_the_steps_files() {
    let env = two_plans();
    env.0.git(&["checkout", "-q", "main"]);
    env.old_commit(env.0.root(), "P1.1", "z.txt");
    env.0.git(&["checkout", "-q", "feat"]);
    env.0.git(&["merge", "-q", "--no-edit", "main"]);
    let res = env.ok(&["next", ALPHA]);
    assert_eq!(batch(&res), ["P1.1"], "{res}");
    assert!(res.get("unscoped").is_none(), "another plan's: {res}");

    // One of the plan's steps lands on the trunk, in a merge that names no branch.
    env.old_commit(env.0.root(), "P1.1", "a/one.txt");
    let sha = env.0.git(&["rev-parse", "HEAD"]);
    env.0.git(&["checkout", "-q", "main"]);
    env.0
        .git(&["merge", "-q", "--no-ff", "-m", "feat: part one", "feat"]);
    env.0.git(&["checkout", "-q", "feat"]);
    let res = env.ok(&["next", ALPHA]);
    assert_eq!(batch(&res), ["P1.1"], "{res}");
    assert_eq!(res["unscoped"], json!([{"step": "P1.1", "sha": sha}]));

    // Git need not track the plan.
    env.0.git(&["rm", "-q", "--cached", ALPHA]);
    env.0
        .git(&["commit", "-q", "-m", "chore: untrack the plan"]);
    let res = env.ok(&["next", ALPHA]);
    assert_eq!(res["unscoped"], json!([{"step": "P1.1", "sha": sha}]));
}

#[test]
fn a_running_plans_old_worktree_keeps_working() {
    let env = two_plans();
    let old = env.0.root().join(".agents/worktrees/p1");
    let dir = old.to_string_lossy().into_owned();
    env.0
        .git(&["worktree", "add", "-q", "-b", "hex/plan-alpha--p1", &dir]);
    let res = env.ok(&["worktree", "add", ALPHA, "P1"]);
    assert_eq!(
        (&res["path"], &res["created"]),
        (&json!(dir), &json!(false))
    );
    assert_eq!(env.ok(&["brief", ALPHA, "P1.1"])["worktree"], json!(dir));
    env.add(BETA, "P1");
    write(&old, "a/one.txt", "x\n");
    env.commit_ok(
        &old,
        &["--step", "P1.1", "-m", "feat: x", "--", "a/one.txt"],
    );
    env.0.git(&[
        "merge",
        "-q",
        "--no-ff",
        "--no-verify",
        "hex/plan-alpha--p1",
    ]);
    let res = env.ok(&["worktree", "reap", ALPHA]);
    assert_eq!(strings(&res["marked"]), ["P1"], "{res}");
}

#[test]
fn reap_without_a_plan_keeps_a_worktree_no_step_has_started() {
    let env = two_plans();
    let wt = env.add(ALPHA, "P1");
    let res = env.ok(&["worktree", "reap"]);
    assert_eq!(res["removed"], json!([]), "{res}");
    assert_eq!(res["kept"][0]["reason"], "incomplete: steps not done");
    assert!(wt.is_dir());
}

// The plan `worktree commit` reads.

#[test]
fn commit_takes_a_plan_outside_the_plans_home() {
    let gamma = "docs/plan_gamma.md";
    let steps =
        "- [ ] **Step P1.1:** one\n  - Files: `g/`\n- [ ] **Step P1.2:** two\n  - Files: `g/`\n";
    let env = Env::new(&[(gamma, plan("executing", "g", steps))]);
    let wt = env.add(gamma, "P1");
    write(&wt, "g/one.txt", "x\n");
    env.commit_ok(&wt, &["--step", "P1.1", "-m", "feat: g", "--", "g/one.txt"]);
    let res = env.ok(&["next", gamma]);
    assert_eq!(batch(&res), ["P1.2"], "{res}");
    assert!(
        env.tip_message(&wt)
            .contains("Hex-Plan: docs/plan_gamma.md")
    );

    // A worktree of an older version knows no plan; the refusal's fix works.
    let git_dir = env.git_in(&wt, &["rev-parse", "--absolute-git-dir"]);
    fs::remove_file(Path::new(&git_dir).join("hex-plan")).expect("the plan was remembered");
    write(&wt, "g/two.txt", "x\n");
    let two = ["--step", "P1.2", "-m", "feat: g", "--", "g/two.txt"];
    let why = env.commit_refused(&wt, &two);
    assert!(
        why.contains("hex worktree add <plan> <pipeline>` again"),
        "{why}"
    );
    env.add(gamma, "P1");
    env.commit_ok(&wt, &two);
}

#[test]
fn a_plan_edit_after_the_add_reaches_the_file_check() {
    let env = two_plans();
    let wt = env.add(ALPHA, "P1");
    write(&wt, "extra/one.txt", "x\n");
    let args = ["--step", "P1.1", "-m", "feat: x", "--", "extra/one.txt"];
    let why = env.commit_refused(&wt, &args);
    assert!(why.contains("outside the declared file set"), "{why}");
    let text = one_step("a").replace("| `a/` |", "| `a/`, `extra/` |");
    write(env.0.root(), ALPHA, &text);
    env.0.git(&["commit", "-q", "-am", "chore: plan"]);
    // From inside the worktree and without --root, whose own plan copy is the old one.
    let mut full = vec!["worktree", "commit", "--json", "--worktree", "."];
    full.extend_from_slice(&args);
    let run = env.0.run_in(&wt, &full);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
}

// What `worktree commit` stages.

/// `P1.1` over `a/`, with `a/keep.txt`, `a/gone.txt` and `a/dir/x.txt` tracked.
fn with_tracked() -> (Env, PathBuf) {
    let env = Env::new(&[
        (ALPHA, one_step("a")),
        ("a/keep.txt", "k\n".to_owned()),
        ("a/gone.txt", "g\n".to_owned()),
        ("a/dir/x.txt", "x\n".to_owned()),
    ]);
    let wt = env.add(ALPHA, "P1");
    (env, wt)
}

#[test]
fn commit_takes_a_deletion_whether_or_not_git_staged_it() {
    let (env, wt) = with_tracked();
    fs::remove_file(wt.join("a/gone.txt")).expect("removed");
    let res = env.commit_ok(&wt, &["-m", "fix: drop", "--", "a/gone.txt"]);
    assert_eq!(strings(&res["files"]), ["a/gone.txt"]);
    env.git_in(&wt, &["rm", "-q", "-r", "a/dir"]);
    env.git_in(&wt, &["rm", "-q", "a/keep.txt"]);
    write(&wt, "a/new.txt", "n\n");
    let res = env.commit_ok(
        &wt,
        &[
            "--step",
            "P1.1",
            "-m",
            "fix: drop",
            "--",
            "a/dir/",
            "a/keep.txt",
            "a/new.txt",
        ],
    );
    assert_eq!(
        strings(&res["files"]),
        ["a/dir/x.txt", "a/keep.txt", "a/new.txt"]
    );
    assert_eq!(env.git_in(&wt, &["status", "--porcelain"]), "");
}

#[test]
fn commit_skips_a_declared_path_that_does_not_exist_and_says_so() {
    let (env, wt) = with_tracked();
    write(&wt, "a/new.txt", "n\n");
    fs::create_dir_all(wt.join("a/empty")).expect("an empty directory");
    let paths = ["-m", "feat: x", "--", "a/new.txt", "a/opt.txt", "a/empty/"];
    let res = env.commit_ok(&wt, &paths);
    assert_eq!(strings(&res["files"]), ["a/new.txt"]);
    assert_eq!(strings(&res["skipped"]), ["a/opt.txt", "a/empty"]);
    let why = env.commit_refused(&wt, &["-m", "feat: x", "--", "a/opt.txt"]);
    assert!(why.contains("nothing to commit"), "{why}");
}

#[test]
fn commit_still_names_an_ignored_file() {
    let (env, wt) = with_tracked();
    write(&wt, ".gitignore", "*.log\n");
    write(&wt, "a/x.log", "l\n");
    write(&wt, "a/new.txt", "n\n");
    let why = env.commit_refused(&wt, &["-m", "feat: x", "--", "a/new.txt", "a/x.log"]);
    assert!(why.contains("git add failed"), "{why}");
}

#[test]
fn commit_keeps_every_message_part() {
    let (env, wt) = with_tracked();
    write(&wt, "a/new.txt", "n\n");
    env.commit_ok(
        &wt,
        &[
            "--step",
            "P1.1",
            "-m",
            "feat: subject",
            "-m",
            "The body.",
            "--",
            "a/new.txt",
        ],
    );
    let message = env.tip_message(&wt);
    assert!(
        message.starts_with("feat: subject\n\nThe body.\n\nHex-Step: P1.1\n"),
        "{message}"
    );
    write(&wt, "a/new.txt", "m\n");
    let hidden = ["-m", "feat: x", "-m", "Hex-Step: P1.1", "--", "a/new.txt"];
    assert!(env.commit_refused(&wt, &hidden).contains("Hex-Step"));
}

#[test]
fn a_step_without_files_is_recorded_as_an_empty_commit() {
    let steps = "- [ ] **Step P1.1:** measure\n  - Files: none merged\n- [ ] **Step P1.2:** work\n  - Files: `a/`\n";
    let env = Env::new(&[(ALPHA, plan("executing", "a", steps))]);
    let brief = env.ok(&["brief", ALPHA, "P1.1"]);
    let command = brief["commit"].as_str().unwrap_or_default();
    assert!(
        !command.contains("none") && !command.contains(" -- <paths>"),
        "{command}"
    );
    let wt = PathBuf::from(brief["worktree"].as_str().unwrap_or_default());
    write(&wt, "a/forgotten.txt", "x\n");
    let why = env.commit_refused(&wt, &["--step", "P1.1", "-m", "test: measure"]);
    assert!(why.contains("a/"), "{why}");
    fs::remove_dir_all(wt.join("a")).expect("cleaned");
    let res = env.commit_ok(&wt, &["--step", "P1.1", "-m", "test: measure"]);
    assert_eq!(res["files"], json!([]));
    assert_eq!(batch(&env.ok(&["next", ALPHA])), ["P1.2"]);
    let why = env.commit_refused(&wt, &["--step", "P1.2", "-m", "feat: x"]);
    assert!(why.contains("no path given"), "{why}");
    let why = env.commit_refused(&wt, &["-m", "feat: x"]);
    assert!(why.contains("no path given"), "{why}");
}

#[test]
fn stub_paths_and_wrapped_files_belong_to_the_step() {
    let steps = "- [ ] **Step P1.1:** contract\n  - Files: `lib/one.rs`,\n    `lib/two.rs`\n  - Stubs (owned later by P2): `stub/three.rs` (P2),\n    `stub/four.rs`; the type `Three<T>`\n  - Covers: C-001\n";
    let env = Env::new(&[(ALPHA, plan("executing", "a", steps))]);
    let brief = env.ok(&["brief", ALPHA, "P1.1"]);
    let command = brief["commit"].as_str().unwrap_or_default();
    let files = ["lib/one.rs", "lib/two.rs", "stub/three.rs", "stub/four.rs"];
    assert!(command.ends_with(&files.join(" ")), "{command}");
    let wt = PathBuf::from(brief["worktree"].as_str().unwrap_or_default());
    for file in files {
        write(&wt, file, "x\n");
    }
    let mut args = vec!["--step", "P1.1", "-m", "feat: stubs", "--"];
    args.extend(files);
    env.commit_ok(&wt, &args);
    write(&wt, "stub/five.rs", "x\n");
    let why = env.commit_refused(&wt, &["-m", "feat: x", "--", "stub/five.rs"]);
    assert!(why.contains("outside the declared file set"), "{why}");
}

#[test]
fn a_directory_declared_without_a_slash_holds_its_files() {
    let text = one_step("a").replace("`a/`", "`a`");
    let env = Env::new(&[(ALPHA, text)]);
    let wt = env.add(ALPHA, "P1");
    write(&wt, "a/one.txt", "x\n");
    env.commit_ok(&wt, &["--step", "P1.1", "-m", "feat: x", "--", "a/one.txt"]);
    let order = env.ok(&["worktree", "merge-order", ALPHA]);
    assert_eq!(order["chains"][0]["out_of_set"], json!([]), "{order}");
    write(&wt, "ab.txt", "x\n");
    env.commit_refused(&wt, &["-m", "feat: x", "--", "ab.txt"]);
}

#[test]
fn a_dependent_pipeline_edits_a_file_of_its_producer() {
    let row = "| P1 | the scope text | `a/` | 1 | — | | pending |\n";
    let text = one_step("a").replace(
        row,
        &format!("{row}| P2 | more | `a/one.txt` | 2 | P1 | | pending |\n"),
    ) + "- [ ] **Step P2.1:** more\n  - Files: `a/one.txt`\n";
    for merged in [true, false] {
        let env = Env::new(&[(ALPHA, text.clone())]);
        if merged {
            env.land(ALPHA, "a/one.txt");
        } else {
            let wt = env.add(ALPHA, "P1");
            write(&wt, "a/one.txt", "x\n");
            env.commit_ok(&wt, &["--step", "P1.1", "-m", "feat: x", "--", "a/one.txt"]);
        }
        assert_eq!(batch(&env.ok(&["next", ALPHA])), ["P2.1"], "{merged}");
        let wt = env.add(ALPHA, "P2");
        assert_eq!(read(&wt.join("a/one.txt")), "x\n", "the producer's work");
        write(&wt, "a/one.txt", "x\ny\n");
        env.commit_ok(&wt, &["--step", "P2.1", "-m", "feat: y", "--", "a/one.txt"]);
        let order = env.ok(&["worktree", "merge-order", ALPHA]);
        for chain in order["chains"].as_array().into_iter().flatten() {
            assert_eq!(chain["out_of_set"], json!([]), "{merged}: {order}");
            let branch = chain["branch"].as_str().unwrap_or_default();
            if chain["merged"] == json!(false) {
                env.0
                    .git(&["merge", "-q", "--no-ff", "--no-verify", branch]);
            }
        }
        assert_eq!(read(&env.0.root().join("a/one.txt")), "x\ny\n");
        let res = env.ok(&["next", ALPHA]);
        assert_eq!(batch(&res), [""; 0], "{merged}: {res}");
    }
}

#[test]
fn a_nested_file_list_is_no_step_without_files() {
    let steps = "- [ ] **Step P1.1:** work\n  - Files:\n    - `lib/x.rs`\n\n    - `lib/y.rs`\n- [ ] **Step P1.2:** more\n  - Files:\n";
    let env = Env::new(&[(ALPHA, plan("executing", "a", steps))]);
    let brief = env.ok(&["brief", ALPHA, "P1.1"]);
    let command = brief["commit"].as_str().unwrap_or_default();
    assert!(command.ends_with(" -- lib/x.rs lib/y.rs"), "{command}");
    let wt = PathBuf::from(brief["worktree"].as_str().unwrap_or_default());
    for step in ["P1.1", "P1.2"] {
        let why = env.commit_refused(&wt, &["--step", step, "-m", "feat: nothing"]);
        assert!(why.contains("no path given"), "{why}");
    }
}

// The brief.

fn text_of(res: &Value) -> &str {
    res.get("text").and_then(Value::as_str).unwrap_or_default()
}

#[test]
fn a_committed_step_can_be_briefed_again_with_retry() {
    let env = two_plans();
    let wt = env.add(ALPHA, "P1");
    write(&wt, "a/one.txt", "half\n");
    env.commit_ok(&wt, &["--step", "P1.1", "-m", "feat: x", "--", "a/one.txt"]);
    let sha = env.git_in(&wt, &["rev-parse", "HEAD"]);
    assert_eq!(env.refused(&["brief", ALPHA, "P1.1"]), "already committed");
    let res = env.ok(&["brief", ALPHA, "P1.1", "--retry"]);
    let text = text_of(&res);
    assert!(text.contains(&sha), "{text}");
    assert!(text.contains("Retry:"), "{text}");
    write(&wt, "a/one.txt", "whole\n");
    env.commit_ok(&wt, &["--step", "P1.1", "-m", "fix: x", "--", "a/one.txt"]);
    let newest = env.git_in(&wt, &["rev-parse", "HEAD"]);
    let run = env.0.run_json(&["brief", ALPHA, "P1.1"]);
    assert_eq!(body(&run)["done_sha"], json!(newest));
    // A step nobody committed takes the flag too.
    let res = env.ok(&["brief", BETA, "P1.1", "--retry"]);
    assert!(!text_of(&res).contains("Retry:"), "{res}");
}

#[test]
fn a_plan_in_planning_gets_a_preview_and_no_worktree() {
    let text = one_step("a").replace("State: executing", "State: planning");
    let env = Env::new(&[(ALPHA, text)]);
    let before = env.0.git(&["for-each-ref"]);
    let res = env.ok(&["brief", ALPHA, "P1.1"]);
    assert_eq!(res["prepared"], NULL, "{res}");
    assert!(text_of(&res).starts_with("Preview only:"), "{res}");
    assert_eq!(before, env.0.git(&["for-each-ref"]));
    assert!(!env.0.root().join(".agents/worktrees").exists());
    let plan = read(&env.0.root().join(ALPHA));
    assert!(!plan.contains("Feature-branch"), "{plan}");
}

#[test]
fn the_scratch_directory_is_outside_git_and_leaves_the_worktree_clean() {
    let env = two_plans();
    let res = env.ok(&["brief", ALPHA, "P1.1"]);
    let scratch = Path::new(res["scratch"].as_str().unwrap_or_default());
    assert!(scratch.is_dir(), "{}", scratch.display());
    assert!(
        !scratch.components().any(|c| c.as_os_str() == ".git"),
        "{}",
        scratch.display()
    );
    let wt = Path::new(res["worktree"].as_str().unwrap_or_default());
    assert!(!scratch.starts_with(wt));
    assert_eq!(env.git_in(wt, &["status", "--porcelain"]), "");
}

#[test]
fn a_pipeline_without_step_lines_is_briefed_from_its_section_or_its_scope() {
    let section =
        "### P1 — the parser\n\n1. Read the header.\n2. Test it.\n\n### P2 — other\n\nNot this.\n";
    let env = Env::new(&[
        (ALPHA, plan("executing", "a", section)),
        (BETA, plan("executing", "b", "")),
    ]);
    let res = env.ok(&["brief", ALPHA, "P1"]);
    let text = text_of(&res);
    assert!(text.contains("  1. Read the header."), "{text}");
    assert!(
        !text.contains("| P1 |") && !text.contains("Not this"),
        "{text}"
    );
    let res = env.ok(&["brief", BETA, "P1"]);
    let text = text_of(&res);
    assert!(
        text.contains("Task (from the plan):\n  the scope text"),
        "{text}"
    );
    assert!(!text.contains("| P1 |"), "{text}");
}

#[test]
fn the_wave_brief_leaves_the_kind_of_work_to_the_plan() {
    let steps = "### Contract wave\n\n- [ ] **Parser:** real code\n  - Files: `w.rs`\n\nCheck: `cargo test` passes\n";
    let env = Env::new(&[(ALPHA, plan("executing", "a", steps))]);
    let res = env.ok(&["brief", ALPHA, "wave"]);
    let text = text_of(&res);
    assert!(
        text.contains("When the task asks for working code"),
        "{text}"
    );
    assert!(
        !text.contains("The tests are expected to fail against the stubs; check only"),
        "{text}"
    );
    assert!(text.contains("Conventional Commit"), "{text}");
}
