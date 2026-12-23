// swift-tools-version: 6.0
// hb-sam3: Ballerkennung mit SAM 3.1 (MLX, Apple Silicon) als Helfer von `hb`.
// Gebaut auf dem Build-Rechner mit `make m2-sam3` (arm64), eingebettet in die hb-Datei.
import PackageDescription

let package = Package(
    name: "hb-sam3",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(url: "https://github.com/thesepehrm/sam31-swift", exact: "0.1.1"),
    ],
    targets: [
        .executableTarget(
            name: "hb-sam3",
            dependencies: [.product(name: "SAM31", package: "sam31-swift")]
        ),
    ],
    swiftLanguageModes: [.v6]
)
