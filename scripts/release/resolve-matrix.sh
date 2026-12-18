#!/usr/bin/env bash
# Does NitroUI find our packages in an app, whatever installed them? Installs the tarballs with npm, bun (hoisted and
# isolated), pnpm and yarn, under today's names and under scoped test names (NitroUI and Tailwind in a scope), and asks
# NitroUI's own CLI code at the pin (scripts/release/resolve-probe.ts) for the layout engine, the native module and
# the bundler plugins.
#
#   scripts/release/resolve-matrix.sh [--work <dir>] [--keep]
#   NUC_UPDATE_EXPECTED=1    rewrite scripts/release/expected/resolve.json from this run (read the diff)
#
# Needs: the binaries built (the packages are packed as they are, scripts/release/stage.ts), NitroUI at the pin in
# third_party/nitro-ui, pnpm and yarn in .tools/js-tools (installed here if missing), the network (npm's registry
# through the local one, scripts/clean-install/registry.sh). Exit status 1 when a row differs from
# scripts/release/expected/resolve.json.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
WORK="" KEEP=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --work) WORK="$2"; shift ;;
    --keep) KEEP=1 ;;
    -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
    *) echo "resolve-matrix: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
[[ -d third_party/nitro-ui/packages/nitro-ui-cli ]] || { echo "resolve-matrix: no NitroUI at third_party/nitro-ui (scripts/nitro-checkout.sh)" >&2; exit 2; }
[[ -n "$WORK" ]] || WORK="$(mktemp -d "${TMPDIR:-/tmp}/nuc-resolve-XXXXXX")"
mkdir -p "$WORK"
WORK="$(cd "$WORK" && pwd -P)"
REGISTRY_PID=""
cleanup() {
  [[ -n "${REGISTRY_PID:-}" ]] && kill "$REGISTRY_PID" 2>/dev/null || true
  if [[ $KEEP == 1 ]]; then echo "resolve-matrix: kept $WORK"; else rm -rf "$WORK"; fi
}
trap 'cleanup' EXIT
trap 'exit 130' INT TERM
source scripts/clean-install/registry.sh
TOOLS="$(registry_tools)"
for tool in pnpm yarn; do
  if [[ ! -x "$TOOLS/js-tools/node_modules/.bin/$tool" ]]; then
    mkdir -p "$TOOLS/js-tools"
    [[ -f "$TOOLS/js-tools/package.json" ]] || echo '{"private":true}' > "$TOOLS/js-tools/package.json"
    (cd "$TOOLS/js-tools" && npm install --silent --no-audit --no-fund pnpm@12.26.0 yarn@1.22.22)
  fi
done
BIN="$TOOLS/js-tools/node_modules/.bin"

# The two sets of names: the packages' own (@nucss/nitro-ui, @nucss/tailwind), and the same under another
# scope (@nuc-probe/*): nothing may depend on the scope's name.
name_of() { bun -e "const r = await Bun.file('scripts/release/packages.json').json(); console.log((await Bun.file(r[process.argv[1]] + '/package.json').json())[process.argv[2]] ?? (await Bun.file(r[process.argv[1]] + '/package.json').json()).peerDependencies?.[process.argv[2].split('.')[1]])" "$1" "$2"; }
MAIN="$(name_of main name)" TAILWIND="$(name_of tailwind name)" RN_SHARED="$(name_of rn-shared name)" RN_LITE="$(name_of rn-lite name)" RN="$(name_of rn name)" VERSION="$(name_of main version)"
TAILWIND_VERSION="$(name_of tailwind peerDependencies.tailwindcss)"
printf '{"%s": "@nuc-probe/nitro-ui", "%s": "@nuc-probe/tailwind", "%s": "@nuc-probe/rn-shared", "%s": "@nuc-probe/rn-lite", "%s": "@nuc-probe/rn"}\n' "$MAIN" "$TAILWIND" "$RN_SHARED" "$RN_LITE" "$RN" > "$WORK/scoped.json"
bun scripts/release/stage.ts --publishable --out "$WORK/plain" > "$WORK/pack.log"
bun scripts/release/stage.ts --publishable --out "$WORK/scoped" --name-map "$WORK/scoped.json" >> "$WORK/pack.log"
NUC_LOCAL_SCOPE_ONLY=1 registry_start "$WORK/registry" "$WORK"/plain/*.tgz "$WORK"/scoped/*.tgz || { echo "resolve-matrix: the local registry failed" >&2; exit 1; }

install() { # manager, app folder
  case "$1" in
    npm) (cd "$2" && npm install --no-audit --no-fund --ignore-scripts --loglevel error) ;;
    bun) (cd "$2" && bun install --ignore-scripts --linker hoisted) ;;
    bun-isolated) (cd "$2" && bun install --ignore-scripts --linker isolated) ;;
    pnpm) (cd "$2" && "$BIN/pnpm" install --ignore-scripts --reporter silent) ;;
    yarn) (cd "$2" && "$BIN/yarn" install --ignore-scripts --silent --no-lockfile --registry "$REGISTRY/") ;;
  esac
}
RESULT="$WORK/resolve.json"
echo "{" > "$RESULT"
first=1
for set in plain scoped; do
  if [[ $set == plain ]]; then main="$MAIN" tailwind="$TAILWIND" plugin=yes
  else main=@nuc-probe/nitro-ui tailwind=@nuc-probe/tailwind plugin=no; fi
  for manager in npm bun bun-isolated pnpm yarn; do
    app="$WORK/app-$set-$manager"
    mkdir -p "$app"
    printf '{\n  "name": "probe",\n  "private": true,\n  "dependencies": {\n    "%s": "%s",\n    "%s": "%s",\n    "tailwindcss": "%s"\n  }\n}\n' \
      "$main" "$VERSION" "$tailwind" "$VERSION" "$TAILWIND_VERSION" > "$app/package.json"
    printf '{"name":"Probe","layoutEngine":"%s/layout","modules":["Modules/*","node_modules/%s"]}\n' "$main" "$main" > "$app/app.json"
    printf 'registry=%s/\n' "$REGISTRY" > "$app/.npmrc"
    if install "$manager" "$app" > "$app/install.log" 2>&1; then
      row="$(bun scripts/release/resolve-probe.ts "$app" "$main" "$tailwind" "$plugin")"
    else
      row="{\"install\": \"failed: $(tail -1 "$app/install.log" | tr -d '"\\' | cut -c1-160)\"}"
    fi
    [[ $first == 1 ]] || echo "," >> "$RESULT"
    first=0
    printf '  "%s, %s": %s' "$set" "$manager" "$row" >> "$RESULT"
    echo "$set, $manager: $row"
  done
done
printf '\n}\n' >> "$RESULT"
kill "$REGISTRY_PID" 2>/dev/null || true
REGISTRY_PID=""
EXPECTED=scripts/release/expected/resolve.json
bun -e "await Bun.write('$RESULT', JSON.stringify(await Bun.file('$RESULT').json(), undefined, 2) + '\n')"
[[ "${NUC_UPDATE_EXPECTED:-0}" == 1 ]] && cp "$RESULT" "$EXPECTED"
if diff -u "$EXPECTED" "$RESULT"; then echo "resolve-matrix: as expected ($EXPECTED)"; else echo "resolve-matrix: differs from $EXPECTED" >&2; exit 1; fi
