#!/usr/bin/env bash
# Profiles the bench app's bench on an Android device or emulator (docs/internals/ANDROID-PERF.md): the Release APK (profileable
# through bench/android/app/src/release/AndroidManifest.xml) launched as `scripts/nuc-bench app-android` launches it, one case only, while
# Perfetto records a system trace (scheduling, the app's trace sections: the bench's steps `nuc-bench <step> <case>`,
# the painter's `nucss paint` / `resized`, the engine's phases in an engine built with its trace feature, ART's
# GC and the platform's view work, and the app's call stacks sampled 1000 times a second, on the same clock) or
# simpleperf samples the app's threads with call stacks.
#
#   scripts/android-profile.sh <adb serial> <out dir> --apk <file> --only <variant>/<cards> [--simpleperf] [--seconds n]
#
# Writes <out dir>/trace.pftrace (read with scripts/android-trace-report.py) or <out dir>/perf.data (with the
# unstripped runtime library of the APK's build beside it, for the NDK's simpleperf report scripts). The app is left
# stopped. Doesn't build: build and save an APK with `scripts/nuc-bench app-android … --save-apk <file>`.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-env.sh >/dev/null
SERIAL="${1:?adb serial}"
OUT="${2:?out dir}"
shift 2
APK=""
ONLY=""
TOOL=perfetto
SECONDS_MAX=90
while [[ $# -gt 0 ]]; do
  case "$1" in
    --apk) APK="$2"; shift 2 ;;
    --only) ONLY="$2"; shift 2 ;;
    --simpleperf) TOOL=simpleperf; shift ;;
    --seconds) SECONDS_MAX="$2"; shift 2 ;;
    *) echo "android-profile: unknown option $1" >&2; exit 2 ;;
  esac
done
[[ -n "$APK" && -n "$ONLY" ]] || { echo "android-profile: --apk and --only are required" >&2; exit 2; }
PKG=com.sakhnyuk.nucss.bench
FILES="/sdcard/Android/data/$PKG/files"
a() { adb -s "$SERIAL" "$@"; }
mkdir -p "$OUT"

a install -r "$APK" >/dev/null
a shell input keyevent KEYCODE_WAKEUP
a shell am force-stop "$PKG"
a shell rm -f "$FILES/nuc-bench-app.json"
activity="$(a shell cmd package resolve-activity --brief "$PKG" | tail -1 | tr -d '\r')"

case "$TOOL" in
  perfetto)
    remote=/data/misc/perfetto-traces/nuc-profile.pftrace
    a shell rm -f "$remote"
    # The app first, its run delayed: Perfetto's sampler decides on a process by its name when it first sees it, and
    # a process just forked is still "<pre-initialized>".
    a shell am start -n "$activity" --es NucBench 1 --es NucBenchOnly "$ONLY" --es NucBenchDelay 6000 >/dev/null
    sleep 3
    # The config on stdin (--txt); --background returns at once with the tracing session's pid.
    pid="$(a shell "perfetto --txt -c - -o $remote --background" <<EOF | tr -d '\r' | tail -1
buffers { size_kb: 131072 fill_policy: RING_BUFFER }
buffers { size_kb: 4096 fill_policy: RING_BUFFER }
data_sources {
  config {
    name: "linux.ftrace"
    target_buffer: 0
    ftrace_config {
      ftrace_events: "sched/sched_switch"
      ftrace_events: "sched/sched_wakeup"
      ftrace_events: "sched/sched_waking"
      ftrace_events: "power/cpu_frequency"
      atrace_categories: "view"
      atrace_categories: "gfx"
      atrace_categories: "dalvik"
      atrace_categories: "input"
      atrace_apps: "$PKG"
      buffer_size_kb: 16384
    }
  }
}
data_sources { config { name: "linux.process_stats" target_buffer: 1 } }
data_sources {
  config {
    name: "linux.perf"
    target_buffer: 0
    perf_event_config {
      timebase { frequency: 1000 }
      # Only the app (by name: it is started first and named by now, see below).
      callstack_sampling { scope { target_cmdline: "$PKG" } }
    }
  }
}
duration_ms: $((SECONDS_MAX * 1000))
EOF
)"
    for _ in $(seq 1 "$SECONDS_MAX"); do
      [[ "$(a shell "test -f $FILES/nuc-bench-app.json && echo yes" | tr -d '\r')" == yes ]] && break
      sleep 1
    done
    # Stop the session (it writes the trace on SIGTERM) and wait for the file to be complete.
    a shell kill -TERM "$pid" 2>/dev/null || true
    for _ in $(seq 1 30); do
      [[ -z "$(a shell "ps -p $pid -o pid= 2>/dev/null" | tr -d '\r ')" ]] && break
      sleep 1
    done
    a pull "$remote" "$OUT/trace.pftrace" >/dev/null 2>&1
    a shell rm -f "$remote"
    echo "android-profile: $OUT/trace.pftrace"
    ;;
  simpleperf)
    remote=/data/local/tmp/nuc-perf.data
    a shell rm -f "$remote"
    # --app waits for the app's process and samples all its threads; cpu-clock: the same event on emulators (no
    # hardware counters) and devices; -g: call stacks (DWARF for native code, ART's
    # own frames for Kotlin and Java).
    a shell "simpleperf record --app $PKG -e cpu-clock -g -f 2000 --duration $SECONDS_MAX -o $remote" >"$OUT/simpleperf.log" 2>&1 &
    rec=$!
    sleep 2
    a shell am start -n "$activity" --es NucBench 1 --es NucBenchOnly "$ONLY" >/dev/null
    for _ in $(seq 1 "$SECONDS_MAX"); do
      [[ "$(a shell "test -f $FILES/nuc-bench-app.json && echo yes" | tr -d '\r')" == yes ]] && break
      sleep 1
    done
    a shell pkill -INT simpleperf 2>/dev/null || true
    wait "$rec" || true
    a pull "$remote" "$OUT/perf.data" >/dev/null 2>&1
    a shell rm -f "$remote"
    # Symbols: the APK's runtime library before stripping, from the build that made the APK (same sha256 checked by
    # the caller when it saved the APK).
    unstripped="bench/android/app/build/intermediates/merged_native_libs/release/mergeReleaseNativeLibs/out/lib/arm64-v8a"
    if [[ -d "$unstripped" ]]; then
      mkdir -p "$OUT/symbols"
      cp "$unstripped"/*.so "$OUT/symbols/"
    fi
    echo "android-profile: $OUT/perf.data"
    ;;
esac
a pull "$FILES/nuc-bench-app.json" "$OUT/app.json" >/dev/null 2>&1 || echo "android-profile: the app wrote no results" >&2
a shell am force-stop "$PKG"
