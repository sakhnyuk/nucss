#!/usr/bin/env bash
# Screenshots of every page of the nucss gallery on Android (the bench app's Gallery tab, debug build, JS from the
# dev server at NITRO_DEV_SERVER_PORT, default 8091, forwarded with `adb reverse`). The Android twin of
# scripts/capture-gallery.sh: same pages, same names, so the two sets compare file by file.
#
# Usage: scripts/capture-gallery-android.sh <agent-device command> <output directory> [width in px, default 440]
# The emulator's screenshots are taken at its pixels and scaled to the width given (440: the iOS shots' 1x points on
# the 440 dp AVD `nuc-android`); agent-device's --pixel-density is iOS-only.
set -euo pipefail
AD="$1"
OUT="$2"
WIDTH="${3:-440}"
PORT="${NITRO_DEV_SERVER_PORT:-8091}"
PAGES=("Overview" "Grid" "Flexbox" "Selectors" "Cascade" "Variables" "Units" "States" "Tailwind" "Paint" "Screen")
mkdir -p "$OUT"
# The shots compare with the reference ones only at the default font scale: rem and NitroUI's own sp text follow it.
# (agent-device's `settings text-size medium` is 0.94 on Android, not the default 1.0.)
SCALE=$(adb -s "${ANDROID_SERIAL:-emulator-5554}" shell settings get system font_scale | tr -d '\r')
if [ "$SCALE" != "1.0" ] && [ "${ALLOW_FONT_SCALE:-}" != 1 ]; then
  echo "The emulator's font scale is $SCALE, not 1.0: rem-sized text would differ from the reference shots." >&2
  echo "Set the default text size on the device (Settings > Display > Font size), or ALLOW_FONT_SCALE=1." >&2
  exit 1
fi
"$AD" open com.sakhnyuk.nucss.bench --relaunch \
  --launch-args --es --launch-args NitroUIDevServerURL --launch-args "http://localhost:$PORT" >/dev/null
sleep 4
# Android's snapshot names a pressable view `[group]` and a label `[text]`: the first element with that label.
ref() { "$AD" snapshot -i | grep -m1 -F "\"$1\"" | grep -o '@e[0-9]*' | head -1; }
for page in "${PAGES[@]}"; do
  "$AD" press "$(ref "$page")" --settle >/dev/null
  sleep 1.5
  slug=$(echo "$page" | tr '[:upper:]' '[:lower:]')
  "$AD" screenshot "$OUT/$slug.png" >/dev/null
  sips --resampleWidth "$WIDTH" "$OUT/$slug.png" >/dev/null
done
ls "$OUT"
