#!/usr/bin/env bash
# The device-free CSS comparison shared by pull requests and the quick style check.
source "$(dirname "$0")/common.sh"
source scripts/ci/chrome-path.sh
export CARGO_TARGET_DIR="$ROOT/target"
step "CSS layout against Chrome"
conformance/build-providers.sh --css-only
(cd conformance/css && bun compare.ts --check)
