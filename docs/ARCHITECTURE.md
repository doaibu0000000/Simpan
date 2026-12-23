# Arsitektur Aplikasi — Simpan

**Simpan** adalah aplikasi desktop lintas platform (Windows, macOS, Linux) berbasis **Tauri v2 (Rust + React/TypeScript)** untuk mengunduh video dan audio **publik (non-DRM)** dari 7 platform media sosial:

1. **TikTok**
2. **YouTube**
3. **Instagram**
4. **Facebook**
5. **X (Twitter)**
6. **Pinterest**
7. **Threads**

---

## 1. Gambaran Besar Arsitektur

```mermaid
flowchart LR
    subgraph Frontend["Frontend (React + TypeScript + Vite)"]
        UI["UI Views\n(Download, Queue, History, Settings)"]
        Hooks["State & Event Hooks"]
        IPCClient["Tauri IPC Client\n(invoke / listen)"]
        UI --> Hooks --> IPCClient
    end

    subgraph Backend["Backend (Rust + Tauri v2)"]
        Cmd["Tauri Commands\n(src-tauri/src/commands/)"]
        Platform["Platform Detector\n(7-Platform URL Router)"]
        Queue["Async Queue Manager\n(Tokio Concurrency)"]
        Engine["Media Engine\n(yt-dlp & FFmpeg Runner)"]
        Store["Local Persistence\n(Settings & History JSON)"]

        Cmd --> Platform
        Cmd --> Queue
        Cmd --> Store
        Queue --> Engine
    end

    subgraph Binaries["External / Sidecar Binaries"]
        YTDLP["yt-dlp"]
        FFMPEG["FFmpeg"]
    end

    IPCClient <-->|"IPC Commands & Progress Events"| Cmd
    Engine -->|"spawn & parse stdout"| YTDLP
    YTDLP -->|"merge video+audio / extract audio"| FFMPEG
```

---

## 2. Alasan Memilih Stack Ini

| Komponen | Teknologi | Alasan |
| --- | --- | --- |
| Desktop Shell & Backend | **Tauri v2 + Rust** | Binary ringan, hemat RAM, proses berjalan lokal di mesin pengguna (tanpa biaya server/bandwidth), serta cocok dengan pengalaman Rust. |
| Frontend UI | **React + TypeScript + Vite** | Cepat dikembangkan, ekosistem UI modern, strongly typed untuk kontrak IPC. |
| Media Engine | **yt-dlp + FFmpeg** | Open-source yang aktif diperbarui untuk 7 platform publik, mendukung muxing video+audio beresolusi tinggi serta ekstraksi audio. |
| Concurrency | **Tokio (Rust)** | Mengelola antrean unduhan paralel, live streaming progress ke frontend, dan pembatalan proses secara bersih. |

---

## 3. Struktur Direktori Target

```text
Simpan/
├── .github/
│   ├── PULL_REQUEST_TEMPLATE.md   # Template PR dengan checklist Co-authored-by
│   └── workflows/
│       ├── ci.yml                 # Build & test otomatis (Frontend + Rust)
│       └── coauthor-check.yml     # Validasi trailer Co-authored-by di setiap PR
├── docs/
│   ├── ARCHITECTURE.md            # Dokumen arsitektur ini
│   ├── ROADMAP_48_PR.md           # Daftar 48 PR terstruktur menuju x4
│   └── PAIR_EXTRAORDINAIRE_GUIDE.md # Panduan workflow Git & GitHub Pair Extraordinaire
├── scripts/
│   ├── pair-commit.ps1 / .sh      # Helper commit dengan Co-authored-by otomatis
│   └── new-pr.ps1 / .sh           # Helper buat branch PR & buka PR via gh CLI
├── src/                           # Frontend (React + TypeScript)
│   ├── components/                # Komponen UI (Input URL, Badge, Card, Queue, dll.)
│   ├── hooks/                     # Hook IPC, event listener progress, clipboard
│   ├── lib/                       # Wrapper Tauri invoke & formatter utilitas
│   ├── types/                     # Definisi tipe TypeScript (sinkron dengan Rust)
│   ├── App.tsx
│   ├── main.tsx
│   └── styles.css
└── src-tauri/                     # Backend (Rust + Tauri v2)
    ├── Cargo.toml
    ├── tauri.conf.json
    └── src/
        ├── main.rs                # Entry point desktop
        ├── lib.rs                 # Registrasi plugin & command Tauri
        ├── commands/              # Handler IPC command
        │   └── mod.rs
        └── core/                  # Domain logic (platform, engine, queue, storage)
            └── mod.rs
```

---

## 4. Kontrak IPC (Tauri Commands & Events)

Daftar command dan event yang akan dibangun bertahap sepanjang Fase 1–8:

### Commands (`invoke`)
- `ping` *(sudah tersedia di scaffold awal)* — Memverifikasi koneksi React ↔ Rust.
- `check_dependencies` *(PR #03)* — Mengecek keberadaan & versi `yt-dlp` dan `ffmpeg`.
- `detect_platform` *(PR #11)* — Mengenali platform dari URL & melakukan normalisasi.
- `fetch_media_info` *(PR #15)* — Mengambil metadata publik (judul, thumbnail, durasi, daftar format).
- `enqueue_download` *(PR #25)* — Memasukkan tugas unduhan ke antrean.
- `cancel_download` / `retry_download` *(PR #26)* — Membatalkan atau mengulang tugas.
- `get_settings` / `save_settings` *(PR #37)* — Membaca dan menyimpan preferensi lokal.
- `get_history` / `clear_history` *(PR #38)* — Membaca dan mengelola riwayat unduhan.

### Events (`listen`)
- `download://progress` — Pembaruan persen, kecepatan, ETA, ukuran file secara real-time.
- `download://status` — Perubahan status tugas (`queued`, `downloading`, `muxing`, `completed`, `failed`, `cancelled`).

---

## 5. Batasan Teknis & Etika (Non-DRM Scope)

- **Hanya Konten Publik & Non-DRM:** Simpan memanfaatkan `yt-dlp` secara standar untuk konten yang dapat diakses secara publik atau milik pengguna sendiri. Aplikasi ini **tidak** dirancang untuk membobol DRM (Widevine/PlayReady/FairPlay), paywall, konten privat tanpa izin, atau melewati CAPTCHA/anti-bot.
- **Penanganan Error yang Jelas:** Jika tautan mengarah ke konten privat, terhapus, dibatasi wilayah, atau ber-DRM, engine akan berhenti dengan bersih dan menampilkan pesan yang informatif ke pengguna.
- **Tanggung Jawab Pengguna:** Pengguna bertanggung jawab mematuhi hak cipta dan ketentuan layanan dari masing-masing platform.
