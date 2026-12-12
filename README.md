# RustApp v2.0

<p align="center">
  <strong>Ultra-fast, native-protocol WhatsApp desktop client built with Rust + Tauri v2</strong>
</p>

<p align="center">
  Direct WhatsApp companion protocol (<code>whatsapp-rust</code>) · Encrypted Local SQLite Archive · 10 Pixel-Perfect Themes · 8 Languages · Sticker Studio · In-App Video Trimmer · Two-Way Translate
</p>

---

## Why RustApp v2.0?

RustApp v2.0 replaces heavy browser-wrapped WhatsApp Web tabs with a **100% custom desktop UI** powered directly by the **Rust WhatsApp multi-device protocol (`whatsapp-rust`)**:

- **Zero `web.whatsapp.com` overhead:** Multiple WhatsApp accounts run concurrently in pure Rust using a fraction of the RAM.
- **Encrypted Local Message Archive (SQLite + AES-256-GCM):** Your messages are stored locally and encrypted with a 256-bit key sealed by **Windows DPAPI** (or `0600` private key on Linux/macOS), enabling **instant offline full-text search**.
- **100% Custom Pixel-Perfect UI:** Every theme, bubble, scrollbar, and modal is natively styled—never broken by upstream web CSS changes.

---

## Key Features

### Multi-Account & Navigation
- **Discord/Ferdium-style Account Rail:** Switch accounts in 0 ms with per-account color tags, live connection status dots, and unread badges.
- **QR Code & Phone Number Pairing:** Link accounts via crisp SVG QR code or 8-character phone pairing code.
- **Command Palette (`Ctrl+K`):** Jump to any chat, account, theme, or tool without lifting your hands from the keyboard.

### Appearance & Localization
- **10 Built-In Themes:** Default, **OLED Pure Black**, Midnight Blue, Nord, Dracula, Forest Green, Sunset, Espresso, Soft Light, and Oceanic.
- **Compact Mode & Live Custom CSS:** Narrowed chat list and a live custom CSS editor.
- **8 Languages (with RTL support):** Türkçe (`tr`), English (`en`), Español (`es`), Português (`pt-BR`), Deutsch (`de`), Français (`fr`), العربية (`ar` RTL), Bahasa Indonesia (`id`).

### Media & Creative Studio
- **Sticker Studio:** Turn any image or GIF into a **512×512 WebP WhatsApp Sticker** with square/circle crop, custom border color, text overlay, and a local saved sticker collection.
- **In-App Video Trimmer:** Preview and trim video start/end segments right inside RustApp before sending.
- **Quick Voice Clips Panel:** Record from your microphone or upload audio clips to send in one click as voice notes (PTT).
- **Voice Message Controls:** Custom playback speeds (`1x`, `1.25x`, `1.5x`, `1.75x`, `2x`, `2.5x`) and one-click download.

### Productivity & Privacy
- **Two-Way In-Chat Translation:** Translate incoming messages inline AND translate your outgoing draft directly in the composer (`Ctrl+Shift+T`).
- **Quick Replies (`/snippets`):** Define local shortcuts like `/iban`, `/adres`, `/selam` with autocomplete and `Tab` expansion.
- **Multi-Message Cross-Copy & Chat Export:** Select multiple messages to copy cleanly, or export any conversation to `.txt`, `.html`, or `.zip`.
- **Per-Chat Lock & Hidden Chats:** Lock sensitive chats behind an Argon2id PIN (hiding previews from search & notifications) and toggle hidden chats.
- **App Lock (Argon2id + Windows Hello), Privacy Blur (`Ctrl+Shift+P`), Boss Key, DND Quiet Hours & HTTP/SOCKS5 Proxy.**

---

## Installation

Download the latest installer for **Windows** (`.exe` / `.msi`), **macOS** (`.dmg`), or **Linux** (`.AppImage` / `.deb` / `.rpm`) from the [Releases](https://github.com/Higgstor/RustApp/releases) page.

---

## Building from Source

### Prerequisites
- Rust `1.95+` (`rustup`)
- Node.js `20+`
- **Windows:** Visual Studio 2022 C++ Build Tools (MSVC)
- **Linux:** `libwebkit2gtk-4.1-dev`, `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`

```bash
cd src-tauri
cargo test --locked
npx @tauri-apps/cli@2 build
```

---

## Disclaimer

RustApp is an independent open-source project and is not affiliated with, endorsed by, or connected to WhatsApp LLC or Meta Platforms, Inc. Using an unofficial companion protocol is at your own discretion.

## License

MIT License — see [LICENSE](LICENSE).
