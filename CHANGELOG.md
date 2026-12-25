# Catatan Perubahan (Changelog)

Seluruh perubahan penting pada **Simpan** didokumentasikan dalam berkas ini.
Format mengikuti [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) dan penomoran mengikuti [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
