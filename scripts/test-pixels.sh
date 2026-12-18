#!/usr/bin/env bash
# Same css-flavor setup as scripts/bench-test.sh, plus the pinned Chrome for Testing.
# scripts/test-pixels.sh ios <UDID> | android <serial> [--skip-build]
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
platform="${1:-}"
device="${2:-}"
if [[ ! "$platform" =~ ^(ios|android)$ || -z "$device" || $# -gt 3 || ( $# == 3 && "$3" != --skip-build ) ]]; then
  echo "usage: $0 ios <UDID> | android <serial> [--skip-build]" >&2
  exit 2
fi
shift 2
source scripts/tools-dir.sh
source scripts/ci/chrome-path.sh
[[ -x "$CHROME" ]] || { echo "Missing Chrome executable: $CHROME" >&2; exit 2; }
if [[ "$platform" == android ]]; then source scripts/android-env.sh >/dev/null; fi
nitro="$(git -C third_party/nitro-ui rev-parse HEAD)"
[[ "$nitro" == "$(grep -v '^#' scripts/nitro-pin | head -1)" ]] || { echo 'Wrong NitroUI checkout' >&2; exit 2; }
[[ -f bench/app.json && -f bench/node_modules/nitro-ui-cli/src/bin.js ]] || {
  echo 'Run scripts/bench-setup.sh for the target platform first' >&2; exit 2;
}
mkdir -p conformance/matrix/build
dir="$(mktemp -d "$ROOT/conformance/matrix/build/$platform.XXXXXXXX")"
# Publish only this run's directory, even if capture or verification fails.
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then printf 'pixel_run=%s\n' "${dir##*/}" >> "$GITHUB_OUTPUT"; fi
run="$(bun -e 'console.log(crypto.randomUUID())')"
echo "Pixel artifacts: $dir"
# The temporary CLI root only reads an existing build. Build from the real project so
# generated Xcode settings and Gradle inputs never point into the temporary directory.
trap 'rm -rf "$dir/.app"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
bun conformance/matrix/config.ts "$dir" "$run" "$platform" "$device" "$nitro"
cd bench
cli=node_modules/nitro-ui-cli/src/bin.js
if [[ $# == 0 ]]; then
  bun "$cli" "$platform" --device "$device" --build-only
fi
status=0
bun "$cli" test --root "$dir/.app" --platform "$platform" --device "$device" --test-timeout 30000 --skip-build \
  '^pixels\.harness\.tsx$' || status=$?
cd "$ROOT"
bun conformance/matrix/check.ts "$dir" "$run" "$platform"
exit "$status"
