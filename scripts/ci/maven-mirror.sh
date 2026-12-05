#!/usr/bin/env bash
# Makes Gradle resolve Maven Central through Google's mirror: copies scripts/ci/maven-central-mirror.init.gradle
# into the init.d folder of Gradle's home (GRADLE_USER_HOME, else ~/.gradle), from where Gradle loads it for every
# build run with that home.
#
#   scripts/ci/maven-mirror.sh             on a CI runner (CI=true), or with NUC_MAVEN_MIRROR=1; otherwise nothing
#   scripts/ci/maven-mirror.sh --remove    takes the file out of that home again
#
# CI's Android scripts call it through `android_env` (scripts/ci/common.sh), after scripts/android-env.sh chose the
# Gradle home. A developer's machine is left alone unless NUC_MAVEN_MIRROR=1 is set.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
HOME_DIR="${GRADLE_USER_HOME:-$HOME/.gradle}"
FILE="$HOME_DIR/init.d/nucss-maven-central-mirror.init.gradle"
if [[ "${1:-}" == --remove ]]; then
  rm -f "$FILE"
  echo "maven-mirror: removed from $HOME_DIR"
  exit 0
fi
if [[ "${CI:-}" != true && "${NUC_MAVEN_MIRROR:-0}" != 1 ]]; then exit 0; fi
mkdir -p "$HOME_DIR/init.d"
cp "$HERE/maven-central-mirror.init.gradle" "$FILE"
echo "maven-mirror: Gradle with the home $HOME_DIR resolves Maven Central through Google's mirror"
