# apps/ios

RAIN for iPhone: SwiftUI over the shared Rust core (`crates/rain-core`,
through UniFFI as a static library). Everything runs on the phone.

- **Chats, memory, routines, settings**: `RAIN/Views/`.
- **Keys**: in the Keychain, this device only (`Core.swift`).
- **On-device model**: Apple's Foundation Models on iOS 26 with Apple
  Intelligence (`OnDeviceModel.swift`).
- **Routines**: background app refresh plus a catch-up whenever the app
  opens (`Routines.swift`). iOS chooses the exact background times.

## Build (on a Mac with Xcode)

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
brew install xcodegen
sh scripts/ios-lib.sh              # RainCore.xcframework
cd apps/ios && xcodegen generate   # RAIN.xcodeproj
open RAIN.xcodeproj
```

The Phone apps workflow on GitHub builds it for the simulator on every
push. To run it on an iPhone or ship it, set your Apple Developer team in
Xcode's Signing settings, then archive and upload to TestFlight or the
App Store.
