#!/usr/bin/env bash
# Builds @nucss/rn-shared, @nucss/rn-lite (or @nucss/rn), and @nucss/tailwind on the current commit, packs them as a
# release would, and pins an app to the tarballs.
#
#   scripts/pack-for-app.sh <app-dir> [--rn | --rn-lite] [--no-build]
#
#   --rn           pack @nucss/rn (full engine) instead of auto-detecting from <app-dir>/package.json
#   --rn-lite      pack @nucss/rn-lite instead of auto-detecting from <app-dir>/package.json
#   --no-build     pack the binaries that are there (they were built from this tree)
#
# Steps: the native libraries (scripts/build-rn-lite-{ios,android}.sh or scripts/build-rn-full-{ios,android}.sh) and
# the wasm compiler (scripts/build-compiler-wasm.sh); declarations (scripts/rn-types.ts); the tarballs from
# scripts/release/stage.ts --only rn-shared,<rn-role>,tailwind, checked against scripts/release/expected/<package>.txt;
# then into <app-dir>/vendor/nucss/ as nucss-<package>-<version>-<commit>.tgz (the earlier nucss-*.tgz there are
# removed), and <app-dir>/package.json points each dependency at its tarball: "file:./vendor/nucss/<tarball>" (and
# pins @nucss/rn-shared in overrides so transitive resolution uses the local tarball). The app's lockfile is not
# touched: run `bun install` in the app, then `pod install` (ios/) or a Gradle build when native code changed.
#
# <commit> is the short commit, or <short commit>-dirty-<hash> when the tree has changes: the hash is of the diff from
# the commit and of the untracked files, so the same changes give the same name and other changes another name.
# <app-dir>/vendor/nucss/COMMIT records the full commit and the changed files.
#
# Exit codes: 0 pinned; 2 usage or refused; 1 anything else.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
APP="" BUILD=1 RN_ROLE=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build) BUILD=0 ;;
    --rn)
      [[ -z "$RN_ROLE" || "$RN_ROLE" == "rn" ]] || { echo "pack-for-app: --rn and --rn-lite are mutually exclusive" >&2; exit 2; }
      RN_ROLE="rn"
      ;;
    --rn-lite)
      [[ -z "$RN_ROLE" || "$RN_ROLE" == "rn-lite" ]] || { echo "pack-for-app: --rn and --rn-lite are mutually exclusive" >&2; exit 2; }
      RN_ROLE="rn-lite"
      ;;
    -h|--help) sed -n '2,23p' "$0"; exit 0 ;;
    -*) echo "pack-for-app: unknown option $1" >&2; exit 2 ;;
    *) [[ -z "$APP" ]] || { echo "pack-for-app: one app directory only" >&2; exit 2; }; APP="$1" ;;
  esac
  shift
done
[[ -n "$APP" ]] || { sed -n '2,23p' "$0" >&2; exit 2; }
[[ -f "$APP/package.json" ]] || { echo "pack-for-app: $APP has no package.json" >&2; exit 2; }
APP="$(cd "$APP" && pwd -P)"

if [[ -z "$RN_ROLE" ]]; then
  if jq -e '(.dependencies["@nucss/rn"] // .devDependencies["@nucss/rn"]) != null' "$APP/package.json" >/dev/null; then
    RN_ROLE="rn"
  else
    RN_ROLE="rn-lite"
  fi
fi

COMMIT="$(git rev-parse --short=12 HEAD)"
if [[ -n "$(git status --porcelain)" ]]; then
  changes="$( { git diff HEAD --binary; git ls-files --others --exclude-standard -z | xargs -0 shasum -a 256 2>/dev/null; } \
    | shasum -a 256 | cut -c1-10)"
  COMMIT="$COMMIT-dirty-$changes"
fi

# The toolchains scripts/install-*-tools.sh put under the tools directory, when the system has none.
# shellcheck source=tools-dir.sh
source scripts/tools-dir.sh
if ! command -v cargo >/dev/null && [[ -x "$NUC_TOOLS/cargo/bin/cargo" ]]; then
  export RUSTUP_HOME="$NUC_TOOLS/rustup" CARGO_HOME="$NUC_TOOLS/cargo" PATH="$NUC_TOOLS/cargo/bin:$PATH"
fi

if [[ $BUILD == 1 ]]; then
  if [[ "$RN_ROLE" == "rn" ]]; then
    NUC_IOS_SIM_X86_64="${NUC_IOS_SIM_X86_64:-1}" scripts/build-rn-full-ios.sh
    ABIS="arm64-v8a x86_64" scripts/build-rn-full-android.sh
  else
    NUC_IOS_SIM_X86_64="${NUC_IOS_SIM_X86_64:-1}" scripts/build-rn-lite-ios.sh
    ABIS="arm64-v8a x86_64" scripts/build-rn-lite-android.sh
  fi
  scripts/build-compiler-wasm.sh
fi
bun scripts/licenses/rust-notices.ts --check
# Shared native sources (native/paint/, native/rn-cpp/) copied into git-ignored package folders before staging.
bun scripts/sync-native-shared.ts
# `@nucss/rn-shared`, `@nucss/rn-lite`, and `@nucss/rn` declarations, from their sources (generated, not committed).
bun scripts/rn-types.ts

OUT="$ROOT/dist/app"
rm -rf "$OUT"
bun scripts/release/stage.ts --out "$OUT" --only "rn-shared,$RN_ROLE,tailwind"

mkdir -p "$APP/vendor/nucss"
rm -f "$APP"/vendor/nucss/nucss-*.tgz
PINS=()
SHARED_PIN=""
for role in rn-shared "$RN_ROLE" tailwind; do
  archive="$(jq -r --arg role "$role" '.[$role].archive' "$OUT/sizes.json")"
  name="$(jq -r --arg role "$role" '.[$role].name' "$OUT/sizes.json")"
  version="$(jq -r --arg role "$role" '.[$role].version' "$OUT/sizes.json")"
  # The same files a release publishes: the tarball's listing against the committed list, plus, in a tree with
  # changes, the untracked files under the package's `files` (a release of that tree, once committed, lists them).
  folder="$(jq -r --arg role "$role" '.[$role]' scripts/release/packages.json)"
  untracked="$(cd "$folder" && jq -r '.files[] | select(startswith("!") | not)' package.json \
    | xargs git ls-files --others --exclude-standard -- 2>/dev/null || true)"
  if ! diff -u <({ cat "scripts/release/expected/$role.txt"; [[ -z "$untracked" ]] || echo "$untracked"; } | sort -u) \
      <(tar -tzf "$OUT/$archive" | sed 's#^package/##' | grep -v '/$' | sort) > "$OUT/$role.diff"; then
    echo "pack-for-app: $archive does not hold the files of scripts/release/expected/$role.txt:" >&2
    cat "$OUT/$role.diff" >&2
    echo "(a file added to the package: bun scripts/release/expected-list.ts, and commit the list with it)" >&2
    exit 1
  fi
  pinned="nucss-$role-$version-$COMMIT.tgz"
  cp "$OUT/$archive" "$APP/vendor/nucss/$pinned"
  PINS+=("$name" "file:./vendor/nucss/$pinned")
  if [[ "$role" == "rn-shared" ]]; then
    SHARED_PIN="file:./vendor/nucss/$pinned"
  fi
  echo "pack-for-app: $name $version at $COMMIT -> vendor/nucss/$pinned"
done

# package.json: update the pinned dependency entries, clear any stale local tarball pin of the opposite RN
# variant, and override @nucss/rn-shared to the local tarball.
OPPOSITE_PKG="$([[ "$RN_ROLE" == "rn" ]] && echo "@nucss/rn-lite" || echo "@nucss/rn")"
bun -e '
  const [path, sharedPin, oppositePkg, ...pins] = process.argv.slice(1)
  const text = require("node:fs").readFileSync(path, "utf8")
  const manifest = JSON.parse(text)
  for (const key of ["dependencies", "devDependencies"]) {
    const val = manifest[key]?.[oppositePkg]
    if (typeof val === "string" && val.startsWith("file:./vendor/nucss/nucss-rn")) {
      delete manifest[key][oppositePkg]
    }
  }
  for (let i = 0; i < pins.length; i += 2) {
    const sections = ["dependencies", "devDependencies"].filter((key) => manifest[key]?.[pins[i]] !== undefined)
    for (const key of sections.length > 0 ? sections : ["dependencies"]) (manifest[key] ??= {})[pins[i]] = pins[i + 1]
  }
  if (sharedPin) {
    ;(manifest.overrides ??= {})["@nucss/rn-shared"] = sharedPin
  }
  const indent = /^(\s+)"/m.exec(text)?.[1] ?? "  "
  require("node:fs").writeFileSync(path, JSON.stringify(manifest, undefined, indent) + "\n")
' "$APP/package.json" "$SHARED_PIN" "$OPPOSITE_PKG" "${PINS[@]}"
{ echo "$(git rev-parse HEAD) $COMMIT ($RN_ROLE)"; git status --short; } > "$APP/vendor/nucss/COMMIT"
echo "pack-for-app: $APP pinned to nucss $COMMIT ($RN_ROLE; vendor/nucss/COMMIT lists the changes)"
echo "next: (cd $APP && bun install), then pod install in ios/ or a Gradle build if native code changed"
