#!/bin/sh
# Builds rain-core for the Android ABIs into the app's jniLibs folder.
# Needs: cargo-ndk (cargo install cargo-ndk), an Android NDK in
# ANDROID_NDK_HOME, and the Rust targets:
#   rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
set -eu
cd "$(dirname "$0")/.."
cargo ndk \
  -t arm64-v8a -t armeabi-v7a -t x86_64 \
  --platform 26 \
  -o apps/android/app/src/main/jniLibs \
  build -p rain-core --lib --profile release-mobile
