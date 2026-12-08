//! Goal files: the checkbox counts of `## Definition of done`.

use super::{Scenario, commit, git, one};

pub(super) fn scenarios() -> Vec<Scenario> {
    let files = [
        (
            ".agents/goals/a-mixed.md",
            "# G\n\nSource: plans/x.md · Updated: 2026-12-01\n\n## Definition of done\n\n- [x] one\n- [X] two\n- [ ] three\n- [ ] four\n  - [x] nested is not counted\n-  [ ] two spaces\n- [] bare\n\n## Other\n\n- [x] outside\n",
        ),
        (
            ".agents/goals/b-no-source.md",
            "# G\n\n## Definition of done\n\n- [x] a\n",
        ),
        (
            ".agents/goals/c-no-dod.md",
            "Source: only a source\n\n- [x] loose\n- [ ] boxes\n",
        ),
        (
            ".agents/goals/d-heading-ends.md",
            "Source: s   \n\n## Definition of done\n\n- [x] a\n### sub heading keeps going\n- [ ] b\n# H1 ends it\n- [x] c\n",
        ),
        (".agents/goals/e-empty-dod.md", "## Definition of done\n"),
        (
            ".agents/goals/f-source-middot.md",
            "Source: a·b · c\n## Definition of done\n- [x] a\n",
        ),
        (
            ".agents/goals/g-lowercase-heading.md",
            "## definition of done\n- [x] a\n",
        ),
    ];
    vec![one("goals-counts", git(vec![commit(&files)]))]
}
