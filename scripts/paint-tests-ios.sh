#!/usr/bin/env bash
# Runs all iOS painter and motion Swift tests (including the UIKit tests in PaintTests.swift) on an iOS simulator
# without building NitroUI or the bench app.
#
#   scripts/paint-tests-ios.sh [simulator UDID]     (default: the first available iPhone simulator)
#
# Builds a minimal standalone SwiftPM package in target/paint-tests-ios/pkg with symlinks to the canonical
# NitroUI-free sources in native/paint/ios/{Paint,Motion}, packages/nitro-ui/ios/Accessibility/AccessibilitySpec.swift,
# and packages/nitro-ui/ios/Paint/Tests/*.swift, then runs `xcodebuild test` against the simulator.
# The test files sit six directories below the repository root (target/paint-tests-ios/pkg/Tests/T/*.swift),
# matching the relative vector path lookup used by ColorMathTests and WireValuesTests.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"

# Clear any inherited Xcode compilation-cache xcconfig (scripts/ci/common.sh sets SWIFT_OTHER_PREFIX_MAPPINGS,
# which rewrites #filePath and breaks vector file resolution in ColorMathTests / WireValuesTests).
unset XCODE_XCCONFIG_FILE

SIM="${1:-$(xcrun simctl list devices available | grep -m1 -E '^\s+iPhone' | grep -oE '[0-9A-F-]{36}')}"
[[ -n "$SIM" ]] || { echo "paint-tests-ios: no available iPhone simulator" >&2; exit 2; }
if [[ $# -gt 0 ]]; then shift; fi

PKG="$ROOT/target/paint-tests-ios/pkg"
DERIVED="$ROOT/target/paint-tests-ios/DerivedData"
LOG="$ROOT/target/paint-tests-ios/xcodebuild.log"

rm -rf "$PKG/Sources" "$PKG/Tests"
mkdir -p "$PKG/Sources/NitroCss" "$PKG/Tests/T" "$ROOT/target/paint-tests-ios"

for f in "$ROOT"/native/paint/ios/Paint/*.swift "$ROOT"/native/paint/ios/Motion/*.swift; do
  ln -s "$f" "$PKG/Sources/NitroCss/$(basename "$f")"
done
ln -s "$ROOT/packages/nitro-ui/ios/Accessibility/AccessibilitySpec.swift" "$PKG/Sources/NitroCss/AccessibilitySpec.swift"

for f in "$ROOT"/packages/nitro-ui/ios/Paint/Tests/*.swift; do
  ln -s "$f" "$PKG/Tests/T/$(basename "$f")"
done

cat > "$PKG/Package.swift" <<'EOF'
// swift-tools-version: 6.0
// Made by scripts/paint-tests-ios.sh.
import PackageDescription

let package = Package(
    name: "PaintTestsIOS",
    platforms: [.iOS(.v16)],
    products: [
        .library(name: "NitroCss", targets: ["NitroCss"]),
    ],
    targets: [
        .target(
            name: "NitroCss",
            swiftSettings: [
                .define("CSS_PAINT_TESTS"),
                .swiftLanguageMode(.v5),
                .unsafeFlags(["-strict-concurrency=minimal"]),
                .enableUpcomingFeature("InternalImportsByDefault"),
                .enableUpcomingFeature("MemberImportVisibility"),
            ]
        ),
        .testTarget(
            name: "T",
            dependencies: ["NitroCss"],
            swiftSettings: [
                .define("CSS_PAINT_TESTS"),
                .swiftLanguageMode(.v5),
                .unsafeFlags(["-strict-concurrency=minimal"]),
            ]
        ),
    ],
    swiftLanguageModes: [.v5]
)
EOF

cd "$PKG"
echo "== paint-tests-ios: simulator $SIM"
set +e
xcodebuild test \
  -scheme PaintTestsIOS \
  -destination "platform=iOS Simulator,id=$SIM" \
  -derivedDataPath "$DERIVED" \
  "$@" > "$LOG" 2>&1
rc=$?
set -e
grep -E '(Test Suite|Test Case|Suite |Test run|Passed|Failed|TEST SUCCEEDED|TEST FAILED|error:)' "$LOG" || true
if [[ "$rc" -ne 0 ]]; then
  echo "paint-tests-ios: xcodebuild failed (exit $rc); tail of $LOG:" >&2
  tail -n 60 "$LOG" >&2
  exit "$rc"
fi
if ! grep -qE 'Test run with [1-9][0-9]* tests?.*passed' "$LOG"; then
  echo "paint-tests-ios: xcodebuild exited 0 but no passing Swift Testing run was recorded in $LOG" >&2
  exit 1
fi
