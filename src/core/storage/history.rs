use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::core::models::{DownloadQualityPreset, DownloadTask, Platform};
use crate::core::storage::settings::resolve_app_config_dir;

/// Nama berkas JSON penyimpanan riwayat unduhan lokal di app config directory.
pub const HISTORY_FILENAME: &str = "history.json";

/// Batas maksimum entri riwayat yang disimpan secara default agar berkas lokal tetap ringan.
pub const DEFAULT_MAX_HISTORY_ENTRIES: usize = 500;

static HISTORY_ID_SEQ: AtomicU64 = AtomicU64::new(1);
static HISTORY_TEMP_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn generate_history_id(timestamp_ms: u64) -> String {
    let seq = HISTORY_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("hist-{timestamp_ms}-{seq}")
}

fn extract_filename_from_path(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn trim_optional(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Mengembalikan path lengkap file `history.json` di direktori konfigurasi aplikasi.
pub fn resolve_history_path(preferred_config_dir: Option<PathBuf>) -> PathBuf {
    resolve_app_config_dir(preferred_config_dir).join(HISTORY_FILENAME)
}

/// Satu rekaman riwayat unduhan selesai yang disimpan secara persisten di `history.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub url: String,
    pub platform: Platform,
    pub title: String,
    #[serde(default)]
    pub uploader: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    pub preset: DownloadQualityPreset,
    pub output_dir: String,
    #[serde(default)]
    pub output_path: Option<String>,
    #[serde(default)]
    pub filesize_bytes: Option<u64>,
    pub downloaded_at_epoch_ms: u64,
}

impl HistoryEntry {
    /// Membangun `HistoryEntry` dari `DownloadTask` yang telah selesai (`DownloadStatus::Completed`),
    /// sekaligus membaca ukuran berkas aktual dari sistem berkas jika `output_path` tersedia.
    pub fn from_completed_task(task: &DownloadTask, event_output_path: Option<&str>) -> Self {
        let timestamp_ms = now_epoch_ms();
        let resolved_output_path = event_output_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| trim_optional(task.output_path.clone()));

        let disk_filesize = resolved_output_path
            .as_deref()
            .and_then(|path| fs::metadata(path).ok())
            .filter(|meta| meta.is_file())
            .map(|meta| meta.len());

        let fallback_filesize = task.progress.as_ref().and_then(|progress| {
            progress
                .total_bytes
                .or_else(|| (progress.downloaded_bytes > 0).then_some(progress.downloaded_bytes))
        });

        let resolved_title = task
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                resolved_output_path
                    .as_deref()
                    .and_then(extract_filename_from_path)
            })
            .unwrap_or_else(|| task.request.url.trim().to_string());

        Self {
            id: generate_history_id(timestamp_ms),
            url: task.request.url.trim().to_string(),
            platform: task.request.platform,
            title: resolved_title,
            uploader: None,
            thumbnail_url: trim_optional(task.thumbnail_url.clone()),
            preset: task.request.preset.clone(),
            output_dir: task.request.output_dir.trim().to_string(),
            output_path: resolved_output_path,
            filesize_bytes: disk_filesize.or(fallback_filesize),
            downloaded_at_epoch_ms: timestamp_ms,
        }
    }

    fn normalize(mut self) -> Self {
        let now = now_epoch_ms();
        if self.downloaded_at_epoch_ms == 0 {
            self.downloaded_at_epoch_ms = now;
        }
        let trimmed_id = self.id.trim().to_string();
        self.id = if trimmed_id.is_empty() {
            generate_history_id(self.downloaded_at_epoch_ms)
        } else {
            trimmed_id
        };
        self.url = self.url.trim().to_string();
        self.output_dir = self.output_dir.trim().to_string();
        self.uploader = trim_optional(self.uploader);
        self.thumbnail_url = trim_optional(self.thumbnail_url);
        self.output_path = trim_optional(self.output_path);

        let trimmed_title = self.title.trim().to_string();
        self.title = if !trimmed_title.is_empty() {
            trimmed_title
        } else if let Some(file_name) = self
            .output_path
            .as_deref()
            .and_then(extract_filename_from_path)
        {
            file_name
        } else {
            self.url.clone()
        };

        self
    }

    fn matches_query(&self, needle_lower: &str) -> bool {
        if self.title.to_lowercase().contains(needle_lower) {
            return true;
        }
        if self.url.to_lowercase().contains(needle_lower) {
            return true;
        }
        if let Some(uploader) = self.uploader.as_deref() {
            if uploader.to_lowercase().contains(needle_lower) {
                return true;
            }
        }
        if let Some(output_path) = self.output_path.as_deref() {
            if output_path.to_lowercase().contains(needle_lower) {
                return true;
            }
        }
        self.platform
            .display_name()
            .to_lowercase()
            .contains(needle_lower)
    }
}

/// Filter opsional untuk mencari dan menyaring daftar riwayat unduhan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryFilter {
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub platform: Option<Platform>,
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Hasil query riwayat unduhan lengkap dengan ringkasan hitungan total dan per platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQueryResult {
    pub entries: Vec<HistoryEntry>,
    pub total_count: usize,
    pub filtered_count: usize,
    pub platform_counts: HashMap<Platform, usize>,
}

fn sort_newest_first_and_cap(entries: &mut Vec<HistoryEntry>, max_entries: usize) {
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.downloaded_at_epoch_ms));
    if entries.len() > max_entries {
        entries.truncate(max_entries);
    }
}

fn write_history_atomically(path: &Path, entries: &[HistoryEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Gagal membuat direktori penyimpanan riwayat '{}': {err}",
                    parent.display()
                )
            })?;
        }
    }

    let serialized = serde_json::to_string_pretty(entries)
        .map_err(|err| format!("Gagal menyerialisasi riwayat unduhan ke JSON: {err}"))?;

    let seq = HISTORY_TEMP_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".history-{}-{seq}.tmp", std::process::id());
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };

    fs::write(&tmp_path, serialized.as_bytes()).map_err(|err| {
        format!(
            "Gagal menulis berkas riwayat sementara '{}': {err}",
            tmp_path.display()
        )
    })?;

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        // Fallback aman untuk Windows jika file tujuan sudah ada.
        let _ = fs::remove_file(path);
        if let Err(retry_err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Gagal menyimpan riwayat unduhan ke '{}': {retry_err} (awal: {rename_err})",
                path.display()
            ));
        }
    }

    Ok(())
}

/// Penyimpanan thread-safe berbasis JSON lokal untuk riwayat unduhan selesai di Simpan.
#[derive(Debug, Clone)]
pub struct HistoryStore {
    file_path: PathBuf,
    max_entries: usize,
    entries: Arc<Mutex<Vec<HistoryEntry>>>,
}

impl HistoryStore {
    /// Memuat `HistoryStore` dari direktori konfigurasi aplikasi (pulih aman ke daftar kosong
    /// bila berkas belum ada atau JSON rusak).
    pub fn load_from_config_dir(preferred_config_dir: Option<PathBuf>) -> Self {
        let path = resolve_history_path(preferred_config_dir);
        Self::load_from_path(path)
    }

    /// Memuat `HistoryStore` dari path berkas JSON tertentu dengan batas retensi default (500).
    pub fn load_from_path(file_path: PathBuf) -> Self {
        Self::load_from_path_with_limit(file_path, DEFAULT_MAX_HISTORY_ENTRIES)
    }

    /// Memuat `HistoryStore` dari path berkas JSON tertentu dengan batas retensi kustom (minimal 1).
    pub fn load_from_path_with_limit(file_path: PathBuf, max_entries: usize) -> Self {
        let effective_limit = max_entries.max(1);
        let mut loaded = match fs::read_to_string(&file_path) {
            Ok(content) => serde_json::from_str::<Vec<HistoryEntry>>(&content)
                .map(|items| items.into_iter().map(HistoryEntry::normalize).collect())
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };

        sort_newest_first_and_cap(&mut loaded, effective_limit);

        Self {
            file_path,
            max_entries: effective_limit,
            entries: Arc::new(Mutex::new(loaded)),
        }
    }

    /// Mengembalikan path lengkap file `history.json` yang dikelola store ini.
    pub fn path(&self) -> &Path {
        &self.file_path
    }

    /// Mengembalikan jumlah total entri riwayat saat ini.
    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// Mengembalikan `true` jika riwayat unduhan kosong.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Mencatat satu entri baru pada posisi terbaru, menerapkan batas retensi maksimum,
    /// dan menyimpannya secara atomik ke `history.json`.
    pub fn record(&self, entry: HistoryEntry) -> Result<HistoryEntry, String> {
        let normalized = entry.normalize();
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let mut next = guard.clone();
        next.retain(|existing| existing.id != normalized.id);
        next.insert(0, normalized.clone());
        sort_newest_first_and_cap(&mut next, self.max_entries);

        write_history_atomically(&self.file_path, &next)?;
        *guard = next;

        Ok(normalized)
    }

    /// Mencari dan menyaring riwayat berdasarkan kata kunci (case-insensitive pada judul,
    /// URL, uploader, dan `output_path`), filter platform opsional, serta batas jumlah hasil.
    pub fn query(&self, filter: Option<HistoryFilter>) -> HistoryQueryResult {
        let filter = filter.unwrap_or_default();
        let needle = filter
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| q.to_lowercase());

        let guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let total_count = guard.len();
        let mut platform_counts: HashMap<Platform, usize> =
            Platform::ALL.into_iter().map(|p| (p, 0usize)).collect();

        for entry in guard.iter() {
            *platform_counts.entry(entry.platform).or_insert(0) += 1;
        }

        let mut matched: Vec<HistoryEntry> = guard
            .iter()
            .filter(|entry| {
                if let Some(target_platform) = filter.platform {
                    if entry.platform != target_platform {
                        return false;
                    }
                }
                if let Some(ref query_lower) = needle {
                    if !entry.matches_query(query_lower) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        let filtered_count = matched.len();
        if let Some(limit) = filter.limit {
            matched.truncate(limit);
        }

        HistoryQueryResult {
            entries: matched,
            total_count,
            filtered_count,
            platform_counts,
        }
    }

    /// Menghapus satu entri riwayat berdasarkan `entry_id` dan menyimpan pembaruan secara atomik.
    /// Mengembalikan `Ok(true)` jika entri ditemukan dan terhapus, `Ok(false)` jika tidak ada.
    pub fn delete(&self, entry_id: &str) -> Result<bool, String> {
        let target_id = entry_id.trim();
        if target_id.is_empty() {
            return Ok(false);
        }

        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let before = guard.len();
        let mut next = guard.clone();
        next.retain(|entry| entry.id != target_id);
        if next.len() == before {
            return Ok(false);
        }

        write_history_atomically(&self.file_path, &next)?;
        *guard = next;
        Ok(true)
    }

    /// Menghapus seluruh entri riwayat unduhan dan menulis array kosong ke `history.json`.
    /// Mengembalikan jumlah entri yang dihapus.
    pub fn clear(&self) -> Result<usize, String> {
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let removed = guard.len();
        if removed == 0 && !self.file_path.exists() {
            return Ok(0);
        }

        let empty: Vec<HistoryEntry> = Vec::new();
        write_history_atomically(&self.file_path, &empty)?;
        guard.clear();
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    use crate::core::models::{DownloadProgress, DownloadRequest, DownloadStatus};

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempHistoryGuard {
        dir: PathBuf,
    }

    impl TempHistoryGuard {
        fn new(prefix: &str) -> Self {
            let id = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!(
                "simpan_history_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp history test dir");
            Self { dir }
        }

        fn history_file(&self) -> PathBuf {
            self.dir.join(HISTORY_FILENAME)
        }
    }

    impl Drop for TempHistoryGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn sample_entry(
        id: &str,
        platform: Platform,
        title: &str,
        uploader: Option<&str>,
        url: &str,
        output_path: Option<&str>,
        downloaded_at_epoch_ms: u64,
    ) -> HistoryEntry {
        HistoryEntry {
            id: id.to_string(),
            url: url.to_string(),
            platform,
            title: title.to_string(),
            uploader: uploader.map(str::to_string),
            thumbnail_url: Some("https://cdn.example.test/thumb.jpg".to_string()),
            preset: DownloadQualityPreset::P1080,
            output_dir: "/home/simpan/Downloads".to_string(),
            output_path: output_path.map(str::to_string),
            filesize_bytes: Some(12_345_678),
            downloaded_at_epoch_ms,
        }
    }

    #[test]
    fn history_store_recovers_safely_when_file_missing_or_corrupted() {
        let guard = TempHistoryGuard::new("recover");
        let missing = guard.dir.join("nested").join(HISTORY_FILENAME);

        let store_missing = HistoryStore::load_from_path(missing);
        assert!(store_missing.is_empty());
        let empty_res = store_missing.query(None);
        assert_eq!(empty_res.total_count, 0);
        assert_eq!(empty_res.filtered_count, 0);
        assert_eq!(empty_res.platform_counts.len(), Platform::ALL.len());

        let corrupt = guard.dir.join("corrupt-history.json");
        fs::write(&corrupt, "{ invalid json array").expect("write corrupt history json");
        let store_corrupt = HistoryStore::load_from_path(corrupt);
        assert!(store_corrupt.is_empty());
        assert_eq!(store_corrupt.query(None).entries.len(), 0);
    }

    #[test]
    fn history_store_persists_newest_first_and_reloads_across_instances() {
        let guard = TempHistoryGuard::new("persist_order");
        let file_path = guard.history_file();

        let store = HistoryStore::load_from_path(file_path.clone());
        store
            .record(sample_entry(
                "h-old",
                Platform::YouTube,
                "Tutorial Rust Dasar",
                Some("Simpan Dev"),
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                Some("/home/simpan/Downloads/tutorial-rust.mp4"),
                1_700_000_001_000,
            ))
            .expect("record old entry");
        store
            .record(sample_entry(
                "h-new",
                Platform::TikTok,
                "Tips Cepat FFmpeg",
                Some("@kreator.id"),
                "https://www.tiktok.com/@kreator.id/video/7345678901234567890",
                Some("/home/simpan/Downloads/tips-ffmpeg.mp4"),
                1_700_000_005_000,
            ))
            .expect("record new entry");
        store
            .record(sample_entry(
                "h-mid",
                Platform::Instagram,
                "Reels Liburan Bali",
                Some("@jalanjalan"),
                "https://www.instagram.com/reel/Cx9AbC12345/",
                Some("/home/simpan/Downloads/reels-bali.mp4"),
                1_700_000_003_000,
            ))
            .expect("record mid entry");

        assert!(file_path.is_file());

        // Reload dari disk ke instance baru -> urutan terbaru dulu tetap terjaga
        let reloaded = HistoryStore::load_from_path(file_path);
        let result = reloaded.query(None);
        assert_eq!(result.total_count, 3);
        assert_eq!(result.filtered_count, 3);
        let ids: Vec<&str> = result.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["h-new", "h-mid", "h-old"]);
        assert_eq!(result.platform_counts.get(&Platform::TikTok), Some(&1));
        assert_eq!(result.platform_counts.get(&Platform::YouTube), Some(&1));
        assert_eq!(result.platform_counts.get(&Platform::Instagram), Some(&1));
        assert_eq!(result.platform_counts.get(&Platform::Threads), Some(&0));
    }

    #[test]
    fn history_store_supports_case_insensitive_search_platform_filter_and_limit() {
        let guard = TempHistoryGuard::new("search_filter");
        let store = HistoryStore::load_from_path(guard.history_file());

        store
            .record(sample_entry(
                "yt-1",
                Platform::YouTube,
                "Belajar Tauri v2 Desktop",
                Some("Rust Indonesia"),
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                Some("/downloads/tauri-v2-guide.mp4"),
                1_700_000_010_000,
            ))
            .expect("record yt-1");
        store
            .record(sample_entry(
                "yt-2",
                Platform::YouTube,
                "Konser Akustik Malam",
                Some("Studio Musik"),
                "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
                Some("/downloads/konser-akustik.mp3"),
                1_700_000_020_000,
            ))
            .expect("record yt-2");
        store
            .record(sample_entry(
                "tt-1",
                Platform::TikTok,
                "Demo Cepat Tauri App",
                Some("@simpan_official"),
                "https://www.tiktok.com/@simpan_official/video/7345678901234567890",
                Some("/downloads/demo-simpan.mp4"),
                1_700_000_030_000,
            ))
            .expect("record tt-1");

        // Pencarian case-insensitive cocok di judul lintas platform
        let tauri_matches = store.query(Some(HistoryFilter {
            query: Some("  TAURI  ".to_string()),
            platform: None,
            limit: None,
        }));
        assert_eq!(tauri_matches.total_count, 3);
        assert_eq!(tauri_matches.filtered_count, 2);
        let ids: Vec<&str> = tauri_matches
            .entries
            .iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(ids, vec!["tt-1", "yt-1"]);

        // Pencarian cocok pada uploader, URL, dan output_path
        let by_uploader = store.query(Some(HistoryFilter {
            query: Some("studio musik".to_string()),
            platform: None,
            limit: None,
        }));
        assert_eq!(by_uploader.entries.len(), 1);
        assert_eq!(by_uploader.entries[0].id, "yt-2");

        let by_path = store.query(Some(HistoryFilter {
            query: Some("konser-akustik.mp3".to_string()),
            platform: None,
            limit: None,
        }));
        assert_eq!(by_path.entries.len(), 1);
        assert_eq!(by_path.entries[0].id, "yt-2");

        let by_url = store.query(Some(HistoryFilter {
            query: Some("dQw4w9WgXcQ".to_string()),
            platform: None,
            limit: None,
        }));
        assert_eq!(by_url.entries.len(), 1);
        assert_eq!(by_url.entries[0].id, "yt-1");

        // Kombinasi filter platform + limit: filtered_count tetap menghitung sebelum truncate
        let yt_limited = store.query(Some(HistoryFilter {
            query: None,
            platform: Some(Platform::YouTube),
            limit: Some(1),
        }));
        assert_eq!(yt_limited.total_count, 3);
        assert_eq!(yt_limited.filtered_count, 2);
        assert_eq!(yt_limited.entries.len(), 1);
        assert_eq!(yt_limited.entries[0].id, "yt-2");
        // platform_counts tetap mencerminkan total seluruh riwayat agar badge tab akurat
        assert_eq!(yt_limited.platform_counts.get(&Platform::YouTube), Some(&2));
        assert_eq!(yt_limited.platform_counts.get(&Platform::TikTok), Some(&1));
    }

    #[test]
    fn history_store_supports_delete_clear_and_retention_cap() {
        let guard = TempHistoryGuard::new("delete_clear_cap");
        let file_path = guard.history_file();

        let store = HistoryStore::load_from_path_with_limit(file_path.clone(), 3);
        for idx in 1..=5u64 {
            store
                .record(sample_entry(
                    &format!("entry-{idx}"),
                    Platform::X,
                    &format!("Video X #{idx}"),
                    None,
                    &format!("https://x.com/rustlang/status/189012345678901234{idx}"),
                    None,
                    1_700_000_000_000 + idx * 1_000,
                ))
                .expect("record capped entry");
        }

        // Batas retensi 3 hanya menyisakan 3 entri terbaru (#5, #4, #3)
        let after_cap = store.query(None);
        assert_eq!(after_cap.total_count, 3);
        let ids: Vec<&str> = after_cap.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["entry-5", "entry-4", "entry-3"]);

        // Delete ID yang tidak ada -> false tanpa merusak data
        assert!(!store.delete("tidak-ada").expect("delete missing"));
        assert!(!store.delete("   ").expect("delete blank"));
        assert_eq!(store.len(), 3);

        // Delete satu entri -> terhapus di memori dan disk
        assert!(store.delete("entry-4").expect("delete entry-4"));
        let reloaded_after_delete = HistoryStore::load_from_path_with_limit(file_path.clone(), 3);
        let remaining_ids: Vec<String> = reloaded_after_delete
            .query(None)
            .entries
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(remaining_ids, vec!["entry-5", "entry-3"]);

        // Clear menghapus seluruh entri dan tetap kosong saat reload
        let removed = reloaded_after_delete.clear().expect("clear all history");
        assert_eq!(removed, 2);
        assert!(reloaded_after_delete.is_empty());

        let reloaded_after_clear = HistoryStore::load_from_path(file_path);
        assert!(reloaded_after_clear.is_empty());
        assert_eq!(reloaded_after_clear.clear().expect("clear when empty"), 0);
    }

    #[test]
    fn from_completed_task_reads_actual_disk_filesize_and_falls_back_to_progress() {
        let guard = TempHistoryGuard::new("completed_task");
        let media_file = guard.dir.join("hasil-unduhan.mp4");
        let bytes = vec![0u8; 4096];
        fs::write(&media_file, &bytes).expect("write dummy media file");

        let task = DownloadTask {
            id: "task-123".to_string(),
            request: DownloadRequest {
                url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
                platform: Platform::YouTube,
                output_dir: guard.dir.to_string_lossy().into_owned(),
                preset: DownloadQualityPreset::P720,
                embed_subtitles: false,
                subtitle_lang: None,
            },
            title: Some("Video Uji Simpan".to_string()),
            thumbnail_url: Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg".to_string()),
            duration_seconds: Some(212),
            file_ext: Some("mp4".to_string()),
            format_display: Some("1280x720".to_string()),
            status: DownloadStatus::Completed,
            progress: Some(DownloadProgress {
                task_id: "task-123".to_string(),
                percent: 100.0,
                downloaded_bytes: 2048,
                total_bytes: Some(2048),
                speed_bytes_per_sec: None,
                eta_seconds: Some(0),
            }),
            output_path: None,
            error_message: None,
            created_at_epoch_ms: 1_700_000_000_000,
            updated_at_epoch_ms: 1_700_000_001_000,
        };

        // File ada di disk -> gunakan ukuran aktual dari fs::metadata (4096 byte)
        let entry_with_file =
            HistoryEntry::from_completed_task(&task, Some(&media_file.to_string_lossy()));
        assert_eq!(entry_with_file.filesize_bytes, Some(4096));
        assert_eq!(entry_with_file.title, "Video Uji Simpan");
        assert_eq!(entry_with_file.platform, Platform::YouTube);
        assert!(entry_with_file.id.starts_with("hist-"));

        // File tidak ada -> fallback ke progress.total_bytes (2048 byte)
        let entry_fallback =
            HistoryEntry::from_completed_task(&task, Some("/nonexistent/path/video.mp4"));
        assert_eq!(entry_fallback.filesize_bytes, Some(2048));

        // Path helper menghormati preferred_config_dir
        let preferred = PathBuf::from("/tmp/simpan-history-cfg");
        assert_eq!(
            resolve_history_path(Some(preferred.clone())),
            preferred.join(HISTORY_FILENAME)
        );
    }

    #[test]
    fn history_store_upserts_duplicate_id_and_normalizes_blank_fields() {
        let guard = TempHistoryGuard::new("upsert_normalize");
        let store = HistoryStore::load_from_path(guard.history_file());

        // Blank id, blank title, timestamp 0 -> auto-id, filename fallback, timestamp terisi
        let from_filename = store
            .record(sample_entry(
                "   ",
                Platform::Pinterest,
                "   ",
                Some("  Desainer  "),
                "  https://pin.it/6AbCdEf99  ",
                Some("  /downloads/inspirasi-ui.mp4  "),
                0,
            ))
            .expect("record normalized entry with filename fallback");
        assert!(from_filename.id.starts_with("hist-"));
        assert!(from_filename.downloaded_at_epoch_ms > 0);
        assert_eq!(from_filename.title, "inspirasi-ui.mp4");
        assert_eq!(from_filename.uploader.as_deref(), Some("Desainer"));
        assert_eq!(from_filename.url, "https://pin.it/6AbCdEf99");

        // Blank title tanpa output_path -> fallback ke URL
        let from_url = store
            .record(sample_entry(
                "same-id",
                Platform::X,
                "",
                Some("   "),
                "https://x.com/rustlang/status/1890123456789012345",
                None,
                1_700_000_100_000,
            ))
            .expect("record entry with url fallback");
        assert_eq!(
            from_url.title,
            "https://x.com/rustlang/status/1890123456789012345"
        );
        assert_eq!(from_url.uploader, None);

        // Rekam ulang dengan ID sama -> menggantikan tanpa membuat duplikat
        let updated = store
            .record(sample_entry(
                "same-id",
                Platform::X,
                "Klip X Diperbarui",
                Some("@rustlang"),
                "https://x.com/rustlang/status/1890123456789012345",
                Some("/downloads/klip-x.mp4"),
                1_700_000_200_000,
            ))
            .expect("upsert existing entry id");
        assert_eq!(updated.title, "Klip X Diperbarui");
        assert_eq!(store.len(), 2);

        // Query mendukung nama tampilan platform & limit = Some(0) tetap menjaga filtered_count
        let by_platform_label = store.query(Some(HistoryFilter {
            query: Some("x (twitter)".to_string()),
            platform: None,
            limit: None,
        }));
        assert_eq!(by_platform_label.filtered_count, 1);
        assert_eq!(by_platform_label.entries[0].id, "same-id");

        let zero_limit = store.query(Some(HistoryFilter {
            query: None,
            platform: None,
            limit: Some(0),
        }));
        assert_eq!(zero_limit.total_count, 2);
        assert_eq!(zero_limit.filtered_count, 2);
        assert!(zero_limit.entries.is_empty());
    }

    #[test]
    fn from_completed_task_handles_blank_title_and_downloaded_bytes_fallback() {
        let base_task = DownloadTask {
            id: "task-fallback-1".to_string(),
            request: DownloadRequest {
                url: "https://www.threads.net/@simpan/post/C9AbCdEfGhI".to_string(),
                platform: Platform::Threads,
                output_dir: "/downloads".to_string(),
                preset: DownloadQualityPreset::Best,
                embed_subtitles: false,
                subtitle_lang: None,
            },
            title: Some("   ".to_string()),
            thumbnail_url: Some("   ".to_string()),
            duration_seconds: None,
            file_ext: None,
            format_display: None,
            status: DownloadStatus::Completed,
            progress: Some(DownloadProgress {
                task_id: "task-fallback-1".to_string(),
                percent: 100.0,
                downloaded_bytes: 8192,
                total_bytes: None,
                speed_bytes_per_sec: None,
                eta_seconds: Some(0),
            }),
            output_path: Some("/downloads/threads-klip.mp4".to_string()),
            error_message: None,
            created_at_epoch_ms: 1_700_000_000_000,
            updated_at_epoch_ms: 1_700_000_001_000,
        };

        // Title kosong -> fallback ke nama file dari task.output_path; filesize -> downloaded_bytes
        let entry_from_task_path = HistoryEntry::from_completed_task(&base_task, None);
        assert_eq!(entry_from_task_path.title, "threads-klip.mp4");
        assert_eq!(entry_from_task_path.thumbnail_url, None);
        assert_eq!(entry_from_task_path.filesize_bytes, Some(8192));

        // Tanpa title, tanpa output_path, dan downloaded_bytes = 0 -> fallback judul ke URL & filesize None
        let bare_task = DownloadTask {
            title: None,
            output_path: None,
            progress: Some(DownloadProgress {
                task_id: "task-fallback-1".to_string(),
                percent: 100.0,
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bytes_per_sec: None,
                eta_seconds: Some(0),
            }),
            ..base_task
        };
        let entry_bare = HistoryEntry::from_completed_task(&bare_task, Some("   "));
        assert_eq!(
            entry_bare.title,
            "https://www.threads.net/@simpan/post/C9AbCdEfGhI"
        );
        assert_eq!(entry_bare.output_path, None);
        assert_eq!(entry_bare.filesize_bytes, None);
    }
}
