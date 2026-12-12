#!/usr/bin/env bash
# Builds and runs the Release 1000-card React Native Fabric benchmark across up to three
# isolated binaries: @nucss/rn (full), @nucss/rn-lite (lite), and stock StyleSheet (stock).
#
# Usage:
#   scripts/rn-bench-1000.sh android <adb serial> [options]
#   scripts/rn-bench-1000.sh ios <device id> [--simulator] [options]
#
# Options:
#   --targets <csv>       Comma-separated subset of full,lite,stock (default: full,lite,stock)
#   --runs <n>            Iterations per card size per round (default: 7)
#   --sizes <csv>         Comma-separated card counts (default: 200,1000)
#   --mode <m>            Layout mode for @nucss/rn: flex, grid, or both (default: flex)
#   --only <filter>       Optional case substring filter (e.g. rn-full-flex/1000)
#   --delay <ms>          Startup delay before the first step (default: 0)
#   --rounds <n>          Interleaved rounds across targets with per-round order rotation (default: 1)
#   --cooldown <s>        Seconds between interleaved rounds (default: 35)
#   --target-pause <s>    Seconds between targets within a round (default: 10 when rounds>1, else 0)
#   --no-build            Skip native builds
#   --build-only          Build Release artifacts only (do not install or launch)
#   --no-install          Skip app installation (implies --no-build)
#   --save-dir <dir>      Copy built Release APKs (Android) into <dir> with .sha metadata
#   --apk-dir <dir>       Install pre-saved APKs from <dir>/rn-<target>.apk (implies --no-build)
#   --out <dir>           Output directory for run JSONs, gfxinfo dumps, summary.md, summary.json
#   --nitro-ref <file>    Optional NitroUI bench JSON (nuc-bench-app.json or app-run.ts output)
#   --derived-data <dir>  Xcode DerivedData path (default: /tmp/nucss-rn-bench1000-dd; only the
#                         default /tmp/nucss-rn-bench1000-dd* path is auto-deleted between targets;
#                         custom --derived-data paths are left intact)
#
# For physical iOS devices set TEAM=<Apple team ID> and BUNDLE_PREFIX=<reverse-DNS prefix>.
# On shared machines set NUC_BENCH_LOCK=<lock file> to wait before builds and measurements.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"

usage() {
  sed -n '2,31p' "$0" | sed 's/^# \{0,1\}//'
  exit "${1:-0}"
}

if [[ $# -eq 0 || "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage 0
fi

PLATFORM="${1:?android or ios}"
DEVICE="${2:?adb serial or iOS device/simulator UDID}"
shift 2

SIM=0
TARGETS_CSV="full,lite,stock"
RUNS=7
SIZES_CSV="200,1000"
MODE="flex"
ONLY=""
DELAY_MS=0
ROUNDS=1
COOLDOWN=35
TARGET_PAUSE=""
BUILD=1
BUILD_ONLY=0
INSTALL=1
SAVE_DIR=""
APK_DIR=""
OUT_DIR=""
NITRO_REFS=()
DEFAULT_DERIVED_DATA="/tmp/nucss-rn-bench1000-dd"
DERIVED_DATA="${NUC_RN_BENCH_DD:-$DEFAULT_DERIVED_DATA}"
DERIVED_DATA_MANAGED=0
CONSOLE_PID=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --simulator) SIM=1; shift ;;
    --targets) TARGETS_CSV="$2"; shift 2 ;;
    --runs) RUNS="$2"; shift 2 ;;
    --sizes) SIZES_CSV="$2"; shift 2 ;;
    --mode) MODE="$2"; shift 2 ;;
    --only) ONLY="$2"; shift 2 ;;
    --delay) DELAY_MS="$2"; shift 2 ;;
    --rounds) ROUNDS="$2"; shift 2 ;;
    --cooldown) COOLDOWN="$2"; shift 2 ;;
    --target-pause) TARGET_PAUSE="$2"; shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --build-only) BUILD_ONLY=1; shift ;;
    --no-install) INSTALL=0; BUILD=0; shift ;;
    --save-dir) SAVE_DIR="$2"; shift 2 ;;
    --apk-dir) APK_DIR="$2"; BUILD=0; shift 2 ;;
    --out) OUT_DIR="$2"; shift 2 ;;
    --nitro-ref) NITRO_REFS+=("$2"); shift 2 ;;
    --derived-data) DERIVED_DATA="$2"; shift 2 ;;
    -h|--help) usage 0 ;;
    *) echo "rn-bench-1000: unknown option $1" >&2; exit 2 ;;
  esac
done

if [[ ! "$ROUNDS" =~ ^[1-9][0-9]*$ ]]; then
  echo "rn-bench-1000: --rounds must be a positive integer (>= 1), got '$ROUNDS'" >&2
  exit 2
fi

if [[ -z "$TARGET_PAUSE" ]]; then
  if [[ "$ROUNDS" -gt 1 ]]; then
    TARGET_PAUSE=10
  else
    TARGET_PAUSE=0
  fi
fi

if [[ ! "$TARGET_PAUSE" =~ ^(0|[1-9][0-9]*)$ ]]; then
  echo "rn-bench-1000: --target-pause must be a non-negative integer (seconds), got '$TARGET_PAUSE'" >&2
  exit 2
fi

if [[ "$DERIVED_DATA" == "$DEFAULT_DERIVED_DATA"* ]]; then
  DERIVED_DATA_MANAGED=1
fi

cleanup_derived_data() {
  local target_dd="${1:-$DERIVED_DATA}"
  if [[ $DERIVED_DATA_MANAGED == 1 && "$target_dd" == "$DEFAULT_DERIVED_DATA"* ]]; then
    rm -rf "$target_dd"
  fi
}

cleanup_on_exit() {
  if [[ -n "${CONSOLE_PID:-}" ]]; then
    kill "$CONSOLE_PID" 2>/dev/null || true
    wait "$CONSOLE_PID" 2>/dev/null || true
    CONSOLE_PID=""
  fi
  if [[ $BUILD_ONLY == 0 || -n "$SAVE_DIR" ]]; then
    cleanup_derived_data
  fi
}

trap cleanup_on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

wait_lock() {
  [[ -n "${NUC_BENCH_LOCK:-}" ]] || return 0
  while [[ -e "$NUC_BENCH_LOCK" ]]; do
    echo "rn-bench-1000: waiting for $NUC_BENCH_LOCK ($(head -1 "$NUC_BENCH_LOCK" 2>/dev/null || true))" >&2
    sleep 15
  done
}

verify_run_json_ok() {
  local json_path="$1" tid="$2"
  local err
  err="$(bun -e 'const d = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); if (d.error) console.log(d.error);' "$json_path")"
  if [[ -n "$err" ]]; then
    echo "rn-bench-1000: $tid reported benchmark error: $err" >&2
    exit 1
  fi
}

rotated_targets_for_round() {
  local round="$1"
  local count="${#TARGETS[@]}"
  local offset=$(( (round - 1) % count ))
  local i idx
  ROTATED_TARGETS=()
  for ((i = 0; i < count; i++)); do
    idx=$(( (offset + i) % count ))
    ROTATED_TARGETS+=("${TARGETS[$idx]}")
  done
}

app_dir_for() {
  case "$1" in
    full) echo "$ROOT/apps/rn-full-bench" ;;
    lite) echo "$ROOT/apps/rn-lite-bench" ;;
    stock) echo "$ROOT/apps/rn-stock-bench" ;;
    *) echo "rn-bench-1000: unknown target $1" >&2; exit 2 ;;
  esac
}

target_id_for() {
  case "$1" in
    full) echo "rn-full" ;;
    lite) echo "rn-lite" ;;
    stock) echo "rn-stock" ;;
    *) echo "rn-bench-1000: unknown target $1" >&2; exit 2 ;;
  esac
}

android_pkg_for() {
  case "$1" in
    full) echo "com.rnfullbench" ;;
    lite) echo "com.rnlitebench" ;;
    stock) echo "com.rnstockbench" ;;
    *) echo "rn-bench-1000: unknown target $1" >&2; exit 2 ;;
  esac
}

ios_scheme_for() {
  case "$1" in
    full) echo "RnFullBench" ;;
    lite) echo "RnLiteBench" ;;
    stock) echo "RnStockBench" ;;
    *) echo "rn-bench-1000: unknown target $1" >&2; exit 2 ;;
  esac
}

ios_bundle_for() {
  local prefix="$1" t="$2"
  case "$t" in
    full) echo "$prefix.rnfullbench" ;;
    lite) echo "$prefix.rnlitebench" ;;
    stock) echo "$prefix.rnstockbench" ;;
    *) echo "rn-bench-1000: unknown target $t" >&2; exit 2 ;;
  esac
}

if [[ -z "$TARGETS_CSV" ]]; then
  echo "rn-bench-1000: --targets must not be empty" >&2
  exit 2
fi
IFS=',' read -r -a TARGETS <<<"$TARGETS_CSV"
if [[ ${#TARGETS[@]} -eq 0 ]]; then
  echo "rn-bench-1000: --targets must name at least one target" >&2
  exit 2
fi
if [[ -z "$OUT_DIR" ]]; then
  OUT_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rn-bench-1000.XXXXXX")"
else
  mkdir -p "$OUT_DIR"
fi
echo "rn-bench-1000: output directory $OUT_DIR"

SHA="$(git rev-parse --short HEAD 2>/dev/null || echo unknown)"
NITRO_PIN="$(grep -v '^#' "$ROOT/scripts/nitro-pin" 2>/dev/null | head -n1 | tr -d '[:space:]' || true)"
NITRO_PIN="${NITRO_PIN:-unknown}"
RUN_JSONS=()
GFX_ARGS=()
META_ARGS=(
  "--meta" "commit=$SHA"
  "--meta" "nitroPin=$NITRO_PIN"
  "--meta" "platform=$PLATFORM"
  "--meta" "runs=$RUNS"
  "--meta" "rounds=$ROUNDS"
  "--meta" "sizes=$SIZES_CSV"
)

if [[ "$PLATFORM" == android ]]; then
  source "$ROOT/scripts/android-env.sh" >/dev/null
  a() { adb -s "$DEVICE" "$@"; }

  build_android_target() {
    local t="$1"
    local app_dir apk
    app_dir="$(app_dir_for "$t")"
    wait_lock
    echo "rn-bench-1000: building Android Release APK for $t..."
    (cd "$app_dir/android" && ./gradlew assembleRelease --no-daemon -PreactNativeArchitectures=arm64-v8a) \
      >"$OUT_DIR/build-android-$t.log" 2>&1 \
      || { tail -40 "$OUT_DIR/build-android-$t.log" >&2; exit 1; }
    apk="$app_dir/android/app/build/outputs/apk/release/app-release.apk"
    [[ -f "$apk" ]] || { echo "rn-bench-1000: missing APK $apk" >&2; exit 1; }
    if [[ -n "$SAVE_DIR" ]]; then
      mkdir -p "$SAVE_DIR"
      cp "$apk" "$SAVE_DIR/rn-$t.apk"
      echo "$SHA" >"$SAVE_DIR/rn-$t.apk.sha"
    fi
  }

  apk_path_for() {
    local t="$1"
    if [[ -n "$APK_DIR" ]]; then
      echo "$APK_DIR/rn-$t.apk"
    else
      echo "$(app_dir_for "$t")/android/app/build/outputs/apk/release/app-release.apk"
    fi
  }

  if [[ $BUILD == 1 ]]; then
    for t in "${TARGETS[@]}"; do
      build_android_target "$t"
    done
  fi
  if [[ $BUILD_ONLY == 1 ]]; then
    echo "rn-bench-1000: Android build-only complete."
    exit 0
  fi

  if [[ $INSTALL == 1 ]]; then
    for t in "${TARGETS[@]}"; do
      apk="$(apk_path_for "$t")"
      pkg="$(android_pkg_for "$t")"
      [[ -f "$apk" ]] || { echo "rn-bench-1000: APK not found: $apk" >&2; exit 1; }
      echo "rn-bench-1000: installing $t ($apk)..."
      a install -r "$apk" >/dev/null
      if ! a shell cmd package compile -m speed -f "$pkg" >/dev/null 2>&1; then
        echo "rn-bench-1000: dexopt speed compile skipped/unsupported for $pkg" >&2
      fi
    done
  fi

  wakefulness() { a shell dumpsys power | grep -m1 mWakefulness= | sed 's/.*mWakefulness=//' | tr -d '\r '; }
  prop() { a shell getprop "$1" | tr -d '\r'; }

  DEVICE_MODEL="$(prop ro.product.manufacturer) $(prop ro.product.model) (Android $(prop ro.build.version.release), API $(prop ro.build.version.sdk))"
  META_ARGS+=("--meta" "device=$DEVICE_MODEL")

  for round in $(seq 1 "$ROUNDS"); do
    if [[ $round -gt 1 && $COOLDOWN -gt 0 ]]; then
      echo "rn-bench-1000: cooling down ${COOLDOWN}s before round $round..."
      sleep "$COOLDOWN"
    fi
    rotated_targets_for_round "$round"
    echo "rn-bench-1000: [round $round/$ROUNDS] target order: ${ROTATED_TARGETS[*]}"
    t_idx=0
    for t in "${ROTATED_TARGETS[@]}"; do
      if [[ $t_idx -gt 0 && $TARGET_PAUSE -gt 0 ]]; then
        echo "rn-bench-1000: pausing ${TARGET_PAUSE}s before $t..."
        sleep "$TARGET_PAUSE"
      fi
      t_idx=$((t_idx + 1))
      wait_lock
      pkg="$(android_pkg_for "$t")"
      tid="$(target_id_for "$t")"
      files="/sdcard/Android/data/$pkg/files"
      activity="$(a shell cmd package resolve-activity --brief "$pkg" | tail -1 | tr -d '\r')"

      a shell input keyevent KEYCODE_WAKEUP
      sleep 1
      if [[ "$(wakefulness)" != Awake ]]; then
        echo "rn-bench-1000: device $DEVICE is $(wakefulness), not Awake; aborting" >&2
        exit 1
      fi

      a shell am force-stop "$pkg"
      a shell rm -f "$files/nuc-bench-1000.json" "$files/nuc-bench-1000.json.tmp"
      a shell dumpsys gfxinfo "$pkg" reset >/dev/null

      extra_args=(
        --es NucBench1000 1
        --es NucBenchRuns "$RUNS"
        --es NucBenchSizes "$SIZES_CSV"
        --es NucBenchMode "$MODE"
        --es NucBenchDelay "$DELAY_MS"
      )
      [[ -n "$ONLY" ]] && extra_args+=(--es NucBenchOnly "$ONLY")

      echo "rn-bench-1000: [round $round/$ROUNDS] running $tid on $DEVICE..."
      a shell am start -n "$activity" "${extra_args[@]}" >/dev/null

      # Poll infrequently (every 5s after an initial 5s grace window) to avoid adb shell noise
      # during active device measurements.
      sleep 5
      ready=0
      for _ in $(seq 1 180); do
        if [[ "$(a shell "test -f $files/nuc-bench-1000.json && echo yes" | tr -d '\r')" == yes ]]; then
          ready=1
          break
        fi
        sleep 5
      done

      gfx_out="$OUT_DIR/gfxinfo-${tid}-r${round}.txt"
      a shell dumpsys gfxinfo "$pkg" framestats >"$gfx_out" || true
      awake_after="$(wakefulness)"
      thermal="$(a shell dumpsys thermalservice 2>/dev/null | grep -m1 'Thermal Status' | tr -d '\r' || echo 'unknown')"
      dexopt="$(a shell dumpsys package dexopt 2>/dev/null | grep -A2 "\[$pkg\]" | grep -m1 -o 'status=[^]]*' | tr -d '\r' || echo 'unknown')"
      a shell am force-stop "$pkg"

      if [[ $ready != 1 ]]; then
        echo "rn-bench-1000: timed out waiting for $tid results on $DEVICE" >&2
        exit 1
      fi
      if [[ "$awake_after" != Awake ]]; then
        echo "rn-bench-1000: device became $awake_after during $tid; refusing result" >&2
        exit 1
      fi

      json_out="$OUT_DIR/run-${tid}-r${round}.json"
      a pull "$files/nuc-bench-1000.json" "$json_out" >/dev/null
      verify_run_json_ok "$json_out" "$tid"
      echo "rn-bench-1000: $tid round $round done ($dexopt; $thermal)"
      RUN_JSONS+=("$json_out")
      GFX_ARGS+=("--gfxinfo" "${tid}=${gfx_out}")
      if [[ $round == 1 ]]; then
        META_ARGS+=("--meta" "thermal_${tid}=$thermal" "--meta" "dexopt_${tid}=$dexopt")
      fi
    done
  done

elif [[ "$PLATFORM" == ios ]]; then
  if [[ $SIM == 1 ]]; then
    BUNDLE_PREFIX="${BUNDLE_PREFIX:-local.nucss}"
  else
    TEAM="${TEAM:?set TEAM to your Apple development team id for physical iOS device builds}"
    BUNDLE_PREFIX="${BUNDLE_PREFIX:?set BUNDLE_PREFIX, e.g. com.example.nucss}"
  fi

  build_ios_target() {
    local t="$1"
    local app_dir scheme bundle products sign_args=() dest
    app_dir="$(app_dir_for "$t")"
    scheme="$(ios_scheme_for "$t")"
    bundle="$(ios_bundle_for "$BUNDLE_PREFIX" "$t")"

    local target_dd="$DERIVED_DATA"
    if [[ $BUILD_ONLY == 1 && -z "$SAVE_DIR" && ${#TARGETS[@]} -gt 1 ]]; then
      target_dd="${DERIVED_DATA}-${t}"
    fi

    wait_lock
    cleanup_derived_data "$target_dd"
    if [[ $SIM == 1 ]]; then
      sign_args=(CODE_SIGNING_ALLOWED=NO)
      products="Release-iphonesimulator"
      dest="id=$DEVICE"
    else
      sign_args=(DEVELOPMENT_TEAM="$TEAM" CODE_SIGN_STYLE=Automatic -allowProvisioningUpdates)
      products="Release-iphoneos"
      dest="id=$DEVICE"
    fi

    echo "rn-bench-1000: building iOS Release ($scheme) -> $bundle..."
    (cd "$app_dir/ios" && xcodebuild -workspace "${scheme}.xcworkspace" -scheme "$scheme" \
      -configuration Release -destination "$dest" -derivedDataPath "$target_dd" \
      "${sign_args[@]}" ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
      PRODUCT_BUNDLE_IDENTIFIER="$bundle" build) \
      >"$OUT_DIR/build-ios-$t.log" 2>&1 \
      || { tail -40 "$OUT_DIR/build-ios-$t.log" >&2; cleanup_derived_data "$target_dd"; exit 1; }

    local app_path="$target_dd/Build/Products/$products/${scheme}.app"
    [[ -d "$app_path" ]] || { echo "rn-bench-1000: missing .app at $app_path" >&2; cleanup_derived_data "$target_dd"; exit 1; }

    if [[ -n "$SAVE_DIR" ]]; then
      mkdir -p "$SAVE_DIR"
      rm -rf "$SAVE_DIR/${scheme}.app"
      cp -R "$app_path" "$SAVE_DIR/${scheme}.app"
    fi

    if [[ $BUILD_ONLY == 0 && $INSTALL == 1 ]]; then
      echo "rn-bench-1000: installing $scheme ($bundle)..."
      if [[ $SIM == 1 ]]; then
        xcrun simctl install "$DEVICE" "$app_path"
      else
        xcrun devicectl device install app --device "$DEVICE" "$app_path" >/dev/null
      fi
    fi

    if [[ $BUILD_ONLY == 1 && -z "$SAVE_DIR" ]]; then
      echo "rn-bench-1000: keeping build-only product at $app_path (pass --save-dir to copy and clean DerivedData)"
    else
      cleanup_derived_data "$target_dd"
    fi
  }

  if [[ $BUILD == 1 ]]; then
    for t in "${TARGETS[@]}"; do
      build_ios_target "$t"
    done
  fi
  if [[ $BUILD_ONLY == 1 ]]; then
    echo "rn-bench-1000: iOS build-only complete."
    exit 0
  fi

  if [[ $SIM == 1 ]]; then
    SIM_NAME="$(xcrun simctl list devices | grep "$DEVICE" | sed 's/ (.*//; s/^ *//' | head -1)"
    META_ARGS+=("--meta" "device=iOS Simulator ${SIM_NAME:-$DEVICE} ($(sysctl -n hw.model))")
  else
    META_ARGS+=("--meta" "device=iOS physical device $DEVICE")
  fi

  for round in $(seq 1 "$ROUNDS"); do
    if [[ $round -gt 1 && $COOLDOWN -gt 0 ]]; then
      echo "rn-bench-1000: cooling down ${COOLDOWN}s before round $round..."
      sleep "$COOLDOWN"
    fi
    rotated_targets_for_round "$round"
    echo "rn-bench-1000: [round $round/$ROUNDS] target order: ${ROTATED_TARGETS[*]}"
    t_idx=0
    for t in "${ROTATED_TARGETS[@]}"; do
      if [[ $t_idx -gt 0 && $TARGET_PAUSE -gt 0 ]]; then
        echo "rn-bench-1000: pausing ${TARGET_PAUSE}s before $t..."
        sleep "$TARGET_PAUSE"
      fi
      t_idx=$((t_idx + 1))
      wait_lock
      tid="$(target_id_for "$t")"
      bundle="$(ios_bundle_for "$BUNDLE_PREFIX" "$t")"
      json_out="$OUT_DIR/run-${tid}-r${round}.json"
      result_file="nuc-bench-1000-${tid}-r${round}-$(date +%s).json"

      launch_args=(
        -NucBench1000 1
        -NucBenchRuns "$RUNS"
        -NucBenchSizes "$SIZES_CSV"
        -NucBenchMode "$MODE"
        -NucBenchDelay "$DELAY_MS"
        -NucBenchResultFile "$result_file"
      )
      [[ -n "$ONLY" ]] && launch_args+=(-NucBenchOnly "$ONLY")

      echo "rn-bench-1000: [round $round/$ROUNDS] running $tid ($bundle) on iOS $DEVICE..."
      if [[ $SIM == 1 ]]; then
        data_dir="$(xcrun simctl get_app_container "$DEVICE" "$bundle" data)"
        rm -f "$data_dir/Documents/$result_file"
        xcrun simctl terminate "$DEVICE" "$bundle" 2>/dev/null || true
        xcrun simctl launch "$DEVICE" "$bundle" "${launch_args[@]}" >/dev/null
        ready=0
        for _ in $(seq 1 600); do
          if [[ -f "$data_dir/Documents/$result_file" ]]; then
            ready=1
            break
          fi
          sleep 1
        done
        xcrun simctl terminate "$DEVICE" "$bundle" 2>/dev/null || true
        [[ $ready == 1 ]] || { echo "rn-bench-1000: timed out waiting for $tid on simulator $DEVICE" >&2; exit 1; }
        cp "$data_dir/Documents/$result_file" "$json_out"
      else
        console_log="$OUT_DIR/console-${tid}-r${round}.log"
        : >"$console_log"
        # Wait quietly for the completion marker on --console without polling devicectl copy
        # over USB during active benchmark measurements.
        xcrun devicectl device process launch --device "$DEVICE" --terminate-existing --console \
          "$bundle" -- "${launch_args[@]}" >"$console_log" 2>&1 &
        CONSOLE_PID=$!

        done_marker=0
        for _ in $(seq 1 600); do
          if grep -qE '\[NucBench1000\] (DONE|wrote )' "$console_log" 2>/dev/null; then
            done_marker=1
            break
          fi
          if ! kill -0 "$CONSOLE_PID" 2>/dev/null; then
            break
          fi
          sleep 1
        done

        if [[ -n "${CONSOLE_PID:-}" ]]; then
          kill "$CONSOLE_PID" 2>/dev/null || true
          wait "$CONSOLE_PID" 2>/dev/null || true
          CONSOLE_PID=""
        fi

        ready=0
        if [[ $done_marker == 1 ]]; then
          sleep 1
          if xcrun devicectl device copy from --device "$DEVICE" \
            --domain-type appDataContainer --domain-identifier "$bundle" \
            --source "Documents/$result_file" --destination "$json_out" >/dev/null 2>&1 && [[ -s "$json_out" ]]; then
            ready=1
          fi
        else
          # Fallback when --console did not stay attached: wait quietly, then check slowly.
          sleep 15
          for _ in $(seq 1 55); do
            if xcrun devicectl device copy from --device "$DEVICE" \
              --domain-type appDataContainer --domain-identifier "$bundle" \
              --source "Documents/$result_file" --destination "$json_out" >/dev/null 2>&1 && [[ -s "$json_out" ]]; then
              ready=1
              break
            fi
            sleep 10
          done
        fi
        [[ $ready == 1 ]] || { echo "rn-bench-1000: timed out waiting for $tid on iOS device $DEVICE" >&2; exit 1; }
      fi

      verify_run_json_ok "$json_out" "$tid"
      echo "rn-bench-1000: $tid round $round done -> $json_out"
      RUN_JSONS+=("$json_out")
    done
  done
else
  echo "rn-bench-1000: platform must be android or ios, got $PLATFORM" >&2
  exit 2
fi

REPORT_ARGS=("${RUN_JSONS[@]}" "${META_ARGS[@]}" --markdown "$OUT_DIR/summary.md" --json "$OUT_DIR/summary.json")
if [[ ${#GFX_ARGS[@]} -gt 0 ]]; then
  REPORT_ARGS+=("${GFX_ARGS[@]}")
fi
if [[ ${#NITRO_REFS[@]} -gt 0 ]]; then
  for ref in "${NITRO_REFS[@]}"; do
    REPORT_ARGS+=(--nitro-ref "$ref")
  done
fi

bun "$ROOT/scripts/rn-bench-1000-report.ts" "${REPORT_ARGS[@]}"
echo "rn-bench-1000: wrote $OUT_DIR/summary.md and $OUT_DIR/summary.json"
