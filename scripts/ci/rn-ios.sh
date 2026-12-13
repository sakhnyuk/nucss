#!/usr/bin/env bash
# The React Native bench apps (apps/rn-full-bench, apps/rn-lite-bench) built Release for an iOS simulator with the
# runtime smoke as their entry (index.smoke.js, bundled into the app: no Metro), and the smoke run on a simulator.
#
#   scripts/ci/rn-ios.sh [--targets full,lite] [--no-build] [--run-smoke [UDID]] [--only <id>] [--showcase]
#
#   --targets     the apps (default: full,lite)
#   --no-build    use the apps a previous run built (target/rn-ci/ios)
#   --run-smoke   install and run the smoke on simulator UDID (default: the first available iPhone; booted if it is
#                 not, and shut down again), then report: exit 1 unless every expected case passed
#   --only        run only the cases whose id contains <id> (expects only those)
#   --showcase    also compile apps/rn-showcase (Expo, Debug), without running it
#
# NUC_COMPILE_CACHE=<dir> caches the apps' compiles there (compile_cache in scripts/ci/common.sh).
source "$(dirname "$0")/common.sh"
source "$ROOT/scripts/ci/rn-common.sh"
RN_SCRIPT=rn-ios

BUILD=1 RUN_SMOKE=0 SHOWCASE=0 ONLY="" SIM=""
rn_parse_targets full,lite
while [[ $# -gt 0 ]]; do
  case "$1" in
    --targets) rn_parse_targets "${2:?--targets needs a list}"; shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --run-smoke)
      RUN_SMOKE=1
      if [[ $# -gt 1 && "$2" != --* ]]; then SIM="$2"; shift; fi
      shift ;;
    --only) ONLY="${2:?--only needs a case id}"; shift 2 ;;
    --showcase) SHOWCASE=1; shift ;;
    -h|--help) sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) rn_die "unknown option $1" ;;
  esac
done
rn_check_only ios

OUT="$RN_OUT/ios"
mkdir -p "$OUT"
rn_tree_begin

app_path() { echo "$OUT/dd-$1/Build/Products/Release-iphonesimulator/$(rn_scheme "$1").app"; }

if [[ $BUILD == 1 ]]; then
  for t in "${RN_TARGETS[@]}"; do
    step "the engine for iOS ($(rn_package "$t"))"
    "scripts/build-rn-$t-ios.sh"
  done
  rn_build_shared
  for t in "${RN_TARGETS[@]}"; do rn_install_app "$t"; done
  compile_cache ios
  for t in "${RN_TARGETS[@]}"; do
    dir="$(rn_app_dir "$t")/ios"
    scheme="$(rn_scheme "$t")"
    step "pod install in apps/rn-$t-bench"
    (cd "$dir" && rn_pod_install)
    step "apps/rn-$t-bench for the simulator (Release, index.smoke.js)"
    log="$OUT/build-$t.log"
    if ! (cd "$dir" && xcodebuild -workspace "$scheme.xcworkspace" -scheme "$scheme" -configuration Release \
      -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
      CODE_SIGNING_ALLOWED=NO ENTRY_FILE=index.smoke.js -derivedDataPath "$OUT/dd-$t" build) >"$log" 2>&1; then
      grep -E 'error:|\*\* BUILD FAILED' "$log" | head -40 >&2 || true
      tail -40 "$log" >&2
      exit 1
    fi
    [[ -d "$(app_path "$t")" ]] || rn_die "no app at $(app_path "$t")"
  done
  compile_cache_report ios
fi

if [[ $SHOWCASE == 1 ]]; then
  [[ $BUILD == 1 ]] || compile_cache ios
  source "$ROOT/scripts/ci/rn-showcase.sh"
  rn_showcase_ios
  [[ $BUILD == 1 ]] || compile_cache_report ios
fi

rn_tree_end
[[ $RUN_SMOKE == 1 ]] || exit 0

# `|| true`: under pipefail a grep that finds nothing would end the script here, before the message below.
SIM="${SIM:-$(xcrun simctl list devices available | grep -m1 -E '^\s+iPhone' | grep -oE '[0-9A-F-]{36}' || true)}"
[[ -n "$SIM" ]] || rn_die "no iPhone simulator"
BOOTED_HERE=0
shutdown_sim() { [[ $BOOTED_HERE == 1 ]] && xcrun simctl shutdown "$SIM" 2>/dev/null || true; }
trap shutdown_sim EXIT
if ! xcrun simctl list devices | grep "$SIM" | grep -q '(Booted)'; then
  step "booting simulator $SIM"
  xcrun simctl boot "$SIM"
  BOOTED_HERE=1
fi
xcrun simctl bootstatus "$SIM" -b >/dev/null
SIM_NAME="$(xcrun simctl list devices | awk -v id="$SIM" 'index($0, id) {sub(/ \(.*/, ""); sub(/^ */, ""); print; exit}')"
RUNTIME="$(xcrun simctl list devices | awk -v id="$SIM" '/^-- /{rt=$0} index($0, id){print rt; exit}' | sed 's/^-- //; s/ --$//')"

results=()
for t in "${RN_TARGETS[@]}"; do
  rn_target_runs "$t" ios || continue
  app="$(app_path "$t")"
  [[ -d "$app" ]] || rn_die "no app at $app: build it first (without --no-build)"
  tid="$(rn_target_id "$t")"
  scheme="$(rn_scheme "$t")"
  bundle="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Info.plist")"
  result_name="nuc-smoke-$tid-$(date +%s).json"
  json="$OUT/$tid.json"
  rm -f "$json"
  results+=("$json")

  step "the smoke of $tid on $SIM_NAME ($RUNTIME)"
  xcrun simctl terminate "$SIM" "$bundle" 2>/dev/null || true
  xcrun simctl install "$SIM" "$app"
  data="$(xcrun simctl get_app_container "$SIM" "$bundle" data)"
  rm -f "$data/Documents/$result_name"
  marker="$OUT/.launch-$tid"
  : >"$marker"
  since="$(date '+%Y-%m-%d %H:%M:%S')"
  args=(-NucSmokeResultFile "$result_name")
  [[ -z "$ONLY" ]] || args+=(-NucSmokeOnly "$ONLY")
  pid="$(xcrun simctl launch "$SIM" "$bundle" "${args[@]}" | awk '{print $NF}')"
  outcome=timeout
  for _ in $(seq 1 "$RN_SMOKE_TIMEOUT"); do
    if [[ -f "$data/Documents/$result_name" ]]; then outcome=done; break; fi
    # A simulator's app is a process of this Mac.
    if ! kill -0 "$pid" 2>/dev/null; then
      [[ -f "$data/Documents/$result_name" ]] && outcome=done || outcome=crash
      break
    fi
    sleep 1
  done
  xcrun simctl spawn "$SIM" log show --info --style compact --start "$since" \
    --predicate 'subsystem == "com.nucss.bench1000" OR (process == "'"$scheme"'" AND messageType >= 16)' \
    >"$OUT/$tid.log" 2>&1 || true
  grep -F '[NucSmoke]' "$OUT/$tid.log" | sed 's/^.*\[NucSmoke\]/[NucSmoke]/' || true
  xcrun simctl terminate "$SIM" "$bundle" 2>/dev/null || true
  case "$outcome" in
    done) cp "$data/Documents/$result_name" "$json" ;;
    crash)
      echo "rn-ios: $tid exited before it wrote its result" >&2
      report="$(find "$HOME/Library/Logs/DiagnosticReports" -name "$scheme-*.ips" -newer "$marker" 2>/dev/null | head -1)"
      if [[ -n "$report" ]]; then
        cp "$report" "$OUT/$tid-crash.ips"
        head -60 "$report" >&2
      fi
      tail -40 "$OUT/$tid.log" >&2 ;;
    timeout)
      echo "rn-ios: $tid wrote no result in ${RN_SMOKE_TIMEOUT}s" >&2
      tail -40 "$OUT/$tid.log" >&2 ;;
  esac
  rm -f "$marker"
done

rn_report ios "$SIM_NAME ($RUNTIME)" "${results[@]}"
