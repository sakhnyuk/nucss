#!/usr/bin/env bash
# The engine for both Android ABIs and the showcase app's debug APK holding both, from this checkout's packages: one
# Gradle run builds the app's Kotlin, resources and bundle once and its C++ for each ABI.
#   scripts/ci/app-android.sh
# NUC_COMPILE_CACHE=<dir> caches the app's C and C++ there (compile_cache in scripts/ci/common.sh).
source "$(dirname "$0")/common.sh"
need_nitro
android_env
step "the engine for Android (arm64-v8a, x86_64)"
ABIS="arm64-v8a x86_64" scripts/build-engine-android.sh
step "the CSS compiler"
scripts/build-compiler-wasm.sh
step "the showcase app's dependencies"
scripts/showcase-setup.sh
compile_cache android
step "the showcase app, debug APK (arm64-v8a, x86_64)"
(cd showcase && bun run android --build-only)
compile_cache_report android
