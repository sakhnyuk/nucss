#!/usr/bin/env bash
# Builds every binary the npm packages carry on the current commit and packs the packages
# (scripts/release/packages.json) into tarballs.
#
#   scripts/release/pack.sh [--out <dir>] [--publishable] [--no-build] [--allow-dirty] [--name-map <file.json>]
#
#   --out          where the tarballs go (default dist/npm, git-ignored), with SHA256SUMS and sizes.json; the engine
#                  archives with their debug information go to <out>/debug/ (attached to a release for
#                  symbolication, never part of a package)
#   --publishable  the packed manifests without `private` (scripts/release/stage.ts)
#   --no-build     pack the binaries that are there (the caller has just built them on this commit)
#   --allow-dirty  pack a tree with uncommitted changes (a release never does)
#   --name-map     scripts/release/stage.ts's option: other package names in the packed manifests
#
# Binaries: the engine for iOS (device arm64; simulator arm64 and x86_64 in one universal slice, NUC_IOS_SIM_X86_64=0
# leaves x86_64 out) and for Android (arm64-v8a, x86_64), and the CSS compiler as WebAssembly. On a machine shared
# with measurements set NUC_WAIT_FILE to the lock file: the script waits while it exists before each build.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=dist/npm BUILD=1 DIRTY=0 STAGE=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out) OUT="$2"; shift ;;
    --publishable) STAGE+=(--publishable) ;;
    --no-build) BUILD=0 ;;
    --allow-dirty) DIRTY=1 ;;
    --name-map) STAGE+=(--name-map "$2"); shift ;;
    -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
    *) echo "pack: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
quiet() {
  [[ -n "${NUC_WAIT_FILE:-}" ]] || return 0
  while [[ -e "$NUC_WAIT_FILE" ]]; do sleep 15; done
}
if [[ $DIRTY == 0 && -n "$(git status --porcelain)" ]]; then
  echo "pack: the tree has uncommitted changes (commit them, or --allow-dirty for a trial pack)" >&2
  exit 2
fi
bun scripts/release/set-version.ts --check
if [[ $BUILD == 1 ]]; then
  quiet; NUC_IOS_SIM_X86_64="${NUC_IOS_SIM_X86_64:-1}" scripts/build-engine.sh
  quiet; ABIS="arm64-v8a x86_64" scripts/build-engine-android.sh
  quiet; NUC_IOS_SIM_X86_64="${NUC_IOS_SIM_X86_64:-1}" scripts/build-rn-lite-ios.sh
  quiet; ABIS="arm64-v8a x86_64" scripts/build-rn-lite-android.sh
  quiet; NUC_IOS_SIM_X86_64="${NUC_IOS_SIM_X86_64:-1}" scripts/build-rn-full-ios.sh
  quiet; ABIS="arm64-v8a x86_64" scripts/build-rn-full-android.sh
  quiet; scripts/build-compiler-wasm.sh
fi
bun scripts/licenses/rust-notices.ts --check
# Shared native sources (native/paint/, native/rn-cpp/) copied into git-ignored package folders before staging.
bun scripts/sync-native-shared.ts
# `@nucss/rn-shared`, `@nucss/rn-lite`, and `@nucss/rn` declarations, from their sources (generated, not committed).
bun scripts/rn-types.ts
bun scripts/release/stage.ts --out "$OUT" ${STAGE[@]+"${STAGE[@]}"}
# The archives as the compiler made them, with debug information, by target.
rm -rf "$OUT/debug"
mkdir -p "$OUT/debug"
for lib in target/*/release/libnucss_engine.a target/android/*/release-android/libnucss_engine.a \
           target/*/release/libnucss_rn.a target/android/*/release-android/libnucss_rn.a; do
  [[ -f "$lib" ]] || continue
  name="$(basename "$lib" .a)"
  triple="$(basename "$(dirname "$(dirname "$lib")")")"
  cp "$lib" "$OUT/debug/$name-$triple.a"
done
for lib in target/rn-full/*/release/libnucss_rn.a target/android-rn-full/*/release-android/libnucss_rn.a; do
  [[ -f "$lib" ]] || continue
  triple="$(basename "$(dirname "$(dirname "$lib")")")"
  cp "$lib" "$OUT/debug/libnucss_rn_full-$triple.a"
done
echo "$(git rev-parse HEAD)$([[ -z "$(git status --porcelain)" ]] || echo -dirty)" > "$OUT/COMMIT"
echo "pack: $(cat "$OUT/COMMIT") in $OUT"
