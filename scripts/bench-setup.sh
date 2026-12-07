#!/usr/bin/env bash
# Makes bench/ (the bench app, docs/internals/BENCH.md "The bench app") ready to build for one flavor: its npm dependencies,
# NitroUI and nucss linked into bench/node_modules, bench/app.json written from bench/flavors.json, then
# `nitro-ui prepare`.
#
#   scripts/bench-setup.sh [--flavor css|yoga|starlight] [--platform android] [--no-prepare]
#
# A flavor is one build of the same app (bench/flavors.json): its layout provider, native modules, bundler plugins and
# entry — like Expo's app.config.js choosing a variant. Default `css`. Switching flavors runs `prepare` again; the
# native projects are rebuilt by the next build. `--platform android` takes the flavor's Android entries too (a module
# that can't build there, bench/flavors.json).
#
# Links, as scripts/showcase-setup.sh makes them: NitroUI's packages and React (NitroUI's copy, one React) from this
# checkout's third_party/nitro-ui (scripts/nitro-checkout.sh, at scripts/nitro-pin), ours from this checkout's
# packages/ (never a global `bun link`, which would take another checkout's packages). NitroUI and React come from
# the checkout because ours are links: a linked package resolves `react` and `nitro-ui-renderer` from its own folder,
# and the bundle must hold one copy of each. Run it after scripts/nitro-checkout.sh and after any `bun install` in
# bench/ (which drops the links).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
T="$ROOT/third_party/nitro-ui"
APP="$ROOT/bench"
FLAVOR=css
PLATFORM=""
PREPARE=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --flavor) FLAVOR="${2:?flavor}"; shift 2 ;;
    --platform) PLATFORM="${2:?platform}"; shift 2 ;;
    --no-prepare) PREPARE=0; shift ;;
    *) echo "bench-setup: unknown option $1" >&2; exit 2 ;;
  esac
done
[[ -d "$T/packages/nitro-ui-cli" ]] || { echo "bench-setup: no NitroUI at $T; run scripts/nitro-checkout.sh" >&2; exit 2; }
[[ -d .tools/venv/bin ]] && export PATH="$ROOT/.tools/venv/bin:$PATH"

# app.json: the flavor's entries over `base`.
bun -e '
const [file, flavor, platform, out] = process.argv.slice(1)
const all = JSON.parse(require("fs").readFileSync(file, "utf8"))
const f = all.flavors[flavor]
if (f === undefined) { console.error(`bench-setup: no flavor ${flavor} in ${file} (${Object.keys(all.flavors).join(", ")})`); process.exit(2) }
const { android, ...entries } = f
const config = { ...all.base, ...entries, ...(platform === "android" ? android : {}) }
require("fs").writeFileSync(out, JSON.stringify(config, undefined, 2) + "\n")
' "$APP/flavors.json" "$FLAVOR" "$PLATFORM" "$APP/app.json"

(cd "$APP" && bun install --silent)

M="$APP/node_modules"
mkdir -p "$M/@types" "$M/.bin"
for name in nitro-ui-core nitro-ui-renderer nitro-ui-navigation nitro-ui-cli nitro-ui-harness nitro-ui-layout-yoga nitro-ui-glass; do
  rm -rf "${M:?}/$name"
  ln -s "$T/packages/$name" "$M/$name"
done
rm -rf "$M/react" "$M/@types/react"
ln -s "$(cd "$T/apps/example/node_modules/react" && pwd -P)" "$M/react"
ln -s "$(cd "$T/apps/example/node_modules/@types/react" && pwd -P)" "$M/@types/react"
# Our packages: <folder in packages/>:<npm name>.
for pair in core:@nucss/core layout:@nucss/layout tailwind:@nucss/tailwind bench:@nucss/bench; do
  folder="${pair%%:*}" name="${pair#*:}"
  rm -rf "${M:?}/$name"
  mkdir -p "$(dirname "$M/$name")"
  ln -s "$ROOT/packages/$folder" "$M/$name"
done
# Tailwind at the version @nucss/tailwind is pinned to (scripts/link-package-deps.sh installs it there): the
# plugin checks that the app's Tailwind is the version of its compiler.
rm -rf "$M/tailwindcss"
ln -s "$ROOT/packages/tailwind/node_modules/tailwindcss" "$M/tailwindcss"
ln -sfn ../nitro-ui-cli/src/bin.js "$M/.bin/nitro-ui"

if [[ $PREPARE == 1 ]]; then
  (cd "$APP" && bun node_modules/nitro-ui-cli/src/bin.js prepare)
fi
echo "bench-setup: ready, flavor $FLAVOR${PLATFORM:+ for $PLATFORM} (NitroUI $(git -C "$T" rev-parse --short=12 HEAD))"
