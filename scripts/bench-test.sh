#!/usr/bin/env bash
# The bench app's tests (bench/harness, NitroUI's test harness, docs/internals/BENCH.md): built as a Debug app of the `css`
# flavor and run on a simulator or an Android device / emulator.
#
#   scripts/bench-test.sh ios <simulator UDID> [--kit] [file regex …] [-- nitro-ui test options]
#   scripts/bench-test.sh android <adb serial> [--kit] [file regex …] [-- nitro-ui test options]
#
# `--kit` runs the other suite, bench/harness/kit: the showcase's kit and Docs examples read back from the views, with
# the showcase's stylesheet (bench/src/kit.css) instead of the probe stylesheets — so in a run of its own, with the app
# switched to the flavor `kit` for it (its bundler plugins) and back to `css` after. It needs scripts/showcase-setup.sh
# (the showcase's npm packages, which its sources import). Rebuild when switching flavors, even in Debug.
# A css build lacks the SVG masks the kit entry packages as native resources.
#
# A regex keeps the main suite's files (bench/harness/*.harness.tsx) whose file name matches it (`sticky`, `^paint`);
# none: every file. Options after `--` go to `nitro-ui test` as they are (`--skip-build`, `-t <test name regex>`).
# Needs scripts/bench-setup.sh (flavor css), the engine for the platform (scripts/build-engine.sh /
# build-engine-android.sh) and the CSS compiler (scripts/build-compiler-wasm.sh). The Tailwind case data
# (bench/harness/gen) is written first when nuc-bench's export left its record (conformance/bench/app-scenarios.ts).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
PLATFORM="${1:?ios or android}"
DEVICE="${2:?a simulator UDID or an adb serial}"
shift 2
regexes=()
options=()
KIT=0
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -- ]]; then shift; options=("$@"); break; fi
  if [[ "$1" == --kit ]]; then KIT=1; shift; continue; fi
  regexes+=("$1")
  shift
done
SUITE=bench/harness
[[ $KIT == 1 ]] && SUITE=bench/harness/kit
source scripts/tools-dir.sh
[[ "$PLATFORM" == android ]] && source scripts/android-env.sh >/dev/null
[[ "$(bun -e 'console.log(require("./bench/app.json").layoutEngine ?? "")' 2>/dev/null)" == @nucss/nitro-ui/layout ]] \
  || { echo "bench-test: bench/ is not set up as the css flavor; run scripts/bench-setup.sh" >&2; exit 2; }
if [[ $KIT == 1 ]]; then
  [[ -d showcase/node_modules/tw-animate-css ]] || { echo "bench-test: --kit needs scripts/showcase-setup.sh" >&2; exit 2; }
  scripts/bench-setup.sh --flavor kit --no-prepare >/dev/null
  trap '"$ROOT/scripts/bench-setup.sh" --no-prepare >/dev/null' EXIT
fi
if [[ -f conformance/bench/build/tailwind-record.json ]]; then
  cargo build -q -p nuc-css
  bun conformance/bench/app-scenarios.ts >/dev/null
fi
# The files to run: the suite's (bench/harness/*.harness.tsx, or bench/harness/kit/*), those whose name matches a regex.
files=()
for f in "$SUITE"/*.harness.tsx; do
  name="$(basename "$f")"
  if [[ ${#regexes[@]} -gt 0 ]]; then
    keep=0
    for r in "${regexes[@]}"; do [[ "$name" =~ $r ]] && keep=1; done
    [[ $keep == 1 ]] || continue
  fi
  # The Tailwind cases are made from nuc-bench's export (Chrome's values): without it the file can't be bundled.
  if [[ "$name" == tailwind.harness.tsx && ! -f bench/harness/gen/tailwind.gen.ts ]]; then
    echo "bench-test: SKIPPED $name: no bench/harness/gen (conformance/bench/build/tailwind-record.json is written by scripts/nuc-bench export)" >&2
    continue
  fi
  files+=("^${SUITE#bench/}/${name//./\\.}\$")
done
[[ ${#files[@]} -gt 0 ]] || { echo "bench-test: no test file matches" >&2; exit 2; }
cd bench
bun node_modules/nitro-ui-cli/src/bin.js test --platform "$PLATFORM" --device "$DEVICE" "${options[@]+"${options[@]}"}" "${files[@]}"
