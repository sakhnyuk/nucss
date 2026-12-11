#!/usr/bin/env bash
# Builds crates/nucss-rn (--features full) for Android and writes prebuilt static archives and headers to:
# packages/rn/android/prebuilt/<abi>/libnucss_rn.a and .../prebuilt/include/nucss_rn.h
# (build products, not committed).
#
# Uses the project-local toolchain (scripts/android-env.sh) and its own target directory
# (target/android-rn-full). ABIs: arm64-v8a by default; ABIS="arm64-v8a x86_64" adds x86_64.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-env.sh

PROFILE="${PROFILE:-release-android}"
CRATE=nucss-rn
LIB=libnucss_rn.a
OUT=packages/rn/android/prebuilt
ABIS="${ABIS:-arm64-v8a}"
export CARGO_TARGET_DIR="$PWD/target/android-rn-full"

BIN="$(ls -d "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin 2>/dev/null | head -1)"
[ -d "$BIN" ] || { echo "NDK $ANDROID_NDK_VERSION is missing: run scripts/install-android-tools.sh" >&2; exit 1; }
source scripts/rust-paths.sh
nuc_remap_paths

dir() { [ "$PROFILE" = dev ] && echo debug || echo "$PROFILE"; }
for abi in $ABIS; do
  case "$abi" in
    arm64-v8a) triple=aarch64-linux-android ;;
    x86_64) triple=x86_64-linux-android ;;
    *) echo "unknown ABI $abi" >&2; exit 1 ;;
  esac
  upper=$(echo "$triple" | tr 'a-z-' 'A-Z_')
  export "CARGO_TARGET_${upper}_LINKER=$BIN/${triple}${NUC_ANDROID_API}-clang"
  export "CC_${triple//-/_}=$BIN/${triple}${NUC_ANDROID_API}-clang"
  export "AR_${triple//-/_}=$BIN/llvm-ar"
  cargo rustc -p "$CRATE" --features full --lib --crate-type staticlib --target "$triple" --profile "$PROFILE"
  mkdir -p "$OUT/$abi"
  if [[ "${NUC_ENGINE_DEBUG_INFO:-0}" == 1 ]]; then
    cp "$CARGO_TARGET_DIR/$triple/$(dir)/$LIB" "$OUT/$abi/$LIB"
  else
    "$BIN/llvm-strip" --strip-debug -o "$OUT/$abi/$LIB" "$CARGO_TARGET_DIR/$triple/$(dir)/$LIB"
  fi
done
rm -rf "$OUT/include"
cp -R "crates/$CRATE/include" "$OUT/include"
if command -v bun >/dev/null; then bun scripts/sync-native-shared.ts; fi
echo "Built $OUT ($ABIS)"
