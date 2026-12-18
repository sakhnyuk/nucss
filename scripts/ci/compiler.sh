#!/usr/bin/env bash
# The CSS compiler as WebAssembly, the bundler plugins' tests against NitroUI's bundler at the pin, and the type
# checks of the packages.
source "$(dirname "$0")/common.sh"
need_nitro
step "link package dependencies"
scripts/link-package-deps.sh
step "the compiler's WebAssembly module"
scripts/build-compiler-wasm.sh
cargo build --locked -q -p nuc-css
step "nucss: tests"
(cd packages/nitro-ui && bun test ./test/)
step "the bench app's npm dependencies (the bundler test that bundles its gallery reads them)"
scripts/bench-setup.sh --no-prepare
step "@nucss/nitro-ui bundler: tests"
(cd packages/nitro-ui/bundler && bun test test/)
step "@nucss/tailwind: tests"
(cd packages/tailwind && bun test test/)
step "@nucss/rn-shared: tests"
(cd packages/rn-shared && bun test test/)
step "@nucss/rn-lite: tests"
(cd packages/rn-lite && bun test test/)
step "@nucss/rn: tests"
(cd packages/rn && bun test test/)
step "type checks"
TSC="$ROOT/third_party/nitro-ui/node_modules/.bin/tsc"
"$TSC" -p packages/nitro-ui --noEmit
# NitroUI's props, by name, against nucss's components (packages/nitro-ui/test/props.ts).
"$TSC" -p packages/nitro-ui/test --noEmit
"$TSC" -p packages/nitro-ui/bundler --noEmit
"$TSC" -p packages/tailwind --noEmit
# Generate `@nucss/rn-shared`, `@nucss/rn-lite`, and `@nucss/rn` declarations (`types/`, git-ignored)
# before checking them so `web/*.d.ts` imports into `../types/src/*.d.ts` resolve on a clean checkout.
bun scripts/rn-types.ts
"$TSC" -p packages/rn-shared --noEmit
"$TSC" -p packages/rn-lite --noEmit
"$TSC" -p packages/rn --noEmit
