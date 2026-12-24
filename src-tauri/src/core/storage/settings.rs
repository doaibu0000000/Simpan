use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::core::engine::audio::AudioQuality;
use crate::core::engine::download::{validate_subtitle_lang, DEFAULT_OUTPUT_TEMPLATE};
use crate::core::models::{DownloadQualityPreset, SubtitleDownloadMode};
use crate::core::queue::{clamp_concurrency, DEFAULT_MAX_CONCURRENT_DOWNLOADS};

/// Nama berkas JSON konfigurasi lokal Simpan di app config directory.
pub const SETTINGS_FILENAME: &str = "settings.json";

/// Bahasa subtitle default jika pengguna belum mengubah preferensi.
pub const DEFAULT_SUBTITLE_LANG: &str = "id,en";

const MAX_FILENAME_TEMPLATE_CHARS: usize = 200;

static TEMP_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

fn default_quality_preset() -> DownloadQualityPreset {
    DownloadQualityPreset::Best
}

fn default_audio_quality() -> AudioQuality {
    AudioQuality::Best
}

fn default_max_concurrency() -> usize {
    DEFAULT_MAX_CONCURRENT_DOWNLOADS
}

fn default_filename_template() -> String {
    DEFAULT_OUTPUT_TEMPLATE.to_string()
}

fn default_subtitle_mode() -> SubtitleDownloadMode {
    SubtitleDownloadMode::None
}

fn default_subtitle_lang() -> String {
    DEFAULT_SUBTITLE_LANG.to_string()
}

fn default_true() -> bool {
    true
}

/// Preferensi aplikasi Simpan yang disimpan persisten secara lokal dalam JSON.
///
/// Seluruh field memakai `#[serde(default = ...)]` agar pembaruan skema di versi
/// mendatang tetap kompatibel mundur saat membaca file `settings.json` lama.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// Folder tujuan unduhan default pilihan pengguna (`None` = gunakan folder Downloads OS).
    #[serde(default)]
    pub default_download_dir: Option<String>,
    /// Preset kualitas default untuk unduhan video/audio baru.
    #[serde(default = "default_quality_preset")]
    pub default_quality_preset: DownloadQualityPreset,
    /// Kualitas bitrate default saat mengekstrak audio MP3/M4A.
    #[serde(default = "default_audio_quality")]
    pub default_audio_quality: AudioQuality,
    /// Batas maksimum unduhan paralel (`1..=6`, default `2`).
    #[serde(default = "default_max_concurrency")]
    pub max_concurrent_downloads: usize,
    /// Template nama file `yt-dlp` (tanpa pemisah direktori atau path traversal).
    #[serde(default = "default_filename_template")]
    pub filename_template: String,
    /// Mode subtitle default (`none`, `srt_file`, atau `embed`).
    #[serde(default = "default_subtitle_mode")]
    pub default_subtitle_mode: SubtitleDownloadMode,
    /// Kode bahasa subtitle default (mis. `id,en`).
    #[serde(default = "default_subtitle_lang")]
    pub default_subtitle_lang: String,
    /// Otomatis menyematkan metadata judul/kreator saat mengunduh media.
    #[serde(default = "default_true")]
    pub embed_metadata: bool,
    /// Otomatis menyematkan cover thumbnail pada hasil ekstraksi audio.
    #[serde(default = "default_true")]
    pub embed_thumbnail: bool,
    /// Detektor tautan clipboard otomatis (opt-in, mati secara default demi privasi).
    #[serde(default)]
    pub clipboard_watcher_enabled: bool,
    /// Preferensi tema tersimpan (`"dark"` | `"light"` | `None` mengikuti sistem).
    #[serde(default)]
    pub theme: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_download_dir: None,
            default_quality_preset: default_quality_preset(),
            default_audio_quality: default_audio_quality(),
            max_concurrent_downloads: default_max_concurrency(),
            filename_template: default_filename_template(),
            default_subtitle_mode: default_subtitle_mode(),
            default_subtitle_lang: default_subtitle_lang(),
            embed_metadata: true,
            embed_thumbnail: true,
            clipboard_watcher_enabled: false,
            theme: None,
        }
    }
}

/// Menentukan direktori konfigurasi aplikasi Simpan lintas OS:
/// 1. Menggunakan `app.path().app_config_dir()` dari Tauri bila tersedia.
/// 2. Fallback ke `%APPDATA%/Simpan` (Windows) atau `$XDG_CONFIG_HOME/simpan` / `$HOME/.config/simpan`.
/// 3. Fallback akhir ke `<TEMP>/simpan-config`.
pub fn resolve_app_config_dir(preferred: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = preferred {
        if !dir.as_os_str().is_empty() {
            return dir;
        }
    }

    if let Some(appdata) = env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        return appdata.join("Simpan");
    }

    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        return xdg.join("simpan");
    }

    if let Some(home) = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        return home.join(".config").join("simpan");
    }

    env::temp_dir().join("simpan-config")
}

/// Mengembalikan path lengkap file `settings.json` di direktori konfigurasi aplikasi.
pub fn resolve_settings_path(preferred_config_dir: Option<PathBuf>) -> PathBuf {
    resolve_app_config_dir(preferred_config_dir).join(SETTINGS_FILENAME)
}

/// Memvalidasi template nama file `yt-dlp` agar aman lintas OS (menolak path traversal `..`,
/// pemisah direktori `/` atau `\`, karakter kontrol, dan awalan `-` untuk mencegah flag injection).
pub fn validate_filename_template(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Template nama file tidak boleh kosong.".to_string());
    }

    if trimmed.chars().count() > MAX_FILENAME_TEMPLATE_CHARS {
        return Err(format!(
            "Template nama file terlalu panjang (maksimal {MAX_FILENAME_TEMPLATE_CHARS} karakter)."
        ));
    }

    if trimmed.starts_with('-') {
        return Err("Template nama file tidak boleh diawali tanda '-'.".to_string());
    }

    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') {
        return Err(
            "Template nama file tidak boleh memuat pemisah folder ('/', '\\') atau path traversal ('..')."
                .to_string(),
        );
    }

    if trimmed.chars().any(char::is_control) {
        return Err("Template nama file mengandung karakter kontrol yang tidak valid.".to_string());
    }

    Ok(trimmed.to_string())
}

/// Memvalidasi dan menormalisasi `AppSettings` secara ketat sebelum disimpan oleh pengguna.
pub fn validate_settings(mut settings: AppSettings) -> Result<AppSettings, String> {
    settings.default_download_dir = settings
        .default_download_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    settings.max_concurrent_downloads = clamp_concurrency(settings.max_concurrent_downloads);
    settings.filename_template = validate_filename_template(&settings.filename_template)?;

    let lang = settings.default_subtitle_lang.trim();
    if lang.is_empty() {
        settings.default_subtitle_lang = DEFAULT_SUBTITLE_LANG.to_string();
    } else {
        let valid_lang = validate_subtitle_lang(lang).map_err(|err| err.user_message())?;
        settings.default_subtitle_lang = valid_lang.to_string();
    }

    settings.theme = normalize_theme(settings.theme)?;

    Ok(settings)
}

/// Menormalisasi `AppSettings` secara permisif saat memuat dari disk agar berkas konfigurasi
/// yang sedikit usang atau diedit manual tetap aman tanpa menggagalkan startup aplikasi.
pub fn normalize_settings(mut settings: AppSettings) -> AppSettings {
    settings.default_download_dir = settings
        .default_download_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    settings.max_concurrent_downloads = clamp_concurrency(settings.max_concurrent_downloads);

    settings.filename_template = validate_filename_template(&settings.filename_template)
        .unwrap_or_else(|_| default_filename_template());

    let trimmed_lang = settings.default_subtitle_lang.trim();
    settings.default_subtitle_lang = if trimmed_lang.is_empty() {
        default_subtitle_lang()
    } else {
        validate_subtitle_lang(trimmed_lang)
            .map(ToString::to_string)
            .unwrap_or_else(|_| default_subtitle_lang())
    };

    settings.theme = normalize_theme(settings.theme).unwrap_or(None);

    settings
}

fn normalize_theme(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(|s| s.trim().to_ascii_lowercase()) else {
        return Ok(None);
    };
    if value.is_empty() || value == "system" {
        return Ok(None);
    }
    if value == "dark" || value == "light" {
        return Ok(Some(value));
    }
    Err(format!(
        "Nilai tema '{value}' tidak dikenali. Gunakan 'dark', 'light', atau kosong untuk otomatis."
    ))
}

fn write_json_atomically(path: &Path, payload: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Gagal membuat direktori konfigurasi '{}': {err}",
                    parent.display()
                )
            })?;
        }
    }

    let serialized = serde_json::to_string_pretty(payload)
        .map_err(|err| format!("Gagal menyerialisasi pengaturan ke JSON: {err}"))?;

    let seq = TEMP_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        ".settings-{}-{seq}.tmp",
        std::process::id()
    );
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };

    fs::write(&tmp_path, serialized.as_bytes()).map_err(|err| {
        format!(
            "Gagal menulis berkas konfigurasi sementara '{}': {err}",
            tmp_path.display()
        )
    })?;

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        // Di Windows, `fs::rename` dapat gagal menimpa file tujuan yang sudah ada;
        // hapus tujuan sementara lalu coba ulang rename, bersihkan tmp bila gagal.
        let _ = fs::remove_file(path);
        if let Err(retry_err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Gagal menyimpan pengaturan ke '{}': {retry_err} (awal: {rename_err})",
                path.display()
            ));
        }
    }

    Ok(())
}

/// Penyimpanan thread-safe berbasis JSON lokal untuk preferensi aplikasi Simpan.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    file_path: PathBuf,
    state: Arc<Mutex<AppSettings>>,
}

impl SettingsStore {
    /// Memuat `SettingsStore` dari direktori konfigurasi aplikasi (memakai fallback aman bila
    /// file belum ada atau JSON rusak).
    pub fn load_from_config_dir(preferred_config_dir: Option<PathBuf>) -> Self {
        let path = resolve_settings_path(preferred_config_dir);
        Self::load_from_path(path)
    }

    /// Memuat `SettingsStore` dari path berkas JSON tertentu (berguna untuk testing terisolasi).
    pub fn load_from_path(file_path: PathBuf) -> Self {
        let loaded = match fs::read_to_string(&file_path) {
            Ok(content) => serde_json::from_str::<AppSettings>(&content)
                .map(normalize_settings)
                .unwrap_or_default(),
            Err(_) => AppSettings::default(),
        };

        Self {
            file_path,
            state: Arc::new(Mutex::new(loaded)),
        }
    }

    /// Mengembalikan path lengkap file `settings.json` yang dikelola store ini.
    pub fn path(&self) -> &Path {
        &self.file_path
    }

    /// Membaca salinan pengaturan aktif saat ini dari memori.
    pub fn get(&self) -> AppSettings {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Memvalidasi, menulis ke disk secara atomik, dan memperbarui pengaturan aktif.
    pub fn update(&self, next: AppSettings) -> Result<AppSettings, String> {
        let validated = validate_settings(next)?;
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        write_json_atomically(&self.file_path, &validated)?;
        *guard = validated.clone();
        Ok(validated)
    }

    /// Mengembalikan seluruh pengaturan ke nilai bawaan dan menyimpannya ke disk.
    pub fn reset(&self) -> Result<AppSettings, String> {
        let defaults = AppSettings::default();
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        write_json_atomically(&self.file_path, &defaults)?;
        *guard = defaults.clone();
        Ok(defaults)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::queue::{MAX_CONCURRENT_DOWNLOADS, MIN_CONCURRENT_DOWNLOADS};

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempConfigGuard {
        dir: PathBuf,
    }

    impl TempConfigGuard {
        fn new(prefix: &str) -> Self {
            let id = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!(
                "simpan_settings_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp settings test dir");
            Self { dir }
        }

        fn settings_file(&self) -> PathBuf {
            self.dir.join(SETTINGS_FILENAME)
        }
    }

    impl Drop for TempConfigGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn default_settings_roundtrip_camel_case_json() {
        let defaults = AppSettings::default();
        assert_eq!(defaults.default_download_dir, None);
        assert_eq!(defaults.default_quality_preset, DownloadQualityPreset::Best);
        assert_eq!(defaults.default_audio_quality, AudioQuality::Best);
        assert_eq!(
            defaults.max_concurrent_downloads,
            DEFAULT_MAX_CONCURRENT_DOWNLOADS
        );
        assert_eq!(defaults.filename_template, DEFAULT_OUTPUT_TEMPLATE);
        assert_eq!(defaults.default_subtitle_mode, SubtitleDownloadMode::None);
        assert_eq!(defaults.default_subtitle_lang, DEFAULT_SUBTITLE_LANG);
        assert!(defaults.embed_metadata);
        assert!(defaults.embed_thumbnail);
        assert!(!defaults.clipboard_watcher_enabled);
        assert_eq!(defaults.theme, None);

        let json = serde_json::to_string(&defaults).expect("serialize AppSettings");
        assert!(json.contains("\"defaultDownloadDir\":null"));
        assert!(json.contains("\"maxConcurrentDownloads\":2"));
        assert!(json.contains("\"filenameTemplate\""));
        assert!(json.contains("\"clipboardWatcherEnabled\":false"));

        let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize AppSettings");
        assert_eq!(parsed, defaults);
    }

    #[test]
    fn settings_store_loads_defaults_when_missing_or_corrupted_and_clamps_partial_json() {
        let guard = TempConfigGuard::new("load_recover");
        let missing_path = guard.dir.join("nested").join(SETTINGS_FILENAME);

        // 1. File belum ada -> kembalikan default tanpa error
        let store_missing = SettingsStore::load_from_path(missing_path.clone());
        assert_eq!(store_missing.get(), AppSettings::default());

        // 2. JSON rusak -> pulih aman ke default
        let corrupt_path = guard.dir.join("corrupt.json");
        fs::write(&corrupt_path, "{ bukan json valid").expect("write corrupt json");
        let store_corrupt = SettingsStore::load_from_path(corrupt_path);
        assert_eq!(store_corrupt.get(), AppSettings::default());

        // 3. JSON parsial / nilai di luar batas -> terisi default dan di-clamp aman
        let partial_path = guard.dir.join("partial.json");
        fs::write(
            &partial_path,
            r#"{"maxConcurrentDownloads":99,"defaultDownloadDir":"  C:/Videos  ","filenameTemplate":"../escape.%(ext)s","theme":"LIGHT"}"#,
        )
        .expect("write partial json");
        let store_partial = SettingsStore::load_from_path(partial_path);
        let loaded = store_partial.get();
        assert_eq!(loaded.max_concurrent_downloads, MAX_CONCURRENT_DOWNLOADS);
        assert_eq!(loaded.default_download_dir.as_deref(), Some("C:/Videos"));
        assert_eq!(loaded.filename_template, DEFAULT_OUTPUT_TEMPLATE);
        assert_eq!(loaded.theme.as_deref(), Some("light"));
        assert_eq!(loaded.default_subtitle_lang, DEFAULT_SUBTITLE_LANG);
    }

    #[test]
    fn settings_store_persists_updates_across_reload_and_supports_reset() {
        let guard = TempConfigGuard::new("persist_reset");
        let file_path = guard.settings_file();

        let store = SettingsStore::load_from_path(file_path.clone());
        let custom = AppSettings {
            default_download_dir: Some("  D:/Media/Simpan  ".to_string()),
            default_quality_preset: DownloadQualityPreset::P1080,
            default_audio_quality: AudioQuality::Kbps320,
            max_concurrent_downloads: 4,
            filename_template: "%(uploader)s - %(title)s.%(ext)s".to_string(),
            default_subtitle_mode: SubtitleDownloadMode::SrtFile,
            default_subtitle_lang: "id,en".to_string(),
            embed_metadata: true,
            embed_thumbnail: false,
            clipboard_watcher_enabled: true,
            theme: Some("dark".to_string()),
        };

        let saved = store.update(custom).expect("save custom settings");
        assert_eq!(saved.default_download_dir.as_deref(), Some("D:/Media/Simpan"));
        assert_eq!(saved.max_concurrent_downloads, 4);
        assert!(file_path.is_file());

        // Reload dari disk ke instance baru -> semua preferensi tetap utuh
        let reloaded = SettingsStore::load_from_path(file_path.clone());
        assert_eq!(reloaded.get(), saved);

        // Update kedua (menimpa file eksisting dengan aman lintas Windows/Unix)
        let mut lower_concurrency = saved.clone();
        lower_concurrency.max_concurrent_downloads = 0;
        let clamped = reloaded
            .update(lower_concurrency)
            .expect("overwrite existing settings");
        assert_eq!(clamped.max_concurrent_downloads, MIN_CONCURRENT_DOWNLOADS);

        // Reset mengembalikan seluruh pengaturan ke bawaan di memori dan disk
        let after_reset = reloaded.reset().expect("reset settings");
        assert_eq!(after_reset, AppSettings::default());
        let reloaded_after_reset = SettingsStore::load_from_path(file_path);
        assert_eq!(reloaded_after_reset.get(), AppSettings::default());
    }

    #[test]
    fn validate_filename_template_and_settings_reject_unsafe_inputs() {
        assert!(validate_filename_template("%(title)s [%(id)s].%(ext)s").is_ok());

        for bad_tpl in [
            "",
            "   ",
            "--exec=calc",
            "../evil.%(ext)s",
            "subdir/%(title)s.%(ext)s",
            "subdir\\%(title)s.%(ext)s",
            "bad\nline.%(ext)s",
        ] {
            assert!(
                validate_filename_template(bad_tpl).is_err(),
                "expected '{bad_tpl}' to be rejected"
            );
        }

        let bad_theme = AppSettings {
            theme: Some("neon-purple".to_string()),
            ..AppSettings::default()
        };
        assert!(validate_settings(bad_theme).is_err());

        let bad_sub = AppSettings {
            default_subtitle_lang: "--exec=whoami".to_string(),
            ..AppSettings::default()
        };
        assert!(validate_settings(bad_sub).is_err());

        let preferred_dir = PathBuf::from("/tmp/simpan-custom-config");
        assert_eq!(
            resolve_settings_path(Some(preferred_dir.clone())),
            preferred_dir.join(SETTINGS_FILENAME)
        );
    }

    #[test]
    fn validate_settings_normalizes_system_theme_blank_subtitle_and_rejects_oversized_template() {
        let normalized = validate_settings(AppSettings {
            default_download_dir: Some("   ".to_string()),
            default_subtitle_lang: "   ".to_string(),
            theme: Some("  System  ".to_string()),
            filename_template: "a".repeat(MAX_FILENAME_TEMPLATE_CHARS),
            ..AppSettings::default()
        })
        .expect("system theme, blank subtitle lang, and 200-char template should be valid");

        assert_eq!(normalized.default_download_dir, None);
        assert_eq!(normalized.default_subtitle_lang, DEFAULT_SUBTITLE_LANG);
        assert_eq!(normalized.theme, None);
        assert_eq!(
            normalized.filename_template.chars().count(),
            MAX_FILENAME_TEMPLATE_CHARS
        );

        let oversized = AppSettings {
            filename_template: "a".repeat(MAX_FILENAME_TEMPLATE_CHARS + 1),
            ..AppSettings::default()
        };
        assert!(validate_settings(oversized).is_err());
    }

    #[test]
    fn failed_settings_update_preserves_existing_valid_state_in_memory_and_on_disk() {
        let guard = TempConfigGuard::new("failed_update_preserves");
        let file_path = guard.settings_file();

        let store = SettingsStore::load_from_path(file_path.clone());
        let valid_saved = store
            .update(AppSettings {
                default_download_dir: Some("/home/simpan/Videos".to_string()),
                max_concurrent_downloads: 3,
                theme: Some("dark".to_string()),
                ..AppSettings::default()
            })
            .expect("save initial valid settings");

        let invalid_attempt = AppSettings {
            default_download_dir: Some("/tmp/other".to_string()),
            max_concurrent_downloads: 5,
            filename_template: "../invalid.%(ext)s".to_string(),
            theme: Some("light".to_string()),
            ..AppSettings::default()
        };
        assert!(store.update(invalid_attempt).is_err());

        // Memori maupun file JSON di disk harus tetap menyimpan konfigurasi valid sebelumnya.
        assert_eq!(store.get(), valid_saved);
        let reloaded = SettingsStore::load_from_path(file_path);
        assert_eq!(reloaded.get(), valid_saved);
    }
}
