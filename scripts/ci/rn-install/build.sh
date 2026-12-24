#!/usr/bin/env bash
# Extra build variants. Bare Release uses rn-compat.sh unchanged.
source "$(dirname "$0")/../common.sh"
work="$1" platform="$2" mode="$3" package="$4" abi="$5" flag="$6" rn="$7" manager="$8" scheme="$9"
export RCT_METRO_PORT="${RCT_METRO_PORT:-8081}"
if [[ "$platform" == android ]]; then
  source "$ROOT/scripts/ci/rn-common.sh"
  android_env
  cd "$work/app/android"
  export CMAKE_BUILD_PARALLEL_LEVEL=2
  export JAVA_TOOL_OPTIONS="${JAVA_TOOL_OPTIONS:-} -XX:ActiveProcessorCount=2"
  export PATH="$work/guards:$PATH"
  if [[ "$mode" == Debug ]]; then
    options=("-PreactNativeArchitectures=$abi" "-PreactNativeDevServerPort=$RCT_METRO_PORT")
  else
    options=("-P$flag=true" :app:checkNucReactAndroid)
  fi
  ./gradlew --no-daemon --max-workers=2 --console=plain --no-parallel --no-configuration-cache --no-build-cache \
    -I "$ROOT/scripts/ci/rn-compat/versions.gradle" -PnucVersion="$rn" -PnucPackage="$package" \
    "${options[@]}" ":app:assemble$mode"
  if [[ "$mode" == Release ]]; then
    rn_check_page_size app/build/outputs/apk/release/app-release.apk "$abi" "$package"
  fi
else
  cd "$work/app/ios"
  export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
  export RCT_NO_LAUNCH_PACKAGER=1
  if [[ "$manager" == swiftpm ]]; then
    project=(-project "$scheme.xcodeproj")
  else
    if [[ "$mode" == Release ]]; then
      pod install
      cp Podfile.lock "$work/Podfile.lock"
    fi
    project=(-workspace "$scheme.xcworkspace")
  fi
  # Let the destination select the app SDK. A global -sdk also targets host Swift macros at iOS.
  xcodebuild "${project[@]}" -scheme "$scheme" -configuration "$mode" \
    -destination 'generic/platform=iOS Simulator' ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
    CODE_SIGNING_ALLOWED=NO -jobs 2 -derivedDataPath "$work/dd-$mode" build
fi
