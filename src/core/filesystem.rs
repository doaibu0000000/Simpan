use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::core::engine::download::sanitize_filename_stem;
use crate::core::models::DownloadQualityPreset;

static PROBE_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static FINALIZE_FILENAME_LOCK: Mutex<()> = Mutex::new(());

/// Menentukan folder unduhan default yang valid:
/// 1. Menggunakan path preferensi dari OS/Tauri (`app.path().download_dir()`) bila tersedia.
/// 2. Fallback ke `<HOME>/Downloads` jika variabel lingkungan home tersedia.
/// 3. Fallback akhir ke `<TEMP>/SimpanDownloads`.
pub fn resolve_default_download_dir(preferred: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = preferred {
        if !dir.as_os_str().is_empty() {
            return dir;
        }
    }

    fallback_default_download_dir()
}

/// Mengembalikan folder unduhan bawaan milik sistem operasi menggunakan `dirs::download_dir()`.
pub fn default_os_download_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        PathBuf::from(crate::core::android_bridge::android_display_download_dir())
    }
    #[cfg(not(target_os = "android"))]
    {
        resolve_default_download_dir(dirs::download_dir())
    }
}

/// Menghitung direktori unduhan default tanpa parameter tambahan.
pub fn fallback_default_download_dir() -> PathBuf {
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty());

    if let Some(home_dir) = home {
        return home_dir.join("Downloads");
    }

    env::temp_dir().join("SimpanDownloads")
}

/// Memvalidasi bahwa `dir` adalah direktori yang valid, membuatnya jika belum ada,
/// serta memastikan direktori tersebut dapat ditulisi.
pub fn ensure_writable_directory(dir: &Path) -> Result<PathBuf, String> {
    let raw = dir.to_string_lossy();
    if raw.trim().is_empty() {
        return Err("Folder tujuan unduhan tidak boleh kosong.".to_string());
    }

    if dir.exists() {
        if !dir.is_dir() {
            return Err(format!(
                "Path '{}' bukan sebuah folder yang valid.",
                dir.display()
            ));
        }
    } else {
        fs::create_dir_all(dir)
            .map_err(|err| format!("Gagal membuat folder tujuan '{}': {err}", dir.display()))?;
    }

    // Uji tulis nyata dengan file probe sementara lalu langsung hapus.
    let probe_id = PROBE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let probe_path = dir.join(format!(
        ".simpan-write-probe-{}-{probe_id}",
        std::process::id()
    ));

    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .map_err(|err| {
            format!(
                "Folder '{}' tidak memiliki izin tulis: {err}",
                dir.display()
            )
        })?;

    let _ = fs::remove_file(&probe_path);

    Ok(dir.to_path_buf())
}

/// Memecah akhiran nomor duplikat di ujung stem (`"Nama (1)"` -> `("Nama", 1)`)
/// agar penomoran ulang selalu rapi `(1) -> (2) -> (3)` tanpa pernah menghasilkan `(1) (1)`.
fn split_trailing_collision_number(stem: &str) -> (&str, u32) {
    let trimmed = stem.trim_end();
    if let Some(without_close) = trimmed.strip_suffix(')') {
        if let Some(open_idx) = without_close.rfind(" (") {
            let num_part = &without_close[open_idx + 2..];
            if !num_part.is_empty() && num_part.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = num_part.parse::<u32>() {
                    if n >= 1 && open_idx > 0 {
                        return (&without_close[..open_idx], n);
                    }
                }
            }
        }
    }
    (trimmed, 0)
}

/// Menghasilkan stem nama file yang sudah disanitasi dan unik di dalam `dir`.
///
/// Jika `<stem>.<ext>` sudah ada, fungsi ini otomatis menambahkan suffix ` (1)`, ` (2)`,
/// dst. agar file lama milik pengguna tidak pernah tertimpa secara tidak sengaja.
pub fn resolve_unique_filename_stem(dir: &Path, raw_stem: &str, ext: &str) -> String {
    let base_stem = sanitize_filename_stem(raw_stem);
    let clean_ext = normalize_extension(ext);

    let first_candidate = build_candidate_path(dir, &base_stem, &clean_ext);
    if !first_candidate.exists() {
        return base_stem;
    }

    let (root_stem, existing_num) = split_trailing_collision_number(&base_stem);
    let start_counter = existing_num.saturating_add(1).max(1);

    for counter in start_counter..=9_999 {
        let numbered_stem = format!("{root_stem} ({counter})");
        let candidate = build_candidate_path(dir, &numbered_stem, &clean_ext);
        if !candidate.exists() {
            return numbered_stem;
        }
    }

    format!("{root_stem} ({})", std::process::id())
}

/// Memindahkan berkas sementara ke folder tujuan `dir` secara atomik di bawah kunci global
/// dengan penamaan otomatis `(1)`, `(2)`, dst. bila file bernama sama sudah ada — aman penuh
/// bahkan saat beberapa unduhan video yang sama selesai di milidetik yang sama.
pub fn finalize_unique_temp_file(
    temp_path: &Path,
    dir: &Path,
    raw_stem: &str,
    ext: &str,
) -> std::io::Result<PathBuf> {
    let _guard = FINALIZE_FILENAME_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let final_path = resolve_unique_path(dir, raw_stem, ext);
    if fs::rename(temp_path, &final_path).is_err() {
        fs::copy(temp_path, &final_path)?;
        let _ = fs::remove_file(temp_path);
    }
    Ok(final_path)
}

/// Menghasilkan `PathBuf` tujuan yang unik di dalam `dir` untuk stem dan ekstensi tertentu.
pub fn resolve_unique_path(dir: &Path, raw_stem: &str, ext: &str) -> PathBuf {
    let unique_stem = resolve_unique_filename_stem(dir, raw_stem, ext);
    let clean_ext = normalize_extension(ext);
    build_candidate_path(dir, &unique_stem, &clean_ext)
}

/// Target valid untuk aksi membuka/menyorot item di file manager OS (`tauri-plugin-opener`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevealTarget {
    /// File konkret ditemukan di disk — sorot langsung item di Explorer/Finder/file manager.
    File(PathBuf),
    /// Folder tujuan ditemukan (mis. file sudah dipindahkan atau belum tercatat) — buka foldernya.
    Directory(PathBuf),
}

/// Memvalidasi bahwa path file benar-benar ada dan berupa berkas reguler di disk
/// sebelum diteruskan ke `tauri-plugin-opener::open_path`.
pub fn resolve_existing_file_path(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Path file hasil unduhan tidak tersedia.".to_string());
    }

    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(format!(
            "File '{}' tidak ditemukan di disk. Mungkin sudah dipindahkan atau dihapus.",
            path.display()
        ));
    }

    if !path.is_file() {
        return Err(format!(
            "Path '{}' bukan sebuah file media yang dapat dibuka langsung.",
            path.display()
        ));
    }

    Ok(path)
}

/// Menentukan target terbaik untuk aksi "Tampilkan di Folder":
/// 1. Jika `output_path` ada dan berupa file -> `RevealTarget::File(path)` agar langsung tersorot.
/// 2. Jika `output_path` berupa folder atau file-nya hilang tetapi folder induknya ada -> `RevealTarget::Directory(...)`.
/// 3. Fallback ke `fallback_dir` bila folder tersebut ada di disk.
pub fn resolve_reveal_target(
    output_path: Option<&str>,
    fallback_dir: Option<&str>,
) -> Result<RevealTarget, String> {
    if let Some(raw) = output_path.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = PathBuf::from(raw);
        if candidate.is_file() {
            return Ok(RevealTarget::File(candidate));
        }
        if candidate.is_dir() {
            return Ok(RevealTarget::Directory(candidate));
        }
        if let Some(parent) = candidate.parent() {
            if !parent.as_os_str().is_empty() && parent.is_dir() {
                return Ok(RevealTarget::Directory(parent.to_path_buf()));
            }
        }
    }

    if let Some(raw_dir) = fallback_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let dir = PathBuf::from(raw_dir);
        if dir.is_dir() {
            return Ok(RevealTarget::Directory(dir));
        }
    }

    Err("File hasil maupun folder tujuan tidak ditemukan di disk.".to_string())
}

/// Mengembalikan ekstensi file keluaran yang diharapkan berdasarkan preset kualitas unduhan.
pub fn expected_extension_for_preset(preset: &DownloadQualityPreset) -> &'static str {
    match preset {
        DownloadQualityPreset::AudioMp3 => "mp3",
        DownloadQualityPreset::AudioM4a => "m4a",
        DownloadQualityPreset::SubtitleOnly => "srt",
        DownloadQualityPreset::Best
        | DownloadQualityPreset::P1080
        | DownloadQualityPreset::P720
        | DownloadQualityPreset::P480
        | DownloadQualityPreset::Custom(_) => "mp4",
    }
}

fn normalize_extension(ext: &str) -> String {
    ext.trim().trim_start_matches('.').to_ascii_lowercase()
}

fn build_candidate_path(dir: &Path, stem: &str, clean_ext: &str) -> PathBuf {
    if clean_ext.is_empty() {
        dir.join(stem)
    } else {
        dir.join(format!("{stem}.{clean_ext}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!(
                "simpan_fs_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp fs test dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn resolve_default_download_dir_prefers_valid_path_and_has_fallback() {
        let custom = PathBuf::from("/custom/downloads");
        assert_eq!(resolve_default_download_dir(Some(custom.clone())), custom);

        let fallback = resolve_default_download_dir(None);
        assert!(!fallback.as_os_str().is_empty());

        let empty_fallback = resolve_default_download_dir(Some(PathBuf::new()));
        assert!(!empty_fallback.as_os_str().is_empty());
    }

    #[test]
    fn ensure_writable_directory_creates_nested_dir_and_rejects_invalid_targets() {
        assert!(ensure_writable_directory(Path::new("")).is_err());
        assert!(ensure_writable_directory(Path::new("   ")).is_err());

        let base = TempDirGuard::new("writable");
        let nested = base.path.join("simpan").join("videos");
        assert!(!nested.exists());

        let verified = ensure_writable_directory(&nested).expect("should create and verify dir");
        assert_eq!(verified, nested);
        assert!(nested.is_dir());

        // Path yang menunjuk ke file biasa harus ditolak
        let regular_file = base.path.join("not-a-dir.txt");
        fs::write(&regular_file, "hello").expect("write regular file");
        let err = ensure_writable_directory(&regular_file)
            .expect_err("file path must be rejected as download directory");
        assert!(err.contains("bukan sebuah folder"));
    }

    #[test]
    fn resolve_unique_filename_stem_handles_sanitization_and_numbered_collisions() {
        let dir = TempDirGuard::new("collisions");

        // Belum ada kolisi -> hanya disanitasi
        let first = resolve_unique_filename_stem(&dir.path, "Video: Demo/2026?", ".MP4");
        assert_eq!(first, "Video Demo 2026");

        // Buat file awal -> harus menghasilkan suffix (1)
        fs::write(dir.path.join("Video Demo 2026.mp4"), b"v1").expect("write v1");
        let second = resolve_unique_filename_stem(&dir.path, "Video: Demo/2026?", "mp4");
        assert_eq!(second, "Video Demo 2026 (1)");

        // Buat file (1) -> harus menghasilkan suffix (2)
        fs::write(dir.path.join("Video Demo 2026 (1).mp4"), b"v2").expect("write v2");
        let third = resolve_unique_filename_stem(&dir.path, "Video: Demo/2026?", "mp4");
        assert_eq!(third, "Video Demo 2026 (2)");

        // Ekstensi berbeda tidak bentrok dengan .mp4
        let audio = resolve_unique_filename_stem(&dir.path, "Video: Demo/2026?", "mp3");
        assert_eq!(audio, "Video Demo 2026");

        // Pastikan stem yang sudah berakhir `(1)` dan bentrok naik menjadi `(2)`, bukan `(1) (1)`
        let next_from_numbered =
            resolve_unique_filename_stem(&dir.path, "Video Demo 2026 (1)", "mp4");
        assert_eq!(next_from_numbered, "Video Demo 2026 (2)");
    }

    #[test]
    fn finalize_unique_temp_file_numbers_duplicate_downloads_cleanly() {
        let dir = TempDirGuard::new("finalize_unique");
        let t1 = dir.path.join(".tmp1.part");
        let t2 = dir.path.join(".tmp2.part");
        let t3 = dir.path.join(".tmp3.part");
        fs::write(&t1, b"v1").unwrap();
        fs::write(&t2, b"v2").unwrap();
        fs::write(&t3, b"v3").unwrap();

        let p1 = finalize_unique_temp_file(&t1, &dir.path, "@Andry Hakim [7722]", "mp4").unwrap();
        let p2 = finalize_unique_temp_file(&t2, &dir.path, "@Andry Hakim [7722]", "mp4").unwrap();
        let p3 = finalize_unique_temp_file(&t3, &dir.path, "@Andry Hakim [7722]", "mp4").unwrap();

        assert_eq!(p1.file_name().unwrap(), "@Andry Hakim [7722].mp4");
        assert_eq!(p2.file_name().unwrap(), "@Andry Hakim [7722] (1).mp4");
        assert_eq!(p3.file_name().unwrap(), "@Andry Hakim [7722] (2).mp4");
        assert_eq!(fs::read(&p1).unwrap(), b"v1");
        assert_eq!(fs::read(&p2).unwrap(), b"v2");
        assert_eq!(fs::read(&p3).unwrap(), b"v3");
    }

    #[test]
    fn resolve_unique_path_and_expected_extension_work_together() {
        let dir = TempDirGuard::new("unique_path");
        fs::write(dir.path.join("Track.mp3"), b"audio").expect("write track");

        let ext = expected_extension_for_preset(&DownloadQualityPreset::AudioMp3);
        assert_eq!(ext, "mp3");
        assert_eq!(
            expected_extension_for_preset(&DownloadQualityPreset::AudioM4a),
            "m4a"
        );
        assert_eq!(
            expected_extension_for_preset(&DownloadQualityPreset::P1080),
            "mp4"
        );

        let unique = resolve_unique_path(&dir.path, "Track", ext);
        assert_eq!(unique, dir.path.join("Track (1).mp3"));
    }

    #[test]
    fn resolve_unique_path_sanitizes_illegal_chars_and_handles_multiple_collisions() {
        let dir = TempDirGuard::new("multi_collision");
        fs::write(dir.path.join("Demo Clip.mp4"), b"0").expect("write base");
        fs::write(dir.path.join("Demo Clip (1).mp4"), b"1").expect("write copy 1");

        let unique = resolve_unique_path(&dir.path, "Demo: <Clip>?", "mp4");
        assert_eq!(unique, dir.path.join("Demo Clip (2).mp4"));
    }

    #[test]
    fn resolve_existing_file_path_validates_files_and_rejects_missing_or_directories() {
        assert!(resolve_existing_file_path("   ").is_err());

        let dir = TempDirGuard::new("open_file");
        let file = dir.path.join("Simpan Demo.mp4");
        fs::write(&file, b"mp4-bytes").expect("write test video");

        let resolved = resolve_existing_file_path(&file.to_string_lossy())
            .expect("existing file should resolve");
        assert_eq!(resolved, file);

        let dir_err = resolve_existing_file_path(&dir.path.to_string_lossy())
            .expect_err("directory must be rejected for open_file");
        assert!(dir_err.contains("bukan sebuah file"));

        let missing = dir.path.join("tidak-ada.mp4");
        let missing_err = resolve_existing_file_path(&missing.to_string_lossy())
            .expect_err("missing file must be rejected");
        assert!(missing_err.contains("tidak ditemukan"));
    }

    #[test]
    fn resolve_reveal_target_handles_existing_file_parent_fallback_and_fallback_dir() {
        let dir = TempDirGuard::new("reveal_target");
        let file = dir.path.join("Clip.mp4");
        fs::write(&file, b"video").expect("write clip");

        // 1. File ada -> sorot file langsung
        let file_str = file.to_string_lossy().into_owned();
        assert_eq!(
            resolve_reveal_target(Some(&file_str), None),
            Ok(RevealTarget::File(file.clone()))
        );

        // 2. File sudah dihapus, tetapi folder induknya ada -> buka folder induk
        let missing_file = dir.path.join("Moved.mp4");
        let missing_str = missing_file.to_string_lossy().into_owned();
        assert_eq!(
            resolve_reveal_target(Some(&missing_str), None),
            Ok(RevealTarget::Directory(dir.path.clone()))
        );

        // 3. output_path None -> gunakan fallback_dir
        let dir_str = dir.path.to_string_lossy().into_owned();
        assert_eq!(
            resolve_reveal_target(None, Some(&dir_str)),
            Ok(RevealTarget::Directory(dir.path.clone()))
        );

        // 4. Semua hilang -> error ramah
        let nonexistent = dir.path.join("ghost-dir").join("ghost.mp4");
        assert!(resolve_reveal_target(
            Some(&nonexistent.to_string_lossy()),
            Some(&dir.path.join("no-such-folder").to_string_lossy())
        )
        .is_err());
    }

    #[test]
    fn resolve_reveal_target_supports_direct_directory_and_blank_output_with_fallback() {
        let dir = TempDirGuard::new("reveal_dir_direct");
        let dir_str = dir.path.to_string_lossy().into_owned();
        let padded_dir = format!("  {dir_str}  ");

        // output_path langsung menunjuk ke direktori yang ada
        assert_eq!(
            resolve_reveal_target(Some(&padded_dir), None),
            Ok(RevealTarget::Directory(dir.path.clone()))
        );

        // output_path kosong spasi dengan fallback_dir valid
        assert_eq!(
            resolve_reveal_target(Some("   \t  "), Some(&padded_dir)),
            Ok(RevealTarget::Directory(dir.path.clone()))
        );
    }
}
