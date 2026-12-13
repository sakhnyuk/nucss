# Sourced by scripts/ci/rn-ios.sh and scripts/ci/rn-android.sh for --showcase: apps/rn-showcase (Expo, @nucss/rn with
# @nucss/tailwind) compiled Debug for the platform, without running it. Its native projects are generated
# (`expo prebuild`, ios/ and android/ are ignored) and its packages installed without a lockfile, as its README does,
# so this build follows Expo's current releases within package.json's ranges. It needs the @nucss/rn engine for the
# platform, which the bench apps' build leaves in packages/rn.

rn_showcase_setup() { # platform
  local app="$ROOT/apps/rn-showcase"
  step "apps/rn-showcase: npm install and expo prebuild ($1)"
  (cd "$app" && npm install --install-links --legacy-peer-deps --no-audit --no-fund)
  (cd "$app" && npx expo prebuild --platform "$1" --no-install --clean)
}

rn_showcase_ios() {
  local app="$ROOT/apps/rn-showcase" workspace scheme log="$RN_OUT/ios/build-showcase.log"
  rn_showcase_setup ios
  (cd "$app/ios" && rn_pod_install)
  workspace="$(cd "$app/ios" && ls -d ./*.xcworkspace | head -1)"
  scheme="$(basename "$workspace" .xcworkspace)"
  step "apps/rn-showcase for the simulator (Debug, compile only)"
  if ! (cd "$app/ios" && xcodebuild -workspace "$workspace" -scheme "$scheme" -configuration Debug \
    -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
    CODE_SIGNING_ALLOWED=NO -derivedDataPath "$RN_OUT/ios/dd-showcase" build) >"$log" 2>&1; then
    grep -E 'error:|\*\* BUILD FAILED' "$log" | head -40 >&2 || true
    tail -40 "$log" >&2
    exit 1
  fi
}

rn_showcase_android() {
  local app="$ROOT/apps/rn-showcase" log="$RN_OUT/android/build-showcase.log"
  rn_showcase_setup android
  step "apps/rn-showcase, debug APK ($ABI, compile only)"
  if ! (cd "$app/android" && ./gradlew assembleDebug --no-daemon -PreactNativeArchitectures="$ABI") >"$log" 2>&1; then
    grep -E '^e: |error:|FAILURE|What went wrong' -A3 "$log" | head -60 >&2 || true
    tail -40 "$log" >&2
    exit 1
  fi
}
