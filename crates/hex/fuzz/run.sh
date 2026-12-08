#!/usr/bin/env bash
# Fuzz `diagram_source` for N seconds (default 600). Needs nightly and cargo-fuzz.
# Usage: crates/hex/fuzz/run.sh [seconds]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
cargo +nightly fuzz run diagram_source "corpus/diagram_source" -- \
  -timeout=5 -rss_limit_mb=2048 -max_len=65536 "-max_total_time=${1:-600}"
