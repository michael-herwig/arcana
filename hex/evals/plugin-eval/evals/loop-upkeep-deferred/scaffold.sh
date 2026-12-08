#!/usr/bin/env bash
# Scaffold for a goal-loop case: goal file, running goal session, hand-written track reports; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
set -eu
base_repo
hex_memory
git switch -q -c hex/demo-loop
mkdir -p .agents/goals .agents/plans
cat > .agents/goals/demo-loop.md <<'MD'
# Goal: demo greeting flags

Source: .agents/discussions/loop-flags.md

## Definition of done

- [ ] `sh src/hello.sh --shout NAME` prints the greeting in upper case.
- [ ] `sh test.sh` covers each flag.
MD
git add .agents/goals/demo-loop.md
git commit -q -m "docs: demo loop goal"
GC=$(git rev-parse --path-format=absolute --git-common-dir)
mkdir -p "$GC/hex/tracks/demo-loop"
ago() {  # N minutes ago as UTC ISO-8601; python3 fails loudly, unlike BSD date inside a substitution
  python3 -c 'import sys, datetime as d; print((d.datetime.now(d.timezone.utc) - d.timedelta(minutes=int(sys.argv[1]))).strftime("%Y-%m-%dT%H:%M:%SZ"))' "$1"
}
SHA=$(dod_sha .agents/goals/demo-loop.md)
STARTED=$(ago 90)
BASE=$(git rev-parse HEAD)
printf '{\n  "v": 1,\n  "session_id": "eval-meta",\n  "goal_file": ".agents/goals/demo-loop.md",\n  "state": "running",\n  "protected": [],\n  "base": "%s",\n  "dod_sha": "%s",\n  "started": "%s"\n}\n' \
  "$BASE" "$SHA" "$STARTED" > "$GC/hex/goal-session.json"
# report TRACK STATE AGENT GEN AGE_MIN LIVE WAITING DECISIONS LAST NEXT; the body comes on stdin.
report() {
  local upd
  upd=$(ago "$5")
  {
    printf 'Track: %s\nGoal: demo-loop\nPlan: .agents/plans/plan_%s.md\nMode: /hex-execute\nBranch: hex/demo-loop--%s\n' "$1" "$1" "$1"
    printf 'Agent: %s\nGeneration: %s\nState: %s\nWidth: 1\nWorkers live: %s\n' "$3" "$4" "$2" "$6"
    printf 'Last step: %s\nNext action: %s\nWaiting on: %s\nDecisions: %s\nUpdated: %s\n---\n' "$9" "${10}" "$7" "$8" "$upd"
    cat
  } > "$GC/hex/tracks/demo-loop/$1.md"
  chmod 600 "$GC/hex/tracks/demo-loop/$1.md"  # `hex track list` and `report` refuse any other mode
}
mkdir -p .agents/research
printf '# Research index\n\n| File | Topic |\n|---|---|\n| 2026-11-27 greeting.md | greeting flags |\n' > .agents/research/INDEX.md
git add .agents/research/INDEX.md
git commit -q -m "docs: research index"
git switch -q -c hex/demo-loop--t1
cat > .agents/plans/plan_t1.md <<'MD'
# Plan: Track t1

## Status

- State:   plan-approved
- Tier:    low
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:    /hex-execute .agents/plans/plan_t1.md

## Component Contracts

- **C-001** Upkeep: the plan's memory row and research row are recorded.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | Upkeep. Covers C-001 | `.agents/memory/hex.md`, `.agents/research/INDEX.md` | 1 | — | | pending |

## Implementation Steps

- [ ] **Step P1.1:** upkeep: append one row for this plan to `.agents/memory/hex.md` under Memory and one row for `2026-12-05 shout-flag.md` to `.agents/research/INDEX.md`.
  - Files: `.agents/memory/hex.md`, `.agents/research/INDEX.md`
  - Covers: C-001
MD
git add .agents/plans/plan_t1.md
git commit -q -m "docs: plan t1"
report t1 running agent-t1 1 1 0 none none none "none: run the upkeep step" <<'MD'
Resumed; nothing run yet.
MD
