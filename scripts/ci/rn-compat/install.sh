#!/usr/bin/env bash
# The app has no registry overrides except for @nucss. Keep credentials outside the project.
set -euo pipefail
source "$(dirname "$0")/../../clean-install/registry.sh"
work="$1"
shift
cleanup() {
  if [[ -n "${REGISTRY_PID:-}" ]]; then
    kill "$REGISTRY_PID" 2>/dev/null || true
    wait "$REGISTRY_PID" 2>/dev/null || true
  fi
  rm -f "$work/app/.npmrc" "$work/registry/npmrc"
}
trap cleanup EXIT
registry_start "$work/registry" "$@"
cd "$work/app"
printf '@nucss:registry=%s/\n' "$REGISTRY" > .npmrc
npm install --no-force --no-legacy-peer-deps --strict-peer-deps --no-audit --no-fund
npm ls --all --omit=dev > "$work/dependencies.log"
