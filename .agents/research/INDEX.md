# Research index

## Metadata

**Date:** 2026-11-27
**Expires:** N/A (living index; regenerate whenever a research file is added or a status changes)
**Status:** current
**Supersedes:** none
**Feeds:** adr_0024 (records regime), plan_arcana_overhaul Phase 0 package 0.2

## How to read this index

Research is evidence, not a decision. A file here records what was found, when and how. The decision lives in an ADR; where the ADR overruled the research, the last column says so.

Header fields of a research file:

| Field | Meaning |
|---|---|
| Date | When the findings were gathered. Claims are no newer than this. |
| Expires | When to distrust the findings. Usually a date; some files use a trigger ("re-run whenever X changes") or N/A. The only code that reads it is `hex/hex-architect/tier-high.md:112-125`, which skips a research axis only if the cited file is unexpired. |
| Status | The state words below. Only the new `*-2026-11.md` files carry the field; older files are classified here. |
| Supersedes | Older files the new file replaces, in whole or in part. |
| Feeds | The ADRs and plans the file informs. |

Status words used in the tables:

| Status | Meaning |
|---|---|
| current | Gathered in the 2026-11 round and unexpired. |
| record | Kept as a dated record. Read it for history and method, not for current vendor or tool facts. |
| superseded-by F | F replaces the whole file. |
| superseded-in-part-by F | F replaces some claims; the file's Expires line now reads 2026-11-27 and names F. The rest of the file stands as a dated record. |
| archived | Do not read for current facts. The file stays in place so that ADR line anchors resolve. No stub was written. |
| stale: reason | The file needs a refresh and no 2026-11 file covers it. |

Rules:

- A refresh is a new dated file. Older files are not rewritten, because ADRs and tests cite them by line number. The one permitted change is the date token on the Expires line, replaced line-neutrally by `2026-11-27 (superseded ...; was <old date>)`.
- An old file with no Expires line, or an Expires line without a date (trigger or N/A), keeps its header unchanged. Its status here is the only marker.
- The dagger marks a verdict taken from a header scan, not a full read. Treat it as provisional until the file is read before any archive move.
- `Feeds` lists ADR numbers. "via plan_X" means the plan fed the ADR and the research fed the plan.

Source of the old-file verdicts: the R1 inventory of 96 files (workflow of 2026-11-27) and the 2026-11 files' own Supersedes lines. Where they disagree, the 2026-11 file's header wins.

## New files (2026-11 round)

| File | Date | Status | Decisions fed (ADR) | Decision outcome |
|---|---|---|---|---|
| [adr-audit-2026-11.md](adr-audit-2026-11.md) | 2026-11-27 | current | 0007, 0008, 0011, 0020 | |
| [agentic-lifecycles-2026-11.md](agentic-lifecycles-2026-11.md) | 2026-11-27 | current | 0002, 0004, 0009, 0010, 0013, 0014, 0016, 0017, 0020, 0022 | |
| [authoring-guidance-2026-11.md](authoring-guidance-2026-11.md) | 2026-11-27 | current | 0001, 0008, 0014 | |
| [claude-code-primitives-2026-11.md](claude-code-primitives-2026-11.md) | 2026-11-27 | current | 0001, 0013, 0018, 0020 | |
| [code-vs-prose-2026-11.md](code-vs-prose-2026-11.md) | 2026-11-27 | current | 0022, 0025 | |
| [constitution-audit-2026-11.md](constitution-audit-2026-11.md) | 2026-11-27 | current | 0020 | |
| [context-memory-2026-11.md](context-memory-2026-11.md) | 2026-11-27 | current | 0014, 0022, 0026 | |
| [discussion-elicitation-2026-11.md](discussion-elicitation-2026-11.md) | 2026-11-27 | current | 0008, 0018, 0022, 0026 | |
| [distribution-enforcement-2026-11.md](distribution-enforcement-2026-11.md) | 2026-11-27 | current | 0008 | |
| [eval-bakeoff-review-2026-11.md](eval-bakeoff-review-2026-11.md) | 2026-11-27 | current | 0023 | |
| [eval-baseline-execute-2026-11.md](eval-baseline-execute-2026-11.md) | 2026-11-27 | current | 0020, 0023 | |
| [eval-native-execute-2026-11.md](eval-native-execute-2026-11.md) | 2026-11-27 | current | 0023 | |
| [evals-measurement-2026-11.md](evals-measurement-2026-11.md) | 2026-11-27 | current | 0020, 0021, 0023 | |
| [field-evidence-2026-11.md](field-evidence-2026-11.md) | 2026-11-27 | current | 0021 | |
| [goal-loops-2026-11.md](goal-loops-2026-11.md) | 2026-11-27 | current | 0018 | |
| [grim-0.17-hooks-settings-mods-2026-11.md](grim-0.17-hooks-settings-mods-2026-11.md) | 2026-11-27 | current | 0008, 0013, 0022 | |
| [grim-0.17-kinds-and-clients-2026-11.md](grim-0.17-kinds-and-clients-2026-11.md) | 2026-11-27 | current | none (plan phases 4 to 7) | |
| [grim-0.17-packaging-and-dogfood-2026-11.md](grim-0.17-packaging-and-dogfood-2026-11.md) | 2026-11-27 | current | 0008, 0011, 0013, 0021 | |
| [hex-anatomy-2026-11.md](hex-anatomy-2026-11.md) | 2026-11-27 | current | 0025, 0026 | |
| [hex-loop-roundtrip-2026-11.md](hex-loop-roundtrip-2026-11.md) | 2026-11-27 | current | 0018 | Re-run of hex-loop-roundtrip. dropped: 0 in both examples; pastes measured 3,420 and 3,768 of 4,000. |
| [model-effort-routing-2026-11.md](model-effort-routing-2026-11.md) | 2026-11-27 | current | 0001 | |
| [nox-landscape-2026-11.md](nox-landscape-2026-11.md) | 2026-11-27 | current | 0011, 0027 | |
| [nox-pins-and-launch-2026-11.md](nox-pins-and-launch-2026-11.md) | 2026-11-27 | current | 0011, 0027 | |
| [nox-security-2026-11.md](nox-security-2026-11.md) | 2026-11-27 | current | 0011, 0027 | |
| [parallelism-at-scale-2026-11.md](parallelism-at-scale-2026-11.md) | 2026-11-27 | current | 0013, 0020 (and the unnumbered width ADR) | |
| [phase4-spikes-2026-11.md](phase4-spikes-2026-11.md) | 2026-11-27 | current | 0022, 0025, 0026 | |
| [premise-check-2026-11.md](premise-check-2026-11.md) | 2026-11-27 | current | 0016, 0017, 0020 | |
| [research-governance-2026-11.md](research-governance-2026-11.md) | 2026-11-27 | current | 0009, 0010, 0018, 0022, 0024 | |
| [review-verify-land-learn-2026-11.md](review-verify-land-learn-2026-11.md) | 2026-11-27 | current | 0020, 0021 | |
| [security-2026-11.md](security-2026-11.md) | 2026-11-27 | current | 0009, 0011, 0018, 0019, 0021 | |
| [supervision-2026-11.md](supervision-2026-11.md) | 2026-11-27 | current | 0004, 0009, 0013, 0018 | |

## Older files

| File | Date | Status | Decisions fed (ADR) | Decision outcome and notes |
|---|---|---|---|---|
| [adr0009-failure-modes.md](adr0009-failure-modes.md) | 2026-08-29 | superseded-in-part-by security-2026-11.md | 0009 | Recommendation (2), issue `--force-if-includes`, overruled: `finalize.md:281` deliberately omits it. Section 2 superseded by security-2026-11 (C-812). |
| [adr0009-hex-compat.md](adr0009-hex-compat.md) | 2026-08-29 | archived | 0009 | R1 archive: internal audit of hex contract collisions at adr_0009 design time; adr_0009 is Accepted and shipped. |
| [adr0009-remote-rights.md](adr0009-remote-rights.md) | 2026-08-29 | superseded-in-part-by research-governance-2026-11.md and review-verify-land-learn-2026-11.md | 0009 | R1 refresh first. PAT scopes, `gh` default scopes and injection incidents are not re-verified (research-governance open item 2); only the GitLab and GitInject lines are covered. |
| [adr0010-compat.md](adr0010-compat.md) | 2026-08-30 | record | 0010 | adr_0010 later Superseded by adr_0020. |
| [adr0010-operability.md](adr0010-operability.md) | 2026-08-30 | record | 0010 | adr_0010 later Superseded by adr_0020. |
| [adr0010-tooling.md](adr0010-tooling.md) | 2026-08-30 | stale: R1 refresh: tool and CI-runner survey of 2026-08-30 with thin Rust and Bazel coverage; no 2026-11 file lists it as superseded | 0010 | adr_0010 later Superseded by adr_0020. |
| [adr0012-precedent.md](adr0012-precedent.md) | 2026-09-05 | superseded-in-part-by model-effort-routing-2026-11.md | 0012 | adr_0012 later Superseded by adr_0020. Lines 51, 57 and 59 and the line-81 adaptive-thinking claim are re-priced in model-effort-routing; the rest stands. |
| [adr0012-risk-flags.md](adr0012-risk-flags.md) | 2026-09-05 | record | 0012 | adr_0012 later Superseded by adr_0020 (removed in 0.5.1). |
| [adr0012-risk-scoring.md](adr0012-risk-scoring.md) | 2026-09-05 | record | 0012 | adr_0012 later Superseded by adr_0020 (removed in 0.5.1). |
| [discuss-anthropic.md](discuss-anthropic.md) | 2026-08-28 | superseded-in-part-by authoring-guidance-2026-11.md | 0008 | R1 refresh: vendor claims at lines 8, 44 and 52. |
| [discuss-competitive-delta.md](discuss-competitive-delta.md) | 2026-08-28 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0008 | R1 keep (star-count snapshot). |
| [discuss-exec-perf-adjacent-buildsystems.md](discuss-exec-perf-adjacent-buildsystems.md) | 2026-08-30 | superseded-in-part-by parallelism-at-scale-2026-11.md | 0010 | Feeds adr_0010 parts that adr_0020 overrode. R1 keep. |
| [discuss-exec-perf-adjacent-cidag.md](discuss-exec-perf-adjacent-cidag.md) | 2026-08-30 | record | 0010 | Feeds adr_0010 parts that adr_0020 overrode. R1 keep. |
| [discuss-exec-perf-adjacent-increview.md](discuss-exec-perf-adjacent-increview.md) | 2026-08-30 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0010 | Feeds adr_0010 parts that adr_0020 overrode. R1 keep (backs a live anchor). |
| [discuss-exec-perf-community-orchestration.md](discuss-exec-perf-community-orchestration.md) | 2026-08-30 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0010 | R1 refresh: fan-out cost multipliers and concurrency capping rest on single-practitioner reports. |
| [discuss-exec-perf-community-reviewloops.md](discuss-exec-perf-community-reviewloops.md) | 2026-08-30 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0010 | Feeds adr_0010 parts that adr_0020 overrode. R1 keep. |
| [discuss-exec-perf-community-testtime.md](discuss-exec-perf-community-testtime.md) | 2026-08-30 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0010 | R1 archive once adr_0020 is Accepted (it is). |
| [discuss-exec-perf-competitive-products.md](discuss-exec-perf-competitive-products.md) | 2026-08-30 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0010 | R1 refresh: Cursor one-level nesting and 8-agent cap come from third-party aggregators. ADR 0010 C-914 and DESIGN.md:981 lean on this family. |
| [discuss-exec-perf-competitive-sdd.md](discuss-exec-perf-competitive-sdd.md) | 2026-08-30 | superseded-in-part-by agentic-lifecycles-2026-11.md and research-governance-2026-11.md | 0010 | R1 keep, refresh if re-cited. OpenSpec, spec-kit and Spec Kitty parallelism claims are not re-verified. |
| [discuss-exec-perf-competitive-swarm.md](discuss-exec-perf-competitive-swarm.md) | 2026-08-30 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0010 | R1 refresh: 'depth-1 converged' is an absence claim from unpinned repositories. |
| [discuss-exec-perf-priorart.md](discuss-exec-perf-priorart.md) | 2026-08-30 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0010 | Feeds adr_0010 parts that adr_0020 overrode. R1 keep. |
| [discuss-finalize-branch-automation.md](discuss-finalize-branch-automation.md) | 2026-08-29 | stale: R1 refresh (low): forge branch-automation claims of 2026-08-29; no 2026-11 file covers them | 0009 | R1 refresh (low priority). |
| [discuss-finalize-changelog-frameworks.md](discuss-finalize-changelog-frameworks.md) | 2026-08-29 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0009 | R1 keep. |
| [discuss-finalize-detection-recipe.md](discuss-finalize-detection-recipe.md) | 2026-08-29 | superseded-in-part-by research-governance-2026-11.md | 0009 | R1 refresh: lines 139-145 (GitLab has no named required-check list) contradict the shipped `forge.md:149` (research-governance F9). |
| [discuss-finalize-rewrite-timing.md](discuss-finalize-rewrite-timing.md) | 2026-08-29 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0009 | R1 keep. |
| [discuss-finalize-series-shape-rules.md](discuss-finalize-series-shape-rules.md) | 2026-08-29 | record | 0009 | R1 keep. |
| [discuss-finalize-teams-adaptive-tools.md](discuss-finalize-teams-adaptive-tools.md) | 2026-08-29 | record | 0009 | R1 keep; recheck the Renovate and Mergify claims. |
| [discuss-finalize-teams-agent-field.md](discuss-finalize-teams-agent-field.md) | 2026-08-29 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0009 | R1 refresh: the absence claim 'no tool auto-detects team conventions' is the first to break. |
| [discuss-finalize-teams-oss-landscape.md](discuss-finalize-teams-oss-landscape.md) | 2026-08-29 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0009 | R1 keep (slow-moving contributor policy). |
| [discuss-finalize-teams-policy-surfaces.md](discuss-finalize-teams-policy-surfaces.md) | 2026-08-29 | stale: R1 refresh before any change to finalize detection: GitHub ruleset, merge-queue, DCO and bot-config claims; no 2026-11 file covers them | 0009 | R1 refresh before detection changes; cited by the detection recipe (research-to-research). |
| [discuss-github.md](discuss-github.md) | 2026-08-28 | record | 0008 | R1 keep, or archive once adr_0008 rules ship in hex-discuss; star counts are point-in-time. |
| [discuss-goal-loop-archaeology.md](discuss-goal-loop-archaeology.md) | 2026-09-22 | record | 0018 (via plan_hex_loop) | R1 keep. |
| [discuss-goal-loop-community.md](discuss-goal-loop-community.md) | 2026-09-22 | superseded-in-part-by goal-loops-2026-11.md | 0018 (via plan_hex_loop) | R1 keep (issue states stale). |
| [discuss-goal-loop-examples.md](discuss-goal-loop-examples.md) | 2026-09-23 | record | 0018 | Verbatim intent baselines; expiry N/A; stays valid (goal-loops-2026-11). |
| [discuss-goal-loop-priorart.md](discuss-goal-loop-priorart.md) | 2026-09-22 | superseded-in-part-by research-governance-2026-11.md | 0018 (via plan_hex_loop) | R1 refresh: `/goal` caps. research-governance confirms the 4,000-character cap and 3 interactive idle check-ins; skill invocation inside a condition is undocumented. |
| [discuss-goal-loop-recon.md](discuss-goal-loop-recon.md) | 2026-09-22 | archived | 0018 (via plan_hex_loop) | R1 archive: four 'Absent' rows are now shipped by hex-loop and its `protocol.md` line refs are dead. |
| [discuss-grill-mechanics.md](discuss-grill-mechanics.md) | 2026-08-28 | superseded-in-part-by discussion-elicitation-2026-11.md | 0008 | R1 keep (absorbed into the shipped skill). |
| [discuss-mode-mechanics.md](discuss-mode-mechanics.md) | 2026-08-27 | superseded-in-part-by discussion-elicitation-2026-11.md | 0008 | R1 refresh. The sceptic pass refuted the 200-per-session subagent cap: concurrency is 20, no session total, default depth 3. |
| [discuss-nox-bundle-council.md](discuss-nox-bundle-council.md) | 2026-09-06 | record | none (nox bundle discussion) | Unanimous council overruled in part: the owner reaffirmed nox-init. |
| [discuss-nox-bundle-priorart.md](discuss-nox-bundle-priorart.md) | 2026-09-06 | superseded-in-part-by distribution-enforcement-2026-11.md | none (nox bundle discussion) | R1 keep. Expires twelve months out, unlike its two siblings (six). |
| [discuss-nox-bundle-statemap.md](discuss-nox-bundle-statemap.md) | 2026-09-06 | superseded-in-part-by grim-0.17-packaging-and-dogfood-2026-11.md | none (nox bundle discussion) | R1 keep (code-coupled). |
| [discuss-nox-priorart.md](discuss-nox-priorart.md) | 2026-08-31 | superseded-in-part-by nox-landscape-2026-11.md | 0011 | No Expires line (memory/hex.md says 2027-02-28). ADR 0011 cites lines 12, 56 and 63-65: do not edit. The arXiv figure at line 87 is retracted. R1 refresh as a new file: nox-landscape. |
| [discuss-nox-vendor.md](discuss-nox-vendor.md) | 2026-08-31 | superseded-in-part-by nox-landscape-2026-11.md | 0011 | No Expires line. R1 refresh as a new file: nox-landscape. |
| [discuss-openai.md](discuss-openai.md) | 2026-08-28 | superseded-in-part-by authoring-guidance-2026-11.md | 0008 | R1 refresh. |
| [discuss-practitioners.md](discuss-practitioners.md) | 2026-08-28 | record | 0008 | R1 keep. |
| [discuss-retro-archaeology.md](discuss-retro-archaeology.md) | 2026-09-23 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0019 (via plan_retro) | Expiry trigger fired (commits 353f5da on 2026-10-04 and 999cf3c on 2026-11-27). R1 keep, mark superseded in part. |
| [discuss-retro-community.md](discuss-retro-community.md) | 2026-09-23 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0019 (via plan_retro) | R1 keep. |
| [discuss-retro-priorart.md](discuss-retro-priorart.md) | 2026-09-23 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0019 (via plan_retro) | R1 keep. |
| [discuss-retro-recon.md](discuss-retro-recon.md) | 2026-09-23 | superseded-by review-verify-land-learn-2026-11.md | 0019 (via plan_retro) | R1 archive: trigger fired; cites Upkeep at `protocol.md:840-862` (now :478) and a handover file that no longer exists. |
| [discuss-retro-vendor.md](discuss-retro-vendor.md) | 2026-09-23 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0019 (via plan_retro) | R1 keep; refresh on redesign. |
| [discuss-skills-field.md](discuss-skills-field.md) | 2026-08-27 | superseded-in-part-by discussion-elicitation-2026-11.md | 0008 | R1 refresh the 'greenfield' claim. |
| [discuss-ux-adjacent.md](discuss-ux-adjacent.md) | 2026-08-30 | superseded-in-part-by supervision-2026-11.md | 0008 (via plan_hex_discuss_ux_rework) | R1 keep. Fed plan_hex_discuss_ux_rework (done). |
| [discuss-ux-community.md](discuss-ux-community.md) | 2026-08-30 | superseded-in-part-by supervision-2026-11.md | 0008 | R1 keep. Fed plan_hex_discuss_ux_rework (done). |
| [discuss-ux-sota.md](discuss-ux-sota.md) | 2026-08-30 | superseded-in-part-by supervision-2026-11.md | 0008 | R1 keep. Fed plan_hex_discuss_ux_rework (done). |
| [discuss-vendors.md](discuss-vendors.md) | 2026-08-28 | stale: R1 refresh: vendor feature claims of 2026-08-28 for discussion mode; authoring-guidance covers only the Anthropic and OpenAI files | 0008 | R1 refresh. |
| [discuss-verification-levels-archaeology.md](discuss-verification-levels-archaeology.md) † | 2026-09-24 | superseded-by review-verify-land-learn-2026-11.md | none (parked discussion) | Backs a discussion parked as superseded by adr_0020. No expiry or marker. R1 archive (provisional). |
| [discuss-verification-levels-community.md](discuss-verification-levels-community.md) † | 2026-09-24 | archived | none (parked discussion) | Backs a discussion parked as superseded by adr_0020. No expiry or marker. R1 archive (provisional). |
| [discuss-verification-levels-council.md](discuss-verification-levels-council.md) † | 2026-09-24 | superseded-by review-verify-land-learn-2026-11.md | none (parked discussion) | Backs a discussion parked as superseded by adr_0020. No expiry or marker. R1 archive (provisional). |
| [discuss-verification-levels-priorart.md](discuss-verification-levels-priorart.md) † | 2026-09-24 | archived | none (parked discussion) | Backs a discussion parked as superseded by adr_0020. No expiry or marker. R1 archive (provisional). |
| [discuss-verification-levels-recon.md](discuss-verification-levels-recon.md) † | 2026-09-24 | superseded-by review-verify-land-learn-2026-11.md | none (parked discussion) | Backs a discussion parked as superseded by adr_0020. No expiry or marker. R1 archive (provisional). |
| [discuss-verification-levels-vendor.md](discuss-verification-levels-vendor.md) † | 2026-09-24 | archived (also superseded in part by review-verify-land-learn-2026-11.md) | none (parked discussion) | Backs a discussion parked as superseded by adr_0020. No expiry or marker. R1 archive (provisional). |
| [dogfood-benchmark-2026-09-06.md](dogfood-benchmark-2026-09-06.md) † | 2026-09-06 | superseded-in-part-by field-evidence-2026-11.md | 0013 (via plan_wave0_quick_wins) | R1 keep. Its 30m01s baseline is one of four n=1 baselines in field-evidence-2026-11; method notes stay here. |
| [dogfood-hex-loop-error-paths.md](dogfood-hex-loop-error-paths.md) † | 2026-09-23 | superseded-in-part-by goal-loops-2026-11.md | 0018 (via plan_hex_loop) | R1 keep as dated record. Rendered pastes and counts are superseded by goal-loops-2026-11; no Expires line. |
| [dogfood-hex-loop-example-2.md](dogfood-hex-loop-example-2.md) † | 2026-09-23 | record | 0018 (via plan_hex_loop) | R1 keep (dogfood record). |
| [dogfood-hex-loop-example-5.md](dogfood-hex-loop-example-5.md) † | 2026-09-23 | record | 0018 (via plan_hex_loop) | R1 keep (dogfood record). |
| [dossier-fastpath-precedent.md](dossier-fastpath-precedent.md) | 2026-08-28 | record | 0008 | R1 keep. adr_0020 does not cite it. |
| [handover-ocx-interface-contract-loop.md](handover-ocx-interface-contract-loop.md) † | 2026-10-04 (commit) | record | 0020 | R1 keep (field note of a 2026-10-03 to 10-04 run). |
| [harness-capability-landscape.md](harness-capability-landscape.md) † | 2026-07-19 | superseded-in-part-by claude-code-primitives-2026-11.md | 0001 | R1 refresh: oldest vendor scan (2026-07-19). No Expires line. Claude Code rows replaced; non-Claude rows not re-checked. |
| [hex-inner-loop-overhaul.md](hex-inner-loop-overhaul.md) † | 2026-10-04 | superseded-in-part-by evals-measurement-2026-11.md | 0020 | Proposal v5; adr_0020 absorbed it (Accepted). Baselines and the 'no measurement' framing are superseded by evals-measurement. No Expires line. |
| [hex-loop-roundtrip.md](hex-loop-roundtrip.md) † | 2026-09-23 | superseded-by hex-loop-roundtrip-2026-11.md (counts and line references also by goal-loops-2026-11.md) | 0018 | Re-run done 2026-11-27: its trigger fired and its counts (2677, 3057) are replaced by 3420 and 3768. Kept as the dated record of F1 to F24. See Notes. |
| [hierarchical-execution-performance.md](hierarchical-execution-performance.md) † | 2026-07-19 | superseded-in-part-by parallelism-at-scale-2026-11.md | 0002, 0003 | R1 keep (hierarchical) or refresh (nested-execution-tooling, fan-out facts). adr_0002 is Accepted, superseded in part by adr_0020. No Expires line. |
| [hierarchical-orchestration-precedent.md](hierarchical-orchestration-precedent.md) † | 2026-07-19 | superseded-in-part-by claude-code-primitives-2026-11.md | 0002 | R1 keep (hierarchical) or refresh (nested-execution-tooling, fan-out facts). adr_0002 is Accepted, superseded in part by adr_0020. No Expires line. |
| [liveness-heartbeat-precedent.md](liveness-heartbeat-precedent.md) † | 2026-09-05 | superseded-in-part-by parallelism-at-scale-2026-11.md | 0013 | adr_0013 Superseded by adr_0020 and adr_0022. R1 keep. |
| [nested-execution-tooling.md](nested-execution-tooling.md) † | 2026-07-19 | superseded-in-part-by claude-code-primitives-2026-11.md | 0002 | R1 keep (hierarchical) or refresh (nested-execution-tooling, fan-out facts). adr_0002 is Accepted, superseded in part by adr_0020. No Expires line. |
| [nox-pattern-precedent.md](nox-pattern-precedent.md) | 2026-08-31 | record | 0011 | R1 keep. Its re-check trigger was met. |
| [nox-security.md](nox-security.md) | 2026-08-31 | superseded-in-part-by nox-security-2026-11.md | 0011, 0024 | Frozen for line anchors: ADR 0011 cites it at about 38 points and a nox test cites lines 348-376. Only its Expires line changed. Section verdicts are in nox-security-2026-11. |
| [nox-tech-tooling.md](nox-tech-tooling.md) | 2026-08-31 | superseded-in-part-by nox-landscape-2026-11.md | 0011 | R1 keep; the OpenCode 1.x facts still hold; re-probe OpenCode on a machine with the launcher. |
| [openspec-framework-analysis.md](openspec-framework-analysis.md) † | 2026-07-20 | superseded-in-part-by agentic-lifecycles-2026-11.md and code-vs-prose-2026-11.md | 0003, 0004, 0005, 0006, 0007, 0008 | R1 refresh: v1.6.0 against v1.9 and later. adr_0007 later Rejected. |
| [parallel-resource-pitfalls.md](parallel-resource-pitfalls.md) † | 2026-09-05 | superseded-in-part-by parallelism-at-scale-2026-11.md | 0013 | adr_0013 Superseded by adr_0020 and adr_0022. R1 keep. |
| [parity-oracle-gate.md](parity-oracle-gate.md) † | 2026-08-29 (commit) | superseded-in-part-by evals-measurement-2026-11.md | none (memory file) | Gate-without-measurement gap superseded by evals-measurement. No Expires line. |
| [plan-hex-loop-harness-wrappers.md](plan-hex-loop-harness-wrappers.md) † | 2026-09-23 | superseded-in-part-by claude-code-primitives-2026-11.md | 0018 (via plan_hex_loop) | R1 refresh: `/goal` mechanics (Claude Code rows) replaced by claude-code-primitives. |
| [plan-schema-evolution.md](plan-schema-evolution.md) † | 2026-07-19 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0002, 0005 | R1 keep. No Expires line. |
| [plan0011-domain.md](plan0011-domain.md) | 2026-09-02 | superseded-in-part-by nox-security-2026-11.md | 0011 (via plan_adr_0011) | R1 keep as dated record. Lines 150-155 disagree with a live Codex probe on how sandbox denials appear. Section verdicts are in nox-security-2026-11. |
| [plan0011-patterns.md](plan0011-patterns.md) | 2026-09-02 | record | 0011 (via plan_adr_0011) | R1 keep. |
| [plan0011-tooling.md](plan0011-tooling.md) | 2026-09-02 | superseded-in-part-by nox-pins-and-launch-2026-11.md | 0011 (via plan_adr_0011) | Only section 4 (local-release-gate patterns) is superseded: the release gate dropped the real-binary contract tier in da5ee2c. |
| [rca-review-fix-loop-wall-clock.md](rca-review-fix-loop-wall-clock.md) | 2026-09-05 | record | 0012, 0013, 0014 | Most-cited root document (3 ADRs, 3 plans, shipped DESIGN.md and CHANGELOG). Evidence rests on local agent logs; no Expires; does not say it measured pre-0.4 hex. R1 keep, add version scope. |
| [retro-dogfood.md](retro-dogfood.md) † | 2026-09-23 (commit) | record | 0019 (via plan_retro) | R1 keep. No date header, no Expires line. |
| [retro-domain.md](retro-domain.md) † | 2026-09-23 | superseded-in-part-by review-verify-land-learn-2026-11.md | 0019 | R1 refresh before expiry (agent-memory security moves fast). |
| [retro-patterns.md](retro-patterns.md) † | 2026-09-23 | record | 0019 | R1 keep. |
| [retro-technology.md](retro-technology.md) † | 2026-09-23 | superseded-in-part-by code-vs-prose-2026-11.md and grim-0.17-hooks-settings-mods-2026-11.md | 0019 | R1 refresh: hook field names, `duration_ms` and grim hook status are replaced by code-vs-prose and the grim 0.17 hooks file. |
| [rule-artifacts-grim.md](rule-artifacts-grim.md) † | 2026-08-28 | superseded-in-part-by grim-0.17-hooks-settings-mods-2026-11.md and grim-0.17-kinds-and-clients-2026-11.md | 0008 | Hook half superseded by the grim 0.17 files; the rule half still holds. |
| [rule-context-budgets.md](rule-context-budgets.md) † | 2026-08-28 | superseded-in-part-by authoring-guidance-2026-11.md | 0008 | R1 refresh. |
| [semaphore-containment-portability.md](semaphore-containment-portability.md) † | 2026-09-05 | superseded-in-part-by parallelism-at-scale-2026-11.md | 0013 | adr_0013 Superseded by adr_0020 and adr_0022. R1 keep. |
| [spec-federation-multi-repo.md](spec-federation-multi-repo.md) † | 2026-07-20 | superseded-in-part-by agentic-lifecycles-2026-11.md | 0004, 0005, 0007 | R1 refresh before plan_adr_0004 runs. adr_0007 Rejected; adr_0005 dormant. |
| [suborchestration-telemetry-precedent.md](suborchestration-telemetry-precedent.md) † | 2026-09-05 | superseded-in-part-by claude-code-primitives-2026-11.md | 0013 | R1 refresh: OTel GenAI conventions are moving. adr_0013 Superseded. |
| [swarm-customization-and-config.md](swarm-customization-and-config.md) † | 2026-07-20 | superseded-in-part-by authoring-guidance-2026-11.md | 0003, 0006 | adr_0003 chose six keys plus tier files over the research's five keys (adr_0003:126). |

## Notes

### The one re-run

`hex-loop-roundtrip.md` (2026-09-23). Its Expires is a trigger: re-run whenever `hex/hex-loop/SKILL.md`, `hex/hex-loop/assets/goal-prompt.md` or `hex/hex-init/assets/templates/goal.md` changes. All three have changed since (`SKILL.md` grew from 443 to 483 lines). Question to answer again: does the shipped hex-loop still land every sentence-level instruction of two hand-written goal prompts (one from a plan, one from a pull request) with `dropped: 0`, and does each rendered `/goal` paste stay under the 4,000-character cap (2677 and 3057 measured on 2026-09-23)? The method is in the file: execute `SKILL.md` as written as a dry run and count the pasted characters. `goal-loops-2026-11.md` supersedes its counts and line references only; it did not re-run the round trip. `hex-loop-roundtrip-2026-11.md` did, on 2026-11-27: `dropped: 0` in both examples, pastes 3,420 and 3,768 characters, and one owner number changed in landing (the 5-minute wake-up interval is now 20 minutes).

### Files whose Expires line was changed

51 older files had a date after 2026-11-27 and are named in a Supersedes line. Only the date token changed, one line each, so line numbers elsewhere are intact. Two of them, `nox-security.md` and `plan0011-domain.md`, were due 2026-11-30.

### Files named in a Supersedes line but left unchanged

- No Expires line: `discuss-nox-priorart.md`, `discuss-nox-vendor.md`, `discuss-verification-levels-{archaeology,council,recon,vendor}.md`, `dogfood-benchmark-2026-09-06.md`, `dogfood-hex-loop-error-paths.md`, `harness-capability-landscape.md`, `hex-inner-loop-overhaul.md`, `hierarchical-execution-performance.md`, `hierarchical-orchestration-precedent.md`, `nested-execution-tooling.md`, `parity-oracle-gate.md`, `plan-schema-evolution.md`.
- Expires is a trigger: `hex-loop-roundtrip.md`.
- Named in a Supersedes line but declared still valid there: `discuss-goal-loop-examples.md` (Expires N/A).

### Open items

- The three governance questions of research-governance-2026-11 (MADR successors and staleness tooling, agent-readable doc budgeting, knowledge-base rot) were not answered by any inventory worker.
- 32 verdicts are provisional (dagger). They need a full read before any archive move.
- Archive mechanics are untested: a stub (one line, pointer to the successor) keeps ADR line anchors alive; moving a file breaks them.
- Vendor claims in the stale and refresh rows are not re-verified. Only the claims named in `research-governance-2026-11.md` (Sceptic corrections) were checked.
- Where an ADR cites a research file by a brace or glob pattern, basename counts undercount the citing set.

## New files (2026-12 round)

| File | Date | Status | Decisions fed (ADR) | Decision outcome |
|---|---|---|---|---|
| [discuss-hex-web-console-recon.md](discuss-hex-web-console-recon.md) | 2026-12-05 | current | none yet (hex-web-console discussion) | |
| [discuss-hex-web-console-priorart.md](discuss-hex-web-console-priorart.md) | 2026-12-05 | current | none yet (hex-web-console discussion) | |
| [discuss-hex-web-console-harness-push.md](discuss-hex-web-console-harness-push.md) | 2026-12-05 | current | none yet (hex-web-console discussion) | |
| [discuss-hex-web-console-vendor.md](discuss-hex-web-console-vendor.md) | 2026-12-05 | current | none yet (hex-web-console discussion) | |
| [discuss-hex-web-console-council.md](discuss-hex-web-console-council.md) | 2026-12-05 | current | adr_0032 (Proposed) | Unanimous: park dependents, continue independent work; no new orchestration level. Overruled by the owner: adr_0032 proceeds except at one-way doors with three levels. |
| [discuss-hex-web-console-archaeology.md](discuss-hex-web-console-archaeology.md) | 2026-12-05 | current | none yet (hex-web-console discussion) | |
| [hex-spine-port-inventory-2026-12.md](hex-spine-port-inventory-2026-12.md) | 2026-12-05 | current | adr_0029 (pending); plan_hex_web_console, plan_hex_web_console_m1_skeleton | |
| [adr0029-ocx-invocation.md](adr0029-ocx-invocation.md) | 2026-12-05 | current | adr_0029 (Proposed) | Adopted: `ocx package exec` with an exact tag; a warm tag runs offline, a cold one needs the network (addendum). |
| [hex-console-stack-2026-12.md](hex-console-stack-2026-12.md) | 2026-12-05 | current | adr_0030 (Proposed) | Adopted: axum ws, rmcp, comrak, rust-embed, notify, Playwright with axe. Overruled: HTTP hooks; adr_0030 moved hooks to `mcp_tool` handlers on the session's own server. |
| [attested-consent-2026-12.md](attested-consent-2026-12.md) | 2026-12-05 | current | adr_0031 (Proposed) | Adopted: `*.localhost` origin, click presence with `uv` reserved (no Linux platform authenticator), injection-proof confirm view, hash-chained log. Overruled: per-act WebAuthn as a requirement. |
| [hex-nested-wait-2026-12.md](hex-nested-wait-2026-12.md) | 2026-12-05 | current | adr_0032 (Proposed) | Adopted: a file-based wait contract; a "completed" notice from a child that still waits is a hint, never done. Corrects the 2.1.329 attribution in `claude-code-primitives-2026-11.md` to 2.1.328. |
| [hex-gate-lifecycle-2026-12.md](hex-gate-lifecycle-2026-12.md) | 2026-12-05 | current | adr_0033 (Proposed) | Adopted: on-demand start by `hex mcp`, self-detach, `File::try_lock`, newest-wins replace, loopback control port. Deferred: user service (no floating ocx tag). |
| [hex-gate-pairing-2026-12.md](hex-gate-pairing-2026-12.md) | 2026-12-05 | current | adr_0033 (Proposed), adr_0031 | Adopted: `hex-gate.localhost` host-only cookie without `Secure`, single-use `file://` pairing page, fixed port. Overruled: the working position that the agent never sees the secret; restated as a deliberate theft step. |
| [hex-gate-signing-2026-12.md](hex-gate-signing-2026-12.md) | 2026-12-05 | current | adr_0033 (Proposed), adr_0031 | Adopted: Ed25519 in a 0600 file, DSSE exact-bytes envelope, pinned trust, hash-chained log. Overruled: dual-signed rotation and signed checkpoints, cut from v1 by the design review. |
| [hex-spawn-depth-2026-12.md](hex-spawn-depth-2026-12.md) | 2026-12-05 | current | adr_0032 (Accepted), plan_hex_web_console_t6a | Confirmed: depth 2 gives three levels (a level-2 agent has no spawn tool). Open: agent writes under `.git` are denied even with a path-scoped rule, so the track-report location is parked for the record's owner. `SendMessage` and `TaskStop` exist headless (deferred). |
| [hex-gate-t7-checks-2026-12.md](hex-gate-t7-checks-2026-12.md) | 2026-12-05 | current | adr_0033 (Accepted), plan_hex_web_console_t7_probes, plan_hex_web_console_t7_gate | Confirmed: `ed25519-dalek` 3 stable, `*.localhost`, the non-extractable key and the Strict cookie in all three Playwright engines on Linux; both loopback families must be bound. Open: port 7741 is IANA-assigned (`scriptview`), recorded by the probe amendment; pins for RUSTSEC-2026-0620, -0387, -0384, -0257. |
| [hex-gate-probe-2026-12.md](hex-gate-probe-2026-12.md) | 2026-12-05 | current | adr_0033 (Accepted), adr_0031, plan_hex_web_console_t7_gate | Confirmed in three Playwright engines on Linux: resolution, `file://` pairing with 0 user inputs, non-extractable device key, Strict cookie, restart, lost key; 45 of 45 bind rows refuse a squatter. Clarified: C-3314's session-origin rule held (`Origin: null` on no-cors, WebKit cross-site). Open: Safari, Windows, WSL2, real openers. |
| [hex-console-review-view-2026-12.md](hex-console-review-view-2026-12.md) | 2026-12-05 | current | adr_0030, adr_0034 (future) | Found: the OCX precedent is its PR-body convention plus the `review-surface` tier page, not one tool. Proposed: authored `interface-change`, `example`, `evidence`, `not-verified` directives, emitted by skill text and checked by `hex lint`, with an optional `surfaces.toml`. Open: nothing implemented; fenced-leaf syntax unspecified; Reviewable, Changesets and Optic not checked. |
| [hex-console-highlighter-crates-2026-12.md](hex-console-highlighter-crates-2026-12.md) | 2026-12-05 | current | adr_0034 | Confirmed: syntect 5.3.0 with two-face 0.5.3 on fancy-regex (defaults off), `yaml_serde` 0.10.7 and `similar` 3.2.1 pass `deny.toml` and the 3-day publish age; `serde_yml` fails the advisory gate. Open: binary size and crate count not re-measured; grammar attribution file likely owed. |
| [hex-console-components-ii-2026-12.md](hex-console-components-ii-2026-12.md) | 2026-12-05 | current | adr_0030, adr_0034 (future), plan_hex_web_console (T10) | Proposed: 19 server-rendered components (option container with previews, compare choice, code fences with `pseudo`, `console`, `http`, `tree`, `tabs`, `formats`, `compare`, `matrix`, derived ADR parts, `relations`, `records`); one attribute grammar for directives and fences; keys stay digit, Enter, `a`. Deferred: `excerpt`, records graph, format sync. Open: 7 owner decisions; budgets and contrast unmeasured. |
| [hex-console-comment-anywhere-2026-12.md](hex-console-comment-anywhere-2026-12.md) | 2026-12-05 | current | adr_0030, adr_0034 (amendments, future), plan_hex_web_console (T5, T10) | Proposed: every content element a comment target (`data-c` plus a server parts index), one `c` rule with an explicit comment mode on arrow keys, an optional `part` in the C-3022 anchor (`proj_version` stays 1), a server-built context envelope with browser "as seen" state, receiver this session (other sessions only under the gate). No new message type or MCP tool. Open: 15 owner decisions, 10 open questions; nothing built or measured. |
| [hex-console-adr-view-ii-2026-12.md](hex-console-adr-view-ii-2026-12.md) | 2026-12-05 | current | adr_0034 (amendment "ADR view II", future), plan_hex_web_console_t10_component_set_ii (C-007: T10P5, T10P6, T10P9) | Proposed: one wide column with no rails (1,229 to 1,403 px), a derived decisions overview with jump links on top, a guided ADR template of 17 fixed slots with slot lint, an options explorer (radio list and one panel while open, vertical tabs once answered), Compare on demand (key `v`: facet table plus a diff against the recommended option). Supersedes in part components-ii's choice layouts and three-column ADR page. Open: 18 owner decisions, 10 open questions; nothing built or measured. |
| [hex-console-diagrams-2026-12.md](hex-console-diagrams-2026-12.md) | 2026-12-05 | current | adr_0030, adr_0034 (amendments, future), diagrams ADR (future), plan_hex_web_console | Proposed: Mermaid only, laid out on the server by `mermaid-rs-renderer` 0.3.1 (MIT) behind one module and re-emitted as class-only SVG with HTML labels; release 1 flowchart, activity pattern, sequence, state, class, ER, C4-style; no CSP exception, one stylesheet budget exception (C-3099a); new skill `hex-diagram`. Rejected: Mermaid JS in the page, PlantUML. Measured: 36 of 36 repo blocks render; largest takes 1.5 to 2.8 s on a loaded host. Open: 14 owner decisions, engine spike gate; binary size unmeasured. |
| [hex-console-diagram-engine-spike-2026-12.md](hex-console-diagram-engine-spike-2026-12.md) | 2026-12-06 | current | adr_0035 (C-3523, C-3524 amendment), plan_hex_web_console_t11_diagrams | Verdict FAIL, ladder step 3. `mermaid-rs-renderer` 0.3.1: delta +3,414,936 B and clean supply chain, but R7 18 of 20 (silent parser drops), R10 partial (edge order unsettled for sequence, conditional for flowchart) and flowchart CPU p95 596.3 ms (route E, not a ladder trigger). R9 oracle PASS for the corpus (167 of 167, engine-independent). `merman` 0.11.0: delta +12,797,688 B tuned (limit 4,766,254 B) and three MPL-2.0 crates. Open: `adr_0035` C-3524 only by dated amendment; every later T11 pipeline blocked; R2 cross builds, R4 musl and the remaining `merman` rows not measured. |
| [hex-console-diagram-frame-spike-2026-12.md](hex-console-diagram-frame-spike-2026-12.md) | 2026-12-06 | current | adr_0035 (§ Amendment 2026-12-06), adr_0030 and adr_0034 (their amendments of the same date), T11 re-plan | Mermaid 12.4.1 (`@mermaid-js/tiny`, MIT, no `elkjs`, 833,689 B gzip, 659,717 B zstd -19) in an `iframe sandbox="allow-scripts"` under the C-3524 frame CSP renders 167 of 167 corpus diagrams in Chromium, Firefox and WebKit, 0 CSP violations, 0 stray requests; 30 hostile fixtures contained; token-only `themeCSS` reaches every colour, theme switch without re-render; ten diagrams 1.3 to 2.5 s; a busy frame blocks the page 0.3 to 0.6 s in default engines; parsed model only through internal API. Open: macOS, Windows, Safari proper, in-tree binary delta not measured. |
| [hex-console-diagram-frame-probes-2026-12.md](hex-console-diagram-frame-probes-2026-12.md) | 2026-12-06 | current | adr_0035 (C-3416, C-3582, C-3583, C-3585, C-3587, C-3593), plan_hex_web_console_t11_diagrams (C-001) | Measured in Chromium 159, Firefox 159, WebKit 27.2: P-1 FAIL (locked `secure` list empties `config`, so the frame scans for `%%{` and `---` before `parse`); P-2 overall FAIL on the cap row (`maxTextSize` does not refuse, fall-back taken) and PASS on the locked-key row (48 keys swept, 57 in the list, nine added not swept, `dompurifyConfig` lock not exercised); P-3 stall PASS for `sequence` (267 to 380 ms), FAIL for `flowchart`, `state`, `class`, `er` (1.6 to 3.1 s, `frame` false), live cap 3, Firefox and WebKit keep removed frames' memory, ceilings 590, 2,449 and 2,155 MB (the Firefox and WebKit ones above their all-32-live figures); P-4 DROP; P-5 FAIL (needs 1,137,612 B against 1,048,576 B). Open: `adr_0035` catch-up requests, SRI against `no-cors`, T11R17 re-measure on an idle runner. |
| [hex-console-diagram-frame-cost-2026-12.md](hex-console-diagram-frame-cost-2026-12.md) | 2026-12-06 | current | adr_0035 (§ Amendment 2026-12-06 (2)), plan_hex_web_console_t11_diagrams | Measured in Chromium 159, Firefox 159, WebKit 27.2, three repeats: layout, not script load, is the page stall (load 41 to 69 ms, WebKit cold 142 to 150 ms; a 40-node flowchart 218 to 226 ms, at the caps 1.4 to 2.8 s); all 170 real diagrams of the five families (47 agent-written) draw with at most 211 ms stall and fit per-family weight budgets; one engine frame per page with `data:` SVG images costs 92, 107 and 161 MB for ten diagrams against 234, 187 and 247 MB for a frame each, and releasing Mermaid inside a frame frees nothing; zstd -19 embed adds 668,464 B to the `dist` binary; class notes take `var()` theme variables. Open: idle runner, forced colours in Firefox and WebKit images, macOS and Windows. |
| [record-formats-recon-2026-12.md](record-formats-recon-2026-12.md) | 2026-12-09 | current | discussion pluggable-record-formats | Markdown assumed end to end: homes configurable only via `hex.md › Pointers`, five separate header parsers (plans, discussions, kb lint, console detect, console header), console on comrak AST with Markdown source offsets for comment anchors, `.md`-only scans and watcher; no config key for format, template path or state mapping. |
| [record-formats-prior-art-2026-12.md](record-formats-prior-art-2026-12.md) | 2026-12-09 | current | discussion pluggable-record-formats | No surveyed ADR tool is truly multi-format or maps arbitrary status vocabularies; closest precedents Structurizr (Markdown and AsciiDoc import) and Backstage `setAdrInfoParser`; MADR moved status to front matter; converter round-trip loss inferred, not measured. |
| [record-formats-rust-parsers-2026-12.md](record-formats-rust-parsers-2026-12.md) | 2026-12-09 | current | discussion pluggable-record-formats | Active native Rust path only for AsciiDoc (`asciidoc-parser` 0.31.2, `acdc-parser` 0.11.0) and CommonMark (`comrak`); RST and Org crates stale, no MyST crate; no crate documents round-trip or (for AsciiDoc) source spans; shell-out breaks the static binary. Open: span and id support in the AsciiDoc crates. |
| [record-formats-archaeology-2026-12.md](record-formats-archaeology-2026-12.md) | 2026-12-09 | current | discussion pluggable-record-formats | No prior decision on user templates, status mapping or non-Markdown records; adr_0005 refuses non-Markdown fold destinations; "Markdown only, no engine" premise in adr_0007, adr_0013, adr_0022; ADR 0003 surface has no format or template field. |
| [record-formats-sphinx-myst-2026-12.md](record-formats-sphinx-myst-2026-12.md) | 2026-12-09 | current | discussion pluggable-record-formats | Hands-on, Sphinx 9.2.0 and myst-parser 5.2.0: hex record prose, headers and tables render; `:::choice`/`:::option` blocks degrade silently (label, id, attributes lost); out-of-tree links and Mermaid fences warn so `-W` fails (27 warnings over 4 records); MyST translation is a line rewrite but needs a Sphinx directive per hex block. |
