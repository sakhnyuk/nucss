#!/usr/bin/env bash
source "$(dirname "$0")/../common.sh"
work="$1" platform="$2" abi="$3" package="$4" rn="$5"
if [[ "$platform" == android ]]; then
  source "$ROOT/scripts/ci/rn-common.sh"
  android_env
  cd "$work/app/android"
  export CMAKE_BUILD_PARALLEL_LEVEL=2
  export JAVA_TOOL_OPTIONS="${JAVA_TOOL_OPTIONS:-} -XX:ActiveProcessorCount=2"
  java -version
  cat gradle/wrapper/gradle-wrapper.properties build.gradle
  grep -E '^(agp|kotlin) =' ../node_modules/@react-native/gradle-plugin/gradle/libs.versions.toml
  ./gradlew --no-daemon --max-workers=2 --no-parallel --no-configuration-cache --no-build-cache \
    -I "$ROOT/scripts/ci/rn-compat/versions.gradle" -PnucVersion="$rn" -PnucPackage="$package" \
    -PreactNativeArchitectures="$abi" :app:checkNucReactAndroid :app:assembleRelease
  rn_check_page_size app/build/outputs/apk/release/app-release.apk "$abi" "$package"
else
  cd "$work/app/ios"
  export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
  xcodebuild -version
  pod --version
  pod install
  cp Podfile.lock "$work/Podfile.lock"
  xcodebuild -workspace HelloWorld.xcworkspace -scheme HelloWorld -configuration Release \
    -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
    CODE_SIGNING_ALLOWED=NO -jobs 2 -derivedDataPath "$work/dd" build
fi
