# Simpan v1.0.1

Aplikasi desktop lintas platform (**Tauri v2: Rust + React/TypeScript**) untuk mengunduh video dan audio **publik (non-DRM)** dari **7 platform media sosial** menggunakan `yt-dlp` dan `FFmpeg` — cepat, ringan, dan 100% lokal tanpa akun maupun cloud.

- **TikTok** (video vertikal 9:16 & Sound MP3/M4A)
- **YouTube** (hingga 4K, subtitle `.SRT`/embed, & Playlist Picker)
- **Instagram** (Reels & Carousel Multi-Media Picker)
- **Facebook** (Watch, Reels, `fb.watch`, & klip pendek)
- **X (Twitter)** (video publik & GIF animasi `x.com`/`twitter.com`)
- **Pinterest** (Video Pin, GIF, & `pin.it`)
- **Threads** (video tunggal & postingan multi-media)

> Proyek ini dibangun secara kolaboratif dalam **48 Pull Requests terstruktur (8 Fase × 6 PR)** oleh [@doaibu0000000](https://github.com/doaibu0000000) dan [@devviscode](https://github.com/devviscode) hingga rilis **v1.0.0**.

---

## Fitur Utama v1.0.0

- **Deteksi & Normalisasi 7 Platform Real-Time:** `SmartUrlInput` otomatis mengenali platform, membersihkan parameter tracking, dan menandai `Playlist`, `Carousel`, atau `Short Link`.
- **Inspeksi Media & Pemilih Kualitas Lengkap:** Kartu pratinjau thumbnail/durasi, pilihan preset (`Terbaik`, `1080p`, `720p`, `480p`, `Audio MP3`, `Audio M4A`, format spesifik), serta opsi **Subtitle Publik (`.SRT` / Embed)**.
- **Mode Tunggal, Batch, Playlist & Multi-Media:** Dukung tempel multi-baris (`BatchUrlInput` + deduplikasi), pemilih item **YouTube Playlist** (`--flat-playlist`), dan **Multi-Media Picker** untuk Instagram Carousel & Threads (`--playlist-items`).
- **Antrean Paralel & Kontrol Penuh:** Engine async Rust berbasis `tokio::sync::Semaphore` (`1–6` unduhan paralel, default `2`), progress bar real-time (persentase, kecepatan, ukuran, ETA, muxing FFmpeg), **Batalkan** (kill child process bersih), **Coba Lagi**, **Buka File**, **Tampilkan di Folder**, serta notifikasi **Toast** lintas tab.
- **Riwayat & Pengaturan Lokal Persisten:** Disimpan atomik ke `history.json` (pencarian instan + filter 7 platform + Unduh Ulang) dan `settings.json` (folder default, template nama file, preset kualitas, tema Gelap/Terang/Sistem, clipboard watcher **opt-in**, batas kecepatan `--limit-rate`, dan `--proxy`).
- **Dependency Doctor & Updater `yt-dlp`:** Deteksi otomatis `yt-dlp` & `FFmpeg`, panduan instalasi lintas OS, pengecekan usia versi `yt-dlp`, dan pembaruan langsung dari aplikasi.
- **Pintasan Keyboard & Aksesibilitas:** Pintasan global (`Ctrl/⌘+1..4`, `Ctrl/⌘+V`, `Ctrl/⌘+K`/`/`, `Ctrl/⌘+/`/`?`, `Ctrl/⌘+S`, `Esc`), tautan *skip-to-content*, navigasi keyboard WAI-ARIA, serta modal **Matriks 7 Platform & Panduan Penggunaan**.
- **Teruji & Siap Dikemas:** 228+ pengujian Rust (unit & integration), 58+ pengujian frontend Vitest + Testing Library di 14 file, tombol **Salin Info Diagnostik** ramah privasi di Pengaturan, ikon kustom lintas OS, dan konfigurasi bundler Tauri v2 (`NSIS`, `MSI`, `DMG`, `DEB`, `AppImage`).

---

## Dokumentasi

- [Panduan Pengguna Lengkap (v1.0.0)](./docs/USER_GUIDE.md)
- [Catatan Rilis (CHANGELOG.md)](./CHANGELOG.md)
- [Arsitektur Aplikasi](./docs/ARCHITECTURE.md)
- [Roadmap 48 Pull Requests (8 Fase × 6 PR)](./docs/ROADMAP_48_PR.md)
- [Panduan GitHub Pair Extraordinaire x4](./docs/PAIR_EXTRAORDINAIRE_GUIDE.md)

---

## Prasyarat Lokal

- **Rust & Cargo** (stable toolchain)
- **Node.js 20+** & **npm** (di Windows PowerShell dengan ExecutionPolicy ketat, gunakan `npm.cmd`)
- **yt-dlp** (`winget install yt-dlp.yt-dlp` / `brew install yt-dlp` / `pipx install yt-dlp`)
- **FFmpeg** (`winget install Gyan.FFmpeg` / `brew install ffmpeg` / `sudo apt install ffmpeg`)
- **Linux tambahan untuk Tauri v2:** `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `libgtk-3-dev`

---

## Pengembangan, Pengujian & Build Desktop

```bash
# 1. Pasang dependensi frontend
npm install

# 2. Jalankan aplikasi desktop Tauri dalam mode development
npm run tauri dev

# 3. Verifikasi tipe, test frontend (Vitest), dan build produksi frontend
npm run typecheck
npm test
npm run build

# 4. Jalankan seluruh unit & integration test backend Rust
cargo test --manifest-path src-tauri/Cargo.toml

# 5. Bangun installer desktop rilis (NSIS/MSI di Windows, DMG di macOS, DEB/AppImage di Linux)
npm run build:desktop
```

*(Opsional: regenerasi seluruh variasi ikon dari `public/simpan-icon.svg` dengan `npm run icons:generate`.)*

---

## Workflow Kolaborasi (Pair Extraordinaire x4)

1. Salin `.pair-config.example.json` menjadi `.pair-config.json` lalu isi nama & email GitHub partner.
2. Buat branch baru memakai `scripts/new-pr.sh <branch>` (atau `scripts/new-pr.ps1`).
3. Commit memakai `scripts/pair-commit.sh "<pesan>"` (atau `scripts/pair-commit.ps1`) agar trailer `Co-authored-by:` terpasang otomatis.
4. Push, buka Pull Request ke `main`, pastikan seluruh check GitHub Actions (**CI** dan **Co-Author Check**) hijau, lalu merge memakai **Create a merge commit** (bukan squash).

---

## Catatan Penggunaan & Privasi

Simpan hanya ditujukan untuk mengunduh konten **publik dan non-DRM** (atau konten milik pengguna sendiri). Aplikasi ini **tidak** mendukung pembobolan DRM, paywall, konten privat tanpa otorisasi, maupun mekanisme anti-bot/CAPTCHA. Seluruh pengaturan dan riwayat disimpan lokal di perangkat Anda tanpa telemetri.
