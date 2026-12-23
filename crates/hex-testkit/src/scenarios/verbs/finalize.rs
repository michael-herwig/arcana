//! The `finalize` scenario catalogue: one family per verb of
//! `hexlib/finalize.py`, a text invocation next to every JSON one, and a
//! scenario for every halt id.
//!
//! Writing verbs run per side with refs, log and `finalize.log` probes.
//! Network calls go to the fixture's bare `origin.git`; forge reads go to
//! stub `gh` and `glab` scripts.

use super::common::{Answer, PipelineRow, forge_stub, origin, plan_file, plan_text};
use crate::fixture::Step;
use crate::scenarios::{
    Divergence, Invocation, MEMORY, Mask, Mode, Probe, Scenario, commit, git, memory, plain, write,
};

/// git's rebase progress line in `finalize git --json` stderr (JSON-escaped, compared as
/// text): git 2.43 (the goldens) clears it with `\r`, padding and `\r`, read as blank
/// lines; the CI runner's newer git ends it with a plain newline.
const REBASE_PROGRESS: &str = r"Rebasing \(\d+/\d+\)\\n(?:\\n *\\n)?";
/// The refusal of `rebase --abort` with nothing to abort: git 2.43 asks "No rebase in
/// progress?", git 2.56 states "no rebase in progress".
const NO_REBASE: &str = r"fatal: [Nn]o rebase in progress\??";

/// Tip of `feat` in the [`pushed`] layout (the commit the remote carries).
const F1: &str = "80e59b22996c679fad4d8ee0ded8572146177804";
/// First seven characters of [`F1`], the name suffix of an inert ref.
const F1_SHORT: &str = "80e59b2";
/// Tip of `feat` in the [`ahead`] layout (one commit past the remote).
const F2: &str = "418d6b4ab8d1c5a2b51abd90418c99b315215c54";

const GITHUB: &str = "- Forge: github";
const GITLAB: &str = "- Forge: gitlab";
const ARMED: &str = "refs/heads/backup/feat-pre-finalize";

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

fn ref_at(name: &str, target: &str) -> Step {
    Step::Ref {
        name: name.to_owned(),
        target: target.to_owned(),
    }
}

fn armed() -> Step {
    ref_at(ARMED, "HEAD")
}

fn base_with(pointers: &str, extra: &[(&str, &str)]) -> Step {
    let mut files = vec![
        ("README.md", "base\n".to_owned()),
        (MEMORY, memory(pointers, "")),
    ];
    files.extend(extra.iter().map(|(p, c)| (*p, (*c).to_owned())));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, c)| (*p, c.as_str())).collect();
    commit(&files)
}

/// `main` with one base commit, then `feat` one commit ahead of it, checked out.
fn feat(pointers: &str) -> Vec<Step> {
    vec![
        base_with(pointers, &[]),
        branch("feat"),
        checkout("feat"),
        commit(&[("b.txt", "1\n")]),
    ]
}

/// [`feat`] with `main` and `feat` pushed to the bare remote.
fn pushed(pointers: &str) -> Vec<Step> {
    let mut steps = feat(pointers);
    steps.push(origin(&["main", "feat"]));
    steps
}

/// [`pushed`] plus one local commit the remote lacks.
fn ahead(pointers: &str) -> Vec<Step> {
    let mut steps = pushed(pointers);
    steps.push(commit(&[("c.txt", "2\n")]));
    steps
}

/// `feat` with two commits, pushed, armed, and the remote trunk fetched.
fn series() -> Vec<Step> {
    let mut steps = feat("");
    steps.push(commit(&[("c.txt", "2\n")]));
    steps.push(origin(&["main", "feat"]));
    steps.push(armed());
    steps
}

fn gh(answers: Vec<Answer>) -> Step {
    let mut all = vec![Answer::gh_auth("octo")];
    all.extend(answers);
    forge_stub("gh", &all)
}

fn glab(answers: Vec<Answer>) -> Step {
    let mut all = vec![Answer::new(
        "auth status",
        "Logged in to gitlab.com as octo (token)\n",
        0,
    )];
    all.extend(answers);
    forge_stub("glab", &all)
}

fn pr(base: &str, draft: bool, state: &str) -> Answer {
    Answer::gh_pr_view(&format!(
        r#"{{"number":7,"baseRefName":"{base}","isDraft":{draft},"autoMergeRequest":null,"state":"{state}","url":"https://example.test/pr/7"}}"#
    ))
}

fn run_item(id: u32, event: &str, status: &str, conclusion: Option<&str>) -> String {
    let conclusion = conclusion.map_or("null".to_owned(), |c| format!("\"{c}\""));
    format!(
        r#"{{"databaseId":{id},"event":"{event}","status":"{status}","conclusion":{conclusion},"url":"https://example.test/run/{id}","workflowName":"ci","attempt":1}}"#
    )
}

fn runs(items: &[String]) -> Answer {
    Answer::gh_runs(&format!("[{}]", items.join(",")))
}

fn green_dispatch() -> String {
    run_item(11, "workflow_dispatch", "completed", Some("success"))
}

/// The stdout line the binary adds when a passed-through git command fails.
fn failing_git_line(slug: &str) -> Option<&'static str> {
    match slug {
        "reset-hard-fails" => Some("Error: git reset exited 128\n"),
        "rebase-abort-idle" => Some("Error: git rebase exited 128\n"),
        "add-path" => Some("Error: git add exited 128\n"),
        "push-lease-pin-unchecked" => Some("Error: git push exited 1\n"),
        _ => None,
    }
}

fn invocations(runs: &[(&str, &[&str])], mode: Mode, suffix: &str) -> Vec<Invocation> {
    runs.iter()
        .map(|(slug, args)| {
            let mut argv = vec!["--root", "{root}", "finalize"];
            argv.extend_from_slice(args);
            let git = args.first() == Some(&"git");
            // `finalize git` passes the rest of argv to git, so the runner's
            // trailing `--json` would reach git: put it before the git arguments.
            let json_git = git && mode == Mode::Json;
            if json_git {
                argv.insert(4, "--json");
            }
            let mode = if git { Mode::Text } else { mode };
            let invocation = Invocation::new(&format!("{slug}{suffix}"), &argv, mode);
            match failing_git_line(slug).filter(|_| !json_git) {
                Some(line) => invocation.diverging(Divergence::exit(
                    1,
                    line,
                    "adr_0029 C-2908: hex never exits 1 with empty stdout; Python inherits git's stdio and prints nothing",
                )),
                None => invocation,
            }
        })
        .collect()
}

fn probes() -> Vec<Probe> {
    vec![
        Probe::refs("refs"),
        Probe::log("log"),
        Probe::file("finalize-log", ".git/hex/finalize.log"),
    ]
}

/// A read-only scenario: every run in JSON and in text mode on one shared fixture.
fn read(name: &str, steps: Vec<Step>, runs: &[(&str, &[&str])]) -> Scenario {
    let json = invocations(runs, Mode::Json, "-json");
    let text = invocations(runs, Mode::Text, "-text");
    let paired = json
        .into_iter()
        .zip(text)
        .flat_map(|(j, t)| [j, t])
        .collect();
    Scenario::new(name, git(steps), paired)
}

/// Two per-side scenarios, `<name>-json` and `<name>-text`, each running `runs` in order.
fn mutate(name: &str, steps: &[Step], runs: &[(&str, &[&str])]) -> Vec<Scenario> {
    [(Mode::Json, "json"), (Mode::Text, "text")]
        .into_iter()
        .map(|(mode, suffix)| {
            Scenario::new(
                &format!("{name}-{suffix}"),
                git(steps.to_vec()),
                invocations(runs, mode, ""),
            )
            .per_side()
            .with_probes(probes())
            .with_timestamps()
        })
        .collect()
}

const PRE: &[&str] = &["preflight"];

fn preflight_ok() -> Vec<Scenario> {
    let mut develop = vec![
        base_with(GITHUB, &[]),
        branch("develop"),
        branch("feat"),
        checkout("feat"),
        commit(&[("b.txt", "1\n")]),
        origin(&["main", "develop", "feat"]),
    ];
    develop.push(gh(vec![pr("develop", false, "OPEN")]));
    let mut merged = develop.clone();
    merged.pop();
    merged.push(gh(vec![pr("develop", false, "MERGED")]));
    let mut gitlab = pushed(GITLAB);
    gitlab.push(glab(vec![Answer::new(
        "mr view",
        r#"{"iid":3,"target_branch":"main","draft":false,"state":"opened","web_url":"https://example.test/mr/3"}"#,
        0,
    )]));
    let mut unauth = pushed(GITHUB);
    unauth.push(forge_stub(
        "gh",
        &[Answer::new(
            "auth status",
            "Failed to log in to github.com account octo (keyring)\n",
            1,
        )],
    ));
    let mut github = pushed(GITHUB);
    github.push(gh(vec![pr("main", false, "OPEN")]));
    let mut inbox = pushed("");
    inbox.push(write(".agents/retro/inbox/x.json", "{}\n"));
    vec![
        read(
            "finalize-preflight-local-only",
            pushed(""),
            &[
                ("ok", PRE),
                ("target-arg", &["preflight", "--target", "main"]),
                ("remote-flag", &["preflight", "--remote", "origin"]),
            ],
        ),
        read(
            "finalize-preflight-usage",
            pushed(""),
            &[
                ("bad-remote", &["preflight", "--remote=-x"]),
                ("bad-target-dash", &["preflight", "--target=-x"]),
                ("bad-target-name", &["preflight", "--target", "a b"]),
            ],
        ),
        read(
            "finalize-preflight-forge",
            github,
            &[
                ("ok", PRE),
                ("target-agrees", &["preflight", "--target", "main"]),
            ],
        ),
        read("finalize-preflight-forge-unauth", unauth, &[("ok", PRE)]),
        read("finalize-preflight-gitlab", gitlab, &[("ok", PRE)]),
        read(
            "finalize-preflight-pr-base",
            develop,
            &[
                ("ok", PRE),
                ("target-agrees", &["preflight", "--target", "develop"]),
                ("target-contradicts-pr", &["preflight", "--target", "main"]),
            ],
        ),
        read("finalize-preflight-merged-pr", merged, &[("ok", PRE)]),
        read(
            "finalize-preflight-remote-branch-absent",
            {
                let mut steps = feat("");
                steps.push(origin(&["main"]));
                steps
            },
            &[("ok", PRE)],
        ),
        read("finalize-preflight-local-ahead", ahead(""), &[("ok", PRE)]),
        read("finalize-preflight-retro-inbox", inbox, &[("ok", PRE)]),
    ]
}

fn preflight_halts() -> Vec<Scenario> {
    let mut satellite =
        pushed("- Federation lead: `grim`; satellite key `arcana`, plan(s): `plan_a`, `plan_b`");
    satellite.push(commit(&[("c.txt", "2\n")]));
    let mut diverged = vec![
        base_with("", &[]),
        branch("alt"),
        checkout("alt"),
        commit(&[("b.txt", "0\n")]),
        commit(&[("b.txt", "1\n")]),
        checkout("main"),
        branch("feat"),
        checkout("feat"),
        commit(&[("b.txt", "1\n")]),
        origin(&["main", "feat"]),
    ];
    diverged.push(ref_at("refs/heads/feat", "alt"));
    let no_commits = vec![
        base_with("", &[]),
        branch("feat"),
        checkout("feat"),
        origin(&["main", "feat"]),
    ];
    let mut detached = feat("");
    detached.push(Step::DetachHead);
    vec![
        {
            let mut sc = read(
                "finalize-preflight-not-git",
                Vec::new(),
                &[("not-git", PRE)],
            );
            sc.spec = plain(Vec::new());
            let fix = "Fix:   run /hex-finalize from the worktree that has the branch checked out.";
            let reason = "adr_0029: finalize runs in any worktree that has the branch, so the Fix names no primary checkout";
            for inv in &mut sc.invocations {
                inv.divergence = Some(match inv.mode {
                    Mode::Json => Divergence::pointer("/halt/fix", fix.into(), reason),
                    Mode::Text => Divergence::exit(
                        1,
                        &format!(
                            "Error: `<FIXTURE>/repo` is not inside a git repository.\n{fix}\n"
                        ),
                        reason,
                    ),
                });
            }
            sc
        },
        read(
            "finalize-preflight-detached",
            detached,
            &[("detached", PRE)],
        ),
        read(
            "finalize-preflight-no-target",
            Vec::new(),
            &[("no-target", PRE)],
        ),
        read(
            "finalize-preflight-on-target",
            vec![base_with("", &[])],
            &[("on-target", PRE)],
        ),
        read(
            "finalize-preflight-no-commits",
            no_commits,
            &[("no-commits", PRE)],
        ),
        read(
            "finalize-preflight-satellite",
            satellite,
            &[("satellite", PRE)],
        ),
        read(
            "finalize-preflight-fetch-failed",
            feat(""),
            &[("no-remote", PRE)],
        ),
        read(
            "finalize-preflight-fetch-failed-remote-flag",
            pushed(""),
            &[("remote-missing", &["preflight", "--remote", "nope"])],
        ),
        read(
            "finalize-preflight-pin-not-ancestor",
            diverged,
            &[("pin-not-ancestor", PRE)],
        ),
    ]
}

fn preflight_dirty() -> Vec<Scenario> {
    let dirty_spec = |extra: Vec<Step>| {
        let mut steps = pushed("");
        steps.extend(extra);
        steps
    };
    let untracked = |n: usize| -> Vec<Step> {
        (0..n)
            .map(|i| write(&format!("stray{i}.txt"), "x\n"))
            .collect()
    };
    let plan = plan_text("executing", &[PipelineRow::new("P1", "a.rs")], &[]);
    let (plan_path, plan_body) = plan_file("plan_x", &plan);
    let folded_plan = format!("{plan}\nFolded: 2026-12-01\n");
    let with_plan = |plan_content: &str| {
        vec![
            base_with(
                "",
                &[
                    (plan_path.as_str(), plan_content),
                    (".agents/specs/spec.md", "spec\n"),
                ],
            ),
            branch("feat"),
            checkout("feat"),
            commit(&[("b.txt", "1\n")]),
            origin(&["main", "feat"]),
        ]
    };
    let mut fold = with_plan(&folded_plan);
    fold.extend([
        write(&plan_path, &format!("{folded_plan}edit\n")),
        write(".agents/specs/spec.md", "spec edited\n"),
    ]);
    let mut hex_plan = with_plan(&plan_body);
    hex_plan.push(write(&plan_path, &format!("{plan_body}edit\n")));
    let mut hex_two = with_plan(&plan_body);
    hex_two.extend([
        write(&plan_path, &format!("{plan_body}edit\n")),
        write(MEMORY, &memory("- Forge: none", "")),
    ]);
    let mut hex_only = pushed("");
    hex_only.push(write(MEMORY, &memory("- Forge: none", "")));
    let mut armed_dirty = dirty_spec(vec![armed()]);
    armed_dirty.extend(untracked(1));
    vec![
        read(
            "finalize-preflight-dirty-armed",
            armed_dirty,
            &[("dirty-armed", PRE)],
        ),
        read(
            "finalize-preflight-dirty-fold",
            fold,
            &[("dirty-fold", PRE)],
        ),
        read(
            "finalize-preflight-dirty-hex",
            hex_plan,
            &[("dirty-hex", PRE)],
        ),
        read(
            "finalize-preflight-dirty-hex-plan-and-memory",
            hex_two,
            &[("dirty-hex", PRE)],
        ),
        read(
            "finalize-preflight-dirty-hex-memory-only",
            hex_only,
            &[("dirty-hex", PRE)],
        ),
        read(
            "finalize-preflight-dirty",
            dirty_spec(untracked(1)),
            &[("dirty", PRE)],
        ),
        read(
            "finalize-preflight-dirty-many",
            dirty_spec(untracked(7)),
            &[("dirty-many", PRE)],
        ),
    ]
}

fn preflight() -> Vec<Scenario> {
    [preflight_ok(), preflight_halts(), preflight_dirty()].concat()
}

fn arm_and_inert() -> Vec<Scenario> {
    let mut out = Vec::new();
    out.extend(mutate(
        "finalize-arm",
        &pushed(""),
        &[
            ("arm", &["arm"]),
            ("arm-again", &["arm"]),
            ("inert", &["inert"]),
            ("inert-none", &["inert"]),
        ],
    ));
    out.extend(mutate(
        "finalize-arm-flags",
        &pushed(""),
        &[
            ("branch-main", &["arm", "--branch", "main"]),
            ("target", &["arm", "--target", "main", "--remote", "origin"]),
            (
                "missing-target",
                &["arm", "--branch", "feat", "--target", "nope"],
            ),
        ],
    ));
    out.extend(mutate(
        "finalize-arm-no-origin",
        &feat(""),
        &[("arm", &["arm"])],
    ));
    out.extend(mutate(
        "finalize-arm-usage",
        &pushed(""),
        &[
            ("bad-branch", &["arm", "--branch=-x"]),
            ("missing-branch", &["arm", "--branch=nope"]),
            ("bad-target", &["arm", "--target=-x"]),
            ("bad-remote", &["arm", "--remote=-x"]),
            ("inert-bad-branch", &["inert", "--branch=-x"]),
        ],
    ));
    let mut detached = feat("");
    detached.push(Step::DetachHead);
    out.extend(mutate(
        "finalize-arm-detached",
        &detached,
        &[("arm", &["arm"]), ("inert", &["inert"])],
    ));
    out.extend(mutate(
        "finalize-inert-cycle",
        &pushed(""),
        &[
            ("arm", &["arm"]),
            ("inert", &["inert"]),
            ("arm-again", &["arm"]),
            ("inert-repeat", &["inert"]),
            ("inert-none", &["inert"]),
        ],
    ));
    let mut collision = pushed("");
    collision.extend([
        armed(),
        ref_at(&format!("refs/heads/backup/feat-{F1_SHORT}"), "main"),
    ]);
    out.extend(mutate(
        "finalize-inert-collision",
        &collision,
        &[("inert", &["inert"])],
    ));
    let mut other = pushed("");
    other.push(ref_at("refs/heads/backup/main-pre-finalize", "main"));
    out.extend(mutate(
        "finalize-inert-branch-flag",
        &other,
        &[
            ("other-branch", &["inert", "--branch", "main"]),
            ("current-not-armed", &["inert"]),
        ],
    ));
    out
}

/// [`pushed`] and armed, so the branch is a published rewrite; `answers` stub the `gh` CLI.
fn published(pointers: &str, answers: Option<Vec<Answer>>) -> Vec<Step> {
    let mut steps = pushed(pointers);
    steps.push(armed());
    if let Some(answers) = answers {
        steps.push(gh(answers));
    }
    steps
}

/// [`published`] with the own runs `items` and an optional pull request answer.
fn with(pointers: &str, items: &[String], pr_answer: Option<Answer>) -> Vec<Step> {
    let mut answers = vec![runs(items)];
    answers.extend(pr_answer);
    published(pointers, Some(answers))
}

fn route_basic() -> Vec<Scenario> {
    let mut unpublished = ahead("");
    unpublished.push(armed());
    let mut detached = feat("");
    detached.push(Step::DetachHead);
    vec![
        read(
            "finalize-route-preflight",
            pushed(""),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-unpublished",
            unpublished,
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-no-remote",
            {
                let mut steps = feat("");
                steps.push(armed());
                steps
            },
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-detached",
            detached,
            &[("detached", &["route"])],
        ),
        read(
            "finalize-route-bad-remote",
            pushed(""),
            &[("bad-remote", &["route", "--remote=-x"])],
        ),
        read(
            "finalize-route-local-only",
            published("", None),
            &[
                ("route", &["route"]),
                ("gate-passed", &["route", "--gate-passed", F1]),
            ],
        ),
    ]
}

fn route_runs() -> Vec<Scenario> {
    let mut unknown = vec![Answer::new("run list", "", 1)];
    unknown.push(pr("main", false, "OPEN"));
    let mut gitlab = pushed(GITLAB);
    gitlab.extend([
        armed(),
        glab(vec![
            Answer::new(
                "api projects/:id/pipelines",
                &format!(
                    r#"[{{"id":5,"sha":"{F1}","source":"api","status":"success","web_url":"https://example.test/p/5"}},{{"id":6,"sha":"{F1}","source":"push","status":"failed","web_url":"https://example.test/p/6"}}]"#
                ),
                0,
            ),
            Answer::new(
                "mr view",
                r#"{"iid":3,"target_branch":"main","draft":true,"state":"opened","web_url":"https://example.test/mr/3"}"#,
                0,
            ),
        ]),
    ]);
    vec![
        read(
            "finalize-route-dispatch",
            with(GITHUB, &[], None),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-watch",
            with(
                GITHUB,
                &[run_item(11, "workflow_dispatch", "in_progress", None)],
                Some(pr("main", true, "OPEN")),
            ),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-watch-red",
            with(
                GITHUB,
                &[
                    green_dispatch(),
                    run_item(12, "workflow_dispatch", "completed", Some("failure")),
                ],
                Some(pr("main", true, "OPEN")),
            ),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-flip",
            with(GITHUB, &[green_dispatch()], Some(pr("main", true, "OPEN"))),
            &[
                ("route", &["route"]),
                ("gate-passed", &["route", "--gate-passed", F1]),
                ("gate-other", &["route", "--gate-passed", &"a".repeat(40)]),
            ],
        ),
        read(
            "finalize-route-flip-no-pr",
            with(GITHUB, &[green_dispatch()], None),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-flip-merged-pr",
            with(
                GITHUB,
                &[green_dispatch()],
                Some(pr("main", false, "MERGED")),
            ),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-post",
            with(GITHUB, &[green_dispatch()], Some(pr("main", false, "OPEN"))),
            &[("route", &["route"])],
        ),
        read(
            "finalize-route-unknown",
            published(GITHUB, Some(unknown)),
            &[("route", &["route"])],
        ),
        read("finalize-route-gitlab", gitlab, &[("route", &["route"])]),
    ]
}

fn route_suite() -> Vec<Scenario> {
    let row = ["route", "--full-suite", "ci"];
    let job = ["route", "--full-suite", "ci:build"];
    vec![
        read(
            "finalize-route-suite-absent",
            with(GITHUB, &[green_dispatch()], Some(pr("main", false, "OPEN"))),
            &[("route", &row)],
        ),
        read(
            "finalize-route-suite-green",
            with(
                GITHUB,
                &[
                    green_dispatch(),
                    run_item(13, "push", "completed", Some("success")),
                ],
                Some(pr("main", false, "OPEN")),
            ),
            &[("route", &row)],
        ),
        read(
            "finalize-route-suite-pointer",
            with(
                "- Forge: github\n- Full suite: `ci`",
                &[
                    green_dispatch(),
                    run_item(13, "push", "completed", Some("failure")),
                ],
                Some(pr("main", false, "OPEN")),
            ),
            &[
                ("route", &["route"]),
                ("flag-wins", &["route", "--full-suite", "other"]),
            ],
        ),
        read(
            "finalize-route-suite-job",
            {
                let mut steps = pushed(GITHUB);
                steps.extend([
                armed(),
                gh(vec![
                    runs(&[
                        green_dispatch(),
                        run_item(13, "push", "completed", Some("success")),
                    ]),
                    Answer::gh_jobs(
                        r#"{"jobs":[{"name":"build","status":"completed","conclusion":"success"}]}"#,
                    ),
                    pr("main", false, "OPEN"),
                ]),
            ]);
                steps
            },
            &[
                ("job-green", &job),
                ("job-missing", &["route", "--full-suite", "ci:other"]),
            ],
        ),
    ]
}

fn route() -> Vec<Scenario> {
    [route_basic(), route_runs(), route_suite()].concat()
}

fn recompose_ok() -> Vec<Scenario> {
    let mut out = Vec::new();
    let conflict = vec![
        base_with("", &[]),
        branch("feat"),
        checkout("feat"),
        commit(&[("b.txt", "1\n")]),
        checkout("main"),
        commit(&[("b.txt", "2\n")]),
        origin(&["main", "feat"]),
        checkout("feat"),
        armed(),
    ];
    out.extend(mutate(
        "finalize-recompose-reset",
        &series(),
        &[("reset", &["recompose", "reset", "--onto", "origin/main"])],
    ));
    out.extend(mutate(
        "finalize-recompose-rebase",
        &series(),
        &[(
            "rebase",
            &[
                "recompose",
                "rebase",
                "--onto",
                "origin/main",
                "--merge-base",
                "main",
            ],
        )],
    ));
    out.extend(mutate(
        "finalize-recompose-conflict",
        &conflict,
        &[
            (
                "rebase",
                &[
                    "recompose",
                    "rebase",
                    "--onto",
                    "origin/main",
                    "--merge-base",
                    "main~1",
                ],
            ),
            ("preflight-mid-rebase", &["preflight"]),
            ("route-mid-rebase", &["route"]),
            (
                "verify-mid-rebase",
                &["verify-series", "--target", "origin/main"],
            ),
            ("arm-mid-rebase", &["arm"]),
            ("abort", &["git", "rebase", "--abort"]),
        ],
    ));
    out
}

fn recompose_halts() -> Vec<Scenario> {
    let mut out = Vec::new();
    let mut detached = feat("");
    detached.push(Step::DetachHead);
    out.extend(mutate(
        "finalize-recompose-git-failed",
        &series(),
        &[("reset", &["recompose", "reset", "--onto", "nosuchrev"])],
    ));
    out.extend(mutate(
        "finalize-recompose-not-armed",
        &pushed(""),
        &[
            ("reset", &["recompose", "reset", "--onto", "origin/main"]),
            (
                "rebase",
                &[
                    "recompose",
                    "rebase",
                    "--onto",
                    "origin/main",
                    "--merge-base",
                    "main",
                ],
            ),
        ],
    ));
    out.extend(mutate(
        "finalize-recompose-detached",
        &detached,
        &[("reset", &["recompose", "reset", "--onto", "main"])],
    ));
    out.extend(mutate(
        "finalize-recompose-usage",
        &series(),
        &[
            (
                "rebase-no-merge-base",
                &["recompose", "rebase", "--onto", "main"],
            ),
            ("onto-dash", &["recompose", "reset", "--onto=-x"]),
            (
                "merge-base-dash",
                &["recompose", "rebase", "--onto", "main", "--merge-base=-x"],
            ),
            (
                "merge-base-empty",
                &["recompose", "rebase", "--onto", "main", "--merge-base="],
            ),
        ],
    ));
    out
}

fn recompose() -> Vec<Scenario> {
    [recompose_ok(), recompose_halts()].concat()
}

fn verify_chain() -> Vec<Scenario> {
    let mut out = Vec::new();
    let reset: &[&str] = &["recompose", "reset", "--onto", "origin/main"];
    let add: &[&str] = &["git", "add", "-A"];
    let verify: &[&str] = &["verify-series", "--target", "origin/main"];
    out.extend(mutate(
        "finalize-verify-ok",
        &series(),
        &[
            ("reset", reset),
            ("add", add),
            ("commit", &["git", "commit", "-q", "-m", "feat: squashed"]),
            ("verify", verify),
            ("verify-default-target", &["verify-series"]),
            (
                "verify-tree",
                &[
                    "verify-series",
                    "--tree",
                    "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
                ],
            ),
            ("inert", &["inert"]),
            ("verify-after-inert", verify),
        ],
    ));
    out.extend(mutate(
        "finalize-verify-fixup",
        &series(),
        &[
            ("reset", reset),
            ("add", add),
            (
                "commit",
                &["git", "commit", "-q", "-m", "fixup! feat: squashed"],
            ),
            ("verify", verify),
        ],
    ));
    out.extend(mutate(
        "finalize-verify-author",
        &series(),
        &[
            ("reset", reset),
            ("add", add),
            (
                "commit",
                &[
                    "git",
                    "commit",
                    "-q",
                    "-m",
                    "feat: squashed\n\nCo-authored-by: Eve <eve@example.test>",
                    "--author",
                    "Mallory <mallory@example.test>",
                ],
            ),
            ("verify", verify),
        ],
    ));
    out.extend(mutate(
        "finalize-verify-diff",
        &series(),
        &[
            ("reset", reset),
            ("add", add),
            (
                "commit",
                &["git", "commit", "-q", "-m", "feat: partial", "b.txt"],
            ),
            ("verify", verify),
        ],
    ));
    out
}

fn verify_halts() -> Vec<Scenario> {
    let mut out = Vec::new();
    let verify: &[&str] = &["verify-series", "--target", "origin/main"];
    let mut detached = pushed("");
    detached.push(Step::DetachHead);
    out.extend(mutate(
        "finalize-verify-not-armed",
        &pushed(""),
        &[("verify", verify)],
    ));
    out.extend(mutate(
        "finalize-verify-detached",
        &detached,
        &[("verify", verify)],
    ));
    out.extend(mutate(
        "finalize-verify-usage",
        &series(),
        &[
            ("bad-tree", &["verify-series", "--tree", "xyz"]),
            ("target-dash", &["verify-series", "--target=-x"]),
            (
                "target-missing",
                &["verify-series", "--target", "nosuchrev"],
            ),
        ],
    ));
    out.extend(mutate(
        "finalize-verify-no-target",
        &feat(""),
        &[("verify", &["verify-series"])],
    ));
    out
}

fn verify() -> Vec<Scenario> {
    [verify_chain(), verify_halts()].concat()
}

fn forge_verbs() -> Vec<Scenario> {
    let mut github = pushed(GITHUB);
    github.push(gh(vec![
        pr("main", false, "OPEN"),
        Answer::new(
            "api repos/{owner}/{repo}/rules",
            r#"[{"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"ci / test"}]}}]"#,
            0,
        ),
        Answer::gh_api(
            r#"{"allow_squash_merge":true,"allow_merge_commit":false,"allow_rebase_merge":true}"#,
        ),
    ]));
    let mut bare = pushed(GITHUB);
    bare.push(gh(Vec::new()));
    let mut gitlab = pushed(GITLAB);
    gitlab.push(glab(vec![
        Answer::new(
            "mr view",
            r#"{"iid":3,"target_branch":"main","draft":false,"state":"opened","web_url":"https://example.test/mr/3"}"#,
            0,
        ),
        Answer::new("api projects/:id/protected_branches", r#"[{"name":"main"}]"#, 0),
        Answer::new(
            "api projects/:id",
            r#"{"only_allow_merge_if_pipeline_succeeds":true,"merge_method":"ff"}"#,
            0,
        ),
    ]));
    let mut unauth = pushed(GITHUB);
    unauth.push(forge_stub(
        "gh",
        &[Answer::new(
            "auth status",
            "Failed to log in to github.com account octo (keyring)\n",
            1,
        )],
    ));
    let mut detached = pushed(GITHUB);
    detached.extend([Step::DetachHead, gh(Vec::new())]);
    let both: &[(&str, &[&str])] = &[("forge", &["forge"]), ("reads", &["forge", "--reads"])];
    vec![
        read("finalize-forge-none", pushed(""), both),
        read("finalize-forge-github", github, both),
        read("finalize-forge-github-no-reads", bare, both),
        read("finalize-forge-gitlab", gitlab, both),
        read("finalize-forge-unauth", unauth, both),
        read("finalize-forge-detached", detached, both),
    ]
}

fn pass_local() -> Vec<Scenario> {
    let mut out = Vec::new();
    let mut dirty = pushed("");
    dirty.push(write("c.txt", "2\n"));
    out.extend(
        mutate(
            "finalize-git-local",
            &dirty,
            &[
                ("add", &["git", "add", "-A"]),
                ("commit", &["git", "commit", "-q", "-m", "feat: c"]),
                ("reset-soft", &["git", "reset", "--soft", "HEAD~1"]),
                ("reset-hard-fails", &["git", "reset", "--hard", "nosuchrev"]),
                (
                    "commit-again",
                    &["git", "--", "commit", "-q", "-m", "feat: c again"],
                ),
                (
                    "rebase",
                    &["git", "rebase", "--onto", "origin/main", "HEAD~1"],
                ),
                ("rebase-abort-idle", &["git", "rebase", "--abort"]),
                ("add-path", &["git", "add", "--", "-odd"]),
                (
                    "commit-json",
                    &[
                        "git",
                        "--json",
                        "commit",
                        "-q",
                        "--allow-empty",
                        "-m",
                        "empty",
                    ],
                ),
                ("reset-json", &["git", "--json", "reset", "-q", "HEAD~1"]),
                ("refused-json", &["git", "--json", "merge", "main"]),
            ],
        )
        .into_iter()
        .map(|sc| {
            sc.with_masks(vec![
                Mask::Regex(REBASE_PROGRESS.to_owned()),
                Mask::Regex(NO_REBASE.to_owned()),
            ])
        }),
    );
    out.push(
        Scenario::new(
            "finalize-git-json-swallowed",
            git(pushed("")),
            vec![
                Invocation::new(
                    "add",
                    &["--root", "{root}", "finalize", "git", "add", "-A"],
                    Mode::Json,
                ),
                // The same argv as the JSON call after the runner appends `--json`, compared as bytes.
                Invocation::new(
                    "add-text",
                    &["--root", "{root}", "finalize", "git", "add", "-A", "--json"],
                    Mode::Text,
                ),
            ],
        )
        .per_side()
        .with_probes(probes())
        .with_timestamps(),
    );
    out
}

fn pass_push() -> Vec<Scenario> {
    let mut out = Vec::new();
    let lease = format!("--force-with-lease=feat:{F1}");
    let spec_ok = format!("{F2}:refs/heads/feat");
    let lease_empty = "--force-with-lease=feat:";
    let mut fresh = feat("");
    fresh.push(origin(&["main"]));
    out.extend(mutate(
        "finalize-git-push",
        &ahead(""),
        &[
            ("push", &["git", "push", &lease, "origin", &spec_ok]),
            ("push-again", &["git", "push", &lease, "origin", &spec_ok]),
        ],
    ));
    out.extend(mutate(
        "finalize-git-push-new-branch",
        &fresh,
        &[(
            "push",
            &[
                "git",
                "push",
                lease_empty,
                "origin",
                &format!("{F1}:refs/heads/feat"),
            ],
        )],
    ));
    out
}

fn pass_refused() -> Vec<Scenario> {
    let mut out = Vec::new();
    let lease = format!("--force-with-lease=feat:{F1}");
    let spec_ok = format!("{F2}:refs/heads/feat");
    let lease_bad = "--force-with-lease=feat:xyz";
    let lease_other = format!("--force-with-lease=other:{F1}");
    out.extend(mutate(
        "finalize-git-refused",
        &ahead(""),
        &[
            ("no-subcommand", &["git"]),
            ("merge", &["git", "merge", "main"]),
            ("fetch", &["git", "fetch", "origin"]),
            (
                "push-force",
                &["git", "push", "--force", "origin", &spec_ok],
            ),
            ("push-f", &["git", "push", "-f", "origin", &spec_ok]),
            (
                "push-unpinned",
                &["git", "push", "--force-with-lease", "origin", &spec_ok],
            ),
            (
                "push-all",
                &["git", "push", "--all", &lease, "origin", &spec_ok],
            ),
            (
                "push-mirror",
                &["git", "push", "--mirror", &lease, "origin"],
            ),
            ("push-tags", &["git", "push", "--tags", &lease, "origin"]),
            (
                "push-delete",
                &["git", "push", "--delete", &lease, "origin", "feat"],
            ),
            (
                "push-includes",
                &[
                    "git",
                    "push",
                    "--force-if-includes",
                    &lease,
                    "origin",
                    &spec_ok,
                ],
            ),
            (
                "push-other-option",
                &["git", "push", "--no-verify", &lease, "origin", &spec_ok],
            ),
            ("push-no-lease", &["git", "push", "origin", &spec_ok]),
            (
                "push-two-leases",
                &["git", "push", &lease, &lease, "origin", &spec_ok],
            ),
            (
                "push-bad-lease",
                &["git", "push", lease_bad, "origin", &spec_ok],
            ),
            ("push-one-argument", &["git", "push", &lease, "origin"]),
            (
                "push-unknown-remote",
                &["git", "push", &lease, "elsewhere", &spec_ok],
            ),
            (
                "push-bad-refspec",
                &["git", "push", &lease, "origin", "feat:refs/heads/feat"],
            ),
            (
                "push-branches-differ",
                &["git", "push", &lease_other, "origin", &spec_ok],
            ),
        ],
    ));
    out
}

/// Refusals that need the local tip, the pin and a second branch name.
fn pass_refused_tip() -> Vec<Scenario> {
    let pin = "b".repeat(40);
    let lease = format!("--force-with-lease=feat:{F1}");
    let spec_ok = format!("{F2}:refs/heads/feat");
    let spec_bad_sha = format!("{}:refs/heads/feat", "a".repeat(40));
    let spec_other = format!("{F2}:refs/heads/other");
    let spec_trunk = format!("{F2}:refs/heads/main");
    let lease_other = format!("--force-with-lease=other:{F1}");
    let lease_pin = format!("--force-with-lease=feat:{pin}");
    let lease_empty = "--force-with-lease=feat:";
    mutate(
        "finalize-git-refused-tip",
        &ahead(""),
        &[
            (
                "push-trunk",
                &[
                    "git",
                    "push",
                    "--force-with-lease=main:",
                    "origin",
                    &spec_trunk,
                ],
            ),
            (
                "push-not-current",
                &["git", "push", &lease_other, "origin", &spec_other],
            ),
            (
                "push-wrong-sha",
                &["git", "push", &lease, "origin", &spec_bad_sha],
            ),
            (
                "push-empty-pin-remote-has-branch",
                &["git", "push", lease_empty, "origin", &spec_ok],
            ),
            (
                "push-lease-pin-unchecked",
                &["git", "push", &lease_pin, "origin", &spec_ok],
            ),
        ],
    )
}

fn pass_refused_options() -> Vec<Scenario> {
    mutate(
        "finalize-git-refused-options",
        &ahead(""),
        &[
            ("add-bad-option", &["git", "add", "--chmod=+x", "b.txt"]),
            (
                "reset-two-modes",
                &["git", "reset", "--soft", "--hard", "HEAD"],
            ),
            ("reset-bad-option", &["git", "reset", "--merge", "HEAD"]),
            ("reset-pathspec", &["git", "reset", "HEAD", "b.txt"]),
            ("rebase-bad-option", &["git", "rebase", "-i", "main"]),
            (
                "rebase-onto-dash",
                &["git", "rebase", "--onto", "-x", "main"],
            ),
            ("rebase-onto-missing", &["git", "rebase", "--onto"]),
            ("rebase-onto-empty", &["git", "rebase", "--onto=", "main"]),
            ("rebase-three", &["git", "rebase", "a", "b", "c"]),
            (
                "rebase-abort-with-rev",
                &["git", "rebase", "--abort", "main"],
            ),
        ],
    )
}

fn pass_through() -> Vec<Scenario> {
    [
        pass_local(),
        pass_push(),
        pass_refused(),
        pass_refused_tip(),
        pass_refused_options(),
    ]
    .concat()
}

/// Every `finalize` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        preflight(),
        arm_and_inert(),
        route(),
        recompose(),
        verify(),
        forge_verbs(),
        pass_through(),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::Fixture;

    /// A not-git scenario is a plain directory; the others are repositories.
    fn fix(sc: &Scenario) -> Fixture {
        Fixture::build(&sc.spec).unwrap_or_else(|e| panic!("{}: fixture: {e}", sc.name))
    }

    #[test]
    fn names_are_unique_slugs() {
        let mut seen = BTreeSet::new();
        for sc in all() {
            assert!(seen.insert(sc.name.clone()), "duplicate {}", sc.name);
            for inv in &sc.invocations {
                let name = format!("{}/{}", sc.name, inv.name);
                assert!(
                    !inv.name.is_empty()
                        && inv
                            .name
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn the_pinned_shas_name_the_fixture_commits() {
        let by_name = |name: &str| all().into_iter().find(|s| s.name == name).expect(name);
        let ahead = fix(&by_name("finalize-git-push-json"));
        let got = (
            ahead.git(&["rev-parse", "HEAD"]).unwrap(),
            ahead.git(&["rev-parse", "HEAD~1"]).unwrap(),
            ahead.git(&["rev-parse", "--short", "HEAD~1"]).unwrap(),
        );
        assert_eq!(got, (F2.to_owned(), F1.to_owned(), F1_SHORT.to_owned()));
    }
}
