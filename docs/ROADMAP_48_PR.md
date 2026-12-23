# Roadmap 48 Pull Requests — Simpan (Menuju Pair Extraordinaire x4)

Roadmap ini membagi pembangunan **Simpan** menjadi **8 Fase × 6 PR = 48 Pull Requests** yang realistis, terukur, dan saling melengkapi.

> **Target Badge:** GitHub **Pair Extraordinaire x4 (Gold)** membutuhkan **48 merged Pull Requests** pada repositori publik yang masing-masing memuat commit dengan trailer `Co-authored-by:` yang valid.

---

## Aturan Main Kolaborasi

1. **1 Tugas = 1 Branch = 1 Pull Request** (jangan gabungkan beberapa nomor PR menjadi 1 PR, karena GitHub menghitung per *merged PR*, bukan per jumlah commit di dalam 1 PR).
2. **Gantian jadi Driver & Co-Author:**
   - PR bernomor **ganjil** (`#01`, `#03`, ...): **Kamu (A)** sebagai author commit & pembuka PR, **Teman (B)** di `Co-authored-by:` dan reviewer/merger.
   - PR bernomor **genap** (`#02`, `#04`, ...): **Teman (B)** sebagai author commit & pembuka PR, **Kamu (A)** di `Co-authored-by:` dan reviewer/merger.
   - Dengan bergantian seperti ini, **keduanya** mendapat kontribusi hijau (contribution graph) sekaligus progres **Pair Extraordinaire** dan **Pull Shark**.
3. **Pastikan CI & Co-Author Check Hijau** sebelum klik *Merge pull request* ke branch `main`.

---

## Fase 1: Fondasi & Dependency Doctor (PR #01 – #06)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #01 | `feat/pr-01-domain-models` | `feat(core): define domain models for platforms, media info, and tasks` | A / B | Buat struct Rust di `src-tauri/src/core/models.rs` dan tipe TS di `src/types/media.ts` untuk `Platform`, `MediaInfo`, `FormatOption`, `DownloadTask`, dan `DownloadStatus`. |
| #02 | `feat/pr-02-binary-detector` | `feat(core): add binary detector for yt-dlp and ffmpeg` | B / A | Buat `src-tauri/src/core/dependencies.rs` untuk mendeteksi path dan versi `yt-dlp` & `ffmpeg` di sistem. |
| #03 | `feat/pr-03-dependency-ipc` | `feat(ipc): expose check_dependencies command with unit tests` | A / B | Daftarkan command `check_dependencies` di `src-tauri/src/commands/` + wrapper TS di `src/lib/tauri.ts`. |
| #04 | `feat/pr-04-app-shell` | `feat(ui): build app shell layout, sidebar, and navigation tabs` | B / A | Bangun layout utama dengan navigasi tab: **Download**, **Antrean**, **Riwayat**, dan **Pengaturan**. |
| #05 | `feat/pr-05-dependency-banner` | `feat(ui): add dependency doctor banner and install guide modal` | A / B | Tampilkan status `yt-dlp` & `ffmpeg` di UI plus modal panduan instalasi jika salah satu belum terpasang. |
| #06 | `feat/pr-06-theme-toggle` | `feat(ui): add dark and light theme toggle with localStorage` | B / A | Tambahkan sistem tema terang/gelap dengan CSS variables dan simpan preferensi pengguna. |

---

## Fase 2: Deteksi & Validasi URL 7 Platform (PR #07 – #12)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #07 | `feat/pr-07-youtube-parser` | `feat(platform): implement YouTube URL parser and normalizer` | A / B | Deteksi `youtube.com/watch`, `shorts`, `youtu.be`, `live`, dan deteksi parameter playlist + unit test Rust. |
| #08 | `feat/pr-08-tiktok-parser` | `feat(platform): implement TikTok URL parser and short-link detector` | B / A | Deteksi `tiktok.com/@user/video/...`, `vm.tiktok.com`, `vt.tiktok.com` + unit test Rust. |
| #09 | `feat/pr-09-ig-threads-parser` | `feat(platform): implement Instagram and Threads URL parsers` | A / B | Deteksi Reels/Post Instagram (`instagram.com/reel/`, `/p/`) dan `threads.net` / `threads.com` + unit test. |
| #10 | `feat/pr-10-fb-x-parser` | `feat(platform): implement Facebook and X (Twitter) URL parsers` | B / A | Deteksi `facebook.com/watch`, `/reel/`, `fb.watch`, `x.com`, `twitter.com` + unit test. |
| #11 | `feat/pr-11-pinterest-router` | `feat(platform): implement Pinterest parser and unified detect_platform IPC` | A / B | Deteksi `pinterest.com/pin/`, `pin.it`, gabungkan ke router 7 platform, dan ekspos command `detect_platform`. |
| #12 | `feat/pr-12-smart-url-input` | `feat(ui): build smart URL input bar with live platform badge and paste button` | B / A | Input URL dengan tombol Paste clipboard, tombol Clear, dan badge ikon/warna otomatis sesuai platform terdeteksi. |

---

## Fase 3: Inspeksi Metadata & Pemilih Kualitas (PR #13 – #18)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #13 | `feat/pr-13-ytdlp-metadata` | `feat(engine): fetch public media metadata via yt-dlp --dump-json` | A / B | Jalankan `yt-dlp --dump-json --no-playlist` secara async dengan timeout dan pemetaan error jelas (DRM/privat/tidak valid). |
| #14 | `feat/pr-14-format-normalizer` | `feat(engine): normalize video/audio formats and quality presets` | B / A | Olah daftar format mentah menjadi preset rapi: Best, 1080p, 720p, 480p, Audio MP3, Audio M4A + estimasi ukuran file. |
| #15 | `feat/pr-15-fetch-info-ipc` | `feat(ipc): expose fetch_media_info command with structured errors` | A / B | Hubungkan inspeksi metadata ke frontend melalui command `fetch_media_info` dengan enum error terstruktur. |
| #16 | `feat/pr-16-media-preview-card` | `feat(ui): build media preview card with thumbnail, title, author, and duration` | B / A | Tampilkan preview video (thumbnail, judul, kreator, durasi, platform badge) sebelum pengguna mengunduh. |
| #17 | `feat/pr-17-format-selector` | `feat(ui): build quality and format selector component` | A / B | Pilihan mode Video (MP4/WebM) vs Audio Only (MP3/M4A) serta dropdown resolusi & perkiraan ukuran file. |
| #18 | `feat/pr-18-inspect-states` | `feat(ui): add loading skeleton and friendly error states for media inspection` | B / A | Skeleton loader saat fetch metadata dan banner error yang ramah jika tautan tidak didukung/privat/DRM. |

---

## Fase 4: Engine Unduhan Inti & Progress Real-Time (PR #19 – #24)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #19 | `feat/pr-19-download-builder` | `feat(engine): build yt-dlp download command arguments with FFmpeg muxing` | A / B | Rakit argumen `yt-dlp` yang aman (sanitasi nama file, format merge via FFmpeg, output directory). |
| #20 | `feat/pr-20-progress-parser` | `feat(engine): parse yt-dlp stdout progress (percent, speed, ETA, size)` | B / A | Parser baris progress `yt-dlp` menggunakan custom `--progress-template` + unit test dengan sampel output nyata. |
| #21 | `feat/pr-21-progress-events` | `feat(ipc): stream live download progress to frontend via Tauri Emitter` | A / B | Kirim event `download://progress` dan `download://status` dari Rust ke React secara real-time. |
| #22 | `feat/pr-22-folder-picker` | `feat(core): add download directory picker and filename collision handling` | B / A | Integrasikan `tauri-plugin-dialog` untuk memilih folder tujuan + penanganan jika file dengan nama sama sudah ada. |
| #23 | `feat/pr-23-audio-extraction` | `feat(engine): support audio-only extraction (MP3/M4A) with metadata` | A / B | Ekstraksi audio menggunakan FFmpeg lengkap dengan embed metadata judul/artis dan cover thumbnail. |
| #24 | `feat/pr-24-progress-card` | `feat(ui): build active download card with progress bar, speed, and ETA` | B / A | Komponen kartu unduhan aktif yang menampilkan animasi progress bar, persentase, kecepatan, dan sisa waktu. |

---

## Fase 5: Antrean Unduhan, Paralelisme & Kontrol (PR #25 – #30)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #25 | `feat/pr-25-queue-manager` | `feat(queue): build async Rust download queue with concurrency limit` | A / B | Kelola antrean menggunakan `tokio::sync::Semaphore` (default 2 unduhan paralel) dan state aman thread (`Arc<Mutex<...>>`). |
| #26 | `feat/pr-26-task-controls` | `feat(queue): support cancel, remove, and retry actions for download tasks` | B / A | Hentikan child process `yt-dlp` dengan bersih saat dibatalkan, serta dukung tombol Retry untuk tugas yang gagal. |
| #27 | `feat/pr-27-batch-urls` | `feat(queue): add multi-line batch URL input support` | A / B | Izinkan pengguna menempel beberapa link sekaligus (per baris) untuk dimasukkan otomatis ke antrean. |
| #28 | `feat/pr-28-queue-view` | `feat(ui): build Queue tab with status filters and bulk clear actions` | B / A | Halaman Antrean dengan filter tab (Semua, Aktif, Menunggu, Selesai, Gagal) dan tombol bersihkan yang selesai. |
| #29 | `feat/pr-29-open-reveal` | `feat(ipc): add open-file and reveal-in-folder actions for completed items` | A / B | Gunakan `tauri-plugin-opener` agar pengguna bisa langsung membuka video atau foldernya dari UI. |
| #30 | `feat/pr-30-toast-notifications` | `feat(ui): add in-app toast notifications for download completion and errors` | B / A | Notifikasi toast ringan di pojok layar saat unduhan selesai, dibatalkan, atau gagal. |

---

## Fase 6: Optimalisasi Spesifik 7 Platform & Subtitle (PR #31 – #36)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #31 | `feat/pr-31-youtube-subtitles` | `feat(platform): add YouTube subtitle selection and embedding option` | A / B | Deteksi subtitle publik yang tersedia (mis. `id`, `en`) dan opsi unduh file `.srt`/embed ke video. |
| #32 | `feat/pr-32-youtube-playlist` | `feat(platform): add YouTube playlist inspection and selective item picker` | B / A | Ambil daftar video dalam playlist menggunakan `--flat-playlist` agar pengguna bisa mencentang video yang diinginkan. |
| #33 | `feat/pr-33-tiktok-options` | `feat(platform): refine TikTok public video preset and audio extraction` | A / B | Pastikan preset optimal untuk rasio vertikal TikTok dan ekstraksi sound publik dengan penamaan rapi. |
| #34 | `feat/pr-34-ig-threads-multi` | `feat(platform): handle Instagram Reels/Carousel and Threads multi-media posts` | B / A | Tangani postingan publik dengan lebih dari satu klip (carousel/thread) agar seluruh item tampil dan bisa dipilih. |
| #35 | `feat/pr-35-fb-x-pinterest` | `feat(platform): refine Facebook, X (Twitter), and Pinterest video handling` | A / B | Penyesuaian metadata fallback (judul kosong di X/FB/Pinterest) dan penanganan GIF/video pendek dengan benar. |
| #36 | `feat/pr-36-platform-matrix-help` | `feat(ui): add supported platforms matrix and usage tips modal` | B / A | Modal informasi yang menampilkan daftar 7 platform, contoh format URL yang valid, dan catatan konten publik/non-DRM. |

---

## Fase 7: Riwayat, Pengaturan & Produktivitas (PR #37 – #42)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #37 | `feat/pr-37-settings-store` | `feat(storage): persist app settings to local config JSON` | A / B | Simpan & muat pengaturan (folder default, kualitas default, batas paralel, template nama file) di app config directory. |
| #38 | `feat/pr-38-history-store` | `feat(storage): persist download history with search and platform filtering` | B / A | Simpan riwayat unduhan secara persisten beserta timestamp, platform, path file, dan ukuran file. |
| #39 | `feat/pr-39-settings-page` | `feat(ui): build Settings page with folder picker, presets, and concurrency slider` | A / B | Antarmuka halaman Pengaturan yang terhubung langsung dengan backend persistence. |
| #40 | `feat/pr-40-history-page` | `feat(ui): build History page with search bar, platform chips, and redownload` | B / A | Halaman Riwayat dengan pencarian judul, filter 7 platform, buka folder, hapus entri, dan tombol unduh ulang. |
| #41 | `feat/pr-41-clipboard-watcher` | `feat(ui): add opt-in clipboard link detector toggle` | A / B | Fitur opsional (off by default) untuk menawarkan auto-fill ketika pengguna menyalin URL dari 7 platform yang didukung. |
| #42 | `feat/pr-42-keyboard-shortcuts` | `feat(ui): add keyboard shortcuts and accessibility improvements` | B / A | Shortcut keyboard (`Ctrl+V` fokus input, `Enter` inspeksi, `Ctrl+1..4` pindah tab, ARIA labels). |

---

## Fase 8: Kualitas, Pengujian & Rilis v1.0 (PR #43 – #48)

| PR | Branch | Judul PR | Driver / Co-Author | Ruang Lingkup & Kriteria Selesai |
| :-: | --- | --- | --- | --- |
| #43 | `feat/pr-43-ytdlp-updater` | `feat(engine): add yt-dlp version status check and update helper` | A / B | Cek apakah `yt-dlp` sudah usang dan sediakan tombol bantuan pembaruan agar dukungan 7 platform tetap lancar. |
| #44 | `feat/pr-44-advanced-network` | `feat(engine): add optional download speed limit and proxy configuration` | B / A | Tambahkan opsi batas bandwidth (`--limit-rate`) dan pengaturan proxy opsional di pengaturan lanjutan. |
| #45 | `test/pr-45-rust-unit-tests` | `test(core): expand Rust unit tests for all 7 parsers, queue, and progress` | A / B | Tingkatkan cakupan test backend untuk edge-case URL, sanitasi filename, dan parsing output `yt-dlp`. |
| #46 | `test/pr-46-frontend-tests` | `test(ui): add Vitest setup and tests for URL input, badges, and format selector` | B / A | Tambahkan Vitest + Testing Library dan hubungkan ke GitHub Actions CI. |
| #47 | `build/pr-47-tauri-bundling` | `build(tauri): configure app icons, window metadata, and installer targets` | A / B | Lengkapi ikon aplikasi Simpan, metadata installer (NSIS/MSI/DMG/AppImage), dan optimasi ukuran build. |
| #48 | `chore/pr-48-v1-release` | `chore(release): add GitHub release workflow, CHANGELOG, and v1.0.0 docs` | B / A | Tambahkan `CHANGELOG.md`, panduan pengguna final, dan workflow GitHub Releases untuk rilis `v1.0.0`! |

---

## Checklist Progres Badge Pair Extraordinaire

- [ ] **1 merged PR** — Default (Tier 1) *(sudah kamu miliki!)*
- [ ] **10 merged PRs** — Bronze (`x2`) → Tercapai sekitar **PR #09–#10**
- [ ] **24 merged PRs** — Silver (`x3`) → Tercapai sekitar **PR #23–#24**
- [ ] **48 merged PRs** — Gold (`x4`) → Tercapai maksimal di **PR #48** untuk kamu dan temanmu!
