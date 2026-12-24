// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "NucssRnLite",
    platforms: [.iOS("15.1")],
    products: [
        .library(name: "NucssRnLite", targets: ["NucssRnLite"]),
    ],
    // RN resolves these paths from build/generated/autolinking/libs/NucssRnLite.
    dependencies: [
        .package(name: "ReactNative", path: "../../../../xcframeworks"),
        .package(name: "React-GeneratedCode", path: "../../../ios"),
    ],
    targets: [
        .binaryTarget(name: "NucssRnLiteEngine", path: "ios/NucssRnLite.xcframework"),
        .target(
            name: "NucssRnLite",
            dependencies: [
                "NucssRnLiteEngine",
                .product(name: "ReactHeaders", package: "ReactNative"),
                .product(name: "ReactNativeHeaders", package: "ReactNative"),
                .product(name: "ReactNativeDependenciesHeaders", package: "ReactNative"),
                .product(name: "ReactAppHeaders", package: "React-GeneratedCode"),
            ],
            path: ".",
            sources: [
                "cpp",
                "ios/NucRnColorRoles.mm",
                "ios/NucRnDisplayLink.mm",
                "ios/NucRnLiteModule.mm",
                "ios/NucRnPlatform.mm",
            ],
            publicHeadersPath: "ios/include",
            cxxSettings: [
                .headerSearchPath("cpp"),
                .headerSearchPath("ios"),
                .define("RCT_NEW_ARCH_ENABLED", to: "1"),
                // Match the prebuilt React framework's C++ ABI in each configuration.
                .define("DEBUG", .when(configuration: .debug)),
                .define("NDEBUG", .when(configuration: .release)),
            ],
            linkerSettings: [
                .linkedFramework("Foundation"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("UIKit"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("CoreText"),
            ]
        ),
    ],
    cxxLanguageStandard: .cxx20
)
