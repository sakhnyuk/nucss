#!/usr/bin/env bash
# Stages the six tarballs of a release on npm (`npm stage publish`): the layout package first (the main one depends
# on it), then the main one, then the Tailwind one, then the shared React Native package (`rn-shared`), then the
# React Native Fabric packages (`rn-lite` and `rn`, which depend on `rn-shared`). A staged version is
# not public: it becomes the release when its owner approves it on npmjs.com, in the same order. Run by
# .github/workflows/publish.yml, which has no token: npm exchanges the workflow's identity (OIDC) for one, through the
# trusted publisher set on each package.
#
#   scripts/ci/publish.sh <folder with the tarballs and SHA256SUMS> <tag: v<version>> <dist-tag> <dry run: true|false> [registry]
#
# Nothing is packed here: npm is given each tarball's path and sends its bytes, the ones SHA256SUMS names.
#
# The dry run sends nothing. It shows that each tarball is the release's (checksum, name, version, not private), that
# npm does not have the version yet, and, in a GitHub workflow, that npm accepted the workflow's identity for each
# package: the same exchange a real run starts with.
#
# registry: another registry than npm's, for a rehearsal on localhost.
source "$(dirname "$0")/common.sh"
FOLDER="${1:?the folder}" TAG="${2:?the tag}" DIST_TAG="${3:?the dist-tag}" DRY_RUN="${4:-true}" REGISTRY="${5:-}"
VERSION="${TAG#v}"
[[ "$TAG" == "v$VERSION" && -n "$VERSION" ]] || { echo "publish: the tag $TAG is not v<version>" >&2; exit 1; }
FOLDER="$(cd "$FOLDER" && pwd)"

# `npm stage` is in npm 11.15.0 and later.
NPM="$(npm --version)"
[[ "$(printf '%s\n' 11.15.0 "$NPM" | sort -V | head -1)" == 11.15.0 ]] || { echo "publish: npm $NPM has no \`npm stage\` (11.15.0 or later)" >&2; exit 1; }

[[ -f "$FOLDER/SHA256SUMS" ]] || { echo "publish: no SHA256SUMS in $FOLDER" >&2; exit 1; }
if command -v sha256sum >/dev/null; then (cd "$FOLDER" && sha256sum --check SHA256SUMS); else (cd "$FOLDER" && shasum -a 256 --check SHA256SUMS); fi

manifest_field() { tar -xzOf "$1" package/package.json | node -e 'let text = ""; process.stdin.on("data", (chunk) => { text += chunk }).on("end", () => console.log(String(JSON.parse(text)[process.argv[1]])))' "$2"; }

archives=()
for role in layout main tailwind rn-shared rn-lite rn; do
  folder="$(node -e 'console.log(JSON.parse(require("fs").readFileSync("scripts/release/packages.json", "utf8"))[process.argv[1]])' "$role")"
  name="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1] + "/package.json", "utf8")).name)' "$folder")"
  file="$(echo "$name" | sed 's/@//; s#/#-#')-$VERSION.tgz"
  archive="$FOLDER/$file"
  [[ -f "$archive" ]] || { echo "publish: no $file in $FOLDER: the release $TAG has no $name $VERSION" >&2; exit 1; }
  grep -q "  $file\$" "$FOLDER/SHA256SUMS" || { echo "publish: SHA256SUMS does not name $file" >&2; exit 1; }
  [[ "$(manifest_field "$archive" name)" == "$name" && "$(manifest_field "$archive" version)" == "$VERSION" ]] \
    || { echo "publish: $file holds $(manifest_field "$archive" name) $(manifest_field "$archive" version), not $name $VERSION" >&2; exit 1; }
  [[ "$(manifest_field "$archive" private)" != true ]] || { echo "publish: $file is marked private (pack it with --publishable)" >&2; exit 1; }
  archives+=("$archive")
done

refused=()
for archive in "${archives[@]}"; do
  step "$(basename "$archive")"
  command=(npm stage publish "$archive" --access public --tag "$DIST_TAG" ${REGISTRY:+--registry "$REGISTRY"})
  if [[ "$DRY_RUN" == true ]]; then
    log="$(mktemp)"
    status=0
    "${command[@]}" --dry-run --loglevel verbose > "$log" 2>&1 || status=$?
    # npm's own report, then what it said about the workflow's identity.
    grep -v -E '^npm (verbose|http|silly|info|timing) ' "$log" || true
    grep -E '^npm verbose oidc ' "$log" || true
    [[ $status == 0 ]] || { echo "publish: the dry run of $(basename "$archive") failed" >&2; exit 1; }
    # In a workflow npm asks for a token for this package before anything else; without one a real run stops.
    if [[ "${GITHUB_ACTIONS:-}" == true ]] && ! grep -q 'oidc Successfully retrieved and set token' "$log"; then
      refused+=("$(basename "$archive")")
    fi
    rm -f "$log"
  else
    "${command[@]}"
  fi
done

if [[ ${#refused[@]} -gt 0 ]]; then
  echo "publish: npm gave this workflow no token for: ${refused[*]}." >&2
  echo "publish: each package needs a trusted publisher that names this repository, this workflow file and its environment, and allows \`npm stage publish\` (docs/internals/RELEASE.md, \"Publishing\")." >&2
  exit 1
fi
if [[ "$DRY_RUN" == true ]]; then
  echo "publish: dry run of $TAG with the dist-tag $DIST_TAG: nothing was sent"
else
  echo "publish: $TAG is staged with the dist-tag $DIST_TAG. Approve the six versions on npmjs.com in this order: layout, core, tailwind, rn-shared, rn-lite, rn."
fi
