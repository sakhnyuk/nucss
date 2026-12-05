#!/usr/bin/env bash
# Builds the bench app (bench/, docs/internals/BENCH.md "The bench app") in Release for a connected iPhone once per flavor (a
# layout provider: css, yoga, starlight; bench/flavors.json) and installs each as its own app ("Bench css",
# "Bench yoga", "Bench starlight"), for the on-device benchmark (bench/src/bench/BenchScreen.tsx: open Bench, tap Run;
# or launch with `-NucBench 1` and it runs by itself and writes its samples, src/bench/run.ts). The JS bundle is inside
# each app: no dev server.
#
#   TEAM=<Apple development team id> BUNDLE_PREFIX=<your.bundle.prefix> scripts/bench-device.sh <device id> [css] [yoga] [starlight]
#   scripts/bench-device.sh --simulator <simulator UDID> [css] [yoga] [starlight]
#
# `--simulator` builds the same Release apps for a booted simulator (no signing; BUNDLE_PREFIX defaults to
# local.nucss: the css app is local.nucss.bench-css), for nuc-bench's app run and for profiling with
# Instruments (`xcrun xctrace record --template 'Time Profiler' --attach …`). The app is switched to each flavor with
# scripts/bench-setup.sh and put back to `css` when the script ends. Device id: `xcrun devicectl list devices`.
set -euo pipefail
cd "$(dirname "$0")/.."
SIM=0
if [[ "${1:-}" == --simulator ]]; then SIM=1; shift; fi
DEVICE="${1:?device id}"
shift
if [[ $# -eq 0 ]]; then FLAVORS=(css yoga starlight); else FLAVORS=("$@"); fi
if [[ $SIM == 1 ]]; then
  BUNDLE_PREFIX="${BUNDLE_PREFIX:-local.nucss}"
else
  TEAM="${TEAM:?set TEAM to your Apple development team id}"
  BUNDLE_PREFIX="${BUNDLE_PREFIX:?set BUNDLE_PREFIX, e.g. com.example.nucss}"
fi
APP=bench
export PATH="$PWD/.tools/venv/bin:$PATH"

scripts/build-engine.sh
restore() { scripts/bench-setup.sh >/dev/null; }
trap restore EXIT

for p in "${FLAVORS[@]}"; do
  scripts/bench-setup.sh --flavor "$p" >/dev/null
  LOG="$APP/.nitro/bench-$p.log"
  echo "building $p (log: $LOG)"
  if [[ $SIM == 1 ]]; then
    SIGN=(CODE_SIGNING_ALLOWED=NO)
    DD=".nitro/build-sim-$p"
    PRODUCTS="Release-iphonesimulator"
  else
    SIGN=(DEVELOPMENT_TEAM="$TEAM" CODE_SIGN_STYLE=Automatic -allowProvisioningUpdates)
    DD=".nitro/build-device-$p"
    PRODUCTS="Release-iphoneos"
  fi
  # arm64 only: the engine has no x86_64 simulator slice (scripts/build-engine.sh).
  (cd "$APP" && xcodebuild -project ios/NitroUI.xcodeproj -scheme NitroUI -configuration Release \
    -destination "id=$DEVICE" -derivedDataPath "$DD" "${SIGN[@]}" ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
    PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_PREFIX.bench-$p" BENCH_DISPLAY_NAME="Bench $p" build) >"$LOG" 2>&1 \
    || { tail -30 "$LOG"; exit 1; }
  if [[ $SIM == 1 ]]; then
    xcrun simctl install "$DEVICE" "$APP/$DD/Build/Products/$PRODUCTS/NitroUI.app"
  else
    xcrun devicectl device install app --device "$DEVICE" "$APP/$DD/Build/Products/$PRODUCTS/NitroUI.app" >/dev/null
  fi
  echo "installed Bench $p"
done
