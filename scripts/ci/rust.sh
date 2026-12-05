#!/usr/bin/env bash
# The Rust tests of every crate, with every feature.
#
# On Linux one test is left out: css-motion's `the_committed_vectors_are_what_the_code_produces`. The vectors
# (crates/css-motion/tests/vectors, read by the Swift and Kotlin players' tests too) are written on a Mac, and on a
# GitHub Linux runner (x86_64, glibc) `easing.txt` comes out different: the easing
# math goes through the platform's math library. The test runs on every Mac: locally and in the macOS jobs.
source "$(dirname "$0")/common.sh"
step "cargo test --workspace --all-features"
if [[ "$(uname -s)" == Linux ]]; then
  echo "rust: on Linux without css-motion's vectors test (see this script's header)"
  cargo test --locked --workspace --all-features -- --skip the_committed_vectors_are_what_the_code_produces
else
  cargo test --locked --workspace --all-features
fi
