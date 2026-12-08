# Research: Governance of the research and decision corpus

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-05-31
**Status:** current
**Supersedes:** `adr0009-remote-rights.md`, `discuss-finalize-detection-recipe.md`, `discuss-goal-loop-priorart.md`, `discuss-exec-perf-competitive-sdd.md` (each in part; see Findings F9 to F11 and Open items for which claims)
**Feeds:** adr_0024 (records regime: research header, index, amendment rule), adr_0009 amendment (GitLab required-checks row), adr_0010 C-914 and adr_0022 (fan-out premises), adr_0018 (`/goal` caps), plan_arcana_overhaul Phase 0 package 0.2 and Phase 2
**Method:** 12 inventory workers read 64 of the 96 research files that existed on 2026-11-27 (headers, `git log`, citation greps, `wc`). A synthesis agent header-scanned the other 32 (verdicts marked provisional). 8 sceptics re-read primary vendor docs for the 8 vendor claims the corpus leans on. Three external briefs (governance practice, doc budgeting, knowledge-base rot) returned nothing. Claims marked "re-read" were checked first-hand against the repository.

## Scope

The state of `.agents/research/` and the ADR and plan records that cite it: how fresh each file is, whether freshness is enforced, which files are superseded, which shipped statements contradict their source research, and what a records regime must fix. It is an inventory and governance audit. It does not re-verify vendor facts beyond the eight sceptic checks. The per-file verdicts go to `INDEX.md`.

## Direct answer

- The corpus has moved past its research. No research file was added after 2026-10-04 or edited after the decision it fed, until the eight `*-2026-11.md` files of this round. The directory now holds 104 files.
- Freshness is barely enforced. One reader consumes `Expires:`: `hex/hex-architect/tier-high.md:112-125`. Nothing runs a sweep. No file can say "superseded".
- Verdicts over the 96 older files: 54 keep as dated record, 30 refresh, 11 archive, 1 re-run. 32 of them come from header scans only.
- A refresh must be a new dated file plus a pointer. ADRs and a nox test cite research by line number, so rewriting in place breaks them.
- One shipped statement contradicted its source: `hex/hex-core/references/forge.md:149` at HEAD (GitLab required checks). The source research and a sceptic agree the gate is a project boolean. An uncommitted working-tree edit already rewrites the row.
- Research is not spec. Three recommendations were overruled. An index must record the decision outcome beside each file.
- The fan-out evidence behind depth-1 spawning is old and weak, and one of its headline numbers (200 subagents per session) is refuted.
- The external governance practice questions are still unanswered.

## Findings

Verification tags: **re-read** (read first-hand while writing this file), **worker** (an inventory worker or the synthesis agent read the primary file; not re-read), **sceptic** (a sceptic re-read a primary web source), **header scan** (headers and greps only), **single source**.

### A. Enforcement and metadata

**F1. Expiry has one consumer.** `tier-high.md:114` reads `Expires:` from the cited artifact on disk. An axis is skipped only if the dossier cites a source and that artifact is unexpired. An expired file only makes a future architect run redo that axis. Source: `hex/hex-architect/tier-high.md:112-125`, current tree. Verified: re-read.

**F2. Headers are not machine-parseable.** At least four date forms (`**Date:**`, `Date:`, `- Date:`, `Researched:`) and five expiry layouts, some with prose riders ("2026-12 (...)", "N/A (verbatim...)", "re-run whenever..."). 22 of 96 files have no expiry. 44 share 2027-02-28. No file has Status, Type, Superseded-by, Cited-by or Last-verified. The template (`hex/hex-init/assets/templates/research.md:18`, the Expires line) says "typically 6-12 months out"; in practice almost every file is Date plus 6 months to the day. Source: nine inventory workers. Verified: worker. Counts were not recounted for this file.

**F3. The horizon ignores decay class.** The same six months covers a security landscape (`adr0009-remote-rights.md`: PAT scopes, injection incidents), a tool-flag survey, 1999 HCI literature (`discuss-ux-adjacent.md`) and stdlib facts. `discuss-retro-vendor.md:18` says "sources <2mo old" beside an expiry six months out. Only `adr0012-precedent.md:17` has a claim-level early re-verify. By decay class, `adr0009-remote-rights.md` (dated 2026-08-29) was already due in 2026-11 although its Expires is 2027-02-28. Verified: worker.

**F4. Trigger-style expiries fire silently.** `discuss-retro-recon.md:10` and `discuss-retro-archaeology.md:9` name triggers that fired (commits 353f5da on 2026-10-04 and 999cf3c on 2026-11-27). `hex-loop-roundtrip.md` names `hex/hex-loop/SKILL.md`, changed 2026-11-27; whether the change was behavioural is unchecked. Verified: worker.

**F5. ADR and plan status fields have drifted.** 9 ADRs say Proposed; 8 of those shipped (0012 to 0017, 0019, 0020) and 0007 never did. Five plans are non-terminal: 0003 (review, since 2026-07-22), 0004 (plan-approved), 0005 (review), 0014 (executing), scheduling_recursion (review). `plan_adr_0012...:3` says done while `adr_0012:5` says Proposed. Status headers cannot signal staleness until they are corrected. Later on 2026-11-27 an uncommitted working-tree edit set these headers (0007 Rejected; 0012, 0013 and 0015 Superseded by adr_0020; 0014, 0016, 0017, 0019 and 0020 Accepted). The plan headers were not re-checked. Verified: worker (headers re-checked by the synthesis agent); ADR edit re-read.

### B. Superseded and orphaned content

**F6. Superseded files still read as current.** `discuss-goal-loop-recon.md` is wrong on four "Absent" rows that hex-loop now ships (`goal-prompt.md:14,18`; `SKILL.md:394-407`); its `protocol.md` line refs are dead; its Expires is 2027-03-22. `discuss-retro-recon.md` cites Upkeep at `protocol.md:840-862` (now `:478`) and points at a handover file that no longer exists. The six `discuss-verification-levels-*` files back a discussion parked as superseded by adr_0020 and carry neither expiry nor marker. The six exec-perf scans feed parts of adr_0010 that ADR 0020 overrode. `DESIGN.md:861,1099` carry erratum pointers; the research files carry none. A "superseded / absorbed-into" state is needed more than date refreshes. Verified: worker.

**F7. Line-number citations forbid in-place refresh.** ADR 0011 cites `nox-security.md` at about 38 line-addressed points and `discuss-nox-priorart.md:12,56,63-65`. `test_adversarial_fixture.py:400,442` cites `nox-security.md:348-376`. About 150 `DESIGN.md:NNN` citations exist across `.agents/adrs` (99), `.agents/plans` (37) and `.agents/research` (14); 20 `adr_NNNN...md:N` citations; the published changelog cites "round 26" about 12 times. The working pattern already exists: `plan0011-domain.md` superseded its Addendum 2 without editing it. Sources: synthesis agent; critic pass. Verified: worker; critic counts not recounted.

**F8. The citation graph is hard to grep and leaks out of the bundle.** `.agents/memory/hex.md:66,80,262,414,440,559` (HEAD numbering; uncommitted edits shift them) and `plan_retro.md:106` cite research by brace or glob pattern, so basename counts undercount. Shipped `hex/DESIGN.md:1115` and `hex/CHANGELOG.md:106` cite `.agents/research/rca-...`, a path a consumer of the published bundle cannot resolve. `memory/hex.md` and ADR prose repeat expiry dates, so they can drift from the files. Verified: worker.

### C. Shipped statements against their sources

**F9. GitLab required checks (supersedes `discuss-finalize-detection-recipe.md` in part).** At HEAD, `hex/hex-core/references/forge.md:149` said required checks are read "from the same protected-branches payload". The working tree (uncommitted) now names `only_allow_merge_if_pipeline_succeeds` there. Source research `discuss-finalize-detection-recipe.md:139-145` says GitLab has a project-level boolean `only_allow_merge_if_pipeline_succeeds`, part of `GET /projects/:id`, not a required-checks list. The sceptic confirms the research side: the protected-branches API has no pipeline field; a named per-project required-check list exists only as Ultimate external status checks (`only_allow_merge_if_all_status_checks_passed`), which are external services, not CI jobs. The research text says "Premium+ merge request approval rules"; the sceptic says approval rules are unrelated. The Reporter+ read role in `forge.md:148` was marked "unconfirmed" by the research. Sources: `docs.gitlab.com/api/protected_branches/`, `docs.gitlab.com/api/projects/`, undated pages read 2026-11-27. Verified: re-read (repo text, both versions), sceptic (GitLab docs). Impact: hex-finalize forge detection, run unattended across several repositories. The uncommitted fix still needs a commit and the Reporter+ role check.

**F10. GitHub rulesets endpoint.** The research claims a classic-protected repository returns 200 with `[]` from `GET /repos/{owner}/{repo}/rules/branches/{branch}`. The sceptic found this is inferred, not documented, and not tested live. What the docs state: the endpoint needs Metadata read and returns active rules from rulesets; reading classic protection (`.../branches/{branch}/protection`) needs Administration read and lists 404 as a response. The "404 for non-admins" statement rests on community discussion 24582 (2020-03-19). Verified: sceptic, partly.

**F11. `/goal` caps hard-coded in hex-loop (supersedes `discuss-goal-loop-priorart.md` in part).** `hex/hex-loop/SKILL.md:7-18` encodes a 4,000-character budget, from `discuss-goal-loop-priorart.md:19-26` (2026-09-22). The I7 periodic re-check in `hex/hex-loop/assets/goal-prompt.md:18` relies on the 3-idle-check-in limit (priorart:26,80). At HEAD `SKILL.md:392` said "client list verified 2026-09-23"; the working tree now says "goal-command facts verified 2026-11-27" (`:397`). Forge facts carry no date. Sceptic result: the 4,000-character cap and three idle check-ins hold, with qualifiers (see Sceptic corrections). Page `code.claude.com/docs/en/goal`, undated, mentions v2.1.269. Verified: sceptic, partly. Provenance stamps in shipped skills are rare and cover one fact class each.

**F12. Overruled recommendations.** `finalize.md:281` deliberately does not issue `--force-if-includes`, which `adr0009-failure-modes.md:75-106` recommends. adr_0003 chose six keys plus tier files over the research's five keys (`adr_0003:126`). The owner reaffirmed nox-init over a unanimous council (`discuss-nox-bundle-council.md`). Verified: re-read for `finalize.md:281`; worker for the rest.

### D. Staleness that matters now

**F13. Two files expire 2026-11-30.** `nox-security.md:13-27` and `plan0011-domain.md:18-22`, both on fast-moving vendor CLI and policy facts. Claude and Codex flags were re-pinned 2026-11-27 (`claude.py:101` is 2.1.332, `codex.py:199` is 0.166.0) through the contract tier, but commit da5ee2c made that tier manual-only. OpenCode is pinned at 1.18.22 (`opencode.py:98`), last probed 2026-09-04. The subscription-OAuth claims (`nox-security.md:429-470`) are encoded nowhere in `nox/`. `codex.py:72` (a live probe) contradicts `plan0011-domain.md:150-155` on how sandbox denials appear in Codex output. Refresh is routed to `nox-security-2026-11.md`. Verified: worker.

**F14. Fan-out evidence is weak and old.** Claims to re-verify first: `discuss-mode-mechanics.md:40-41` (caps of 20 concurrent, 200 per session, depth 3; vendor docs, 2026-08-27); `discuss-exec-perf-competitive-swarm.md` ("depth-1 converged" is an absence claim from unpinned GitHub repositories); `-competitive-products.md` (Cursor one-level nesting and an 8-agent cap, from third-party aggregators); `-community-orchestration.md` (7 to 10x cost multipliers, single-practitioner self-reports, as the file says). ADR 0010 C-914 and `DESIGN.md:981` (depth-1) lean on these. Refresh is routed to `parallelism-at-scale-2026-11.md`. Verified: worker; the 200 figure is refuted by a sceptic.

**F15. Core evidence is outside the repository.** `rca-review-fix-loop-wall-clock.md` is the most-cited root document (3 ADRs, 3 plans, `DESIGN.md`, `CHANGELOG.md`). It and both `*-archaeology.md` files rest on local agent logs and memory files and on other repositories. The RCA has no expiry and does not say it measured pre-0.4 hex. Verified: worker.

**F16. Retractions are fragile.** The arXiv:2606.19544 figure is struck through at `discuss-nox-priorart.md:87`. The warning is copied into `memory/hex.md:914` and the plan, but the unverified body text stays. Verified: worker.

**F17. Corpus size.** About 211k words of research and about 302k of ADRs. Largest: adr_0012 (34,963 words), adr_0013 (31,589), adr_0011 (28,943). Two research files near 11k words (`swarm-customization-and-config.md`, `nox-security.md`). No reading budget exists. Verified: worker (`wc`).

### E. Inventory verdicts (summary)

Full table goes to `INDEX.md`.

| Verdict | Files |
|---|---|
| Refresh first | `adr0009-remote-rights`, `discuss-finalize-detection-recipe`, `discuss-goal-loop-priorart`, `discuss-mode-mechanics`, the three fan-out exec-perf files, `nox-security`, `discuss-nox-priorart`, `discuss-nox-vendor` |
| Archive | `discuss-goal-loop-recon`, `discuss-retro-recon`, `adr0009-hex-compat`, six `discuss-verification-levels-*` (provisional) |
| Re-run | `hex-loop-roundtrip` (trigger likely fired; provisional) |
| Refresh, header scan only | `harness-capability-landscape` (oldest vendor scan, 2026-07-19), `nested-execution-tooling`, `openspec-framework-analysis` (v1.6.0 against v1.9+), `spec-federation-multi-repo` (before plan_0004 runs), `suborchestration-telemetry-precedent`, `retro-domain`, `retro-technology`, `plan-hex-loop-harness-wrappers`, `rule-context-budgets` |

The eight new `*-2026-11.md` files supersede part of these per the Appendix B manifest; this file's four are listed in Metadata.

## Sceptic corrections

Eight claims from the synthesis were checked against primary pages on 2026-11-27. None of the pages shows an edit date, so every "as documented <date>" in the synthesis is unverified.

| Claim | Verdict | What is true |
|---|---|---|
| Claude Code caps background subagents at 20 concurrent and 200 per session, depth 3 | **refuted** | Concurrent subagents (not only background) are limited to 20 by default (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`, v2.1.217+; ultracode sessions exempt). "There's no limit on the total number of subagents Claude can spawn over a session." Default depth is 3 layers below the main conversation (`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`). Source `code.claude.com/docs/en/sub-agents`. |
| `claude -p` disables workspace trust, so repo hooks and `.mcp.json` load | partly | Without `--bare`, `-p` shows no trust dialog and no per-server prompt, so project hooks run and `.mcp.json` servers connect in a never-trusted folder. Project `permissions.allow` and `additionalDirectories` are not applied (stderr warning); subagent-frontmatter hooks, `@skills-dir` plugins and `headersHelper` are skipped. With `--bare`, project hooks and `.mcp.json` do not load. Sources `code.claude.com/docs/en/headless`, `.../security`, `.../permissions`. |
| `/goal`: 4,000-char cap, small model reads only the transcript, 3 idle check-ins | partly | 4,000 characters holds. A small fast model (Haiku-class) judges and calls no tools. At most 3 idle check-ins between user prompts, interactive only, v2.1.246+; then idle check-ins pause until the next prompt and the goal stays set. Separately, 3 automatic retries after transient errors pause the goal. Whether a skill invocation inside the condition executes is undocumented. |
| Codex `exec review` has no `-s`; `-c sandbox_mode=read-only` is the only read-only gate | partly | Confirmed on codex-cli 0.172.0 (0.144 to 0.152 not checked). Bare `codex exec` also accepts `-s read-only`, so `-c` is not the only gate there. |
| GitLab: no per-job required checks; gating is the project boolean | partly | See F9. A named required-check list exists as Ultimate external status checks; Premium approval rules are unrelated. |
| GitHub rules endpoint returns 200 with `[]` for classic protection | partly | See F10. Inferred, not documented, not tested. |
| Anthropic bars consumer subscription OAuth in third-party tools | partly | Third-party developers may not offer Claude.ai login, collect credentials, or route requests through plan credentials for users; products should use API keys. The announced Agent SDK, `claude -p` and third-party-app usage changes were paused on 2026-06-15; as of the 2026-10-07 notice those still draw from the plan's limits when signed in with a plan. An individual using the unmodified Claude Code binary or SDK with their own login is not barred. The two cited edit dates (2026-05-19, 2026-06-16) are unverified; the cited consumer-terms page does not mention OAuth. Sources `support.claude.com/en/articles/15036540`, `.../13189465`, `code.claude.com/docs/en/legal-and-compliance`. |
| OpenCode: project config outranks `OPENCODE_CONFIG`; `--auto` is the only permission flag | **unverifiable** | The cited pages (docs now for OpenCode 2.x) never mention `OPENCODE_CONFIG`, `OPENCODE_CONFIG_CONTENT`, `--auto` or `opencode run` flags. Documented: system or managed config overrides project config. Check with `opencode run --help` and the config source. |

Corrections to the synthesis itself:

- Finding "the GitLab inconsistency is medium confidence": the inconsistency is certain and the research side is sceptic-confirmed; the remaining doubt is the Reporter+ read role.
- The synthesis called the fan-out caps "stale and weak, truth unknown". The 200-per-session cap is now known false.

## Open items

1. **External governance practice, unanswered.** Three questions: ADR and research governance practice in 2026 (MADR successors, review-by dates, staleness tooling), agent-readable doc budgeting, knowledge-base rot. Needs one pass reading primary sources. Until then, header schema and size limits rest on repository evidence only.
2. **Vendor claims not re-verified.** Not checked by anyone: `adr0009-remote-rights.md` (PAT scope names, `gh` default scopes, injection incidents, 2026-09 to 2026-11), `discuss-exec-perf-competitive-sdd.md` (OpenSpec, spec-kit, Spec Kitty parallelism), `discuss-mode-mechanics.md` hooks and plan-mode entry, Cursor nesting cap, cost multipliers. This file supersedes those two named files only for the corrections above; their remaining claims are due, not refreshed.
3. **OpenCode config precedence** is unverifiable from docs. Needs `opencode run --help` on a machine with the launcher.
4. **Whether Codex 0.153 to 0.166 changed how sandbox denials appear.** Paid captures are at 0.144.1.
5. **`hex-loop-roundtrip` trigger.** Diff `hex/hex-loop` since 2026-09-23 to see whether the change was behavioural.
6. **32 header-scan-only verdicts** (marked provisional in `INDEX.md`) need a full read before any archive move.
7. **Plan status flips.** The five non-terminal plans need an owner decision on status; a sweep cannot infer it. The ADR headers were set in an uncommitted edit and need a commit.
8. **Archive mechanics.** Stub files (one line, pointer to the successor) keep ADR line anchors alive; moving files breaks them. Not tested.
9. **Proposed schema** (not decided here): one header with Date, Expires or trigger, Status (record, current, superseded-by, archived), Supersedes, Feeds, Decay class, Last-verified; a read-only sweep listing expired files, fired triggers and ADR-against-plan drift. Authority sits with adr_0024.
10. **Manifest gap.** `research-governance-practice-2026.md` and `research-corpus-index.md` were proposed by the synthesis; Appendix B replaces the second with `INDEX.md` and has no row for the first.

## Sources

Repository (state at 2026-11-27):

- `.agents/research/` (104 files; the 96 inventoried files are those present before the eight `*-2026-11.md` files)
- `hex/hex-architect/tier-high.md:112-125`
- `hex/hex-core/references/forge.md:148-149`
- `hex/hex-core/references/finalize.md:281`
- `hex/hex-loop/SKILL.md:7-18`
- `hex/hex-init/assets/templates/research.md`
- `.agents/research/discuss-finalize-detection-recipe.md:139-145`, `adr0009-failure-modes.md:75-106`, `nox-security.md`, `plan0011-domain.md`, `discuss-nox-priorart.md:87`
- `.agents/memory/hex.md`, `.agents/plans/plan_arcana_overhaul.md` (Appendix B manifest)
- commits da5ee2c, 353f5da, 999cf3c

Web (sceptics, read 2026-11-27, pages undated unless noted):

- https://code.claude.com/docs/en/sub-agents
- https://code.claude.com/docs/en/headless
- https://code.claude.com/docs/en/security
- https://code.claude.com/docs/en/goal
- https://code.claude.com/docs/en/legal-and-compliance
- https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan
- https://support.claude.com/en/articles/13189465-log-in-to-your-claude-account
- https://www.anthropic.com/legal/consumer-terms (effective 2025-10-08)
- https://docs.gitlab.com/api/protected_branches/
- https://docs.gitlab.com/api/projects/
- https://docs.github.com/en/rest/repos/rules?apiVersion=2022-11-28
- https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens?apiVersion=2022-11-28
- https://github.com/orgs/community/discussions/24582 (2020-03-19)
- https://opencode.ai/docs/config/
- https://developers.openai.com/codex/config-reference
