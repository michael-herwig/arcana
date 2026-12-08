#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/discussions
printf "# Discussion: config format\n\nState: handed-off → architect · Updated: 2026-11-27\nRatified: 2026-11-27 → architect\n\n## Question\nTOML or JSON for the config file?\n" > .agents/discussions/config-format.md
git add -A && git commit -q -m "docs: discussion"
