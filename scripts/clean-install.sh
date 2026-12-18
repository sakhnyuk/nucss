#!/usr/bin/env bash
# The clean install proof: a new NitroUI app, made and built by the README's commands, gets CSS from our npm
# tarballs alone — no Rust, no cmake, no symlinks, no checkout of NitroUI or of this repository on its path.
#
#   scripts/clean-install.sh [--pm bun|npm] [--nitro npm|pin] [--ours tarballs|npm] [--variant css|tailwind|both]
#                            [--platform ios|android|both|none] [--release] [--mistakes]
#                            [--sim <simulator UDID>] [--android <adb serial> | --avd <AVD name>]
#                            [--tarballs <dir>] [--nitro-tarballs <dir>] [--work <dir>] [--keep] [--generic-ios]
#
#   --pm              the package manager the app is installed with (default bun; NitroUI's own CLI always runs in Bun)
#   --nitro npm       NitroUI from npm, at the release our packages' ranges name (the default)
#   --nitro pin       NitroUI's packages packed from scripts/nitro-pin (scripts/clean-install/nitro-pack.sh), for a
#                     pin that is not a release
#   --ours tarballs   our packages from tarballs, served by a registry on localhost (the default)
#   --ours npm        our packages from npm itself, with no registry of ours: the proof of a release that is out
#   --variant         css: plain CSS (`@nucss/nitro-ui/bundler`). tailwind: with @nucss/tailwind. both (default): the
#                     first, then Tailwind added to the same app, as an author adds it; the app's test runs in each
#   --platform        what is built and tested (default both); `none` stops after install, prepare, type check and JS bundles
#   --release         after the tests (Debug builds), also builds the app in Release, installs and launches it, and
#                     checks that it is still running a few seconds later. What it draws is for a person to look at:
#                     NitroUI's test runner builds Debug only
#   --mistakes        before the app is set up right, makes a newcomer's mistakes and checks that each ends in a
#                     sentence that names the fix: no `layoutEngine` (the bundler plugin, the iOS build, the Android
#                     build)
#   --avd             an Android virtual device the script boots without a window for the Android part and shuts
#                     down at the end (instead of --android, a device or emulator that is already running). The
#                     simulator of --sim is shut down at the end too if the script's test booted it
#   --tarballs        our tarballs, packed with `scripts/release/pack.sh --publishable` (default: packed now,
#                     every binary built from scratch on this commit)
#   --nitro-tarballs  NitroUI's tarballs from an earlier nitro-pack.sh (default: packed now from third_party/nitro-ui)
#   --work            the folder everything happens in (default: a new one under $TMPDIR); must be outside every
#                     git checkout. Removed at the end unless --keep
#   --generic-ios     also builds for "Any iOS Simulator" (`nitro-ui ios --build-only`), which needs the engine's
#                     universal simulator slice
#
# How the packages reach the app: a registry on localhost (verdaccio, in .tools/js-tools) that holds our tarballs
# (and NitroUI's with --nitro pin) and proxies everything else to npm. A name it holds is never looked up on npm, so
# the install cannot take another version of ours there. The author's commands are then the README's, with the
# registry's URL as the only addition; they are written to <work>/COMMANDS.md.
#
# The app's steps run with a scrubbed environment: PATH is a folder with bun, node and npm, then the system's
# folders; no CARGO_HOME, RUSTUP_HOME or NUC_TOOLS. The script first checks that cargo, rustc and cmake are not
# found there.
#
# On a machine shared with measurements set NUC_WAIT_FILE to the lock file: the script waits while it exists before
# each heavy step. Exit status 0 when every step passed.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
PM=bun NITRO=npm FROM=tarballs VARIANT=both PLATFORM=both RELEASE=0 MISTAKES=0
SIM="" ANDROID="" AVD="" OURS="" NITRO_TARBALLS="" WORK="" KEEP=0 GENERIC=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --pm) PM="$2"; shift ;;
    --nitro) NITRO="$2"; shift ;;
    --ours) FROM="$2"; shift ;;
    --variant) VARIANT="$2"; shift ;;
    --platform) PLATFORM="$2"; shift ;;
    --release) RELEASE=1 ;;
    --mistakes) MISTAKES=1 ;;
    --sim) SIM="$2"; shift ;;
    --android) ANDROID="$2"; shift ;;
    --avd) AVD="$2"; shift ;;
    --tarballs) OURS="$2"; shift ;;
    --nitro-tarballs) NITRO_TARBALLS="$2"; shift ;;
    --work) WORK="$2"; shift ;;
    --keep) KEEP=1 ;;
    --generic-ios) GENERIC=1 ;;
    -h|--help) sed -n '2,45p' "$0"; exit 0 ;;
    *) echo "clean-install: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
case "$PM" in bun|npm) ;; *) echo "clean-install: --pm bun or npm" >&2; exit 2 ;; esac
case "$NITRO" in pin|npm) ;; *) echo "clean-install: --nitro npm or pin" >&2; exit 2 ;; esac
case "$FROM" in tarballs|npm) ;; *) echo "clean-install: --ours tarballs or npm" >&2; exit 2 ;; esac
case "$VARIANT" in css|tailwind|both) ;; *) echo "clean-install: --variant css, tailwind or both" >&2; exit 2 ;; esac
case "$PLATFORM" in ios|android|both|none) ;; *) echo "clean-install: --platform ios, android, both or none" >&2; exit 2 ;; esac
[[ "$FROM" == npm && -n "$OURS" ]] && { echo "clean-install: --tarballs has no meaning with --ours npm" >&2; exit 2; }
IOS=0 DROID=0
[[ "$PLATFORM" == ios || "$PLATFORM" == both ]] && IOS=1
[[ "$PLATFORM" == android || "$PLATFORM" == both ]] && DROID=1
quiet() {
  [[ -n "${NUC_WAIT_FILE:-}" ]] || return 0
  while [[ -e "$NUC_WAIT_FILE" ]]; do sleep 15; done
}
step() { quiet; echo; echo "== clean-install: $*"; }
die() { echo "clean-install: $*" >&2; exit 1; }

# The project's tools (verdaccio; the JDK for Gradle): this checkout's .tools, or the main checkout's.
TOOLS="${NUC_TOOLS:-$ROOT/.tools}"
[[ -e "$TOOLS" ]] || TOOLS="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.tools"

[[ -n "$WORK" ]] || WORK="$(mktemp -d "${TMPDIR:-/tmp}/nuc-clean-XXXXXX")"
mkdir -p "$WORK"
WORK="$(cd "$WORK" && pwd -P)"
git -C "$WORK" rev-parse --show-toplevel >/dev/null 2>&1 && die "$WORK is inside a git checkout; the proof needs a folder outside every checkout"
LOG="$WORK/logs"
mkdir -p "$LOG"
REGISTRY_PID="" REGISTRY=""
EMULATOR_PID="" SIM_BOOTED_HERE=0
ANDROID_SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
cleanup() {
  [[ -n "${REGISTRY_PID:-}" ]] && kill "$REGISTRY_PID" 2>/dev/null || true
  if [[ -n "$EMULATOR_PID" ]]; then
    "$ANDROID_SDK/platform-tools/adb" -s "$ANDROID" emu kill >/dev/null 2>&1 || true
    kill "$EMULATOR_PID" 2>/dev/null || true
  fi
  [[ $SIM_BOOTED_HERE == 1 ]] && xcrun simctl shutdown "$SIM" 2>/dev/null || true
  if [[ $KEEP == 1 ]]; then echo "clean-install: kept $WORK"; else rm -rf "$WORK"; fi
}
trap 'cleanup' EXIT
trap 'exit 130' INT TERM

# The packages' names, and the versions the README's commands lead to: ours, NitroUI's release (the three `~` ranges
# name one, scripts/release/set-version.ts --check), Tailwind's.
manifest() { bun -e "const r = await Bun.file('scripts/release/packages.json').json(); const m = await Bun.file(r.$1 + '/package.json').json(); console.log(m.$2)"; }
MAIN="$(manifest main name)" TAILWIND="$(manifest tailwind name)"
LAYOUT="$MAIN/layout"
TAILWIND_VERSION="$(manifest tailwind peerDependencies.tailwindcss)"
NITRO_RELEASE="$(manifest main 'peerDependencies["nitro-ui-renderer"]' | sed 's/^~//')"

# --- the builder's side: tarballs -----------------------------------------------------------------------------------
tarballs=()
if [[ "$FROM" == tarballs ]]; then
  if [[ -z "$OURS" ]]; then
    step "our tarballs, every binary from scratch"
    scripts/release/pack.sh --publishable --out "$WORK/ours" > "$LOG/pack.log" 2>&1 || { tail -20 "$LOG/pack.log"; die "pack failed"; }
    OURS="$WORK/ours"
  fi
  OURS="$(cd "$OURS" && pwd -P)"
  [[ -f "$OURS/sizes.json" ]] || die "$OURS has no sizes.json (scripts/release/pack.sh --publishable --out $OURS)"
  VERSION="$(bun -e "console.log((await Bun.file('$OURS/sizes.json').json()).main.version)")"
  [[ "$VERSION" == "$(manifest main version)" ]] || die "the tarballs in $OURS are $VERSION, this commit's packages are $(manifest main version)"
  tarballs+=("$OURS"/*.tgz)
  echo "clean-install: $MAIN, $TAILWIND at $VERSION from tarballs ($(cat "$OURS/COMMIT" 2>/dev/null || echo 'commit unknown')); Tailwind $TAILWIND_VERSION"
else
  VERSION="$(npm view "$MAIN" version --registry https://registry.npmjs.org/)"
  echo "clean-install: $MAIN, $TAILWIND from npm, where the release is $VERSION; Tailwind $TAILWIND_VERSION"
fi

NITRO_VERSION="$NITRO_RELEASE"
if [[ "$NITRO" == pin ]]; then
  if [[ -z "$NITRO_TARBALLS" ]]; then
    step "NitroUI's tarballs from the pin"
    scripts/clean-install/nitro-pack.sh "$WORK/nitro" > "$LOG/nitro-pack.log" 2>&1 || { tail -20 "$LOG/nitro-pack.log"; die "packing NitroUI failed"; }
    NITRO_TARBALLS="$WORK/nitro"
  fi
  NITRO_TARBALLS="$(cd "$NITRO_TARBALLS" && pwd -P)"
  NITRO_VERSION="$(cat "$NITRO_TARBALLS/NITRO-VERSION")"
  tarballs+=("$NITRO_TARBALLS"/*.tgz)
  echo "clean-install: NitroUI $(cut -c1-12 "$NITRO_TARBALLS/NITRO-COMMIT") as $NITRO_VERSION, from tarballs"
else
  echo "clean-install: NitroUI $NITRO_VERSION from npm"
fi

# --- the registry ---------------------------------------------------------------------------------------------------
if [[ ${#tarballs[@]} -gt 0 ]]; then
  step "a registry on localhost"
  source scripts/clean-install/registry.sh
  if [[ "$FROM" == tarballs ]]; then NUC_LOCAL_SCOPE_ONLY=1; fi
  registry_start "$WORK/registry" "${tarballs[@]}" || die "the local registry failed (see $WORK/registry)"
  echo "clean-install: ${#tarballs[@]} packages in $REGISTRY, each served with the bytes of its tarball"
fi

# --- the author's side ----------------------------------------------------------------------------------------------
# A PATH with the tools an author of a NitroUI app has (Bun, Node with npm) and the system's own.
mkdir -p "$WORK/bin"
for tool in bun bunx node npm npx; do
  found="$(command -v "$tool" || true)"
  [[ -n "$found" ]] || die "$tool is not installed"
  ln -sf "$found" "$WORK/bin/$tool"
done
AUTHOR_PATH="$WORK/bin:/usr/bin:/bin:/usr/sbin:/sbin"
JAVA=""
if [[ $DROID == 1 ]]; then
  # NitroUI's CLI finds adb on PATH, as its docs ask of an author's machine.
  [[ -x "$ANDROID_SDK/platform-tools/adb" ]] || die "no adb in $ANDROID_SDK/platform-tools"
  AUTHOR_PATH="$AUTHOR_PATH:$ANDROID_SDK/platform-tools"
  JAVA="${JAVA_HOME:-}"
  [[ -d "$TOOLS/jdk-17/Contents/Home" ]] && JAVA="$TOOLS/jdk-17/Contents/Home"
  [[ -n "$JAVA" ]] || die "no JDK 17 (JAVA_HOME)"
fi
author() {
  env -i HOME="$HOME" USER="${USER:-}" LOGNAME="${LOGNAME:-}" TMPDIR="${TMPDIR:-/tmp}" LANG="${LANG:-en_US.UTF-8}" TERM=dumb \
    PATH="$AUTHOR_PATH" ANDROID_HOME="$ANDROID_SDK" ANDROID_SDK_ROOT="$ANDROID_SDK" ${JAVA:+JAVA_HOME="$JAVA"} \
    ${REGISTRY:+npm_config_registry="$REGISTRY/"} ${REGISTRY:+BUN_CONFIG_REGISTRY="$REGISTRY/"} CI=true "$@"
}
for tool in cargo rustc rustup cmake ninja; do
  if author /bin/sh -c "command -v $tool" >/dev/null 2>&1; then die "$tool is on the author's PATH: the proof would not show that it isn't needed"; fi
done
# (JAVA_HOME may be the JDK in the project's tools folder: a JDK 17 is the author's own tool, wherever it is.)
if author /usr/bin/env | grep -v '^JAVA_HOME=' | grep -F "$ROOT" >/dev/null; then die "the author's environment names this repository"; fi

APP_NAME=NucClean
APP_ID=com.example.nucclean
APP="$WORK/$APP_NAME"
COMMANDS="$WORK/COMMANDS.md"
: > "$COMMANDS"
say() { printf '%s\n' "$*" >> "$COMMANDS"; }
run() { # a command of the author, in the app's folder, logged and recorded
  local name="$1"
  shift
  say "$*"
  quiet
  (cd "$APP" && author "$@") > "$LOG/$name.log" 2>&1 || { tail -40 "$LOG/$name.log"; die "\`$*\` failed (see $LOG/$name.log)"; }
}
fails() { # a command of the author that must fail, and say <sentence> while it does
  local name="$1" sentence="$2"
  shift 2
  quiet
  if (cd "$APP" && author "$@") > "$LOG/$name.log" 2>&1; then die "\`$*\` passed; it had to stop with: $sentence"; fi
  # CMake wraps messages and Gradle can prefix each line. Match the whole sentence across wraps.
  if ! sed 's|^[[:space:]]*C/C++:||' "$LOG/$name.log" | tr -s '[:space:]' ' ' | grep -F -- "$sentence" >/dev/null; then
    grep -iE 'error|nucss' "$LOG/$name.log" | cut -c1-300 | sed -n '1,20p' >&2 || true
    die "\`$*\` failed without saying: $sentence (see $LOG/$name.log)"
  fi
  echo "clean-install: \`$*\` stops with: $sentence"
}
step "a new app (create-nitro-ui@$NITRO_VERSION)"
say "# The clean install, as run $(date -u +%Y-%m-%dT%H:%MZ) with $PM"
say ""
say '```sh'
say "bunx create-nitro-ui@$NITRO_VERSION $APP_NAME --no-install"
(cd "$WORK" && author bunx "create-nitro-ui@$NITRO_VERSION" "$APP_NAME" --no-install) > "$LOG/create.log" 2>&1 || { tail -20 "$LOG/create.log"; die "create-nitro-ui failed"; }
say "cd $APP_NAME"
[[ -z "$REGISTRY" ]] || printf 'registry=%s/\n' "$REGISTRY" > "$APP/.npmrc"

step "install with $PM"
if [[ "$PM" == bun ]]; then
  ADD=(bun add) ADD_EXACT=(bun add)
  NITRO_CLI=(bun run nitro-ui)
  TYPECHECK=(bun run typecheck)
else
  # --save-exact where Tailwind is named: npm would write a ^ range, and a later update of tailwindcss alone would
  # leave the version the Tailwind package is built for.
  ADD=(npm install) ADD_EXACT=(npm install --save-exact)
  NITRO_CLI=(npx nitro-ui)
  TYPECHECK=(npm run typecheck)
fi
# One install: it brings NitroUI's packages too, and the app's own `postinstall` runs `nitro-ui prepare`.
run add "${ADD[@]}" "$MAIN"
say '```'
installed() { bun -e "console.log((await Bun.file('$APP/node_modules/$1/package.json').json()).version)" 2>/dev/null || echo missing; }
for name in "$MAIN" "$LAYOUT"; do
  [[ "$(installed "$name")" == "$VERSION" ]] || die "a command without a version installed $name $(installed "$name"), not $VERSION"
done
[[ "$(installed nitro-ui-renderer)" == "$NITRO_VERSION" ]] || die "the app has NitroUI $(installed nitro-ui-renderer), not $NITRO_VERSION"
# Nothing in the app is a link out of it, and the compiler came with the package.
links="$(find "$APP/node_modules" -maxdepth 2 -type l -lname '/*' ! -lname "$APP/*" 2>/dev/null | head -5)"
[[ -z "$links" ]] || die "the app's node_modules has links out of the app: $links"
[[ -f "$APP/node_modules/$MAIN/bundler/nuc_css.wasm" ]] || die "the installed $MAIN has no compiler"
grep -q "resolved framework sources and" "$LOG/add.log" || echo "clean-install: note: the install did not run \`nitro-ui prepare\` (the app's postinstall)"

configure() { # writes app.json: the layout engine (or none) and the bundler plugins
  (cd "$APP" && author bun -e "
const config = await Bun.file('app.json').json()
const [main, engine, ...plugins] = process.argv.slice(1)
if (engine === '') delete config.layoutEngine; else config.layoutEngine = engine
config.modules = [...new Set([...(config.modules ?? ['Modules/*']), 'node_modules/' + main])]
const cssPlugins = [main + '/bundler', '@nucss/tailwind/bundler']
const others = (config.bundler?.plugins ?? []).filter(p => !cssPlugins.includes(Array.isArray(p) ? p[0] : p))
config.bundler = { ...config.bundler, plugins: [...others, ...plugins] }
await Bun.write('app.json', JSON.stringify(config, undefined, 2) + '\n')
" "$MAIN" "$@")
}

# --- a newcomer's mistakes ------------------------------------------------------------------------------------------
if [[ $MISTAKES == 1 ]]; then
  step "mistakes: the layout engine is missing from app.json"
  # The plugin alone: the bundle stops before any native build.
  configure "" "$MAIN/bundler"
  fails mistake-bundle 'app.json has no "layoutEngine"' "${NITRO_CLI[@]}" bundle --output "$WORK/mistake.js" --platform ios
  configure ""
  # Neither key: the native build has the package's native code (NitroUI finds it among the dependencies) and
  # NitroUI's default layout engine.
  if [[ $IOS == 1 ]]; then
    [[ -n "$SIM" ]] || die "--sim <simulator UDID> is needed for iOS"
    fails mistake-ios '@nucss/nitro-ui needs its own layout engine, and the app is built with another' "${NITRO_CLI[@]}" ios --build-only --device "$SIM"
  fi
  if [[ $DROID == 1 ]]; then
    fails mistake-android '@nucss/nitro-ui needs its own layout engine, and the app is built with another' "${NITRO_CLI[@]}" android --build-only --abi arm64-v8a
  fi
fi

# --- the app, one variant after another -----------------------------------------------------------------------------
android_device() { # boots the virtual device of --avd once
  [[ -n "$AVD" && -z "$EMULATOR_PID" ]] || return 0
  step "Android: booting the virtual device $AVD"
  local port
  port="$(python3 -c 'import socket
for port in range(5600, 5680, 2):
    s = socket.socket()
    try:
        s.bind(("127.0.0.1", port)); s.close(); print(port); break
    except OSError:
        pass')"
  ANDROID="emulator-$port"
  "$ANDROID_SDK/emulator/emulator" -avd "$AVD" -port "$port" -no-window -no-audio -no-boot-anim -no-snapshot > "$LOG/emulator.log" 2>&1 &
  EMULATOR_PID=$!
  for _ in $(seq 1 180); do
    [[ "$("$ANDROID_SDK/platform-tools/adb" -s "$ANDROID" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
    kill -0 "$EMULATOR_PID" 2>/dev/null || { tail -5 "$LOG/emulator.log"; die "the virtual device $AVD did not start"; }
    sleep 5
  done
}
if [[ $IOS == 1 ]]; then
  [[ -n "$SIM" ]] || die "--sim <simulator UDID> is needed for iOS"
  [[ "$(xcrun simctl list devices | grep "$SIM" || true)" == *Booted* ]] || SIM_BOOTED_HERE=1
fi
if [[ $DROID == 1 ]]; then
  [[ -n "$ANDROID" || -n "$AVD" ]] || die "--android <adb serial> or --avd <name> is needed for Android"
fi

status=0
VARIANTS=(css tailwind)
[[ "$VARIANT" == both ]] || VARIANTS=("$VARIANT")
for variant in "${VARIANTS[@]}"; do
  plugin="$MAIN/bundler"
  say ""
  if [[ $variant == tailwind ]]; then
    step "Tailwind: $TAILWIND and tailwindcss@$TAILWIND_VERSION"
    plugin="$TAILWIND/bundler"
    say "With Tailwind CSS:"
    say ""
    say '```sh'
    run add-tailwind "${ADD_EXACT[@]}" "$TAILWIND" "tailwindcss@$TAILWIND_VERSION"
    say '```'
    say ""
    [[ "$(installed "$TAILWIND")" == "$VERSION" ]] || die "a command without a version installed $TAILWIND $(installed "$TAILWIND"), not $VERSION"
    [[ "$(installed tailwindcss)" == 4.* ]] || die "the app has tailwindcss $(installed tailwindcss), expected 4.x ($TAILWIND_VERSION)"
  fi
  step "$variant: the app's own files"
  say "\`app.json\` gets the layout engine and the bundler plugin:"
  say ""
  say '```json'
  say "\"modules\": [\"Modules/*\", \"node_modules/$MAIN\"],"
  say "\"layoutEngine\": \"$LAYOUT\","
  say "\"bundler\": { \"plugins\": [\"$plugin\"] }"
  say '```'
  configure "$LAYOUT" "$plugin"
  # All fixture edges are whole points on iOS. Android may have a fractional display scale.
  sed 's/__DPI__/160/' "$ROOT/scripts/clean-install/frames.ts" > "$APP/frames.ts"
  for file in src/App.tsx src/app.css clean.harness.tsx; do
    sed -e "s#__MAIN__#$MAIN#g" -e "s#__TAILWIND__#$TAILWIND#g" "$ROOT/scripts/clean-install/$variant/$file" > "$APP/$file"
  done
  say ""
  say '```sh'
  step "$variant: nitro-ui prepare"
  run "prepare-$variant" "${NITRO_CLI[@]}" prepare
  grep -q "resolved framework sources and" "$LOG/prepare-$variant.log" || die "nitro-ui prepare did not finish: $(tail -3 "$LOG/prepare-$variant.log")"
  # Compare canonical paths: an isolated install can link inside node_modules.
  (cd "$APP" && author node - "$MAIN" <<'NODE'
const assert = require('node:assert/strict')
const { existsSync, readFileSync, realpathSync } = require('node:fs')
const { join, sep } = require('node:path')
const main = process.argv[2]
for (const old of ['@nucss/core', '@nucss/layout']) {
  assert(!existsSync(join('node_modules', old)), 'unexpected old dependency ' + old)
}
const pkg = realpathSync(join('node_modules', main))
assert(pkg.startsWith(realpathSync('node_modules') + sep), 'package resolves outside the app')
const provider = join(pkg, 'layout')
assert.equal(require.resolve(main + '/layout/package.json'), join(provider, 'package.json'))
assert.equal(require.resolve(main + '/base.css'), join(pkg, 'base.css'))
assert.equal(realpathSync('.nitro/native/layout-provider/Sources'), join(provider, 'Sources'))
const swift = readFileSync('.nitro/app/Package.swift', 'utf8')
for (const product of ['NitroCss', 'NitroLayoutProvider']) {
  assert.equal(swift.split(`.product(name: "${product}"`).length - 1, 1, `expected exactly one ${product} product`)
}
const config = readFileSync('.nitro/android/config.cmake', 'utf8')
assert(config.split('\n').includes(`set(NITRO_UI_LAYOUT_PROVIDER "${provider}")`), 'wrong Android layout provider')
const modules = readFileSync('.nitro/android/modules.cmake', 'utf8')
assert.equal(modules.split('add_library(NitroCss STATIC)').length - 1, 1, 'expected exactly one NitroCss registration')
NODE
  )
  step "$variant: type check and JS bundles"
  run "typecheck-$variant" "${TYPECHECK[@]}"
  for platform in ios android; do
    bundle="$WORK/$variant-$platform.js"
    assets=(--asset-catalog "$WORK/$variant.xcassets")
    if [[ "$platform" == android ]]; then assets=(--android-assets-dir "$WORK/$variant-android-assets"); fi
    run "bundle-$variant-$platform" "${NITRO_CLI[@]}" bundle --platform "$platform" --output "$bundle" "${assets[@]}"
    [[ -s "$bundle" ]] || die "$variant: empty $platform bundle"
  done
  if [[ $IOS == 1 ]]; then
    step "$variant, iOS: build for the simulator (Debug) and run the app's test"
    run "test-ios-$variant" "${NITRO_CLI[@]}" test --platform ios --device "$SIM"
    grep -E "Tests +[0-9]+ passed" "$LOG/test-ios-$variant.log" || { tail -30 "$LOG/test-ios-$variant.log"; status=1; }
  fi
  if [[ $DROID == 1 ]]; then
    android_device
    step "$variant, Android: build (Debug) and run the app's test"
    dpi="$("$ANDROID_SDK/platform-tools/adb" -s "$ANDROID" shell wm density | tr -d '\r' | awk '/^(Physical|Override) density:/ {value=$NF} END {print value}')"
    [[ "$dpi" =~ ^[1-9][0-9]*$ ]] || die "cannot read the display density of $ANDROID"
    sed "s/__DPI__/$dpi/" "$ROOT/scripts/clean-install/frames.ts" > "$APP/frames.ts"
    run "test-android-$variant" "${NITRO_CLI[@]}" test --platform android --device "$ANDROID"
    grep -E "Tests +[0-9]+ passed" "$LOG/test-android-$variant.log" || { tail -30 "$LOG/test-android-$variant.log"; status=1; }
  fi
  say '```'
done

# --- Release --------------------------------------------------------------------------------------------------------
if [[ $RELEASE == 1 ]]; then
  say ""
  say "Release builds:"
  say ""
  say '```sh'
  if [[ $IOS == 1 ]]; then
    step "iOS: Release build, installed and launched"
    run release-ios "${NITRO_CLI[@]}" ios --release --device "$SIM"
    sleep 8
    # (Listed first, then searched: under pipefail a search that stops at its first match fails the pipe.)
    running="$(xcrun simctl spawn "$SIM" launchctl list 2>/dev/null || true)"
    if grep -q "UIKitApplication:$APP_ID" <<<"$running"; then echo "clean-install: the Release app is running on the simulator"; else echo "clean-install: the Release app is not running on the simulator"; status=1; fi
  fi
  if [[ $DROID == 1 ]]; then
    android_device
    step "Android: Release build, installed and launched"
    run release-android "${NITRO_CLI[@]}" android --release --device "$ANDROID"
    sleep 8
    if [[ -n "$("$ANDROID_SDK/platform-tools/adb" -s "$ANDROID" shell pidof "$APP_ID" | tr -d '\r')" ]]; then echo "clean-install: the Release app is running on $ANDROID"; else echo "clean-install: the Release app is not running on $ANDROID"; status=1; fi
  fi
  say '```'
fi
if [[ $IOS == 1 && $GENERIC == 1 ]]; then
  step "iOS: build for any simulator"
  run build-ios-generic "${NITRO_CLI[@]}" ios --build-only
fi
echo
summary="$PM, NitroUI $NITRO_VERSION from $NITRO, ours $VERSION from $FROM, variant $VARIANT, platform $PLATFORM"
[[ $PLATFORM == none ]] || { [[ $RELEASE == 1 ]] && summary+=", Debug and Release" || summary+=", Debug"; }
[[ $MISTAKES == 0 ]] || summary+=", mistakes"
if [[ $status == 0 ]]; then echo "clean-install: PASS ($summary)"; else echo "clean-install: FAIL ($summary)"; fi
[[ $KEEP == 1 ]] && cat "$COMMANDS"
exit "$status"
