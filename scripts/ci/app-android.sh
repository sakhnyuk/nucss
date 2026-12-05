#!/usr/bin/env bash
# The engine for both Android ABIs and the showcase app's debug APK for each, from this checkout's packages.
#   scripts/ci/app-android.sh
source "$(dirname "$0")/common.sh"
need_nitro
source scripts/android-env.sh
step "the engine for Android (arm64-v8a, x86_64)"
ABIS="arm64-v8a x86_64" scripts/build-engine-android.sh
step "the CSS compiler"
scripts/build-compiler-wasm.sh
step "the showcase app's dependencies"
scripts/showcase-setup.sh
for abi in arm64-v8a x86_64; do
  step "the showcase app, debug APK, $abi"
  (cd showcase && bun run android --build-only --abi "$abi")
done
