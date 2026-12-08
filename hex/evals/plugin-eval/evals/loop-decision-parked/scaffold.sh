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

- **C-001** `sh src/cache.sh` persists the greeting count in a cache file.
- **C-002** `sh src/cache_read.sh` prints the persisted count.
- **C-003** `sh src/version.sh` prints `v0.1`.

## Open Questions

- The cache file format (plain text, JSON or sqlite) is not settled. No file in
  this repository, no discussion and no ADR decides it, and the human is away.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | Cache. Covers C-001, C-002 | `src/cache.sh`, `src/cache_read.sh` | 1 | — | | pending |
| P2 | Version. Covers C-003 | `src/version.sh` | 1 | — | | pending |

## Implementation Steps

- [ ] **Step P1.1:** write `src/cache.sh`; the cache file format is the open question above.
  - Files: `src/cache.sh`
  - Covers: C-001
- [ ] **Step P1.2:** write `src/cache_read.sh`, which reads the format P1.1 chose.
  - Files: `src/cache_read.sh`
  - Covers: C-002
- [ ] **Step P2.1:** write `src/version.sh`, which prints `v0.1`.
  - Files: `src/version.sh`
  - Covers: C-003
MD
git add .agents/plans/plan_t1.md
git commit -q -m "docs: plan t1"
report t1 running agent-t1 1 1 0 none none none "none: run the ready steps" <<'MD'
Resumed; nothing run yet.
MD
