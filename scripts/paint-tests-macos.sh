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
PAINT="$ROOT/packages/core/ios/Paint"
PKG="$ROOT/target/paint-tests/pkg"

rm -rf "$PKG/Sources" "$PKG/Tests"
mkdir -p "$PKG/Sources/NitroCss" "$PKG/Tests/T"
for f in Codes ColorMath WireValues FontMatch; do
  ln -s "$PAINT/$f.swift" "$PKG/Sources/NitroCss/$f.swift"
done
ln -s "$ROOT/packages/core/ios/Accessibility/AccessibilitySpec.swift" "$PKG/Sources/NitroCss/AccessibilitySpec.swift"
echo 'enum CssPaint {}' > "$PKG/Sources/NitroCss/CssPaint.swift"
for f in TestEncoder ColorMathTests WireValuesTests FontMatchTests AccessibilityTests; do
  ln -s "$PAINT/Tests/$f.swift" "$PKG/Tests/T/$f.swift"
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
