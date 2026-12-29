# LANgram

A fast, lightweight, serverless local Wi-Fi messenger for **Android**, **Linux**, and **Windows**.  
Devices on the same local network discover each other automatically and communicate peer-to-peer over UDP and TCP — **no internet connection, no cloud servers, and no accounts required**.

---

## Key Features

- **Automatic Wi-Fi Discovery & Manual Connect** — instant peer discovery on the same subnet via UDP broadcast/gossip, plus manual `IP:port` connection when needed.
- **Group & Direct Messaging** — real-time **General Chat (Wi-Fi)** and 1-on-1 private chats with delivery receipts (`✓` / `✓✓`), draft auto-saving, and message/chat search.
- **Rich Message Interactions** — **Swipe-to-Reply** on chat bubbles, plus a long-press (Android) or right-click (Desktop) action menu for **emoji reactions**, **Reply**, **Copy**, **Edit**, and **Delete**.
- **Built-in Attachment Manager (Media & Files)** —
  - **Media tab:** Telegram-style in-app photo/video gallery grid on Android (with video duration badges and multi-select) and quick media picker on Desktop. Supports inline **images** (auto-compressed with full-screen viewer), **animated GIFs**, and **videos**.
  - **Files tab:** send arbitrary files (`.apk`, `.pdf`, `.zip`, documents, archives, etc. up to **25 MB**) with extension badges and file sizes.
- **Crisp Noto Color Emoji & Typography** — 48 bundled **Google Noto Color Emoji**, full 32-bit `highp` OpenGL ES glyph rendering on mobile GPUs, static `Roboto` + CJK fallback font (`DroidSansFallback`) for sharp Latin, Cyrillic, Chinese, and Japanese text.
- **Custom Profile Avatars** — pick any photo from your gallery or filesystem; avatars are cropped, cached locally, and synced automatically with peers over LAN.
- **Multilingual UI (6 Languages)** — automatic OS language detection on first launch (with English fallback) and live in-app language switching in Settings.
- **Themes & Background Notifications** — **Dark**, **Light**, and **OLED** themes with 6 accent colors, Android foreground notification service, Linux `notify-send`, and Windows Toast notifications.
- **1-Click GitHub Auto-Updater** — checks [GitHub Releases](https://github.com/Cactusoid12/LANgram/releases) and updates the app directly on Android, Linux, and Windows.
- **Headless Daemon & Multi-Profile Mode (Desktop)** — run `--daemon` in the background or `--profile <name>` to test multiple peers on one machine.

---

## Supported Languages

LANgram automatically detects your system language on first startup (falling back to **English** if your OS language is not listed) and lets you switch languages anytime in **Settings → Language**:

| Language | Code | Desktop Resource | Android Resource |
| :--- | :---: | :--- | :--- |
| **English** *(default fallback)* | `en` | `locales/en.json` | `android_res/values/strings.xml` |
| **Russian** (Русский) | `ru` | `locales/ru.json` | `android_res/values-ru/strings.xml` |
| **Spanish** (Español) | `es` | `locales/es.json` | `android_res/values-es/strings.xml` |
| **French** (Français) | `fr` | `locales/fr.json` | `android_res/values-fr/strings.xml` |
| **Simplified Chinese** (简体中文) | `zh` | `locales/zh.json` | `android_res/values-zh/strings.xml`, `values-zh-rCN/strings.xml` |
| **Japanese** (日本語) | `ja` | `locales/ja.json` | `android_res/values-ja/strings.xml` |

> **Customizing translations:** all 155 UI keys live in [`locales/*.json`](locales/). Desktop builds embed them into the single-file executable, and will also load an external `locales/<code>.json` directory placed next to the binary for quick testing without recompiling.

---

## Download & Installation

Grab the latest prebuilt binaries from **[GitHub Releases](https://github.com/Cactusoid12/LANgram/releases/latest)**:

### Android (`arm64-v8a`, Android 7.0+)
1. Download **`LANgram-share.apk`**.
2. Open the APK on your phone and allow installation from unknown sources if prompted.
3. Subsequent updates can be downloaded and installed in one tap from **Settings → Updates (GitHub)**.

### Windows (`x86_64`, Windows 10 / 11 — Portable)
1. Download **`LANgram-windows-x86_64.exe`**.
2. Run it directly — **no installer and no external DLLs required**.
3. If Windows Defender SmartScreen prompts on first network launch, allow local network access so UDP discovery works on Wi-Fi.
4. Settings and chat history are stored in `%APPDATA%\langram`.

### Linux (`x86_64`)
1. Download **`LANgram-linux`**.
2. Make it executable and launch:
   ```bash
   chmod +x LANgram-linux
   ./LANgram-linux
   ```
3. Settings and chat history are stored in `~/.config/langram`.

---

## Building from Source

### 1. Linux
Requires Rust (stable) and standard X11/Wayland + OpenGL libraries:
```bash
git clone https://github.com/Cactusoid12/LANgram.git
cd LANgram
cargo build --release --bin langram
./target/release/langram
```

### 2. Windows (`.exe`)
- **Native build on Windows (MSVC):**
  ```powershell
  cargo build --release --target x86_64-pc-windows-msvc --bin langram
  ```
  *(Note: if building outside the local Android dev environment where `vendor/` is absent, remove the `[patch.crates-io]` section from `Cargo.toml` — see [`.github/workflows/windows.yml`](.github/workflows/windows.yml).)*
- **Cross-compiling from Linux:**
  ```bash
  rustup target add x86_64-pc-windows-gnu
  rustup component add llvm-tools
  ./build_windows.sh
  # Output: target/release/LANgram-windows-x86_64.exe
  ```

### 3. Android (`.apk`)
Requires Rust target `aarch64-linux-android`, JDK 17 or 21, Android SDK (`platforms;android-33`, `build-tools;35.0.0`), and Android NDK (`26.1.10909125`):
```bash
export ANDROID_HOME="$HOME/android-sdk"
export ANDROID_NDK_ROOT="$ANDROID_HOME/ndk/26.1.10909125"
./build_apk_with_ime.sh
# Output: target/release/apk/langram.apk
```
Or run `./build_android.sh` on Debian/Ubuntu to automatically bootstrap the Android SDK/NDK and build the APK.

---

## Troubleshooting

- **Devices don't see each other on Wi-Fi:**
  - Make sure all devices are connected to the **same Wi-Fi subnet** and turn off active VPNs/proxies.
  - Check that **AP Isolation / Client Isolation** is disabled on your Wi-Fi router (guest Wi-Fi networks often isolate peers).
  - You can always connect directly by entering a peer's address (`IP:port`, shown at the bottom of the sidebar) into the manual connect field.
- **Messages or discovery blocked on Desktop:**
  - Allow LANgram through your firewall (Windows Defender Firewall or Linux `ufw`) on local UDP discovery port **`45821/udp`** and local TCP ports.
