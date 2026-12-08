//! Plan files: the Status block, the pipeline table and active-plan pointers.

use super::{MEMORY, Scenario, commit, git, memory, one};
use crate::fixture::{FixtureSpec, RepoKind};

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![
        status_block(),
        status_line_limit(),
        pipeline_tables(),
        active_plan_pointers(),
        active_plan_forms(),
        active_plan_memory_above_root(),
    ]
}

fn plan(path: &str, body: &str) -> (String, String) {
    (format!(".agents/plans/{path}"), body.to_owned())
}

/// A plan with `State:` on line `at` (1-based) and `Tier:` on the next line.
fn state_at(at: usize) -> String {
    let filler = "filler\n".repeat(at - 1);
    format!("{filler}- State: planning\n- Tier: high\n")
}

fn status_limit_files() -> Vec<(String, String)> {
    vec![
        plan("a-line39.md", &state_at(39)),
        plan("b-line40.md", &state_at(40)),
        plan("c-line41.md", &state_at(41)),
        plan("d-line60.md", &state_at(60)),
    ]
}

fn status_line_limit() -> Scenario {
    let files = status_limit_files();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    one("plans-status-line-limit", git(vec![commit(&refs)]))
}

fn status_block() -> Scenario {
    let files = [
        plan(
            "a-full.md",
            "# P\n\n## Status\n\n- State:   planning      <!-- planning → plan-approved -->\n- Tier:    high <!-- c -->\n- Next:    /hex-execute x.md\n- Updated: 2026-11-30\n- Reviewed: 2026-11-29 <!-- r --> tail\n",
        ),
        plan(
            "b-duplicate-keys.md",
            "- State: first\n- State: second\n- Tier: high\n- Tier: low\n- Next: a\n- Next: b\n",
        ),
        plan("c-done.md", "- State: done\n- Next: nothing\n"),
        plan("d-no-status.md", "# Plan without a status block\n\ntext\n"),
        plan("e-empty-state.md", "- State:\n- Tier:\n"),
        plan("f-comment-only.md", "- State: <!-- only a comment -->\n"),
        plan("g-state-words.md", "- State: executing (wave 2) now\n"),
        plan(
            "h-unknown-key.md",
            "- Owner: me\n- State: reviewing\n-State: glued\n  - State: indented\n",
        ),
        plan("i-in-code.md", "```\n- State: shown\n```\n"),
        plan("j-not-a-plan.txt", "- State: planning\n"),
        plan("k-uppercase.md", "- STATE: planning\n- state: planning\n"),
    ];
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    one("plans-status-block", git(vec![commit(&refs)]))
}

fn pipeline_tables() -> Scenario {
    let table = "- State: executing\n\n## Parallelization\n\n\
| Pipeline | Scope | Status |\n|:--|--:|:-:|\n| P1 | a \\| b | `merged` |\n| P2 | c |\n| P3 | d | Merged | extra |\n\
| P4 | e | |\n| | | |\n|  |\n| P5 | f | failed |\n\nafter the table\n| P6 | g | ignored |\n";
    let indented = "- State: planning\n\n  | Pipeline | Status |\n  |---|---|\n  | P1 | queued |\n";
    let two = "- State: planning\n\n| Other | Status |\n|---|---|\n| X | y |\n\n| Pipeline | Status |\n|---|---|\n| P1 | one |\n\n| Pipeline | Status |\n|---|---|\n| P2 | two |\n";
    let no_status =
        "- State: planning\n\n| Pipeline | Scope |\n|---|---|\n| P1 | a |\n| P2 | b |\n";
    let header_only = "- State: planning\n\n| Pipeline | Status |\n|---|---|\n";
    let files = [
        plan("a-rows.md", table),
        plan("b-indented.md", indented),
        plan("c-two-tables.md", two),
        plan("d-no-status-column.md", no_status),
        plan("e-header-only.md", header_only),
    ];
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    one("plans-pipeline-tables", git(vec![commit(&refs)]))
}

fn active_plan_pointers() -> Scenario {
    let memory_section = "- **Active plan:** `docs/at-root.md` (2026-11-27)\n\
- Active plan: `plans/in-agents.md`\n- Active plan: `plans/missing.md`\n- Active plan:\n\
- Active plan: `docs/`\n- Active plan: `memory/hex.md`\n- Active plan (none)\n- **Active plan**: `plans/in-agents.md`\n\
- Not an active plan: `x.md`\n  - Active plan: `indented.md`\n- Active planning: `plans/in-agents.md`";
    one(
        "plans-active-pointers",
        git(vec![commit(&[
            (MEMORY, &memory("", memory_section)),
            ("docs/at-root.md", "# plan\n"),
            (".agents/plans/in-agents.md", "- State: planning\n"),
        ])]),
    )
}

/// The root lies below the git top level and the memory file is at the top
/// level: `status` moves the root to the directory holding `.agents/`, so a
/// pointer resolves against the top level, never against the given root.
fn active_plan_memory_above_root() -> Scenario {
    let memory_section = "- Active plan: `plans/top-only.md`\n\
- Active plan: `.agents/plans/top-only.md`\n- Active plan: `top-file.md`\n\
- Active plan: `pkg-only.md`\n- Active plan: `missing.md`";
    let spec = FixtureSpec {
        kind: RepoKind::Git,
        root_subdir: Some("pkg".to_owned()),
        steps: vec![commit(&[
            (MEMORY, &memory("", memory_section)),
            (".agents/plans/top-only.md", "- State: planning\n"),
            ("top-file.md", "x\n"),
            ("pkg/pkg-only.md", "x\n"),
        ])],
    };
    one("plans-active-pointer-memory-above-root", spec)
}

fn active_plan_forms() -> Scenario {
    let text = "# hex\n\n## Pointers\n\n- Active plan: `not-in-memory-section.md`\n\n## Memory\n\n- Active plan: `a.md`\n\n# Later\n\n- Active plan: `after-heading.md`\n";
    one(
        "plans-active-pointer-sections",
        git(vec![commit(&[(MEMORY, text), ("a.md", "x\n")])]),
    )
}
