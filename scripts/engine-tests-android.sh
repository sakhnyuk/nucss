#!/usr/bin/env bash
# Runs integration tests of crates/nucss-engine on an Android device or emulator: built for the device's ABI
# (arm64-v8a or x86_64) with the project-local toolchain (scripts/android-env.sh), pushed with adb, and run there.
# For what depends on the platform's C library and threads (bionic's thread-local destructors are not Darwin's),
# such as tests/threads.rs (a node destroyed on Hermes's GC thread, docs/internals/NITRO-UI.md gap 6).
#
#   scripts/engine-tests-android.sh [--abi arm64-v8a|x86_64] <adb serial> [test target ...]     (default: threads)
#
# The target ABI defaults to `NUC_ANDROID_ABI`, else `ABI`, else `adb -s <serial> shell getprop ro.product.cpu.abi`.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-env.sh >/dev/null

ABI_ARG="${NUC_ANDROID_ABI:-${ABI:-}}"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --abi)
      ABI_ARG="${2:?--abi requires arm64-v8a or x86_64}"
      shift 2
      ;;
    --abi=*)
      ABI_ARG="${1#--abi=}"
      shift
      ;;
    --)
      shift
      break
      ;;
    *)
      break
      ;;
  esac
done

SERIAL="${1:?adb serial (adb devices)}"
shift
[[ $# -gt 0 ]] && TESTS=("$@") || TESTS=(threads)

if [[ -z "$ABI_ARG" ]]; then
  ABI_ARG="$(adb -s "$SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r\n')"
fi
case "$ABI_ARG" in
  arm64-v8a) TRIPLE=aarch64-linux-android ;;
  x86_64) TRIPLE=x86_64-linux-android ;;
  *) echo "engine-tests-android: unsupported ABI '$ABI_ARG' (expected arm64-v8a or x86_64)" >&2; exit 2 ;;
esac

case "$(uname -s)" in
  Darwin) NDK_HOST=darwin-x86_64 ;;
  Linux) NDK_HOST=linux-x86_64 ;;
  *) NDK_HOST="" ;;
esac
BIN=""
if [[ -n "$NDK_HOST" && -d "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$NDK_HOST/bin" ]]; then
  BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$NDK_HOST/bin"
else
  BIN="$(ls -d "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin 2>/dev/null | head -1 || true)"
fi
[[ -d "$BIN" ]] || { echo "engine-tests-android: NDK $ANDROID_NDK_VERSION toolchain missing in $ANDROID_NDK_HOME" >&2; exit 1; }

UPPER="$(echo "$TRIPLE" | tr 'a-z-' 'A-Z_')"
export CARGO_TARGET_DIR="$PWD/target/android-tests"
export "CARGO_TARGET_${UPPER}_LINKER=$BIN/${TRIPLE}${NUC_ANDROID_API}-clang"
export "CC_${TRIPLE//-/_}=$BIN/${TRIPLE}${NUC_ANDROID_API}-clang"
export "AR_${TRIPLE//-/_}=$BIN/llvm-ar"

DEST=/data/local/tmp/nuc-engine-tests
adb -s "$SERIAL" shell mkdir -p "$DEST"
status=0
for t in "${TESTS[@]}"; do
  exe="$(cargo test -q -p nucss-engine --release --target "$TRIPLE" --test "$t" --no-run --message-format=json \
    | grep -o '"executable":"[^"]*"' | tail -1 | sed 's/"executable":"//; s/"$//')"
  [[ -n "$exe" ]] || { echo "engine-tests-android: no test binary for $t ($TRIPLE)" >&2; exit 1; }
  adb -s "$SERIAL" push "$exe" "$DEST/$t" >/dev/null
  echo "== $t ($ABI_ARG / $TRIPLE) on $SERIAL ($(adb -s "$SERIAL" shell getprop ro.product.model | tr -d '\r'), Android $(adb -s "$SERIAL" shell getprop ro.build.version.release | tr -d '\r'))"
  adb -s "$SERIAL" shell "cd $DEST && ./$t" || status=1
done
adb -s "$SERIAL" shell rm -rf "$DEST"
exit "$status"
