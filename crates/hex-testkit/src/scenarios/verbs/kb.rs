//! The `kb` scenario catalogue: every check of `hexlib/kb.py` firing and
//! clean, the index rows and their `--check`, the budgets with and without
//! `--strict-budgets`, and the DESIGN word count.
//!
//! Dates that decide a comparison with today sit in 2020 or 2099, so a run on
//! any day lands on the same side.

use super::calls;
use super::common::commit_files;
use crate::fixture::FixtureSpec;
use crate::scenarios::{MEMORY, Scenario, git, memory};

/// The four runs every scenario makes: `kb lint`, strict, `kb index`, `--check`.
const RUNS: &[(&str, &[&str])] = &[
    ("lint", &["--root", "{root}", "kb", "lint"]),
    (
        "lint-strict",
        &["--root", "{root}", "kb", "lint", "--strict-budgets"],
    ),
    ("index", &["--root", "{root}", "kb", "index"]),
    (
        "index-check",
        &["--root", "{root}", "kb", "index", "--check"],
    ),
];

fn spec(memory_text: &str, files: &[(&str, String)]) -> FixtureSpec {
    let mut all = vec![(MEMORY.to_owned(), memory_text.to_owned())];
    all.extend(files.iter().map(|(p, c)| ((*p).to_owned(), c.clone())));
    git(vec![commit_files(&all)])
}

/// A scenario over `files` with an empty `hex.md`.
fn kb(name: &str, files: &[(&str, &str)]) -> Scenario {
    let owned: Vec<(&str, String)> = files.iter().map(|(p, c)| (*p, (*c).to_owned())).collect();
    calls(name, spec(&memory("", ""), &owned), RUNS)
}

/// A scenario over generated `files` with an empty `hex.md`.
fn kb_owned(name: &str, files: &[(&str, String)]) -> Scenario {
    calls(name, spec(&memory("", ""), files), RUNS)
}

fn adr(status: &str, supersedes: &str, by: &str) -> String {
    format!(
        "# ADR\n\n**Status:** {status}\n**Supersedes:** {supersedes}\n**Superseded By:** {by}\n"
    )
}

fn header(date: &str, expires: &str, status: &str) -> String {
    format!(
        "**Date:** {date}\n**Expires:** {expires}\n**Status:** {status}\n**Supersedes:** none\n**Feeds:** x\n"
    )
}

/// Every `kb` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        vec![
            kb("kb-empty", &[]),
            kb(
                "kb-no-memory-homes-default",
                &[(".agents/plans/p.md", "- State: done\n")],
            ),
            custom_pointers(),
            adr_status(),
            adr_system_design(),
            adr_supersession(),
            plan_state(),
            research_header(),
            research_expires(),
            research_index_rows(),
            research_without_index(),
            index_check(),
            index_without_table(),
        ],
        budgets(),
        design_words(),
    ]
    .concat()
}

fn custom_pointers() -> Scenario {
    let pointers = "- ADRs: `docs/adr/`\n- Plans: `docs/plans/`\n- Research: `docs/research/`";
    let owned = [
        ("docs/adr/adr_0001_x.md", adr("Maybe", "N/A", "N/A")),
        ("docs/plans/p.md", "- State: wobbly\n".to_owned()),
        ("docs/research/INDEX.md", "# Index\n".to_owned()),
        (
            "docs/research/a.md",
            header("2026-11-27", "2099-01-01", "current"),
        ),
        // the shipped defaults hold records that the pointers hide from the checks
        (".agents/adrs/adr_0002_y.md", adr("Maybe", "N/A", "N/A")),
        (".agents/plans/q.md", "- State: wobbly\n".to_owned()),
    ];
    calls(
        "kb-custom-pointers",
        spec(&memory(pointers, ""), &owned),
        RUNS,
    )
}

fn adr_status() -> Scenario {
    kb(
        "kb-adr-status",
        &[
            (
                ".agents/adrs/adr_0001_plain.md",
                "# A\n\nStatus: Accepted\n",
            ),
            (
                ".agents/adrs/adr_0002_note.md",
                "# A\n\n**Status:** Accepted - reviewed\n",
            ),
            (".agents/adrs/adr_0003_none.md", "# A\n\nno status here\n"),
            (".agents/adrs/adr_0004_bad.md", "# A\n\n**Status:** Maybe\n"),
            (".agents/adrs/adr_0005_empty.md", "# A\n\n**Status:**\n"),
            (
                ".agents/adrs/adr_0006_lower.md",
                "# A\n\n**Status:** accepted\n",
            ),
            (
                ".agents/adrs/adr_0007_rejected.md",
                "# A\n\n**Status:** Rejected\n",
            ),
            (
                ".agents/adrs/adr_0008_deprecated.md",
                "# A\n\n**Status:** Deprecated\n",
            ),
            (
                ".agents/adrs/adr_0009_proposed.md",
                "# A\n\n**Status:** Proposed\n",
            ),
            (
                ".agents/adrs/adr_0010_digits.md",
                "# A\n\n**Status:** 12 Accepted\n",
            ),
            (
                ".agents/adrs/adr_0011_paren.md",
                "# A\n\n**Status:** Accepted (was Proposed)\n",
            ),
            (
                ".agents/adrs/adr_0012_crlf.md",
                "# A\r\n\r\n**Status:** Accepted\r\n",
            ),
            (
                ".agents/adrs/adr_0013_formfeed.md",
                "# A\x0c**Status:** Maybe\n",
            ),
            (
                ".agents/adrs/adr_0014_second.md",
                "# A\n\nStatus: Accepted\n**Status:** Maybe\n",
            ),
            (".agents/adrs/notes.md", "**Status:** Maybe\n"),
        ],
    )
}

fn adr_system_design() -> Scenario {
    kb(
        "kb-adr-system-design",
        &[
            (".agents/adrs/adr_0020_a.md", &adr("Accepted", "N/A", "N/A")),
            (
                ".agents/adrs/adr_0020_a_system_design.md",
                "# S\n\n**Status:** Accepted\n",
            ),
            (".agents/adrs/adr_0021_b.md", &adr("Accepted", "N/A", "N/A")),
            (
                ".agents/adrs/adr_0021_b_system_design.md",
                "# S\n\n**Status:** Proposed\n",
            ),
            (
                ".agents/adrs/adr_0022_c_system_design.md",
                "# S\n\n**Status:** Accepted\n",
            ),
            (
                ".agents/adrs/adr_0023_d_system_design.md",
                "# S\n\n**Status:** Maybe\n",
            ),
            (".agents/adrs/adr_0024_e.md", "# A\n\nno status\n"),
            (
                ".agents/adrs/adr_0024_e_system_design.md",
                "# S\n\n**Status:** Accepted\n",
            ),
            // a system design is exempt from the Superseded By checks
            (".agents/adrs/adr_0025_f.md", &adr("Accepted", "N/A", "N/A")),
            (
                ".agents/adrs/adr_0025_f_system_design.md",
                "# S\n\n**Status:** Accepted\n**Superseded By:** adr_0001\n",
            ),
        ],
    )
}

fn adr_supersession() -> Scenario {
    let superseded = |by: &str| format!("Superseded by `{by}`");
    let owned: Vec<(&str, String)> = vec![
        // a valid pair
        (".agents/adrs/adr_0001_old.md", adr(&superseded("adr_0002"), "N/A", "`adr_0002`")),
        (".agents/adrs/adr_0002_new.md", adr("Accepted", "`adr_0001`", "N/A")),
        // Superseded By is N/A
        (".agents/adrs/adr_0003_na.md", adr("Superseded by adr_0004", "N/A", "N/A")),
        (".agents/adrs/adr_0004_next.md", adr("Accepted", "adr_0003", "N/A")),
        // Superseded without a successor
        (".agents/adrs/adr_0005_nosucc.md", adr("Superseded", "N/A", "N/A")),
        // ids of Status and Superseded By differ
        (".agents/adrs/adr_0006_mismatch.md", adr("Superseded by adr_0007", "N/A", "adr_0008")),
        (".agents/adrs/adr_0007_a.md", adr("Accepted", "N/A", "N/A")),
        (".agents/adrs/adr_0008_b.md", adr("Accepted", "adr_0006", "N/A")),
        // the successor has no file
        (".agents/adrs/adr_0009_nofile.md", adr("Superseded by adr_0099", "N/A", "adr_0099")),
        // Accepted but Superseded By names an id
        (".agents/adrs/adr_0010_stray.md", adr("Accepted", "N/A", "adr_0002")),
        // the same, with and without "in part", and a continuation line
        (".agents/adrs/adr_0011_part.md", adr("Accepted", "N/A", "in part by adr_0002")),
        (
            ".agents/adrs/adr_0012_cont.md",
            "# A\n\n**Status:** Accepted\n**Superseded By:**\nin part by adr_0002\n\n**Other:** x\n".to_owned(),
        ),
        (
            ".agents/adrs/adr_0013_cont_none.md",
            "# A\n\n**Status:** Accepted\n**Superseded By:** adr_0002\nmore text\n# heading\n".to_owned(),
        ),
        // two successors, one without the back reference
        (".agents/adrs/adr_0014_two.md", adr("Superseded BY adr_0015 and adr_0016", "N/A", "adr_0015, adr_0016")),
        (".agents/adrs/adr_0015_x.md", adr("Accepted", "adr_0014", "N/A")),
        (".agents/adrs/adr_0016_y.md", adr("Accepted", "N/A", "N/A")),
        // ids in parentheses and inside longer tokens do not count
        (
            ".agents/adrs/adr_0017_paren.md",
            adr("Superseded by adr_0002 (see adr_0099) and 0002-03", "N/A", "adr_0002 (adr_0098)"),
        ),
        // the non-design file is the successor candidate, not its system design
        (".agents/adrs/adr_0018_old.md", adr("Superseded by adr_0019", "N/A", "adr_0019")),
        (".agents/adrs/adr_0019_z.md", adr("Accepted", "N/A", "N/A")),
        (".agents/adrs/adr_0019_z_system_design.md", "# S\n\n**Status:** Accepted\n**Supersedes:** adr_0018\n".to_owned()),
        // Superseded by a successor that names a longer id
        (".agents/adrs/adr_0030_old.md", adr("Superseded by adr_0031", "N/A", "adr_0031")),
        (".agents/adrs/adr_0031_new.md", adr("Accepted", "adr_00300 and 10030", "N/A")),
        // Superseded By absent
        (
            ".agents/adrs/adr_0032_absent.md",
            "# A\n\n**Status:** Superseded by adr_0002\n".to_owned(),
        ),
    ];
    kb_owned("kb-adr-supersession", &owned)
}

fn plan_state() -> Scenario {
    let late = format!("{}- State: wobbly\n", "x\n".repeat(39));
    let past = format!("{}- State: wobbly\n", "x\n".repeat(40));
    let owned: Vec<(&str, String)> = vec![
        (
            ".agents/plans/a.md",
            "# P\n\n- State:   done <!-- c -->\n".to_owned(),
        ),
        (".agents/plans/b.md", "# P\n\n- State: wobbly\n".to_owned()),
        (".agents/plans/c.md", "# P\n".to_owned()),
        (".agents/plans/d.md", "# P\n\n- State:\n".to_owned()),
        (
            ".agents/plans/e.md",
            "# P\n\n- State: <!-- only a comment -->\n".to_owned(),
        ),
        (".agents/plans/f.md", "# P\n\n- State: Done\n".to_owned()),
        (
            ".agents/plans/g.md",
            "- State: planning\n- State: bogus\n".to_owned(),
        ),
        (
            ".agents/plans/h.md",
            "- State: bogus\n- State: planning\n".to_owned(),
        ),
        (".agents/plans/i.md", "  - State: bogus\n".to_owned()),
        (".agents/plans/j.md", "* State: bogus\n".to_owned()),
        (".agents/plans/k.md", late),
        (".agents/plans/l.md", past),
        (
            ".agents/plans/m.md",
            "# P\n- State: plan-approved\n".to_owned(),
        ),
        (".agents/plans/n.md", "# P\n- State: executing\n".to_owned()),
        (".agents/plans/o.md", "# P\n- State: review\n".to_owned()),
        (".agents/plans/p.md", "# P\n- State: landing\n".to_owned()),
        (".agents/plans/q.md", "# P\r\n- State: done\r\n".to_owned()),
        (".agents/plans/r.md", "# P\x0c- State: bogus\n".to_owned()),
        (".agents/plans/s.md", "# P\n- State: done-ish\n".to_owned()),
        (".agents/plans/t.txt", "- State: bogus\n".to_owned()),
    ];
    kb_owned("kb-plan-state", &owned)
}

fn research_header() -> Scenario {
    let owned: Vec<(&str, String)> = vec![
        (".agents/research/INDEX.md", format!("# Index\n\n{}", header("2026-11-27", "N/A", "current"))),
        (".agents/research/a.md", header("2026-11-27", "2099-01-01", "current")),
        (".agents/research/b.md", "**Date:** 2026-11-27\n".to_owned()),
        (".agents/research/c.md", header("2026-11-27", "2099-01-01", "wip")),
        (".agents/research/d.md", header("2026-11-27", "2099-01-01", "Current")),
        (".agents/research/e.md", header("2026-10-31", "2020-01-01", "wip")),
        (".agents/research/f.md", header("2026-11-01", "2099-01-01", "wip")),
        (".agents/research/g.md", header("2026-11-27T10:00", "2099-01-01", "record")),
        (".agents/research/h.md", "**Expires:** 2099-01-01\n**Status:** wip\n".to_owned()),
        (".agents/research/i.md", header("soon", "2099-01-01", "wip")),
        (".agents/research/j.md", header("2026-11-27", "2099-01-01", "superseded-by adr_0001")),
        (".agents/research/k.md", header("2026-11-27", "2099-01-01", "superseded-in-part-by x")),
        (".agents/research/l.md", header("2026-11-27", "2099-01-01", "archived")),
        (".agents/research/m.md", header("2026-11-27", "2099-01-01", "stale")),
        (".agents/research/n.md", header("2026-11-27", "2099-01-01", "current (reviewed)")),
        (".agents/research/o.md", "**Date:** 2026-11-27\n**Expires:** N/A\n**Supersedes:** none\n**Feeds:** x\n".to_owned()),
        (".agents/research/p.md", "**Date:**\t2026-11-27\n**Expires:** N/A\n**Status:** current\n**Supersedes:** none\n**Feeds:** x\n".to_owned()),
        (".agents/research/q.md", "  **Date:** 2026-11-27\n".to_owned()),
        (
            ".agents/research/r.md",
            format!("**Date:** 2026-11-28\n{}", header("2026-11-27", "N/A", "record")),
        ),
        (".agents/research/Z.md", header("2026-11-27", "N/A", "record")),
    ];
    kb_owned("kb-research-header", &owned)
}

fn research_expires() -> Scenario {
    let owned: Vec<(&str, String)> = vec![
        (".agents/research/INDEX.md", "# Index\n".to_owned()),
        (
            ".agents/research/a.md",
            header("2026-11-27", "2020-01-01", "current"),
        ),
        (
            ".agents/research/b.md",
            header("2026-11-27", "2020-01-01", "record"),
        ),
        (
            ".agents/research/c.md",
            header("2026-11-27", "2099-01-01", "current"),
        ),
        (
            ".agents/research/d.md",
            header("2026-11-27", "N/A", "current"),
        ),
        (
            ".agents/research/e.md",
            header("2026-11-27", "n/a - never", "current"),
        ),
        (
            ".agents/research/f.md",
            header("2026-11-27", "re-run when the API changes", "current"),
        ),
        (
            ".agents/research/g.md",
            header("2026-11-27", "2026-13-45", "current"),
        ),
        (
            ".agents/research/h.md",
            header("2026-11-27", "2020-01-01 (note)", "current"),
        ),
        (
            ".agents/research/i.md",
            header("2026-11-27", "2020-01-01", "current (x)"),
        ),
        (
            ".agents/research/j.md",
            "**Date:** 2026-11-27\n**Expires:** 2020-01-01\n**Supersedes:** none\n**Feeds:** x\n"
                .to_owned(),
        ),
        (
            ".agents/research/k.md",
            "**Date:** 2026-11-27\n**Status:** current\n**Supersedes:** none\n**Feeds:** x\n"
                .to_owned(),
        ),
        (
            ".agents/research/l.md",
            header("2026-10-01", "2020-01-01", "current"),
        ),
        (
            ".agents/research/m.md",
            header("2026-11-27", "2020-02-30", "current"),
        ),
        (".agents/research/n.md", header("2026-11-27", "", "current")),
    ];
    kb_owned("kb-research-expires", &owned)
}

fn research_index_rows() -> Scenario {
    let index = "# Index\n\n| File | Date | Status |\n|---|---|---|\n\
        | [a.md](a.md) | 2026-11-27 | current |\n\
        | `b.md` | 2026-11-27 | record |\n\
        | c.md | 2026-11-27 | record |\n\
        | [gone.md](gone.md) | 2026-11-27 | current |\n\
        | [sub](sub/x.md) | 2026-11-27 | current |\n\
        | [d.md](d.md) | a\\|b | record |\n\
        | not a file | x | y |\n\
        | [a.md](a.md) | duplicate | row |\n";
    let owned: Vec<(&str, String)> = vec![
        (".agents/research/INDEX.md", index.to_owned()),
        (
            ".agents/research/a.md",
            header("2026-11-27", "N/A", "current"),
        ),
        (
            ".agents/research/b.md",
            header("2026-11-27", "N/A", "record"),
        ),
        (
            ".agents/research/c.md",
            header("2026-11-27", "N/A", "record"),
        ),
        (
            ".agents/research/d.md",
            header("2026-11-27", "N/A", "record"),
        ),
        (
            ".agents/research/unlisted.md",
            header("2026-11-27", "N/A", "record"),
        ),
    ];
    kb_owned("kb-research-index-rows", &owned)
}

fn research_without_index() -> Scenario {
    kb(
        "kb-research-without-index",
        &[
            (
                ".agents/research/a.md",
                &header("2026-11-27", "2020-01-01", "current"),
            ),
            (".agents/research/b.md", "**Date:** 2026-11-27\n"),
        ],
    )
}

fn index_check() -> Scenario {
    let index = "# Index\n\n| File | Date | Status |\n|---|---|---|\n\
        | [ok.md](ok.md) | 2026-11-27 | current |\n\
        | [date.md](date.md) | 2026-11-20 | current |\n\
        | [status.md](status.md) | 2026-11-27 | record |\n\
        | [both.md](both.md) | 2026-01-01 | record |\n\
        | [short.md](short.md) |\n\
        | [nostatus.md](nostatus.md) | wrong | wrong |\n\
        | [stamp.md](stamp.md) | 2026-11-27 | current |\n";
    let owned: Vec<(&str, String)> = vec![
        (".agents/research/INDEX.md", index.to_owned()),
        (
            ".agents/research/ok.md",
            header("2026-11-27", "N/A", "current"),
        ),
        (
            ".agents/research/date.md",
            header("2026-11-27", "N/A", "current"),
        ),
        (
            ".agents/research/status.md",
            header("2026-11-27", "N/A", "current"),
        ),
        (
            ".agents/research/both.md",
            header("2026-11-27", "N/A", "current"),
        ),
        (
            ".agents/research/short.md",
            header("2026-11-27", "N/A", "current"),
        ),
        // no Status: the row is printed and never checked
        (
            ".agents/research/nostatus.md",
            "**Date:** 2026-11-27\n".to_owned(),
        ),
        (
            ".agents/research/stamp.md",
            "**Date:** 2026-11-27T10:00 (pm)\n**Status:** current - fine\n".to_owned(),
        ),
        (
            ".agents/research/nodate.md",
            "**Status:** record\n".to_owned(),
        ),
        (
            ".agents/research/nonisodate.md",
            "**Date:** soon\n**Status:** record\n".to_owned(),
        ),
        (".agents/research/noheader.md", "# nothing\n".to_owned()),
    ];
    kb_owned("kb-index-check", &owned)
}

fn index_without_table() -> Scenario {
    kb(
        "kb-index-without-table",
        &[
            (".agents/research/INDEX.md", "# Index\n\nprose only\n"),
            (
                ".agents/research/a.md",
                "**Date:** 2026-11-27\n**Status:** current\n",
            ),
        ],
    )
}

// --- budgets ----------------------------------------------------------------

fn skill(description: &str, body: &str) -> String {
    format!("---\nname: s\ndescription: {description}\n---\n{body}")
}

fn budgets() -> Vec<Scenario> {
    let mut all = budget_rule();
    all.extend([
        budget_clean(),
        budget_skill_size(),
        budget_description(),
        budget_never(),
        budget_contract_ids(),
        budget_many_ids(),
    ]);
    all
}

fn budget_clean() -> Scenario {
    kb(
        "kb-budgets-clean",
        &[
            (
                "hex/hex-a/SKILL.md",
                "---\nname: a\ndescription: short\n---\nBody with a reason, because it must.\n",
            ),
            (
                "hex/hex-state.md",
                "---\nsummary: s\n---\nrule one\nrule two\n",
            ),
            ("hex/agents/w.md", "---\ndescription: ok\n---\nbody\n"),
        ],
    )
}

fn budget_skill_size() -> Scenario {
    let lines = format!("---\nname: s\n---\n{}", "line\n".repeat(498));
    let lines_over = format!("---\nname: s\n---\n{}", "line\n".repeat(499));
    let tokens_ok = format!("---\nname: s\n---\n{}\n", "x".repeat(19_960));
    let tokens_over = format!("---\nname: s\n---\n{}\n", "x".repeat(20_000));
    // 15,000 two-byte characters: 3,750 tokens by characters, 7,500 by bytes
    let wide = format!("---\nname: s\n---\n{}\n", "\u{e9}".repeat(15_000));
    let both = format!(
        "---\nname: s\n---\n{}",
        "x".repeat(21_000).replace('x', "xxxx\n")
    );
    kb_owned(
        "kb-budgets-skill-size",
        &[
            ("hex/hex-lines/SKILL.md", lines),
            ("hex/hex-lines-over/SKILL.md", lines_over),
            ("hex/hex-tokens/SKILL.md", tokens_ok),
            ("hex/hex-tokens-over/SKILL.md", tokens_over),
            ("hex/hex-wide/SKILL.md", wide),
            ("hex/hex-both/SKILL.md", both),
        ],
    )
}

fn budget_description() -> Scenario {
    let long = "d".repeat(1025);
    let exact = "d".repeat(1024);
    let loop_over = "d".repeat(301);
    let loop_ok = "d".repeat(300);
    // 600 two-byte characters: under the cap by characters, over by bytes
    let wide = "\u{e9}".repeat(600);
    let folded = format!(
        "description: >-\n  {}\n  {}\n",
        "w ".repeat(300),
        "v ".repeat(300)
    );
    let literal = format!(
        "description: |\n  {}\n  {}\n",
        "w ".repeat(300),
        "v ".repeat(300)
    );
    kb_owned(
        "kb-budgets-description",
        &[
            ("hex/hex-long/SKILL.md", skill(&long, "body\n")),
            ("hex/hex-exact/SKILL.md", skill(&exact, "body\n")),
            ("hex/hex-loop/SKILL.md", skill(&loop_over, "body\n")),
            ("hex/hex-loopok/SKILL.md", skill(&loop_ok, "body\n")),
            ("hex/hex-wide/SKILL.md", skill(&wide, "body\n")),
            (
                "hex/hex-quoted/SKILL.md",
                skill(&format!("\"{long}\""), "body\n"),
            ),
            (
                "hex/hex-single/SKILL.md",
                skill(&format!("'{long}'"), "body\n"),
            ),
            (
                "hex/hex-folded/SKILL.md",
                format!("---\n{folded}---\nbody\n"),
            ),
            (
                "hex/hex-literal/SKILL.md",
                format!("---\n{literal}---\nbody\n"),
            ),
            (
                "hex/hex-keep/SKILL.md",
                "---\ndescription: >+\n  a\n  b\nname: x\n---\nbody\n".to_owned(),
            ),
            (
                "hex/hex-nofront/SKILL.md",
                format!("description: {long}\nbody\n"),
            ),
            (
                "hex/hex-nodesc/SKILL.md",
                "---\nname: s\n---\nbody\n".to_owned(),
            ),
            (
                "hex/hex-unclosed/SKILL.md",
                format!("---\ndescription: {long}\nbody\n"),
            ),
            (
                "hex/hex-spaces/SKILL.md",
                skill(
                    &format!("{}  {}", "a".repeat(600), "b".repeat(600)),
                    "body\n",
                ),
            ),
            ("hex/agents/long.md", skill(&long, "body\n")),
            ("hex/agents/short.md", skill("short", "body\n")),
            ("hex/agents/nofront.md", "no front matter\n".to_owned()),
        ],
    )
}

fn budget_never() -> Scenario {
    let body = "Never skip.\n\
        Never skip this because it matters.\n\
        NEVER do it.\n\
        Use it, e.g. never twice. Then stop.\n\
        - never use a list item\n\
        - never as a reason, when stated\n\
        Nevertheless is fine and so is nevermore.\n\
        ```\nNever in a fence.\nnever again\n```\n\
        Stop. Never.\n\n\
        Paragraph break never ends\n\nit here.\n\
        i.e. never ever. vs. never. Never? Yes! never!\n";
    let nested = "1. never first\n2. never second since it follows\n   continued never here\n";
    kb(
        "kb-budgets-never",
        &[
            ("hex/hex-a/SKILL.md", &skill("d", body)),
            ("hex/hex-b/SKILL.md", &skill("d", nested)),
            ("hex/hex-state.md", "---\nsummary: Never again\n---\nrule\n"),
        ],
    )
}

fn budget_rule() -> Vec<Scenario> {
    let ten = format!(
        "---\nsummary: s\n---\n# Heading\n\n{}",
        "rule line\n".repeat(10)
    );
    let eleven = format!(
        "---\nsummary: s\n---\n# Heading\n\n{}",
        "rule line\n\n".repeat(11)
    );
    let bare = "rule line\n".repeat(12);
    let many = format!("---\nsummary: s\n---\n{}", "rule\n".repeat(30));
    vec![
        kb_owned("kb-budgets-rule-ten", &[("hex/hex-state.md", ten)]),
        kb_owned("kb-budgets-rule-eleven", &[("hex/hex-state.md", eleven)]),
        kb_owned(
            "kb-budgets-rule-no-front-matter",
            &[("hex/hex-state.md", bare)],
        ),
        kb_owned("kb-budgets-rule-many", &[("hex/hex-state.md", many)]),
        kb(
            "kb-budgets-hex-without-skills",
            &[
                ("hex/notes.txt", "x\n"),
                ("hex/DESIGN.md", "design words here\n"),
            ],
        ),
    ]
}

fn budget_contract_ids() -> Scenario {
    let shipped = "Text C-001 and C-1 and S-001 and I10 and I01.\n\
        abc-C-001 and C-001x and I010 and S-01 and xC-9.\n\
        C-424 is read by nothing; (C-5) and [S-123] and I99.\n";
    kb(
        "kb-budgets-contract-ids",
        &[
            ("hex/hex-a/SKILL.md", &skill("d", shipped)),
            (
                "hex/hex-a/references/deep.md",
                "C-001 again, C-777 unread.\n",
            ),
            ("hex/hex-a/references/sub/deeper.md", "S-900 unread.\n"),
            (
                "hex/hex-a/references/code.py",
                "C-888 in code is out of scope\n",
            ),
            ("hex/agents/w.md", "C-999 agent mention.\n"),
            ("hex/hex-state.md", "---\nsummary: s\n---\nC-998 here.\n"),
            ("hex/DESIGN.md", "C-997 is not shipped markdown.\n"),
            (
                "hex/tests/test_x.py",
                "assert C-001 and C-1 and S-001 and I10 and I01 and C-5 and S-123 and I99\n",
            ),
            ("hex/tests/test_kb.py", "C-424 C-777 fixture quote\n"),
            ("hex/evals/cases/e.json", "{\"id\": \"C-999\"}\n"),
            ("hex/evals/records/r.txt", "C-998 S-900 transcript quote\n"),
            ("hex/tests/__pycache__/x.txt", "C-997 cached\n"),
        ],
    )
}

fn budget_many_ids() -> Scenario {
    let many = format!(
        "C-{}",
        (100..114)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" C-")
    );
    let tail = format!(
        "S-{}",
        (200..212)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" S-")
    );
    let one = format!(
        "C-{}",
        (300..310)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" C-")
    );
    kb_owned(
        "kb-budgets-many-ids",
        &[
            ("hex/hex-a/SKILL.md", skill("d", &format!("{many}\n"))),
            ("hex/hex-b/SKILL.md", skill("d", &format!("{tail}\n"))),
            ("hex/hex-c/SKILL.md", skill("d", &format!("{one}\n"))),
        ],
    )
}

// --- constitution words -----------------------------------------------------

fn design_words() -> Vec<Scenario> {
    let words = |n: usize| format!("{}\n", "w ".repeat(n));
    vec![
        kb_owned("kb-design-5000", &[("hex/DESIGN.md", words(5000))]),
        kb_owned("kb-design-5001", &[("hex/DESIGN.md", words(5001))]),
        kb_owned(
            "kb-design-unicode-space",
            &[(
                "hex/DESIGN.md",
                format!("{}\n", "a\u{a0}b\u{3000}c ".repeat(1700)),
            )],
        ),
        // U+001C separates words in Python, and a no-break join does not
        kb_owned(
            "kb-design-control-separators",
            &[(
                "hex/DESIGN.md",
                format!("{}\n", "a\u{1c}b\u{1d}c ".repeat(1700)),
            )],
        ),
        kb_owned("kb-design-empty", &[("hex/DESIGN.md", String::new())]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lint_text_of_a_failing_corpus_lists_findings_then_the_summary() {
        let sc = all()
            .into_iter()
            .find(|s| s.name == "kb-adr-status")
            .expect("scenario");
        assert!(sc.invocations.iter().any(|i| i.name == "lint-text"));
    }
}
