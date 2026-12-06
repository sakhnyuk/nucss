# Sourced by every scripts/ci/*.sh. One job of .github/workflows/ci.yml is one of those scripts, so a local run and
# a CI run are the same command (scripts/ci/setup.sh first, in a fresh checkout).
#
#   NUC_WAIT_FILE=<lock file>   on a machine shared with measurements: wait while it exists before each heavy step
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
ROOT="$PWD"
[[ -d "$ROOT/.tools/venv/bin" ]] && export PATH="$ROOT/.tools/venv/bin:$PATH"
export NUC_BENCH_LOCK="${NUC_BENCH_LOCK:-${NUC_WAIT_FILE:-}}"
quiet() {
  [[ -n "${NUC_WAIT_FILE:-}" ]] || return 0
  while [[ -e "$NUC_WAIT_FILE" ]]; do sleep 15; done
}
step() { quiet; echo "== $*"; }
# The Android tools' environment (scripts/android-env.sh: the JDK, the SDK, the Gradle home), and on a CI runner
# Maven Central through Google's mirror for every Gradle run with that home (scripts/ci/maven-mirror.sh). A CI
# script that runs Gradle calls this instead of sourcing scripts/android-env.sh itself.
android_env() {
  source "$ROOT/scripts/android-env.sh"
  "$ROOT/scripts/ci/maven-mirror.sh"
}
need_nitro() {
  [[ -d "$ROOT/third_party/nitro-ui/packages/nitro-ui-cli" ]] || { echo "no NitroUI at third_party/nitro-ui: run scripts/ci/setup.sh" >&2; exit 2; }
}
# NUC_COMPILE_CACHE=<dir>: the C and C++ of an app build (NitroUI's runtime and Hermes, compiled from source) are
# cached in <dir> across runs. Android: ccache under CMake (CMake reads CMAKE_<LANG>_COMPILER_LAUNCHER from the
# environment). iOS: Xcode's compilation caching, its store in <dir>, set for every target through XCODE_XCCONFIG_FILE.
# Both leave the checkout's path out of the cache key, so checkouts at different paths share one <dir>. ccache:
# CCACHE_BASEDIR makes the arguments' paths relative, and CCACHE_NOHASHDIR leaves out the build directory that it
# otherwise hashes for a compile with debug information; an object from the cache then names the checkout that first
# compiled it as its debug information's build directory. Xcode: prefix mapping of the checkout to /^nucss (and of the
# SDK, the toolchain and Xcode); the debug information names /^nucss, and a debugger finds the sources after
# `settings set target.source-map /^nucss <checkout>`.
# Unset: nothing is cached. A miss only costs the compile that would have run anyway.
compile_cache() {
  [[ -n "${NUC_COMPILE_CACHE:-}" ]] || return 0
  mkdir -p "$NUC_COMPILE_CACHE"
  case "$1" in
    android)
      command -v ccache >/dev/null || { echo "NUC_COMPILE_CACHE: no ccache on PATH (scripts/ci/setup.sh ccache)" >&2; exit 2; }
      export CCACHE_DIR="$NUC_COMPILE_CACHE/ccache" CCACHE_BASEDIR="$ROOT" CCACHE_NOHASHDIR=1 \
        CCACHE_COMPILERCHECK=content CCACHE_MAXSIZE=3G
      export CMAKE_C_COMPILER_LAUNCHER=ccache CMAKE_CXX_COMPILER_LAUNCHER=ccache
      ccache --zero-stats >/dev/null
      ;;
    ios)
      mkdir -p "$ROOT/target"
      cat > "$ROOT/target/compile-cache.xcconfig" <<EOF
COMPILATION_CACHE_ENABLE_CACHING = YES
COMPILATION_CACHE_CAS_PATH = $NUC_COMPILE_CACHE/xcode-cas
CLANG_ENABLE_PREFIX_MAPPING = YES
CLANG_OTHER_PREFIX_MAPPINGS = "$ROOT=/^nucss"
SWIFT_ENABLE_PREFIX_MAPPING = YES
SWIFT_OTHER_PREFIX_MAPPINGS = "$ROOT=/^nucss"
EOF
      export XCODE_XCCONFIG_FILE="$ROOT/target/compile-cache.xcconfig"
      ;;
  esac
}
# What the cache gave: ccache's statistics, or the size of Xcode's store.
compile_cache_report() {
  [[ -n "${NUC_COMPILE_CACHE:-}" ]] || return 0
  case "$1" in
    android) ccache --show-stats ;;
    ios) echo "compile cache: $(du -sh "$NUC_COMPILE_CACHE/xcode-cas" 2>/dev/null | cut -f1) in Xcode's store" ;;
  esac
}
