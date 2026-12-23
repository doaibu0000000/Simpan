use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::core::engine::download::sanitize_filename_stem;
use crate::core::models::DownloadQualityPreset;

static PROBE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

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

/// Menghitung direktori unduhan default tanpa memerlukan `AppHandle`.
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
        fs::create_dir_all(dir).map_err(|err| {
            format!(
                "Gagal membuat folder tujuan '{}': {err}",
                dir.display()
            )
        })?;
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

    for counter in 1u32..=9_999 {
        let numbered_stem = format!("{base_stem} ({counter})");
        let candidate = build_candidate_path(dir, &numbered_stem, &clean_ext);
        if !candidate.exists() {
            return numbered_stem;
        }
    }

    format!("{base_stem} ({})", std::process::id())
}

/// Menghasilkan `PathBuf` tujuan yang unik di dalam `dir` untuk stem dan ekstensi tertentu.
pub fn resolve_unique_path(dir: &Path, raw_stem: &str, ext: &str) -> PathBuf {
    let unique_stem = resolve_unique_filename_stem(dir, raw_stem, ext);
    let clean_ext = normalize_extension(ext);
    build_candidate_path(dir, &unique_stem, &clean_ext)
}

/// Mengembalikan ekstensi file keluaran yang diharapkan berdasarkan preset kualitas unduhan.
pub fn expected_extension_for_preset(preset: &DownloadQualityPreset) -> &'static str {
    match preset {
        DownloadQualityPreset::AudioMp3 => "mp3",
        DownloadQualityPreset::AudioM4a => "m4a",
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
}
