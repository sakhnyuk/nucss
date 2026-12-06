#!/usr/bin/env bash
# A release tag is `v` + the packages' version, the packages agree on it, and scripts/nitro-pin is the NitroUI
# release their ranges name (asks NitroUI's repository for its tag).
#   scripts/ci/release-tag.sh v0.1.0
source "$(dirname "$0")/common.sh"
TAG="${1:?the tag}"
bun scripts/release/set-version.ts --check --release-tag
main="$(bun -e 'const r = await Bun.file("scripts/release/packages.json").json(); console.log((await Bun.file(r.main + "/package.json").json()).version)')"
[[ "$TAG" == "v$main" ]] || { echo "release: the tag $TAG is not v$main (the packages' version)" >&2; exit 1; }
echo "release: $TAG"
