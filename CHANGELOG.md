# Changelog

Seluruh perubahan penting pada aplikasi desktop **Simpan** didokumentasikan dalam berkas ini.

Format catatan mengacu pada [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/), dan proyek ini mengikuti [Semantic Versioning](https://semver.org/lang/id/).

---

## [1.0.1] - 2026-12-24

Rilis pemeliharaan **Simpan v1.0.1** berfokus pada diagnostik ramah privasi, kompatibilitas lingkungan pengujian Node.js modern, serta perluasan menyeluruh pengujian otomatis frontend.

### Ditambahkan
- **Info Diagnostik Sistem Ramah Privasi (`src/lib/diagnostics.ts` & `SettingsView`):** Tombol **Salin Info Diagnostik** di tab Pengaturan yang menghasilkan ringkasan Markdown versi aplikasi, OS, status `yt-dlp`/`FFmpeg`, dan konfigurasi jaringan dengan penyamaran otomatis kredensial proxy (`***@host:port`) serta tanpa menyertakan path direktori pribadi maupun riwayat.
- **Perluasan Suite Pengujian Frontend (58 Vitest Tests di 14 File):** Menambahkan cakupan komprehensif untuk `HistoryView`, `SettingsView`, `QueueView`, `PlatformMatrixModal`, `PlaylistPicker`, `MultiMediaPicker`, `BatchUrlInput`, `ActiveDownloadCard`, `ClipboardWatcherToggle`, `ClipboardSuggestionBanner`, `KeyboardShortcutsModal`, `useKeyboardShortcuts`, dan `diagnostics`.

### Diperbaiki
- **Kompatibilitas `localStorage` pada Node.js 25+ & jsdom (`src/test/setup.ts`):** Menambahkan fallback in-memory `Storage` aman saat global `localStorage` eksperimental Node.js belum diinisialisasi sehingga seluruh suite Vitest deterministik lintas versi Node.
- **Dokumentasi Pemecahan Masalah (`docs/USER_GUIDE.md`):** Menambahkan panduan penggunaan fitur **Salin Info Diagnostik** saat melaporkan kendala.

---

## [1.0.0] - 2026-12-24

Rilis publik perdana **Simpan v1.0.0** — aplikasi desktop lintas platform (**Windows, macOS, dan Linux**) berbasis **Tauri v2 (Rust + React/TypeScript)** dengan engine `yt-dlp` dan `FFmpeg` untuk mengunduh video serta audio **publik (non-DRM)** dari 7 platform media sosial.

### Ditambahkan

#### Fondasi, Antarmuka & Dependensi (Fase 1)
- Kontrak model domain terpadu 1:1 antara Rust (`src-tauri/src/core/models.rs`) dan TypeScript (`src/types/media.ts`).
- Detektor binary & versi otomatis untuk `yt-dlp` dan `ffmpeg` lintas OS (`src-tauri/src/core/dependencies.rs`) beserta banner **Dependency Doctor** dan modal panduan instalasi Windows (`winget`), macOS (`brew`), dan Linux (`apt`/`pipx`).
- Layout desktop modern (`AppShell` + `Sidebar`) dengan navigasi 4 tab utama: **Download**, **Antrean**, **Riwayat**, dan **Pengaturan**.
- Dukungan tema **Gelap**, **Terang**, dan **Ikuti Sistem** dengan variabel CSS semantik dan persistensi lokal.

#### Deteksi & Normalisasi 7 Platform Publik (Fase 2)
- Router & parser URL khusus untuk 7 platform publik: **TikTok, YouTube, Instagram, Facebook, X (Twitter), Pinterest, dan Threads**.
- Normalisasi URL kanonis, pembersihan parameter tracking (`si`, `igsh`, `mibextid`, `s`, `t`, `is_from_webapp`, dll.), dukungan tautan pendek (`youtu.be`, `vm.tiktok.com`, `vt.tiktok.com`, `fb.watch`, `pin.it`, `/share/`), serta penolakan domain tiruan dan halaman non-media (profil, pencarian, login).
- Komponen `SmartUrlInput` dengan deteksi platform real-time, badge warna platform, chip konteks (`Playlist`, `Carousel`, `Short Link`), tombol **Tempel** & **Bersihkan**, serta fallback parser browser untuk pratinjau Vite.

#### Inspeksi Metadata & Pemilihan Format (Fase 3)
- Eksekutor metadata `yt-dlp --dump-json` secara async dengan timeout, `CREATE_NO_WINDOW` di Windows, retry `ETXTBSY` di Unix, dan pemetaan error ramah pengguna (`drm_protected`, `private_or_auth_required`, `geo_restricted`, `media_unavailable`, `rate_limited`, `timed_out`).
- Normalizer format video/audio & preset kualitas (`Terbaik`, `1080p Full HD`, `720p HD`, `480p SD`, `Audio MP3`, `Audio M4A`, serta format spesifik per `format_id`).
- Komponen `MediaPreviewCard`, `FormatSelector` (tab mode Video vs Audio Saja dengan estimasi ukuran), `MediaPreviewSkeleton`, dan `InspectErrorAlert` dengan tombol **Coba Lagi** otomatis untuk error yang dapat diulang.

#### Engine Unduhan, Progres Real-Time & Ekstraksi Audio (Fase 4)
- Builder argumen `yt-dlp` aman (separator `--` anti flag injection, sanitasi nama file lintas OS, perlindungan path traversal dan nama perangkat tercadang Windows).
- Parser output progres real-time (`percent`, `speed`, `downloaded/total bytes`, `ETA`, status post-processing `Muxing FFmpeg`, dan `FinalFilepath`) yang dialirkan lewat event Tauri `download://progress` dan `download://status`.
- Pemilih folder sistem via `tauri-plugin-dialog` lengkap dengan validasi izin tulis dan penanganan kolisi nama file otomatis (` (1)`, ` (2)`, dst.) agar file lama tidak tertimpa.
- Ekstraksi audio MP3 & M4A melalui FFmpeg dengan opsi bitrate (`Terbaik VBR 0`, `320 kbps`, `192 kbps`, `128 kbps`), penyematan metadata judul/kreator, serta cover thumbnail JPG.
- Komponen `ActiveDownloadCard` dengan progress bar animasi halus, kecepatan, ETA, dan ringkasan status.

#### Antrean Paralel, Batch Multi-URL & Aksi Cepat (Fase 5)
- `DownloadQueueManager` async berbasis `tokio::sync::Semaphore` dengan batas paralelisme dinamis (`1–6`, default `2`) dan state thread-safe.
- Kontrol penuh tugas antrean: **Batalkan** (menghentikan child process `yt-dlp` secara bersih dan membebaskan slot permit), **Coba Lagi**, **Hapus**, dan **Bersihkan Selesai**.
- Mode **Batch (Multi-URL)** (`BatchUrlInput`) untuk menempel banyak tautan per baris lengkap dengan komentar `#`, deduplikasi otomatis, dan deteksi otomatis saat menempel ≥ 2 baris di kolom tunggal.
- Halaman tab **Antrean** (`QueueView`) dengan filter status (**Semua**, **Aktif**, **Menunggu**, **Selesai**, **Gagal / Dibatalkan**), pengatur batas paralel, dan aksi massal.
- Aksi **Buka File** dan **Tampilkan di Folder** via `tauri-plugin-opener`, serta notifikasi **Toast** global (`ToastProvider`) yang aktif lintas tab.

#### Optimalisasi Spesifik 7 Platform & Subtitle (Fase 6)
- **YouTube:** Pemilihan subtitle publik (manual & otomatis) dalam mode **File `.SRT`** atau **Embed ke Video**, serta inspeksi playlist (`--flat-playlist`) dengan `PlaylistPicker` (pencarian judul, pilih semua/satuan, penandaan video privat/terhapus).
- **TikTok:** Preset khusus rasio vertikal 9:16 (MP4 H.264) dan ekstraksi **Sound TikTok** dengan penamaan file bersih.
- **Instagram & Threads:** Inspeksi postingan multi-media (Carousel/Thread) dan `MultiMediaPicker` dengan seleksi item spesifik (`--playlist-items`).
- **Facebook, X (Twitter) & Pinterest:** Pembersihan judul/fallback deskripsi otomatis serta dukungan klip pendek dan GIF animasi tanpa trek audio.
- Modal **Matriks 7 Platform & Panduan Penggunaan** (`PlatformMatrixModal`) berisi daftar kapabilitas, contoh URL valid (Salin & Coba), tips cepat, dan catatan kebijakan non-DRM.

#### Riwayat, Pengaturan Lokal & Produktivitas (Fase 7)
- Penyimpanan persisten lokal atomik tanpa cloud: `settings.json` (`SettingsStore`) dan `history.json` (`HistoryStore`, urutan terbaru dulu, batas retensi 500 entri, pencatatan otomatis ukuran file aktual saat unduhan selesai).
- Halaman **Pengaturan** (`SettingsView`) lengkap dengan pemilih folder default, template nama file `yt-dlp`, preset kualitas & bitrate audio, slider paralelisme `1–6`, mode & bahasa subtitle, tema, dan reset ke default.
- Halaman **Riwayat** (`HistoryView`) dengan pencarian instan (debounced), filter chip 7 platform dengan hitungan per platform, aksi **Buka File**, **Tampilkan di Folder**, **Unduh Ulang**, hapus satuan, serta bersihkan semua dengan konfirmasi 2 langkah.
- Detektor tautan clipboard **opt-in** (nonaktif secara default demi privasi) dengan pembersihan karakter zero-width dan prefix share-sheet, toggle cepat di header, dan banner saran dengan dukungan tombol `Esc`.
- Pintasan keyboard global (`Ctrl/⌘+1..4`, `Ctrl/⌘+V`, `Ctrl/⌘+K`/`/`, `Ctrl/⌘+/`/`?`, `Ctrl/⌘+S`, `Esc`), modal ringkasan `KeyboardShortcutsModal`, tautan **Lewati ke konten utama** (*skip-to-content*), navigasi panah WAI-ARIA untuk `tablist` & `radiogroup`, dan label `aria-keyshortcuts`.

#### Kualitas, Jaringan Lanjutan, Pengujian & Kemasan Desktop (Fase 8)
- Pemeriksaan kesegaran versi `yt-dlp` (CalVer age check) dan helper pembaruan `yt-dlp -U` beserta deteksi metode instalasi (`winget`, `brew`, `pipx`, `scoop`, standalone) di Dependency Doctor dan Pengaturan.
- Konfigurasi **Jaringan Lanjutan** opsional di Pengaturan: batas kecepatan unduhan (`--limit-rate`, mis. `500K`, `2M`, `5.5M`, `10M`) dan URL proxy (`--proxy`: `http://`, `https://`, `socks4://`, `socks5://`, `socks5h://`) yang divalidasi ketat dan diterapkan ke inspeksi maupun unduhan.
- **228+ pengujian Rust** (unit tests + integration tests di `src-tauri/tests/` mencakup matriks 7 parser, antrean, storage, sanitasi nama file, parser progres, dan validasi konfigurasi bundle) serta **18 pengujian frontend Vitest + Testing Library** yang terintegrasi ke GitHub Actions CI.
- Ikon aplikasi kustom lintas platform (`public/simpan-icon.svg`, `.ico`, `.icns`, PNG multi-resolusi), metadata jendela & CSP Tauri v2, target installer (`nsis`, `msi`, `dmg`, `app`, `deb`, `appimage`), serta profil release Rust teroptimasi (`lto = true`, `strip = true`, `opt-level = "s"`).
- Panduan pengguna lengkap ([docs/USER_GUIDE.md](./docs/USER_GUIDE.md)) dan pembaruan dokumentasi rilis v1.0.0.

### Kebijakan & Keamanan
- Simpan secara tegas hanya mendukung konten **publik dan non-DRM**. Tidak ada fitur pembobolan DRM (Widevine/FairPlay/PlayReady), paywall, akun privat tanpa otorisasi, maupun bypass CAPTCHA/anti-bot.
- Seluruh konfigurasi dan riwayat disimpan lokal di perangkat pengguna tanpa telemetri, akun, atau layanan cloud.

[1.0.1]: https://github.com/doaibu0000000/Simpan/releases/tag/v1.0.1
[1.0.0]: https://github.com/doaibu0000000/Simpan/releases/tag/v1.0.0
