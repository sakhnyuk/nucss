#!/usr/bin/env bash
# Compiles and runs standalone C++20 unit tests for `@nucss/rn` Fabric core production logic
# (`NucRnCssViewLogic.h`, `CssViewState.h`, `NucRnMetaBatch.h`, `NucRnPendingMeta.h`,
# `NucRnPureMetaIntern.h`) with `-Wall -Wextra -Werror`.
set -euo pipefail
cd "$(dirname "$0")/.."

OUT_CSS_VIEW="$(mktemp "${TMPDIR:-/tmp}/nucss_css_view_unit_test.XXXXXX")"
OUT_META_BATCH="$(mktemp "${TMPDIR:-/tmp}/nucss_meta_batch_unit_test.XXXXXX")"
trap 'rm -f "$OUT_CSS_VIEW" "$OUT_META_BATCH"' EXIT

CXX="${CXX:-$(command -v clang++ || command -v g++ || true)}"
if [[ -z "$CXX" ]]; then
  echo "rn-cpp-tests: no C++20 compiler found (tried clang++, g++)" >&2
  exit 1
fi

"$CXX" -std=c++20 -Wall -Wextra -Werror \
  -DNUC_RN_UNIT_TEST_NO_FABRIC=1 -DNUC_RN_FULL=1 \
  -I native/rn-cpp \
  -I packages/rn/cpp \
  -I crates/nucss-rn/include \
  packages/rn/cpp/test/CssViewUnitTest.cpp \
  native/rn-cpp/NucRnTargetRegistry.cpp \
  -o "$OUT_CSS_VIEW"

"$OUT_CSS_VIEW"

"$CXX" -std=c++20 -Wall -Wextra -Werror \
  -DNUC_RN_UNIT_TEST_NO_FABRIC=1 \
  -I native/rn-cpp \
  packages/rn/cpp/test/NucRnMetaBatchUnitTest.cpp \
  -o "$OUT_META_BATCH"

"$OUT_META_BATCH"
