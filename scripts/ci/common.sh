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
