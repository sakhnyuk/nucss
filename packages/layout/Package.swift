// swift-tools-version: 6.4

import PackageDescription

// NitroUI's CLI copies this manifest into the app's `.nitro/native/layout-provider/` and links the package's files
// beside it, so `../nitro-ui-layout` is the sibling wrapper of NitroUI's common layout package.
let package = Package(
    name: "NitroLayoutCss",
    platforms: [.iOS(.v16), .macOS(.v13)],
    products: [
        .library(name: "NitroLayoutProvider", targets: ["NitroLayoutCss"]),
    ],
    dependencies: [
        .package(path: "../nitro-ui-layout"),
    ],
    targets: [
        // The Rust engine, prebuilt by scripts/build-engine.sh: app authors need no Rust toolchain.
        .binaryTarget(name: "NucssEngine", path: "NucssEngine.xcframework"),
        .target(
            name: "NitroLayoutCss",
            dependencies: [
                .product(name: "NitroLayout", package: "nitro-ui-layout"),
                "NucssEngine",
            ],
            path: ".",
            sources: ["Sources"],
            publicHeadersPath: "include"
        ),
    ]
)
