#!/usr/bin/env bash
# An app made by the README's commands installs from the tarballs, prepares, type-checks and bundles JS, with bun and with npm:
# the clean install (scripts/clean-install.sh) through both JS bundles, without a native build. NitroUI comes from npm.
#   scripts/ci/install.sh [folder with the tarballs]     (default dist/npm, where scripts/ci/pack.sh leaves them)
source "$(dirname "$0")/common.sh"
TARBALLS="${1:-dist/npm}"
for manager in bun npm; do
  step "an app installed with $manager"
  scripts/clean-install.sh --pm "$manager" --platform none --tarballs "$TARBALLS"
done
