#!/usr/bin/env bash
# Compiles and runs standalone C++20 unit tests for `@nucss/rn` Fabric core production logic
# (`NucRnCssViewLogic.h` + `CssViewState.h`) with `-Wall -Wextra -Werror`.
set -euo pipefail
cd "$(dirname "$0")/.."

OUT_BIN="$(mktemp "${TMPDIR:-/tmp}/nucss_css_view_unit_test.XXXXXX")"
trap 'rm -f "$OUT_BIN"' EXIT

CXX="${CXX:-$(command -v clang++ || command -v g++ || true)}"
if [[ -z "$CXX" ]]; then
  echo "rn-cpp-tests: no C++20 compiler found (tried clang++, g++)" >&2
  exit 1
fi

"$CXX" -std=c++20 -Wall -Wextra -Werror \
  -DNUC_RN_UNIT_TEST_NO_FABRIC=1 \
  -I packages/rn/cpp \
  -I native/rn-cpp \
  -I crates/nucss-rn/include \
  packages/rn/cpp/test/CssViewUnitTest.cpp \
  -o "$OUT_BIN"

"$OUT_BIN"
