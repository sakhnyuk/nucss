#!/usr/bin/env bash
# Makes a fresh checkout ready for scripts/ci/*.sh: the Rust targets, cmake and ninja, NitroUI at scripts/nitro-pin,
# the pinned Chrome, ccache. Safe to run again.
#
#   scripts/ci/setup.sh [rust] [ios] [android] [wasm] [nitro] [chrome] [ccache]   (no argument: all but ccache)
#
# ccache (for NUC_COMPILE_CACHE on Android, scripts/ci/common.sh): on a Linux CI runner it is installed with apt;
# anywhere else it must be on PATH already.
#
# Rust: on a CI runner (CI=true) the targets are added to the runner's own rustup. Anywhere else the shared toolchain
# is never changed: the Android and wasm targets live in the project's rustup home in .tools
# (scripts/install-android-tools.sh, scripts/build-compiler-wasm.sh), and the iOS targets must be there already.
source "$(dirname "$0")/common.sh"
PARTS=("$@")
[[ ${#PARTS[@]} -gt 0 ]] || PARTS=(rust ios android wasm nitro chrome)
want() { local part; for part in "${PARTS[@]}"; do [[ "$part" == "$1" ]] && return 0; done; return 1; }
CHANNEL=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
targets=()
want ios && targets+=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios)
want android && targets+=(aarch64-linux-android x86_64-linux-android)
want wasm && targets+=(wasm32-unknown-unknown)
if [[ "${CI:-}" == true ]]; then
  if want rust || [[ ${#targets[@]} -gt 0 ]]; then
    rustup toolchain install "$CHANNEL" --profile minimal
    [[ ${#targets[@]} -eq 0 ]] || rustup target add "${targets[@]}" --toolchain "$CHANNEL"
  fi
else
  installed="$(rustup target list --installed --toolchain "$CHANNEL" 2>/dev/null || true)"
  if want ios; then
    for target in aarch64-apple-ios aarch64-apple-ios-sim; do
      grep -qx "$target" <<<"$installed" || { echo "setup: the Rust toolchain $CHANNEL has no $target target; add it yourself (this script never changes a shared toolchain)" >&2; exit 2; }
    done
  fi
  if want android; then scripts/install-android-tools.sh; fi
fi
if want nitro || want chrome; then
  # cmake and ninja for NitroUI's own install and the provider builds, in a venv (nothing system-wide).
  if [[ ! -x .tools/venv/bin/cmake ]]; then
    mkdir -p .tools
    python3 -m venv .tools/venv
    .tools/venv/bin/pip install --quiet cmake ninja
  fi
  export PATH="$ROOT/.tools/venv/bin:$PATH"
fi
if want nitro; then
  step "NitroUI at $(grep -v '^#' scripts/nitro-pin | head -1 | cut -c1-12)"
  scripts/nitro-checkout.sh
fi
if want chrome; then
  version="$(cat scripts/ci/chrome-version)"
  chrome_dir="${NUC_CHROME_CACHE:-$ROOT/.tools/chrome}"
  if [[ -z "$(ls -d "$chrome_dir"/chrome/*"$version"*/ 2>/dev/null)" ]]; then
    step "Chrome for Testing $version"
    mkdir -p "$chrome_dir"
    (cd "$chrome_dir" && bunx --bun @puppeteer/browsers@2 install "chrome@$version" --path "$PWD")
  fi
fi
if want ccache && ! command -v ccache >/dev/null; then
  if [[ "${CI:-}" == true && "$(uname -s)" == Linux ]]; then
    step "ccache"
    sudo apt-get install -y -q --no-install-recommends ccache >/dev/null
  else
    echo "setup: no ccache on PATH; install it yourself (this script installs it only on a Linux CI runner)" >&2; exit 2
  fi
fi
if command -v bun >/dev/null; then
  step "sync shared native sources into package targets"
  bun scripts/sync-native-shared.ts
fi
echo "setup: ready (${PARTS[*]})"
