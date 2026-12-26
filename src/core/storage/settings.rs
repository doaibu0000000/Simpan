use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::core::engine::audio::AudioQuality;
use crate::core::engine::download::{validate_subtitle_lang, DEFAULT_OUTPUT_TEMPLATE};
use crate::core::models::{DownloadQualityPreset, SubtitleDownloadMode};
use crate::core::queue::{clamp_concurrency, DEFAULT_MAX_CONCURRENT_DOWNLOADS};

/// Nama berkas JSON konfigurasi lokal Simpan di app config directory.
pub const SETTINGS_FILENAME: &str = "settings.json";

/// Bahasa subtitle default jika pengguna belum mengubah preferensi.
pub const DEFAULT_SUBTITLE_LANG: &str = "id,en";

const MAX_FILENAME_TEMPLATE_CHARS: usize = 200;
const MAX_RATE_LIMIT_CHARS: usize = 24;
const MAX_PROXY_URL_CHARS: usize = 512;
const MAX_COOKIES_FILE_CHARS: usize = 512;

const ALLOWED_PROXY_SCHEMES: [&str; 5] = ["http", "https", "socks4", "socks5", "socks5h"];
const ALLOWED_COOKIE_BROWSERS: [&str; 8] = [
    "chrome", "edge", "firefox", "brave", "opera", "vivaldi", "safari", "chromium",
];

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
    /// Batas kecepatan unduhan opsional `yt-dlp --limit-rate` (mis. `"500K"`, `"2M"`, `"5.5M"`, `None` = tanpa batas).
    #[serde(default)]
    pub download_rate_limit: Option<String>,
    /// URL proxy opsional `yt-dlp --proxy` (`http://`, `https://`, `socks4://`, `socks5://`, `socks5h://`).
    #[serde(default)]
    pub proxy_url: Option<String>,
    /// Sumber cookies browser opsional `yt-dlp --cookies-from-browser` (off secara default).
    #[serde(default)]
    pub cookies_from_browser: Option<String>,
    /// Path berkas Netscape `cookies.txt` opsional `yt-dlp --cookies` (off secara default).
    #[serde(default)]
    pub cookies_file: Option<String>,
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
            download_rate_limit: None,
            proxy_url: None,
            cookies_from_browser: None,
            cookies_file: None,
        }
    }
}

/// Menentukan direktori konfigurasi aplikasi Simpan lintas OS:
/// 1. Menggunakan path preferensi eksplisit bila diberikan.
/// 2. Menggunakan `dirs::config_dir()` (Windows `%APPDATA%`, macOS `Application Support`, Linux `$XDG_CONFIG_HOME` / `~/.config`).
/// 3. Fallback ke variabel lingkungan atau `<TEMP>/simpan-config`.
pub fn resolve_app_config_dir(preferred: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = preferred {
        if !dir.as_os_str().is_empty() {
            return dir;
        }
    }

    #[cfg(target_os = "android")]
    {
        return crate::core::android_bridge::android_config_dir();
    }

    #[cfg(not(target_os = "android"))]
    if let Some(config_dir) = dirs::config_dir() {
        if !config_dir.as_os_str().is_empty() {
            return config_dir.join("Simpan");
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

/// Memvalidasi dan menormalisasi batas kecepatan `yt-dlp --limit-rate` (mis. `"500K"`, `"2M"`,
/// `"5.5M"`, `"10M"`, atau angka byte positif seperti `"100000"`).
/// Menolak awalan `-` (flag injection), spasi, karakter ilegal, suffix tak dikenal, dan nilai `0`.
pub fn validate_rate_limit(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Batas kecepatan tidak boleh kosong.".to_string());
    }

    if trimmed.len() > MAX_RATE_LIMIT_CHARS {
        return Err(format!(
            "Format batas kecepatan terlalu panjang (maksimal {MAX_RATE_LIMIT_CHARS} karakter)."
        ));
    }

    if trimmed.starts_with('-') {
        return Err("Batas kecepatan tidak boleh diawali tanda '-'.".to_string());
    }

    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || !c.is_ascii())
    {
        return Err(
            "Batas kecepatan tidak boleh mengandung spasi atau karakter ilegal. Contoh: 500K, 2M, 5.5M."
                .to_string(),
        );
    }

    let bytes = trimmed.as_bytes();
    let (num_part, unit_suffix) = match bytes.last().copied() {
        Some(last) if last.is_ascii_alphabetic() => {
            let unit = (last as char).to_ascii_uppercase();
            if !matches!(unit, 'B' | 'K' | 'M' | 'G') {
                return Err(
                    "Satuan batas kecepatan tidak dikenali. Gunakan satuan B, K, M, atau G (contoh: 500K, 2M, 5.5M)."
                        .to_string(),
                );
            }
            (&trimmed[..trimmed.len() - 1], Some(unit))
        }
        _ => (trimmed, None),
    };

    if num_part.is_empty()
        || num_part.starts_with('.')
        || num_part.ends_with('.')
        || num_part.matches('.').count() > 1
        || !num_part.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return Err(
            "Format batas kecepatan tidak valid. Gunakan angka positif dengan satuan opsional K/M/G (contoh: 500K, 2M, 5.5M)."
                .to_string(),
        );
    }

    let value = num_part.parse::<f64>().map_err(|_| {
        "Angka batas kecepatan tidak valid. Contoh yang valid: 500K, 2M, 5.5M.".to_string()
    })?;

    if !value.is_finite() || value <= 0.0 {
        return Err(
            "Batas kecepatan harus lebih besar dari 0 (kosongkan untuk tanpa batas).".to_string(),
        );
    }

    match unit_suffix {
        Some(unit) => Ok(format!("{num_part}{unit}")),
        None => Ok(num_part.to_string()),
    }
}

/// Memvalidasi URL proxy opsional untuk `yt-dlp --proxy`.
/// Hanya mengizinkan skema `http://`, `https://`, `socks4://`, `socks5://`, dan `socks5h://`
/// dengan host valid serta menolak awalan `-`, spasi/newline, dan karakter kontrol.
pub fn validate_proxy_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL proxy tidak boleh kosong.".to_string());
    }

    if trimmed.len() > MAX_PROXY_URL_CHARS {
        return Err(format!(
            "URL proxy terlalu panjang (maksimal {MAX_PROXY_URL_CHARS} karakter)."
        ));
    }

    if trimmed.starts_with('-') {
        return Err("URL proxy tidak boleh diawali tanda '-'.".to_string());
    }

    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL proxy tidak boleh mengandung spasi atau baris baru.".to_string());
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        "Format URL proxy tidak valid. Contoh: http://127.0.0.1:8080 atau socks5://127.0.0.1:1080."
            .to_string()
    })?;

    let scheme = parsed.scheme();
    if !ALLOWED_PROXY_SCHEMES.contains(&scheme) {
        return Err(format!(
            "Skema proxy '{scheme}://' tidak didukung. Gunakan http://, https://, socks4://, socks5://, atau socks5h://."
        ));
    }

    let host = parsed.host_str().unwrap_or("").trim();
    if host.is_empty() {
        return Err("URL proxy harus menyertakan alamat host yang valid.".to_string());
    }

    // Normalisasi skema ke huruf kecil sembari menjaga format host/port pengguna tetap bersih.
    if let Some((_, rest)) = trimmed.split_once("://") {
        Ok(format!("{scheme}://{rest}"))
    } else {
        Ok(parsed.to_string())
    }
}

fn validate_optional_rate_limit(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    validate_rate_limit(&value).map(Some)
}

fn validate_optional_proxy_url(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    validate_proxy_url(&value).map(Some)
}

/// Memvalidasi nama browser sumber cookies terhadap allowlist resmi `yt-dlp --cookies-from-browser`.
pub fn validate_cookies_from_browser(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Err("Nama browser cookies tidak boleh kosong.".to_string());
    }
    if ALLOWED_COOKIE_BROWSERS.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!(
            "Browser cookies '{normalized}' tidak didukung. Pilihan valid: chrome, edge, firefox, brave, opera, vivaldi, safari, chromium."
        ))
    }
}

/// Memvalidasi path berkas Netscape `cookies.txt` agar aman dari flag injection dan karakter kontrol.
pub fn validate_cookies_file(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Path file cookies tidak boleh kosong.".to_string());
    }
    if trimmed.chars().count() > MAX_COOKIES_FILE_CHARS {
        return Err(format!(
            "Path file cookies terlalu panjang (maksimal {MAX_COOKIES_FILE_CHARS} karakter)."
        ));
    }
    if trimmed.starts_with('-') {
        return Err("Path file cookies tidak boleh diawali tanda '-'.".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Path file cookies mengandung karakter kontrol yang tidak valid.".to_string());
    }
    Ok(trimmed.to_string())
}

fn validate_optional_cookies_browser(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    validate_cookies_from_browser(&value).map(Some)
}

fn validate_optional_cookies_file(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    validate_cookies_file(&value).map(Some)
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
    settings.download_rate_limit = validate_optional_rate_limit(settings.download_rate_limit)?;
    settings.proxy_url = validate_optional_proxy_url(settings.proxy_url)?;
    settings.cookies_from_browser =
        validate_optional_cookies_browser(settings.cookies_from_browser)?;
    settings.cookies_file = validate_optional_cookies_file(settings.cookies_file)?;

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
    settings.download_rate_limit =
        validate_optional_rate_limit(settings.download_rate_limit).unwrap_or(None);
    settings.proxy_url = validate_optional_proxy_url(settings.proxy_url).unwrap_or(None);
    settings.cookies_from_browser =
        validate_optional_cookies_browser(settings.cookies_from_browser).unwrap_or(None);
    settings.cookies_file = validate_optional_cookies_file(settings.cookies_file).unwrap_or(None);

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
    let tmp_name = format!(".settings-{}-{seq}.tmp", std::process::id());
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
        assert_eq!(defaults.download_rate_limit, None);
        assert_eq!(defaults.proxy_url, None);

        let json = serde_json::to_string(&defaults).expect("serialize AppSettings");
        assert!(json.contains("\"defaultDownloadDir\":null"));
        assert!(json.contains("\"maxConcurrentDownloads\":2"));
        assert!(json.contains("\"filenameTemplate\""));
        assert!(json.contains("\"clipboardWatcherEnabled\":false"));
        assert!(json.contains("\"downloadRateLimit\":null"));
        assert!(json.contains("\"proxyUrl\":null"));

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
            download_rate_limit: Some("2.5m".to_string()),
            proxy_url: Some("socks5://127.0.0.1:1080".to_string()),
            cookies_from_browser: Some("Chrome".to_string()),
            cookies_file: None,
        };

        let saved = store.update(custom).expect("save custom settings");
        assert_eq!(
            saved.default_download_dir.as_deref(),
            Some("D:/Media/Simpan")
        );
        assert_eq!(saved.max_concurrent_downloads, 4);
        assert_eq!(saved.download_rate_limit.as_deref(), Some("2.5M"));
        assert_eq!(saved.proxy_url.as_deref(), Some("socks5://127.0.0.1:1080"));
        assert_eq!(saved.cookies_from_browser.as_deref(), Some("chrome"));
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

    #[test]
    fn validate_rate_limit_and_proxy_url_normalize_valid_and_reject_unsafe_inputs() {
        // Rate limit valid & normalisasi satuan ke huruf kapital
        assert_eq!(validate_rate_limit("500k").as_deref(), Ok("500K"));
        assert_eq!(validate_rate_limit(" 2M ").as_deref(), Ok("2M"));
        assert_eq!(validate_rate_limit("5.5m").as_deref(), Ok("5.5M"));
        assert_eq!(validate_rate_limit("1g").as_deref(), Ok("1G"));
        assert_eq!(validate_rate_limit("1048576").as_deref(), Ok("1048576"));

        // Rate limit ilegal / zero / flag injection harus ditolak
        for bad_rate in [
            "",
            "   ",
            "0",
            "0K",
            "0.0M",
            "-5M",
            "--exec=calc",
            "2 M",
            "5MB",
            ".5M",
            "5.M",
            "1..2M",
            "2M;whoami",
        ] {
            assert!(
                validate_rate_limit(bad_rate).is_err(),
                "expected rate limit '{bad_rate}' to be rejected"
            );
        }

        // Proxy URL valid untuk semua skema yang diizinkan
        assert_eq!(
            validate_proxy_url("HTTP://127.0.0.1:8080").as_deref(),
            Ok("http://127.0.0.1:8080")
        );
        assert_eq!(
            validate_proxy_url("https://proxy.example.com:8443").as_deref(),
            Ok("https://proxy.example.com:8443")
        );
        assert_eq!(
            validate_proxy_url("socks4://127.0.0.1:1080").as_deref(),
            Ok("socks4://127.0.0.1:1080")
        );
        assert_eq!(
            validate_proxy_url("socks5://user:pass@127.0.0.1:1080").as_deref(),
            Ok("socks5://user:pass@127.0.0.1:1080")
        );
        assert_eq!(
            validate_proxy_url("socks5h://127.0.0.1:9050").as_deref(),
            Ok("socks5h://127.0.0.1:9050")
        );

        // Proxy ilegal / flag injection / skema tak diizinkan harus ditolak
        for bad_proxy in [
            "",
            "   ",
            "--exec=calc",
            "file:///etc/passwd",
            "ftp://127.0.0.1:21",
            "javascript:alert(1)",
            "http://127.0.0.1:8080 --exec=calc",
            "http://127.0.0.1:8080\n--version",
            "http://",
            "socks5://:1080",
            "not-a-url",
        ] {
            assert!(
                validate_proxy_url(bad_proxy).is_err(),
                "expected proxy '{bad_proxy}' to be rejected"
            );
        }

        // normalize_settings membersihkan nilai rusak dari disk tanpa gagal startup
        let normalized = normalize_settings(AppSettings {
            download_rate_limit: Some("--exec=bad".to_string()),
            proxy_url: Some("file:///etc/passwd".to_string()),
            ..AppSettings::default()
        });
        assert_eq!(normalized.download_rate_limit, None);
        assert_eq!(normalized.proxy_url, None);

        // validate_settings menolak tegas bila input jaringan tidak valid
        assert!(validate_settings(AppSettings {
            download_rate_limit: Some("0M".to_string()),
            ..AppSettings::default()
        })
        .is_err());
        assert!(validate_settings(AppSettings {
            proxy_url: Some("ftp://127.0.0.1:21".to_string()),
            ..AppSettings::default()
        })
        .is_err());

        // Whitespace kosong untuk rate limit & proxy dinormalisasi ke None
        let cleared_network = validate_settings(AppSettings {
            download_rate_limit: Some("   ".to_string()),
            proxy_url: Some("  \t  ".to_string()),
            ..AppSettings::default()
        })
        .expect("blank optional network fields normalize to None");
        assert_eq!(cleared_network.download_rate_limit, None);
        assert_eq!(cleared_network.proxy_url, None);

        // Batas panjang maksimum rate limit & proxy URL ditegakkan
        assert!(validate_rate_limit(&format!("{}M", "9".repeat(MAX_RATE_LIMIT_CHARS))).is_err());
        assert!(validate_proxy_url(&format!(
            "http://example.com/{}",
            "a".repeat(MAX_PROXY_URL_CHARS)
        ))
        .is_err());
    }
}
