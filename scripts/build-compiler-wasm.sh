#!/usr/bin/env bash
# Builds the CSS compiler as a WebAssembly module (crates/nuc-css-wasm, target wasm32-unknown-unknown) and puts it
# at packages/nitro-ui/bundler/nuc_css.wasm, where the bundler plugin loads it. A build product, not committed;
# it ships in the npm package, so an app author needs no Rust.
#
# The wasm32 target is never added to the shared Rust toolchain: the build uses the project's own rustup home in
# `.tools` (the one scripts/install-android-tools.sh makes; made here if missing), with the channel of
# rust-toolchain.toml. Nothing system-wide is touched; the script only adds to `.tools`.
#
#   scripts/build-compiler-wasm.sh
#   NUC_TOOLS=<dir>   where the project's tools live (default: .tools of this checkout)
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/tools-dir.sh
CHANNEL=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
TARGET=wasm32-unknown-unknown
OUT=packages/nitro-ui/bundler/nuc_css.wasm
# A CI runner's rustup is its own to change (scripts/ci/setup.sh adds the target there): it is used as it is, unless
# the project's rustup home exists.
if [ "${CI:-}" != true ] || [ -x "$NUC_TOOLS/cargo/bin/rustup" ]; then
  export RUSTUP_HOME="$NUC_TOOLS/rustup"
  export CARGO_HOME="$NUC_TOOLS/cargo"
  export PATH="$CARGO_HOME/bin:$PATH"
fi

if [ "${CI:-}" != true ] && [ ! -x "$CARGO_HOME/bin/rustup" ]; then
  DOWNLOADS="${NUC_DOWNLOADS:-$NUC_TOOLS/downloads}"
  mkdir -p "$DOWNLOADS"
  host="$(uname -m | sed 's/arm64/aarch64/')-$([ "$(uname -s)" = Darwin ] && echo apple-darwin || echo unknown-linux-gnu)"
  curl -fsSL "https://static.rust-lang.org/rustup/dist/$host/rustup-init" -o "$DOWNLOADS/rustup-init"
  expected=$(curl -fsSL "https://static.rust-lang.org/rustup/dist/$host/rustup-init.sha256" | cut -d' ' -f1)
  echo "$expected  $DOWNLOADS/rustup-init" | shasum -a 256 -c -
  chmod +x "$DOWNLOADS/rustup-init"
  "$DOWNLOADS/rustup-init" -y --no-modify-path --default-toolchain none --profile minimal
fi
rustup toolchain list | grep -q "^$CHANNEL" || rustup toolchain install "$CHANNEL" --profile minimal
rustup target list --installed --toolchain "$CHANNEL" | grep -qx "$TARGET" \
  || rustup target add "$TARGET" --toolchain "$CHANNEL"

source scripts/rust-paths.sh
nuc_remap_paths "+$CHANNEL"
cargo "+$CHANNEL" build -p nuc-css-wasm --target "$TARGET" --release
cp "${CARGO_TARGET_DIR:-target}/$TARGET/release/nuc_css_wasm.wasm" "$OUT"
echo "Built $OUT ($(wc -c < "$OUT" | tr -d ' ') bytes)"
if [ -d packages/rn-shared/metro ]; then
  RN_SHARED_OUT=packages/rn-shared/metro/nuc_css.wasm
  cp "$OUT" "$RN_SHARED_OUT"
  echo "Copied $RN_SHARED_OUT ($(wc -c < "$RN_SHARED_OUT" | tr -d ' ') bytes)"
fi
# Remove any stale duplicate left behind by older checkouts.
rm -f packages/rn-lite/metro/nuc_css.wasm
