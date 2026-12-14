#!/usr/bin/env bash
# Bare Fabric apps from scripts/ci/pack.sh, without a device or a running Metro server.
#   scripts/ci/rn-compat.sh prepare --rn 0.86.3 --profile full --tarballs dist/npm --work /tmp/new-app [--tailwind]
#   scripts/ci/rn-compat.sh build --work /tmp/new-app --platform android --abi arm64-v8a
#   scripts/ci/rn-compat.sh check --rn 0.86.3 --profiles full,lite --platform ios --tarballs dist/npm --out target/min
# prepare leaves app/ and result.json for consumer tests. build uses that app as-is, once per platform.
# check keeps the logs and locks, deleting each temporary project before starting the next one.
source "$(dirname "$0")/common.sh"
exec bun "$ROOT/scripts/ci/rn-compat/main.ts" "$@"
