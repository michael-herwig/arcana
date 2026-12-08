//! Memory file and home resolution: every branch of `homes` and `pointers`.

use super::{MEMORY, Scenario, commit, git, memory, one, write};

/// A repository whose only file is a `hex.md` holding `pointers`.
fn with_pointers(name: &str, pointers: &str) -> Scenario {
    one(name, git(vec![commit(&[(MEMORY, &memory(pointers, ""))])]))
}

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![
        one("memory-none", git(vec![commit(&[("a.txt", "1\n")])])),
        no_pointers_section(),
        pointer_homes(),
        with_pointers(
            "memory-pointer-without-path",
            "- Plans: nothing to see\n- Research: `word`\n- Goals: `g.md`\n- Constitution: none\n- Specs: `s/`",
        ),
        with_pointers(
            "memory-combined-convention",
            "- Plan / ADR conventions: see \"Spec / plan / ADR conventions\" — plans `docs/plans/`, ADRs\n  `docs/adr/` (MADR), research `docs/research/`.",
        ),
        with_pointers(
            "memory-convention-words",
            "- Conventions: decisions in `dec/`; research at `res/`; adr: `adr-two/`\n- Plans: `real-plans/`\n- Plan conventions: plans `ignored/`",
        ),
        with_pointers(
            "memory-continuation-lines",
            "- Plans: `a/`\n  `b/` and more\n\ttab line\n   \n- Goals: `g/`\n    - nested bullet text\n- Specs: `s/`",
        ),
        with_pointers(
            "memory-bold-labels",
            "- **Plans:** `bold-plans/`\n- **ADRs**: `bold-adrs/`\n- **Research home:** `bold-res/`\n-   Spaced Label  : `spaced/`\n- `ticked`: `x/`\n* Plans: `star/`",
        ),
        with_pointers(
            "memory-label-case",
            "- PLANS HOME: `up/`\n- Decisions: `dec/`\n- retro HOME: `retro-x/`\n- Spec Home: `spec-x/`\n- Plan Home: `second/`",
        ),
        with_pointers(
            "memory-rejected-homes",
            "- Plans: `/abs/plans/`\n- ADRs: `../up/`\n- Research: `a/../b/`\n- Goals: `\\\\share/goals/`\n- Retro: `ok/retro/`\n- Conventions: plans `/etc/`, research `x/../y/`",
        ),
        with_pointers(
            "memory-dot-and-trailing-slash",
            "- Plans: `./`\n- ADRs: `docs//`\n- Goals: `g/sub/`\n- Research: `r.md`",
        ),
        with_pointers(
            "memory-first-path-prefers-directories",
            "- Plans: `file.md`, `dir/` and `other/`\n- ADRs: `a.md` then `b.md`\n- Goals: `no-slash` `g.md`",
        ),
        forge_valid(),
        with_pointers(
            "memory-forge-invalid",
            "- Forge: bitbucket bb.example.com\n",
        ),
        with_pointers(
            "memory-forge-punctuation",
            "- Forge: `GitHub`, ghe.example.com;",
        ),
        with_pointers("memory-forge-none", "- Forge: none"),
        with_pointers("memory-forge-empty", "- Forge:\n- Full suite:"),
        with_pointers(
            "memory-full-suite",
            "- Full suite: `ci.yml` job `test`\n- Constitution: `docs/constitution.md` and `other.md`",
        ),
        with_pointers(
            "memory-full-suite-plain",
            "- Full suite: run everything in CI",
        ),
        heading_forms(),
    ]
}

fn no_pointers_section() -> Scenario {
    one(
        "memory-no-pointers-section",
        git(vec![commit(&[(
            MEMORY,
            "# hex\n\n## Preferences\n\n- Plans: `p/`\n",
        )])]),
    )
}

fn pointer_homes() -> Scenario {
    let pointers = "- Plans home: `docs/plans/`\n- ADR home: `docs/adr/`\n- Research home: `docs/research/`\n\
- Discussions home: `talk/`\n- Goals home: `work/goals/`\n- Worktrees: `wt/`\n- Retro home: `r/`\n- Spec home: `specs-x/`\n\
- Constitution: `docs/constitution.md`";
    one(
        "memory-pointer-homes",
        git(vec![
            commit(&[
                (MEMORY, &memory(pointers, "")),
                ("talk/a.md", "State: parked\n"),
            ]),
            write("docs/plans/p.md", "## Status\n\n- State: planning\n"),
        ]),
    )
}

fn forge_valid() -> Scenario {
    one(
        "memory-forge-valid",
        git(vec![commit(&[(
            MEMORY,
            &memory("- Forge: github ghe.example.com", ""),
        )])]),
    )
}

fn heading_forms() -> Scenario {
    let text = "# hex\n\n##   Pointers  \n\n- Plans: `spaced-heading/`\n# Next top heading\n- Goals: `after-h1/`\n";
    one("memory-heading-forms", git(vec![commit(&[(MEMORY, text)])]))
}
