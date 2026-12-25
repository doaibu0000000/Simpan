# Catatan Perubahan (Changelog)

Seluruh perubahan penting pada **Simpan** didokumentasikan dalam berkas ini.
Format mengikuti [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) dan penomoran mengikuti [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [2.1.0] - 2026-12-25

**Installer Langsung (`.exe` Setup & Portabel, `.dmg`, `.deb`), Akselerasi Ekstrem 7 Platform & Playlist, serta Penyempurnaan UI Presisi!**

### Ditambahkan
- **Paket Installer Langsung Siap Pasang (Tanpa Ekstrak `.zip`):**
  - **Windows:** Installer native `Simpan-v2.1.0-windows-x64-Setup.exe` (Inno Setup tanpa butuh Admin/UAC, shortcut Desktop & Start Menu, Uninstall rapi di Pengaturan Windows) + biner portabel langsung `Simpan-v2.1.0-windows-x64.exe`.
  - **macOS (Apple Silicon):** Paket aplikasi `Simpan-v2.1.0-macos-arm64.dmg` berisi `Simpan.app` siap tarik ke `Applications`.
  - **Linux (Ubuntu/Debian):** Paket installer `Simpan-v2.1.0-linux-x64.deb` lengkap dengan ikon dan entri menu desktop.
- **Mesin Unduhan & Ekstraksi Kilat Murni Rust di Semua 7 Platform:**
  - Ekstraktor kilat murni Rust untuk YouTube (`VISIONOS 1.02` ~130 ms) serta TikTok, Instagram (termasuk `/share/` & Carousel), X/Twitter, Facebook, Pinterest, dan Threads (2–10× lebih cepat dari `yt-dlp`) dengan pemanasan koneksi & prefetch latar belakang instan.
  - Unduhan paralel 16-worker HTTP Range dengan jalur native `&range=` YouTube, NTFS *sparse*, remux simultan Video+Audio, budget worker adaptif anti-kongesti TCP, dan resolusi JIT untuk seluruh video Playlist & Unduh Massal.
- **Dukungan Penuh Tautan Serial/Show YouTube (`/show/VL...` & `/browse/VL...`):** Otomatis dibedakan dari video tunggal (`youtu.be/...`), dilengkapi prefetch playlist latar belakang dan pemilih paralel langsung (`1 / 2 / 3 / 4 / 6` video) di modal Playlist.
- **Penomoran Otomatis File Duplikat `(1)`, `(2)`, dst.:** Berlaku menyeluruh di mesin cepat Rust maupun jalur `yt-dlp` via folder staging terisolasi + kunci finalisasi atomik sehingga file lama tidak pernah tertimpa atau dilewati.

### Diperbaiki
- **Penutupan Jendela Bersih & Instan (`×`):** Pembatalan antrean aktif & pohon proses `yt-dlp`/`ffmpeg` seketika + `shutdown_timeout` Tokio sehingga tombol tutup selalu keluar bersih (`ExitCode 0`) tanpa hang/crash.
- **Thumbnail Tajam HD & Proporsional:** Resolusi cache dinaikkan ke batas sisi `720 px` (`Lanczos3` + GPU trilinear mipmap) dan crop proporsional `UniformToFill` di seluruh kartu & modal.
- **Logo & Presisi UI:** Logo aplikasi baru folder pelangi berukuran penuh standar Windows 11 (`24×22 px`), ukuran kotak toolbar (`54 px`) & pil status (`30 px`) presisi, flyout Riwayat tertambat rapi, dan ikon vektor presisi TrueType.

---

## [2.0.0] - 2026-12-25

**Migrasi Total ke 100% Full Rust + `egui`!**

Seluruh lapisan Tauri, WebView, React, TypeScript, Node.js, dan pembungkus Android dihapus dan diganti dengan aplikasi desktop murni Rust yang jauh lebih cepat, lebih ringan, dan lebih ramping — dengan tetap mempertahankan **`yt-dlp`** sebagai mesin ekstraktor media yang sering diperbarui.

### Ditambahkan
- **Antarmuka Native `egui` (`eframe` OpenGL/glow):**
  - Desain minimalis jendela tunggal bergaya **AlurStudio Dark Cyan** (`#1C1C1C` / `#262626` / `#00C1CD`) lengkap dengan pilihan tema **Terang**.
  - Ikon vektor tajam digambar langsung menggunakan `egui::Painter` tanpa ketergantungan font ikon eksternal.
  - Pemuat & cache thumbnail asinkron murni Rust (`ureq` + `image`) berbatas memori (maksimal 64 tekstur).
  - Seluruh modal interaktif: Pemilih Kualitas (Video/Audio, Subtitle `.SRT`/Embed, Nama Berkas Kustom, Format Lanjutan ID spesifik, Pemilih Carousel, Pemilih Playlist YouTube), Riwayat Unduhan (pencarian + filter 7 platform), Unduh Massal, Panduan 7 Platform, Pengaturan lengkap, Dokter Dependensi per OS, dan Toast melayang.
- **Integrasi Sistem Operasi Murni Rust:** Dialog folder & berkas native (`rfd`), pemantau clipboard opt-in (`arboard`), buka berkas & sorot di Explorer/Finder (`opener`), direktori standar OS (`dirs`), serta penyematan ikon native Windows (`winresource`).
- **Klien HTTP Murni Rust (`src/core/http.rs`):** Menggantikan ketergantungan perintah eksternal `curl` pada fallback publik Threads memakai `ureq` dengan dukungan TLS bawaan OS dan proxy.
- **Dokumentasi & Antarmuka Penuh Bahasa Indonesia:** Seluruh `README.md`, panduan pengguna, dokumentasi arsitektur, catatan perubahan, dan label antarmuka ditulis dalam Bahasa Indonesia yang jelas dan alami.

### Dihapus
- Menghapus seluruh tumpukan Tauri v2, React 19, TypeScript, Vite, Vitest, Node.js (`package.json`, `node_modules`, `src-tauri/`), serta proyek Android Kotlin/Gradle (`android/`).

---

## [1.1.1] - 2026-12-24

Peningkatan keandalan ekstraksi lintas 7 platform media sosial publik, fallback publik Threads, opsi cookies sesi lokal di Pengaturan Lanjutan, dan perbaikan klasifikasi error Instagram/Facebook serta domain regional Pinterest.

---

## [1.1.0] - 2026-12-24

Desain ulang antarmuka minimalis jendela tunggal bertema AlurStudio Dark Cyan dan rilis lintas sistem operasi.

---

## [1.0.1] - 2026-12-24

Penambahan fitur **Salin Diagnostik** ramah privasi (redaksi kredensial proxy otomatis) dan perluasan cakupan pengujian.

---

## [1.0.0] - 2026-12-24

Rilis perdana **Simpan** untuk mengunduh video dan audio publik (non-DRM) lintas 7 platform media sosial dengan antrean paralel async, ekstraksi audio FFmpeg, subtitle, playlist, riwayat lokal, dan penyimpanan pengaturan atomik.
