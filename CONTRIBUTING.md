# Panduan Kontribusi Simpan

Terima kasih atas minat Anda untuk berkontribusi pada **Simpan**! Panduan ini menjelaskan cara menyiapkan proyek secara lokal, aturan proyek, dan langkah mengirim *Pull Request*.

---

## Batasan & Kebijakan Proyek

Sebelum mengusulkan fitur atau perbaikan, harap pahami prinsip dasar Simpan:

- **Hanya Konten Publik & Non-DRM:** Simpan hanya memproses media publik non-DRM. Kontribusi yang bertujuan membobol DRM, *paywall*, scraping akun privat tanpa izin, atau melewati CAPTCHA/anti-bot tidak akan diterima.
- **Privasi 100% Lokal:** Seluruh konfigurasi, riwayat, dan diagnostik harus tetap lokal tanpa telemetri maupun pelacakan pihak ketiga.
- **Full Rust + `egui` + `yt-dlp`:** Jaga agar seluruh aplikasi tetap murni Rust (`egui`/`Tokio`), ringan, dan hanya bergantung pada `yt-dlp` (serta `FFmpeg` opsional) sebagai binary eksternal.

---

## Persiapan Lokal

### Prasyarat

- **Rust & Cargo** (versi stabil `1.95+`)
- **`yt-dlp`** dan **`FFmpeg`** di `PATH` sistem
- **Linux:** `pkg-config libssl-dev libfontconfig1-dev libxkbcommon-dev libwayland-dev libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev`

### Menjalankan Secara Lokal

```bash
cargo run
```

---

## Pemeriksaan Sebelum Mengirim Pull Request

Pastikan seluruh pemeriksaan berikut lulus tanpa kesalahan maupun peringatan:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Susunan Kode

- **`src/core/`**: Seluruh logika domain (parser 7 platform, mesin `yt-dlp`, antrean Tokio, penyimpanan JSON, formatters, diagnostik, dan klien HTTP). Wajib tetap independen dari `egui` agar mudah diuji otomatis.
- **`src/ui/`**: Antarmuka desktop `egui` (`app.rs`, `theme.rs`, `icons.rs`, `thumbnails.rs`, dan `components/`).
- **`tests/`**: Pengujian integrasi menyeluruh untuk matriks 7 platform, paralelisme antrean, penyimpanan lokal, dan kasus tepi nama berkas/progres.

---

## Alur Pull Request

1. *Fork* repositori dan buat cabang khusus dari `main` (mis. `feat/fitur-baru` atau `fix/perbaikan-bug`).
2. Gunakan pesan commit yang jelas dan terstruktur (mis. `feat(...)`, `fix(...)`, `docs(...)`, `refactor(...)`, `test(...)`).
3. Isi templat *Pull Request* dan pastikan seluruh pekerjaan CI GitHub Actions berstatus hijau.
4. Untuk laporan bug, Anda dapat menyalin ringkasan sistem aman dari **Pengaturan → Lanjutan → Salin diagnostik**.
