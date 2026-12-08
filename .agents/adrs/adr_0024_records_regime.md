# ADR: Records regime: a current-state constitution, frozen history, a research index

## Metadata

**Status:** Accepted (owner rulings of 2026-11-27 and approval of plan_arcana_overhaul.md the same day; not yet implemented)
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`../plans/plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) (Principle 4, component Records, Decision records, Phase 2, Appendix B) · sibling ADRs [0022](adr_0022_runtime_stance.md) (runtime stance), [0023](adr_0023_measured_runs.md) (measured runs), [0025](adr_0025_spine.md) (spine), [0026](adr_0026_instruction_budgets_agents.md) (instruction budgets), [0027](adr_0027_nox_launch_capability_probes.md) (nox probes) · evidence: [`constitution-audit-2026-11.md`](../research/constitution-audit-2026-11.md), [`adr-audit-2026-11.md`](../research/adr-audit-2026-11.md), [`research-governance-2026-11.md`](../research/research-governance-2026-11.md), [`context-memory-2026-11.md`](../research/context-memory-2026-11.md)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified below (it replaces the round-append form of `hex/DESIGN.md` on the owner's "current-state constitution" ruling)
**Domain Tags:** devops (records)
**Supersedes:** no ADR, and no row of the plan's table of replaced rules; for the new file it replaces the round-append convention (`hex/DESIGN.md:797-800`, `:866-868`, `:2030-2032`), which stays true of the frozen history

## Context

Principle 4 of the plan says records state what is true now. They do not.

- `hex/DESIGN.md` has 25.9k words in 2,741 lines. About 66 live rules fit
  in about 3.5k words. About 55% of the lines are history: rounds 17 and 20
  are dead, rounds 12, 14, 15 and 18 mostly. Eleven sections read as live
  with no pointer, or a partial one, to the round that overrode them; rounds
  8, 13 and 19 have none.
- The amendment bar was bent at least seven times. Round 1 was edited in
  place (`hex/DESIGN.md:13-21`, `:250-253`). Rounds 13 and 15 shipped before
  their record. Round 16 was an owner override without measurement
  (`:1400-1407`). Round 26 waived the measured run (`:2654-2658`). The
  `hex-state.md` body is 19 lines against a 14-line cap. The "frozen v1"
  config vocabulary is v5.
- Twelve contradictions are open, among them: the adversary waits against
  "never wait"; three against four orchestrators; what `max` means after
  round 25; federation under pipelines; `adversary-timeout` can only lower.
- Gate readers load the file whole: about 34k tokens per reader, 70k to
  140k per plan-and-review cycle. hex-architect never applies the gate. The
  file breaches the documented targets for always-read text, and large
  irrelevant context measurably lowers quality.
- ADR status drifted. ADRs 0012 to 0017, 0019 and 0020 said Proposed while
  their rounds bound. 0010, 0013 and 0015 said "Superseded By: N/A" although
  0020 superseded them. 0009 C-801 and 0011 C-1032 flipped with no record.
  About 40% of the ADR text (120k of 302k words) describes machinery that
  ADR 0020 deleted. Package 0.3 set these values by hand; nothing keeps
  them true.
- Research has no lifecycle. No file was added after 2026-10-04 until this
  round. `Expires:` has one reader (`hex-architect/tier-high.md:112-125`).
  22 files have no expiry, 44 share 2027-02-28, and there are four date
  forms and five expiry layouts. No file can say "superseded", so
  superseded files read as current. Three research recommendations were
  overruled (`--force-if-includes`, the config key count, nox-init), and
  nothing beside the research records that.
- Records cite each other by line. About 150 `DESIGN.md:NNN` citations
  exist (`.agents/adrs` 99, `.agents/plans` 37, `.agents/research` 14), plus
  20 `adr_NNNN…md:N` citations. ADR 0011 points about 38 times into
  `nox-security.md`; `nox/tests/acceptance/test_adversarial_fixture.py:400,442`
  does too. The published changelog names "round 26" about 12 times.

## Decision Drivers

- The owner's ruling: a current-state constitution.
- Gate reads must shrink without losing a live rule.
- Existing line citations must keep their meaning with no rewrite.
- A record's status must be checkable by a tool, not by memory.
- Research must show its age and what replaced it, and must not bind on
  its own.

## Considered Options

The audit listed five consolidation options, A to E; B is chosen with two
changes (Decision items 2 and 4). Three further options were considered.

### Option A: status quo plus pointer hygiene

Add the missing pointers and fix the ADR statuses. Rejected. The file keeps
growing by about 1k words per round, readers still load 26k words, and the
first four contradictions persist.

### Option C: a live section at the top, rounds kept below

Rejected. The same rule then exists twice in one file, which breaks the
single-source rule C-923 unless the rounds are marked non-binding. Readers
still load everything unless the gate stops after the top section.

### Option D: a thin decisions index (rule, owning hex-core file, ADR)

Rejected. `DESIGN.md` would stop carrying the principles that the gate
checks against, and the index risks hidden duplication with the
references.

### Option E: rule ids with status fields and a generator script

Rejected. The audit rejected it as a second executable beside `retro.py`.
ADR 0025 lifts that rule, but the cost stands: more tooling, and an id on
every rule, where ids are the fragile class under instruction stacking
(346 contract-id mentions) and ADR 0026 keeps ids only where a test or lint
reads them. `kb lint` covers what is checkable.

### Keep appending rounds

Rejected. This produced the 55% history, the seven bends and the eleven
unpointed overrides.

### Rewrite every line citation

Rejected. About 170 line citations (150 into `DESIGN.md`, 20 into ADRs)
would change, each a chance of error, in records whose text is true as of
their date. Freezing the old
file with its line numbers keeps every citation correct at no cost.

### Delete the history

Rejected. About 150 citations would lose their target, and the rationale
and rejected options of 26 rounds would be reachable only through git.

## Decision Outcome

**Chosen Option:** option B of the audit, with the old file frozen whole.

1. **Current-state constitution.** `hex/DESIGN.md` is rewritten as a
   current-state file of at most 5,000 words. It states each live rule
   once, as true now. It holds a numbers table, and each row names its
   source: an ADR, a measured run per ADR 0023, or a dated owner override.
   The width row's source is the owner override of ADR 0022.
2. **Frozen history.** Before the rewrite, the old file is copied whole and
   verbatim to `.agents/history/hex-design-2026-11.md`. The copy is never
   edited. Gates do not read it.
3. **Citations resolve there.** The line numbers in the copy equal those in
   the old file, so every existing `DESIGN.md:NNN` citation keeps its
   meaning there. One line in the new file says so. No citation is
   rewritten. Round names such as "round 26" resolve to the same sections.
   New records cite the current-state file by section heading, never by
   line. The link check covers `hex/` only; the frozen copy is exempt,
   since its relative links were written for `hex/`.
4. **Amendment rule.** A rule changes by an edit of the current-state file
   in the same change as an ADR or a dated owner override that records it.
   No round is appended. A number changes only as ADR 0023 item 3 states.
5. **ADR status.** The first word of an ADR's Status is one of Proposed,
   Accepted, Rejected, Deprecated or Superseded. A partial supersession
   stays Accepted and names the superseding ADR in its note, the form
   package 0.3 applied. A Superseded status agrees with the record's
   `Superseded By` field and with the successor's `Supersedes` line.
   `hex.py kb lint` checks this in CI.
6. **Line-neutral edits.** A file that others cite by line is edited
   line-neutrally: a field value changes in place, notes go at the end.
   This applies to ADRs, plans and research.
7. **Research header.** A research file carries the template's `Date` and
   `Expires`, plus `Status`, `Supersedes` and `Feeds`. Status values are
   current, record, superseded-by (with the new file's name) and archived.
   An older file gets at most one line-neutral change: where a new file
   supersedes it and its `Expires` still lies in the future, that value is
   replaced in place by the supersession date and the new file's name.
   Nothing is re-dated without a re-check.
8. **Refresh.** A refresh is a new dated file. The old file is never
   rewritten in place.
9. **Index.** `.agents/research/INDEX.md` is the entry point. It has one
   row per file: date, status, decisions fed, and the decision outcome
   beside the research.
10. **Research is evidence, not a decision.** A research recommendation
    binds only through an ADR or the constitution. An overruled
    recommendation shows as such in `INDEX.md`.
11. **Contradictions.** Each of the twelve contradictions is resolved in
    the rewrite or listed open with an owner.

### Consequences

**Positive:**

- Gate reads drop by about 85%, from about 34k tokens per reader to a file
  of at most 5,000 words.
- Every live rule exists once and is true now; history stays reachable.
- No existing citation breaks, and none is edited.
- Status drift and research age become lint failures, not audit findings.
- Each number names why it holds.

**Negative:**

- One consolidation pass with a risk of lossy restatement; the Phase 2 exit
  check guards it.
- Two files answer to the name "DESIGN"; a reader must know which one a
  citation means.
- `kb lint` is new code to maintain.

**What changes for users:** nothing ships. `hex/DESIGN.md` is not a bundle
member; it governs how hex is built. Contributors read a smaller file,
change a rule together with its record, and find research through
`INDEX.md`.

## Supersedes and amends

- Supersedes no ADR in whole or in part. The plan's table of replaced rules
  has no row for this ADR.
- Replaces, for the new file, the round-append convention: supersession by
  erratum pointer with bytes intact (`hex/DESIGN.md:699`, `:797-800`,
  `:866-868`, `:2030-2032`) and in-place amendment of live locks only
  (`:951-956`, `:1012`). These stay true of the frozen history.
- Carries ADR 0023's amendment of `hex/DESIGN.md:2619-2621` (the amendment
  bar) into the new file.
- Replaces the stale header at `hex/DESIGN.md:3-5` ("Working notes",
  "Not published; v0.1 content is in progress").
- `hex/DESIGN.md` is not edited in Phase 0; the rewrite is Phase 2.

## Validation

- [ ] Phase 2 exit: each live rule of the old file maps to the new file or
  to a recorded deletion.
- [ ] Phase 2 exit: the twelve contradictions are resolved or listed open
  with an owner.
- [ ] Phase 2 exit: `kb lint` green, with ADR status, research headers and
  the 5,000-word cap checked.
- [ ] The history copy is byte-identical to `hex/DESIGN.md` at the commit
  before the rewrite.
- [ ] Every row of the numbers table names a source.
- [ ] Phase 0 exit: every ADR status is true that day (package 0.3).

## Open points

- No spike bears on this ADR.
- The constitution audit names five of the twelve contradictions. Phase 2
  must list the other seven before it can close them.

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-11-27 | Michael Herwig / Claude | Initial record from the approved overhaul plan |
