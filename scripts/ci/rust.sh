#!/usr/bin/env bash
# The Rust tests of every crate, with every feature.
#
# The css-motion vectors are written on a Mac. The platform math library can change the last digits in
# easing.txt, so Linux skips only its byte comparison. It still checks the file set, records and timing.
source "$(dirname "$0")/common.sh"
step "nucss-rn: zero taffy and no-default-features crates"
if cargo tree --locked -p nucss-rn | grep -iq taffy; then
  echo "rust: crates/nucss-rn must not depend on taffy" >&2
  exit 1
fi
cargo test --locked -p css-values --no-default-features
cargo test --locked -p css-paint --no-default-features
cargo test --locked -p nucss-rn --no-default-features
step "cargo test --workspace --all-features"
if [[ "$(uname -s)" == Linux ]]; then
  echo "rust: skipping only the css-motion easing.txt byte comparison on Linux"
  cargo test --locked --workspace --all-features -- --skip committed_easing_matches_platform_math
else
  cargo test --locked --workspace --all-features
fi
step "C++20 Fabric unit tests"
scripts/rn-cpp-tests.sh
