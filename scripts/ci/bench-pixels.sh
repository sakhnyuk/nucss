#!/usr/bin/env bash
# Run once between bench main and kit while the CSS build is still installed.
source "$(dirname "$0")/common.sh"
platform="${1:?platform}"
device="${2:?device}"
step "NitroUI pixels against Chrome ($platform)"
mkdir -p "$ROOT/target"
result=PASS
NO_COLOR=1 scripts/test-pixels.sh "$platform" "$device" --skip-build 2>&1 \
  | tee "$ROOT/target/ci-bench-$platform-pixels.log" || result=FAIL
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  printf '### NitroUI pixels (%s) — %s\n\n' "$platform" "$result" >> "$GITHUB_STEP_SUMMARY"
fi
[[ "$result" == PASS ]]
