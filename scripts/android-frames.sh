#!/usr/bin/env bash
# Measure Android frame timings for scripted bench scenarios (`FramesBench.tsx`) via `dumpsys gfxinfo ... framestats`.
#
#   scripts/android-frames.sh <adb serial> [--scenario <name|all>] [--apk <file> | --no-build] [--save-apk <file>] [--duration <s>]
#
# Scenarios: conic-fan, wallet-textures, mask-anim, drop-shadow-static, drop-shadow-dynamic (default: all).
# Builds a Release APK (R8, arm64-v8a) of `bench/` unless `--apk` or `--no-build` is passed.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
APP="$ROOT/bench"
PKG=com.sakhnyuk.nucss.bench

DEVICE="${1:?an adb serial (see adb devices)}"
shift
scenario="all"
apk=""
save_apk=""
build=1
duration=6

while [[ $# -gt 0 ]]; do
  case "$1" in
    --scenario) scenario="$2"; shift 2 ;;
    --apk) apk="$2"; build=0; shift 2 ;;
    --save-apk) save_apk="$2"; shift 2 ;;
    --no-build) build=0; shift ;;
    --duration) duration="$2"; shift 2 ;;
    *) echo "android-frames: unknown option $1" >&2; exit 2 ;;
  esac
done

ALL_SCENARIOS=(conic-fan wallet-textures mask-anim drop-shadow-static drop-shadow-dynamic)
if [[ "$scenario" == "all" ]]; then
  scenarios=("${ALL_SCENARIOS[@]}")
else
  scenarios=("$scenario")
fi

source scripts/android-env.sh
[[ -d .tools/venv/bin ]] && export PATH="$ROOT/.tools/venv/bin:$PATH"
a() { adb -s "$DEVICE" "$@"; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
trap 'exit 130' INT TERM

built_apk="$APP/android/app/build/outputs/apk/release/app-release.apk"
if [[ $build == 1 ]]; then
  (cd "$APP" && bun node_modules/nitro-ui-cli/src/bin.js android --build-only --release --abi arm64-v8a) >"$tmp/build.log" 2>&1 \
    || { tail -40 "$tmp/build.log"; exit 1; }
  apk="$built_apk"
  if [[ -n "$save_apk" ]]; then
    mkdir -p "$(dirname "$save_apk")"
    cp "$apk" "$save_apk"
  fi
fi

if [[ -n "$apk" ]]; then
  a install -r "$apk" >/dev/null
fi

activity="$(a shell cmd package resolve-activity --brief "$PKG" | tail -1 | tr -d '\r')"
wakefulness() { a shell dumpsys power | grep -m1 mWakefulness= | sed 's/.*mWakefulness=//' | tr -d '\r '; }
prop() { a shell getprop "$1" | tr -d '\r'; }

a shell input keyevent KEYCODE_WAKEUP
sleep 1
if [[ "$(wakefulness)" != Awake ]]; then
  echo "android-frames: device $DEVICE is $(wakefulness), not Awake; refusing to measure" >&2
  exit 1
fi

model="$(prop ro.product.manufacturer) $(prop ro.product.model)"
android_ver="$(prop ro.build.version.release)"
sdk_ver="$(prop ro.build.version.sdk)"
sha="$(git rev-parse --short HEAD)"
nitro_pin="$(grep -v '^#' scripts/nitro-pin | head -n1 | tr -d '[:space:]')"
thermal="$(a shell dumpsys thermalservice 2>/dev/null | grep -m1 'Thermal Status' | tr -d '\r' || echo 'unknown')"

echo "# android-frames: $model (Android $android_ver, API $sdk_ver), serial=$DEVICE, nucss=$sha, nitro=$nitro_pin, duration=${duration}s"
echo "# thermal: $thermal"
printf "%-22s %7s %7s %10s %10s %10s %10s %8s %8s\n" "scenario" "frames" "fps" "frame_p50" "frame_p90" "cmd_p50" "cmd_p90" "janky%" ">16.7ms"

for sc in "${scenarios[@]}"; do
  a shell am force-stop "$PKG"
  a shell am start -n "$activity" --es NucFrames "$sc" >/dev/null
  sleep 1.5
  a shell dumpsys gfxinfo "$PKG" reset >/dev/null
  sleep "$duration"
  a shell dumpsys gfxinfo "$PKG" framestats >"$tmp/${sc}.txt"
  awake_after="$(wakefulness)"
  a shell am force-stop "$PKG"
  if [[ "$awake_after" != Awake ]]; then
    echo "android-frames: device $DEVICE became $awake_after during $sc; aborting" >&2
    exit 1
  fi
  python3 - "$sc" "$duration" "$tmp/${sc}.txt" <<'PY'
import re, sys

scenario, duration, path = sys.argv[1], float(sys.argv[2]), sys.argv[3]
text = open(path, encoding="utf-8", errors="replace").read()

total = 0
janky_pct = 0.0
m = re.search(r"Total frames rendered:\s*(\d+)", text)
if m:
    total = int(m.group(1))
m = re.search(r"Janky frames:\s*\d+\s*\(([\d.]+)%\)", text)
if m:
    janky_pct = float(m.group(1))

def pct(vals, p):
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = (len(s) - 1) * p
    lo = int(idx)
    hi = min(lo + 1, len(s) - 1)
    return s[lo] + (s[hi] - s[lo]) * (idx - lo)

frame_ms = []
cmd_ms = []
in_data = False
cols = {}
for line in text.splitlines():
    s = line.strip()
    if s == "---PROFILEDATA---":
        in_data = not in_data
        continue
    if not in_data or not s:
        continue
    parts = [p for p in s.split(",") if p != ""]
    if parts and parts[0] == "Flags":
        cols = {name: i for i, name in enumerate(parts)}
        continue
    if not cols:
        continue
    try:
        flags = int(parts[cols["Flags"]])
        if flags & 1:
            continue
        iv = int(parts[cols["IntendedVsync"]])
        fc = int(parts[cols["FrameCompleted"]])
        if iv > 0 and fc >= iv:
            frame_ms.append((fc - iv) / 1e6)
        if "IssueDrawCommandsStart" in cols and "SwapBuffers" in cols:
            idc = int(parts[cols["IssueDrawCommandsStart"]])
            sb = int(parts[cols["SwapBuffers"]])
            if idc > 0 and sb >= idc:
                cmd_ms.append((sb - idc) / 1e6)
    except (ValueError, IndexError, KeyError):
        continue

fps = total / duration if duration > 0 else 0.0
over16 = (sum(1 for x in frame_ms if x > 16.67) * 100.0 / len(frame_ms)) if frame_ms else 0.0
print(
    f"{scenario:<22s} {total:7d} {fps:7.1f} "
    f"{pct(frame_ms, 0.5):8.2f}ms {pct(frame_ms, 0.9):8.2f}ms "
    f"{pct(cmd_ms, 0.5):8.2f}ms {pct(cmd_ms, 0.9):8.2f}ms {janky_pct:7.2f}% {over16:7.1f}%"
)
PY
done
