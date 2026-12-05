#!/usr/bin/env bash
# The clean install proof: a new NitroUI app, made and built the way an author does it, gets CSS from our npm
# tarballs alone — no Rust, no cmake, no symlinks, no checkout of NitroUI or of this repository on its path.
#
#   scripts/clean-install.sh [--pm bun|npm] [--nitro pin|npm] [--platform ios|android|both|none]
#                            [--sim <simulator UDID>] [--android <adb serial> | --avd <AVD name>]
#                            [--tarballs <dir>] [--nitro-tarballs <dir>] [--work <dir>] [--keep] [--generic-ios]
#
#   --pm              the package manager the app is installed with (default bun; NitroUI's own CLI always runs in Bun)
#   --nitro pin       NitroUI's packages packed from scripts/nitro-pin (scripts/clean-install/nitro-pack.sh): today's
#                     way, because no NitroUI release on npm has `bundler.plugins` (#927) yet
#   --nitro npm       NitroUI from npm: the one switch for the day its release has what we use
#   --platform        what is built and tested (default both); `none` stops after install, prepare and the type check
#   --avd             an Android virtual device the script boots without a window for the Android part and shuts
#                     down at the end (instead of --android, a device or emulator that is already running). The
#                     simulator of --sim is shut down at the end too if the script's test booted it
#   --tarballs        our three tarballs, packed with `scripts/release/pack.sh --publishable` (default: packed now,
#                     every binary built from scratch on this commit)
#   --nitro-tarballs  NitroUI's tarballs from an earlier nitro-pack.sh (default: packed now from third_party/nitro-ui)
#   --work            the folder everything happens in (default: a new one under $TMPDIR); must be outside every
#                     git checkout. Removed at the end unless --keep
#   --generic-ios     also builds for "Any iOS Simulator" (`nitro-ui ios --build-only`), which needs the engine's
#                     universal simulator slice
#
# How the packages reach the app: a registry on localhost (verdaccio, in .tools/js-tools) that holds NitroUI's
# tarballs and ours and proxies everything else to npm. A name it holds is never looked up on npm, so the install
# cannot take npm's NitroUI 0.3.0 or our `0.0.0` placeholders there. The author's commands are then the real
# ones, with the registry's URL as the only addition; they are written to <work>/COMMANDS.md.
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
PM=bun NITRO=pin PLATFORM=both SIM="" ANDROID="" AVD="" OURS="" NITRO_TARBALLS="" WORK="" KEEP=0 GENERIC=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --pm) PM="$2"; shift ;;
    --nitro) NITRO="$2"; shift ;;
    --platform) PLATFORM="$2"; shift ;;
    --sim) SIM="$2"; shift ;;
    --android) ANDROID="$2"; shift ;;
    --avd) AVD="$2"; shift ;;
    --tarballs) OURS="$2"; shift ;;
    --nitro-tarballs) NITRO_TARBALLS="$2"; shift ;;
    --work) WORK="$2"; shift ;;
    --keep) KEEP=1 ;;
    --generic-ios) GENERIC=1 ;;
    -h|--help) sed -n '2,36p' "$0"; exit 0 ;;
    *) echo "clean-install: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
case "$PM" in bun|npm) ;; *) echo "clean-install: --pm bun or npm" >&2; exit 2 ;; esac
case "$NITRO" in pin|npm) ;; *) echo "clean-install: --nitro pin or npm" >&2; exit 2 ;; esac
case "$PLATFORM" in ios|android|both|none) ;; *) echo "clean-install: --platform ios, android, both or none" >&2; exit 2 ;; esac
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

# --- the builder's side: tarballs -----------------------------------------------------------------------------------
if [[ -z "$OURS" ]]; then
  step "our tarballs, every binary from scratch"
  NUC_IOS_SIM_X86_64="${NUC_IOS_SIM_X86_64:-$GENERIC}" scripts/release/pack.sh --publishable --out "$WORK/ours" > "$LOG/pack.log" 2>&1 || { tail -20 "$LOG/pack.log"; die "pack failed"; }
  OURS="$WORK/ours"
fi
OURS="$(cd "$OURS" && pwd -P)"
[[ -f "$OURS/sizes.json" ]] || die "$OURS has no sizes.json (scripts/release/pack.sh --publishable --out $OURS)"
read_size() { bun -e "const s = await Bun.file('$OURS/sizes.json').json(); console.log(s.$1.$2)"; }
LAYOUT="$(read_size layout name)" MAIN="$(read_size main name)" TAILWIND="$(read_size tailwind name)" VERSION="$(read_size main version)"
TAILWIND_VERSION="$(tar -xzOf "$OURS/$(read_size tailwind archive)" package/package.json | bun -e 'console.log(JSON.parse(await Bun.stdin.text()).peerDependencies.tailwindcss)')"
echo "clean-install: $MAIN, $LAYOUT, $TAILWIND at $VERSION ($(cat "$OURS/COMMIT" 2>/dev/null || echo 'commit unknown')); Tailwind $TAILWIND_VERSION"

NITRO_VERSION=""
if [[ "$NITRO" == pin ]]; then
  if [[ -z "$NITRO_TARBALLS" ]]; then
    step "NitroUI's tarballs from the pin"
    scripts/clean-install/nitro-pack.sh "$WORK/nitro" > "$LOG/nitro-pack.log" 2>&1 || { tail -20 "$LOG/nitro-pack.log"; die "packing NitroUI failed"; }
    NITRO_TARBALLS="$WORK/nitro"
  fi
  NITRO_TARBALLS="$(cd "$NITRO_TARBALLS" && pwd -P)"
  NITRO_VERSION="$(cat "$NITRO_TARBALLS/NITRO-VERSION")"
  echo "clean-install: NitroUI $(cut -c1-12 "$NITRO_TARBALLS/NITRO-COMMIT") as $NITRO_VERSION"
fi

# --- the registry ---------------------------------------------------------------------------------------------------
step "a registry on localhost"
tarballs=("$OURS"/*.tgz)
[[ "$NITRO" == pin ]] && tarballs+=("$NITRO_TARBALLS"/*.tgz)
source scripts/clean-install/registry.sh
registry_start "$WORK/registry" "${tarballs[@]}" || die "the local registry failed (see $WORK/registry)"
echo "clean-install: ${#tarballs[@]} packages in $REGISTRY"

# --- the author's side ----------------------------------------------------------------------------------------------
# A PATH with the tools an author of a NitroUI app has (Bun, Node with npm) and the system's own.
mkdir -p "$WORK/bin"
for tool in bun bunx node npm npx; do
  found="$(command -v "$tool" || true)"
  [[ -n "$found" ]] || die "$tool is not installed"
  ln -sf "$found" "$WORK/bin/$tool"
done
AUTHOR_PATH="$WORK/bin:/usr/bin:/bin:/usr/sbin:/sbin"
ANDROID_SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
JAVA=""
if [[ "$PLATFORM" == android || "$PLATFORM" == both ]]; then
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
    npm_config_registry="$REGISTRY/" BUN_CONFIG_REGISTRY="$REGISTRY/" CI=true "$@"
}
for tool in cargo rustc rustup cmake ninja; do
  if author /bin/sh -c "command -v $tool" >/dev/null 2>&1; then die "$tool is on the author's PATH: the proof would not show that it isn't needed"; fi
done
# (JAVA_HOME may be the JDK in the project's tools folder: a JDK 17 is the author's own tool, wherever it is.)
if author /usr/bin/env | grep -v '^JAVA_HOME=' | grep -F "$ROOT" >/dev/null; then die "the author's environment names this repository"; fi

APP_NAME=NucClean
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
create_version="${NITRO_VERSION:-latest}"
step "a new app (create-nitro-ui@$create_version)"
say "# The clean install, as run $(date -u +%Y-%m-%dT%H:%MZ) with $PM"
say ""
say '```sh'
say "bunx create-nitro-ui@$create_version $APP_NAME --no-install"
(cd "$WORK" && author bunx "create-nitro-ui@$create_version" "$APP_NAME" --no-install) > "$LOG/create.log" 2>&1 || { tail -20 "$LOG/create.log"; die "create-nitro-ui failed"; }
say "cd $APP_NAME"
printf 'registry=%s/\n' "$REGISTRY" > "$APP/.npmrc"

step "install with $PM"
if [[ "$PM" == bun ]]; then
  run install bun install
  run add bun add "$MAIN@$VERSION" "$TAILWIND@$VERSION" "tailwindcss@$TAILWIND_VERSION"
  NITRO_CLI=(bun run nitro-ui)
  TYPECHECK=(bun run typecheck)
else
  run install npm install
  # --save-exact: npm would write ^ ranges, and a later update of tailwindcss alone would leave the version the
  # Tailwind package is built for.
  run add npm install --save-exact "$MAIN@$VERSION" "$TAILWIND@$VERSION" "tailwindcss@$TAILWIND_VERSION"
  NITRO_CLI=(npx nitro-ui)
  TYPECHECK=(npm run typecheck)
fi
say '```'
# Nothing in the app is a link out of it, and our packages are the tarballs' files.
links="$(find "$APP/node_modules" -maxdepth 2 -type l -lname '/*' ! -lname "$APP/*" 2>/dev/null | head -5)"
[[ -z "$links" ]] || die "the app's node_modules has links out of the app: $links"
for name in "$MAIN" "$TAILWIND"; do
  [[ -f "$APP/node_modules/$name/package.json" ]] || die "$name is not in the app's node_modules"
done
[[ -f "$APP/node_modules/$MAIN/bundler/nuc_css.wasm" ]] || die "the installed $MAIN has no compiler"

step "the app's own files"
say ""
say "\`app.json\` gets the layout engine and the bundler plugin:"
say ""
say '```json'
say "\"layoutEngine\": \"$LAYOUT\","
say "\"bundler\": { \"plugins\": [\"$TAILWIND/bundler\"] }"
say '```'
(cd "$APP" && author bun -e "
const config = await Bun.file('app.json').json()
config.layoutEngine = '$LAYOUT'
config.bundler = { plugins: ['$TAILWIND/bundler'] }
await Bun.write('app.json', JSON.stringify(config, undefined, 2) + '\n')
")
for file in src/App.tsx src/app.css clean.harness.tsx; do
  sed -e "s#__MAIN__#$MAIN#g" -e "s#__TAILWIND__#$TAILWIND#g" "$ROOT/scripts/clean-install/app/$file" > "$APP/$file"
done
say ""
say '```sh'
step "nitro-ui prepare"
run prepare "${NITRO_CLI[@]}" prepare
grep -q "resolved framework sources and" "$LOG/prepare.log" || die "nitro-ui prepare did not finish: $(tail -3 "$LOG/prepare.log")"
# The provider NitroUI linked is ours, from the app's own node_modules.
provider="$(cd "$APP/.nitro/native/layout-provider" 2>/dev/null && ls -la | grep -c "$APP/node_modules" || true)"
[[ "${provider:-0}" -gt 0 ]] || die "NitroUI's layout provider is not the installed $LAYOUT"
step "type check"
run typecheck "${TYPECHECK[@]}"

status=0
if [[ "$PLATFORM" == ios || "$PLATFORM" == both ]]; then
  [[ -n "$SIM" ]] || die "--sim <simulator UDID> is needed for iOS"
  xcrun simctl list devices | grep "$SIM" | grep -q Booted || SIM_BOOTED_HERE=1
  step "iOS: build for the simulator and run the app's test"
  run test-ios "${NITRO_CLI[@]}" test --platform ios --device "$SIM"
  grep -E "Tests +[0-9]+ passed" "$LOG/test-ios.log" || { tail -30 "$LOG/test-ios.log"; status=1; }
  if [[ $GENERIC == 1 ]]; then
    step "iOS: build for any simulator"
    run build-ios-generic "${NITRO_CLI[@]}" ios --build-only
  fi
fi
if [[ "$PLATFORM" == android || "$PLATFORM" == both ]]; then
  if [[ -n "$AVD" ]]; then
    step "Android: booting the virtual device $AVD"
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
  fi
  [[ -n "$ANDROID" ]] || die "--android <adb serial> or --avd <name> is needed for Android"
  step "Android: build and run the app's test"
  run test-android "${NITRO_CLI[@]}" test --platform android --device "$ANDROID"
  grep -E "Tests +[0-9]+ passed" "$LOG/test-android.log" || { tail -30 "$LOG/test-android.log"; status=1; }
fi
say '```'
echo
if [[ $status == 0 ]]; then echo "clean-install: PASS ($PM, NitroUI from ${NITRO}, platform $PLATFORM)"; else echo "clean-install: FAIL"; fi
[[ $KEEP == 1 ]] && cat "$COMMANDS"
exit "$status"
