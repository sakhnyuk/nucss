#!/usr/bin/env bash
# What nucss adds to an app, in bytes: the bench app (bench/) built in Release once per layout provider (its
# flavors css, yoga, starlight), for the targets asked, with a report beside the build products (docs/internals/SIZE.md).
#
#   scripts/app-size.sh <out dir> <target>...
#
# Targets:
#   ios      device build (arm64, generic/platform=iOS), unsigned. The app binary, its segments, and a stripped copy
#            (`strip` with Xcode's defaults for an app, what an archive does: the number users get). A link map
#            (LD_GENERATE_MAP_FILE) is copied to <out>/ios-<provider>.linkmap.txt for scripts/size-breakdown.py.
#   sim      the simulator Release apps of scripts/bench-device.sh --simulator, if built (continuity with LOG).
#   android  arm64-v8a Release APK (R8, the app's debug key); the APK and its native libraries (the engine is
#            linked into libNitroUIRuntime.so).
#   wasm     the CSS compiler as WebAssembly (bytes and gzip -9); not in an app, authors download it.
#
# PROVIDERS (default "css yoga starlight") picks the providers for ios and android. The engine is built first for
# the targets that need it (scripts/build-engine.sh, build-engine-android.sh, build-compiler-wasm.sh; SKIP_ENGINE=1
# to use what is built). The app is switched with scripts/bench-setup.sh --flavor and put back to css on exit. The
# probe (@nucss/bench) is in every iOS build and in Android's css build only (bench/flavors.json).
# Builds go to bench/.nitro/size-*; each heavy step waits while $NUC_SLOT_LOCK exists (the shared machine's
# measurement lock, if set).
set -euo pipefail
trap 'exit 1' INT TERM
cd "$(dirname "$0")/.."
ROOT="$PWD"
OUT="${1:?out dir}"; shift
[[ $# -gt 0 ]] || { echo "targets: ios sim android wasm" >&2; exit 2; }
mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
TARGETS=" $* "
PROVIDERS=(${PROVIDERS:-css yoga starlight})
APP=bench
REPORT="$OUT/sizes.txt"
source scripts/tools-dir.sh

wait_slot() { [[ -n "${NUC_SLOT_LOCK:-}" ]] || return 0; while [[ -f "$NUC_SLOT_LOCK" ]]; do sleep 30; done; }
has() { [[ "$TARGETS" == *" $1 "* ]]; }
bytes() { stat -f %z "$1"; }
line() { echo "$*" | tee -a "$REPORT"; }

: > "$REPORT"
line "commit $(git rev-parse --short HEAD)$(git diff --quiet HEAD -- crates vendor Cargo.toml Cargo.lock packages || echo ' (+ uncommitted changes)'), NitroUI $(git -C third_party/nitro-ui rev-parse --short=12 HEAD), $(date '+%Y-%m-%d %H:%M:%S')"

restore() { scripts/bench-setup.sh >/dev/null; }
switch() { scripts/bench-setup.sh --flavor "$1" ${2:+--platform "$2"} >/dev/null; }
trap restore EXIT

if [[ -z "${SKIP_ENGINE:-}" ]]; then
  if has ios; then wait_slot; scripts/build-engine.sh; fi
  if has android; then wait_slot; scripts/build-engine-android.sh; fi
  if has wasm; then wait_slot; scripts/build-compiler-wasm.sh; fi
fi

# archive <path>: which engine archive a build took (sha256, object count), so every number names its engine.
archive() { echo "$(shasum -a 256 "$1" | cut -c1-12), $(ar t "$1" | wc -l | tr -d ' ') objects"; }
# segments <mach-o>: the segments' vm sizes, one line each.
segments() { size -m "$1" | grep -E '^Segment __(TEXT|DATA|DATA_CONST|LINKEDIT):' | sed 's/^Segment /  /'; }

if has ios; then
  for p in "${PROVIDERS[@]}"; do
    switch "$p"
    DD=".nitro/size-ios-$p"
    LOG="$OUT/ios-$p.build.log"
    wait_slot
    (cd "$APP" && xcodebuild -project ios/NitroUI.xcodeproj -scheme NitroUI -configuration Release \
      -destination generic/platform=iOS -derivedDataPath "$DD" CODE_SIGNING_ALLOWED=NO LD_GENERATE_MAP_FILE=YES \
      build) >"$LOG" 2>&1 || { tail -30 "$LOG"; exit 1; }
    A="$APP/$DD/Build/Products/Release-iphoneos/NitroUI.app"
    BIN="$A/NitroUI"
    MAP="$(find "$APP/$DD/Build/Intermediates.noindex" -name 'NitroUI-LinkMap-normal-arm64.txt' | head -1)"
    [[ -n "$MAP" ]] && cp "$MAP" "$OUT/ios-$p.linkmap.txt"
    xcrun strip -o "$OUT/ios-$p.stripped" "$BIN" 2>/dev/null
    [[ "$p" == css ]] && line "ios $p engine archive $(archive packages/nitro-ui/layout/NucssEngine.xcframework/ios-arm64/libnucss_engine.a)"
    line "ios $p binary $(bytes "$BIN")"
    segments "$BIN" | tee -a "$REPORT"
    line "ios $p binary stripped $(bytes "$OUT/ios-$p.stripped")"
    segments "$OUT/ios-$p.stripped" | tee -a "$REPORT"
    # Every other Mach-O in the app (embedded frameworks), and the app as a zip (what a download carries, before
    # the App Store's encryption and thinning).
    while IFS= read -r f; do
      [[ "$f" == "$BIN" ]] && continue
      file -b "$f" | grep -q Mach-O && line "ios $p other ${f#"$A/"} $(bytes "$f")"
    done < <(find "$A" -type f)
    line "ios $p app (du) $(du -sk "$A" | cut -f1)k"
    rm -rf "$OUT/ios-$p.payload" && mkdir -p "$OUT/ios-$p.payload/Payload"
    cp -R "$A" "$OUT/ios-$p.payload/Payload/"
    cp "$OUT/ios-$p.stripped" "$OUT/ios-$p.payload/Payload/NitroUI.app/NitroUI"
    (cd "$OUT/ios-$p.payload" && zip -qr -9 "$OUT/ios-$p.stripped.zip" Payload)
    rm -rf "$OUT/ios-$p.payload"
    line "ios $p app zipped, stripped binary $(bytes "$OUT/ios-$p.stripped.zip")"
  done
fi

if has sim; then
  for p in css yoga starlight; do
    A="$APP/.nitro/build-sim-$p/Build/Products/Release-iphonesimulator/NitroUI.app"
    [[ -d "$A" ]] || { line "sim $p missing (scripts/bench-device.sh --simulator <UDID> $p)"; continue; }
    line "sim $p binary $(bytes "$A/NitroUI") (built $(stat -f '%Sm' -t '%Y-%m-%d %H:%M' "$A/NitroUI"))"
    segments "$A/NitroUI" | tee -a "$REPORT"
    line "sim $p app (du) $(du -sk "$A" | cut -f1)k"
  done
fi

if has android; then
  source scripts/android-env.sh
  for p in "${PROVIDERS[@]}"; do
    switch "$p" android
    LOG="$OUT/android-$p.build.log"
    wait_slot
    (cd "$APP" && ./node_modules/.bin/nitro-ui android --build-only --release --abi arm64-v8a) >"$LOG" 2>&1 \
      || { tail -30 "$LOG"; exit 1; }
    APK="$APP/android/app/build/outputs/apk/release/app-release.apk"
    cp "$APK" "$OUT/android-$p.apk"
    [[ "$p" == css ]] && line "android $p engine archive $(archive packages/nitro-ui/layout/android/arm64-v8a/libnucss_engine.a)"
    line "android $p apk $(bytes "$APK")"
    # The runtime library with the engine in it: its sha256 and how many Rust symbols it exports (lto hides them).
    unzip -p "$APK" lib/arm64-v8a/libNitroUIRuntime.so > "$OUT/android-$p.runtime.so"
    line "android $p libNitroUIRuntime.so sha256 $(shasum -a 256 "$OUT/android-$p.runtime.so" | cut -c1-12), Rust symbols exported $("$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-nm" -D --defined-only "$OUT/android-$p.runtime.so" | grep -c ' _R')"
    rm "$OUT/android-$p.runtime.so"
    # Native libraries in the APK: uncompressed and stored sizes.
    unzip -lv "$APK" 'lib/*' | awk '/lib\// {print "  " $8 " " $1 " (stored " $3 ")"}' | tee -a "$REPORT"
  done
fi

if has wasm; then
  W=packages/nitro-ui/bundler/nuc_css.wasm
  line "wasm nuc_css.wasm $(bytes "$W") (gzip -9 $(gzip -9c "$W" | wc -c | tr -d ' '))"
fi
line "done $(date '+%H:%M:%S')"
