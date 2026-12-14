#!/usr/bin/env bash
# See rn-install/README.md for the staged device matrix.
#   scripts/ci/rn-install.sh quick --tarballs dist/npm --out /tmp/new-report
set -euo pipefail
cd "$(dirname "$0")/../.."
export NUC_TOOLS="${NUC_TOOLS:-$PWD/.tools}"
mkdir -p "$NUC_TOOLS"
exec bun scripts/ci/rn-install/main.ts "$@"
