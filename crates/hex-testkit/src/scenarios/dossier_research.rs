//! `status --dossier`: the research rows read from a dossier's `## Research` section.

use super::dossier::engaged;
use super::{Scenario, commit, git, runs, symlink, write};

/// Research paths in each of the forms `_research_paths` reads.
const LISTED: &str = "\
- `.agents/research/full.md` and `word` and `no-slash-no-ext`
- [bold](.agents/research/bold.md#section) with a link
- `.agents/research/bullet.md`
- `.agents/research/nodate.md`, `.agents/research/noexpires.md`
- `.agents/research/empty-expires.md` `.agents/research/baddate.md`
- `.agents/research/notitle.md` `.agents/research/second-h1.md`
- `.agents/research/`
- `../outside.md` `.agents/research/esc.md` `.agents/research/link.md`
- `.agents/research/missing.md` `.agents/research/../research/full.md`
- [site](https://example.com/a/b.md#frag)
- see notes.md. and (other.md) here
- bare words only: notes.md again
- `.agents/research/full.md` repeated
- `my file.md` with spaces

## Elsewhere

- `.agents/research/after-section.md`

# Top heading

- `.agents/research/after-h1.md`
";

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![listed(), none_listed(), dangling_link()]
}

fn listed() -> Scenario {
    let research = [
        (
            ".agents/research/full.md",
            "# Full research\n\nExpires: 2999-12-31\nTriggered by: new ADR\nDomain: rust\n",
        ),
        (
            ".agents/research/bold.md",
            "# Bold\n\n**Expires:** 2999-12-31 (renewed)\n**Triggered by:** a **bold** word\n**Domain:** y\n",
        ),
        (
            ".agents/research/bullet.md",
            "# Bullet title   \n\n- Expires: 2000-01-01 long ago\n* Domain: z\n  Triggered by: indented\n",
        ),
        (
            ".agents/research/nodate.md",
            "# No date\n\nExpires: never\n",
        ),
        (".agents/research/noexpires.md", "# Only title\n"),
        (
            ".agents/research/empty-expires.md",
            "# Empty\n\nExpires:\n\nDomain: z\n",
        ),
        (
            ".agents/research/baddate.md",
            "# Bad\n\nExpires: 2026-13-45\n",
        ),
        (
            ".agents/research/notitle.md",
            "Expires: 2999-01-01\n## sub heading\n",
        ),
        (
            ".agents/research/second-h1.md",
            "intro\n# First\n# Second\nExpires: 2000-06-01T10:00\n",
        ),
        (".agents/research/after-section.md", "# After\n"),
        (".agents/research/after-h1.md", "# After H1\n"),
        ("notes.md", "# Notes at the root\nExpires: 2999-12-31\n"),
        ("other.md", "# Other\n"),
        ("my file.md", "# Spaced\n"),
    ];
    let dossier = engaged("Ratified: 2026-11-02 → architect", LISTED);
    let mut files: Vec<(&str, &str)> = research.to_vec();
    files.push((".agents/discussions/d.md", dossier.as_str()));
    let spec = git(vec![
        commit(&files),
        write("../outside.md", "# Outside\nExpires: 2999-12-31\n"),
        symlink(".agents/research/esc.md", "../../../outside.md"),
        symlink(".agents/research/link.md", "full.md"),
    ]);
    runs(
        "dossier-research-rows",
        spec,
        &[
            ("rows", &["--dossier", ".agents/discussions/d.md"]),
            (
                "rows-tier-high",
                &["--dossier", ".agents/discussions/d.md", "--tier", "high"],
            ),
            (
                "rows-tier-low",
                &["--dossier", ".agents/discussions/d.md", "--tier", "low"],
            ),
        ],
    )
}

fn none_listed() -> Scenario {
    let bare = engaged(
        "",
        "Nothing is listed here, just prose with `code` and words.\n",
    );
    let no_section = "# D\n\nState: handed-off → architect\nUpdated: 2026-11-01\n\n## Notes\n\n- `.agents/research/x.md`\n";
    let spec = git(vec![commit(&[
        (".agents/discussions/prose.md", bare.as_str()),
        (".agents/discussions/no-section.md", no_section),
        (".agents/research/x.md", "# X\n"),
    ])]);
    runs(
        "dossier-research-none",
        spec,
        &[
            ("prose-only", &["--dossier", ".agents/discussions/prose.md"]),
            (
                "no-section",
                &["--dossier", ".agents/discussions/no-section.md"],
            ),
        ],
    )
}

/// A research row whose path is a symlink to nothing, next to a live one.
fn dangling_link() -> Scenario {
    let dossier = engaged(
        "Ratified: 2026-11-02 → architect",
        "- `.agents/research/dangling.md`\n- `.agents/research/live.md`\n",
    );
    let spec = git(vec![
        commit(&[
            (".agents/discussions/d.md", dossier.as_str()),
            (
                ".agents/research/live.md",
                "# Live\n\nExpires: 2999-12-31\n",
            ),
        ]),
        symlink(".agents/research/dangling.md", "no-such-target.md"),
    ]);
    runs(
        "dossier-research-dangling",
        spec,
        &[("rows", &["--dossier", ".agents/discussions/d.md"])],
    )
}
