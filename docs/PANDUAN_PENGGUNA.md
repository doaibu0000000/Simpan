# Panduan Pengguna Simpan

Selamat datang di **Simpan v2.0** — aplikasi desktop **Full Rust + `egui`** untuk mengunduh video dan audio publik (non-DRM) dari 7 platform media sosial secara cepat, ringan, dan 100% lokal.

---

## 1. Persiapan Awal (`yt-dlp` & `FFmpeg`)

Saat pertama kali dibuka, Simpan otomatis memeriksa ketersediaan **`yt-dlp`** dan **`FFmpeg`** di sistem Anda.
Jika salah satunya belum terpasang, akan muncul pil peringatan berwarna kuning di bawah kotak tautan — klik **Panduan pasang** untuk menyalin perintah pemasangan sesuai sistem operasi Anda:

- **Windows:** `winget install yt-dlp.yt-dlp` dan `winget install Gyan.FFmpeg`
- **macOS:** `brew install yt-dlp ffmpeg`
- **Linux (Debian/Ubuntu):** `sudo apt update && sudo apt install -y ffmpeg` lalu `pipx install yt-dlp`

Setelah memasang, klik **Periksa ulang** (atau buka ulang Simpan).

---

## 2. Mengunduh Video atau Audio Tunggal

1. Salin tautan publik dari salah satu dari 7 platform (**TikTok, YouTube, Instagram, Facebook, X/Twitter, Pinterest, Threads**).
2. Tempel ke kotak tautan di bagian atas. Simpan langsung menampilkan lencana platform secara otomatis.
3. Tekan **Enter** atau klik tombol **Unduh**.
4. Pada jendela **Pilih kualitas unduhan**:
   - Pilih tab **Video** atau **Audio**.
   - Jika video memiliki subtitle publik (misalnya YouTube CC), pilih mode **Simpan berkas .SRT** atau **Tanamkan di video** beserta bahasanya.
   - *(Opsional)* Isi **Nama berkas** jika ingin menamai sendiri (kolisi nama file otomatis dicegah dengan tambahan `(1)`, `(2)`, dst.).
   - *(Opsional)* Buka bagian **Format lanjutan / ID spesifik yt-dlp** bila ingin memilih stream mentah tertentu.
   - Klik tombol **Unduh** pada kualitas pilihan Anda.

---

## 3. Mode Multi-Konten

- **Unduh Massal (Multi-Tautan):** Klik ikon daftar massal (atau tekan `Ctrl+B`), atau langsung tempel 2 baris tautan atau lebih ke kotak tautan utama. Baris kosong dan baris komentar diawali `#` otomatis diabaikan, sedangkan tautan duplikat disaring otomatis.
- **Playlist YouTube:** Tempel tautan playlist YouTube (atau klik tautan *"Muat seluruh playlist"* saat memeriksa video yang memiliki parameter `list=`). Anda dapat menyaring judul, memilih video tertentu, lalu mengunduh semuanya sekaligus.
- **Carousel Instagram & Multi-Media Threads:** Saat tautan memuat lebih dari satu klip, Simpan otomatis membuka pemilih item sehingga Anda dapat mencentang klip mana saja yang ingin diunduh.

---

## 4. Mengelola Antrean, Riwayat & Folder Tujuan

- **Kontrol Tugas:** Pada setiap kartu unduhan Anda dapat **Membatalkan** tugas berjalan/menunggu, **Mencoba Ulang** tugas gagal/dibatalkan, **Membuka Berkas**, **Menampilkan di Folder**, atau **Menghapus** dari daftar.
- **Riwayat Unduhan (`Ctrl+H`):** Menyimpan hingga 500 unduhan terakhir secara lokal di `history.json`. Mendukung pencarian cepat, filter 7 platform, buka folder berkas, dan klik satu kali untuk memeriksa/mengunduh ulang tautan lama.
- **Folder Tujuan:** Lihat bagian bawah jendela (**Simpan ke**). Klik ikon folder padat untuk membuka folder tersebut, atau ikon pensil untuk mengganti lokasi simpan bawaan.

---

## 5. Pengaturan & Opsi Lanjutan (`Ctrl+,`)

- **Batas Kecepatan:** Pilih preset (`500 KB/dtk`, `1 MB/dtk`, `2 MB/dtk`, `5 MB/dtk`, `10 MB/dtk`) atau masukkan nilai kustom seperti `2.5M`.
- **Unduhan Paralel:** Atur jumlah unduhan bersamaan antara `1` hingga `6` (bawaan `2`).
- **Kualitas Audio:** Pilih `Terbaik (VBR 0)`, `320 kbps`, `192 kbps`, atau `128 kbps` untuk ekstraksi MP3/M4A.
- **Tema:** Pilih **Gelap (AlurStudio Default)** atau **Terang**.
- **Pemantau Clipboard (Opt-In):** Mati secara bawaan demi privasi. Jika diaktifkan, Simpan menawarkan pil unduh cepat ketika Anda menyalin tautan yang didukung.
- **Lanjutan (Cookies, Proxy & Pembaruan `yt-dlp`):**
  - Aktifkan **Cookies Browser** atau pilih berkas Netscape `cookies.txt` bila Instagram atau Facebook meminta login saat mengakses postingan publik.
  - Masukkan **URL Proxy** (`http://`, `https://`, `socks4://`, `socks5://`, `socks5h://`) bila diperlukan.
  - Klik **Perbarui yt-dlp** kapan saja untuk menjalankan `yt-dlp -U`.
  - Klik **Salin diagnostik** untuk menyalin ringkasan sistem yang aman dibagikan saat melaporkan kendala (kredensial proxy otomatis disamarkan).

---

## 6. Pintasan Papan Ketik

| Pintasan | Fungsi |
| --- | --- |
| `Ctrl+L` / `Ctrl+K` | Fokus ke kotak input tautan |
| `Enter` | Memeriksa tautan yang sedang diketik |
| `Ctrl+H` | Buka / tutup Riwayat Unduhan |
| `Ctrl+B` | Buka modal Unduh Massal |
| `Ctrl+,` | Buka Pengaturan |
| `F1` | Buka panduan 7 Platform Didukung |
| `Esc` | Tutup modal aktif |

---

## 7. Pemecahan Masalah Singkat

- **Gagal mengekstrak video TikTok / YouTube / Instagram:** Buka **Pengaturan → Lanjutan → Perbarui yt-dlp**, lalu coba kembali.
- **Instagram / Facebook menampilkan pesan login / batas akses (HTTP 429):** Aktifkan **Cookies Browser** (mis. Chrome/Edge/Firefox) atau berkas `cookies.txt` di **Pengaturan → Lanjutan**.
- **Gagal mengunduh MP3/M4A atau video HD tanpa suara:** Pastikan `FFmpeg` terpasang dan terdeteksi hijau pada **Dokter Dependensi**.
- **Ingin melaporkan bug:** Klik **Pengaturan → Lanjutan → Salin diagnostik**, lalu tempel hasilnya saat membuka *Issue* di GitHub.
