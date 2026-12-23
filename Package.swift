// swift-tools-version: 6.2
import CompilerPluginSupport
import PackageDescription

let package = Package(
    name: "kotana-observable",
    platforms: [.iOS(.v17), .macOS(.v14), .tvOS(.v17), .watchOS(.v10), .visionOS(.v1), .macCatalyst(.v17)],
    products: [.library(name: "KotanaObservable", targets: ["KotanaObservable"])],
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
        .testTarget(
            name: "KotanaObservableTests",
            dependencies: [
                "KotanaObservable",
                "KotanaObservableMacros",
                .product(name: "SwiftSyntaxMacroExpansion", package: "swift-syntax"),
                .product(name: "SwiftSyntaxMacrosGenericTestSupport", package: "swift-syntax"),
            ],
            path: "swift/Tests/KotanaObservableTests",
            swiftSettings: [.treatAllWarnings(as: .error)]
        ),
    ],
    swiftLanguageModes: [.v6]
)
