#!/usr/bin/env bash
# Builds crates/nucss-engine for iOS and packs it as
# packages/nitro-ui/layout/NucssEngine.xcframework (a build product, not committed).
#
# Slices: aarch64-apple-ios (device) and aarch64-apple-ios-sim (simulator on Apple silicon); with
# NUC_IOS_SIM_X86_64=1 the simulator slice is universal (arm64 and x86_64). Without it, build the app for a concrete
# simulator (`nitro-ui ios --build-only --device <UDID>`), not for the generic simulator destination.
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${PROFILE:-release}"
# NUC_ENGINE_FEATURES=trace: the engine with its timed phases (docs/internals/BENCH.md), for nuc-bench's app runs only; an app
# for users is built without it (the default).
FEATURES=()
[[ -n "${NUC_ENGINE_FEATURES:-}" ]] && FEATURES=(--features "$NUC_ENGINE_FEATURES")
CRATE=nucss-engine
LIB=libnucss_engine.a
OUT=packages/nitro-ui/layout/NucssEngine.xcframework
HEADERS=crates/$CRATE/include

source scripts/rust-paths.sh
nuc_remap_paths

dir() { [ "$PROFILE" = dev ] && echo debug || echo "$PROFILE"; }
# The archive that goes into the package: target/<target>/<profile>/shipped/, without debug information unless
# NUC_ENGINE_DEBUG_INFO=1. Most of an archive is the DWARF of the prebuilt Rust standard library, which no app
# gets (the linker leaves it out); the archive with it stays beside, in target/<target>/<profile>/ (docs/internals/SIZE.md).
ship() { # target
  local from="target/$1/$(dir)/$LIB" to="target/$1/$(dir)/shipped/$LIB"
  mkdir -p "$(dirname "$to")"
  cp "$from" "$to"
  [[ "${NUC_ENGINE_DEBUG_INFO:-0}" == 1 ]] || strip -S "$to" 2>/dev/null
}
# `cargo rustc --crate-type staticlib` builds the archive alone. Built together with the crate's other types
# (`rlib` for its tests, `cdylib`), Cargo would leave out the release profile's `lto` for all of them (docs/internals/SIZE.md).
build() { # target, cargo's arguments before `rustc`
  local target="$1"
  shift
  cargo "$@" rustc -p "$CRATE" --lib --crate-type staticlib --target "$target" --profile "$PROFILE" ${FEATURES[@]+"${FEATURES[@]}"}
  ship "$target"
}
for target in aarch64-apple-ios aarch64-apple-ios-sim; do build "$target"; done
SIMULATOR="target/aarch64-apple-ios-sim/$(dir)/shipped/$LIB"

# NUC_IOS_SIM_X86_64=1: the simulator slice also for x86_64 (one universal archive). A build for "Any iOS Simulator"
# needs it — what `nitro-ui ios --build-only` without a device and a Release simulator build ask for — and so do
# simulators on Intel Macs. The packages are packed with it (scripts/release/pack.sh); a day-to-day build for one
# simulator on Apple silicon doesn't need it.
if [[ "${NUC_IOS_SIM_X86_64:-0}" == 1 ]]; then
  X86=x86_64-apple-ios
  if rustup target list --installed 2>/dev/null | grep -qx "$X86"; then
    build "$X86"
  else
    # The toolchain in use lacks the target and is not ours to change (a shared one): the project's own rustup home
    # in .tools gets it, as it has the Android and wasm targets (scripts/android-env.sh).
    (
      source scripts/android-env.sh
      [[ "${RUSTUP_HOME:-}" == "$NUC_TOOLS/rustup" ]] || { echo "no $X86 target, and no rustup home in $NUC_TOOLS to add it to (scripts/install-android-tools.sh makes one)" >&2; exit 1; }
      rustup target list --installed | grep -qx "$X86" || rustup target add "$X86"
      nuc_remap_paths
      build "$X86"
    )
  fi
  SIMULATOR="target/ios-simulator-universal/$(dir)/$LIB"
  mkdir -p "$(dirname "$SIMULATOR")"
  lipo -create "target/aarch64-apple-ios-sim/$(dir)/shipped/$LIB" "target/$X86/$(dir)/shipped/$LIB" -output "$SIMULATOR"
fi

rm -rf "$OUT"
xcodebuild -create-xcframework \
  -library "target/aarch64-apple-ios/$(dir)/shipped/$LIB" -headers "$HEADERS" \
  -library "$SIMULATOR" -headers "$HEADERS" \
  -output "$OUT" >/dev/null
if command -v bun >/dev/null; then bun scripts/sync-native-shared.ts; fi
echo "Built $OUT"
