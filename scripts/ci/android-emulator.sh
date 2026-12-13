#!/usr/bin/env bash
# Manages a headless Android emulator for CI (Linux with /dev/kvm, x86_64) or local runs: ensures the AVD exists,
# boots with optional snapshot caching and a single visible retry (4 min cap per attempt), sets the screen density
# (default 420 dpi = 2.625x), runs a command with NUC_ANDROID_SERIAL exported, and shuts down cleanly in trap.
#
#   scripts/ci/android-emulator.sh run [--avd <name>] [--api <36>] [--abi <x86_64|arm64-v8a>] \
#     [--density <420>] [--save-snapshot] -- <command [args...]>
#
# Environment defaults:
#   NUC_AVD_NAME=nuc-ci-x86_64
#   NUC_AVD_API=36
#   NUC_AVD_ABI=x86_64 (on x86_64 host) / arm64-v8a (on arm64 host)
#   NUC_ANDROID_DENSITY=420
#   NUC_AVD_SAVE_SNAPSHOT=0
#   NUC_EMU_BOOT_TIMEOUT=240
source "$(dirname "$0")/common.sh"
android_env

ACTION="${1:-}"
[[ "$ACTION" == run ]] || { echo "usage: scripts/ci/android-emulator.sh run [options] -- <command...>" >&2; exit 2; }
shift

DEFAULT_ABI="x86_64"
[[ "$(uname -m)" == arm64 || "$(uname -m)" == aarch64 ]] && DEFAULT_ABI="arm64-v8a"

AVD_NAME="${NUC_AVD_NAME:-nuc-ci-${DEFAULT_ABI}}"
AVD_API="${NUC_AVD_API:-36}"
AVD_ABI="${NUC_AVD_ABI:-$DEFAULT_ABI}"
DENSITY="${NUC_ANDROID_DENSITY:-420}"
SAVE_SNAPSHOT="${NUC_AVD_SAVE_SNAPSHOT:-0}"
BOOT_TIMEOUT="${NUC_EMU_BOOT_TIMEOUT:-240}"
SNAPSHOT_NAME="ci-warm"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --avd) AVD_NAME="${2:?--avd requires a value}"; shift 2 ;;
    --api) AVD_API="${2:?--api requires a value}"; shift 2 ;;
    --abi) AVD_ABI="${2:?--abi requires a value}"; shift 2 ;;
    --density) DENSITY="${2:?--density requires a value}"; shift 2 ;;
    --save-snapshot) SAVE_SNAPSHOT=1; shift ;;
    --) shift; break ;;
    *) echo "android-emulator: unknown option $1" >&2; exit 2 ;;
  esac
done
[[ $# -gt 0 ]] || { echo "android-emulator: missing command after --" >&2; exit 2; }

if [[ "$(uname -s)" == Linux ]]; then
  [[ -r /dev/kvm && -w /dev/kvm ]] || {
    echo "android-emulator: /dev/kvm is not accessible; enable KVM access on this runner first" >&2
    exit 1
  }
  GPU_MODE="${NUC_EMU_GPU:-swiftshader_indirect}"
else
  GPU_MODE="${NUC_EMU_GPU:-host}"
fi

SYSIMG_PKG="system-images;android-${AVD_API};google_apis;${AVD_ABI}"
SYSIMG_DIR="$ANDROID_HOME/system-images/android-${AVD_API}/google_apis/${AVD_ABI}"
if [[ ! -d "$SYSIMG_DIR" ]]; then
  step "installing Android system image $SYSIMG_PKG"
  yes | sdkmanager --licenses >/dev/null 2>&1 || true
  sdkmanager --install "$SYSIMG_PKG"
fi

# Pin ANDROID_AVD_HOME explicitly: newer cmdline-tools default to XDG ($HOME/.config/.android/avd) on Linux while
# `emulator` and Actions cache read $ANDROID_AVD_HOME / $HOME/.android/avd.
export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$HOME/.android/avd}"
mkdir -p "$ANDROID_AVD_HOME"

AVD_DIR="$ANDROID_AVD_HOME/${AVD_NAME}.avd"
if [[ ! -f "$ANDROID_AVD_HOME/${AVD_NAME}.ini" ]] || ! avdmanager list avd -c 2>/dev/null | grep -qx "$AVD_NAME"; then
  step "creating AVD $AVD_NAME ($SYSIMG_PKG)"
  echo no | avdmanager create avd -n "$AVD_NAME" -k "$SYSIMG_PKG" -d pixel_6 --force
  [[ -f "$ANDROID_AVD_HOME/${AVD_NAME}.ini" ]] || {
    echo "android-emulator: expected $ANDROID_AVD_HOME/${AVD_NAME}.ini after avdmanager create avd" >&2
    exit 1
  }
  config="$AVD_DIR/config.ini"
  if [[ -f "$config" ]]; then
    tmp_cfg="$(mktemp)"
    grep -vE '^(hw\.lcd\.(width|height|density)|skin\.(name|path)|hw\.keyboard|hw\.gpu\.(enabled|mode))=' "$config" > "$tmp_cfg" || true
    mv "$tmp_cfg" "$config"
    cat >> "$config" <<EOF
hw.lcd.width=1080
hw.lcd.height=2400
hw.lcd.density=$DENSITY
skin.name=1080x2400
skin.path=_no_skin
hw.keyboard=yes
hw.gpu.enabled=yes
hw.gpu.mode=$GPU_MODE
EOF
  fi
fi

# Pick a free even emulator console port in 5554..5584.
PORT=""
running_devices="$(adb devices 2>/dev/null || true)"
for candidate in 5554 5556 5558 5560 5562 5564 5566 5568 5570 5572 5574 5576 5578 5580 5582 5584; do
  if ! grep -q "emulator-$candidate" <<<"$running_devices"; then
    PORT="$candidate"
    break
  fi
done
[[ -n "$PORT" ]] || { echo "android-emulator: no free emulator port in 5554..5584" >&2; exit 1; }
SERIAL="emulator-$PORT"
EMU_PID=""
EMU_LOG="$ROOT/target/ci-android-emulator.log"
DENSITY_APPLIED=0
PREV_OVERRIDE_DENSITY=""
mkdir -p "$ROOT/target"

stop_emulator() {
  if [[ -n "$EMU_PID" ]]; then
    if [[ "$DENSITY_APPLIED" == 1 && "$SAVE_SNAPSHOT" != 1 ]]; then
      if [[ -n "$PREV_OVERRIDE_DENSITY" ]]; then
        adb -s "$SERIAL" shell wm density "$PREV_OVERRIDE_DENSITY" >/dev/null 2>&1 || true
      else
        adb -s "$SERIAL" shell wm density reset >/dev/null 2>&1 || true
      fi
      DENSITY_APPLIED=0
    fi
    adb -s "$SERIAL" emu kill >/dev/null 2>&1 || true
    local waited=0
    while kill -0 "$EMU_PID" 2>/dev/null && [[ "$waited" -lt 20 ]]; do
      sleep 1
      waited=$((waited + 1))
    done
    if kill -0 "$EMU_PID" 2>/dev/null; then
      kill "$EMU_PID" 2>/dev/null || true
      sleep 2
      kill -9 "$EMU_PID" 2>/dev/null || true
    fi
    wait "$EMU_PID" 2>/dev/null || true
    EMU_PID=""
  fi
}

cleanup() {
  local rc=$?
  stop_emulator
  exit "$rc"
}
trap cleanup EXIT
trap 'stop_emulator; exit 130' INT
trap 'stop_emulator; exit 143' TERM

wait_for_boot() {
  local deadline=$((SECONDS + BOOT_TIMEOUT))
  while [[ "$SECONDS" -lt "$deadline" ]]; do
    if ! kill -0 "$EMU_PID" 2>/dev/null; then
      echo "android-emulator: emulator process exited before boot completed" >&2
      return 1
    fi
    if [[ "$(adb -s "$SERIAL" get-state 2>/dev/null | tr -d '\r\n')" == device ]]; then
      local completed
      completed="$(adb -s "$SERIAL" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r\n')"
      if [[ "$completed" == 1 ]] \
        && adb -s "$SERIAL" shell pm path android >/dev/null 2>&1 \
        && adb -s "$SERIAL" shell ls /sdcard/Android/data >/dev/null 2>&1; then
        return 0
      fi
    fi
    sleep 2
  done
  echo "android-emulator: timed out waiting for $SERIAL after ${BOOT_TIMEOUT}s" >&2
  return 1
}

boot_emulator() {
  local mode="$1" # warm | cold
  local cores=2
  if [[ "$(uname -s)" == Linux ]]; then
    local host_cpus
    host_cpus="$(nproc 2>/dev/null || echo 2)"
    cores=$(( host_cpus > 4 ? 4 : host_cpus ))
  fi
  local args=(
    -avd "$AVD_NAME"
    -port "$PORT"
    -no-window
    -no-audio
    -no-boot-anim
    -gpu "$GPU_MODE"
    -memory 4096
    -cores "$cores"
    -no-metrics
  )
  # Android HWUI uses skiagl under swiftshader_indirect; SwiftShader Vulkan in gfxstream segfaults on Linux CI.
  if [[ "$(uname -s)" == Linux && "$GPU_MODE" == swiftshader_indirect ]]; then
    args+=(-feature -Vulkan)
  fi
  if [[ "$mode" == warm ]]; then
    args+=(-snapshot "$SNAPSHOT_NAME" -no-snapshot-save)
  else
    args+=(-no-snapshot-load -no-snapshot-save)
  fi
  step "starting Android emulator $AVD_NAME ($mode boot, $SERIAL, gpu=$GPU_MODE)"
  emulator "${args[@]}" >"$EMU_LOG" 2>&1 &
  EMU_PID=$!
  wait_for_boot
}

BOOT_MODE="cold"
if [[ -d "$AVD_DIR/snapshots/$SNAPSHOT_NAME" ]]; then
  BOOT_MODE="warm"
fi

if ! boot_emulator "$BOOT_MODE"; then
  stop_emulator
  [[ -f "$EMU_LOG" ]] && cp "$EMU_LOG" "${EMU_LOG%.log}.attempt1.log"
  echo "retry: emulator boot"
  BOOT_MODE="cold"
  if ! boot_emulator cold; then
    echo "android-emulator: boot failed after retry; tail of $EMU_LOG:" >&2
    tail -n 60 "$EMU_LOG" >&2 || true
    exit 1
  fi
fi

# Dismiss lock screen if present and apply target density (leave animator_duration_scale untouched for CSS animations).
adb -s "$SERIAL" shell input keyevent 82 >/dev/null 2>&1 || true
PREV_OVERRIDE_DENSITY="$(adb -s "$SERIAL" shell wm density 2>/dev/null | sed -n 's/^Override density:[[:space:]]*//p' | tr -d '\r\n' || true)"
adb -s "$SERIAL" shell wm density "$DENSITY"
DENSITY_APPLIED=1
echo "android-emulator: $SERIAL ready ($(adb -s "$SERIAL" shell wm density | tr -d '\r' | tr '\n' ' '))"

if [[ "$BOOT_MODE" == cold && "$SAVE_SNAPSHOT" == 1 ]]; then
  step "saving warm snapshot $SNAPSHOT_NAME"
  adb -s "$SERIAL" emu avd snapshot save "$SNAPSHOT_NAME" || echo "android-emulator: warning: snapshot save failed" >&2
fi

export NUC_ANDROID_SERIAL="$SERIAL"
"$@"
