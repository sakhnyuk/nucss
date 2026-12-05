#!/usr/bin/env bash
# Screenshots of every page of the showcase app (showcase/, showcase/README.md), light and dark, on a simulator or an
# emulator driven by an agent-device command. Each page is opened by itself with the app's launch
# arguments (`ShowcaseRoute <tab>/<page>`, `ShowcaseScheme light|dark`; intent extras on Android), so the device's
# own settings are never changed. A page longer than the screen is taken in several shots, scrolling down.
#
#   scripts/capture-showcase.sh <ios|android> <agent-device command> <output directory> [dev server URL] [filter]
#
# The Debug app loads its JavaScript from the dev server (`bun run start` in showcase/, with NITRO_DEV_SERVER_URL for
# another port). filter: only routes whose `tab/page` contains it. On a shared machine set NUC_BENCH_LOCK=<lock file>:
# the script waits while it exists before each page.
set -euo pipefail
cd "$(dirname "$0")/.."
PLATFORM="$1"
AD="$2"
OUT="$3"
SERVER="${4:-http://localhost:8081}"
FILTER="${5:-}"
APP_IOS=com.sakhnyuk.nucss.showcase
APP_ANDROID=com.sakhnyuk.nucss.showcase
SHOTS_PER_PAGE=6
mkdir -p "$OUT"

routes=()
for tab in docs components blocks; do
  index="showcase/src/$tab/index.ts"
  [[ -f "$index" ]] || continue
  for name in $(grep -o "name: '[a-z0-9-]*'" "$index" | sed "s/name: '\(.*\)'/\1/"); do routes+=("$tab/$name"); done
done
routes+=("theme/")

open_page() { # route scheme
  if [[ "$PLATFORM" == ios ]]; then
    "$AD" open "$APP_IOS" --relaunch --launch-args -NitroUIDevServerURL --launch-args "$SERVER" \
      --launch-args -ShowcaseRoute --launch-args "$1" --launch-args -ShowcaseScheme --launch-args "$2" >/dev/null
  else
    "$AD" open "$APP_ANDROID" --relaunch --launch-args --es --launch-args ShowcaseRoute --launch-args "$1" \
      --launch-args --es --launch-args ShowcaseScheme --launch-args "$2" >/dev/null
  fi
}

for route in "${routes[@]}"; do
  [[ -z "$FILTER" || "$route" == *"$FILTER"* ]] || continue
  for scheme in light dark; do
    if [[ -n "${NUC_BENCH_LOCK:-}" ]]; then while [[ -f "$NUC_BENCH_LOCK" ]]; do sleep 10; done; fi
    slug="${route//\//-}"
    slug="${slug%-}-$scheme"
    # Resumes an interrupted run: a page already taken is kept.
    [[ -f "$OUT/$slug-1.png" ]] && continue
    open_page "$route" "$scheme"
    sleep 3
    for i in $(seq 1 "$SHOTS_PER_PAGE"); do
      "$AD" screenshot "$OUT/$slug-$i.png" >/dev/null
      moved=$("$AD" scroll down 0.7 2>&1 || true)
      # agent-device reports `at-edge` / `unchanged` when the page didn't move: the page is done.
      if grep -q "at-edge\|unchanged\|scroll_no_progress" <<<"$moved"; then break; fi
      sleep 0.6
    done
    echo "$slug: $(ls "$OUT"/"$slug"-*.png | wc -l | tr -d ' ') shots"
  done
done
