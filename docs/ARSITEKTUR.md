# Arsitektur Simpan (v2.0 — Full Rust + egui)

Dokumen ini menjelaskan rancangan arsitektur **Simpan** versi 2.0 yang dibangun secara penuh menggunakan **Rust** dan antarmuka grafis native **`egui` (`eframe` OpenGL/glow)**, dengan tetap mengandalkan **`yt-dlp`** sebagai mesin ekstraktor media eksternal yang mudah diperbarui.

---

## 1. Gambaran Umum Sistem

```text
┌──────────────────────────────────────────────────────────────────────┐
│                   Antarmuka Native egui (eframe/glow)                │
│  Toolbar · Pil Status · Daftar Unduhan · Bilah Simpan · 6 Modal      │
│  (src/ui/) — 0% CPU saat diam, repaint reaktif via request_repaint() │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ mpsc::channel<AppEvent> (tanpa IPC/JSON)
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│            Lapisan Layanan & Runtime Tokio (src/core/)               │
│  • service.rs       : Inspeksi media/playlist, persiapan antrean     │
│  • queue.rs         : DownloadQueueManager (tokio::sync::Semaphore)  │
│  • platform/*       : Router & normalizer ketat 7 platform publik    │
│  • storage/*        : SettingsStore & HistoryStore (JSON atomik)     │
│  • http.rs          : Klien HTTP murni Rust (ureq + native-tls)      │
│  • thumbnails.rs    : Dekoder & cache gambar LRU (image crate)       │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ tokio::process::Command (flag `--` aman)
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│                   Binary Eksternal di Sistem Pengguna                │
│  • yt-dlp (wajib)   : Metadata & pengunduhan lintas 7 platform       │
│  • FFmpeg (opsional): Muxing video+audio HD, ekstraksi MP3/M4A & CC  │
└──────────────────────────────────────────────────────────────────────┘
```

---

## 2. Alasan Desain Utama

1. **Tanpa WebView, Node.js, maupun Tauri:**
   - Seluruh tampilan dirender langsung oleh GPU melalui `eframe` (backend OpenGL `glow`).
   - Tidak ada proses browser tersembunyi, tidak ada jembatan IPC JSON antara frontend dan backend, sehingga pemakaian memori sangat rendah dan respons antarmuka instan.
2. **Tetap Memakai `yt-dlp` Eksternal:**
   - Ekstraktor situs media sosial berubah sangat cepat. Menjaga `yt-dlp` tetap sebagai binary eksternal yang diperiksa kesegarannya (CalVer) dan dapat diperbarui lewat satu tombol (`yt-dlp -U`) menjamin kompatibilitas jangka panjang tanpa perlu merilis ulang aplikasi setiap minggu.
3. **Semuanya Selain `yt-dlp` Murni Rust:**
   - Fallback halaman publik Threads kini memakai `ureq` (menggantikan perintah eksternal `curl`).
   - Pemuatan thumbnail, dialog folder/berkas native (`rfd`), clipboard (`arboard`), buka berkas/tampilkan di folder (`opener`), dan penyimpanan JSON atomik semuanya ditulis penuh dalam Rust.
4. **Pemisahan Bersih `core` vs `ui`:**
   - Seluruh logika bisnis berada di `src/core/` tanpa ketergantungan pada `egui`, sehingga ratusan pengujian unit & integrasi berjalan cepat tanpa perlu membuka jendela GUI.

---

## 3. Alur Data Asinkron

- **Inspeksi Tautan:** Saat pengguna menekan **Unduh**, `SimpanApp` meluncurkan task async di runtime Tokio (`2` worker thread) untuk menjalankan `yt-dlp --dump-json` (atau `--flat-playlist` untuk playlist YouTube). Hasilnya dikirim lewat `mpsc::Sender<AppEvent>` lalu memanggil `ctx.request_repaint()`.
- **Antrean Paralel:** `DownloadQueueManager` menjaga batas unduhan bersamaan `1..=6` memakai `tokio::sync::Semaphore` dan mengizinkan perubahan paralelisme secara dinamis saat runtime melalui guard RAII `ManagedQueuePermit`.
- **Progres Langsung:** `runner.rs` membaca `stdout` `yt-dlp` baris demi baris secara asinkron (menggunakan template terstruktur `SIMPAN_PROGRESS|...`, `SIMPAN_POSTPROCESS|...`, `SIMPAN_FILEPATH|...`) dan menyalurkan pembaruan langsung ke `EguiQueueSink`.
- **Pembatalan Bersih:** Setiap tugas memiliki `CancelToken` berbasis `tokio::sync::watch`. Ketika dibatalkan, seluruh pohon proses (`yt-dlp` beserta anak proses `ffmpeg`) langsung dihentikan (memakai `taskkill /T /F` di Windows dan `child.kill()` di Unix) dan permit antrean langsung bebas.
- **Pencatatan Riwayat Otomatis:** Saat status tugas mencapai `Completed`, `EguiQueueSink` langsung membaca ukuran berkas aktual di disk dan menyimpannya secara atomik ke `history.json` (dibatasi maksimal 500 entri terbaru).

---

## 4. Jaminan Keamanan & Privasi

- **Anti *Flag Injection*:** Semua argumen CLI `yt-dlp` divalidasi ketat (format ID, kode bahasa subtitle, item playlist, rate limit, skema proxy, allowlist browser cookies) dan seluruh URL selalu ditempatkan sesudah pemisah `--`.
- **Anti *Path Traversal* & Nama Terlarang OS:** Stem nama berkas disanitasi dari karakter ilegal, urutan `..`, karakter kontrol, serta nama perangkat Windows (`CON`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`), dan dilengkapi penomoran anti-kolisi otomatis (` (1)`, ` (2)`, dst.).
- **Anti Domain Tiruan:** Pencocokan domain dilakukan secara ketat sehingga domain palsu seperti `notyoutube.com` atau `youtube.com.evil.test` selalu ditolak.
- **Diagnostik Ramah Privasi:** Tombol **Salin Diagnostik** menyamarkan kredensial proxy (`***@host:port`) dan tidak pernah menyertakan path folder pribadi maupun riwayat unduhan.
