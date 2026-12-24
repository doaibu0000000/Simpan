# Simpan User Guide

Welcome to **Simpan** — a cross-platform desktop application (**Windows, macOS, and Linux**) for downloading **public (non-DRM)** video and audio from 7 social platforms with a clean, fast, 100% local workflow.

> **Usage Scope (Public & Non-DRM Only)**  
> Simpan is designed solely for publicly accessible, non-DRM media. It does **not** bypass DRM (Widevine/FairPlay/PlayReady), paywalls, private accounts requiring login, or anti-bot/CAPTCHA protections. Always respect copyright and each platform's terms of service.

---

## Table of Contents

1. [Prerequisites & Installing Dependencies (`yt-dlp` & `FFmpeg`)](#1-prerequisites--installing-dependencies-yt-dlp--ffmpeg)
2. [7 Supported Platforms & Valid URL Examples](#2-7-supported-platforms--valid-url-examples)
3. [Downloading Media](#3-downloading-media)
4. [Managing the Parallel Queue & Quick Actions](#4-managing-the-parallel-queue--quick-actions)
5. [Local Download History & Re-downloading](#5-local-download-history--re-downloading)
6. [Local Settings & Advanced Network Options](#6-local-settings--advanced-network-options)
7. [Keyboard Shortcuts & Accessibility](#7-keyboard-shortcuts--accessibility)
8. [Troubleshooting](#8-troubleshooting)
9. [Privacy & Local File Locations](#9-privacy--local-file-locations)

---

## 1. Prerequisites & Installing Dependencies (`yt-dlp` & `FFmpeg`)

Simpan relies on two open-source binaries installed locally on your system `PATH`:
- **`yt-dlp`**: reads public metadata, formats, subtitles, playlists, carousels, and downloads media streams.
- **`FFmpeg`**: merges high-resolution video + audio streams (HD/4K muxing), embeds subtitles, and extracts MP3/M4A audio with metadata and cover art.

### Windows (`winget`)
```powershell
winget install yt-dlp.yt-dlp
winget install Gyan.FFmpeg
```

### macOS (Homebrew)
```bash
brew install yt-dlp ffmpeg
```

### Linux (Debian / Ubuntu)
```bash
sudo apt update && sudo apt install -y ffmpeg
pipx install yt-dlp
```
*(On Fedora or Arch, use `dnf` or `pacman` as appropriate.)*

### Dependency Doctor & `yt-dlp` Updates
- On startup, the **Dependency Doctor** banner automatically verifies that `yt-dlp` and `ffmpeg` are available along with their versions.
- If either binary is missing, open the built-in install guide modal and click **Recheck** once installed.
- Because social platforms frequently change page layouts, Simpan monitors your `yt-dlp` release age and offers a one-click update helper in both the banner and **Settings**.

---

## 2. 7 Supported Platforms & Valid URL Examples

You can also open this matrix anytime inside the app via the platform guide button in the top-right header.

| Platform | Key Capabilities | Example Valid URLs |
| --- | --- | --- |
| **TikTok** | Vertical 9:16 video (MP4 H.264), Sound MP3/M4A, `vm`/`vt` short links | `https://www.tiktok.com/@creator/video/7345678901234567890`<br>`https://vm.tiktok.com/ZM6abc123` |
| **YouTube** | Video up to 4K, Audio MP3/M4A, `.SRT`/Embed subtitles, Playlist Picker | `https://www.youtube.com/watch?v=dQw4w9WgXcQ`<br>`https://youtu.be/dQw4w9WgXcQ`<br>`https://www.youtube.com/playlist?list=PL...` |
| **Instagram** | HD Reels, multi-clip Carousel posts, Audio MP3/M4A, `/share/` links | `https://www.instagram.com/reel/Cx9AbC12345/`<br>`https://www.instagram.com/p/Cx9AbC12345/` |
| **Facebook** | Watch, Reels, public page videos, short clips, `fb.watch` | `https://www.facebook.com/reel/987654321098765`<br>`https://fb.watch/ab12CD34ef` |
| **X (Twitter)** | Public videos & animated GIFs (`x.com` & `twitter.com`), title cleanup | `https://x.com/rustlang/status/1890123456789012345` |
| **Pinterest** | Public Video Pins, GIFs, `pin.it` short links | `https://www.pinterest.com/pin/1234567890123456/`<br>`https://pin.it/4aBcDeF` |
| **Threads** | Single videos & multi-media posts (`threads.com` & `threads.net`) | `https://www.threads.com/@simpan/post/CuX_uyAB012` |

> **Tip:** Tracking query parameters such as `?si=...`, `?igsh=...`, `?mibextid=...`, `?s=20`, and `?is_from_webapp=1` are stripped automatically during URL normalization.

---

## 3. Downloading Media

### Single URL (Video, Audio & Subtitles)
1. Open the **Download** tab (`Ctrl+1` / `⌘+1`).
2. Paste a public URL into the input bar. The platform badge appears immediately.
3. Optionally pick a custom **Output Folder** if you do not want to use your default downloads folder.
4. Click **Inspect Media** (or press `Enter`).
5. Choose **Video** or **Audio Only**:
   - **Video:** Pick a quality preset (`Best`, `1080p Full HD`, `720p HD`, `480p SD`) or choose a specific format ID.
   - **Audio Only:** Pick **Audio MP3** or **Audio M4A** (requires `FFmpeg`).
   - **Public Subtitles (CC):** When available (e.g., YouTube), choose **None**, **Download `.SRT`**, or **Embed into Video**, then select your preferred languages.
6. Start the download.

### Batch Mode (Multi-URL)
1. Switch to **Batch (Multi-URL)**—or simply paste 2+ lines of URLs into the single input to switch automatically.
2. Enter one URL per line (blank lines and `#` comment lines are ignored; normalized duplicates are filtered automatically).
3. Select your quality preset and enqueue all valid URLs for parallel processing.

### YouTube Playlist Picker
- Paste a `/playlist?list=...` URL and inspect, or click the playlist banner when pasting a `/watch?v=...&list=...` link.
- Filter items by title, toggle individual or all available videos (private/deleted videos are disabled automatically), choose a preset, and enqueue selected items.

### Instagram Carousel & Threads Multi-Media
- When inspecting a public Instagram Carousel (`/p/...`) or multi-clip Threads post, Simpan displays the **Multi-Media Picker** so you can choose specific clips (`--playlist-items`) or download all of them.

---

## 4. Managing the Parallel Queue & Quick Actions

Open the **Queue** tab (`Ctrl+2` / `⌘+2`) to monitor active and past jobs in real time:
- **Concurrency Limit (`1–6`):** Adjust how many downloads run simultaneously (default `2`).
- **Status Filters:** Filter by **All**, **Active**, **Queued**, **Completed**, or **Failed / Cancelled**.
- **Task Actions:**
  - **Cancel:** Removes queued tasks or cleanly terminates the running `yt-dlp` child process.
  - **Retry:** Re-enqueues failed or cancelled tasks with their original options.
  - **Remove / Clear Finished:** Cleans up the list without deleting downloaded files from disk.
- **Completion Actions:** Completed items and toast notifications include **Open File** (system default player) and **Reveal in Folder** (highlights the file in Explorer/Finder/file manager).

---

## 5. Local Download History & Re-downloading

Open the **History** tab (`Ctrl+3` / `⌘+3`):
- Completed downloads are stored locally (up to 500 most recent entries) with title, platform, preset, file size, timestamp, and file path.
- Use instant search (`Ctrl+K` or `/`) and the **7 platform filter chips** to locate past downloads.
- Click **Re-download** on any entry to jump back to the Download tab with the URL prefilled.
- Deleting individual entries or clearing history never deletes the actual media files on your drive.

---

## 6. Local Settings & Advanced Network Options

Open the **Settings** tab (`Ctrl+4` / `⌘+4`), make your changes, and save (`Ctrl+S` / `⌘+S`):
- **Default Output Folder & Filename Template:** Set a custom save folder and `yt-dlp` output template (e.g., `%(title).120B [%(id)s].%(ext)s`). Path-traversal characters (`..`, `/`, `\`) are rejected for safety.
- **Default Quality & Audio:** Choose your default video/audio preset, FFmpeg bitrate (`VBR 0`, `320`, `192`, `128 kbps`), and metadata/thumbnail embedding options.
- **Concurrency & Subtitles:** Configure the `1–6` parallel download slider, default subtitle mode, and language priority list (e.g., `id,en`).
- **Appearance & Opt-In Clipboard Watcher:** Choose `System`, `Dark`, or `Light` theme, and optionally enable the **Clipboard Link Detector** (disabled by default for privacy; when enabled and focused, Simpan suggests auto-filling copied URLs from the 7 supported platforms).
- **Advanced Network (Rate Limit & Proxy):**
  - **Speed Limit (`--limit-rate`):** Pick a quick chip (`Unlimited`, `500K`, `1M`, `2M`, `5M`, `10M`) or type a custom rate like `2.5M`.
  - **Optional Proxy (`--proxy`):** Enter an `http://`, `https://`, `socks4://`, `socks5://`, or `socks5h://` proxy URL (e.g., `http://127.0.0.1:8080` or `socks5://127.0.0.1:1080`). Applied automatically to metadata inspection, playlists, and downloads.

---

## 7. Keyboard Shortcuts & Accessibility

Global shortcuts pause automatically while typing inside an input/textarea or when a modal dialog is open.

| Windows / Linux | macOS | Action |
| --- | --- | --- |
| `Ctrl + 1` .. `Ctrl + 4` | `⌘ + 1` .. `⌘ + 4` | Switch between **Download**, **Queue**, **History**, and **Settings** tabs |
| `Ctrl + V` *(outside inputs)* | `⌘ + V` *(outside inputs)* | Jump to Download, focus URL field, and paste single or batch URLs |
| `Enter` *(in URL input)* | `Enter` *(in URL input)* | Inspect media metadata, formats, subtitles, or playlist |
| `Ctrl + K` or `/` | `⌘ + K` or `/` | Focus URL input (Download) or search input (History) |
| `Ctrl + S` *(in Settings)* | `⌘ + S` *(in Settings)* | Save local settings |
| `Ctrl + /` or `?` | `⌘ + /` or `?` | Toggle Keyboard Shortcuts modal |
| `Esc` | `Esc` | Close active modal, clear search/input, or dismiss clipboard banner |
| `Tab` / `Shift + Tab` | `Tab` / `Shift + Tab` | Keyboard focus navigation & skip-to-content link |

---

## 8. Troubleshooting

- **`yt-dlp` or `FFmpeg` not detected:** Make sure both binaries are installed and available on your system `PATH`, restart Simpan, and click **Recheck** in the Dependency Doctor banner.
- **Metadata or format inspection fails on YouTube/TikTok/Instagram:** Update `yt-dlp` to the latest release using the in-app updater in Dependency Doctor / Settings (or your package manager).
- **`DRM Protected` or `Private / Login Required` error:** Simpan intentionally does not bypass DRM or private authentication. Verify the link opens publicly in an incognito browser window.
- **`Rate Limited (HTTP 429)` or `Timed Out`:** Wait briefly and click **Retry**, lower queue concurrency to `1–2`, or check your proxy configuration.
- **Clipboard read permission denied:** You can always paste manually into the URL bar with `Ctrl+V` / `⌘+V`.
- **Copying Diagnostics for Bug Reports:** Open **Settings** (`Ctrl+4` / `⌘+4`) and click **Copy Diagnostics**. Simpan generates a privacy-safe Markdown summary containing app version, OS, `yt-dlp`/`FFmpeg` status, and active settings—proxy credentials (`user:pass@`) are automatically redacted to `***@host:port`, and personal folder paths or history entries are never included.

---

## 9. Privacy & Local File Locations

Simpan sends no telemetry or analytics to any third-party server. All configuration and history stay on your machine as JSON files inside the OS configuration directory:
- **Windows:** `%APPDATA%\dev.doaibu.simpan\` (or `%APPDATA%\Simpan\`)
- **macOS:** `~/Library/Application Support/dev.doaibu.simpan/`
- **Linux:** `~/.config/dev.doaibu.simpan/` (or `$XDG_CONFIG_HOME/simpan/`)

Files stored:
- `settings.json` — your app preferences (output folder, quality preset, concurrency, theme, rate limit, proxy).
- `history.json` — completed download records (up to 500 most recent entries).
