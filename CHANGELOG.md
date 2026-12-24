# Changelog

All notable changes to **Simpan** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [1.1.0] - 2026-12-24

Major UX redesign and official Android APK support alongside cross-platform desktop releases.

### Added
- **Native Android APK (`android/`):** Installable Android app bundling the Simpan web UI with embedded `yt-dlp` and `FFmpeg` (`io.github.junkfood02.youtubedl-android:0.18.1`), saving directly to `Downloads/Simpan` with Android Gallery indexing, native Share-Sheet intent handling (**Share → Simpan**), and in-app `yt-dlp` updates.
- **Minimalist Single-Window Interface:** Streamlined floating URL toolbar, instant quality picker modal (`Videos` / `Audio`, Playlists, Carousels, Subtitles), History popover, compact Settings modal, Batch modal, and bottom `Save to` folder bar.
- **AlurStudio Dark Cyan Default Theme:** Eye-friendly matte charcoal (`#1C1C1C` / `#262626` / `#303030`) with `#00C1CD` cyan accents (optional Light theme still available in Settings).
- **Automated Multi-Platform GitHub Releases:** One-tag release workflow building and publishing Windows (`.exe`/`.msi`), macOS (Apple Silicon & Intel `.dmg`), Linux (`.AppImage`/`.deb`), and Android (`.apk`).

---

## [1.0.1] - 2026-12-24

Maintenance release focused on privacy-safe diagnostics, deterministic Vitest execution on modern Node.js runtimes, and expanded frontend test coverage.

### Added
- **Privacy-Safe System Diagnostics (`src/lib/diagnostics.ts` & `SettingsView`):** Added a **Copy Diagnostics** button in Settings that builds a Markdown summary of app version, OS, `yt-dlp`/`FFmpeg` status, and network configuration while automatically redacting proxy credentials (`***@host:port`) and omitting personal paths and history.
- **Expanded Frontend Test Suite (58 Vitest Tests across 14 Files):** Added comprehensive UI and utility tests covering `HistoryView`, `SettingsView`, `QueueView`, `PlatformMatrixModal`, `PlaylistPicker`, `MultiMediaPicker`, `BatchUrlInput`, `ActiveDownloadCard`, `ClipboardWatcherToggle`, `ClipboardSuggestionBanner`, `KeyboardShortcutsModal`, `useKeyboardShortcuts`, and `diagnostics`.

### Fixed
- **Node.js 25+ & jsdom `localStorage` Compatibility (`src/test/setup.ts`):** Added a safe in-memory `Storage` fallback when Node.js experimental global `localStorage` is uninitialized, keeping Vitest runs deterministic across Node versions.
- **Troubleshooting Docs (`docs/USER_GUIDE.md`):** Documented how to attach privacy-safe diagnostics when reporting issues.

---

## [1.0.0] - 2026-12-24

Initial public release of **Simpan v1.0.0** — a cross-platform desktop application (**Windows, macOS, and Linux**) built with **Tauri v2 (Rust + React/TypeScript)**, `yt-dlp`, and `FFmpeg` for downloading **public (non-DRM)** video and audio from 7 social platforms.

### Added

#### Foundation, Shell & Dependency Doctor
- 1:1 domain contract between Rust (`src-tauri/src/core/models.rs`) and TypeScript (`src/types/media.ts`).
- Automatic cross-OS `yt-dlp` and `ffmpeg` binary/version detection (`src-tauri/src/core/dependencies.rs`) with the **Dependency Doctor** banner and per-OS install modal (`winget`, `brew`, `apt`/`pipx`).
- Desktop layout (`AppShell` + `Sidebar`) with 4 primary views (**Download**, **Queue**, **History**, **Settings**) and **Dark**, **Light**, and **System** theme support.

#### 7-Platform URL Detection & Normalization
- Dedicated URL parsers and unified router for **TikTok, YouTube, Instagram, Facebook, X (Twitter), Pinterest, and Threads**.
- Canonical URL normalization, tracking parameter stripping (`si`, `igsh`, `mibextid`, `s`, `is_from_webapp`, etc.), short-link support (`youtu.be`, `vm.tiktok.com`, `vt.tiktok.com`, `fb.watch`, `pin.it`, `/share/`), and lookalike/non-media rejection.
- `SmartUrlInput` with live platform badges, context chips (`Playlist`, `Carousel`, `Short Link`), paste/clear buttons, and browser fallback parsing.

#### Metadata Inspection & Format Selection
- Async `yt-dlp --dump-json` inspector with bounded timeouts, `CREATE_NO_WINDOW` on Windows, Unix `ETXTBSY` retry, and structured errors (`drm_protected`, `private_or_auth_required`, `geo_restricted`, `media_unavailable`, `rate_limited`, `timed_out`).
- Video/audio format normalizer and quality presets (`Best`, `1080p`, `720p`, `480p`, `Audio MP3`, `Audio M4A`, custom format IDs) with `MediaPreviewCard`, `FormatSelector`, `MediaPreviewSkeleton`, and `InspectErrorAlert`.

#### Core Download Engine, Live Progress & Audio Extraction
- Safe `yt-dlp` argument builder (`--` flag-injection guard, cross-OS filename sanitization, path-traversal and Windows reserved-name protection).
- Real-time stdout progress parser streaming `download://progress` and `download://status` events (percent, speed, bytes, ETA, FFmpeg muxing, final filepath).
- Native folder picker (`tauri-plugin-dialog`), write-permission validation, and automatic filename collision resolution (` (1)`, ` (2)`, etc.).
- FFmpeg audio extraction (MP3/M4A) with selectable bitrate (`VBR 0`, `320`, `192`, `128 kbps`), metadata tags, and JPG cover art embedding.

#### Parallel Queue, Batch Input & Quick Actions
- `DownloadQueueManager` backed by `tokio::sync::Semaphore` (`1–6` concurrent jobs, default `2`) with clean child-process **Cancel**, **Retry**, **Remove**, and **Clear Finished**.
- Multi-line **Batch** URL mode with `#` comments, automatic deduplication, and auto-switch when pasting 2+ URLs.
- **Queue** tab with status filters, live concurrency switcher, **Open File** / **Reveal in Folder** (`tauri-plugin-opener`), and cross-tab Toast notifications.

#### Platform-Specific Enhancements & Subtitles
- **YouTube:** Public manual/auto subtitle selection (`.SRT` file or embedded CC) and interactive `PlaylistPicker` (`--flat-playlist`).
- **TikTok:** Vertical 9:16 H.264 presets and clean TikTok Sound extraction.
- **Instagram & Threads:** Carousel and multi-media detection with `MultiMediaPicker` (`--playlist-items`).
- **Facebook, X (Twitter) & Pinterest:** Title fallback cleanup and short clip / animated GIF handling.
- In-app **7-Platform Matrix & Usage Guide** modal with runnable example URLs.

#### Local History, Settings, Productivity & Packaging
- Atomic local JSON stores: `settings.json` (`SettingsStore`) and `history.json` (`HistoryStore`, 500-entry retention, instant search, 7-platform filter chips, one-click re-download).
- Opt-in clipboard link detector (off by default), global keyboard shortcuts (`Ctrl/⌘+1..4`, `Ctrl/⌘+V`, `Ctrl/⌘+K`/`/`, `Ctrl/⌘+/`/`?`, `Ctrl/⌘+S`, `Esc`), skip-to-content link, and WAI-ARIA keyboard navigation.
- `yt-dlp` CalVer version freshness checker and in-app updater, plus optional **Advanced Network** controls (`--limit-rate` and allowlisted `--proxy`).
- 228+ Rust unit/integration tests, custom cross-OS app icons (`public/simpan-icon.svg`), Tauri v2 installer targets (`nsis`, `msi`, `dmg`, `app`, `deb`, `appimage`), and size-optimized release profile (`lto = true`, `strip = true`, `opt-level = "s"`).

### Policy & Security
- Strictly supports **public, non-DRM** content—no DRM circumvention, paywall bypasses, unauthorized private-account scraping, or CAPTCHA/anti-bot bypasses.
- 100% local configuration and history with zero accounts, cloud sync, or telemetry.

[1.1.0]: https://github.com/doaibu0000000/Simpan/releases/tag/v1.1.0
[1.0.1]: https://github.com/doaibu0000000/Simpan/releases/tag/v1.0.1
[1.0.0]: https://github.com/doaibu0000000/Simpan/releases/tag/v1.0.0
