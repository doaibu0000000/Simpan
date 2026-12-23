# Panduan GitHub Pair Extraordinaire x4 (Gold)

Badge **Pair Extraordinaire** di GitHub diberikan untuk kolaborasi kode melalui **co-authored commits** yang masuk ke **merged Pull Requests**.

## Tingkatan Badge

| Tier | Tampilan | Syarat |
| --- | --- | --- |
| Tier 1 | Default | 1 merged PR dengan co-authored commit |
| Tier 2 | `x2` (Bronze) | 10 merged PR dengan co-authored commit |
| Tier 3 | `x3` (Silver) | 24 merged PR dengan co-authored commit |
| Tier 4 | `x4` (Gold) | **48 merged PR** dengan co-authored commit |

---

## Syarat Wajib Agar Setiap PR Terhitung

1. **Repositori Publik:** Pastikan repo `Simpan` di GitHub berstatus **Public**.
2. **Branch Default (`main`):** PR harus di-merge ke default branch (`main`).
3. **Trailer `Co-authored-by:` yang Valid:**
   Commit message **wajib** memiliki minimal 1 baris kosong sebelum trailer:
   ```text
   feat(platform): implement YouTube URL parser

   Co-authored-by: Nama Teman <12345678+username-teman@users.noreply.github.com>
   ```
4. **Email Terverifikasi di GitHub:**
   Email di dalam `<...>` **harus** merupakan email yang terdaftar & terverifikasi di akun GitHub temanmu (paling aman gunakan GitHub `noreply` email dari menu *GitHub Settings → Emails → Keep my email addresses private*).
   - Email GitHub kamu saat ini di Git lokal sudah benar:
     `132527762+doaibu0000000@users.noreply.github.com`
5. **Satu PR = Satu Hitungan:**
   Meskipun 1 PR berisi 10 co-authored commits, GitHub tetap menghitungnya sebagai **1 merged PR**. Karena itu, ikuti pembagian 48 PR di [ROADMAP_48_PR.md](./ROADMAP_48_PR.md).
6. **Hati-hati Saat Squash Merge:**
   - Cara paling aman: gunakan **Create a merge commit** (trailer di tiap commit otomatis terjaga).
   - Jika memilih **Squash and merge**, pastikan baris `Co-authored-by: ...` tetap ada di kotak *extended description* sebelum menekan **Confirm squash and merge**.
7. **Verifikasi Visual di GitHub:**
   Setelah commit di-push ke PR, buka tab **Commits** di halaman PR GitHub. Pastikan muncul **dua foto profil (avatar)** berdampingan pada commit tersebut (`Kamu and Teman committed`). Jika hanya 1 avatar yang muncul, berarti format trailer atau email temanmu belum cocok dengan akun GitHub-nya!

---

## Setup Sekali di Awal (Untuk Kamu & Temanmu)

### 1. Buat Repositori Publik di GitHub & Invite Teman
```powershell
# Di dalam folder Simpan setelah commit awal siap:
gh repo create Simpan --public --source=. --remote=origin --push
```
Lalu tambahkan temanmu sebagai collaborator di:
`GitHub Repo → Settings → Collaborators → Add people`

### 2. Konfigurasi Partner Lokal (`.pair-config.json`)
Salin `.pair-config.example.json` menjadi `.pair-config.json` (file ini sudah masuk `.gitignore`, jadi aman untuk masing-masing komputer):

```json
{
  "coAuthorName": "Nama Teman",
  "coAuthorEmail": "12345678+username-teman@users.noreply.github.com"
}
```

Temanmu juga melakukan hal yang sama di komputernya, tetapi mengisi dengan datamu:
```json
{
  "coAuthorName": "Doa Ibu",
  "coAuthorEmail": "132527762+doaibu0000000@users.noreply.github.com"
}
```

---

## Alur Kerja Setiap PR (Cepat & Anti Salah)

### Langkah 1 — Buat branch baru dari `main`
```powershell
.\scripts\new-pr.ps1 -Branch "feat/pr-01-domain-models"
```

### Langkah 2 — Kerjakan fitur bareng & stage perubahan
```powershell
git add .
```

### Langkah 3 — Commit dengan helper Co-Author otomatis
```powershell
.\scripts\pair-commit.ps1 -Message "feat(core): define domain models for platforms, media info, and tasks"
```
Script ini otomatis:
- Menambahkan baris kosong + `Co-authored-by: <Nama> <<Email>>` dari `.pair-config.json`
- Menampilkan preview pesan commit agar kamu bisa memastikan formatnya benar.

### Langkah 4 — Push & buat Pull Request via `gh`
```powershell
git push -u origin HEAD
gh pr create --fill --base main
```

### Langkah 5 — Review, cek status CI + Co-Author Check, lalu Merge!
- Workflow `.github/workflows/coauthor-check.yml` akan otomatis memverifikasi bahwa PR sudah mengandung trailer `Co-authored-by:` yang valid.
- Workflow `.github/workflows/ci.yml` memastikan Rust (`cargo check` & `cargo test`) dan frontend (`npm run build`) lolos.
- Setelah hijau semua, klik **Merge pull request** (Create a merge commit), lalu hapus branch lama dan lanjut ke PR berikutnya!

> **Catatan Windows PowerShell:** Jika PowerShell memblokir eksekusi `.ps1` karena `ExecutionPolicy`, jalankan dengan:
> ```powershell
> powershell -ExecutionPolicy Bypass -File .\scripts\pair-commit.ps1 -Message "..."
> ```
> Atau gunakan versi Git Bash: `./scripts/pair-commit.sh "..."`.
