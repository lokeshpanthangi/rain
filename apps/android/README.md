# apps/android

RAIN for Android: Jetpack Compose over the shared Rust core
(`crates/rain-core`, through UniFFI and JNA). Everything runs on the phone.

- **Chats, memory, routines, settings**: `app/src/main/java/saneai/rain/ui/`.
- **Keys**: sealed with an AES key from the Android Keystore
  (`KeyStore.kt`), never in the database and left out of backups.
- **On-device model**: Gemini Nano through ML Kit's GenAI Prompt API
  (`OnDeviceModel.kt`), on phones that have it.
- **Routines**: WorkManager checks every 15 minutes and posts a
  notification when a reply is ready (`RoutineWorker.kt`).

## Build

The Phone apps workflow on GitHub builds `rain-android.apk` on every push
to `on-device-app` and `main`. By hand:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
export ANDROID_NDK_HOME=/path/to/ndk
sh scripts/android-lib.sh          # rain-core into app/src/main/jniLibs
sh scripts/bindings.sh             # only after changing rain-core's API
cd apps/android && ./gradlew assembleRelease
```

Release signing reads `RAIN_KEYSTORE_PATH`, `RAIN_KEYSTORE_PASSWORD`,
`RAIN_KEY_ALIAS` and `RAIN_KEY_PASSWORD`. Without them the release build is
signed with the debug key, which installs fine but can't update an install
signed with a different key.
