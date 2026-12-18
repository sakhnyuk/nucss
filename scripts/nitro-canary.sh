#!/usr/bin/env bash
# Builds nucss against another NitroUI commit and runs the harnesses, without touching this checkout, its
# third_party/nitro-ui or the pin (scripts/nitro-pin). Run by hand before moving the pin (docs/internals/NITRO-UI.md).
#
#   scripts/nitro-canary.sh [--keep] [--android] [--sim <simulator UDID>] [ref]
#
# ref: a NitroUI commit-ish, default origin/main (fetched first). Everything happens under
# $NITRO_CANARY_DIR (default ${TMPDIR:-/tmp}/nitro-canary-<sha>): a git worktree of this repository at HEAD (the
# committed state: uncommitted changes are not tested), inside it NitroUI at the ref (scripts/nitro-checkout.sh),
# its own target/ (CARGO_TARGET_DIR), and the bench app's own build folders. The directory is removed at the end unless --keep;
# the logs stay in $NITRO_CANARY_LOGS (default ${TMPDIR:-/tmp}/nitro-canary-logs-<sha>).
#
# Rows:
#   checkout  NitroUI at the ref, submodules, bun install
#   apps      the bench app (bench/, flavor css) and the showcase app (showcase/, whose sources the bench app's kit
#             flavor and tests import) set up against the ref's NitroUI (scripts/bench-setup.sh,
#             scripts/showcase-setup.sh: links, `nitro-ui prepare`)
#   contract  the layout provider contract (packages/nitro-ui-layout/include) is the pin's, byte for byte
#   types     packages/nitro-ui, its bundler plugin, the bench app and the showcase app type-check against the ref's
#             NitroUI; so does the list of NitroUI's props by name (packages/nitro-ui/test/props.ts), which a prop NitroUI
#             added or removed fails
#   rust      cargo test --workspace (does not depend on NitroUI: a sanity row)
#   m1        the M1 harness (conformance/compare.ts) against the ref's Yoga and Starlight; with a baseline from the
#             pin (this checkout's conformance/build/results, made on the pin) every provider's frames must equal it
#   chrome    the Chrome harness (conformance/css): no scenario may differ or fail
#   package   the package's own JavaScript tests (packages/nitro-ui/test) against the ref's renderer: props and
#             attributes through NitroUI's host config, with the native layer stubbed
#   plugin    the CSS bundler plugin's tests (packages/nitro-ui/bundler/test) against the ref's bundler and the
#             Rolldown it pins: full builds through NitroUI's bundle(), hot updates through Rolldown's dev engine
#             with NitroUI's HMR client; builds the compiler's WebAssembly module first
#   tailwind  @nucss/tailwind's tests (packages/tailwind/test) against the ref's bundler: Tailwind's
#             compiler in front of ours in full builds and under the dev engine (a class added in a source file).
#             Tailwind is the version the package's bun.lock pins, installed by scripts/link-package-deps.sh
#   ios       the engine XCFramework and the bench app built for a simulator (Debug); with --sim, else the first
#             available iPhone simulator
#   android   (--android) the engine for arm64-v8a and the bench app's debug APK
# A failed row skips the rows that need it. Exit code: 0 when every row that ran passed, 1 otherwise.
#
# On a shared machine where measurements need it quiet, $NITRO_CANARY_WAIT_FILE names a lock file: before the
# checkout and before every row that builds or runs a harness the canary waits while that file exists.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
KEEP=0 ANDROID=0 SIM=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --keep) KEEP=1 ;;
    --android) ANDROID=1 ;;
    --sim) SIM="$2"; shift ;;
    -h|--help) sed -n '2,39p' "$0"; exit 0 ;;
    *) break ;;
  esac
  shift
done
REF="${1:-origin/main}"
PIN="$(grep -v '^#' scripts/nitro-pin | head -1 | tr -d '[:space:]')"

if [[ -n "${NITRO_UI_CLONE:-}" ]]; then
  CLONE_GIT="$(git -C "$NITRO_UI_CLONE" rev-parse --path-format=absolute --git-common-dir)"
elif [[ -e third_party/nitro-ui/.git ]]; then
  CLONE_GIT="$(git -C third_party/nitro-ui rev-parse --path-format=absolute --git-common-dir)"
else
  echo "nitro-canary: no NitroUI clone (third_party/nitro-ui or \$NITRO_UI_CLONE); run scripts/nitro-checkout.sh first" >&2
  exit 2
fi
git --git-dir="$CLONE_GIT" fetch --quiet --tags origin || echo "nitro-canary: fetch failed, using what the clone has" >&2
SHA="$(git --git-dir="$CLONE_GIT" rev-parse --verify --quiet "$REF^{commit}")" || { echo "nitro-canary: unknown ref $REF" >&2; exit 2; }

WORK="${NITRO_CANARY_DIR:-${TMPDIR:-/tmp}/nitro-canary-${SHA:0:12}}"
WORK="${WORK%/}"
[[ -e "$WORK" ]] && { echo "nitro-canary: $WORK exists; remove it or set NITRO_CANARY_DIR" >&2; exit 2; }
mkdir -p "$WORK"
LOGS="${NITRO_CANARY_LOGS:-${TMPDIR:-/tmp}/nitro-canary-logs-${SHA:0:12}}"
rm -rf "$LOGS"
mkdir -p "$LOGS"
COPY="$WORK/nucss"
NITRO="$COPY/third_party/nitro-ui"
[[ -z "$(git status --porcelain --untracked-files=no)" ]] || echo "nitro-canary: this checkout has uncommitted changes; the canary tests HEAD $(git rev-parse --short HEAD)" >&2

cleanup() {
  if [[ $KEEP == 1 ]]; then echo "kept: $WORK"; return; fi
  [[ -e "$NITRO/.git" ]] && git --git-dir="$CLONE_GIT" worktree remove --force "$NITRO" 2>/dev/null
  [[ -e "$COPY/.git" ]] && git worktree remove --force "$COPY" 2>/dev/null
  rm -rf "$WORK"
  git --git-dir="$CLONE_GIT" worktree prune
  git worktree prune
}
trap 'cleanup; exit 130' INT TERM

ROWS=()
FAILED=0
row() { # name status detail
  ROWS+=("$(printf '%-9s %-7s %s' "$1" "$2" "$3")")
  [[ "$2" == FAIL ]] && FAILED=1
  echo "nitro-canary: $1 $2 $3"
}
ok() { [[ "$(status_of "$1")" == pass ]]; }
quiet() { # waits while $NITRO_CANARY_WAIT_FILE exists
  [[ -n "${NITRO_CANARY_WAIT_FILE:-}" ]] || return 0
  local said=0
  while [[ -e "$NITRO_CANARY_WAIT_FILE" ]]; do
    [[ $said == 1 ]] || { echo "nitro-canary: waiting while $NITRO_CANARY_WAIT_FILE exists"; said=1; }
    sleep 15
  done
}
status_of() { local r; for r in "${ROWS[@]}"; do [[ "${r%% *}" == "$1" ]] && { echo "$r" | awk '{print $2}'; return; }; done; echo none; }

echo "nitro-canary: NitroUI $REF = $SHA, pin $PIN, nucss HEAD $(git rev-parse --short HEAD), work in $WORK"
HEAD_SHA="$(git rev-parse --short HEAD)"
git worktree add --quiet --detach "$COPY" "$HEAD_SHA"
source scripts/tools-dir.sh
[[ -e "$NUC_TOOLS" ]] && ln -s "$(cd "$NUC_TOOLS" && pwd -P)" "$COPY/.tools"
# The copy's own target/: build-engine.sh and conformance/build-providers.sh read <repo>/target, not
# $CARGO_TARGET_DIR, and this keeps the canary's build apart from this checkout's.
export CARGO_TARGET_DIR="$COPY/target"
[[ -d "$COPY/.tools/venv/bin" ]] && export PATH="$COPY/.tools/venv/bin:$PATH"

# checkout
quiet
if NITRO_UI_CLONE="$(dirname "$CLONE_GIT")" "$COPY/scripts/nitro-checkout.sh" "$SHA" > "$LOGS/checkout.log" 2>&1; then
  row checkout pass "${SHA:0:12}"
else
  row checkout FAIL "see $LOGS/checkout.log: $(tail -1 "$LOGS/checkout.log")"
fi

# apps
quiet
if ok checkout; then
  if "$COPY/scripts/bench-setup.sh" > "$LOGS/apps.log" 2>&1 &&
     "$COPY/scripts/showcase-setup.sh" >> "$LOGS/apps.log" 2>&1; then
    row apps pass "bench (flavor css) and showcase"
  else
    row apps FAIL "see $LOGS/apps.log: $(tail -1 "$LOGS/apps.log")"
  fi
else
  row apps skipped "needs checkout"
fi

# contract
if git --git-dir="$CLONE_GIT" diff --quiet "$PIN" "$SHA" -- packages/nitro-ui-layout/include; then
  row contract pass "Layout.h as in the pin"
else
  row contract FAIL "$(git --git-dir="$CLONE_GIT" diff --stat "$PIN" "$SHA" -- packages/nitro-ui-layout/include | tail -1)"
fi

# types
quiet
if ok apps; then
  TSC="$NITRO/node_modules/.bin/tsc"
  if "$TSC" -p "$COPY/packages/nitro-ui" --noEmit > "$LOGS/types.log" 2>&1 &&
     "$TSC" -p "$COPY/packages/nitro-ui/test" --noEmit >> "$LOGS/types.log" 2>&1 &&
     "$TSC" -p "$COPY/packages/nitro-ui/bundler" --noEmit >> "$LOGS/types.log" 2>&1 &&
     (cd "$COPY/bench" && "$TSC" -p . --noEmit) >> "$LOGS/types.log" 2>&1 &&
     (cd "$COPY/showcase" && "$TSC" -p . --noEmit) >> "$LOGS/types.log" 2>&1; then
    row types pass "package, plugin, bench app and showcase app"
  else
    row types FAIL "$(grep -c 'error TS' "$LOGS/types.log") errors, see $LOGS/types.log"
  fi
else
  row types skipped "needs apps"
fi

# rust
quiet
if (cd "$COPY" && cargo test --workspace) > "$LOGS/rust.log" 2>&1; then
  row rust pass "$(grep -E '^test result' "$LOGS/rust.log" | awk '{p+=$4} END {print p " passed"}')"
else
  row rust FAIL "$(grep -E '^test result' "$LOGS/rust.log" | awk '{f+=$6} END {print f " failed"}'), see $LOGS/rust.log"
fi

# m1
quiet
if ok checkout; then
  if (cd "$COPY" && conformance/build-providers.sh && cd conformance && bun compare.ts) > "$LOGS/m1.log" 2>&1; then
    SUMMARY="$(grep -E '^(yoga|starlight) vs css:' "$LOGS/m1.log" | sed -E 's/: ([0-9]+) identical.*\(of ([0-9]+)\)/ \1\/\2/' | paste -sd, -)"
    BASE="$ROOT/conformance/build/results"
    BASE_COMMIT="$(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['nitroCommit'])" "$BASE/yoga@1.json" 2>/dev/null)"
    if [[ "$BASE_COMMIT" == "$PIN"* || "$PIN" == "$BASE_COMMIT"* ]] && [[ -n "$BASE_COMMIT" ]]; then
      DIFF="$(python3 - "$BASE" "$COPY/conformance/build/results" <<'PY'
import json, sys, os
base, new = sys.argv[1], sys.argv[2]
out = []
for name in sorted(os.listdir(new)):
    if not name.endswith('.json') or not os.path.exists(os.path.join(base, name)):
        continue
    a = json.load(open(os.path.join(base, name)))['scenarios']
    b = json.load(open(os.path.join(new, name)))['scenarios']
    if json.dumps(a, sort_keys=True) != json.dumps(b, sort_keys=True):
        out.append(name[:-5])
print(' '.join(out))
PY
)"
      if [[ -z "$DIFF" ]]; then row m1 pass "$SUMMARY; frames equal to the pin's"
      else row m1 FAIL "$SUMMARY; frames differ from the pin's: $DIFF"; fi
    else
      row m1 pass "$SUMMARY; no baseline from the pin to compare frames with"
    fi
  else
    row m1 FAIL "see $LOGS/m1.log"
  fi
else
  row m1 skipped "needs checkout"
fi

# chrome
quiet
# The harness compiles its scenarios with target/debug/nuc-css and reads the paint order and hit targets from
# target/debug/nuc-paint-dump (conformance/css/README.md).
if (cd "$COPY" && cargo build -q -p nuc-css -p nuc-paint-dump && cd conformance/css && bun compare.ts) > "$LOGS/chrome.log" 2>&1; then
  LINE="$(grep -E '^[0-9]+ scenarios:' "$LOGS/chrome.log")"
  if echo "$LINE" | grep -qE ' 0 differ, 0 do not compile, 0 errors'; then row chrome pass "$LINE"
  else row chrome FAIL "$LINE"; fi
else
  row chrome FAIL "see $LOGS/chrome.log"
fi

# package
quiet
if ok checkout; then
  if (cd "$COPY/packages/nitro-ui" && bun test ./test/) > "$LOGS/package.log" 2>&1; then
    row package pass "$(grep -E '^ *[0-9]+ pass' "$LOGS/package.log" | tr -s ' ' | sed 's/^ //')"
  else
    row package FAIL "$(grep -E '^ *[0-9]+ (fail|error)' "$LOGS/package.log" | tr -s ' ' | sed 's/^ //' | paste -sd, -), see $LOGS/package.log"
  fi
else
  row package skipped "needs checkout"
fi

# plugin
quiet
if ok checkout; then
  if (cd "$COPY" && scripts/build-compiler-wasm.sh && cargo build -q -p nuc-css &&
      cd packages/nitro-ui/bundler && bun test test/) > "$LOGS/plugin.log" 2>&1; then
    row plugin pass "$(grep -E '^ *[0-9]+ pass' "$LOGS/plugin.log" | tr -s ' ' | sed 's/^ //')"
  else
    row plugin FAIL "$(grep -E '^ *[0-9]+ fail' "$LOGS/plugin.log" | tr -s ' ' | sed 's/^ //'), see $LOGS/plugin.log"
  fi
else
  row plugin skipped "needs checkout"
fi

# tailwind
quiet
if ok plugin; then
  if (cd "$COPY/packages/tailwind" && bun test test/) > "$LOGS/tailwind.log" 2>&1; then
    row tailwind pass "$(grep -E '^ *[0-9]+ pass' "$LOGS/tailwind.log" | tr -s ' ' | sed 's/^ //')"
  else
    row tailwind FAIL "$(grep -E '^ *[0-9]+ fail' "$LOGS/tailwind.log" | tr -s ' ' | sed 's/^ //'), see $LOGS/tailwind.log"
  fi
else
  row tailwind skipped "needs the plugin's row"
fi

# ios
quiet
if ok apps; then
  if [[ -z "$SIM" ]]; then
    SIM="$(xcrun simctl list devices available | grep -m1 -E '^\s+iPhone' | grep -oE '[0-9A-F-]{36}')"
  fi
  if [[ -z "$SIM" ]]; then
    row ios skipped "no simulator"
  elif (cd "$COPY" && scripts/build-engine.sh && cd "$COPY/bench" &&
        ./node_modules/.bin/nitro-ui ios --build-only --device "$SIM") > "$LOGS/ios.log" 2>&1; then
    row ios pass "Debug, simulator $SIM"
  else
    row ios FAIL "$(grep -m1 -E 'error:|BUILD FAILED' "$LOGS/ios.log"), see $LOGS/ios.log"
  fi
else
  row ios skipped "needs apps"
fi

# android
quiet
if [[ $ANDROID == 1 ]]; then
  if ok apps; then
    if (cd "$COPY" && source scripts/android-env.sh && scripts/build-engine-android.sh &&
        cd "$COPY/bench" && ./node_modules/.bin/nitro-ui android --build-only --abi arm64-v8a) > "$LOGS/android.log" 2>&1; then
      row android pass "debug APK, arm64-v8a"
    else
      row android FAIL "$(grep -m1 -E 'error:|FAILURE' "$LOGS/android.log"), see $LOGS/android.log"
    fi
  else
    row android skipped "needs apps"
  fi
fi

echo
echo "NitroUI $REF ${SHA:0:12} against nucss $HEAD_SHA (pin ${PIN:0:12})"
printf '%s\n' "${ROWS[@]}"
echo "logs: $LOGS"
cleanup
exit $FAILED
