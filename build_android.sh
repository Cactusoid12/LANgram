#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="${LANGRAM_DIR:-$HOME/langram}"
ANDROID_HOME="${ANDROID_HOME:-$HOME/android-sdk}"
SDK_PLATFORM="platforms;android-33"
BUILD_TOOLS="build-tools;33.0.2"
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
    printf '\n\033[1;31mОшибка: %s\033[0m\n' "$1" >&2
    exit 1
}

# 1. Проверка проекта и свободного места
if [[ ! -f "$PROJECT_DIR/Cargo.toml" ]]; then
    err "Не найден $PROJECT_DIR/Cargo.toml. Сначала обновите проект LANgram (или задайте LANGRAM_DIR)."
fi
if ! grep -q "\[package\.metadata\.android\]" "$PROJECT_DIR/Cargo.toml"; then
    err "В $PROJECT_DIR/Cargo.toml нет секции [package.metadata.android]. Используйте Android-версию проекта."
fi

FREE_MB="$(df -Pm "$HOME" | awk 'NR==2 {print $4}')"
if [[ "${FREE_MB:-0}" -lt 2500 ]]; then
    err "Недостаточно свободного места в $HOME (${FREE_MB} МБ). Для Android SDK/NDK и сборки нужно 5–6 ГБ."
elif [[ "${FREE_MB:-0}" -lt 6000 ]]; then
    printf '\033[1;33mВнимание: свободно %s МБ — может быть впритык для SDK/NDK и сборки.\033[0m\n' "$FREE_MB"
fi

# 2. Загрузка окружения Rust
if [[ -f "$HOME/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi
command -v rustup >/dev/null 2>&1 || err "Не найден rustup. Сначала установите Rust."
command -v cargo >/dev/null 2>&1 || err "Не найден cargo. Сначала установите Rust."

# 3. Системные пакеты (Java 17, curl, unzip, adb, сборщик)
NEED_APT=0
for cmd in curl unzip javac keytool adb cc pkg-config; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        NEED_APT=1
        break
    fi
done

if [[ "$NEED_APT" -eq 1 ]]; then
    log "Установка системных пакетов (Java 17, curl, unzip, adb)..."
    command -v sudo >/dev/null 2>&1 || err "Не найден sudo. Установите openjdk-17-jdk, curl, unzip, adb, build-essential, pkg-config вручную."
    sudo apt-get update
    sudo apt-get install -y openjdk-17-jdk curl unzip adb build-essential pkg-config
else
    log "Системные пакеты уже установлены."
fi

JAVA_HOME="$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")"
export JAVA_HOME

# 4. Android Command Line Tools
export ANDROID_HOME
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH"
mkdir -p "$HOME/.android"
touch "$HOME/.android/repositories.cfg"

if [[ ! -x "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" ]]; then
    TMP_DIR="$(mktemp -d)"
    ZIP_PATH="$TMP_DIR/cmdline-tools.zip"

    if [[ -n "$CMDLINE_ZIP" ]]; then
        [[ -f "$CMDLINE_ZIP" ]] || err "Указанный файл CMDLINE_ZIP не найден: $CMDLINE_ZIP"
        log "Используется локальный архив Command Line Tools: $CMDLINE_ZIP"
        cp "$CMDLINE_ZIP" "$ZIP_PATH"
    else
        log "Поиск свежей ссылки Android Command Line Tools..."
        STUDIO_HTML="$(curl -fsSL --retry 3 --connect-timeout 15 "https://developer.android.com/studio" || true)"
        DL_URL="$(printf '%s' "$STUDIO_HTML" | grep -oE 'https://dl\.google\.com/android/repository/commandlinetools-linux-[0-9]+_latest\.zip' | head -n 1 || true)"

        if [[ -z "$DL_URL" ]]; then
            err "Не удалось автоматически получить ссылку с developer.android.com/studio. Скачайте 'Command line tools only -> Linux' вручную и запустите:\n  CMDLINE_ZIP=/путь/к/архиву.zip $0"
        fi

        log "Скачивание: $DL_URL"
        curl -fL --retry 3 --connect-timeout 15 -o "$ZIP_PATH" "$DL_URL"
    fi

    log "Распаковка Android Command Line Tools..."
    unzip -q "$ZIP_PATH" -d "$TMP_DIR/extracted"
    [[ -x "$TMP_DIR/extracted/cmdline-tools/bin/sdkmanager" ]] || err "В архиве не найден cmdline-tools/bin/sdkmanager."

    mkdir -p "$ANDROID_HOME/cmdline-tools"
    rm -rf "$ANDROID_HOME/cmdline-tools/latest"
    mv "$TMP_DIR/extracted/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
    chmod +x "$ANDROID_HOME/cmdline-tools/latest/bin/"*
else
    log "Android Command Line Tools уже установлены."
fi

# 5. Лицензии и пакеты SDK/NDK
log "Принятие лицензий Android SDK..."
set +o pipefail
yes | sdkmanager --sdk_root="$ANDROID_HOME" --licenses >/dev/null || true
set -o pipefail

PKGS=()
[[ -d "$ANDROID_HOME/platform-tools" ]] || PKGS+=("platform-tools")
[[ -d "$ANDROID_HOME/platforms/android-33" ]] || PKGS+=("$SDK_PLATFORM")
[[ -d "$ANDROID_HOME/build-tools/33.0.2" ]] || PKGS+=("$BUILD_TOOLS")
[[ -d "$ANDROID_HOME/ndk/$NDK_VERSION" ]] || PKGS+=("$NDK_PKG")

if [[ "${#PKGS[@]}" -gt 0 ]]; then
    log "Установка пакетов SDK/NDK: ${PKGS[*]}"
    sdkmanager --sdk_root="$ANDROID_HOME" "${PKGS[@]}"
else
    log "Нужные пакеты SDK/NDK уже установлены."
fi

export ANDROID_NDK_ROOT="$ANDROID_HOME/ndk/$NDK_VERSION"
export ANDROID_NDK_HOME="$ANDROID_NDK_ROOT"
[[ -d "$ANDROID_NDK_ROOT" ]] || err "Не найдена папка NDK: $ANDROID_NDK_ROOT"

# 6. Сохранение переменных в ~/.bashrc (один раз)
if [[ -f "$HOME/.bashrc" ]] && ! grep -q "# >>> LANgram Android SDK >>>" "$HOME/.bashrc"; then
    cat <<BASHRC >> "$HOME/.bashrc"

# >>> LANgram Android SDK >>>
export ANDROID_HOME="$ANDROID_HOME"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export ANDROID_NDK_ROOT="$ANDROID_NDK_ROOT"
export ANDROID_NDK_HOME="$ANDROID_NDK_ROOT"
export JAVA_HOME="$JAVA_HOME"
export PATH="\$ANDROID_HOME/cmdline-tools/latest/bin:\$ANDROID_HOME/platform-tools:\$PATH"
# <<< LANgram Android SDK <<<
BASHRC
    log "Переменные ANDROID_HOME / NDK добавлены в ~/.bashrc."
fi

# 7. Debug keystore для подписи APK
if [[ ! -f "$HOME/.android/debug.keystore" ]]; then
    log "Создание ~/.android/debug.keystore для подписи APK..."
    keytool -genkeypair \
        -keystore "$HOME/.android/debug.keystore" \
        -storepass android -alias androiddebugkey -keypass android \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=Android Debug,O=Android,C=US" >/dev/null
fi

# 8. Rust target и cargo-apk
if ! rustup target list --installed | grep -qx "$TARGET"; then
    log "Добавление Rust-цели $TARGET..."
    rustup target add "$TARGET"
else
    log "Rust-цель $TARGET уже установлена."
fi

if ! cargo apk --version >/dev/null 2>&1; then
    log "Установка cargo-apk..."
    cargo install cargo-apk --locked || cargo install cargo-apk
else
    log "cargo-apk уже установлен."
fi

# 9. Сборка APK
log "Сборка langram.apk (первая сборка на слабом ноутбуке займёт несколько минут)..."
cd "$PROJECT_DIR"
cargo apk build --release

APK_FILE="$(find "$PROJECT_DIR/target/release/apk" -maxdepth 1 -name "*.apk" 2>/dev/null | head -n 1 || true)"
if [[ -n "$APK_FILE" ]]; then
    log "Готово! APK собран: $APK_FILE"
    ls -lh "$APK_FILE"
    printf '\nУстановка по USB (при включённой отладке по USB):\n  adb install -r "%s"\n' "$APK_FILE"
    printf 'Или просто скопируйте этот .apk на телефон и откройте его.\n'
else
    log "Сборка завершилась. Проверьте папку $PROJECT_DIR/target/release/apk/"
fi
