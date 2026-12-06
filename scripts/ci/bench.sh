#!/usr/bin/env bash
# nuc-bench's quick run and its replay check (docs/internals/BENCH.md): every frame of every scenario right, and the
# replay bit-equal to the harnesses' frames at export. On a shared runner the timings mean nothing: only the exit
# status (frames and values) gates. Needs Rust (scripts/ci/setup.sh rust) and Bun; no NitroUI, no Chrome.
source "$(dirname "$0")/common.sh"
step "nuc-bench quick"
scripts/nuc-bench
step "nuc-bench verify"
scripts/nuc-bench verify
