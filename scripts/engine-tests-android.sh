#!/usr/bin/env bash
# Runs integration tests of crates/nucss-engine on an Android device or emulator: built for
# aarch64-linux-android with the project-local toolchain (scripts/android-env.sh), pushed with adb, run there. For what
# depends on the platform's C library and threads (bionic's thread-local destructors are not Darwin's), such as
# tests/threads.rs (a node destroyed on Hermes's GC thread, docs/internals/NITRO-UI.md gap 6).
#
#   scripts/engine-tests-android.sh <adb serial> [test target ...]     (default: threads)
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-env.sh >/dev/null
SERIAL="${1:?adb serial (adb devices)}"
shift
[[ $# -gt 0 ]] && TESTS=("$@") || TESTS=(threads)
TRIPLE=aarch64-linux-android
BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin"
export CARGO_TARGET_DIR="$PWD/target/android-tests"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/${TRIPLE}${NUC_ANDROID_API}-clang"
export CC_aarch64_linux_android="$BIN/${TRIPLE}${NUC_ANDROID_API}-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
DEST=/data/local/tmp/nuc-engine-tests
adb -s "$SERIAL" shell mkdir -p "$DEST"
status=0
for t in "${TESTS[@]}"; do
  exe="$(cargo test -q -p nucss-engine --release --target "$TRIPLE" --test "$t" --no-run --message-format=json \
    | grep -o '"executable":"[^"]*"' | tail -1 | sed 's/"executable":"//; s/"$//')"
  [[ -n "$exe" ]] || { echo "engine-tests-android: no test binary for $t" >&2; exit 1; }
  adb -s "$SERIAL" push "$exe" "$DEST/$t" >/dev/null
  echo "== $t on $SERIAL ($(adb -s "$SERIAL" shell getprop ro.product.model | tr -d '\r'), Android $(adb -s "$SERIAL" shell getprop ro.build.version.release | tr -d '\r'))"
  adb -s "$SERIAL" shell "cd $DEST && ./$t" || status=1
done
adb -s "$SERIAL" shell rm -rf "$DEST"
exit "$status"
