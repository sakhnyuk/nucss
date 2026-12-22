#!/usr/bin/env bash
# The React Native bench apps (apps/rn-full-bench, apps/rn-lite-bench) built Release with the runtime smoke as their
# entry (index.smoke.js, bundled into the APK: no Metro), and the smoke run on a device or emulator that is running.
#
#   scripts/ci/rn-android.sh [--targets full,lite] [--no-build] [--run-smoke [SERIAL]] [--only <id>] [--showcase]
#
#   --targets     the apps (default: full,lite)
#   --no-build    use the APKs a previous run built (target/rn-ci/android)
#   --run-smoke   install and run the smoke on SERIAL (default: $NUC_ANDROID_SERIAL, else the one device adb lists),
#                 then report: exit 1 unless every expected case passed. This script starts no emulator
#                 (scripts/ci/android-emulator.sh does).
#   --only        run only the cases whose id contains <id> (expects only those)
#   --showcase    also compile apps/rn-showcase (Expo, Debug), without running it
#
# The ABI: $ABIS when set; else the device's with --run-smoke; else x86_64 on Linux and arm64-v8a on Apple silicon.
# NUC_COMPILE_CACHE=<dir> caches the apps' C and C++ there (compile_cache in scripts/ci/common.sh).
source "$(dirname "$0")/common.sh"
source "$ROOT/scripts/ci/rn-common.sh"
RN_SCRIPT=rn-android

BUILD=1 RUN_SMOKE=0 SHOWCASE=0 ONLY="" SERIAL=""
rn_parse_targets full,lite
while [[ $# -gt 0 ]]; do
  case "$1" in
    --targets) rn_parse_targets "${2:?--targets needs a list}"; shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --run-smoke)
      RUN_SMOKE=1
      if [[ $# -gt 1 && "$2" != --* ]]; then SERIAL="$2"; shift; fi
      shift ;;
    --only) ONLY="${2:?--only needs a case id}"; shift 2 ;;
    --showcase) SHOWCASE=1; shift ;;
    -h|--help) sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) rn_die "unknown option $1" ;;
  esac
done
rn_check_only android

android_env
OUT="$RN_OUT/android"
mkdir -p "$OUT"
rn_tree_begin

a() { adb -s "$SERIAL" "$@"; }
if [[ $RUN_SMOKE == 1 ]]; then
  SERIAL="${SERIAL:-${NUC_ANDROID_SERIAL:-}}"
  if [[ -z "$SERIAL" ]]; then
    devices="$(adb devices | awk 'NR > 1 && $2 == "device" {print $1}')"
    [[ "$(echo "$devices" | grep -c .)" == 1 ]] || rn_die "--run-smoke: name a device (adb lists: ${devices:-none})"
    SERIAL="$devices"
  fi
  a wait-for-device
fi

if [[ -n "${ABIS:-}" ]]; then
  ABI="$ABIS"
elif [[ $RUN_SMOKE == 1 ]]; then
  ABI="$(a shell getprop ro.product.cpu.abi | tr -d '\r')"
elif [[ "$(uname -s)" == Darwin && "$(uname -m)" == arm64 ]]; then
  ABI=arm64-v8a
else
  ABI=x86_64
fi
[[ "$ABI" == arm64-v8a || "$ABI" == x86_64 ]] || rn_die "unsupported ABI '$ABI' (arm64-v8a, x86_64)"

# Android 15+ devices can use 16 KB pages, and the loader rejects a library with smaller LOAD segments.
check_page_size() {
  local lib="lib/$ABI/libnucss_rn_fabric.so" so="$OUT/page-size-$2.so" readelf aligns align
  [[ "$2" == lite ]] && lib="lib/$ABI/libnucss_rn_lite_fabric.so"
  readelf="$(ls "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-readelf | head -1)"
  unzip -p "$1" "$lib" >"$so" || rn_die "no $lib in $1"
  aligns="$("$readelf" -lW "$so" | awk '$1 == "LOAD" { print $NF }')"
  rm -f "$so"
  [[ -n "$aligns" ]] || rn_die "$lib has no LOAD segments"
  for align in $aligns; do
    ((align >= 16384)) || rn_die "$lib has LOAD segments aligned to $align, not to 16 KB"
  done
}

apk_path() { echo "$OUT/$(rn_target_id "$1")-smoke.apk"; }

if [[ $BUILD == 1 ]]; then
  for t in "${RN_TARGETS[@]}"; do
    step "the engine for Android $ABI ($(rn_package "$t"))"
    ABIS="$ABI" "scripts/build-rn-$t-android.sh"
  done
  rn_build_shared
  for t in "${RN_TARGETS[@]}"; do rn_install_app "$t"; done
  compile_cache android
  for t in "${RN_TARGETS[@]}"; do
    dir="$(rn_app_dir "$t")/android"
    step "apps/rn-$t-bench, Release APK ($ABI, index.smoke.js)"
    log="$OUT/build-$t.log"
    # Metro also reads the shared smoke code and the local CSS compiler outside the app.
    # Rebundle those inputs on each build while keeping the native build incremental.
    if ! (cd "$dir" && ./gradlew --no-daemon -PnucSmoke=1 -PreactNativeArchitectures="$ABI" \
      :app:createBundleReleaseJsAndAssets --rerun :app:assembleRelease) \
      >"$log" 2>&1; then
      grep -E '^e: |error:|FAILURE|What went wrong' -A3 "$log" | head -60 >&2 || true
      tail -40 "$log" >&2
      exit 1
    fi
    built="$dir/app/build/outputs/apk/release/app-release.apk"
    [[ -f "$built" ]] || rn_die "no APK at $built"
    check_page_size "$built" "$t"
    # Moved out of the build tree, so a later bench build (scripts/rn-bench-1000.sh) never installs the smoke.
    mv "$built" "$(apk_path "$t")"
  done
  compile_cache_report android
fi

if [[ $SHOWCASE == 1 ]]; then
  [[ $BUILD == 1 ]] || compile_cache android
  source "$ROOT/scripts/ci/rn-showcase.sh"
  rn_showcase_android
  [[ $BUILD == 1 ]] || compile_cache_report android
fi

rn_tree_end
[[ $RUN_SMOKE == 1 ]] || exit 0

prop() { a shell getprop "$1" | tr -d '\r'; }
for _ in $(seq 1 120); do [[ "$(prop sys.boot_completed)" == 1 ]] && break; sleep 1; done
[[ "$(prop sys.boot_completed)" == 1 ]] || rn_die "$SERIAL did not finish booting"
DEVICE="$(prop ro.product.manufacturer) $(prop ro.product.model) (Android $(prop ro.build.version.release), API $(prop ro.build.version.sdk), $ABI)"
# The smoke waits for frames: the screen must be on and unlocked.
a shell input keyevent KEYCODE_WAKEUP
a shell wm dismiss-keyguard >/dev/null 2>&1 || true

# Attach only failures reported by this smoke run. Other files may survive an APK reinstall.
rm -f "$OUT"/rn-lite-S7[fg]-*.png
results=()
for t in "${RN_TARGETS[@]}"; do
  rn_target_runs "$t" android || continue
  apk="$(apk_path "$t")"
  [[ -f "$apk" ]] || rn_die "no APK at $apk: build it first (without --no-build)"
  tid="$(rn_target_id "$t")"
  pkg="$(rn_android_package "$t")"
  result_name="nuc-smoke-$tid-$(date +%s).json"
  files="/sdcard/Android/data/$pkg/files"
  json="$OUT/$tid.json"
  rm -f "$json"
  results+=("$json")

  step "the smoke of $tid on $DEVICE"
  a install -r "$apk" >/dev/null
  a shell am force-stop "$pkg"
  # Wait for FUSE external storage (/sdcard/Android/data) to be mounted (MediaProvider can finish after boot_completed).
  storage_ready=0
  for _ in $(seq 1 30); do
    if a shell ls /sdcard/Android/data >/dev/null 2>&1; then storage_ready=1; break; fi
    sleep 1
  done
  [[ $storage_ready == 1 ]] || rn_die "external storage (/sdcard/Android/data) not ready on $SERIAL"
  a shell rm -f "$files/$result_name"
  a logcat -c || true
  activity="$(a shell cmd package resolve-activity --brief "$pkg" | tail -1 | tr -d '\r')"
  args=(--es NucSmokeResultFile "$result_name")
  [[ -z "$ONLY" ]] || args+=(--es NucSmokeOnly "$ONLY")
  a shell am start -W -n "$activity" "${args[@]}" >/dev/null
  outcome=timeout
  for _ in $(seq 1 "$RN_SMOKE_TIMEOUT"); do
    if [[ "$(a shell "test -f $files/$result_name && echo yes" | tr -d '\r')" == yes ]]; then outcome=done; break; fi
    if [[ -z "$(a shell pidof "$pkg" | tr -d '\r')" ]]; then
      [[ "$(a shell "test -f $files/$result_name && echo yes" | tr -d '\r')" == yes ]] && outcome=done || outcome=crash
      break
    fi
    sleep 1
  done
  a logcat -d -v brief -s NucBench1000:I ReactNativeJS:V AndroidRuntime:E nucss-rn:V >"$OUT/$tid.log" 2>&1 || true
  grep -F '[NucSmoke]' "$OUT/$tid.log" | sed 's/^.*\[NucSmoke\]/[NucSmoke]/' || true
  if [[ "$t" == lite ]]; then
    while IFS= read -r frame; do
      a pull "$files/$frame" "$OUT/$tid-$frame" >/dev/null ||
        echo "rn-android: could not collect $frame (see $tid.log)" >&2
    done < <(sed -nE 's@^.*\[NucSmoke\] .* failed frame: .*/(S7[fg]-[A-Za-z0-9-]+\.png)[[:space:]]*$@\1@p' "$OUT/$tid.log" | sort -u)
  fi
  case "$outcome" in
    done) a pull "$files/$result_name" "$json" >/dev/null ;;
    crash)
      echo "rn-android: $tid exited before it wrote its result" >&2
      a logcat -d -b crash >"$OUT/$tid-crash.log" 2>&1 || true
      tail -60 "$OUT/$tid-crash.log" >&2
      tail -40 "$OUT/$tid.log" >&2 ;;
    timeout)
      echo "rn-android: $tid wrote no result in ${RN_SMOKE_TIMEOUT}s" >&2
      tail -40 "$OUT/$tid.log" >&2 ;;
  esac
  a shell am force-stop "$pkg"
done

rn_report android "$DEVICE" "${results[@]}"
