#!/usr/bin/env bash
# Kind: TOOL
# bash-floor: 3.2
# Runs the gate browser suite (e2e/gate/*.gate.ts) in the pinned Playwright
# image, in Chromium, Firefox and WebKit, against debug builds of `hex` (which
# carries `hex gate`) made on the host.
#
# usage: gate-e2e.sh [-- playwright test args...]
# env:   GATE_E2E_IMAGE  image@digest (default: taskfiles/web.taskfile.yml)
#        GATE_E2E_PORT   the daemon's port for specs that take one (default
#                        7741, which the other specs need as well)
# exit:  0 every spec passed; 1 a precondition failed, a build failed or the
#        port is taken; 2 usage; otherwise Playwright's status.
#
# The container shares the host loopback (--network host), so the browsers
# resolve the *.localhost names themselves and the daemon a spec starts holds
# the port on the host while it runs. Everything the suite starts runs in the
# container, which is removed on every exit path.
set -euo pipefail

port=${GATE_E2E_PORT:-7741}
crate=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$crate/../.." && pwd)

name=
scratch=

usage() {
  echo "usage: gate-e2e.sh [-- playwright test args...]" >&2
  exit 2
}

case ${1:-} in
  '') ;;
  --) shift ;;
  *) usage ;;
esac

cleanup() {
  trap - EXIT
  if [ -n "$name" ]; then
    docker rm -f "$name" >/dev/null 2>&1 || true
  fi
  if [ -n "$scratch" ]; then
    rm -rf "$scratch"
  fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

for tool in docker ss cargo jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Error: $tool not found" >&2
    echo "Fix: install $tool, then run this script again." >&2
    exit 1
  fi
done
if [ -L "$crate/node_modules" ]; then
  echo "Error: $crate/node_modules is a symlink" >&2
  echo "Fix: remove the link and run 'npm ci' in $crate." >&2
  exit 1
fi
if [ ! -d "$crate/node_modules" ]; then
  echo "Error: $crate/node_modules is missing" >&2
  echo "Fix: run 'npm ci' in $crate." >&2
  exit 1
fi

holder=$(ss -ltnp "sport = :$port" | sed 1d)
if [ -n "$holder" ]; then
  users=$(printf '%s\n' "$holder" | sed -n 's/.*users:(\(.*\))$/\1/p' | head -n 1)
  echo "Error: port $port is taken by ${users:-a process ss cannot name (another user)}" >&2
  printf '%s\n' "$holder" >&2
  echo "Fix: stop that process, then run this script again." >&2
  exit 1
fi

image=${GATE_E2E_IMAGE:-$(sed -n 's/^ *PLAYWRIGHT_IMAGE: *//p' "$root/taskfiles/web.taskfile.yml")}
if [ -z "$image" ]; then
  echo "Error: no PLAYWRIGHT_IMAGE in taskfiles/web.taskfile.yml" >&2
  echo "Fix: set GATE_E2E_IMAGE to image@sha256:<digest>." >&2
  exit 1
fi

# The binaries the specs start: the daemon, the session server and the page
# server of the specs that need no session.
cargo build --locked --manifest-path "$root/Cargo.toml" -p hex
cargo build --locked --manifest-path "$root/Cargo.toml" -p hex --example gate_pages
target=$(cargo metadata --format-version 1 --no-deps --locked --manifest-path "$root/Cargo.toml" | jq -r .target_directory)

# A target directory outside the repository needs a mount of its own.
target_mount=()
case "$target/" in
  "$root"/*) ;;
  *) target_mount=(-v "$target:$target:ro") ;;
esac

scratch=$(mktemp -d)
name=hex-gate-e2e-$$

# The repository sits at its host path, read-only: a debug build reads
# crates/hex-ui/assets from the path it was compiled at, and the image runs
# the same glibc line as the build host. The host user owns the scratch
# directory, the only place Playwright writes.
docker run --rm --init --ipc=host --network host --name "$name" \
  --user "$(id -u):$(id -g)" -e HOME=/tmp \
  -e "CARGO_TARGET_DIR=$target" -e "GATE_E2E_PORT=$port" \
  -v "$root:$root:ro" -v "$scratch:$scratch" \
  ${target_mount[@]+"${target_mount[@]}"} \
  -w "$crate" "$image" \
  npx playwright test -c e2e/gate/playwright.config.ts \
  --output "$scratch/pw-output" ${1+"$@"}
