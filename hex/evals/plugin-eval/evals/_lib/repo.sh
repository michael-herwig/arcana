#!/usr/bin/env bash
# Shared scaffold helpers for the hex skill cases. Sourced by each case's scaffold.sh.
# The workspace becomes a git repository on `main` with a local bare `origin`
# under .remote/ (a path remote: no forge is detected, so finalize runs local-only).
set -euo pipefail

base_repo() {
  git init -q -b main
  git config user.name "Dana Okafor"
  git config user.email "dana@example.org"
  git config commit.gpgsign false
  mkdir -p src
  cat > CLAUDE.md <<'MD'
# demo

A tiny shell utility.

## Verification
Run `sh test.sh` before considering any change complete. Covers: the unit checks.
MD
  printf '#!/bin/sh\necho "hello"\n' > src/hello.sh
  printf '#!/bin/sh\nsh src/hello.sh | grep -q hello && echo ok\n' > test.sh
  git add -A
  git commit -q -m "chore: initial commit"
  mkdir -p .remote
  git init -q --bare .remote/origin.git
  echo ".remote/" >> .git/info/exclude
  git remote add origin "$PWD/.remote/origin.git"
  git push -q origin main
}

feature_branch() {
  git switch -q -c feat/greeting
  printf '#!/bin/sh\necho "hello, ${1:-world}"\n' > src/hello.sh
  git commit -q -am "feat: greet by name"
  printf '# demo\n\nUsage: sh src/hello.sh NAME\n' > README.md
  git add README.md
  git commit -q -m "wip"
  printf '#!/bin/sh\necho "hello, ${1:-world}!"\n' > src/hello.sh
  git commit -q -am "fixup! feat: greet by name"
}

hex_memory() {
  mkdir -p .agents/memory
  printf '# hex memory\n\n## Pointers\n\n- Verification: `CLAUDE.md` § Verification\n\n## Preferences\n\n## Memory\n' > .agents/memory/hex.md
  git add .agents/memory/hex.md
  git commit -q -m "chore: hex memory"
  git push -q origin main
}

# A one-pipeline plan for /hex-execute at the given State (default plan-approved).
demo_plan() {
  local state="${1:-plan-approved}"
  mkdir -p .agents/plans
  cat > .agents/plans/plan_shout.md <<MD
# Plan: Shout flag

## Status

- State:   ${state}
- Tier:    low
- Tier-grammar: 5
- Updated: 2026-11-27
- Next:    /hex-execute .agents/plans/plan_shout.md

## Component Contracts

- **C-001** \`sh src/hello.sh --shout NAME\` prints the greeting in upper case.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | Shout flag. Covers C-001 | \`src/hello.sh\`, \`test.sh\` | 1 | — | | pending |

## Implementation Steps

- [ ] **Step P1.1:** add \`--shout\` and a check for it in \`test.sh\`.
  - Files: \`src/hello.sh\`, \`test.sh\`
  - Covers: C-001
MD
  git add .agents/plans/plan_shout.md
  git commit -q -m "docs: shout plan"
}

# The goal session's dod_sha for a goal file, as hexlib.goal.dod_hash: the lines under `## Definition of done`
# up to the next heading, ticks cleared, `Checked: ` lines and trailing blanks dropped. A zero placeholder makes
# `hex goal check` report "the Definition of done changed since start".
dod_sha() {
  python3 -c 'import hashlib, re, sys
lines, on = [], False
for ln in open(sys.argv[1], encoding="utf-8").read().splitlines():
    if on and re.match(r"^#{1,2}\s", ln):
        break
    if on:
        lines.append(ln)
    on = on or re.match(r"^##\s+Definition of done\s*$", ln) is not None
lines = [re.sub(r"^- \[[xX]\]", "- [ ]", ln) for ln in lines if not ln.startswith("Checked: ")]
while lines and not lines[-1].strip():
    lines.pop()
print(hashlib.sha256("\n".join(lines).encode("utf-8")).hexdigest())' "$1"
}
