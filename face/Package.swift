// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "Luna",
    platforms: [.macOS(.v26)],
    targets: [.executableTarget(name: "Luna", swiftSettings: [.swiftLanguageMode(.v5)])]
)
