# Catatan Perubahan (Changelog)

Seluruh perubahan penting pada **Simpan** didokumentasikan dalam berkas ini.
Format mengikuti [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) dan penomoran mengikuti [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [2.6.0] - 2026-12-26

**Hadir di Android (`.apk` Ultra-Ringan ~2 MB, 100% Full Rust + `egui`, Nol Java/Kotlin/WebView/FFmpeg)!**

### Ditambahkan
- **Aplikasi Android Native (`.apk` `arm64-v8a`, `src/ui/android_software.rs`):** Berjalan langsung lewat `NativeActivity` + rasterizer CPU zero-copy `ANativeWindow_lock` (berbagi mesin render CPU `software_renderer.rs` bersama Windows, tanpa shader cache GPU & tanpa WebView/Chromium).
- **Mesin Unduhan 16-Worker & Remuxer MP4 Native Android (`src/core/engine/android_muxer.rs`):** Seluruh 7 platform publik (YouTube, TikTok, Instagram, Facebook, X, Pinterest, Threads) diekstrak dan diunduh langsung secara paralel murni Rust dengan TLS `rustls`+`ring`. Penggabungan video DASH HD (`1080p`/`720p`/`480p`) + audio AAC menggunakan **`libmediandk.so` (`AMediaExtractor` + `AMediaMuxer`)** bawaan OS Android — 0 KB tambahan ke APK dan tanpa membundel FFmpeg puluhan MB.
- **Integrasi Android Native Murni Rust JNI (`src/core/android_bridge.rs`):**
  - Menyimpan langsung ke folder publik **`Download/Simpan`** melalui `MediaStore.Downloads` (API 29+, nol popup izin penyimpanan, langsung tampil di Galeri & aplikasi File).
  - Mendukung **Share → Simpan** (`ACTION_SEND` `text/plain`) langsung dari aplikasi YouTube, TikTok, Instagram, X, Facebook, Pinterest, dan Threads.
  - Akses papan klip native (`ClipboardManager`) & pemutar bawaan (`Intent.ACTION_VIEW`).
- **Ekstraktor Playlist YouTube Murni Rust (`playlist.rs`):** Mem-parsing `ytInitialData` langsung dalam ~200 ms — membuat playlist YouTube berjalan penuh di Android (tanpa `yt-dlp`) sekaligus mempercepat inspeksi playlist di desktop hingga ~10×.
- **Tata Letak Responsif Layar Ponsel (`toolbar.rs`, `download_list.rs`, `modals/*.rs`):** Otomatis beradaptasi pada layar sempit (`< 540 dp`) dengan kotak tautan penuh, tombol **Tempel** sekali ketuk, padding area aman status bar/kamera notch, serta kartu & dialog yang pas di layar ponsel — tanpa mengubah sedikit pun tampilan desktop.

---

## [2.5.0] - 2026-12-26

**Anti-Pembengkakan RAM Pasca-Unduhan Ekstrem (`36,4 MB` → `~1–5 MB` Otomatis Setelah Unduhan Selesai)!**

### Dioptimalkan
- **Pelepasan Pool Koneksi TLS & Buffer Unduhan Otomatis (`fast_download.rs`, `youtube_fast.rs`, `social_fast.rs`, `http.rs`):** Pool soket Schannel TLS (`SHARED_DOWNLOAD_AGENT`, `SHARED_YOUTUBE_AGENT`, `SHARED_SOCIAL_AGENT`, `SHARED_REDIRECT_AGENT`) kini otomatis dilepas saat seluruh unduhan selesai/diam, ukuran buffer baca per worker dipangkas (`256 KiB` → `64 KiB`), batas soket idle & waktu tunggu idle diperketat (`15–20 detik`), serta thread blocking Tokio otomatis ditutup setelah `2 detik` menganggur.
- **Pemadatan Heap Windows & Trim Working Set Otomatis (`win_software.rs`, `app.rs`):** Menjalankan `HeapCompact(GetProcessHeap(), 0)` + `SetProcessWorkingSetSize(-1, -1)` beserta pelepasan framebuffer CPU saat aplikasi diam pasca-unduhan, selesai menghapus daftar, menutup modal, atau diminimalkan — sehingga RAM Task Manager langsung turun kembali ke **~1–5 MB** setelah mengunduh banyak video sekaligus (bukan mengendap di 36+ MB).
- **Diet Tekstur Thumbnail 4× Lebih Hemat RAM (`thumbnails.rs`, `win_software.rs`):** Batas sisi terpanjang thumbnail disesuaikan ke **360 px** (tetap 2× lebih tajam dari ukuran kotak kartu/modal, bebas buram, 4× lebih kecil di RAM: `~285 KB` vs `1,11 MB`), batas cache tekstur dipangkas ke 12 entri dengan pembersihan otomatis tekstur tak terpakai + piramida mipmap ringkas (maks. 2 tingkat).
- **Pembersihan State Tugas Selesai (`queue.rs`, `app.rs`):** Rencana URL stream (`direct_plan`), channel hydration format, dan entri `prefetch_cache` langsung dilepas dari memori begitu tugas mencapai status selesai/dibatalkan.

### Diperbaiki
- **Retry Otomatis Thumbnail Saat Bandwidth Penuh (`thumbnails.rs`):** Thumbnail yang sempat timeout ketika beberapa video paralel menyedot 100% koneksi internet kini otomatis dicoba ulang (hingga 2× setelah jeda 4 detik, batas waktu 12 detik) agar tidak lagi tertahan pada ikon placeholder.

---

## [2.4.0] - 2026-12-26

**Pemasangan Otomatis Penuh (`yt-dlp`, `FFmpeg`, `ffprobe`) & Nol Ketergantungan Runtime Windows (`+crt-static`)!**

### Ditambahkan
- **Pemasang Otomatis Murni Rust di Dalam Aplikasi (`src/core/engine/auto_install.rs`):** Ketika Simpan dibuka di komputer baru yang belum memiliki `yt-dlp` atau `FFmpeg`, Simpan otomatis mengunduh biner resmi (`yt-dlp`, `ffmpeg`, `ffprobe`) tanpa hak Admin/UAC ke `%APPDATA%\Simpan\tools` (dilengkapi ekstraktor ZIP murni Rust via `flate2` + fallback `winget`/`brew`), menampilkan progres langsung di pil status & modal Dokter Dependensi, lalu langsung mengaktifkannya tanpa perlu restart.
- **Pemasangan Otomatis Saat Instalasi Windows (`Setup.exe`):** Wizard installer NSIS kini otomatis memeriksa apakah `yt-dlp` & `FFmpeg` sudah ada di komputer; bila sudah ada langsung dilewati instan, bila belum langsung dipasang otomatis tanpa membesarkan ukuran `Setup.exe` (~1,1 MB) maupun ukuran terpasang Simpan (~2,3 MB).
- **Zero Visual C++ Runtime Dependency (`+crt-static`):** Biner Windows kini menautkan CRT secara statis sehingga tidak lagi membutuhkan `VCRUNTIME140.dll` — langsung berjalan di 100% komputer Windows 10/11 baru.
- **Penemuan Otomatis Lintas Lokasi (`dependencies.rs`):** Otomatis memindai `PATH`, folder alat terkelola Simpan (`%APPDATA%\Simpan\tools`), `WinGet\Links`, `scoop\shims`, Homebrew macOS, dan `~/.local/bin` Linux serta meneruskannya ke seluruh subproses `yt-dlp` agar `ffmpeg` & `ffprobe` selalu ditemukan seketika tanpa reboot.

---

## [2.3.0] - 2026-12-26

**Diet RAM Ekstrem di Windows (`84,0 MB` → `~3,5–12 MB` di Task Manager) dengan Renderer 2D CPU Win32 GDI Murni Rust!**

### Dioptimalkan
- **Renderer 2D CPU Win32 GDI Murni Rust di Windows (`src/ui/win_software.rs`):** Menggantikan OpenGL (`eframe`/`glow`/`glutin`) di Windows dengan rasterizer `egui` CPU murni + presentasi langsung `SetDIBitsToDevice` dan titlebar gelap/terang DWM native. Driver GPU 3D desktop (`nvoglv64.dll` ~38 MB, `nvgpucomp64.dll` ~32 MB, serta buffer command/VRAM GPU ~55 MB) tidak lagi dimuat sehingga pemakaian RAM di Task Manager turun drastis dari **84,0 MB** menjadi hanya **~3,5–5 MB saat diam** dan **~12 MB saat aktif mengunduh** (0% CPU saat diam, bekerja mulus bahkan di PC tanpa OpenGL 3.2/VM/RDP), sekaligus memangkas ukuran biner lebih jauh (`~2,2 MB`).
- **Mipmap CPU Piramida untuk Thumbnail HD:** Thumbnail 720p yang ditampilkan pada kartu antrean, modal pilihan kualitas, dan riwayat tetap tampil super tajam bebas gerigi.
- **Penghematan Memori Font, Cache Thumbnail & Working Set:** Menghapus pemuatan `seguisym.ttf` (2,4 MB) yang tidak dibutuhkan di Windows, membatasi cache tekstur thumbnail ke 24 entri, serta memangkas halaman memori sementara startup/minimize via `SetProcessWorkingSetSize`.

### Diperbaiki
- **Stabilitas Jalur Cepat HTTP & Thumbnail di Build Rilis:** Mencabut flag eksperimental `-Z fmt-debug=none` dari pipeline rilis agar klien HTTP `ureq`, ekstraksi cepat 7 platform (~150 ms), dan pemuatan thumbnail HD selalu berjalan normal di semua biner rilis.

---

## [2.2.0] - 2026-12-26

**Diet Ekstrem Full Rust: Ukuran Terpasang Dipangkas ~75% (`9,51 MB` → ~`2 MB`) Tanpa Mengurangi Satu Fitur pun!**

### Dioptimalkan
- **Penggantian Stack Teks Berat (`harfrust`/`vello_cpu`/`skrifa`/`fontique`) ke `egui 0.33` (`ab_glyph`) + Font Native OS:** Memangkas ~1,6 MB kode rasterisasi font dan memuat langsung font bawaan OS (`Segoe UI` / `SF` / `Noto`/`DejaVu`) tanpa menanamkan berkas font ke dalam biner — menghasilkan startup lebih cepat (`< 200 ms`) dan pemakaian RAM lebih rendah.
- **Dekoder Gambar Native Windows (WIC `windowscodecs.dll`) + Fallback WebP Murni Rust:** Menggantikan tumpukan kodek `zune-jpeg` / `moxcms` / `png` di Windows memakai Windows Imaging Component bawaan OS dengan penskalaan `HighQualityCubic` HD (`720 px`), ditambah fallback otomatis `image-webp` agar thumbnail JPEG, PNG, maupun WebP selalu tajam.
- **Kompilasi Rilis Ekstrem (`build-std` + `panic=immediate-abort` + `location-detail=none` + `fmt-debug=none` + ICF):** Menghapus tabel unwind mati, metadata lokasi panik, string `log`/`tracing` rilis, serta mengoptimalkan ulang pustaka standar `std`/`core`/`alloc` untuk ukuran terkecil.
- **Installer Windows NSIS Ultra-Ringan (Menggantikan Inno Setup):** Menghilangkan uninstaller Delphi `unins000.exe` sebesar `4,27 MB` dan menggantinya dengan `Uninstall.exe` native NSIS (`~60 KB`), lengkap dengan kompresi LZMA Solid dan pembersihan otomatis sisa instalasi versi lama saat upgrade.
- **Optimasi Ikon Lossless:** Pengemasan ulang `assets/icon.ico` dan ikon jendela 48×48 (`4,6 KB`) tanpa menurunkan kualitas piksel sedikit pun.

---

## [2.1.0] - 2026-12-25

**Installer Langsung (`Setup.exe`, `.dmg`, `.deb`), Akselerasi Ekstrem 7 Platform & Playlist, serta Penyempurnaan UI Presisi!**

### Ditambahkan
- **Paket Installer Langsung Siap Pasang (Tanpa Ekstrak `.zip`):**
  - **Windows:** Installer native `Simpan-v2.1.0-windows-x64-Setup.exe` (Inno Setup tanpa butuh Admin/UAC, shortcut Desktop & Start Menu, Uninstall rapi di Pengaturan Windows).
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
