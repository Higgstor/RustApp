# RustApp

A fast, lightweight, privacy-focused desktop client for WhatsApp Web built with **Rust + Tauri v2** for Windows, macOS, and Linux.

## Key Features

- **Discord / Ferdium-Style Account Sidebar**: Slim left vertical rail displaying all your WhatsApp accounts at a glance with profile avatars, custom color tags, and live unread badges.
- **10 Built-In Themes + Compact Mode + Custom CSS**: Switch instantly between 10 themes — including **OLED Pure Black**, Midnight Blue, Nord, Dracula, Forest Green, Sunset, Espresso, Soft Light, and Oceanic — narrow the chat list with Compact Mode, or inject your own custom CSS live.
- **Quick Replies / Snippets**: Define local shortcuts like `/iban`, `/adres`, or `/selam` and expand them automatically in the chat box using `Space` or `Tab` (with live inline autocomplete).
- **In-Chat Quick Translate**: Translate any message or highlighted text directly inside WhatsApp without leaving the app (proxied safely through Rust).
- **Local Chat Notes & Reminders (Mini-CRM)**: Attach private notes and timed desktop reminders to any contact or group chat, stored 100% locally on your device.
- **Voice Message Download & Custom Speeds**: Play voice notes at `1x`, `1.25x`, `1.5x`, `1.75x`, `2x`, or `2.5x` speed and download them in one click.
- **8 Interface Languages**: English, Türkçe, Español, Português (Brasil), Deutsch, Français, العربية (RTL), and Bahasa Indonesia — auto-detected from your OS or switchable live.
- **Privacy & Security**: Password & biometric App Lock (Windows Hello / Touch ID / Polkit), instant Privacy Blur (`Ctrl+Shift+P`), per-account notification controls, Do Not Disturb schedule, and HTTP/SOCKS5 proxy support.

## Download & Install

Pre-built installers for **Windows (`.exe` / `.msi`)**, **macOS (`.dmg`)**, and **Linux (`.AppImage` / `.deb` / `.rpm`)** are available on the [Releases](https://github.com/Higgstor/RustApp/releases) page.

## Build from Source

Prerequisites: **Rust** (1.90+), **Node.js**, and platform WebView build dependencies (Visual Studio C++ Build Tools on Windows, Xcode Command Line Tools on macOS, or `libwebkit2gtk-4.1-dev` on Linux).

```bash
# Run Rust checks and unit tests
cd src-tauri
cargo check
cargo test --locked

# Build Windows installer (NSIS setup.exe)
npx @tauri-apps/cli@2 build --bundles nsis
```

## License

Licensed under the [MIT License](LICENSE).  
Copyright (c) 2026 Haktan Berke Selen.
