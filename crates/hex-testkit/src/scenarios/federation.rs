//! Federation pointers and the `Repo` column of a plan's pipeline table.

use super::{MEMORY, Scenario, commit, git, memory, one};

const FEDERATED: &str = "# F\n\n## Status\n\n- State: executing\n\n## Parallelization\n\n\
| Pipeline | Scope | Repo | Status |\n|---|---|---|---|\n| P1 | a | ocx | merged |\n| P2 | b | grim | |\n";
const LOCAL: &str = "# L\n\n## Status\n\n- State: executing\n\n| Pipeline | Scope | repo | Status |\n|---|---|---|---|\n| P1 | a | x | merged |\n";

pub(super) fn scenarios() -> Vec<Scenario> {
    let bullets = "- Federation: `mirror` → `../mirror`\n- Federation: second `../other` (read-only)\n\
- Federation lead: ocx-sh/ocx\n- Federation lead: `grim` replaces the first\n- Federation:";
    vec![
        one(
            "federation-bullets",
            git(vec![commit(&[(MEMORY, &memory(bullets, ""))])]),
        ),
        one(
            "federation-plan-repo-column",
            git(vec![commit(&[
                (".agents/plans/a-federated.md", FEDERATED),
                (".agents/plans/b-lowercase-repo.md", LOCAL),
            ])]),
        ),
    ]
}
