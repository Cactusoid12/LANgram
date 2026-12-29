# Changelog

All notable changes to **LANgram** are documented in this file.

---

## [v0.2.0] — 2026-12-29

### Added
- **Multilingual Interface (6 Languages):** full localization of all screens, buttons, hints, menus, notifications, file dialogs, and error messages into **English (`en`)**, **Russian (`ru`)**, **Spanish (`es`)**, **French (`fr`)**, **Simplified Chinese (`zh`)**, and **Japanese (`ja`)**.
  - Structured desktop/shared translation catalogs in `locales/*.json` (`src/i18n.rs`) and native Android resource directories `android_res/values*/strings.xml`.
  - Bundled static TrueType CJK fallback font (`DroidSansFallbackFull.ttf`) alongside `Roboto-Regular.ttf` for clean Chinese and Japanese rendering without missing-glyph boxes.
- **Automatic OS Language Detection & Live Switcher:** detects system language automatically on first launch (via Android `LocaleList` JNI, Win32 `GetUserDefaultLocaleName`, and `LC_ALL`/`LANG` on Linux) with **English** as default fallback, plus an instant language selector in **Settings**.
- **Windows Portable Port (`LANgram-windows-x86_64.exe`):**
  - Standalone 64-bit single-file Windows GUI executable requiring no installer or external runtime DLLs.
  - Native Win32 file picker dialogs via `GetOpenFileNameW` (`comdlg32.dll`) and external media/file opening via `ShellExecuteW` (`shell32.dll`).
  - Windows Toast notifications, `%APPDATA%\langram` configuration storage, `%USERPROFILE%` media/document folder scanning, and console-free (`CREATE_NO_WINDOW`) in-app GitHub auto-updater.
  - Added local cross-compilation script (`build_windows.sh`) and GitHub Actions CI workflow (`.github/workflows/windows.yml`).
- **Telegram-Style Two-Tab Attachment Manager:**
  - **Media tab:** built-in Android gallery grid powered by `MediaStore` (`LangramGallery.java`) with runtime permissions (`READ_MEDIA_IMAGES`, `READ_MEDIA_VIDEO`, Android 14+ partial access `READ_MEDIA_VISUAL_USER_SELECTED`, and legacy `READ_EXTERNAL_STORAGE`), video thumbnails with `▶ mm:ss` duration badges, numbered multi-select (`1, 2, 3...`), and direct sending without leaving the app.
  - **Files tab:** share any file up to **25 MB** (`.apk`, `.pdf`, `.zip`, documents, etc.) with colored extension badges and formatted file sizes.
- **Message Context Menu (Long-Press & Right-Click):** hold a message (~380 ms on Android) or right-click on Desktop to react with emojis, Reply, Copy text, Open media, and (for your own messages) Edit or Delete.
- **Swipe-to-Reply:** swipe left or right on any chat bubble with smooth spring resistance and reply arrow indicator (`↩`) to quote and reply.

### Fixed & Improved
- **Crisp Mobile Text Rendering (OpenGL ES `highp float`):** patched `egui_glow` vertex and fragment shaders on OpenGL ES from 16-bit `mediump float` to full 32-bit `highp float` and capped the mobile font atlas width to `2048 px`, eliminating 1–4 px UV/vertex quantization artifacts on ARM Mali and other mobile GPUs.
- **System-Only Back Navigation in Chats:** removed accidental mid-screen horizontal swipe-back so Swipe-to-Reply never conflicts with navigation; exiting chats now cleanly uses the Android system edge Back gesture, hardware Back button, or header `←` button.
- **Search Auto-Focus & Android System Keyboard:** tapping the **Search** button or the message/chat search fields immediately focuses the input and opens the Android system keyboard with `IME_ACTION_SEARCH`.

---

## [v0.1.0] — 2026-12-29

### Added
- **Media Sharing in Chats:** send and view **images** (auto-resized JPEG compression + full-screen viewer), **animated GIFs** inline, and **videos** (opened via system media player using `FileProvider`).
- **Message Replies, Search & Drafts:** quote-reply blocks in bubbles, per-chat message search and sidebar chat search, automatic per-chat message drafts, and delivery receipts (`✓` / `✓✓`).
- **OLED Theme & About Card:** added pure-black **OLED** theme alongside Dark and Light themes, smooth bubble entrance animations, informative empty states, and an **About** section in Settings.

---

## [v0.0.6] — 2026-12-29

### Improved
- **Expanded Emoji Picker:** increased the scrollable emoji catalog height by ~2.5× to match standard mobile keyboard height without shifting the message input bar.

---

## [v0.0.5] — 2026-12-29

### Added & Fixed
- **GitHub Releases Auto-Updater:** in-app update checker and 1-click downloader/installer for Android (`LangramUpdater` + `FileProvider`) and Linux.
- **Android 3-Button Navigation Insets:** added dynamic `WindowInsets` bottom padding so the chat input bar sits comfortably above classic 3-button Android navigation bars.
- **Send Button & Keyboard Switching:** replaced the placeholder thumb icon with a dedicated paper-plane **Send** button and ensured tapping the text field automatically closes the emoji panel and opens the system keyboard.

---

## [v0.0.4] — 2026-12-29

### Added & Fixed
- **Custom Profile Avatars:** select profile pictures from gallery/files with automatic circular cropping, persistence, and peer-to-peer Wi-Fi sync.
- **Bundled Google Noto Color Emoji:** added 48 high-resolution color emojis rendered identically in the picker, reactions, and chat messages on Android and Desktop.
- **Android Lifecycle & Back Gesture Fixes:** resolved ANR / white screen on app close & warm restart (`winit` `EventLoop` recreation + `START_NOT_STICKY` foreground service cleanup) and fixed Android system Back gesture navigation (`BrowserBack` -> `Escape`).

---

## [v0.0.3] — Initial Public Release
- Initial peer-to-peer LAN discovery and real-time Wi-Fi messaging for Linux and Android.
