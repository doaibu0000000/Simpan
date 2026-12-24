# Panduan Pengguna Simpan v1.0.1

Selamat datang di **Simpan** — aplikasi desktop lintas platform (**Windows, macOS, dan Linux**) untuk mengunduh video dan audio **publik (non-DRM)** dari 7 platform media sosial dengan antarmuka bersih, cepat, dan sepenuhnya lokal.

> **Batasan Penggunaan (Konten Publik & Non-DRM)**  
> Simpan hanya dirancang untuk konten yang dapat diakses secara publik dan tidak dilindungi DRM. Simpan **tidak** menyediakan fitur bypass DRM, paywall/langganan berbayar, akun privat yang memerlukan login, maupun anti-bot/CAPTCHA. Hormati hak cipta dan ketentuan masing-masing kreator serta platform.

---

## Daftar Isi

1. [Prasyarat & Instalasi Dependensi (`yt-dlp` & `FFmpeg`)](#1-prasyarat--instalasi-dependensi-yt-dlp--ffmpeg)
2. [7 Platform yang Didukung & Contoh Format URL](#2-7-platform-yang-didukung--contoh-format-url)
3. [Cara Mengunduh Media](#3-cara-mengunduh-media)
4. [Mengelola Antrean Paralel & Aksi Cepat](#4-mengelola-antrean-paralel--aksi-cepat)
5. [Riwayat Unduhan Lokal & Unduh Ulang](#5-riwayat-unduhan-lokal--unduh-ulang)
6. [Pengaturan Lokal & Jaringan Lanjutan](#6-pengaturan-lokal--jaringan-lanjutan)
7. [Pintasan Keyboard & Aksesibilitas](#7-pintasan-keyboard--aksesibilitas)
8. [Pemecahan Masalah Umum (Troubleshooting)](#8-pemecahan-masalah-umum-troubleshooting)
9. [Privasi & Lokasi Berkas Lokal](#9-privasi--lokasi-berkas-lokal)

---

## 1. Prasyarat & Instalasi Dependensi (`yt-dlp` & `FFmpeg`)

Simpan mengandalkan dua perangkat lunak open-source lokal di `PATH` sistem Anda:
- **`yt-dlp`**: membaca metadata publik, daftar format, subtitle, playlist, carousel, dan mengunduh aliran media.
- **`FFmpeg`**: menggabungkan video+audio resolusi tinggi (muxing HD/4K), menanamkan subtitle (embed CC), dan mengekstrak audio MP3/M4A lengkap dengan metadata & cover art.

### Windows (via `winget`)
```powershell
winget install yt-dlp.yt-dlp
winget install Gyan.FFmpeg
```

### macOS (via Homebrew)
```bash
brew install yt-dlp ffmpeg
```

### Linux (Debian / Ubuntu)
```bash
sudo apt update && sudo apt install -y ffmpeg
pipx install yt-dlp
```
*(Untuk Fedora/Arch, gunakan `dnf` atau `pacman` sesuai distro Anda.)*

### Dependency Doctor & Pembaruan `yt-dlp`
- Saat aplikasi dibuka, banner **Dependency Doctor** otomatis memeriksa apakah `yt-dlp` dan `ffmpeg` sudah ditemukan beserta nomor versinya.
- Klik **Panduan Instalasi** jika salah satu binary belum terpasang, lalu klik **Cek Ulang** setelah selesai memasang.
- Karena platform media sosial sering memperbarui struktur halamannya, Simpan memantau usia versi `yt-dlp` Anda dan menampilkan tombol **Perbarui yt-dlp** (di banner maupun di tab **Pengaturan**) agar dukungan 7 platform tetap lancar.

---

## 2. 7 Platform yang Didukung & Contoh Format URL

Anda juga dapat membuka daftar ini kapan saja di dalam aplikasi melalui tombol **Panduan Platform** di pojok kanan atas header.

| Platform | Kapabilitas Utama | Contoh Format URL Valid |
| --- | --- | --- |
| **TikTok** | Video vertikal 9:16 (MP4 H.264), Sound MP3/M4A, short link `vm`/`vt` | `https://www.tiktok.com/@kreator/video/7345678901234567890`<br>`https://vm.tiktok.com/ZM6abc123` |
| **YouTube** | Video hingga 4K, Audio MP3/M4A, Subtitle `.SRT`/Embed, Playlist Picker | `https://www.youtube.com/watch?v=dQw4w9WgXcQ`<br>`https://youtu.be/dQw4w9WgXcQ`<br>`https://www.youtube.com/playlist?list=PL...` |
| **Instagram** | Reels HD, postingan Carousel multi-klip, Audio MP3/M4A, tautan `/share/` | `https://www.instagram.com/reel/Cx9AbC12345/`<br>`https://www.instagram.com/p/Cx9AbC12345/` |
| **Facebook** | Watch, Reels, video halaman publik, GIF/video pendek, `fb.watch` | `https://www.facebook.com/reel/987654321098765`<br>`https://fb.watch/ab12CD34ef` |
| **X (Twitter)** | Video publik & GIF animasi (`x.com` & `twitter.com`), pembersihan judul otomatis | `https://x.com/rustlang/status/1890123456789012345` |
| **Pinterest** | Video Pin, GIF publik, short link `pin.it` | `https://www.pinterest.com/pin/1234567890123456/`<br>`https://pin.it/4aBcDeF` |
| **Threads** | Video tunggal & postingan multi-media (`threads.com` & `threads.net`) | `https://www.threads.com/@simpan/post/CuX_uyAB012` |

> **Catatan:** Parameter tracking seperti `?si=...`, `?igsh=...`, `?mibextid=...`, `?s=20`, dan `?is_from_webapp=1` otomatis dibersihkan oleh Simpan saat menormalisasi tautan.

---

## 3. Cara Mengunduh Media

### A. Tautan Tunggal (Video, Audio & Subtitle)
1. Buka tab **Download** (`Ctrl+1` / `⌘+1`).
2. Tempel URL publik pada kolom input (atau klik **Tempel**). Badge platform akan muncul secara otomatis.
3. Pilih **Folder Tujuan** bila ingin menyimpan di luar folder unduhan default.
4. Klik **Periksa Media** (atau tekan `Enter`).
5. Setelah kartu pratinjau muncul, pilih tab **Video** atau **Audio Saja**:
   - **Video:** Pilih preset (`Terbaik`, `1080p Full HD`, `720p HD`, `480p SD`) atau pilih ID format spesifik di dropdown lanjutan.
   - **Audio Saja:** Pilih **Audio MP3** atau **Audio M4A** (memerlukan `FFmpeg`).
   - **Subtitle Publik (CC):** Jika tersedia (misalnya pada YouTube), pilih **Tanpa Subtitle**, **Unduh File .SRT**, atau **Embed ke Video**, lalu centang bahasa yang diinginkan.
6. Klik **Mulai Unduhan**.

### B. Mode Batch (Multi-URL)
1. Klik tab **Batch (Multi-URL)** di bagian atas kartu unduhan — atau cukup tempel 2+ baris URL sekaligus di kolom tunggal agar Simpan otomatis beralih ke mode Batch.
2. Masukkan satu tautan per baris (baris kosong dan baris komentar diawali `#` otomatis diabaikan; tautan duplikat otomatis disaring).
3. Pilih preset kualitas batch, lalu klik tombol antrekan untuk memproses seluruh tautan secara paralel.

### C. YouTube Playlist Picker
- Tempel URL `/playlist?list=...` lalu klik **Periksa Media**, atau klik tombol **Muat Daftar Playlist** ketika menempel URL `/watch?v=...&list=...`.
- Gunakan kolom pencarian judul untuk menyaring video, centang video yang diinginkan (video privat/terhapus otomatis ditandai nonaktif), pilih preset kualitas, lalu klik **Unduh N Video Terpilih**.

### D. Instagram Carousel & Threads Multi-Media
- Saat menginspeksi postingan publik Instagram (`/p/...`) atau Threads yang berisi lebih dari satu klip, Simpan otomatis menampilkan **Multi-Media Picker**.
- Centang klip tertentu (atau gunakan **Pilih Semua**), pilih preset kualitas, lalu klik **Unduh N Item Terpilih**.

---

## 4. Mengelola Antrean Paralel & Aksi Cepat

Buka tab **Antrean** (`Ctrl+2` / `⌘+2`) untuk memantau seluruh tugas secara real-time:
- **Batas Paralelisme (`1–6`):** Atur jumlah unduhan bersamaan (default `2`) langsung dari header antrean atau tab Pengaturan.
- **Filter Status:** Saring tugas berdasarkan **Semua**, **Aktif**, **Menunggu**, **Selesai**, atau **Gagal / Dibatalkan**.
- **Kontrol Tugas:**
  - **Batalkan:** Menghentikan tugas menunggu atau menutup proses `yt-dlp` yang sedang berjalan dengan bersih.
  - **Coba Lagi:** Mengulang tugas gagal/dibatalkan dengan konfigurasi aslinya.
  - **Hapus / Bersihkan Selesai:** Merapikan daftar antrean tanpa menghapus file hasil unduhan di disk.
- **Aksi Selesai & Toast:** Setiap unduhan yang selesai menampilkan tombol **Buka File** (memutar di aplikasi bawaan OS) dan **Tampilkan di Folder** (menyorot file di Explorer/Finder/file manager), baik di kartu unduhan maupun di notifikasi pojok kanan bawah.

---

## 5. Riwayat Unduhan Lokal & Unduh Ulang

Buka tab **Riwayat** (`Ctrl+3` / `⌘+3`):
- Setiap unduhan yang selesai otomatis dicatat secara lokal (maksimal 500 entri terbaru) lengkap dengan judul, platform, preset, ukuran file aktual, waktu unduh, dan path penyimpanan.
- Gunakan **kolom pencarian instan** (`Ctrl+K` atau `/`) untuk mencari berdasarkan judul, kreator, URL, atau nama file, serta **chip 7 platform** untuk menyaring sumber.
- Tekan **Unduh Ulang** pada entri mana pun untuk langsung kembali ke tab Download dengan URL tersebut terisi siap diperiksa ulang.
- Tombol **Hapus** atau **Bersihkan Semua Riwayat** hanya menghapus catatan di Simpan — file media di komputer Anda tetap aman.

---

## 6. Pengaturan Lokal & Jaringan Lanjutan

Buka tab **Pengaturan** (`Ctrl+4` / `⌘+4`), ubah preferensi, lalu klik **Simpan Pengaturan** (atau tekan `Ctrl+S` / `⌘+S`):
- **Folder Simpan & Template Nama File:** Pilih folder bawaan sistem atau folder kustom, serta atur template nama file `yt-dlp` (mis. `%(title).120B [%(id)s].%(ext)s`, `%(uploader)s - %(title).100B.%(ext)s`). Karakter path traversal (`..`, `/`, `\`) otomatis ditolak demi keamanan.
- **Kualitas Default & Audio:** Atur preset video/audio awal, bitrate audio FFmpeg (`Terbaik VBR 0`, `320`, `192`, `128 kbps`), serta opsi embed metadata & cover thumbnail JPG.
- **Performa Antrean & Subtitle:** Slider batas paralelisme `1–6`, mode subtitle default, dan prioritas bahasa (mis. `id,en`).
- **Tampilan & Detektor Clipboard Opt-In:** Pilih tema (`Ikuti Sistem`, `Gelap`, `Terang`) dan aktifkan/nonaktifkan **Detektor Tautan Clipboard** (mati secara default demi privasi; saat aktif dan jendela fokus, Simpan menawarkan auto-fill ketika Anda menyalin tautan publik dari 7 platform).
- **Jaringan Lanjutan (Batas Kecepatan & Proxy):**
  - **Batas Kecepatan (`--limit-rate`):** Pilih chip cepat (`Tanpa Batas`, `500K`, `1M`, `2M`, `5M`, `10M`) atau ketik nilai kustom seperti `2.5M` agar bandwidth jaringan tetap lega.
  - **URL Proxy Opsional (`--proxy`):** Masukkan proxy lokal/jaringan Anda dengan skema `http://`, `https://`, `socks4://`, `socks5://`, atau `socks5h://` (contoh: `http://127.0.0.1:8080` atau `socks5://127.0.0.1:1080`). Proxy otomatis digunakan untuk inspeksi metadata, playlist, dan unduhan.

---

## 7. Pintasan Keyboard & Aksesibilitas

Pintasan global otomatis dijeda saat Anda mengetik di kolom input/textarea atau saat dialog modal sedang terbuka.

| Pintasan (Windows/Linux) | Pintasan (macOS) | Fungsi |
| --- | --- | --- |
| `Ctrl + 1` .. `Ctrl + 4` | `⌘ + 1` .. `⌘ + 4` | Pindah cepat ke tab **Download**, **Antrean**, **Riwayat**, **Pengaturan** |
| `Ctrl + V` *(di luar input)* | `⌘ + V` *(di luar input)* | Pindah ke Download, fokus kolom URL, dan tempel tautan tunggal / batch |
| `Enter` *(di kolom URL)* | `Enter` *(di kolom URL)* | Periksa metadata, format, subtitle, atau playlist |
| `Ctrl + K` atau `/` | `⌘ + K` atau `/` | Fokus cepat kolom URL (Download) atau kolom pencarian (Riwayat) |
| `Ctrl + S` *(di Pengaturan)* | `⌘ + S` *(di Pengaturan)* | Simpan perubahan pengaturan lokal |
| `Ctrl + /` atau `?` | `⌘ + /` atau `?` | Buka / tutup modal ringkasan pintasan keyboard |
| `Esc` | `Esc` | Tutup modal aktif, bersihkan input/pencarian, atau abaikan banner clipboard |
| `Tab` / `Shift + Tab` | `Tab` / `Shift + Tab` | Navigasi fokus keyboard & tampilkan tautan **Lewati ke konten utama** |

---

## 8. Pemecahan Masalah Umum (Troubleshooting)

- **`yt-dlp` atau `FFmpeg` belum ditemukan:** Pastikan keduanya sudah terpasang di `PATH` sistem, lalu restart Simpan dan klik **Cek Ulang** pada banner Dependency Doctor.
- **Gagal membaca metadata atau format pada YouTube/TikTok/Instagram:** Perbarui `yt-dlp` ke versi terbaru melalui tombol **Perbarui yt-dlp** di Dependency Doctor / Pengaturan (atau jalankan perintah pembaruan yang direkomendasikan di terminal).
- **Error `Konten Dilindungi DRM` atau `Konten Privat / Butuh Login`:** Simpan memang tidak mendukung pembobolan DRM atau akun privat/berbayar. Pastikan tautan dapat dibuka secara publik di mode penyamaran (incognito) browser.
- **Error `Rate Limited (HTTP 429)` atau `Timeout`:** Tunggu beberapa saat lalu klik **Coba Lagi**, kurangi batas unduhan paralel ke `1–2`, atau periksa pengaturan proxy Anda.
- **Izin clipboard ditolak:** Browser/OS membatasi pembacaan clipboard otomatis. Anda tetap dapat menempel secara manual menggunakan `Ctrl+V` / `⌘+V` langsung pada kolom URL.
- **Menyalin Info Diagnostik untuk Laporan Masalah:** Buka tab **Pengaturan** (`Ctrl+4` / `⌘+4`) lalu klik **Salin Info Diagnostik** di bagian bawah kartu kanan. Simpan akan menyusun ringkasan versi aplikasi, OS, status `yt-dlp`/`FFmpeg`, dan pengaturan secara aman — kredensial proxy (`user:pass@`) otomatis disamarkan menjadi `***@host:port` dan path folder pribadi maupun riwayat tidak pernah disertakan.

---

## 9. Privasi & Lokasi Berkas Lokal

Simpan tidak mengirim data penggunaan ke server pihak ketiga. Seluruh konfigurasi dan riwayat disimpan lokal dalam format JSON di direktori konfigurasi sistem operasi Anda:
- **Windows:** `%APPDATA%\dev.doaibu.simpan\` (atau `%APPDATA%\Simpan\`)
- **macOS:** `~/Library/Application Support/dev.doaibu.simpan/`
- **Linux:** `~/.config/dev.doaibu.simpan/` (atau `$XDG_CONFIG_HOME/simpan/`)

Berkas yang disimpan:
- `settings.json` — preferensi aplikasi Anda (folder default, kualitas, paralelisme, tema, batas kecepatan, dan proxy).
- `history.json` — catatan riwayat unduhan selesai (maksimal 500 entri terbaru).
