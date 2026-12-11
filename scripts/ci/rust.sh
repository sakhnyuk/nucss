#!/usr/bin/env bash
# The Rust tests of every crate, with every feature.
#
# On Linux one test is left out: css-motion's `the_committed_vectors_are_what_the_code_produces`. The vectors
# (crates/css-motion/tests/vectors, read by the Swift and Kotlin players' tests too) are written on a Mac, and on a
# GitHub Linux runner (x86_64, glibc) `easing.txt` comes out different: the easing
# math goes through the platform's math library. The test runs on every Mac: locally and in the macOS jobs.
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
  echo "rust: on Linux without css-motion's vectors test (see this script's header)"
  cargo test --locked --workspace --all-features -- --skip the_committed_vectors_are_what_the_code_produces
else
  cargo test --locked --workspace --all-features
fi
step "C++20 Fabric unit tests"
scripts/rn-cpp-tests.sh
