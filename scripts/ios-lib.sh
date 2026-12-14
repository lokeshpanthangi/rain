#!/bin/sh
# Builds rain-core for iPhone and the simulator and wraps both in
# apps/ios/RainCore.xcframework, with the UniFFI header and module map.
# Runs on a Mac with Xcode and these Rust targets:
#   rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
set -eu
cd "$(dirname "$0")/.."
profile=release-mobile
# One deployment target for Rust and the C code it builds (SQLite, aws-lc).
export IPHONEOS_DEPLOYMENT_TARGET=17.0
for t in aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios; do
  cargo build -p rain-core --lib --profile "$profile" --target "$t"
done
out=target/ios
rm -rf "$out" apps/ios/RainCore.xcframework
mkdir -p "$out/headers" "$out/sim"
cp apps/ios/RAIN/Generated/rain_coreFFI.h "$out/headers/"
cp apps/ios/RAIN/Generated/rain_coreFFI.modulemap "$out/headers/module.modulemap"
lipo -create \
  "target/aarch64-apple-ios-sim/$profile/librain_core.a" \
  "target/x86_64-apple-ios/$profile/librain_core.a" \
  -output "$out/sim/librain_core.a"
xcodebuild -create-xcframework \
  -library "target/aarch64-apple-ios/$profile/librain_core.a" -headers "$out/headers" \
  -library "$out/sim/librain_core.a" -headers "$out/headers" \
  -output apps/ios/RainCore.xcframework
