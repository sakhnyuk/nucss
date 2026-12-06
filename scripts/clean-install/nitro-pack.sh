#!/usr/bin/env bash
# Packs NitroUI's own packages at scripts/nitro-pin into npm tarballs, as its release does (`bun scripts/release.ts`
# without --publish), for scripts/clean-install.sh --nitro pin and scripts/showcase-setup.sh --packages: an app
# installed against a pin that is not a NitroUI release. For a pin that is one, both take NitroUI from npm.
#
#   scripts/clean-install/nitro-pack.sh <out dir> [work dir]
#
# It packs from a checkout of its own, made in the work dir (default: a temporary folder, removed afterwards) by
# scripts/nitro-checkout.sh stopped before our example wiring: NitroUI at the pin with its submodules, then NitroUI's
# own `bun install`. this checkout's third_party/nitro-ui is not used: its example app has our packages linked in,
# which NitroUI's release script cannot install. Needs cmake and ninja (.tools/venv) for NitroUI's install, as any
# NitroUI checkout does; that is the packing side, not the app author's.
#
# The tarballs get the version NUC_NITRO_VERSION (default 0.4.0): the pin's own version, which our peer ranges
# (~0.4.0) accept. The local registry serves them in place of npm's packages of that version.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
OUT="${1:?the folder for the tarballs}"
WORK="${2:-}"
VERSION="${NUC_NITRO_VERSION:-0.4.0}"
PIN="$(grep -v '^#' scripts/nitro-pin | head -1 | tr -d '[:space:]')"
[[ -d "$ROOT/.tools/venv/bin" ]] && export PATH="$ROOT/.tools/venv/bin:$PATH"
TEMPORARY=0
if [[ -z "$WORK" ]]; then
  WORK="$(mktemp -d "${TMPDIR:-/tmp}/nuc-nitro-pack-XXXXXX")"
  TEMPORARY=1
fi
mkdir -p "$WORK" "$OUT"
OUT="$(cd "$OUT" && pwd)"
SOURCE="$(cd "$WORK" && pwd -P)/nitro-ui"
cleanup() {
  [[ $TEMPORARY == 1 ]] || return 0
  git -C "$SOURCE" worktree remove --force "$SOURCE" 2>/dev/null || true
  rm -rf "$WORK"
}
trap 'cleanup' EXIT
trap 'exit 130' INT TERM
if [[ ! -e "$SOURCE/.git" ]]; then
  NITRO_CHECKOUT_STOP=submodules scripts/nitro-checkout.sh "$PIN" "$SOURCE"
fi
[[ "$(git -C "$SOURCE" rev-parse HEAD)" == "$PIN" ]] || { echo "nitro-pack: $SOURCE is not at the pin ${PIN:0:12}" >&2; exit 2; }
[[ -d "$SOURCE/node_modules" ]] || (cd "$SOURCE" && bun install --silent)
# With --version the release script stamps the version, refreshes the lockfile and packs (it publishes only with
# --publish).
(cd "$SOURCE" && bun scripts/release.ts --version "$VERSION")
rm -f "$OUT"/*.tgz
cp "$SOURCE"/.release/*.tgz "$OUT/"
echo "$PIN" > "$OUT/NITRO-COMMIT"
echo "$VERSION" > "$OUT/NITRO-VERSION"
echo "nitro-pack: $(ls "$OUT"/*.tgz | wc -l | tr -d ' ') tarballs of NitroUI ${PIN:0:12} as $VERSION in $OUT"
