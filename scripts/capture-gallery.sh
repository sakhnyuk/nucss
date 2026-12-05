#!/usr/bin/env bash
# Screenshots of every page of the nucss gallery (the bench app's Gallery tab, its first screen; Debug build).
#
# Usage: scripts/capture-gallery.sh <agent-device command> <output directory> [pixel density, default 1]
# The Debug app loads its JS from NITRO_DEV_SERVER_URL (default http://localhost:8081).
set -euo pipefail
AD="$1"
OUT="$2"
DENSITY="${3:-1}"
PAGES=("Overview" "Grid" "Flexbox" "Selectors" "Cascade" "Variables" "Units" "States" "Tailwind" "Paint" "Screen")
mkdir -p "$OUT"
"$AD" open com.sakhnyuk.nucss.bench --relaunch \
  --launch-args -NitroUIDevServerURL --launch-args "${NITRO_DEV_SERVER_URL:-http://localhost:8081}" >/dev/null
sleep 4
ref() { "$AD" snapshot -i | grep -m1 "\[text\] \"$1\"" | grep -o '@e[0-9]*'; }
for page in "${PAGES[@]}"; do
  "$AD" press "$(ref "$page")" --settle >/dev/null
  sleep 1.5
  slug=$(echo "$page" | tr '[:upper:]' '[:lower:]')
  "$AD" screenshot "$OUT/$slug.png" --pixel-density "$DENSITY" --normalize-status-bar >/dev/null
done
ls "$OUT"
