#!/usr/bin/env bash
# Runs the platform-independent Android painter, motion, accessibility, and RN inline-prop unit tests on the JVM
# (packages/nitro-ui/android/jvm-tests, no emulator or Android SDK required beyond JDK 17 and Gradle).
#
#   scripts/ci/paint-jvm.sh [gradle args...]
source "$(dirname "$0")/common.sh"
android_env
step "Android painter JVM unit tests (packages/nitro-ui/android/jvm-tests)"
"$ROOT/bench/android/gradlew" -p "$ROOT/packages/nitro-ui/android/jvm-tests" test --no-daemon "$@"
