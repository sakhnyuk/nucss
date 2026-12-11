#!/usr/bin/env bash
# Builds crates/nucss-rn (--features full) for iOS and packs it as
# packages/rn/ios/NucssRn.xcframework (a build product, not committed).
#
# Slices: aarch64-apple-ios (device) and aarch64-apple-ios-sim (simulator on Apple silicon); with
# NUC_IOS_SIM_X86_64=1 the simulator slice is universal (arm64 and x86_64).
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${PROFILE:-release}"
CRATE=nucss-rn
LIB=libnucss_rn.a
OUT=packages/rn/ios/NucssRn.xcframework
HEADERS=crates/$CRATE/include
TARGET_DIR="${CARGO_TARGET_DIR:-target/rn-full}"
export CARGO_TARGET_DIR="$TARGET_DIR"

source scripts/rust-paths.sh
nuc_remap_paths

dir() { [ "$PROFILE" = dev ] && echo debug || echo "$PROFILE"; }
ship() { # target
  local from="$TARGET_DIR/$1/$(dir)/$LIB" to="$TARGET_DIR/$1/$(dir)/shipped/$LIB"
  mkdir -p "$(dirname "$to")"
  cp "$from" "$to"
  [[ "${NUC_ENGINE_DEBUG_INFO:-0}" == 1 ]] || strip -S "$to" 2>/dev/null
}
build() { # target, cargo's arguments before `rustc`
  local target="$1"
  shift
  cargo "$@" rustc -p "$CRATE" --features full --lib --crate-type staticlib --target "$target" --profile "$PROFILE"
  ship "$target"
}
for target in aarch64-apple-ios aarch64-apple-ios-sim; do build "$target"; done
SIMULATOR="$TARGET_DIR/aarch64-apple-ios-sim/$(dir)/shipped/$LIB"

if [[ "${NUC_IOS_SIM_X86_64:-0}" == 1 ]]; then
  X86=x86_64-apple-ios
  if rustup target list --installed 2>/dev/null | grep -qx "$X86"; then
    build "$X86"
  else
    (
      source scripts/android-env.sh
      [[ "${RUSTUP_HOME:-}" == "$NUC_TOOLS/rustup" ]] || { echo "no $X86 target, and no rustup home in $NUC_TOOLS to add it to (scripts/install-android-tools.sh makes one)" >&2; exit 1; }
      rustup target list --installed | grep -qx "$X86" || rustup target add "$X86"
      nuc_remap_paths
      build "$X86"
    )
  fi
  SIMULATOR="$TARGET_DIR/ios-simulator-universal/$(dir)/$LIB"
  mkdir -p "$(dirname "$SIMULATOR")"
  lipo -create "$TARGET_DIR/aarch64-apple-ios-sim/$(dir)/shipped/$LIB" "$TARGET_DIR/$X86/$(dir)/shipped/$LIB" -output "$SIMULATOR"
fi

mkdir -p "$(dirname "$OUT")"
rm -rf "$OUT"
xcodebuild -create-xcframework \
  -library "$TARGET_DIR/aarch64-apple-ios/$(dir)/shipped/$LIB" -headers "$HEADERS" \
  -library "$SIMULATOR" -headers "$HEADERS" \
  -output "$OUT" >/dev/null
if command -v bun >/dev/null; then bun scripts/sync-native-shared.ts; fi
echo "Built $OUT"
