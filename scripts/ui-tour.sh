#!/bin/sh
# Probe only: which way of building the map view shows streets.
set -u
APP=in.saneai.rain
APK=apps/android/app/build/outputs/apk/site/debug/app-site-debug.apk
TEST_APK=apps/android/app/build/outputs/apk/androidTest/site/debug/app-site-debug-androidTest.apk
OUT=ui-shots
mkdir -p "$OUT"
adb shell settings put global hide_error_dialogs 1
sleep 20
adb install -r "$APK"
adb install -r "$TEST_APK"
for night in no yes; do
  adb shell pm clear "$APP" >/dev/null
  adb shell cmd uimode night "$night"
  sleep 3
  adb logcat -G 16M >/dev/null 2>&1 || true
  adb logcat -c
  timeout 600 adb shell am instrument -w -e class saneai.rain.MapProbe \
    "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/probe-$night-instrument.txt"
  adb exec-out run-as "$APP" tar cf - files/shots | tar xf - -C "$OUT" || true
  for f in "$OUT"/files/shots/probe-*.png; do [ -f "$f" ] && mv "$f" "$OUT/$night-$(basename "$f")"; done
  adb logcat -d > "$OUT/probe-$night-logcat.txt"
  grep -E "RAIN-PROBE|RAIN-MAP|chromium" "$OUT/probe-$night-logcat.txt" | tail -120
  adb shell am force-stop "$APP"
done
exit 0
