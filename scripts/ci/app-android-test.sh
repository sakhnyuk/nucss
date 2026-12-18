#!/usr/bin/env bash
# Builds the bench APK for a single Android ABI and runs the NitroUI bench test suites (main, pixels, kit) at 420 dpi,
# the Android JVM painter unit tests, and the native Android engine integration tests (scripts/engine-tests-android.sh).
#
#   scripts/ci/app-android-test.sh [adb serial]
#
# When no serial is provided (CI mode), starts a headless AVD via scripts/ci/android-emulator.sh after the Gradle
# build completes (so Gradle and QEMU do not contend for CPU) and shuts it down on exit.
#
# Environment:
#   NUC_COMPILE_CACHE=<dir>          ccache directory for C/C++ builds (compile_cache in scripts/ci/common.sh)
#   NUC_ANDROID_ABI=<abi>            arm64-v8a or x86_64 (default: device ABI when serial given, else x86_64)
#   NUC_ANDROID_DENSITY=<dpi>        Target screen density (default: 420 when booting emulator; optional with serial)
#   NUC_QUARANTINE=<path>            Quarantine JSON (default: bench/harness/quarantine.json)
#   NUC_ANDROID_TEST_TIMEOUT=<ms>    Per-test harness timeout in ms (default: 20000 for software GPU on CI)
#   NUC_SKIP_JVM_TESTS=1             Skip scripts/ci/paint-jvm.sh (e.g. when app-android already runs it in CI)
#   NUC_AVD_SAVE_SNAPSHOT=1          Save warm AVD snapshot on cold boot (for CI cache)
#   GITHUB_STEP_SUMMARY=<path>       Appends Markdown result tables when set
source "$(dirname "$0")/common.sh"
need_nitro
android_env

QUARANTINE="${NUC_QUARANTINE:-$ROOT/bench/harness/quarantine.json}"
TEST_TIMEOUT="${NUC_ANDROID_TEST_TIMEOUT:-20000}"

run_device_phase() {
  local serial="$1"
  local abi="$2"
  local restore_density=0
  local prev_override_density=""
  restore_serial_density() {
    if [[ "$restore_density" == 1 ]]; then
      if [[ -n "$prev_override_density" ]]; then
        adb -s "$serial" shell wm density "$prev_override_density" >/dev/null 2>&1 || true
      else
        adb -s "$serial" shell wm density reset >/dev/null 2>&1 || true
      fi
      restore_density=0
    fi
  }
  if [[ -n "${NUC_APPLY_DENSITY_ON_SERIAL:-}" ]]; then
    prev_override_density="$(adb -s "$serial" shell wm density 2>/dev/null | sed -n 's/^Override density:[[:space:]]*//p' | tr -d '\r\n' || true)"
    adb -s "$serial" shell wm density "$NUC_APPLY_DENSITY_ON_SERIAL"
    echo "app-android-test: set density on $serial ($(adb -s "$serial" shell wm density | tr -d '\r' | tr '\n' ' '))"
    restore_density=1
    trap restore_serial_density EXIT
  fi

  mkdir -p "$ROOT/target"
  local failed=0

  run_bench_suite() {
    local label="$1"
    local log="$2"
    local allow_skipped="$3"
    shift 3
    step "$label (Android $serial)"
    set +e
    NO_COLOR=1 scripts/bench-test.sh android "$serial" "$@" 2>&1 | tee "$log"
    local rc=${PIPESTATUS[0]}
    set -e
    # Retry once only on an infrastructure launch/install failure before any test file ran.
    if [[ "$rc" -ne 0 ]] && ! grep -qE '^\s*(PASS|FAIL)\s+' "$log"; then
      cp "$log" "${log%.log}.attempt1.log"
      echo "retry: bench-test install/launch ($label)"
      set +e
      NO_COLOR=1 scripts/bench-test.sh android "$serial" "$@" 2>&1 | tee "$log"
      rc=${PIPESTATUS[0]}
      set -e
    fi
    local report_args=(
      --log "$log"
      --suite "$label"
      --platform android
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
  run_bench_suite "bench main" "$ROOT/target/ci-bench-android-main.log" "tailwind.harness.tsx" -- --skip-build --test-timeout "$TEST_TIMEOUT"
  scripts/ci/bench-pixels.sh android "$serial" || failed=1
  # `--kit` switches to the `kit` flavor whose entry packages `src/kit-icons.css` SVGs into the APK assets,
  # so it rebuilds (reusing ccache + Gradle cache) rather than passing --skip-build.
  run_bench_suite "bench kit" "$ROOT/target/ci-bench-android-kit.log" "" --kit -- --test-timeout "$TEST_TIMEOUT"

  step "Android engine integration tests ($abi)"
  if scripts/engine-tests-android.sh --abi "$abi" "$serial"; then
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
      printf '### engine-tests-android (%s) — PASS\n\n`crates/nucss-engine` bionic thread tests passed.\n\n' "$abi" >> "$GITHUB_STEP_SUMMARY"
    fi
  else
    failed=1
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
      printf '### engine-tests-android (%s) — FAIL\n\n' "$abi" >> "$GITHUB_STEP_SUMMARY"
    fi
  fi

  restore_serial_density
  trap - EXIT
  return "$failed"
}

if [[ "${1:-}" == "--device-phase" ]]; then
  shift
  run_device_phase "${NUC_ANDROID_SERIAL:?NUC_ANDROID_SERIAL must be set}" "${1:?ABI}"
  exit $?
fi

SERIAL="${1:-}"
if [[ -n "$SERIAL" ]]; then
  ABI="${NUC_ANDROID_ABI:-$(adb -s "$SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r\n')}"
else
  ABI="${NUC_ANDROID_ABI:-x86_64}"
fi

step "the engine for Android ($ABI)"
ABIS="$ABI" scripts/build-engine-android.sh
step "the CSS compiler"
scripts/build-compiler-wasm.sh
step "the showcase app's dependencies (for --kit)"
scripts/showcase-setup.sh
step "the bench app's dependencies"
scripts/bench-setup.sh --platform android

compile_cache android
step "the bench app, debug APK ($ABI)"
(cd bench && bun run android --build-only --abi "$ABI")
compile_cache_report android

failed=0
if [[ "${NUC_SKIP_JVM_TESTS:-0}" != 1 ]]; then
  if scripts/ci/paint-jvm.sh; then
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
      printf '### paint-jvm (JVM) — PASS\n\nAll `packages/nitro-ui/android/jvm-tests` unit tests passed.\n\n' >> "$GITHUB_STEP_SUMMARY"
    fi
  else
    failed=1
    if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
      printf '### paint-jvm (JVM) — FAIL\n\n' >> "$GITHUB_STEP_SUMMARY"
    fi
  fi
fi

if [[ -n "$SERIAL" ]]; then
  if [[ -n "${NUC_ANDROID_DENSITY:-}" ]]; then
    export NUC_APPLY_DENSITY_ON_SERIAL="$NUC_ANDROID_DENSITY"
  fi
  run_device_phase "$SERIAL" "$ABI" || failed=1
else
  emu_args=(--abi "$ABI" --density "${NUC_ANDROID_DENSITY:-420}")
  [[ "${NUC_AVD_SAVE_SNAPSHOT:-0}" == 1 ]] && emu_args+=(--save-snapshot)
  scripts/ci/android-emulator.sh run "${emu_args[@]}" -- "$ROOT/scripts/ci/app-android-test.sh" --device-phase "$ABI" || failed=1
fi

exit "$failed"
