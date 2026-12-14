#!/usr/bin/env bash
# Exercise the real gate offline, including reruns and tags moved after packaging.
set -euo pipefail
export GITHUB_REPOSITORY=example/nucss
sha=0123456789012345678901234567890123456789
other=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
green='{"head_sha":"'"$sha"'","event":"push","head_branch":"main","status":"completed","conclusion":"success"}'

gh() {
  case "$*" in
    "api repos/example/nucss/commits/refs/tags/v1.0.0 --jq .sha") echo "$tag_sha" ;;
    "api repos/example/nucss/actions/workflows/ci.yml/runs?event=push&branch=main&head_sha=$sha&per_page=1")
      echo '{"workflow_runs":['"$runs"']}' ;;
    *) exit 2 ;;
  esac
}

check() {
  local expected="$1" runs="$2" tag_sha="${3:-$sha}" result=pass
  (source scripts/ci/green-main.sh v1.0.0 "$sha") >/dev/null 2>&1 || result=fail
  if [[ "$result" != "$expected" ]]; then
    echo "Expected $expected for tag $tag_sha and runs [$runs]" >&2
    exit 1
  fi
}

check pass "$green"
check fail ""
check fail "$green" "$other"
check fail "${green/$sha/$other}"
check fail "${green/main/feature}"
check fail "${green/push/workflow_dispatch}"
check fail "${green/completed/in_progress}"
check fail "${green/success/cancelled}"
check fail "${green/success/failure},$green"
