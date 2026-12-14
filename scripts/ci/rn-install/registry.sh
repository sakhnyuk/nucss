#!/usr/bin/env bash
# The parent supplies a newly created private directory for the registry and npm cache.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/../../clean-install/registry.sh"
work="$1" scratch="$2"
shift 2
cleanup() {
  if [[ -n "${REGISTRY_PID:-}" ]]; then
    kill "$REGISTRY_PID" 2>/dev/null || true
    wait "$REGISTRY_PID" 2>/dev/null || true
  fi
  rm -f "$scratch/registry/npmrc" "$scratch/consumer.npmrc"
}
trap cleanup EXIT
export NUC_LOCAL_SCOPE_ONLY=1
registry_start "$scratch/registry" "$@"
printf '@nucss:registry=%s/\n' "$REGISTRY" > "$scratch/consumer.npmrc"
export npm_config_userconfig="$scratch/consumer.npmrc" npm_config_cache="$scratch/cache"
cd "$work/app"
bun "$here/consume.ts" "$work" "$REGISTRY"
