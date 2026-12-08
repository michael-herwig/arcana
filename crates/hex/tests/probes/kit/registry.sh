#!/usr/bin/env bash
# Kind: TOOL
# bash-floor: 3.2
#
# Starts and stops a throwaway registry:2 container on a free loopback port.
#   registry.sh start NAME   prints the host port on stdout, exit 0 once /v2/ answers
#   registry.sh stop NAME    removes the container, exit 0 also when it is gone
# Exit codes: 0 done, 1 the registry did not come up, 2 usage, 69 a tool is missing.
set -euo pipefail

IMAGE="registry:2"
READY_TRIES=50

die() {
  local code=$1
  shift
  printf 'Error: %s\n' "$1" >&2
  printf 'Fix: %s\n' "$2" >&2
  exit "$code"
}

need() {
  command -v "$1" >/dev/null 2>&1 || die 69 "$1 not found" "install $1 and put it on PATH"
}

usage() {
  die 2 "expected 'start NAME' or 'stop NAME'" "run: registry.sh start|stop <container-name>"
}

start() {
  local name=$1 mapping port i
  need docker
  need curl
  # Port 0 on the host side lets docker pick a free port; bound to loopback only.
  docker run --detach --rm --name "$name" --publish 127.0.0.1::5000 "$IMAGE" >/dev/null ||
    die 1 "docker could not start $IMAGE as $name" "check that the docker daemon runs and the name is unused"
  mapping=$(docker port "$name" 5000/tcp | head -n 1) || {
    stop "$name"
    die 1 "docker reported no port for $name" "inspect with: docker logs $name"
  }
  port=${mapping##*:}
  i=0
  while ! curl --silent --fail --output /dev/null "http://127.0.0.1:$port/v2/"; do
    i=$((i + 1))
    if [ "$i" -ge "$READY_TRIES" ]; then
      stop "$name"
      die 1 "registry $name did not answer on port $port" "inspect with: docker logs $name"
    fi
    sleep 0.2
  done
  printf '%s\n' "$port"
}

stop() {
  need docker
  # --rm removes the stopped container; a missing one is already the goal state.
  docker rm --force "$1" >/dev/null 2>&1 || true
}

main() {
  [ "$#" -eq 2 ] || usage
  [ -n "$2" ] || usage
  case $1 in
    start) start "$2" ;;
    stop) stop "$2" ;;
    *) usage ;;
  esac
}

main "$@"
