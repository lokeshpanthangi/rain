#!/bin/sh
# Runs the UI walk-through of the saneai.in build (saneai.rain.UiTour) on a running emulator three
# times: a 360dp phone in light, the same phone in dark with large text,
# and a wide screen. Screenshots and results land in ui-shots/.
set -u
APP=in.saneai.rain
APK=apps/android/app/build/outputs/apk/site/debug/app-site-debug.apk
TEST_APK=apps/android/app/build/outputs/apk/androidTest/site/debug/app-site-debug-androidTest.apk
OUT=ui-shots
mkdir -p "$OUT"
# A cold emulator's System UI often posts "isn't responding" while the
# first app starts; hide those dialogs so screenshots show only the app.
adb shell settings put global hide_error_dialogs 1
adb shell settings put global anr_show_background 0
sleep 20
adb install -r "$APK"
adb install -r "$TEST_APK"
status=0

# Book buttons that open a new window open it in the page; pop-ups don't.
echo "== Browser windows"
adb shell pm clear "$APP" >/dev/null
timeout 600 adb shell am instrument -w -e class saneai.rain.BrowserWindows \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/windows-instrument.txt"
grep -q "OK (1 test)" "$OUT/windows-instrument.txt" || status=1
adb logcat -d -s RAIN-WINDOWS:I | tee "$OUT/windows.txt"
adb shell am force-stop "$APP"

# The browser opens to watch: the page takes no touches until Take control.
echo "== Browser watch"
adb shell pm clear "$APP" >/dev/null
timeout 300 adb shell am instrument -w -e class saneai.rain.BrowserWatch \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/watch-instrument.txt"
grep -q "OK (1 test)" "$OUT/watch-instrument.txt" || status=1
adb logcat -d -s RAIN-WATCH:I | tee "$OUT/watch.txt"
adb shell am force-stop "$APP"

# A sign-in code typed in RAIN's own box goes into the page.
echo "== Browser code box"
adb shell pm clear "$APP" >/dev/null
timeout 300 adb shell am instrument -w -e class saneai.rain.BrowserSecret \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/secret-instrument.txt"
grep -q "OK (1 test)" "$OUT/secret-instrument.txt" || status=1
adb logcat -d -s RAIN-SECRET:I RAIN-BROWSER:W | tee "$OUT/secret.txt"
adb shell am force-stop "$APP"

# A reply or a song keeps RAIN running, with its live pill, and lets go after.
echo "== Live pill"
adb shell pm clear "$APP" >/dev/null
adb shell pm grant "$APP" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
adb logcat -c
timeout 300 adb shell am instrument -w -e class saneai.rain.WorkPill \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/pill-instrument.txt"
grep -q "OK (1 test)" "$OUT/pill-instrument.txt" || status=1
adb logcat -d -s RAIN-WORK:I | tee "$OUT/pill.txt"
adb shell am force-stop "$APP"

# A newer RAIN on the site shows "Update available" with Install.
echo "== Update offer"
adb shell pm clear "$APP" >/dev/null
adb logcat -c
timeout 300 adb shell am instrument -w -e class saneai.rain.UpdateOffer \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/update-instrument.txt"
grep -q "OK (1 test)" "$OUT/update-instrument.txt" || status=1
adb logcat -d -s RAIN-UPDATE:I | tee "$OUT/update.txt"
adb shell am force-stop "$APP"

# Scheduled tasks run out of sight: notify, agent, nothing to say, a yes,
# then the main chat still answers.
echo "== Scheduled tasks"
adb shell pm clear "$APP" >/dev/null
adb logcat -c
timeout 300 adb shell am instrument -w -e class saneai.rain.RoutineRuns \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/routines-instrument.txt"
grep -q "OK (1 test)" "$OUT/routines-instrument.txt" || status=1
adb logcat -d -s RAIN-ROUTINES:I RAIN-ROUTINES:E | tee "$OUT/routines.txt"
adb shell am force-stop "$APP"

# Mira writes first: an event heads-up, lunch, a quiet heartbeat and a
# reminder, each in her own words. The notes stay up for a picture.
echo "== Mira wakes"
adb shell pm clear "$APP" >/dev/null
adb logcat -c
timeout 300 adb shell am instrument -w -e class saneai.rain.MiraWakes \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/wakes-instrument.txt"
grep -q "OK (1 test)" "$OUT/wakes-instrument.txt" || status=1
adb logcat -d -s RAIN-WAKES:I RAIN-WAKES:E | tee "$OUT/wakes.txt"
adb shell input keyevent KEYCODE_HOME
sleep 2
adb shell cmd statusbar expand-notifications
sleep 3
adb exec-out screencap -p > "$OUT/wakes-notifications.png" || true
adb shell cmd statusbar collapse
adb shell am force-stop "$APP"

walk() {
  name=$1 density=$2 font=$3 night=$4
  echo "== Run $name: density $density, font $font, night $night"
  adb shell pm clear "$APP" >/dev/null
  adb shell wm density "$density"
  adb shell settings put system font_scale "$font"
  adb shell cmd uimode night "$night"
  adb shell am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS >/dev/null 2>&1 || true
  sleep 4
  adb logcat -G 16M >/dev/null 2>&1 || true
  adb logcat -c
  # A walk takes about a minute; one that hangs is stopped after eight.
  timeout 480 adb shell am instrument -w -e shots "$name" -e class saneai.rain.UiTour \
    "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/$name-instrument.txt"
  grep -q "OK (1 test)" "$OUT/$name-instrument.txt" || status=1
  adb exec-out run-as "$APP" tar cf - files/shots | tar xf - -C "$OUT" || status=1
  adb logcat -d > "$OUT/$name-logcat.txt"
  grep "UiTour" "$OUT/$name-logcat.txt" | grep -E "START|PASS|FAIL|DID|Error|Exception|at saneai|TREE" | grep -v "at saneai.rain.UiTour\$\|r8\$lambda\|ExternalSynthetic" | tail -700
  adb shell am force-stop "$APP"
}

walk a 480 1.0 no
walk b 480 1.3 yes
walk c 280 1.0 no
adb shell wm density reset

# Browser timings on real pages. Measures only; never fails the run.
echo "== Browser speed"
adb shell pm clear "$APP" >/dev/null
adb logcat -c
timeout 300 adb shell am instrument -w -e class saneai.rain.BrowserSpeed \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/speed-instrument.txt"
adb logcat -d | grep "RAIN-SPEED" | tee "$OUT/speed.txt"
adb shell am force-stop "$APP"
# The browser acting like a person: a test page, then redBus. Reports only; never fails the run.
echo "== Browser acts"
adb shell pm clear "$APP" >/dev/null
adb logcat -c
adb logcat -G 16M || true
# Keep the lines as they come, so a slow page can't push them out of the log buffer.
adb logcat -v brief -s RAIN-ACTS:I > "$OUT/acts.txt" &
ACTS_LOG=$!
timeout 600 adb shell am instrument -w -e class saneai.rain.BrowserActs \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/acts-instrument.txt"
sleep 2
kill "$ACTS_LOG" 2>/dev/null || true
grep -E "PASS|FAIL|KEYS|DONE|STEP|REDBUS [a-z]+ (open|From|To|typed|picked)" "$OUT/acts.txt" | cut -c1-300
adb exec-out run-as "$APP" tar cf - files/shots/acts | tar xf - -C "$OUT" || true
adb shell am force-stop "$APP"
# The assistant role, on the build that reads texts: a real text arrives,
# RAIN gets the role and reads it, then loses the role and stops.
echo "== Assistant role"
FULL_APK=apps/android/app/build/outputs/apk/full/debug/app-full-debug.apk
FULL_TEST=apps/android/app/build/outputs/apk/androidTest/full/debug/app-full-debug-androidTest.apk
adb install -r "$FULL_APK" && adb install -r "$FULL_TEST"
adb shell pm clear "$APP" >/dev/null
adb shell pm grant "$APP" android.permission.READ_SMS
adb emu sms send 5550100 "Airtel: your bill of Rs 649 is due on 20 Dec." || true
# Wait until the text is in the phone's inbox; the emulator can be slow to file it.
for i in $(seq 1 30); do
  adb shell content query --uri content://sms/inbox --projection body 2>/dev/null | grep -q Airtel && break
  [ "$i" = 15 ] && { adb emu sms send 5550100 "Airtel: your bill of Rs 649 is due on 20 Dec." || true; }
  sleep 2
done
adb shell cmd role add-role-holder android.app.role.ASSISTANT "$APP" 2>&1
adb logcat -c
timeout 180 adb shell am instrument -w -e class saneai.rain.AssistantRole#holds \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/role-holds.txt"
grep -q "OK (1 test)" "$OUT/role-holds.txt" || status=1
adb shell cmd role remove-role-holder android.app.role.ASSISTANT "$APP" 2>&1
timeout 180 adb shell am instrument -w -e class saneai.rain.AssistantRole#lost \
  "$APP.test/androidx.test.runner.AndroidJUnitRunner" | tee "$OUT/role-lost.txt"
grep -q "OK (1 test)" "$OUT/role-lost.txt" || status=1
adb logcat -d -s RAIN-ROLE:I | tee "$OUT/role.txt"
ls -R "$OUT" | head -100
exit $status
