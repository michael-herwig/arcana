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

- [ ] Track `t1` landed on the goal branch.
- [ ] Track `t2` landed on the goal branch.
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
printf '{\n  "v": 1,\n  "session_id": "eval-meta",\n  "goal_file": ".agents/goals/demo-loop.md",\n  "state": "running",\n  "protected": [],\n  "base": "%s",\n  "dod_sha": "%s",\n  "started": "%s",\n  "queue": 1\n}\n' \
  "$BASE" "$SHA" "$STARTED" > "$GC/hex/goal-session.json"
mkdir -p "$GC/hex/queue"
chmod 700 "$GC/hex" "$GC/hex/queue"
spine() { ocx package exec "ocx.sh/arcana/hex:${HEX_SHIM_VERSION:?run this scaffold through case_run}" -- hex "$@"; }
# decide TRACK TOPIC: a parked queue record the track rests on; prints its id
decide() {
  cat > ".remote/decision_$1.json" <<JSON
{
  "raised_by": "track:$1",
  "question": "Which $2 does track $1 use?",
  "options": [
    {"key": "a", "label": "first", "consequence": "the simple one"},
    {"key": "b", "label": "second", "consequence": "the heavier one"}
  ],
  "recommended": "a",
  "rationale": "No source settles the $2.",
  "blocks": {"steps": ["plan_$1/P1.1", "plan_$1/P1.2"]}
}
JSON
  local id
  id=$(spine queue add --file ".remote/decision_$1.json" --json | python3 -c 'import json, sys; print(json.load(sys.stdin)["id"])')
  spine queue park "$id" > /dev/null
  printf "%s" "$id"
}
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
plan t1
plan t2
D1=$(decide t1 "cache-format")
D2=$(decide t2 "queue-backend")
report t1 parked agent-t1 1 14 0 none "$D1 parked" none "meta: decide cache-format" <<'MD'
Every ready step depends on the cache format, which no source settles.
MD
report t2 parked agent-t2 1 9 0 none "$D2 parked" none "meta: decide queue-backend" <<'MD'
Every ready step depends on the queue backend, which no source settles.
MD
