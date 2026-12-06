// swift-tools-version: 5.9
// MO-3: the mobile app's Rust (crates/escouade-mobile) in Capacitor under iOS. The XCFramework and the Swift bindings
// are built by scripts/mobile-ios.sh (cargo for the device and the simulator, uniffi-bindgen, xcodebuild
// -create-xcframework), never committed.
// CAR-4: EscouadeCar, the CarPlay scene's logic (the list of the agents that run, the call, the audio session, the
// fallback V3), apart from the Rust so that its XCTest runs on the simulator without it.
import PackageDescription

let package = Package(
    name: "EscouadeCapacitorMobile",
    platforms: [.iOS(.v15)],
    products: [
        .library(name: "EscouadeCapacitorMobile", targets: ["EscouadeMobilePlugin"]),
        .library(name: "EscouadeCar", targets: ["EscouadeCar"]),
    ],
    dependencies: [.package(url: "https://github.com/ionic-team/capacitor-swift-pm.git", from: "8.0.0")],
    targets: [
        .binaryTarget(name: "escouade_mobileFFI", path: "ios/escouade_mobileFFI.xcframework"),
        .target(name: "EscouadeMobileCore", dependencies: ["escouade_mobileFFI"], path: "ios/Sources/EscouadeMobileCore"),
        .target(name: "EscouadeCar", path: "ios/Sources/EscouadeCar"),
        .target(
            name: "EscouadeMobilePlugin",
            dependencies: [
                .product(name: "Capacitor", package: "capacitor-swift-pm"),
                .product(name: "Cordova", package: "capacitor-swift-pm"),
                "EscouadeMobileCore",
                "EscouadeCar",
            ],
            path: "ios/Sources/EscouadeMobilePlugin"
        ),
        .testTarget(name: "EscouadeCarTests", dependencies: ["EscouadeCar"], path: "ios/Tests/EscouadeCarTests"),
    ]
)
