#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ANDROID_HOME="${ANDROID_HOME:-$HOME/android-sdk}"
NDK_DIR="${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/26.1.10909125}"
if [[ -d "$ANDROID_HOME/build-tools/35.0.0" ]]; then
    BUILD_TOOLS="$ANDROID_HOME/build-tools/35.0.0"
elif [[ -d "$ANDROID_HOME/build-tools/34.0.0" ]]; then
    BUILD_TOOLS="$ANDROID_HOME/build-tools/34.0.0"
else
    BUILD_TOOLS="$ANDROID_HOME/build-tools/33.0.2"
fi
ANDROID_JAR="$ANDROID_HOME/platforms/android-33/android.jar"
if [[ -f "$PROJECT_DIR/.signing.env" ]]; then
    # shellcheck disable=SC1091
    source "$PROJECT_DIR/.signing.env"
fi
KEYSTORE="${LANGRAM_KEYSTORE:-${HOME}/.android/debug.keystore}"
KEY_ALIAS="${LANGRAM_KEY_ALIAS:-androiddebugkey}"
KEY_PASS="${LANGRAM_KEY_PASS:-android}"
OUT_DIR="$PROJECT_DIR/target/release/apk"
WORK_DIR="$PROJECT_DIR/target/android_ime_build"

export ANDROID_HOME
export ANDROID_NDK_ROOT="$NDK_DIR"
export ANDROID_NDK_HOME="$NDK_DIR"
export PATH="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android24-clang"

echo "==> 1. Building Rust cdylib for aarch64-linux-android..."
cd "$PROJECT_DIR"
cargo build --release --target aarch64-linux-android --lib

echo "==> 2. Compiling LangramIme.java -> classes.dex..."
rm -rf "$WORK_DIR"
mkdir -p "$WORK_DIR/classes" "$WORK_DIR/dex" "$WORK_DIR/res_compiled" "$WORK_DIR/pkg/lib/arm64-v8a" "$OUT_DIR"

javac --release 8 \
    -classpath "$ANDROID_JAR" \
    -d "$WORK_DIR/classes" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramIme.java" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramNotify.java" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramBgService.java" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramPickerActivity.java" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramGallery.java" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramUpdater.java" \
    "$PROJECT_DIR/android_java/com/langram/app/LangramUpdateProvider.java"

"$BUILD_TOOLS/d8" \
    --min-api 24 \
    --lib "$ANDROID_JAR" \
    --output "$WORK_DIR/dex" \
    "$WORK_DIR/classes/com/langram/app/"*.class

echo "==> 3. Compiling resources & linking APK with aapt2..."
"$BUILD_TOOLS/aapt2" compile --dir "$PROJECT_DIR/android_res" -o "$WORK_DIR/res.zip"
"$BUILD_TOOLS/aapt2" link \
    -I "$ANDROID_JAR" \
    --manifest "$PROJECT_DIR/android_manifest/AndroidManifest.xml" \
    -o "$WORK_DIR/base.apk" \
    "$WORK_DIR/res.zip"

echo "==> 4. Adding classes.dex and liblangram.so..."
cp "$WORK_DIR/dex/classes.dex" "$WORK_DIR/pkg/classes.dex"
cp "$PROJECT_DIR/target/aarch64-linux-android/release/liblangram.so" "$WORK_DIR/pkg/lib/arm64-v8a/liblangram.so"
cp "$WORK_DIR/base.apk" "$WORK_DIR/unsigned.apk"
(cd "$WORK_DIR/pkg" && zip -q -r "$WORK_DIR/unsigned.apk" classes.dex lib/arm64-v8a/liblangram.so)

echo "==> 5. Aligning & signing APK..."
"$BUILD_TOOLS/zipalign" -f 4 "$WORK_DIR/unsigned.apk" "$OUT_DIR/langram-unaligned.apk"
"$BUILD_TOOLS/apksigner" sign \
    --ks "$KEYSTORE" \
    --ks-pass "pass:$KEY_PASS" \
    --key-pass "pass:$KEY_PASS" \
    --ks-key-alias "$KEY_ALIAS" \
    --out "$OUT_DIR/langram.apk" \
    "$OUT_DIR/langram-unaligned.apk"

"$BUILD_TOOLS/apksigner" verify "$OUT_DIR/langram.apk"
ls -lh "$OUT_DIR/langram.apk"
echo "==> Done: $OUT_DIR/langram.apk"
