# Source this file (`source scripts/android-env.sh`) to build nucss for Android with the project's own tools.
# Nothing here is system-wide: the JDK, the Rust toolchain with its Android targets and the Gradle home live in
# `.tools` (this checkout's, or the main checkout's for a git worktree without one); the Android SDK is the user's, with NDK
# 29.0.14206865 and CMake 3.22.1 added beside what was there (scripts/install-android-tools.sh).
#
# The shared Rust toolchain in ~/.rustup is not touched: RUSTUP_HOME and CARGO_HOME point at `.tools`, which has
# the same channel (rust-toolchain.toml) with `aarch64-linux-android`.

if [ -z "${NUC_TOOLS:-}" ]; then
  # This checkout's .tools; in a git worktree without one, the main checkout's.
  NUC_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
  NUC_TOOLS="$NUC_ROOT/.tools"
  [ -e "$NUC_TOOLS" ] || NUC_TOOLS="$(dirname "$(git -C "$NUC_ROOT" rev-parse --path-format=absolute --git-common-dir)")/.tools"
fi
export NUC_TOOLS
# Where a tool is not in .tools (a CI runner brings its own JDK and Rust), what the environment has is used.
[ -d "$NUC_TOOLS/jdk-17/Contents/Home" ] && export JAVA_HOME="$NUC_TOOLS/jdk-17/Contents/Home"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export ANDROID_NDK_VERSION=29.0.14206865
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$ANDROID_NDK_VERSION"
if [ -x "$NUC_TOOLS/cargo/bin/rustup" ]; then
  export RUSTUP_HOME="$NUC_TOOLS/rustup"
  export CARGO_HOME="$NUC_TOOLS/cargo"
  PATH="$CARGO_HOME/bin:$PATH"
fi
[ -d "$NUC_TOOLS" ] && export GRADLE_USER_HOME="$NUC_TOOLS/gradle-home"
# The lowest API NitroUI supports (minSdk 26): the engine's linker target for the cdylib.
export NUC_ANDROID_API=26
export PATH="${JAVA_HOME:+$JAVA_HOME/bin:}$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
