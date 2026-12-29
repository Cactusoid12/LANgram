#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="${LANGRAM_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)}"
ANDROID_HOME="${ANDROID_HOME:-$HOME/android-sdk}"
SDK_PLATFORM="platforms;android-33"
BUILD_TOOLS="build-tools;35.0.0"
NDK_VERSION="26.1.10909125"
NDK_PKG="ndk;${NDK_VERSION}"
TARGET="aarch64-linux-android"
CMDLINE_ZIP="${CMDLINE_ZIP:-}"
TMP_DIR=""

cleanup() {
    if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT

log() {
    printf '\n\033[1;34m==> %s\033[0m\n' "$1"
}

err() {
    printf '\n\033[1;31mError: %s\033[0m\n' "$1" >&2
    exit 1
}

# 1. Verify project directory and available disk space
if [[ ! -f "$PROJECT_DIR/Cargo.toml" ]]; then
    err "$PROJECT_DIR/Cargo.toml not found. Clone LANgram first or set LANGRAM_DIR."
fi

FREE_MB="$(df -Pm "$HOME" | awk 'NR==2 {print $4}')"
if [[ "${FREE_MB:-0}" -lt 2500 ]]; then
    err "Insufficient free disk space in $HOME (${FREE_MB} MB). At least 5-6 GB is recommended for Android SDK/NDK."
fi

# 2. Load Rust toolchain environment
if [[ -f "$HOME/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi
command -v rustup >/dev/null 2>&1 || err "rustup not found. Please install Rust first (https://rustup.rs)."
command -v cargo >/dev/null 2>&1 || err "cargo not found. Please install Rust first."

# 3. Check system packages (JDK, curl, unzip, zip, adb, C toolchain)
NEED_APT=0
for cmd in curl unzip zip javac keytool adb cc pkg-config; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        NEED_APT=1
        break
    fi
done

if [[ "$NEED_APT" -eq 1 ]]; then
    log "Installing required system packages (OpenJDK, curl, unzip, zip, adb)..."
    command -v sudo >/dev/null 2>&1 || err "sudo not found. Install default-jdk, curl, unzip, zip, adb, build-essential, pkg-config manually."
    sudo apt-get update
    sudo apt-get install -y default-jdk curl unzip zip adb build-essential pkg-config
else
    log "System packages are already installed."
fi

JAVA_HOME="$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")"
export JAVA_HOME

# 4. Install Android Command Line Tools if missing
export ANDROID_HOME
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH"
mkdir -p "$HOME/.android"
touch "$HOME/.android/repositories.cfg"

if [[ ! -x "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" ]]; then
    TMP_DIR="$(mktemp -d)"
    ZIP_PATH="$TMP_DIR/cmdline-tools.zip"

    if [[ -n "$CMDLINE_ZIP" ]]; then
        [[ -f "$CMDLINE_ZIP" ]] || err "CMDLINE_ZIP file not found: $CMDLINE_ZIP"
        log "Using local Command Line Tools archive: $CMDLINE_ZIP"
        cp "$CMDLINE_ZIP" "$ZIP_PATH"
    else
        log "Fetching latest Android Command Line Tools URL..."
        STUDIO_HTML="$(curl -fsSL --retry 3 --connect-timeout 15 "https://developer.android.com/studio" || true)"
        DL_URL="$(printf '%s' "$STUDIO_HTML" | grep -oE 'https://dl\.google\.com/android/repository/commandlinetools-linux-[0-9]+_latest\.zip' | head -n 1 || true)"

        if [[ -z "$DL_URL" ]]; then
            err "Could not auto-detect download URL. Download 'Command line tools only -> Linux' manually and run:\n  CMDLINE_ZIP=/path/to/archive.zip $0"
        fi

        log "Downloading: $DL_URL"
        curl -fL --retry 3 --connect-timeout 15 -o "$ZIP_PATH" "$DL_URL"
    fi

    log "Extracting Android Command Line Tools..."
    unzip -q "$ZIP_PATH" -d "$TMP_DIR/extracted"
    [[ -x "$TMP_DIR/extracted/cmdline-tools/bin/sdkmanager" ]] || err "cmdline-tools/bin/sdkmanager not found in archive."

    mkdir -p "$ANDROID_HOME/cmdline-tools"
    rm -rf "$ANDROID_HOME/cmdline-tools/latest"
    mv "$TMP_DIR/extracted/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
    chmod +x "$ANDROID_HOME/cmdline-tools/latest/bin/"*
else
    log "Android Command Line Tools are already installed."
fi

# 5. Accept SDK licenses and install required SDK/NDK packages
log "Accepting Android SDK licenses..."
set +o pipefail
yes | sdkmanager --sdk_root="$ANDROID_HOME" --licenses >/dev/null || true
set -o pipefail

PKGS=()
[[ -d "$ANDROID_HOME/platform-tools" ]] || PKGS+=("platform-tools")
[[ -d "$ANDROID_HOME/platforms/android-33" ]] || PKGS+=("$SDK_PLATFORM")
[[ -d "$ANDROID_HOME/build-tools/35.0.0" ]] || PKGS+=("$BUILD_TOOLS")
[[ -d "$ANDROID_HOME/ndk/$NDK_VERSION" ]] || PKGS+=("$NDK_PKG")

if [[ "${#PKGS[@]}" -gt 0 ]]; then
    log "Installing SDK/NDK packages: ${PKGS[*]}"
    sdkmanager --sdk_root="$ANDROID_HOME" "${PKGS[@]}"
else
    log "Required SDK/NDK packages are already installed."
fi

export ANDROID_NDK_ROOT="$ANDROID_HOME/ndk/$NDK_VERSION"
export ANDROID_NDK_HOME="$ANDROID_NDK_ROOT"
[[ -d "$ANDROID_NDK_ROOT" ]] || err "NDK directory not found: $ANDROID_NDK_ROOT"

# 6. Ensure debug keystore exists if no custom release keystore is configured
if [[ ! -f "$PROJECT_DIR/.signing.env" && ! -f "$HOME/.android/debug.keystore" ]]; then
    log "Creating ~/.android/debug.keystore for APK signing..."
    keytool -genkeypair \
        -keystore "$HOME/.android/debug.keystore" \
        -storepass android -alias androiddebugkey -keypass android \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=Android Debug,O=Android,C=US" >/dev/null
fi

# 7. Ensure Rust Android target is installed
if ! rustup target list --installed | grep -qx "$TARGET"; then
    log "Adding Rust target $TARGET..."
    rustup target add "$TARGET"
else
    log "Rust target $TARGET is already installed."
fi

# 8. Build signed APK with Java helpers & localized resources
log "Building LANgram APK..."
cd "$PROJECT_DIR"
bash "$PROJECT_DIR/build_apk_with_ime.sh"

APK_FILE="$PROJECT_DIR/target/release/apk/langram.apk"
if [[ -f "$APK_FILE" ]]; then
    log "Done! APK built at: $APK_FILE"
    ls -lh "$APK_FILE"
    printf '\nInstall over USB (with USB debugging enabled):\n  adb install -r "%s"\n' "$APK_FILE"
fi
