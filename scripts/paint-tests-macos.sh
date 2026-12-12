#!/usr/bin/env bash
# Runs the platform-independent tests of packages/core/ios/Paint/Tests on macOS with `swift test`: the wire
# reader (WireValuesTests) and the color math (ColorMathTests), against the vectors Rust writes
# (crates/css-paint/tests/vectors, crates/css-compiler/tests/vectors), and the font matcher (FontMatchTests, the
# cases of packages/core/test/vectors/font-match.txt). The UIKit tests (PaintTests,
# BoxGeometryTests) need an iOS test target and are not run here.
#
# The package is made in target/paint-tests/pkg (a build product, not committed): its sources and tests are
# symlinks to the files in ios/Paint, plus an empty `CssPaint` namespace (CssPaint.swift itself needs UIKit). The
# tests find the vectors six directories above their file, which from target/paint-tests/pkg/Tests/T is this
# repository's root, as it is from ios/Paint/Tests.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
PAINT_SRC="$ROOT/native/paint/ios/Paint"
PAINT_TESTS="$ROOT/packages/core/ios/Paint/Tests"
PKG="$ROOT/target/paint-tests/pkg"

rm -rf "$PKG/Sources" "$PKG/Tests"
mkdir -p "$PKG/Sources/NitroCss" "$PKG/Tests/T"
for f in Codes ColorMath WireValues FontMatch InlineCascade BoxGeometry; do
  ln -s "$PAINT_SRC/$f.swift" "$PKG/Sources/NitroCss/$f.swift"
done
ln -s "$ROOT/packages/core/ios/Accessibility/AccessibilitySpec.swift" "$PKG/Sources/NitroCss/AccessibilitySpec.swift"
echo 'enum CssPaint {}' > "$PKG/Sources/NitroCss/CssPaint.swift"
for f in TestEncoder ColorMathTests WireValuesTests FontMatchTests AccessibilityTests InlineCascadeTests LayersClipTests; do
  ln -s "$PAINT_TESTS/$f.swift" "$PKG/Tests/T/$f.swift"
done
cat > "$PKG/Package.swift" <<'EOF'
// swift-tools-version: 6.0
// Made by scripts/paint-tests-macos.sh.
import PackageDescription

let package = Package(
    name: "PaintTests",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "NitroCss", swiftSettings: [.define("CSS_PAINT_TESTS")]),
        .testTarget(name: "T", dependencies: ["NitroCss"], swiftSettings: [.define("CSS_PAINT_TESTS")]),
    ],
    swiftLanguageModes: [.v5]
)
EOF
cd "$PKG"
swift test "$@"

# Verify that canonical `native/paint/ios/` compiles standalone against the iOS Simulator SDK
# with packages/core/Package.swift's Swift flags and zero NitroUI dependencies.
if IOS_SDK="$(xcrun --sdk iphonesimulator --show-sdk-path 2>/dev/null)" && [[ -n "$IOS_SDK" ]]; then
  echo "Typechecking standalone native/paint/ios against $IOS_SDK..."
  swiftc -typecheck \
    -sdk "$IOS_SDK" \
    -target arm64-apple-ios16.0-simulator \
    -swift-version 5 \
    -strict-concurrency=minimal \
    -enable-upcoming-feature InternalImportsByDefault \
    -enable-upcoming-feature MemberImportVisibility \
    "$ROOT"/native/paint/ios/Paint/*.swift \
    "$ROOT"/native/paint/ios/Motion/*.swift
else
  echo "warning: iphonesimulator SDK not found; skipping standalone native/paint/ios swiftc -typecheck" >&2
fi
