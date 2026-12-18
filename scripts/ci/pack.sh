#!/usr/bin/env bash
# Every binary from scratch, the five tarballs, and the test of what they hold.
#   scripts/ci/pack.sh [scripts/release/pack.sh's options]
source "$(dirname "$0")/common.sh"
step "pack"
scripts/release/pack.sh "$@"
step "what the tarballs hold"
# The test reads the folder the tarballs went to (--out, else dist/npm).
OUT=dist/npm
while [[ $# -gt 0 ]]; do
  [[ "$1" == --out ]] && OUT="$2"
  shift
done
NUC_TARBALLS="$OUT" bun test ./scripts/release/tarballs.test.ts
