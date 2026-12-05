#!/usr/bin/env bash
# The showcase's Dashboard measured in a Release build, as nuc-bench's app layer measures the cards bench (docs/internals/BENCH.md
# "Layer 2"): the bench app's flavor `kit` (bench/src/dashboard.tsx, the showcase's Dashboard block with its stylesheet)
# is launched with NucBench, mounts the Dashboard, switches it to the dark theme and unmounts it (7 runs, render to
# layout effect), writes nuc-bench-app.json through @nucss/bench's probe; this script pulls it and turns it into
# a nuc-bench run file (conformance/bench/app-run.ts), which `scripts/nuc-bench compare` reads. The showcase itself
# has no bench in it.
#
#   scripts/showcase-bench.sh ios <simulator UDID> [--json out.json] [--no-build] [--runs n]
#   scripts/showcase-bench.sh android <adb serial> [--json out.json] [--no-build] [--runs n]
#
# Needs scripts/showcase-setup.sh (the showcase's npm packages) and scripts/bench-setup.sh done; the bench app is
# switched to the flavor `kit` for the build and back to `css` when the script ends. On a shared machine set NUC_BENCH_LOCK=<lock file>: the script waits while it
# exists before each build and run.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
APP="$ROOT/bench"
PLATFORM="${1:?ios or android}"
DEVICE="${2:?a simulator UDID or an adb serial}"
shift 2
json=""
build=1
runs=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --json) json="$2"; shift 2 ;;
    --no-build) build=0; shift ;;
    --runs) runs="$2"; shift 2 ;;
    *) echo "showcase-bench: unknown option $1" >&2; exit 2 ;;
  esac
done
wait_lock() { [[ -z "${NUC_BENCH_LOCK:-}" ]] && return 0; while [[ -f "$NUC_BENCH_LOCK" ]]; do sleep 20; done; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
trap 'exit 130' INT TERM
[[ -d .tools/venv/bin ]] && export PATH="$ROOT/.tools/venv/bin:$PATH"
out_args=()
[[ -n "$json" ]] && out_args=(--json "$json")

if [[ "$PLATFORM" == ios ]]; then
  BUNDLE=local.nucss.bench-kit
  if [[ $build == 1 ]]; then
    wait_lock
    scripts/bench-setup.sh --flavor kit >/dev/null
    trap 'rm -rf "$tmp"; scripts/bench-setup.sh >/dev/null' EXIT
    # arm64 only: the engine has no x86_64 simulator slice (`nitro-ui ios --release` builds both).
    (cd "$APP" && xcodebuild -project ios/NitroUI.xcodeproj -scheme NitroUI -configuration Release -destination "id=$DEVICE" \
      -derivedDataPath .nitro/build-sim-kit ARCHS=arm64 ONLY_ACTIVE_ARCH=YES CODE_SIGNING_ALLOWED=NO \
      PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE" BENCH_DISPLAY_NAME="Bench kit" build) >"$tmp/build.log" 2>&1 \
      || { tail -30 "$tmp/build.log"; exit 1; }
    xcrun simctl install "$DEVICE" "$APP/.nitro/build-sim-kit/Build/Products/Release-iphonesimulator/NitroUI.app"
  fi
  wait_lock
  data="$(xcrun simctl get_app_container "$DEVICE" "$BUNDLE" data)"
  rm -f "$data/Documents/nuc-bench-app.json"
  xcrun simctl terminate "$DEVICE" "$BUNDLE" 2>/dev/null || true
  xcrun simctl launch "$DEVICE" "$BUNDLE" -NucBench 1 ${runs:+-NucBenchRuns "$runs"} >/dev/null
  for _ in $(seq 1 300); do
    [[ -f "$data/Documents/nuc-bench-app.json" ]] && break
    sleep 2
  done
  xcrun simctl terminate "$DEVICE" "$BUNDLE" 2>/dev/null || true
  [[ -f "$data/Documents/nuc-bench-app.json" ]] || { echo "showcase-bench: the app wrote no results in 10 min" >&2; exit 1; }
  bun conformance/bench/app-run.ts "$data/Documents/nuc-bench-app.json" --mode app-ios-simulator \
    --machine "$(xcrun simctl list devices | grep "$DEVICE" | sed 's/ (.*//' | xargs), simulator" ${out_args[@]+"${out_args[@]}"}
elif [[ "$PLATFORM" == android ]]; then
  source scripts/android-env.sh
  PKG=com.sakhnyuk.nucss.bench
  a() { adb -s "$DEVICE" "$@"; }
  apk="$APP/android/app/build/outputs/apk/release/app-release.apk"
  if [[ $build == 1 ]]; then
    wait_lock
    scripts/bench-setup.sh --flavor kit --platform android >/dev/null
    trap 'rm -rf "$tmp"; scripts/bench-setup.sh >/dev/null' EXIT
    (cd "$APP" && bun node_modules/nitro-ui-cli/src/bin.js android --build-only --release --abi arm64-v8a) >"$tmp/build.log" 2>&1 \
      || { tail -30 "$tmp/build.log"; exit 1; }
    a install -r "$apk" >/dev/null
  fi
  wait_lock
  files="/sdcard/Android/data/$PKG/files"
  a shell rm -f "$files/nuc-bench-app.json"
  a shell am force-stop "$PKG"
  activity="$(a shell cmd package resolve-activity --brief "$PKG" | tail -1 | tr -d '\r')"
  # A device that dozes runs the app throttled (a tablet in Dozing gave ~6x the times): wake it and measure only awake.
  wakefulness() { a shell dumpsys power | grep -m1 mWakefulness= | sed 's/.*mWakefulness=//' | tr -d '\r '; }
  a shell input keyevent KEYCODE_WAKEUP
  sleep 1
  [[ "$(wakefulness)" == Awake ]] || { echo "showcase-bench: the device is $(wakefulness), not Awake; not measuring" >&2; exit 1; }
  a shell am start -n "$activity" --es NucBench 1 ${runs:+--es NucBenchRuns "$runs"} >/dev/null
  for _ in $(seq 1 450); do
    [[ "$(a shell "test -f $files/nuc-bench-app.json && echo yes" | tr -d '\r')" == yes ]] && break
    sleep 2
  done
  a pull "$files/nuc-bench-app.json" "$tmp/app.json" >/dev/null 2>&1 \
    || { a shell am force-stop "$PKG"; echo "showcase-bench: the app wrote no results in 15 min" >&2; exit 1; }
  awake_after="$(wakefulness)"
  a shell am force-stop "$PKG"
  [[ "$awake_after" == Awake ]] || { echo "showcase-bench: the device was $awake_after when the run ended; its times are not used" >&2; exit 1; }
  echo "thermal: $(a shell dumpsys thermalservice | grep -m1 'Thermal Status' | tr -d '\r')"
  prop() { a shell getprop "$1" | tr -d '\r'; }
  bun conformance/bench/app-run.ts "$tmp/app.json" --mode app-android \
    --machine "$(prop ro.product.manufacturer) $(prop ro.product.model), Android $(prop ro.build.version.release)" ${out_args[@]+"${out_args[@]}"}
else
  echo "showcase-bench: ios or android, not $PLATFORM" >&2
  exit 2
fi
