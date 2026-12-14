#!/bin/sh
# Generate the Kotlin and Swift bindings for rain-core.
#
# UniFFI reads the interface from the compiled library ("library mode"), so
# this builds rain-core for this computer first. The output is committed, so
# the phone builds don't need to run this; run it after changing the core's
# exported API.
set -eu
cd "$(dirname "$0")/.."

cargo build -p rain-core --lib
case "$(uname -s)" in
  Darwin) lib=target/debug/librain_core.dylib ;;
  *) lib=target/debug/librain_core.so ;;
esac

kotlin_out=apps/android/app/src/main/java
swift_out=apps/ios/RAIN/Generated

cargo run -q -p uniffi-bindgen -- generate --library "$lib" --language kotlin --out-dir "$kotlin_out" --no-format
cargo run -q -p uniffi-bindgen -- generate --library "$lib" --language swift --out-dir "$swift_out" --no-format

echo "Kotlin: $kotlin_out/uniffi/rain_core/rain_core.kt"
echo "Swift:  $swift_out/rain_core.swift (+ rain_coreFFI.h, rain_coreFFI.modulemap)"
