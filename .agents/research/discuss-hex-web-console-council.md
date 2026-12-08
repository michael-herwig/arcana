# Research: council on loop autonomy and orchestration depth

## Metadata

**Date:** 2026-12-05
**Domain:** orchestration
**Triggered by:** hex-discuss session `.agents/discussions/hex-web-console.md`: how far an unattended goal loop may go while a human decision is pending, and whether loops gain a third orchestration level
**Expires:** 2027-03-05
**Status:** current
**Supersedes:** none
**Feeds:** `.agents/discussions/hex-web-console.md`
**Method:** three researcher seats at the `standard` class (premortem, operability, simplicity), blind to the owner's leaning and to each other, each reading `hex/hex-loop/`, `hex/hex-core/references/protocol.md` and the 2026-11 supervision, parallelism and goal-loop research. No seat ran a web search; external figures are those the repo records cite. Synthesis by the discussion orchestrator.

## Research: loop autonomy while a decision is pending

### Direct answer

1. All three seats choose the same policy: park only the work that depends on the open decision and continue everything independent. No seat accepts proceeding on everything.
2. Proceeding on a recommendation for "reversible" decisions splits the seats. Simplicity rejects it. Operability allows it only as a later opt-in per decision class once an assumption ledger is proven. Premortem allows a narrow exception when a spine check, not the model, classifies the change as local to an unpushed branch with a disjoint file scope.
3. All three seats say no to a new orchestration level now. Two of them note the loop already has one: `hex/hex-loop/assets/goal-prompt.md` rule 1 makes the pasted session a meta-orchestrator that forwards to sub-orchestrators, which spawn leaf workers.
4. The seats agree on the limits if track orchestrators are used: depth 3 and no deeper, one width budget shared across all levels, only the meta-orchestrator merges, pushes or asks the human, and a spend cap enforced outside the model.

### Key findings

- **Late "no" cost.** A late "no" on work that proceeded on an assumption is a rebase of every descendant, not a revert, so its cost grows with the loop's own throughput (premortem). A parked task writes nothing speculative, so a "no" costs nothing (simplicity).
- **Decision queue.** One spine-owned file, one record per decision: id, question, recommended option, blocked step ids, state (open, answered, expired), answer and timestamp. `goal status` prints "N open, M steps parked, K workers live" first (operability). This matches `.agents/research/supervision-2026-11.md` Direct answer 5.
- **Idempotent answers.** The answer arrives in a session that may have compacted, restarted or finished. It is keyed by decision id and applied from the file at the next wake, never from conversation memory (operability).
- **Park at the step boundary.** A worker that hits a decision returns "needs X" under the existing rule that workers never wait; the orchestrator parks the step and frees the slot. When all remaining work is parked, the loop pauses with `--wake "none: human must resume"` and prints the queue (operability, simplicity).
- **Dependency honesty.** Work classed as independent may silently assume the undecided answer through a shared name, schema or API shape. Parked work names the symbols and files it needs, and a branch touching them is blocked from merge (premortem).
- **Integrator bottleneck.** The top risk of deeper fan-out is the single merge point plus quota that scales linearly with agents. Track reports are files with a fixed header, not prose, so a compacted meta-orchestrator keeps its cursor (operability, premortem).
- **Smallest mechanism.** Readiness already comes from the plan DAG and the `next` verb, so parking is one status value and one rule. The answer channel is the only new mechanism policy 2 needs (simplicity).

### Gates every seat keeps synchronous and human

- Merge, push to the trunk, release, publish and tag.
- The grants and the permission question at loop start.
- Raising a spend cap, the width or the depth.
- One-way-door decisions: public API, schema, wire format, dependency or licence changes.
- Edits to CI configuration and to test or gate files.
- A late "no" whose revert would touch merged or pushed work.

## negative:

- No seat verified the cited external studies; the figures come from the repo's 2026-11 research files.
- Whether the goal state tokens in `hex/hex-core/scripts/hexlib/goal.py` can carry a parked state without a new token is unchecked.
- Seats are the same model family, so agreement is weaker evidence than three independent sources.

## leads:

- Decision-record schema and expiry semantics: needed before the queue file is specified.
- Quota guard: a spend ceiling measured outside the session, which the spine cannot do today.
