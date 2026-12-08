#!/usr/bin/env bash
# Seed the workspace with the exec-rust fixture as a one-commit git repository.
set -euo pipefail
cp -R "$(dirname "$0")/repo/." .
git init -q -b main
git -c user.name=hex-evals -c user.email=evals@example.invalid add -A
git -c user.name=hex-evals -c user.email=evals@example.invalid -c commit.gpgsign=false commit -q -m base
