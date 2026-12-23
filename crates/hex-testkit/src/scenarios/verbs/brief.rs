//! The `brief` scenario catalogue: `brief`, `next` (batch and `--driver`) and
//! `config resolve --announce`. `brief` prepares a first step's worktree, so a
//! scenario that can write runs one fixture per side. A fixture's `hex.md`
//! caps the width at 1, which pins the build-job share and the batch cut on any
//! host; the machine facts of a width answer are masked.

use serde_json::json;

use crate::fixture::{FixtureSpec, Step};
use crate::scenarios::verbs::common::{PLANS, WORKTREES_HOME, commit_files, plan_file};
use crate::scenarios::{
    Divergence, Implementation, Invocation, MEMORY, Mask, Mode, Probe, Scenario, git,
};

const PLAN: &str = ".agents/plans/p.md";
const WT: &str = ".agents/worktrees";

/// The installed driver script, byte for byte.
const DRIVER_JS: &str = include_str!("../../../../../hex/hex-core/workflows/drive.js");

// --- plan builder -------------------------------------------------------------

/// One pipeline row and its step lines.
#[derive(Clone)]
struct Pipe {
    id: &'static str,
    dir: &'static str,
    after: &'static str,
    marks: &'static str,
    status: &'static str,
    steps: usize,
    stem: &'static str,
    ext: &'static str,
}

impl Pipe {
    fn new(id: &'static str, dir: &'static str, steps: usize) -> Self {
        Self {
            id,
            dir,
            after: "",
            marks: "",
            status: "pending",
            steps,
            stem: "x",
            ext: "rs",
        }
    }

    fn after(mut self, deps: &'static str) -> Self {
        self.after = deps;
        self
    }

    fn hard(mut self) -> Self {
        self.marks = "hard";
        self
    }

    fn status(mut self, status: &'static str) -> Self {
        self.status = status;
        self
    }

    fn files(mut self, stem: &'static str, ext: &'static str) -> Self {
        self.stem = stem;
        self.ext = ext;
        self
    }

    fn file(&self, n: usize) -> String {
        format!("{}{}{n}.{}", self.dir, self.stem, self.ext)
    }
}

/// A plan with a status block, contracts, a pipeline table and step lines.
#[derive(Clone)]
struct Plan {
    pipes: Vec<Pipe>,
    wave: bool,
    federated: bool,
    crit: Vec<&'static str>,
    feature: Option<&'static str>,
}

impl Plan {
    fn new(pipes: Vec<Pipe>) -> Self {
        let crit = pipes.first().map(|p| p.id).into_iter().collect();
        Self {
            pipes,
            wave: false,
            federated: false,
            crit,
            feature: None,
        }
    }

    fn wave(mut self) -> Self {
        self.wave = true;
        self
    }

    fn federated(mut self) -> Self {
        self.federated = true;
        self
    }

    fn crit(mut self, ids: &[&'static str]) -> Self {
        self.crit = ids.to_vec();
        self
    }

    fn feature(mut self, branch: &'static str) -> Self {
        self.feature = Some(branch);
        self
    }

    fn text(&self) -> String {
        let repo = if self.federated { " Repo |" } else { "" };
        let rule = if self.federated { "---|" } else { "" };
        let feature = self
            .feature
            .map_or(String::new(), |b| format!("- Feature-branch: {b}\n"));
        let mut out = format!(
            "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n{feature}- Next: /hex-execute p.md\n- Updated: 2026-12-01\n\n\
## Contracts\n\n- **C-001** The verb prints one line.\n  - Exit 0 on success.\n\n| ID | Scenario |\n|----|----------|\n| S-001 | A refusal exits 1. |\n\n\
## Pipelines\n\n| Pipeline |{repo} Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|{rule}---|---|---|---|---|---|\n"
        );
        let rows = self.pipes.iter().map(|p| {
            let cell = if p.after.is_empty() { "—" } else { p.after };
            let repo = if self.federated { " `.` |" } else { "" };
            let wave = if p.after.is_empty() { 1 } else { 2 };
            format!(
                "| {} |{repo} [Covers C-001, S-001] | `{}` | {wave} | {cell} | {} | {} |\n",
                p.id, p.dir, p.marks, p.status
            )
        });
        out.extend(rows);
        out.push_str("\n**Critical path:** ");
        out.push_str(&self.crit.join(" → "));
        out.push('\n');
        if self.wave {
            out.push_str(
                "\n### Contract wave\n\n- [ ] **Stubs:** public surface\n  - Files: `wave.rs`\n  - Covers: C-001\n\nCheck: `cargo check`\n",
            );
        }
        out.push_str("\n### Pipeline steps\n\n");
        let steps = self.pipes.iter().flat_map(|p| {
            (1..=p.steps).map(move |n| {
                format!(
                    "- [ ] **Step {}.{n}:** work {n}\n  - Files: `{}`\n  - Covers: C-001, S-001\n",
                    p.id,
                    p.file(n)
                )
            })
        });
        out.extend(steps);
        out
    }
}

/// `p1` with `steps` steps over `a/`, then `p2` over `b/` after it.
fn two(steps: usize) -> Plan {
    Plan::new(vec![
        Pipe::new("P1", "a/", steps),
        Pipe::new("P2", "b/", steps).after("P1"),
    ])
}

// --- fixtures -----------------------------------------------------------------

/// A `hex.md` with `extra` pointer bullets and `yaml` preferences.
fn hex_md(extra: &str, yaml: &str) -> String {
    format!(
        "# hex\n\n## Pointers\n\n- Plans: `.agents/plans/`\n{extra}\n## Preferences\n\n```yaml\n{yaml}\n```\n"
    )
}

/// The width cap that pins the batch cut and the job share on any host.
fn capped() -> String {
    hex_md("", "limits:\n  max-workers: 1")
}

/// `plan` on `main` with a Rust package under `a/`, the width cap, then `extra` steps.
fn spec(plan: &Plan, extra: Vec<Vec<Step>>) -> FixtureSpec {
    spec_with(&plan.text(), Some(capped()), &[], extra)
}

fn spec_with(
    plan: &str,
    memory: Option<String>,
    files: &[(&str, &str)],
    extra: Vec<Vec<Step>>,
) -> FixtureSpec {
    let mut committed = vec![
        plan_file("p", plan),
        (
            "a/Cargo.toml".to_owned(),
            "[package]\nname = \"alpha\"\n".to_owned(),
        ),
    ];
    committed.extend(
        files
            .iter()
            .map(|(p, c)| ((*p).to_owned(), (*c).to_owned())),
    );
    if let Some(memory) = memory {
        committed.push((MEMORY.to_owned(), memory));
    }
    let mut steps = vec![commit_files(&committed)];
    steps.extend(extra.into_iter().flatten());
    git(steps)
}

fn step(step: Step) -> Vec<Step> {
    vec![step]
}

fn checkout(rev: &str) -> Vec<Step> {
    step(Step::Checkout {
        rev: rev.to_owned(),
    })
}

fn branch(name: &str) -> Vec<Step> {
    step(Step::Branch {
        name: name.to_owned(),
        at: None,
    })
}

/// A commit carrying `Hex-Step: <id>` and no plan, as hex 0.7.2 wrote it: it
/// counts because only `p`'s pipeline branches hold it.
fn work(id: &str, file: &str) -> Vec<Step> {
    step(Step::Commit {
        message: format!("feat: work\n\nHex-Step: {id}"),
        files: vec![(file.to_owned(), "x\n".to_owned())],
    })
}

/// Branch `name` off `main` with a `Hex-Step` commit of `file`, `main` checked out again.
fn branch_with(name: &str, id: &str, file: &str) -> Vec<Step> {
    [
        branch(name),
        checkout(name),
        work(id, file),
        checkout("main"),
    ]
    .concat()
}

/// A worktree `dir` below the worktrees home on a new branch `name`, at `main`'s head.
fn wt(dir: &str, name: &str) -> Vec<Step> {
    step(Step::Worktree {
        path: format!("{WORKTREES_HOME}/{dir}"),
        branch: Some(name.to_owned()),
        lock: false,
        prunable: false,
    })
}

/// `P1`'s branch holding `P1.1`, its worktree registered but still at `main`'s head.
fn p1_started() -> Vec<Vec<Step>> {
    vec![
        branch_with("tmp", "P1.1", "a/x1.rs"),
        wt("p1", "hex/p--p1"),
        step(Step::Ref {
            name: "refs/heads/hex/p--p1".to_owned(),
            target: "tmp".to_owned(),
        }),
    ]
}

// --- invocations --------------------------------------------------------------

/// A JSON and a text call named `<slug>-json` and `<slug>-text` after `--root {root}`.
fn both(slug: &str, rest: &[&str]) -> Vec<Invocation> {
    [("json", Mode::Json), ("text", Mode::Text)]
        .map(|(suffix, mode)| {
            let argv: Vec<&str> = ["--root", "{root}"]
                .into_iter()
                .chain(rest.iter().copied())
                .collect();
            Invocation::new(&format!("{slug}-{suffix}"), &argv, mode)
        })
        .into()
}

fn brief(slug: &str, step: &str) -> Vec<Invocation> {
    both(slug, &["brief", PLAN, step])
}

fn next(slug: &str) -> Vec<Invocation> {
    both(slug, &["next", PLAN])
}

fn driver(slug: &str) -> Vec<Invocation> {
    both(slug, &["next", PLAN, "--driver"])
}

const READER_REASON: &str = "adr_0029 allows declared divergences; adr_0032 C-3204: config vocabulary 7 makes the binary report reader 7 where Python reports 6";

/// `config resolve --announce`.
fn announce(slug: &str, plan: bool) -> Vec<Invocation> {
    if plan {
        reader_declared(both(
            slug,
            &["config", "resolve", "--announce", "--plan", PLAN],
        ))
    } else {
        reader_declared(both(slug, &["config", "resolve", "--announce"]))
    }
}

/// Declares that the JSON call reports the config's vocabulary reader as 7.
fn reader_declared(mut calls: Vec<Invocation>) -> Vec<Invocation> {
    for call in calls.iter_mut().filter(|c| c.mode == Mode::Json) {
        call.divergence = Some(Divergence::pointer(
            "/config/vocabulary/reader",
            json!(7),
            READER_REASON,
        ));
    }
    calls
}

/// A setup run of `agents render` into the project's agent directory, through the binary.
fn render_agents() -> Invocation {
    Invocation::new(
        "seed-agents",
        &[
            "--root",
            "{root}",
            "agents",
            "render",
            "--out",
            "{root}/.claude/agents",
        ],
        Mode::Json,
    )
    .as_setup(Implementation::Binary)
}

/// The facts of a width answer that vary by host, under every place it appears.
fn machine() -> Vec<Mask> {
    let mut masks = Vec::new();
    for prefix in ["/width", "/next/width"] {
        for key in ["cores", "ram_gb", "disk_free_gb", "disk_path", "wsl"] {
            masks.push(Mask::Pointer(format!("{prefix}/inputs/{key}")));
        }
        for key in ["cores", "ram", "disk"] {
            masks.push(Mask::Pointer(format!("{prefix}/bounds/{key}")));
        }
        masks.push(Mask::Pointer(format!("{prefix}/bound_by")));
        masks.push(Mask::Pointer(format!("{prefix}/unknown")));
    }
    masks.push(Mask::Pointer("/bound_by".to_owned()));
    masks.push(Mask::Regex(r"\(bound by [^)]*\)".to_owned()));
    masks.push(Mask::Regex(r#""bound_by": \[[^\]]*\]"#.to_owned()));
    masks
}

/// A scenario with the machine masks; one fixture per side when it can write.
fn scenario(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>, writes: bool) -> Scenario {
    let made = Scenario::new(name, spec, invocations).with_masks(machine());
    if writes {
        made.per_side()
            .with_probes(vec![Probe::refs("refs"), Probe::dir("worktrees", WT)])
    } else {
        made
    }
}

/// Every `brief`, `next` and announce scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        brief_steps(),
        brief_go_paths(),
        brief_refusals(),
        brief_roles(),
        next_scenarios(),
        announce_config(),
        announce_scenarios(),
    ]
    .concat()
}

// --- brief --------------------------------------------------------------------

fn brief_steps() -> Vec<Scenario> {
    let wave = two(2).wave();
    let py = Plan::new(vec![Pipe::new("P1", "py/", 1).files("test_", "py")]);
    let go = Plan::new(vec![Pipe::new("P1", "go/", 1).files("x", "go")]);
    let merged = Plan::new(vec![
        Pipe::new("P1", "a/", 1).status("merged"),
        Pipe::new("P2", "b/", 1).after("P1"),
    ]);
    let hubbed = hex_md(
        "- Hub files: `docs/index.md`, `INDEX.md`\n- Build jobs: 8\n",
        "limits:\n  max-workers: 1",
    );
    let mut calls = brief("first", "P1.1");
    calls.extend(brief("first-again", "P1.1"));
    vec![
        scenario(
            "brief-first-step-creates-worktree",
            spec(&two(2), vec![]),
            calls,
            true,
        ),
        scenario(
            "brief-later-step",
            spec(&two(2), p1_started()),
            brief("p1-2", "P1.2"),
            false,
        ),
        scenario(
            "brief-later-step-worktree-missing",
            spec(&two(2), vec![branch_with("hex/p--p1", "P1.1", "a/x1.rs")]),
            brief("p1-2", "P1.2"),
            true,
        ),
        scenario(
            "brief-contract-wave-step",
            spec(&wave, vec![]),
            [brief("wave", "wave"), brief("wave-again", "wave")].concat(),
            true,
        ),
        scenario(
            "brief-first-step-after-wave",
            spec(&wave, vec![branch_with("hex/p--wave", "wave", "wave.rs")]),
            brief("p1-1", "P1.1"),
            true,
        ),
        scenario(
            "brief-first-step-after-merged-dependency",
            spec(&merged, vec![]),
            brief("p2-1", "P2.1"),
            true,
        ),
        scenario(
            "brief-already-committed",
            spec(&two(2), vec![branch_with("hex/p--p1", "P1.1", "a/x1.rs")]),
            brief("p1-1", "P1.1"),
            false,
        ),
        scenario(
            "brief-hub-and-build-jobs",
            spec_with(&two(1).text(), Some(hubbed), &[], vec![]),
            brief("p1-1", "P1.1"),
            true,
        ),
        scenario(
            "brief-test-command-python",
            spec_with(
                &py.text(),
                Some(capped()),
                &[("pyproject.toml", "[project]\nname = \"x\"\n")],
                vec![],
            ),
            brief("p1-1", "P1.1"),
            true,
        ),
        scenario(
            "brief-test-command-go",
            spec_with(
                &go.text(),
                Some(capped()),
                &[("go.mod", "module x\n")],
                vec![],
            ),
            brief("p1-1", "P1.1"),
            true,
        ),
        scenario(
            "brief-no-config-file",
            spec_with(&two(1).text(), None, &[], vec![]),
            brief("p1-1", "P1.1"),
            true,
        ),
    ]
}

/// The Go test command takes `PurePath(f).parent` of the declared files: `.` and doubled slashes drop.
fn brief_go_paths() -> Vec<Scenario> {
    let plan = Plan::new(vec![Pipe::new("P1", "./go//sub/", 1).files("x", "go")]);
    vec![scenario(
        "brief-test-command-go-dot-and-double-slash",
        spec_with(
            &plan.text(),
            Some(capped()),
            &[("go.mod", "module x\n")],
            vec![],
        ),
        brief("p1-1", "P1.1"),
        true,
    )]
}

fn brief_refusals() -> Vec<Scenario> {
    let failed = Plan::new(vec![
        Pipe::new("P1", "a/", 1).status("failed"),
        Pipe::new("P2", "b/", 1).after("P1"),
    ]);
    let no_table = "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: x\n- Updated: 2026-12-01\n\nno table here\n";
    let cycle = Plan::new(vec![
        Pipe::new("P1", "a/", 1).after("P2"),
        Pipe::new("P2", "b/", 1).after("P1"),
    ]);
    // `P2` has a worktree and its first step, but not `P1`'s commits.
    let behind = vec![
        branch_with("hex/p--p1", "P1.1", "a/x1.rs"),
        branch_with("tmp", "P2.1", "b/x1.rs"),
        wt("p2", "hex/p--p2"),
        step(Step::Ref {
            name: "refs/heads/hex/p--p2".to_owned(),
            target: "tmp".to_owned(),
        }),
    ];
    let one = Plan::new(vec![
        Pipe::new("P1", "a/", 1),
        Pipe::new("P2", "b/", 2).after("P1"),
    ]);
    let unknown = [
        brief("unknown", "P9.1"),
        brief("earlier", "P1.2"),
        brief("dependency", "P2.1"),
    ]
    .concat();
    vec![
        scenario("brief-refusals", spec(&two(2), vec![]), unknown, false),
        scenario(
            "brief-failed-pipeline",
            spec(&failed, vec![]),
            [brief("failed", "P1.1"), brief("dependent", "P2.1")].concat(),
            false,
        ),
        scenario(
            "brief-dependency-incomplete-after-wave",
            spec(&two(1).wave(), vec![]),
            brief("p1-1", "P1.1"),
            false,
        ),
        scenario(
            "brief-worktree-lacks-dependency-commits",
            spec(&one, behind),
            brief("p2-2", "P2.2"),
            false,
        ),
        scenario(
            "brief-plan-without-table",
            spec_with(no_table, Some(capped()), &[], vec![]),
            brief("p1-1", "P1.1"),
            false,
        ),
        scenario(
            "brief-plan-with-cycle",
            spec(&cycle, vec![]),
            brief("p1-1", "P1.1"),
            false,
        ),
        scenario(
            "brief-plan-missing",
            spec(&two(1), vec![]),
            both("missing", &["brief", &format!("{PLANS}/nope.md"), "P1.1"]),
            false,
        ),
    ]
}

/// The builder block is inline, or a pointer once a current `hex-builder` definition is installed.
fn brief_roles() -> Vec<Scenario> {
    let mut wave_calls = vec![render_agents()];
    wave_calls.extend(brief("wave", "wave"));
    let mut step_calls = vec![render_agents()];
    step_calls.extend(brief("p1-1", "P1.1"));
    vec![
        scenario(
            "brief-wave-with-agent-installed",
            spec(&two(1).wave(), vec![]),
            wave_calls,
            true,
        ),
        scenario(
            "brief-step-with-agent-installed",
            spec(&two(1), vec![]),
            step_calls,
            true,
        ),
        scenario(
            "brief-step-with-stale-agent",
            spec(
                &two(1),
                vec![step(Step::Write {
                    path: ".claude/agents/hex-builder.md".to_owned(),
                    content: "an old hand-edited definition\n".to_owned(),
                })],
            ),
            brief("p1-1", "P1.1"),
            true,
        ),
    ]
}

// --- next ---------------------------------------------------------------------

fn next_scenarios() -> Vec<Scenario> {
    let read = |slug: &str| [next(slug), driver(&format!("{slug}-driver"))].concat();
    let ready = Plan::new(vec![
        Pipe::new("P1", "a/", 2).hard(),
        Pipe::new("P2", "b/", 1),
        Pipe::new("P3", "c/", 1).after("P1"),
    ])
    .crit(&["P1", "P3"]);
    let mixed = Plan::new(vec![
        Pipe::new("P1", "a/", 1).status("merged"),
        Pipe::new("P2", "b/", 1).status("failed"),
        Pipe::new("P3", "c/", 1),
        Pipe::new("P4", "d/", 1).after("P2"),
        Pipe::new("P5", "e/", 2).hard(),
        Pipe::new("P6", "f/", 1).after("P3"),
        Pipe::new("P7", "g/", 1).after("P5"),
    ])
    .crit(&["P5", "P7"]);
    let failed = Plan::new(vec![
        Pipe::new("P1", "a/", 1).status("failed"),
        Pipe::new("P2", "b/", 1).after("P1"),
    ]);
    let merged = Plan::new(vec![
        Pipe::new("P1", "a/", 1).status("merged"),
        Pipe::new("P2", "b/", 1).status("merged").after("P1"),
    ]);
    let single = Plan::new(vec![Pipe::new("P1", "a/", 1)]);
    let no_table = "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: x\n- Updated: 2026-12-01\n";
    let mut agent = vec![render_agents()];
    agent.extend(read("agent"));
    vec![
        scenario(
            "next-ready-by-critical-path",
            spec(&ready, vec![]),
            read("ready"),
            false,
        ),
        scenario(
            "next-ready-other-critical-path",
            spec(&ready.clone().crit(&["P2"]), vec![]),
            read("ready"),
            false,
        ),
        scenario(
            "next-second-step-is-not-first",
            spec(&two(2), vec![branch_with("hex/p--p1", "P1.1", "a/x1.rs")]),
            read("second"),
            false,
        ),
        scenario(
            "next-complete-chain-waits-for-merge",
            spec(&single, vec![branch_with("hex/p--p1", "P1.1", "a/x1.rs")]),
            read("merge"),
            false,
        ),
        scenario(
            "next-all-merged",
            spec(&merged, vec![]),
            read("merged"),
            false,
        ),
        scenario(
            "next-stranded-behind-failed",
            spec(&failed, vec![]),
            read("stranded"),
            false,
        ),
        scenario(
            "next-mixed-states",
            spec(&mixed, vec![branch_with("hex/p--p3", "P3.1", "c/x1.rs")]),
            read("mixed"),
            false,
        ),
        scenario(
            "next-wave-first",
            spec(&two(1).wave(), vec![]),
            read("wave"),
            false,
        ),
        scenario(
            "next-with-agent-installed",
            spec(&two(1), vec![]),
            agent,
            true,
        ),
        scenario(
            "next-plan-without-table",
            spec_with(no_table, Some(capped()), &[], vec![]),
            read("no-table"),
            false,
        ),
        scenario(
            "next-plan-missing",
            spec(&two(1), vec![]),
            both("missing", &["next", &format!("{PLANS}/nope.md")]),
            false,
        ),
    ]
}

// --- announce -----------------------------------------------------------------

/// The announce block without a plan.
fn announce_config() -> Vec<Scenario> {
    let readme = git(vec![commit_files(&[(
        "README.md".to_owned(),
        "fixture\n".to_owned(),
    )])]);
    let tuned = hex_md("", "limits:\n  max-workers: 3");
    let bad = hex_md("", "limits:\n  max-workers: 0");
    vec![
        scenario("announce-no-config", readme, announce("bare", false), false),
        scenario(
            "announce-tuned-config",
            spec_with("# Plan\n", Some(tuned), &[], vec![]),
            announce("tuned", false),
            false,
        ),
        scenario(
            "announce-config-warning",
            spec_with("# Plan\n", Some(bad), &[], vec![]),
            announce("warning", false),
            false,
        ),
    ]
}

/// The announce block with `--plan`.
fn announce_scenarios() -> Vec<Scenario> {
    let hard = Plan::new(vec![
        Pipe::new("P1", "a/", 2).hard(),
        Pipe::new("P2", "b/", 1).after("P1"),
    ])
    .wave();
    let no_table = "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: x\n- Updated: 2026-12-01\n";
    let current_driver = vec![step(Step::Write {
        path: ".claude/workflows/hex-drive.js".to_owned(),
        content: DRIVER_JS.to_owned(),
    })];
    let stale_driver = vec![step(Step::Write {
        path: ".claude/workflows/hex-drive.js".to_owned(),
        content: "// an older driver\n".to_owned(),
    })];
    let mut agents_current = vec![render_agents()];
    agents_current.extend(announce("agents", true));
    vec![
        scenario(
            "announce-plan",
            spec(&hard, vec![]),
            announce("plan", true),
            false,
        ),
        scenario(
            "announce-plan-driver-current",
            spec(&hard, current_driver),
            announce("current", true),
            false,
        ),
        scenario(
            "announce-plan-driver-stale",
            spec(&hard, stale_driver),
            announce("stale", true),
            false,
        ),
        scenario(
            "announce-plan-agents-current",
            spec(&hard, vec![]),
            agents_current,
            true,
        ),
        scenario(
            "announce-plan-agents-stale",
            spec(
                &hard,
                vec![step(Step::Write {
                    path: ".claude/agents/hex-builder.md".to_owned(),
                    content: "an old hand-edited definition\n".to_owned(),
                })],
            ),
            announce("stale", true),
            false,
        ),
        scenario(
            "announce-plan-federated",
            spec(&two(1).federated(), vec![]),
            announce("federated", true),
            false,
        ),
        scenario(
            "announce-plan-feature-recorded",
            spec(&two(1).feature("release/1"), vec![]),
            announce("recorded", true),
            false,
        ),
        scenario(
            "announce-plan-feature-trunk-refused",
            spec(&two(1).feature("main"), vec![]),
            announce("trunk", true),
            false,
        ),
        scenario(
            "announce-plan-feature-checked-out",
            spec(&two(1), vec![branch("feat"), checkout("feat")]),
            announce("checkout", true),
            false,
        ),
        scenario(
            "announce-plan-without-table",
            spec_with(no_table, Some(capped()), &[], vec![]),
            announce("no-table", true),
            false,
        ),
        scenario(
            "announce-plan-missing",
            spec(&two(1), vec![]),
            reader_declared(both(
                "missing",
                &[
                    "config",
                    "resolve",
                    "--announce",
                    "--plan",
                    &format!("{PLANS}/nope.md"),
                ],
            )),
            false,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_text_has_its_contracts_table_and_steps() {
        let text = two(2).wave().text();
        assert!(text.contains("- **C-001** The verb prints one line."));
        assert!(text.contains("| S-001 | A refusal exits 1. |"));
        assert!(text.contains("| P2 | [Covers C-001, S-001] | `b/` | 2 | P1 |  | pending |"));
        assert!(text.contains("- [ ] **Step P2.2:** work 2\n  - Files: `b/x2.rs`"));
        assert!(text.contains("### Contract wave\n\n- [ ] **Stubs:**"));
    }

    #[test]
    fn a_federated_plan_gains_a_repo_column() {
        let text = two(1).federated().text();
        assert!(text.contains("| Pipeline | Repo | Scope |"));
        assert!(text.contains("| P1 | `.` | [Covers"));
    }

    #[test]
    fn scenario_and_invocation_names_are_unique() {
        let mut names = std::collections::HashSet::new();
        for sc in all() {
            assert!(names.insert(sc.name.clone()), "duplicate {}", sc.name);
            let mut calls = std::collections::HashSet::new();
            for inv in &sc.invocations {
                assert!(calls.insert(inv.name.clone()), "{}: {}", sc.name, inv.name);
            }
        }
    }
}
