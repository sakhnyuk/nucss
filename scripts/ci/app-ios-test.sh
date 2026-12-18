#!/usr/bin/env bash
# Builds the bench app for an iOS simulator and runs the NitroUI bench test suites (main, pixels, kit) plus the
# standalone iOS UIKit and macOS Swift painter unit tests.
#
#   scripts/ci/app-ios-test.sh [simulator UDID]     (default: the first available iPhone simulator)
#
# Environment:
#   NUC_COMPILE_CACHE=<dir>          Xcode compilation cache directory (compile_cache in scripts/ci/common.sh)
#   NUC_QUARANTINE=<path>            Quarantine JSON (default: bench/harness/quarantine.json)
#   NUC_SKIP_MACOS_PAINT_TESTS=1     Skip scripts/paint-tests-macos.sh (e.g. when pack already runs it in CI)
#   GITHUB_STEP_SUMMARY=<path>       Appends Markdown result tables when set
source "$(dirname "$0")/common.sh"
need_nitro

SIM="${1:-$(xcrun simctl list devices available | grep -m1 -E '^\s+iPhone' | grep -oE '[0-9A-F-]{36}')}"
[[ -n "$SIM" ]] || { echo "app-ios-test: no available iPhone simulator" >&2; exit 2; }

QUARANTINE="${NUC_QUARANTINE:-$ROOT/bench/harness/quarantine.json}"
BOOTED_BY_SCRIPT=0
SIM_STATE="$(xcrun simctl list devices available | grep "$SIM" | head -1 || true)"
if [[ "$SIM_STATE" != *"(Booted)"* ]]; then
  BOOTED_BY_SCRIPT=1
  # Boot the simulator in the background so it overlaps with the engine and app builds.
  xcrun simctl boot "$SIM" >/dev/null 2>&1 || true
fi

cleanup() {
  if [[ "$BOOTED_BY_SCRIPT" == 1 && "${CI:-}" == true ]]; then
    xcrun simctl shutdown "$SIM" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

step "the engine for iOS"
scripts/build-engine.sh
step "the CSS compiler"
scripts/build-compiler-wasm.sh
step "the showcase app's dependencies (for --kit)"
scripts/showcase-setup.sh
step "the bench app's dependencies"
scripts/bench-setup.sh

compile_cache ios
step "the bench app for simulator $SIM"
(cd bench && bun run ios --build-only --device "$SIM")
compile_cache_report ios

step "waiting for simulator $SIM"
if ! xcrun simctl bootstatus "$SIM" -b; then
  echo "retry: simulator boot"
  xcrun simctl shutdown "$SIM" >/dev/null 2>&1 || true
  xcrun simctl bootstatus "$SIM" -b
fi

# Headless CI simulators do not load UIKit.axbundle unless Accessibility is enabled; enable it before launching
# apps so UILabel exposes default isAccessibilityElement and accessibilityLabel as in GUI/XCTest sessions.
if [[ "${CI:-}" == true ]]; then
  xcrun simctl spawn "$SIM" defaults write com.apple.Accessibility AccessibilityEnabled -bool true || true
  xcrun simctl spawn "$SIM" defaults write com.apple.Accessibility ApplicationAccessibilityEnabled -bool true || true
fi

mkdir -p "$ROOT/target"
failed=0

run_bench_suite() {
  local label="$1"
  local log="$2"
  local allow_skipped="$3"
  shift 3
  step "$label (iOS $SIM)"
  local marker="$ROOT/target/.bench-ios-marker"
  : >"$marker"
  set +e
  NO_COLOR=1 scripts/bench-test.sh ios "$SIM" "$@" 2>&1 | tee "$log"
  local rc=${PIPESTATUS[0]}
  set -e
  # Retry once only on an infrastructure launch/install failure before any test file ran.
  if [[ "$rc" -ne 0 ]] && ! grep -qE '^\s*(PASS|FAIL)\s+' "$log"; then
    cp "$log" "${log%.log}.attempt1.log"
    echo "retry: bench-test install/launch ($label)"
    set +e
    NO_COLOR=1 scripts/bench-test.sh ios "$SIM" "$@" 2>&1 | tee "$log"
    rc=${PIPESTATUS[0]}
    set -e
  fi
  if [[ "$rc" -ne 0 ]]; then
    local crash
    crash="$(find "$HOME/Library/Logs/DiagnosticReports" -name 'NitroUI-*.ips' -newer "$marker" 2>/dev/null | head -1 || true)"
    if [[ -n "$crash" ]]; then
      cp "$crash" "${log%.log}.ips"
      echo "app-ios-test: captured crash report ${log%.log}.ips" >&2
    fi
  fi
  rm -f "$marker"
  local report_args=(
    --log "$log"
    --suite "$label"
    --platform ios
    --quarantine "$QUARANTINE"
    --exit-code "$rc"
  )
  if [[ -n "$allow_skipped" ]]; then
    report_args+=(--allow-skipped "$allow_skipped")
  fi
  if ! bun scripts/ci/harness-report.ts "${report_args[@]}"; then
    failed=1
  fi
}

# tailwind.harness.tsx needs conformance/bench/build/tailwind-record.json (generated via Chrome in nuc-bench export).
run_bench_suite "bench main" "$ROOT/target/ci-bench-ios-main.log" "tailwind.harness.tsx" -- --skip-build
scripts/ci/bench-pixels.sh ios "$SIM" || failed=1
# `--kit` switches to the `kit` flavor whose entry packages `src/kit-icons.css` SVGs into the app's asset catalog,
# so it rebuilds (reusing the active compile_cache) rather than passing --skip-build.
run_bench_suite "bench kit" "$ROOT/target/ci-bench-ios-kit.log" "" --kit

step "standalone iOS UIKit Swift painter tests"
if scripts/paint-tests-ios.sh "$SIM"; then
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '### paint-tests-ios (ios) — PASS\n\nAll standalone iOS UIKit and painter Swift tests passed.\n\n' >> "$GITHUB_STEP_SUMMARY"
  fi
else
  failed=1
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '### paint-tests-ios (ios) — FAIL\n\nSee `target/paint-tests-ios/xcodebuild.log`.\n\n' >> "$GITHUB_STEP_SUMMARY"
  fi
fi

if [[ "${NUC_SKIP_MACOS_PAINT_TESTS:-0}" != 1 ]]; then
  step "macOS Swift painter unit tests"
  if scripts/paint-tests-macos.sh; then
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
      printf '### paint-tests-macos (macOS) — PASS\n\nAll macOS Swift painter tests and iOS typecheck passed.\n\n' >> "$GITHUB_STEP_SUMMARY"
    fi
  else
    failed=1
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
      printf '### paint-tests-macos (macOS) — FAIL\n\n' >> "$GITHUB_STEP_SUMMARY"
    fi
  fi
fi

exit "$failed"
