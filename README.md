<div align="center">

<img src="./public/simpan-icon.svg" alt="Simpan App Icon" width="92" height="92" />

# Simpan

**Fast, lightweight, privacy-first desktop downloader for public (non-DRM) video and audio across 7 social platforms.**

Built with **Tauri v2**, **Rust**, **React 19**, **TypeScript**, **`yt-dlp`**, and **`FFmpeg`** — 100% local, no accounts, no cloud, no telemetry.

<p>
  <a href="https://github.com/doaibu0000000/Simpan/releases/latest">
    <img src="https://img.shields.io/github/v/release/doaibu0000000/Simpan?style=flat-square&color=0284c7&label=release" alt="Latest Release" />
  </a>
  <a href="https://github.com/doaibu0000000/Simpan/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/doaibu0000000/Simpan/ci.yml?branch=main&style=flat-square&label=CI" alt="CI Status" />
  </a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-334155?style=flat-square" alt="Platforms" />
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=111" alt="Rust" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=111" alt="React 19" />
  <a href="./LICENSE">
    <img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" />
  </a>
</p>

<p>
  <a href="#supported-platforms">Supported Platforms</a> &middot;
  <a href="#features">Features</a> &middot;
  <a href="#installation">Installation</a> &middot;
  <a href="#development">Development</a> &middot;
  <a href="./docs/USER_GUIDE.md">User Guide</a> &middot;
  <a href="./docs/ARCHITECTURE.md">Architecture</a>
</p>

<br />

<img src="./docs/assets/simpan-preview.png" alt="Simpan Minimalist Dark UI" width="420" />

</div>

---

## Supported Platforms

Simpan automatically detects, validates, and normalizes public URLs (including short links and share links) while stripping tracking query parameters (`si`, `igsh`, `mibextid`, `s`, `is_from_webapp`, etc.):

| Platform | Supported Content | Short Links & Highlights |
| --- | --- | --- |
| **TikTok** | Vertical 9:16 videos (MP4 H.264), public sounds (MP3/M4A) | `vm.tiktok.com`, `vt.tiktok.com`, clean audio naming |
| **YouTube** | Videos up to 4K, Shorts, Audio MP3/M4A, public subtitles, playlists | `youtu.be`, `.SRT` & embedded CC, interactive **Playlist Picker** |
| **Instagram** | Reels & multi-clip Carousel posts | `/share/` links, selective **Multi-Media Picker** (`--playlist-items`) |
| **Facebook** | Watch, Reels, public page videos & short clips | `fb.watch`, automatic title fallback cleanup |
| **X (Twitter)** | Public videos & animated GIFs | `x.com` & `twitter.com`, clean filename sanitization |
| **Pinterest** | Public Video Pins & animated GIFs | `pin.it`, title & description fallback |
| **Threads** | Single videos & multi-media posts | `threads.com` & `threads.net`, **Multi-Media Picker** |

---

## Features

### Media Inspection & Format Control
- **Live URL Detection:** Instant platform badges, context chips (`Playlist`, `Carousel`, `Short Link`), and automatic rejection of lookalike domains or non-media pages.
- **Rich Preview & Quality Presets:** View thumbnail, creator, and duration before downloading; choose `Best`, `1080p`, `720p`, `480p`, `Audio MP3`, `Audio M4A`, or pick a specific `yt-dlp` format ID.
- **FFmpeg Audio & Subtitles:** Extract MP3/M4A with selectable bitrate (`VBR 0`, `320`, `192`, `128 kbps`), embedded metadata and cover art, plus public `.SRT` or embedded subtitles.

### Batch, Playlists & Concurrent Queue
- **Multiple Input Modes:** Single URL, multi-line **Batch** paste (with `#` comments and automatic deduplication), **YouTube Playlist Picker**, and **Multi-Media Picker** for Instagram Carousels & Threads.
- **Async Parallel Queue:** Rust Tokio queue bounded by `Semaphore` (`1–6` concurrent downloads, default `2`) with live progress bars (percentage, speed, bytes, ETA, FFmpeg muxing state).
- **Clean Task Controls:** Cancel queued or running downloads (cleanly terminating the `yt-dlp` child process), Retry failed jobs, Open File, Reveal in Folder, and cross-tab Toast notifications.

### Local Storage, Network & Productivity
- **100% Local Persistence:** Settings (`settings.json`) and searchable download history (`history.json`, up to 500 entries with 7-platform filters & one-click re-download) are stored atomically on your device.
- **Dependency Doctor & `yt-dlp` Updater:** Detects `yt-dlp` and `FFmpeg`, guides per-OS installation, checks `yt-dlp` CalVer freshness, and triggers updates directly from the app.
- **Optional Network Controls:** Configure `--limit-rate` (e.g., `500K`, `2M`, `10M`) and `--proxy` (`http://`, `https://`, `socks4://`, `socks5://`, `socks5h://`) with automatic credential redaction in diagnostic exports.
- **Keyboard-First & Accessible:** Dark/Light/System themes, opt-in clipboard link detector (off by default), global shortcuts (`Ctrl/⌘+1..4`, `Ctrl/⌘+V`, `Ctrl/⌘+K`, `?`, `Esc`), and WAI-ARIA keyboard navigation.

---

## Installation

### 1. Download Simpan

Grab the latest prebuilt installer for your OS from [**GitHub Releases**](https://github.com/doaibu0000000/Simpan/releases/latest):

| OS | Installer Format | Architecture / Notes |
| --- | --- | --- |
| **Windows** | `.exe` (NSIS) / `.msi` | x64 (`yt-dlp` + `FFmpeg` via `winget`) |
| **macOS** | `.dmg` | Apple Silicon (`aarch64`) & Intel (`x86_64`) |
| **Linux** | `.AppImage` / `.deb` | x64 |
| **Android** | `.apk` | Android 7.0+ (`arm64-v8a` & `armeabi-v7a`, `yt-dlp` & `FFmpeg` bundled inside — no extra setup!) |

### 2. Install Local Dependencies (`yt-dlp` & `FFmpeg`)

Simpan uses system `yt-dlp` and `FFmpeg` binaries available on your `PATH`. The built-in **Dependency Doctor** verifies both at startup.

<details open>
<summary><strong>Windows (winget)</strong></summary>

```powershell
winget install yt-dlp.yt-dlp
winget install Gyan.FFmpeg
```

</details>

<details>
<summary><strong>macOS (Homebrew)</strong></summary>

```bash
brew install yt-dlp ffmpeg
```

</details>

<details>
<summary><strong>Linux (Debian / Ubuntu)</strong></summary>

```bash
sudo apt update && sudo apt install -y ffmpeg
pipx install yt-dlp
```

</details>

---

## Development

### Prerequisites

- **Rust & Cargo** (stable toolchain)
- **Node.js 20+** and **npm** *(on Windows PowerShell with strict ExecutionPolicy, use `npm.cmd`)*
- **`yt-dlp`** and **`FFmpeg`** on `PATH`
- **Linux only (Tauri v2 system libraries):**
  ```bash
  sudo apt install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libgtk-3-dev
  ```

### Quick Start

```bash
# 1. Clone the repository
git clone https://github.com/doaibu0000000/Simpan.git
cd Simpan

# 2. Install frontend dependencies
npm install

# 3. Launch the Tauri desktop app in development mode
npm run tauri dev
```

*(Optional: preview the React UI alone in a browser with interactive mock data via `npm run dev`.)*

### Testing & Building

```bash
# Frontend typecheck, unit tests (Vitest + Testing Library), and production bundle
npm run typecheck
npm test
npm run build

# Rust backend lint (Clippy) and unit + integration test suite
cargo clippy --all-targets --manifest-path src-tauri/Cargo.toml -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# Build native desktop installers (NSIS/MSI, DMG, DEB/AppImage)
npm run build:desktop
```

*(To regenerate all platform icons after editing `public/simpan-icon.svg`, run `npm run icons:generate`.)*

---

## Project Structure

```text
Simpan/
├── .github/workflows/       # CI (frontend + Rust tests/clippy) & cross-OS release pipeline
├── docs/
│   ├── ARCHITECTURE.md      # System architecture, IPC commands/events, and design decisions
│   └── USER_GUIDE.md        # End-to-end user manual, shortcuts, and troubleshooting
├── public/
│   └── simpan-icon.svg      # Vector app icon source
├── src/                     # Frontend (React 19 + TypeScript + Vite)
│   ├── components/          # Reusable UI components & top-level views (Download, Queue, History, Settings)
│   ├── hooks/               # Custom hooks (Tauri events, clipboard watcher, keyboard shortcuts, theme, toasts)
│   ├── lib/                 # Tauri IPC wrappers, settings validation, formatters, diagnostics, preview fixtures
│   └── types/               # TypeScript domain contracts mirrored 1:1 with Rust structs
└── src-tauri/               # Backend (Rust + Tauri v2)
    ├── src/
    │   ├── commands/        # Tauri IPC command handlers
    │   └── core/            # Domain logic: platform parsers, yt-dlp/FFmpeg engine, async queue, JSON storage
    └── tests/               # Rust integration tests (7-platform matrix, queue/storage, bundle config)
```

For a deeper look at how the React frontend communicates with the Rust backend, see [**docs/ARCHITECTURE.md**](./docs/ARCHITECTURE.md).

---

## Privacy & Usage Scope

> [!IMPORTANT]
> Simpan is strictly intended for downloading **public, non-DRM** content (or media you own/have permission to download). It does **not** bypass DRM (Widevine/PlayReady/FairPlay), paywalls, private accounts requiring authentication, or anti-bot/CAPTCHA protections.
>
> All settings, download history, and processing stay **100% local** on your device with zero accounts, cloud sync, or telemetry. Users are responsible for complying with copyright laws and each platform's terms of service.

---

## Documentation & Contributing

- [**User Guide**](./docs/USER_GUIDE.md) — Complete walkthrough of features, shortcuts, network settings, and troubleshooting.
- [**Architecture**](./docs/ARCHITECTURE.md) — System overview, directory layout, and Tauri IPC contract.
- [**Changelog**](./CHANGELOG.md) — Version history and release notes.
- [**Contributing Guide**](./CONTRIBUTING.md) — How to set up locally, run checks, and open a Pull Request.

### Acknowledgements

Built on top of the open-source work of [**Tauri**](https://tauri.app/), [**yt-dlp**](https://github.com/yt-dlp/yt-dlp), [**FFmpeg**](https://ffmpeg.org/), and [**React**](https://react.dev/). Created by [@doaibu0000000](https://github.com/doaibu0000000) and [@devviscode](https://github.com/devviscode).

### License

Distributed under the [**MIT License**](./LICENSE).
