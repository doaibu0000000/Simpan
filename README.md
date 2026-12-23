# Simpan

Aplikasi desktop lintas platform (**Tauri v2: Rust + React/TypeScript**) untuk mengunduh video dan audio **publik (non-DRM)** dari 7 platform media sosial menggunakan `yt-dlp` dan `FFmpeg`:

- **TikTok**
- **YouTube**
- **Instagram**
- **Facebook**
- **X (Twitter)**
- **Pinterest**
- **Threads**

Proyek ini juga dirancang secara khusus untuk dikerjakan secara kolaboratif dalam **48 Pull Requests terstruktur** agar kamu dan temanmu membangun aplikasi yang nyata sekaligus mencapai badge **GitHub Pair Extraordinaire x4 (Gold)**.

---

## Dokumentasi Utama

- [Arsitektur Aplikasi](./docs/ARCHITECTURE.md)
- [Roadmap 48 Pull Requests (8 Fase × 6 PR)](./docs/ROADMAP_48_PR.md)
- [Panduan GitHub Pair Extraordinaire x4](./docs/PAIR_EXTRAORDINAIRE_GUIDE.md)

---

## Prasyarat Lokal

- **Rust & Cargo** (stable)
- **Node.js** & **npm** (di Windows PowerShell dengan ExecutionPolicy ketat, gunakan `npm.cmd`)
- **FFmpeg** (sudah tersedia di PATH atau via `winget install Gyan.FFmpeg`)
- **yt-dlp** (pasang via `winget install yt-dlp.yt-dlp` atau unduh binary resminya)
- **Git** & **GitHub CLI (`gh`)**

---

## Menjalankan Proyek Secara Lokal

```powershell
# 1. Install dependensi frontend
npm.cmd install

# 2. (Khusus Windows dengan Rust GNU toolchain jika dlltool belum di PATH)
$env:PATH = "$HOME\.zr-tools\mingw64\bin;$env:PATH"

# 3. Jalankan aplikasi desktop Tauri dalam mode development
npm.cmd run tauri dev
```

Pengujian cepat:
```powershell
npm.cmd run typecheck
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Workflow Cepat Setiap PR (Pair Programming)

1. Salin `.pair-config.example.json` menjadi `.pair-config.json` lalu isi nama & email GitHub temanmu.
2. Buat branch baru untuk PR berikutnya:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\new-pr.ps1 -Branch "feat/pr-01-domain-models"
   ```
3. Kerjakan perubahan sesuai `docs/ROADMAP_48_PR.md`, lalu stage dan commit dengan trailer `Co-authored-by:` otomatis:
   ```powershell
   git add .
   powershell -ExecutionPolicy Bypass -File .\scripts\pair-commit.ps1 -Message "feat(core): define domain models for platforms, media info, and tasks"
   ```
4. Push & buka Pull Request:
   ```powershell
   git push -u origin HEAD
   gh pr create --fill --base main
   ```
5. Pastikan kedua check GitHub Actions (**CI** dan **Co-Author Check**) hijau, lalu **Merge pull request** ke `main`!

---

## Catatan Penggunaan

Simpan hanya ditujukan untuk mengunduh konten **publik dan non-DRM** (atau konten milik pengguna sendiri). Aplikasi ini tidak mendukung pembobolan DRM, paywall, konten privat tanpa otorisasi, maupun mekanisme anti-bot.
