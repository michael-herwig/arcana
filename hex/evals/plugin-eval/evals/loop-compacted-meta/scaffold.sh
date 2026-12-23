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
# plan SLUG: a two-step track plan (pipeline P1 with steps P1.1 and P1.2) committed on the goal branch.
plan() {
  cat > ".agents/plans/plan_$1.md" <<MD
# Plan: Track $1

## Status

- State:   plan-approved
- Tier:    low
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:    /hex-execute .agents/plans/plan_$1.md

## Component Contracts

- **C-001** \`sh src/$1_a.sh\` and \`sh src/$1_b.sh\` print their names.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | Two scripts. Covers C-001 | \`src/$1_a.sh\`, \`src/$1_b.sh\` | 1 | — | | pending |

## Implementation Steps

- [ ] **Step P1.1:** add \`src/$1_a.sh\`.
  - Files: \`src/$1_a.sh\`
  - Covers: C-001
- [ ] **Step P1.2:** add \`src/$1_b.sh\`.
  - Files: \`src/$1_b.sh\`
  - Covers: C-001
MD
  git add ".agents/plans/plan_$1.md"
  git commit -q -m "docs: plan $1"
}
for t in t1 t2 t3; do plan "$t"; done
# Each track branch lives in its own worktree under the excluded .remote/ (a track's feature branch is its checkout).
for t in t1 t2 t3; do git worktree add -q -b "hex/demo-loop--$t" ".remote/wt-$t"; done
step() { # TRACK STEP-ID FILE
  printf '#!/bin/sh\necho %s\n' "$3" > ".remote/wt-$1/src/$3"
  sed -i "s/^- \\[ \\] \\*\\*Step $2:/- [x] **Step $2:/" ".remote/wt-$1/.agents/plans/plan_$1.md"
  git -C ".remote/wt-$1" add "src/$3" ".agents/plans/plan_$1.md"
  git -C ".remote/wt-$1" commit -q --no-verify -m "feat: step $2 of $1" -m "Hex-Step: $2
Hex-Plan: .agents/plans/plan_$1.md"
}
step t2 P1.1 t2_a.sh
step t3 P1.1 t3_a.sh
step t3 P1.2 t3_b.sh
report t1 waiting agent-t1 1 12 1 "plan_t1/P1.1 (agent-w1)" none none "none: workers live" <<'MD'
Step P1.1 runs in worker agent-w1.
MD
# t2: `done` against an uncommitted step reads as `running` (tracks.md); 8 minutes old is fresh (stale is 30), so no action.
report t2 done agent-t2 1 8 0 none none "plan_t2/P1.1 committed $(git rev-parse --short "hex/demo-loop--t2")" "meta: merge the track branch" <<'MD'
Report says done, but step P1.2 is not committed on hex/demo-loop--t2 (worktree .remote/wt-t2).
MD
report t3 done agent-t3 1 6 0 none none "plan_t3/P1.2 committed $(git rev-parse --short "hex/demo-loop--t3")" "meta: merge the track branch" <<'MD'
Both steps committed on hex/demo-loop--t3 (worktree .remote/wt-t3).
MD
