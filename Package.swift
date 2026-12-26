// swift-tools-version: 6.2
import CompilerPluginSupport
import PackageDescription

let package = Package(
    name: "kotana-observable",
    platforms: [.iOS(.v26), .macOS(.v26), .tvOS(.v26), .watchOS(.v26), .visionOS(.v26), .macCatalyst(.v26)],
    products: [
        .library(name: "KotanaObservable", targets: ["KotanaObservable"]),
        .library(name: "KotanaUIKit", targets: ["KotanaUIKit"]),
        .library(name: "KotanaObservableTesting", targets: ["KotanaObservableTesting"]),
        .library(name: "KotanaTranslation", targets: ["KotanaTranslation"]),
    ],
    dependencies: [.package(url: "https://github.com/swiftlang/swift-syntax.git", "602.0.0"..<"700.0.0")],
    targets: [
        .macro(
            name: "KotanaObservableMacros",
            dependencies: [
                .product(name: "SwiftSyntaxMacros", package: "swift-syntax"),
                .product(name: "SwiftCompilerPlugin", package: "swift-syntax"),
            ],
            path: "swift/Sources/KotanaObservableMacros",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
        .target(
            name: "KotanaObservable",
            dependencies: ["KotanaObservableMacros"],
            path: "swift/Sources/KotanaObservable",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
        .target(
            name: "KotanaUIKit",
            dependencies: ["KotanaObservable"],
            path: "swift/Sources/KotanaUIKit",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
        .target(
            name: "KotanaTranslation",
            dependencies: ["KotanaObservable"],
            path: "swift/Sources/KotanaTranslation",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
        .target(
            name: "KotanaObservableTesting",
            dependencies: ["KotanaObservable"],
            path: "swift/Sources/KotanaObservableTesting",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
        .testTarget(
            name: "KotanaObservableTests",
            dependencies: [
                "KotanaObservable",
                "KotanaObservableMacros",
                "KotanaObservableTesting",
                .product(name: "SwiftSyntaxMacroExpansion", package: "swift-syntax"),
                .product(name: "SwiftSyntaxMacrosGenericTestSupport", package: "swift-syntax"),
            ],
            path: "swift/Tests/KotanaObservableTests",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
    ],
    swiftLanguageModes: [.v6]
)
