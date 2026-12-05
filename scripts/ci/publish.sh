#!/usr/bin/env bash
# Publishes the three tarballs of a folder to npm, the layout package first (the main one depends on it), then the
# main one, then the Tailwind one. Run by .github/workflows/publish.yml with NODE_AUTH_TOKEN set; never by hand
# without the owner's word.
#   scripts/ci/publish.sh <folder with the tarballs and sizes.json> <dist-tag> <dry run: true|false>
source "$(dirname "$0")/common.sh"
FOLDER="${1:?the folder}" DIST_TAG="${2:?the dist-tag}" DRY_RUN="${3:-true}"
for role in layout main tailwind; do
  folder="$(bun -e "console.log((await Bun.file('scripts/release/packages.json').json()).$role)")"
  name="$(bun -e "console.log((await Bun.file('$folder/package.json').json()).name)")"
  version="$(bun -e "console.log((await Bun.file('$folder/package.json').json()).version)")"
  archive="$FOLDER/$(echo "$name" | sed 's/@//; s#/#-#')-$version.tgz"
  [[ -f "$archive" ]] || { echo "publish: no $archive" >&2; exit 1; }
  if tar -xzOf "$archive" package/package.json | grep -q '"private": *true'; then
    echo "publish: $archive is marked private (pack it with --publishable)" >&2
    exit 1
  fi
  if [[ "$DRY_RUN" == true ]]; then
    npm publish "$archive" --access public --tag "$DIST_TAG" --dry-run
  else
    npm publish "$archive" --access public --tag "$DIST_TAG"
  fi
done
