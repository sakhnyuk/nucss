#!/usr/bin/env bash
# Makes showcase/ (the showcase app, showcase/README.md) ready to build: its npm packages, then `nitro-ui prepare`.
#
#   scripts/showcase-setup.sh [--no-prepare]                                     linked to this checkout
#   scripts/showcase-setup.sh --packages <our tarballs> <NitroUI tarballs> [--no-prepare]   as an author installs
#
# showcase/package.json lists what a reader installs: NitroUI's packages, nucss's (the layout package too, as
# the package's README asks: with the app's own workspace modules Bun installs isolated, and NitroUI's CLI looks for
# the layout engine in the app's own node_modules), Tailwind and the kit's own.
# Until NitroUI's release with `bundler.plugins` (#927) and ours are on npm, neither can come from npm, so:
#
# - With `--packages` the packages come from their npm tarballs, as an app author gets them: ours packed by
#   `scripts/release/pack.sh --publishable --out <dir>`, NitroUI's by `scripts/clean-install/nitro-pack.sh <dir>`
#   (the pin, as 0.3.1). A registry on localhost serves them (scripts/clean-install/registry.sh, the clean install's)
#   and passes every other name to npm; `bun install` runs against it. No link into this checkout remains.
# - Without it, for working on the packages themselves: everything npm has is installed from npm, then NitroUI's
#   packages and React (NitroUI's copy, so there is one React) are linked from this checkout's third_party/nitro-ui
#   (scripts/nitro-checkout.sh, at scripts/nitro-pin) and ours from packages/ (never a global `bun link`, which would
#   take another checkout's packages). An edit in packages/ reaches the app at once.
#
# Once both are published, a reader runs `bun install` in showcase/ and nothing else. Either way the install doesn't
# write showcase/bun.lock (`--no-save`): a lockfile naming a registry on a local port would be no use to anyone.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
T="$ROOT/third_party/nitro-ui"
APP="$ROOT/showcase"
OURS="" NITRO="" PREPARE=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --packages) OURS="${2:?our tarballs}"; NITRO="${3:?NitroUI tarballs}"; shift 3 ;;
    --no-prepare) PREPARE=0; shift ;;
    *) echo "showcase-setup: unknown option $1" >&2; exit 2 ;;
  esac
done
[[ -d .tools/venv/bin ]] && export PATH="$ROOT/.tools/venv/bin:$PATH"
M="$APP/node_modules"

if [[ -n "$OURS" ]]; then
  OURS="$(cd "$OURS" && pwd -P)"; NITRO="$(cd "$NITRO" && pwd -P)"
  REGISTRY_PID=""
  trap '[[ -n "$REGISTRY_PID" ]] && kill "$REGISTRY_PID" 2>/dev/null; rm -rf "$WORK"' EXIT
  WORK="$(mktemp -d "${TMPDIR:-/tmp}/nuc-showcase-registry-XXXXXX")"
  source scripts/clean-install/registry.sh
  registry_start "$WORK" "$OURS"/*.tgz "$NITRO"/*.tgz || { echo "showcase-setup: the local registry failed ($WORK)" >&2; exit 1; }
  rm -rf "$M"
  (cd "$APP" && BUN_CONFIG_REGISTRY="$REGISTRY/" npm_config_registry="$REGISTRY/" bun install --no-save --silent)
  # Nothing of the app is a link out of it (workspace modules of its own are links inside it).
  links="$(find "$M" -maxdepth 2 -type l -lname '/*' ! -lname "$APP/*" 2>/dev/null | head -5)"
  [[ -z "$links" ]] || { echo "showcase-setup: links out of the app: $links" >&2; exit 1; }
  echo "showcase-setup: installed from $(basename "$OURS") ($(cat "$OURS/COMMIT" 2>/dev/null || echo '?')) and NitroUI $(cut -c1-12 "$NITRO/NITRO-COMMIT" 2>/dev/null || echo '?')"
else
  [[ -d "$T/packages/nitro-ui-cli" ]] || { echo "showcase-setup: no NitroUI at $T; run scripts/nitro-checkout.sh" >&2; exit 2; }
  # What npm has: package.json without the packages linked below (restored after; bun.lock is not written).
  LINKED=(nitro-ui-core nitro-ui-renderer nitro-ui-navigation nitro-ui-cli nitro-ui-harness react @types/react
    @nucss/core @nucss/layout @nucss/tailwind tailwindcss)
  cp "$APP/package.json" "$APP/.package.json.setup"
  trap 'mv "$APP/.package.json.setup" "$APP/package.json"' EXIT
  bun -e '
    const [file, ...names] = process.argv.slice(1)
    const m = JSON.parse(require("fs").readFileSync(file, "utf8"))
    for (const section of ["dependencies", "devDependencies"]) for (const n of names) delete m[section]?.[n]
    require("fs").writeFileSync(file, JSON.stringify(m, undefined, 2) + "\n")
  ' "$APP/package.json" "${LINKED[@]}"
  (cd "$APP" && bun install --no-save --silent)
  mv "$APP/.package.json.setup" "$APP/package.json"
  trap - EXIT
  mkdir -p "$M/@types" "$M/.bin"
  for name in nitro-ui-core nitro-ui-renderer nitro-ui-navigation nitro-ui-cli nitro-ui-harness; do
    rm -rf "${M:?}/$name"
    ln -s "$T/packages/$name" "$M/$name"
  done
  rm -rf "$M/react" "$M/@types/react"
  ln -s "$(cd "$T/apps/example/node_modules/react" && pwd -P)" "$M/react"
  ln -s "$(cd "$T/apps/example/node_modules/@types/react" && pwd -P)" "$M/@types/react"
  # Our packages: <folder in packages/>:<npm name>.
  for pair in core:@nucss/core layout:@nucss/layout tailwind:@nucss/tailwind; do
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
fi

if [[ $PREPARE == 1 ]]; then
  (cd "$APP" && bun node_modules/nitro-ui-cli/src/bin.js prepare)
fi
echo "showcase-setup: ready (NitroUI $(git -C "$T" rev-parse --short=12 HEAD 2>/dev/null || echo 'from its tarballs'))"
