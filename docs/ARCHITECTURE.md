# Architecture — Simpan

**Simpan** is a cross-platform desktop application (Windows, macOS, Linux) built with **Tauri v2 (Rust + React/TypeScript)** for downloading **public (non-DRM)** video and audio from 7 social platforms:

1. **TikTok**
2. **YouTube**
3. **Instagram**
4. **Facebook**
5. **X (Twitter)**
6. **Pinterest**
7. **Threads**

---

## 1. High-Level Architecture

```mermaid
flowchart LR
    subgraph Frontend["Frontend (React 19 + TypeScript + Vite)"]
        UI["Views & Components\n(Download, Queue, History, Settings)"]
        Hooks["State & Event Hooks"]
        IPCClient["Tauri IPC Wrapper\n(src/lib/tauri.ts)"]
        UI --> Hooks --> IPCClient
    end

    subgraph Backend["Backend (Rust + Tauri v2)"]
        Cmd["Tauri Commands\n(src-tauri/src/commands/)"]
        Platform["7-Platform URL Router\n(src-tauri/src/core/platform/)"]
        Queue["Async Queue Manager\n(Tokio Semaphore)"]
        Engine["Media Engine\n(yt-dlp & FFmpeg Runner)"]
        Store["Atomic Local Stores\n(settings.json & history.json)"]

        Cmd --> Platform
        Cmd --> Queue
        Cmd --> Store
        Queue --> Engine
    end

    subgraph Binaries["External System Binaries"]
        YTDLP["yt-dlp"]
        FFMPEG["FFmpeg"]
    end

    IPCClient <-->|"IPC Commands & Live Events"| Cmd
    Engine -->|"spawn & parse stdout"| YTDLP
    YTDLP -->|"merge HD streams / extract audio"| FFMPEG
```

---

## 2. Technology Choices

| Layer | Technology | Rationale |
| --- | --- | --- |
| Desktop Shell & Backend | **Tauri v2 + Rust** | Small native binary, low memory footprint, zero server/cloud dependency, memory-safe process management. |
| Frontend UI | **React 19 + TypeScript + Vite** | Fast iteration, strict compile-time IPC contract matching (`src/types/media.ts`), Vitest + Testing Library coverage. |
| Media Engine | **`yt-dlp` + `FFmpeg`** | Battle-tested open-source tooling for public metadata extraction, HD video+audio muxing, subtitle embedding, and MP3/M4A conversion. |
| Concurrency | **Tokio (`Semaphore` + async tasks)** | Bounded parallel downloads (`1–6`), real-time progress streaming to the UI, and clean child-process cancellation. |

---

## 3. Repository Layout

```text
Simpan/
├── .github/
│   ├── PULL_REQUEST_TEMPLATE.md       # Open-source PR checklist
│   └── workflows/
│       ├── ci.yml                     # Frontend typecheck/Vitest/build + Rust Clippy/tests
│       └── release.yml                # Cross-OS Tauri desktop release pipeline
├── docs/
│   ├── ARCHITECTURE.md                # This architecture overview
│   └── USER_GUIDE.md                  # End-user installation, usage, and troubleshooting guide
├── public/
│   └── simpan-icon.svg                # Master vector icon source
├── src/                               # Frontend (React 19 + TypeScript + Vite)
│   ├── components/
│   │   ├── views/                     # DownloadView, QueueView, HistoryView, SettingsView
│   │   ├── __tests__/                 # Component & view Vitest suites
│   │   └── ...                        # Modals, pickers, URL inputs, progress cards, shell
│   ├── hooks/                         # Tauri event listeners, clipboard watcher, shortcuts, theme, toasts
│   ├── lib/
│   │   ├── tauri.ts                   # Typed Tauri invoke() and listen() bindings
│   │   ├── settings.ts                # Shared default settings & client-side validators
│   │   ├── previewFixtures.ts         # Browser-only interactive preview fixtures
│   │   ├── diagnostics.ts             # Privacy-safe Markdown diagnostics builder
│   │   ├── formatters.ts              # Byte, speed, duration, and timestamp formatters
│   │   └── platformFallback.ts        # Browser fallback URL parser for Vite preview mode
│   └── types/                         # TypeScript contracts mirrored 1:1 with Rust structs
└── src-tauri/                         # Backend (Rust + Tauri v2)
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── build.rs                       # Cross-target build script (including Windows GNU manifest handling)
    ├── src/
    │   ├── main.rs                    # Desktop binary entry point
    │   ├── lib.rs                     # Tauri app setup, state management, and command registration
    │   ├── commands/                  # Thin Tauri IPC command handlers
    │   └── core/
    │       ├── dependencies.rs        # yt-dlp & FFmpeg binary detection and version parsing
    │       ├── engine/                # metadata, playlist, carousel, formats, audio, download, progress, runner, updater
    │       ├── filesystem.rs          # Directory validation and collision-safe filename stems
    │       ├── models.rs              # Shared serializable domain models
    │       ├── platform/              # 7 dedicated URL parsers + unified router & batch deduplicator
    │       ├── queue.rs               # Semaphore-bounded async download queue manager
    │       └── storage/               # Atomic JSON persistence for settings.json & history.json
    └── tests/                         # Integration tests (7-platform matrix, queue/storage, bundle validation)
```

---

## 4. Tauri IPC Contract

All commands are registered in `src-tauri/src/lib.rs` and wrapped with strict TypeScript types in `src/lib/tauri.ts`.

### Commands (`invoke`)

| Domain | Commands | Purpose |
| --- | --- | --- |
| Health & Dependencies | `ping`, `check_dependencies`, `check_ytdlp_update_status`, `run_ytdlp_update` | Verify IPC readiness, detect `yt-dlp`/`FFmpeg` versions, check CalVer freshness, and run `yt-dlp -U`. |
| Platform Routing | `detect_platform`, `detect_batch_platforms` | Detect, validate, normalize, and deduplicate URLs across all 7 platforms. |
| Media Inspection | `fetch_media_info`, `fetch_playlist_info` | Query public metadata, formats, subtitles, carousels (`--dump-json`), and YouTube playlists (`--flat-playlist`). |
| Downloads & Queue | `start_download`, `enqueue_download`, `enqueue_batch_downloads`, `get_download_queue`, `get_download_task`, `set_queue_concurrency`, `cancel_download_task`, `retry_download_task`, `remove_download_task`, `clear_finished_tasks` | Enqueue single or batch downloads, control concurrency (`1–6`), cancel running child processes, retry failed jobs, and inspect queue state. |
| Filesystem | `get_default_download_dir`, `validate_download_dir`, `open_downloaded_file`, `reveal_in_folder` | Resolve default downloads folder, check write permissions, open files, or reveal them in the OS file manager. |
| Local Persistence | `get_app_settings`, `update_app_settings`, `reset_app_settings`, `get_download_history`, `delete_history_entry`, `clear_download_history` | Read/write `settings.json` and query/manage `history.json` atomically. |

### Events (`listen`)

- **`download://progress`** — Live percentage, bytes downloaded/total, transfer speed, and ETA parsed from `yt-dlp`'s custom `--progress-template`.
- **`download://status`** — Lifecycle transitions (`queued`, `inspecting`, `downloading`, `muxing`, `completed`, `failed`, `cancelled`) with final output path or structured error message.
- **`download://queue-updated`** — Full `QueueSnapshot` emitted whenever queue membership, status, or concurrency changes.

---

## 5. Security, Privacy & Scope Boundaries

- **Argument & Path Safety:** All `yt-dlp` invocations pass `--` before user-provided URLs to prevent flag injection, reject path-traversal characters (`..`, `/`, `\`) in filename templates, sanitize reserved Windows filenames, and enforce allowlisted proxy schemes (`http`, `https`, `socks4`, `socks5`, `socks5h`).
- **Privacy-First Local Storage:** Settings and history remain strictly on disk inside the OS config directory; no telemetry, external analytics, or accounts exist. Diagnostic exports automatically redact proxy credentials (`***@host:port`) and omit private filesystem paths.
- **Public & Non-DRM Scope:** Simpan does not include DRM circumvention, paywall bypasses, unauthorized private-account scraping, or CAPTCHA/anti-bot bypasses. Protected or private URLs fail cleanly with structured, user-friendly error categories.
