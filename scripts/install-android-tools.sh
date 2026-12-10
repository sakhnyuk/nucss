#!/usr/bin/env bash
# Installs what an Android build of nucss needs, without touching anything system-wide (see
# scripts/android-env.sh). Idempotent: each step is skipped when its result is already there. Additive only: nothing
# already installed is removed or changed.
#
# - JDK 17 (Eclipse Temurin, checksum verified) into $NUC_TOOLS/jdk-17
# - rustup into $NUC_TOOLS/rustup + $NUC_TOOLS/cargo, the channel of rust-toolchain.toml with aarch64-linux-android
# - NDK 29.0.14206865 and CMake 3.22.1 into the Android SDK through sdkmanager (beside what is there)
# - the AVD `nuc-android`: Android 36 (Google APIs, arm64-v8a), 1320x2868 at 480 dpi = 440x956 dp, the size of the
#   iOS screenshots in docs/screens/
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-env.sh
CHANNEL=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
DOWNLOADS="${NUC_DOWNLOADS:-$NUC_TOOLS/downloads}"
mkdir -p "$NUC_TOOLS" "$DOWNLOADS"

# JDK 17
if [ ! -x "${JAVA_HOME:-}/bin/java" ] && [ -x "$NUC_TOOLS/jdk-17/Contents/Home/bin/java" ]; then
  export JAVA_HOME="$NUC_TOOLS/jdk-17/Contents/Home" PATH="$NUC_TOOLS/jdk-17/Contents/Home/bin:$PATH"
fi
if [ ! -x "${JAVA_HOME:-}/bin/java" ]; then
  meta="$DOWNLOADS/temurin-17.json"
  curl -fsSL 'https://api.adoptium.net/v3/assets/latest/17/hotspot?architecture=aarch64&image_type=jdk&os=mac&vendor=eclipse' -o "$meta"
  link=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["binary"]["package"]["link"])' "$meta")
  sum=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["binary"]["package"]["checksum"])' "$meta")
  curl -fsSL "$link" -o "$DOWNLOADS/jdk-17.tar.gz"
  echo "$sum  $DOWNLOADS/jdk-17.tar.gz" | shasum -a 256 -c -
  rm -rf "$DOWNLOADS/jdk-17" && mkdir -p "$DOWNLOADS/jdk-17"
  tar -xzf "$DOWNLOADS/jdk-17.tar.gz" -C "$DOWNLOADS/jdk-17" --strip-components 1
  rm -rf "$NUC_TOOLS/jdk-17" && mv "$DOWNLOADS/jdk-17" "$NUC_TOOLS/jdk-17"
  rm -f "$DOWNLOADS/jdk-17.tar.gz"
  export JAVA_HOME="$NUC_TOOLS/jdk-17/Contents/Home" PATH="$NUC_TOOLS/jdk-17/Contents/Home/bin:$PATH"
fi
"$JAVA_HOME/bin/java" -version 2>&1 | sed -n 1p

# Rust: a separate rustup home with the project's channel and the Android target
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
  curl -fsSL https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init -o "$DOWNLOADS/rustup-init"
  expected=$(curl -fsSL https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init.sha256 | cut -d' ' -f1)
  echo "$expected  $DOWNLOADS/rustup-init" | shasum -a 256 -c -
  chmod +x "$DOWNLOADS/rustup-init"
  "$DOWNLOADS/rustup-init" -y --no-modify-path --default-toolchain none --profile minimal
fi
rustup toolchain list | grep -q "^$CHANNEL" || rustup toolchain install "$CHANNEL" --profile minimal
# arm64-v8a for phones and the emulator on Apple silicon; x86_64 for emulators on Intel hosts and CI (a NitroUI
# app's default build is for both).
for target in aarch64-linux-android x86_64-linux-android; do
  rustup target list --installed --toolchain "$CHANNEL" | grep -q "^$target\$" \
    || rustup target add "$target" --toolchain "$CHANNEL"
done
rustc "+$CHANNEL" -vV | sed -n 1,2p

# NDK 29 and CMake 3.22.1 beside what the SDK has
yes | sdkmanager --licenses >/dev/null 2>&1 || true
[ -d "$ANDROID_NDK_HOME" ] || sdkmanager --install "ndk;$ANDROID_NDK_VERSION"
[ -x "$ANDROID_HOME/cmake/3.22.1/bin/cmake" ] || sdkmanager --install "cmake;3.22.1"

# The AVD
if ! avdmanager list avd -c 2>/dev/null | grep -qx nuc-android; then
  echo no | avdmanager create avd -n nuc-android -k 'system-images;android-36;google_apis;arm64-v8a' -d pixel_9_pro_xl
  config="$HOME/.android/avd/nuc-android.avd/config.ini"
  sed -i '' -e '/^hw.lcd.width=/d' -e '/^hw.lcd.height=/d' -e '/^hw.lcd.density=/d' -e '/^skin.name=/d' \
    -e '/^skin.path=/d' -e '/^hw.keyboard=/d' -e '/^hw.gpu.enabled=/d' -e '/^hw.gpu.mode=/d' "$config"
  cat >>"$config" <<'EOF'
hw.lcd.width=1320
hw.lcd.height=2868
hw.lcd.density=480
skin.name=1320x2868
skin.path=_no_skin
hw.keyboard=yes
hw.gpu.enabled=yes
hw.gpu.mode=host
EOF
fi
echo "Android tools ready in $NUC_TOOLS and $ANDROID_HOME"
