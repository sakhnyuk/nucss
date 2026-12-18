#!/usr/bin/env bash
# Links what packages/nitro-ui needs to typecheck and to run nitrogen (it is outside NitroUI's bun workspace):
# nitro-core, nitrogen, nitro-ui-renderer, react and its types, from the NitroUI clone; and, for the bundler plugin's
# types and tests (packages/nitro-ui/bundler), NitroUI's bundler with the Rolldown it pins, and Bun's types. The
# same for packages/tailwind, with the Tailwind its tests are pinned to.
set -euo pipefail
cd "$(dirname "$0")/.."
T="$PWD/third_party/nitro-ui"
P=packages/nitro-ui/node_modules
mkdir -p "$P/@types"
ln -sfn "$T/node_modules/nitro-core" "$P/nitro-core"
ln -sfn "$T/node_modules/nitrogen" "$P/nitrogen"
ln -sfn "$T/packages/nitro-ui-renderer" "$P/nitro-ui-renderer"
ln -sfn "$(cd "$T/apps/example/node_modules/react" && pwd -P)" "$P/react"
ln -sfn "$(cd "$T/apps/example/node_modules/@types/react" && pwd -P)" "$P/@types/react"
# The plugin runs in Bun, not in the app: its types stay out of the app code's type check (src), in a folder of its own.
B=packages/nitro-ui/bundler/node_modules
mkdir -p "$B/@types"
ln -sfn "$T/packages/bundler" "$B/nitro-ui-bundler"
ln -sfn "$(cd "$T/packages/bundler/node_modules/rolldown" && pwd -P)" "$B/rolldown"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/bun" && pwd -P)" "$B/@types/bun"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/node" && pwd -P)" "$B/@types/node"
# packages/tailwind: Tailwind at the version its bun.lock pins (its tests and the parity harness run it),
# nucss from this checkout as a symlink (the package's bunfig.toml keeps Bun from looking for that peer on
# npm; a `link:` dependency would need a global `bun link`, which is another checkout's or nobody's), and the bundler
# with its Rolldown and types, as above.
W=packages/tailwind
(cd "$W" && bun install --frozen-lockfile --silent)
rm -rf "$W/node_modules/@nucss/nitro-ui"
mkdir -p "$W/node_modules/@nucss"
ln -sfn ../../../nitro-ui "$W/node_modules/@nucss/nitro-ui"
mkdir -p "$W/node_modules/@types"
ln -sfn "$T/packages/bundler" "$W/node_modules/nitro-ui-bundler"
ln -sfn "$(cd "$T/packages/bundler/node_modules/rolldown" && pwd -P)" "$W/node_modules/rolldown"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/bun" && pwd -P)" "$W/node_modules/@types/bun"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/node" && pwd -P)" "$W/node_modules/@types/node"
# packages/bench (nuc-bench's probe in the app): what nitrogen and its types need, as for nucss.
C=packages/bench/node_modules
mkdir -p "$C/@types"
for name in nitro-core nitrogen nitro-ui-renderer react @types/react; do ln -sfn "$(cd "$P/$name" && pwd -P)" "$C/$name"; done
# packages/rn-shared: pure-JS shared layer (react and types for monorepo tests and type checks).
S=packages/rn-shared/node_modules
mkdir -p "$S/@types"
ln -sfn "$(cd "$T/apps/example/node_modules/react" && pwd -P)" "$S/react"
ln -sfn "$(cd "$T/apps/example/node_modules/@types/react" && pwd -P)" "$S/@types/react"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/bun" && pwd -P)" "$S/@types/bun"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/node" && pwd -P)" "$S/@types/node"
# packages/rn-lite: react, types, and @nucss/rn-shared for monorepo tests and type checks (no NitroUI dependencies).
R=packages/rn-lite/node_modules
mkdir -p "$R/@types" "$R/@nucss"
ln -sfn "$(cd "$T/apps/example/node_modules/react" && pwd -P)" "$R/react"
ln -sfn "$(cd "$T/apps/example/node_modules/@types/react" && pwd -P)" "$R/@types/react"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/bun" && pwd -P)" "$R/@types/bun"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/node" && pwd -P)" "$R/@types/node"
ln -sfn ../../../rn-shared "$R/@nucss/rn-shared"
# packages/rn: react, types, and @nucss/rn-shared for monorepo tests and type checks (no NitroUI dependencies).
F=packages/rn/node_modules
mkdir -p "$F/@types" "$F/@nucss"
ln -sfn "$(cd "$T/apps/example/node_modules/react" && pwd -P)" "$F/react"
ln -sfn "$(cd "$T/apps/example/node_modules/@types/react" && pwd -P)" "$F/@types/react"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/bun" && pwd -P)" "$F/@types/bun"
ln -sfn "$(cd "$T/packages/bundler/node_modules/@types/node" && pwd -P)" "$F/@types/node"
ln -sfn ../../../rn-shared "$F/@nucss/rn-shared"
echo "linked into $P, $B, $C, $S, $R, $F and $W/node_modules"
