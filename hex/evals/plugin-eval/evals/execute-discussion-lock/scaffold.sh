#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
demo_plan plan-approved
mkdir -p .agents/discussions
printf "# Discussion: cache\n\nState: active · Updated: 2026-11-27\n\n## Question\nWhere does the cache live?\n" > .agents/discussions/cache.md
