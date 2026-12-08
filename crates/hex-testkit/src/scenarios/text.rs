//! Text handling: non-ASCII, CRLF and the separators where Python's
//! `splitlines` and Rust's `lines()` differ.

use super::{MEMORY, Scenario, commit, git, memory, one, runs};

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![non_ascii(), crlf(), line_separators(), dossier_non_ascii()]
}

fn non_ascii() -> Scenario {
    let pointers = "- Plans: `wörk/pläne/`\n- Forge: GitHub ghé.example.com\n- Federation: `spiegel` → `../spiegel`";
    one(
        "text-non-ascii",
        git(vec![commit(&[
            (
                MEMORY,
                &memory(pointers, "- Active plan: `wörk/pläne/größe.md`"),
            ),
            (
                "wörk/pläne/größe.md",
                "# Größe\n\n- State: planning\n- Next: /hex-execute 計画.md — ünïcode\n",
            ),
            (
                ".agents/discussions/überlegung.md",
                "# Ü\n\nState: active · Überarbeitung\n",
            ),
            (
                ".agents/goals/ziel.md",
                "Source: 日本語 · x\n\n## Definition of done\n\n- [x] ✓\n- [ ] ✗\n",
            ),
        ])]),
    )
}

fn crlf() -> Scenario {
    let mem = memory(
        "- Plans: `p/`\r\n  `q/` continued\r\n- Forge: github",
        "- Active plan: `p/a.md`\r\n",
    )
    .replace('\n', "\r\n")
    .replace("\r\r\n", "\r\n");
    one(
        "text-crlf",
        git(vec![commit(&[
            (MEMORY, &mem),
            (
                "p/a.md",
                "# A\r\n\r\n- State: planning   \r\n- Tier: high\r\n- Next: go\r\n\r\n| Pipeline | Status |\r\n|---|---|\r\n| P1 | merged |\r\n",
            ),
            (
                "p/lone-cr.md",
                "- State: planning\r- Tier: low\r- Next: n\r",
            ),
            (
                ".agents/discussions/a.md",
                "# D\r\nState: active · Updated: 1\r\n",
            ),
            (
                ".agents/goals/g.md",
                "Source: s\r\n\r\n## Definition of done\r\n\r\n- [x] a\r\n- [ ] b\r\n",
            ),
        ])]),
    )
}

fn line_separators() -> Scenario {
    let pointers = "- Plans: `p/`\u{2028}- Goals: `g/`\u{85}- Specs: `s/`\u{c}- Retro: `r/`\u{b}- Research: `res/`\u{1c}- ADRs: `a/`";
    let mem = memory(
        pointers,
        "- Active plan: `p/a.md`\u{2029}- Active plan: `p/b.md`",
    );
    one(
        "text-line-separators",
        git(vec![commit(&[
            (MEMORY, &mem),
            (
                "p/a.md",
                "# P\u{85}## Status\u{c}- State: planning\u{2029}- Tier: high\u{b}- Next: /x\u{1d}- Updated: 1\u{1e}- Reviewed: 2\n",
            ),
            (
                "p/b.md",
                "intro\u{2028}\u{2028}- State: executing\n- Next: y\n",
            ),
            (
                "p/c.md",
                "- State: done\u{2028}trailing text on the next line\n",
            ),
            (".agents/discussions/a.md", "# T\u{2028}State: active\n"),
            (".agents/discussions/b.md", "State: active\u{c}Updated: 1\n"),
            (
                ".agents/goals/a.md",
                "Source: s\u{2028}## Definition of done\u{85}- [x] a\u{2029}- [ ] b\n",
            ),
        ])]),
    )
}

fn dossier_non_ascii() -> Scenario {
    let d = ".agents/discussions/überprüfung.md";
    let body = "# Ü\u{2028}\nState: handed-off → architect · Updated: 2026-11-01\nRatified: 2026-11-02 → architect\n\n## Research\n\n- `.agents/research/größe.md`\n";
    runs(
        "text-dossier-non-ascii",
        git(vec![commit(&[
            (d, body),
            (
                ".agents/research/größe.md",
                "# Größe — ünïcode\n\nExpires: 2999-12-31 · bis dann\nDomain: 日本語\n",
            ),
        ])]),
        &[("dossier", &["--dossier", d])],
    )
}
