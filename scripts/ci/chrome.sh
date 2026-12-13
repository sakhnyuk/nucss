#!/usr/bin/env bash
# Correctness against Chrome and against NitroUI's own providers, without a device: the M1 harness (Yoga, Starlight),
# the Chrome frame harness (over CDP), the Chrome paint harness, the per-node custom properties check (node-values.ts),
# and nuc-bench quick + verify (set NUC_SKIP_BENCH=1 to skip nuc-bench locally).
source "$(dirname "$0")/common.sh"
need_nitro
source scripts/ci/chrome-path.sh
step "providers and tools"
conformance/build-providers.sh
cargo build --locked -q -p nuc-css -p nuc-paint-dump
step "the CSS compiler (for node-values.ts)"
scripts/build-compiler-wasm.sh
step "M1 harness (Yoga, Starlight)"
(cd conformance && bun compare.ts) | tee "$ROOT/target/ci-m1.log"
# Scenarios identical to each of NitroUI's providers; the others are listed in conformance/README.md ("Known
# differences"). A change of these counts is a deliberate edit of this file and of that list.
grep -qE '^yoga vs css: 50 identical.*\(of 54\)' "$ROOT/target/ci-m1.log"
grep -qE '^starlight vs css: 48 identical.*\(of 54\)' "$ROOT/target/ci-m1.log"
step "Chrome frame harness"
(cd conformance/css && bun compare.ts) | tee "$ROOT/target/ci-chrome.log"
grep -qE '^[0-9]+ scenarios: [0-9]+ identical, 0 differ, 0 do not compile, 0 errors' "$ROOT/target/ci-chrome.log"
step "Chrome paint harness"
(cd conformance/css && bun paint-chrome.ts)
step "Chrome per-node custom properties"
(cd conformance/css && bun node-values.ts)
if [[ "${NUC_SKIP_BENCH:-0}" != 1 ]]; then
  scripts/ci/bench.sh
fi
