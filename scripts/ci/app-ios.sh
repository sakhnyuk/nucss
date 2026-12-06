#!/usr/bin/env bash
# The engine's XCFramework and the showcase app built for an iOS simulator (Debug), from this checkout's packages.
#   scripts/ci/app-ios.sh [simulator UDID]     (default: the first available iPhone simulator)
# NUC_APP_TESTS=1 also runs the app's own tests in it (showcase/harness, NitroUI's harness).
# NUC_COMPILE_CACHE=<dir> caches the app's compiles there (compile_cache in scripts/ci/common.sh).
source "$(dirname "$0")/common.sh"
need_nitro
SIM="${1:-$(xcrun simctl list devices available | grep -m1 -E '^\s+iPhone' | grep -oE '[0-9A-F-]{36}')}"
[[ -n "$SIM" ]] || { echo "app-ios: no iPhone simulator" >&2; exit 2; }
step "the engine for iOS"
scripts/build-engine.sh
step "the CSS compiler"
scripts/build-compiler-wasm.sh
step "the showcase app's dependencies"
scripts/showcase-setup.sh
compile_cache ios
step "the showcase app for simulator $SIM"
(cd showcase && bun run ios --build-only --device "$SIM")
compile_cache_report ios
if [[ "${NUC_APP_TESTS:-0}" == 1 ]]; then
  step "the showcase app's tests"
  (cd showcase && bun run test:ios -- --device "$SIM" --skip-build)
fi
