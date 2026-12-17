#!/usr/bin/env bash
# Usage: scripts/test-styles.sh [--full | --visual <ios|android> <device-id>]
# No arguments: host checks on macOS or Linux with headless Chrome, no mobile device.
# --full adds the workspace, other layout providers and platform-independent painters.
# --visual runs Fabric and the NitroUI pixel comparison on the named device.
set -euo pipefail
case "${1:-}" in
  -h|--help) sed -n '2,5p' "$0" | sed 's/^# //'; exit 0 ;;
  "") [[ $# == 0 ]] || exit 2; mode=quick ;;
  --full) [[ $# == 1 ]] || { echo "unexpected arguments to --full" >&2; exit 2; }; mode=full ;;
  --visual)
    if [[ $# != 3 || ( "$2" != ios && "$2" != android ) || -z "$3" || "$3" == -* ]]; then
      echo "usage: $0 --visual <ios|android> <device-id>" >&2
      exit 2
    fi
    mode=visual ;;
  *) echo "unknown option: $1 (try --help)" >&2; exit 2 ;;
esac
source "$(dirname "$0")/ci/common.sh"
SECONDS=0
trap 'echo "Style checks failed ($mode, ${SECONDS}s)" >&2' ERR
need_nitro
# The host harness reads the tools from this checkout's target/ directory.
export CARGO_TARGET_DIR="$ROOT/target"
if [[ "$mode" == visual ]]; then
  source scripts/ci/chrome-path.sh
  [[ -x "$CHROME" ]] || { echo "Missing Chrome executable: $CHROME" >&2; exit 2; }
  # The Fabric scripts also build the CSS compiler used by the NitroUI bundler.
  step "Fabric Full and Lite on $2"
  "scripts/ci/rn-$2.sh" --run-smoke "$3"
  step "NitroUI engine and bench"
  if [[ "$2" == android ]]; then
    source scripts/android-env.sh
    abi="$(adb -s "$3" shell getprop ro.product.cpu.abi | tr -d '\r\n')"
    [[ "$abi" == arm64-v8a || "$abi" == x86_64 ]] || { echo "Unexpected ABI: $abi" >&2; exit 2; }
    ABIS="$abi" scripts/build-engine-android.sh
    scripts/bench-setup.sh --platform android
  else
    scripts/build-engine.sh
    scripts/bench-setup.sh
  fi
  step "NitroUI against Chrome on $2"
  scripts/test-pixels.sh "$2" "$3"
else
  echo "Host checks only. No native app or device pixels are tested."
  if [[ "$mode" == full && "$(uname -s)" != Darwin ]]; then
    echo "--full requires macOS. Run scripts/test-styles.sh without arguments on Linux." >&2
    exit 2
  fi
  if [[ "$mode" == full ]]; then
    scripts/ci/rust.sh
    NUC_SKIP_BENCH=1 scripts/ci/chrome.sh
    scripts/paint-tests-macos.sh
    scripts/ci/paint-jvm.sh --rerun
  else
    step "CSS profiles, cascade and Fabric layout"
    cargo test --locked -q --all-features -p css-compiler -p nucss-rn -p nucss-engine \
      --test rn_profiles --test cascade --test full_integration --test fabric_values \
      --test css --test rtl --test paint
    step "C++ Fabric logic"
    scripts/rn-cpp-tests.sh
    scripts/ci/chrome-layout.sh
  fi
  step "Fabric smoke reports and pixel comparison"
  bun test ./scripts/ci/rn-smoke-*.test.ts ./conformance/matrix
fi
echo "Style checks passed ($mode, ${SECONDS}s)"
