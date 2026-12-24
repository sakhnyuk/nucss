// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "NucssRn",
    platforms: [.iOS(.v16)],
    products: [
        .library(name: "NucssRn", targets: ["NucssRnFabric"]),
    ],
    // RN resolves these paths from build/generated/autolinking/libs/NucssRn.
    dependencies: [
        .package(name: "ReactNative", path: "../../../../xcframeworks"),
        .package(name: "React-GeneratedCode", path: "../../../ios"),
    ],
    targets: [
        .binaryTarget(name: "NucssRnEngine", path: "ios/NucssRn.xcframework"),
        .target(
            name: "NucssRn",
            path: "ios",
            sources: ["NucRnCssPaintBridge.swift", "Motion", "Paint"],
            swiftSettings: [
                .swiftLanguageMode(.v5),
                .enableUpcomingFeature("InternalImportsByDefault"),
                .enableUpcomingFeature("MemberImportVisibility"),
            ]
        ),
        .target(
            name: "NucssRnFabric",
            dependencies: [
                "NucssRn",
                "NucssRnEngine",
                .product(name: "ReactHeaders", package: "ReactNative"),
                .product(name: "ReactNativeHeaders", package: "ReactNative"),
                .product(name: "ReactNativeDependenciesHeaders", package: "ReactNative"),
                .product(name: "ReactAppHeaders", package: "React-GeneratedCode"),
            ],
            path: ".",
            // In a workspace cpp also contains standalone test executables.
            sources: [
                "cpp/CssViewShadowNode.cpp",
                "cpp/NucRnCommitHook.cpp",
                "cpp/NucRnEventListener.cpp",
                "cpp/NucRnJsi.cpp",
                "cpp/NucRnMotion.cpp",
                "cpp/NucRnPropsFastPath.cpp",
                "cpp/NucRnRegistry.cpp",
                "cpp/NucRnRuntime.cpp",
                "cpp/NucRnTargetRegistry.cpp",
                "cpp/NucRnValues.cpp",
                "ios/CssViewComponentView.mm",
                "ios/NucRnColorRoles.mm",
                "ios/NucRnDisplayLink.mm",
                "ios/NucRnModule.mm",
                "ios/NucRnPlatform.mm",
            ],
            publicHeadersPath: "ios/include",
            cxxSettings: [
                .headerSearchPath("cpp"),
                .headerSearchPath("ios"),
                .define("RCT_NEW_ARCH_ENABLED", to: "1"),
                .define("NUC_RN_FULL", to: "1"),
                // Match the prebuilt React framework's C++ ABI in each configuration.
                .define("DEBUG", .when(configuration: .debug)),
                .define("NDEBUG", .when(configuration: .release)),
            ],
            linkerSettings: [
                .linkedFramework("UIKit"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("CoreText"),
                .linkedFramework("Foundation"),
            ]
        ),
    ],
    cxxLanguageStandard: .cxx20
)
