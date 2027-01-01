#!/usr/bin/env bash
# Kind: TOOL
# bash-floor: 3.2
# Runs the Playwright suite inside the pinned image against the real
# `hex mcp --gallery`. The host builds the binary (the image has no Rust
# toolchain); the config starts it inside the container and trades its
# first-hop link for the session cookie, which the binary demands on every page.
#
# usage: container-test.sh <image@digest> [playwright test args...]
# exit:  Playwright's status; the build's status when the binary does not build;
#        1 when node_modules is a symlink.
set -euo pipefail

if [ "$#" -lt 1 ]; then
  echo "usage: container-test.sh <image@digest> [playwright test args...]" >&2
  exit 2
fi
image=$1
shift

crate=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$crate/../.." && pwd)

# The container mounts only the repository, so a link out of it dangles there.
if [ -L "$crate/node_modules" ]; then
  echo "Error: $crate/node_modules is a symlink" >&2
  echo "Fix: remove the link and run 'npm ci' in $crate." >&2
  exit 1
fi

cargo build --locked --manifest-path "$root/Cargo.toml" -p hex --bin hex
target=$(cargo metadata --format-version 1 --no-deps --locked --manifest-path "$root/Cargo.toml" | jq -r .target_directory)
hex=$target/debug/hex

# The repository sits at its host path: a debug build reads crates/hex-ui/assets
# from the path it was compiled at. The binary is mounted read-only at its host
# path (the image runs the same glibc line as the build host). Server and
# browser share the container, so no host networking is needed. The host user
# owns every file the run writes into the mounted tree.
# The container is named so an interrupted or failed run stops exactly this one.
name=hex-web-test-$$
trap 'status=$?; [ "$status" -eq 0 ] || docker stop "$name" >/dev/null 2>&1 || true' EXIT
docker run --rm --init --ipc=host --name "$name" \
  --user "$(id -u):$(id -g)" -e HOME=/tmp \
  -e HEX_UI_CONTAINER=1 -e "HEX_BIN=$hex" \
  -v "$root:$root" \
  -v "$hex:$hex:ro" \
  -w "$crate" \
  "$image" npx playwright test "$@"
