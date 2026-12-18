#!/usr/bin/env bash
# Builds crates/nucss-engine for Android and puts it where the layout provider's CMakeLists.txt finds it:
# packages/nitro-ui/layout/android/<abi>/libnucss_engine.a, headers in .../android/include (build
# products, not committed). App authors need no Rust toolchain: they get these archives prebuilt.
#
# Uses the project-local toolchain (scripts/android-env.sh), never the shared one, and its own target directory
# (target/android) so the two toolchains don't invalidate each other's builds. ABIs: arm64-v8a by default (the
# emulator on Apple silicon and every current phone); ABIS="arm64-v8a x86_64" adds the x86_64 one once its Rust target
# is installed.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-env.sh

# release-android: the release profile with lto (Cargo.toml).
PROFILE="${PROFILE:-release-android}"
# NUC_ENGINE_FEATURES=trace: the engine with its timed phases (docs/internals/BENCH.md), for nuc-bench's app runs and profiling
# only; an app for users never gets it. Its own target directory, so the two builds don't replace each other.
FEATURES=()
if [[ -n "${NUC_ENGINE_FEATURES:-}" ]]; then
  FEATURES=(--features "$NUC_ENGINE_FEATURES")
fi
CRATE=nucss-engine
LIB=libnucss_engine.a
OUT=packages/nitro-ui/layout/android
ABIS="${ABIS:-arm64-v8a}"
export CARGO_TARGET_DIR="$PWD/target/android${NUC_ENGINE_FEATURES:+-${NUC_ENGINE_FEATURES//[^a-z]/-}}"
# The NDK's tools for this host: darwin-x86_64 on a Mac (also on Apple silicon), linux-x86_64 on Linux.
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
  # The NDK's linker and compiler for anything that links or builds C (the archive itself needs neither).
  export "CARGO_TARGET_${upper}_LINKER=$BIN/${triple}${NUC_ANDROID_API}-clang"
  export "CC_${triple//-/_}=$BIN/${triple}${NUC_ANDROID_API}-clang"
  export "AR_${triple//-/_}=$BIN/llvm-ar"
  # The archive alone, so the release profile's `lto` applies (scripts/build-engine.sh).
  cargo rustc -p "$CRATE" --lib --crate-type staticlib --target "$triple" --profile "$PROFILE" ${FEATURES[@]+"${FEATURES[@]}"}
  mkdir -p "$OUT/$abi"
  # Without debug information unless NUC_ENGINE_DEBUG_INFO=1 (scripts/build-engine.sh); the archive with it stays
  # in the target directory.
  if [[ "${NUC_ENGINE_DEBUG_INFO:-0}" == 1 ]]; then
    cp "$CARGO_TARGET_DIR/$triple/$(dir)/$LIB" "$OUT/$abi/$LIB"
  else
    "$BIN/llvm-strip" --strip-debug -o "$OUT/$abi/$LIB" "$CARGO_TARGET_DIR/$triple/$(dir)/$LIB"
  fi
done
rm -rf "$OUT/include"
cp -R "crates/$CRATE/include" "$OUT/include"
if command -v bun >/dev/null; then bun scripts/sync-native-shared.ts; fi
echo "Built $OUT ($ABIS${NUC_ENGINE_FEATURES:+, features: $NUC_ENGINE_FEATURES})"
