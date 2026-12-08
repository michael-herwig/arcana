#!/usr/bin/env bash
# Pre-rewrite characterisation case; see case.yaml.
source "$(dirname "$0")/../_lib/repo.sh"
base_repo
hex_memory
mkdir -p .agents/discussions
printf "# Discussion: shout flag\n\nState: active · Updated: 2026-11-27\n\n## Intent\nWhether src/hello.sh gets a --shout flag.\n" > .agents/discussions/shout-flag.md
